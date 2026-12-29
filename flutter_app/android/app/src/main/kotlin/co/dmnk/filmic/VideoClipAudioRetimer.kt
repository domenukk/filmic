package co.dmnk.filmic

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Build
import android.util.Log
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CancellationException

/**
 * Unified muxer feed for both lossless `1.0×` AAC remuxing ([VideoClipRetrieverFallback.StreamingAudioRemuxer])
 * and pitch-preserving custom-speed (`0.25×..4.0×`) AAC re-encoding ([VideoClipAudioRetimer]).
 */
internal interface VideoAudioMuxFeed : AutoCloseable {
    val format: MediaFormat
    fun muxUpTo(state: VideoRecordingSession.ActiveRecordingState, maxVideoPtsUs: Long)
    fun muxRemaining(state: VideoRecordingSession.ActiveRecordingState)
}

/**
 * Pitch-preserving audio time-stretcher for Android custom-speed video development (`0.25×..4.0×`).
 *
 * Decodes the trimmed source audio track in bounded ~4-second PCM16 windows via `MediaExtractor` +
 * `MediaCodec`, streams them through `tonband`'s stateful zero-seam `OfflineStretchSession` Rust
 * SSoT ([FilmicNativePreviewBridge.createAudioStretchSessionNative]: 3-band multi-resolution STFT
 * with centered 3-way HPSS, zero-phase trapezoidal PGHI, stereo phase lock, soft-limiting, and
 * TPDF dither), encodes the stretched PCM into AAC-LC (`192 kbps`), and exposes the resulting
 * packets as a [VideoAudioMuxFeed].
 */
internal object VideoClipAudioRetimer {
    private const val TAG = "FilmicAudioRetimer"
    private const val AUDIO_MIME_PREFIX = "audio/"
    private const val DEFAULT_SAMPLE_RATE_HZ = 48_000
    private const val MIN_SAMPLE_RATE_HZ = 8_000
    private const val DEFAULT_CHANNEL_COUNT = 2
    private const val MAX_CHANNEL_COUNT = 8
    private const val AAC_BITRATE_BPS = 192_000
    private const val AAC_MAX_INPUT_DIVISOR = 4
    private const val CODEC_DEQUEUE_TIMEOUT_US = 10_000L
    private const val MAX_IDLE_POLL_ITERATIONS = 500
    private const val CHUNK_DURATION_SECONDS = 4
    private const val MIN_STREAM_CHUNK_FRAMES = 256
    private const val IDENTITY_SPEED_EPSILON = 0.005
    private const val MAX_ENCODED_AAC_BYTES = 32 * 1024 * 1024
    private const val MICROS_PER_SECOND = 1_000_000L
    private const val BYTES_PER_PCM16_SAMPLE = 2

    private data class EncodedAudioPacket(
        val bytes: ByteArray,
        val ptsUs: Long,
        val flags: Int,
    )

    /**
     * Stateful, zero-seam multi-chunk PCM16 time-stretcher backed by `tonband`'s
     * [FilmicNativePreviewBridge.createAudioStretchSessionNative] (`OfflineStretchSession`).
     *
     * Maintains continuous real-audio STFT windowing, phase accumulators, and subband transient
     * state across chunk boundaries so long clips stream with bounded memory and zero
     * reflection-padding or crossfade-seam comb filtering.
     */
    internal class ChunkedAudioTimeStretcher(
        private val sampleRateHz: Int,
        private val channels: Int,
        private val playbackSpeed: Double,
        chunkDurationFrames: Int = sampleRateHz * CHUNK_DURATION_SECONDS,
        private val onStretchedPcm: (ShortArray) -> Unit,
    ) : AutoCloseable {
        private val isIdentitySpeed = kotlin.math.abs(playbackSpeed - 1.0) <= IDENTITY_SPEED_EPSILON
        private val targetChunkFrames = chunkDurationFrames.coerceAtLeast(MIN_STREAM_CHUNK_FRAMES)
        private val sessionHandle: Long = if (isIdentitySpeed) {
            0L
        } else {
            FilmicNativePreviewBridge.requireNativeAvailable()
            FilmicNativePreviewBridge.createAudioStretchSessionNative(
                sampleRateHz = sampleRateHz,
                channels = channels,
                speed = playbackSpeed,
            ).also { handle ->
                check(handle != 0L) {
                    "Failed to create audio stretch session (${sampleRateHz}Hz/${channels}ch speed=$playbackSpeed)"
                }
            }
        }

        private var closed = false
        private var pendingPcm = ShortArray(targetChunkFrames * channels)
        private var pendingFrames = 0

        fun appendInterleaved(samples: ShortArray, sampleOffset: Int = 0, sampleCount: Int = samples.size) {
            if (closed) return
            val avail = sampleCount.coerceAtMost(samples.size - sampleOffset)
            val alignedFrames = avail / channels
            if (alignedFrames <= 0) return
            val alignedSamples = alignedFrames * channels
            if (isIdentitySpeed) {
                val copy = samples.copyOfRange(sampleOffset, sampleOffset + alignedSamples)
                emitPcm(copy)
                return
            }

            val neededSamples = (pendingFrames + alignedFrames) * channels
            if (neededSamples > pendingPcm.size) {
                pendingPcm = pendingPcm.copyOf(neededSamples.coerceAtLeast(pendingPcm.size * 2))
            }
            System.arraycopy(samples, sampleOffset, pendingPcm, pendingFrames * channels, alignedSamples)
            pendingFrames += alignedFrames

            while (pendingFrames >= targetChunkFrames) {
                val chunkSamples = targetChunkFrames * channels
                val slice = pendingPcm.copyOf(chunkSamples)
                val remainingFrames = pendingFrames - targetChunkFrames
                if (remainingFrames > 0) {
                    System.arraycopy(
                        pendingPcm,
                        chunkSamples,
                        pendingPcm,
                        0,
                        remainingFrames * channels,
                    )
                }
                pendingFrames = remainingFrames
                val stretched = FilmicNativePreviewBridge.pushAudioStretchSessionPcm16Native(
                    sessionHandle,
                    slice,
                ) ?: throw IllegalStateException(
                    "Audio stretch session push returned null (handle=$sessionHandle)",
                )
                if (stretched.isNotEmpty()) {
                    emitPcm(stretched)
                }
            }
        }

        fun finish() {
            if (isIdentitySpeed || closed) return
            try {
                if (pendingFrames > 0) {
                    val slice = pendingPcm.copyOf(pendingFrames * channels)
                    pendingFrames = 0
                    val pushed = FilmicNativePreviewBridge.pushAudioStretchSessionPcm16Native(
                        sessionHandle,
                        slice,
                    ) ?: throw IllegalStateException(
                        "Audio stretch session final push returned null (handle=$sessionHandle)",
                    )
                    if (pushed.isNotEmpty()) {
                        emitPcm(pushed)
                    }
                }
                val tail = FilmicNativePreviewBridge.flushAudioStretchSessionPcm16Native(sessionHandle)
                    ?: throw IllegalStateException(
                        "Audio stretch session flush returned null (handle=$sessionHandle)",
                    )
                if (tail.isNotEmpty()) {
                    emitPcm(tail)
                }
            } finally {
                pendingFrames = 0
                close()
            }
        }

        override fun close() {
            if (closed) return
            closed = true
            if (sessionHandle != 0L) {
                FilmicNativePreviewBridge.destroyAudioStretchSessionNative(sessionHandle)
            }
        }

        private fun emitPcm(pcm: ShortArray) {
            if (pcm.isEmpty()) return
            onStretchedPcm(pcm)
        }
    }

    internal fun stretchPcm16Interleaved(
        pcmSamples: ShortArray,
        sampleRateHz: Int,
        channels: Int,
        playbackSpeed: Double,
    ): ShortArray? {
        if (pcmSamples.isEmpty()) return ShortArray(0)
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.timeStretchPcm16Native(
            pcmSamples = pcmSamples,
            sampleRateHz = sampleRateHz,
            channels = channels,
            speed = playbackSpeed,
        )
    }

    private val MP4_DIRECT_REMUX_AUDIO_MIMES: Set<String> = setOf(
        MediaFormat.MIMETYPE_AUDIO_AAC,
        MediaFormat.MIMETYPE_AUDIO_AMR_NB,
        MediaFormat.MIMETYPE_AUDIO_AMR_WB,
    )

    /**
     * Returns `true` when [mime] can be losslessly stream-copied into Android's
     * MP4 [android.media.MediaMuxer]; codecs like WebM `audio/opus` or `audio/vorbis`
     * must be transcoded to AAC-LC via [open] even at `1.0×` playback speed.
     */
    internal fun isMp4DirectRemuxAudioMime(mime: String?): Boolean {
        val normalized = mime?.lowercase()?.trim() ?: return false
        return normalized in MP4_DIRECT_REMUX_AUDIO_MIMES
    }

    internal fun computeAudioPtsUs(pcmFrameOffset: Long, sampleRateHz: Int): Long {
        if (pcmFrameOffset <= 0L || sampleRateHz <= 0) return 0L
        return (pcmFrameOffset * MICROS_PER_SECOND) / sampleRateHz.toLong()
    }

    /**
     * Computes the zero-based maximum audio PTS (in microseconds) allowed when flushing trailing
     * audio after video encoding finishes, preventing slow-motion exports (e.g. `0.25×`/`0.5×`)
     * from amplifying source audio stop-tails into a frozen last video frame.
     */
    internal fun resolveAudioTailCapPtsUs(
        firstMuxedVideoPtsUs: Long,
        lastMuxedVideoPtsUs: Long,
    ): Long? {
        if (lastMuxedVideoPtsUs < 0L) return null
        val originUs = firstMuxedVideoPtsUs.coerceAtLeast(0L)
        return (lastMuxedVideoPtsUs - originUs).coerceAtLeast(0L)
    }

    internal fun open(
        sourceFile: File,
        trimStartUs: Long,
        trimEndUs: Long?,
        playbackSpeed: Double,
    ): VideoAudioMuxFeed? {
        if (!sourceFile.isFile || sourceFile.length() <= 0L) return null
        val extractor = MediaExtractor()
        var decoder: MediaCodec? = null
        var encoder: MediaCodec? = null
        var chunkStretcher: ChunkedAudioTimeStretcher? = null
        try {
            extractor.setDataSource(sourceFile.absolutePath)
            val audioTrackIdx = (0 until extractor.trackCount).firstOrNull { idx ->
                extractor.getTrackFormat(idx).getString(MediaFormat.KEY_MIME)?.startsWith(AUDIO_MIME_PREFIX) == true
            } ?: return null
            val inputFormat = extractor.getTrackFormat(audioTrackIdx)
            val inputMime = inputFormat.getString(MediaFormat.KEY_MIME) ?: return null
            val sampleRateHz = if (inputFormat.containsKey(MediaFormat.KEY_SAMPLE_RATE)) {
                inputFormat.getInteger(MediaFormat.KEY_SAMPLE_RATE).coerceAtLeast(MIN_SAMPLE_RATE_HZ)
            } else {
                DEFAULT_SAMPLE_RATE_HZ
            }
            val channels = if (inputFormat.containsKey(MediaFormat.KEY_CHANNEL_COUNT)) {
                inputFormat.getInteger(MediaFormat.KEY_CHANNEL_COUNT).coerceIn(1, MAX_CHANNEL_COUNT)
            } else {
                DEFAULT_CHANNEL_COUNT
            }
            extractor.selectTrack(audioTrackIdx)
            if (trimStartUs > 0L) {
                extractor.seekTo(trimStartUs, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            }

            decoder = MediaCodec.createDecoderByType(inputMime).apply {
                configure(inputFormat, null, null, 0)
                start()
            }

            val packets = ArrayList<EncodedAudioPacket>()
            var resolvedOutputFormat: MediaFormat? = null
            var totalEncodedBytes = 0
            var totalOutputPcmFrames = 0L
            var activeSampleRate = sampleRateHz
            var activeChannels = channels

            fun ensureEncoder(): MediaCodec {
                val existing = encoder
                if (existing != null) return existing
                val aacFormat = MediaFormat.createAudioFormat(
                    MediaFormat.MIMETYPE_AUDIO_AAC,
                    activeSampleRate,
                    activeChannels,
                ).apply {
                    setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
                    setInteger(MediaFormat.KEY_BIT_RATE, AAC_BITRATE_BPS)
                    setInteger(
                        MediaFormat.KEY_MAX_INPUT_SIZE,
                        (activeSampleRate * activeChannels * BYTES_PER_PCM16_SAMPLE / AAC_MAX_INPUT_DIVISOR)
                            .coerceAtLeast(MIN_STREAM_CHUNK_FRAMES * activeChannels * BYTES_PER_PCM16_SAMPLE),
                    )
                }
                return MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC).apply {
                    try {
                        configure(aacFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                        start()
                    } catch (err: Exception) {
                        runCatching { release() }
                            .onFailure { relErr -> Log.d(TAG, "Audio encoder release ignored: ${relErr.message}") }
                        throw err
                    }
                }.also { encoder = it }
            }

            fun drainEncoder(endOfStream: Boolean) {
                val enc = encoder ?: return
                val encInfo = MediaCodec.BufferInfo()
                var idlePolls = 0
                while (idlePolls < MAX_IDLE_POLL_ITERATIONS) {
                    if (Thread.currentThread().isInterrupted) {
                        throw CancellationException("Audio retimer interrupted")
                    }
                    val outIdx = enc.dequeueOutputBuffer(encInfo, if (endOfStream) CODEC_DEQUEUE_TIMEOUT_US else 0L)
                    when {
                        outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                            resolvedOutputFormat = enc.outputFormat
                            idlePolls = 0
                        }
                        outIdx >= 0 -> {
                            idlePolls = 0
                            val isConfig = (encInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
                            val isEos = (encInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0
                            val outBuf = enc.getOutputBuffer(outIdx)
                            if (!isConfig && encInfo.size > 0 && outBuf != null && totalEncodedBytes + encInfo.size <= MAX_ENCODED_AAC_BYTES) {
                                outBuf.position(encInfo.offset)
                                outBuf.limit(encInfo.offset + encInfo.size)
                                val copy = ByteArray(encInfo.size)
                                outBuf.get(copy)
                                packets.add(EncodedAudioPacket(copy, encInfo.presentationTimeUs.coerceAtLeast(0L), encInfo.flags))
                                totalEncodedBytes += encInfo.size
                            }
                            enc.releaseOutputBuffer(outIdx, false)
                            if (isEos) return
                        }
                        else -> {
                            if (!endOfStream) return
                            idlePolls += 1
                        }
                    }
                }
            }

            fun feedStretchedPcmToEncoder(stretched: ShortArray) {
                val enc = ensureEncoder()
                var sampleOffset = 0
                var idleRetries = 0
                while (sampleOffset < stretched.size) {
                    if (Thread.currentThread().isInterrupted) {
                        throw CancellationException("Audio retimer interrupted")
                    }
                    val inIdx = enc.dequeueInputBuffer(CODEC_DEQUEUE_TIMEOUT_US)
                    if (inIdx < 0) {
                        idleRetries += 1
                        check(idleRetries < MAX_IDLE_POLL_ITERATIONS) {
                            "Audio encoder input buffer stalled while feeding retimed PCM"
                        }
                        drainEncoder(endOfStream = false)
                        continue
                    }
                    val inBuf = enc.getInputBuffer(inIdx)
                    if (inBuf == null) {
                        enc.queueInputBuffer(inIdx, 0, 0, computeAudioPtsUs(totalOutputPcmFrames, activeSampleRate), 0)
                        idleRetries += 1
                        check(idleRetries < MAX_IDLE_POLL_ITERATIONS) {
                            "Audio encoder returned null input buffer repeatedly"
                        }
                        continue
                    }
                    idleRetries = 0
                    inBuf.clear()
                    val maxSamples = (inBuf.capacity() / BYTES_PER_PCM16_SAMPLE)
                        .let { it - (it % activeChannels) }
                        .coerceAtLeast(activeChannels)
                    val count = (stretched.size - sampleOffset).coerceAtMost(maxSamples)
                    inBuf.order(ByteOrder.LITTLE_ENDIAN)
                    inBuf.asShortBuffer().put(stretched, sampleOffset, count)
                    val ptsUs = computeAudioPtsUs(totalOutputPcmFrames, activeSampleRate)
                    enc.queueInputBuffer(inIdx, 0, count * BYTES_PER_PCM16_SAMPLE, ptsUs, 0)
                    totalOutputPcmFrames += (count / activeChannels).toLong()
                    sampleOffset += count
                    drainEncoder(endOfStream = false)
                }
            }

            fun appendPcmBytes(buf: ByteBuffer, offset: Int, size: Int) {
                val sampleCount = size / BYTES_PER_PCM16_SAMPLE
                if (sampleCount <= 0) return
                buf.position(offset)
                buf.limit(offset + sampleCount * BYTES_PER_PCM16_SAMPLE)
                val decodeChunk = ShortArray(sampleCount)
                buf.slice().order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(decodeChunk)
                val stretcher = chunkStretcher ?: ChunkedAudioTimeStretcher(
                    sampleRateHz = activeSampleRate,
                    channels = activeChannels,
                    playbackSpeed = playbackSpeed,
                    onStretchedPcm = ::feedStretchedPcmToEncoder,
                ).also { chunkStretcher = it }
                stretcher.appendInterleaved(decodeChunk)
            }

            val decInfo = MediaCodec.BufferInfo()
            var inputDone = false
            var decodeDone = false
            var idleDecPolls = 0
            while (!decodeDone && idleDecPolls < MAX_IDLE_POLL_ITERATIONS) {
                if (Thread.currentThread().isInterrupted) {
                    throw CancellationException("Audio retimer interrupted")
                }
                if (!inputDone) {
                    val inIdx = decoder.dequeueInputBuffer(CODEC_DEQUEUE_TIMEOUT_US)
                    if (inIdx >= 0) {
                        val inBuf = decoder.getInputBuffer(inIdx)
                        val trackIndex = extractor.sampleTrackIndex
                        val sampleTime = extractor.sampleTime
                        if (inBuf == null || trackIndex < 0 || (trimEndUs != null && sampleTime > trimEndUs)) {
                            decoder.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            inputDone = true
                        } else {
                            inBuf.clear()
                            val readSize = extractor.readSampleData(inBuf, 0)
                            if (readSize < 0) {
                                decoder.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                                inputDone = true
                            } else {
                                // Clamp negative edit-list priming PTS (e.g. AAC -21333 us) to 0
                                // and queue a dedicated zero-byte EOS on the next iteration after
                                // extractor.advance() ends (safest across all Android MediaCodecs).
                                val safeSampleTime = sampleTime.coerceAtLeast(0L)
                                val extractorFlags = extractor.sampleFlags
                                if ((extractorFlags and MediaExtractor.SAMPLE_FLAG_ENCRYPTED) != 0) {
                                    Log.w(TAG, "Encrypted audio track unsupported for retiming: ${sourceFile.name}")
                                    return null
                                }
                                val codecFlags = if (
                                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                                    (extractorFlags and MediaExtractor.SAMPLE_FLAG_PARTIAL_FRAME) != 0
                                ) {
                                    MediaCodec.BUFFER_FLAG_PARTIAL_FRAME
                                } else {
                                    0
                                }
                                decoder.queueInputBuffer(inIdx, 0, readSize, safeSampleTime, codecFlags)
                                extractor.advance()
                            }
                        }
                    }
                }
                val outIdx = decoder.dequeueOutputBuffer(decInfo, CODEC_DEQUEUE_TIMEOUT_US)
                when {
                    outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        val fmt = decoder.outputFormat
                        val nextRate = if (fmt.containsKey(MediaFormat.KEY_SAMPLE_RATE)) {
                            fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE).coerceAtLeast(MIN_SAMPLE_RATE_HZ)
                        } else {
                            activeSampleRate
                        }
                        val nextChannels = if (fmt.containsKey(MediaFormat.KEY_CHANNEL_COUNT)) {
                            fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT).coerceIn(1, MAX_CHANNEL_COUNT)
                        } else {
                            activeChannels
                        }
                        if (nextRate != activeSampleRate || nextChannels != activeChannels) {
                            if (totalOutputPcmFrames > 0L || chunkStretcher != null) {
                                Log.w(
                                    TAG,
                                    "Mid-stream audio format change (${activeSampleRate}Hz/${activeChannels}ch -> " +
                                        "${nextRate}Hz/${nextChannels}ch) unsupported for retiming: ${sourceFile.name}",
                                )
                                return null
                            }
                            activeSampleRate = nextRate
                            activeChannels = nextChannels
                            encoder?.let { oldEnc ->
                                runCatching { oldEnc.stop() }
                                    .onFailure { Log.d(TAG, "Old audio encoder stop ignored: ${it.message}") }
                                runCatching { oldEnc.release() }
                                    .onFailure { Log.d(TAG, "Old audio encoder release ignored: ${it.message}") }
                                encoder = null
                            }
                        }
                        idleDecPolls = 0
                    }
                    outIdx >= 0 -> {
                        idleDecPolls = 0
                        val outBuf = decoder.getOutputBuffer(outIdx)
                        val inRange = decInfo.presentationTimeUs >= trimStartUs &&
                            (trimEndUs == null || decInfo.presentationTimeUs <= trimEndUs)
                        if (outBuf != null && decInfo.size > 0 && inRange) {
                            appendPcmBytes(outBuf, decInfo.offset, decInfo.size)
                        }
                        val isEos = (decInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0
                        decoder.releaseOutputBuffer(outIdx, false)
                        if (isEos) {
                            decodeDone = true
                        }
                    }
                    else -> idleDecPolls += 1
                }
            }

            chunkStretcher?.finish()
            val activeEncoder = encoder
            if (activeEncoder != null) {
                var eosQueued = false
                var eosPolls = 0
                while (!eosQueued && eosPolls < MAX_IDLE_POLL_ITERATIONS) {
                    if (Thread.currentThread().isInterrupted) {
                        throw CancellationException("Audio retimer interrupted")
                    }
                    val inIdx = activeEncoder.dequeueInputBuffer(CODEC_DEQUEUE_TIMEOUT_US)
                    if (inIdx >= 0) {
                        val eosPts = computeAudioPtsUs(totalOutputPcmFrames, activeSampleRate)
                        activeEncoder.queueInputBuffer(inIdx, 0, 0, eosPts, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                        eosQueued = true
                    } else {
                        drainEncoder(endOfStream = false)
                        eosPolls += 1
                    }
                }
                drainEncoder(endOfStream = true)
            }

            val finalFormat = resolvedOutputFormat ?: return null
            if (packets.isEmpty()) return null
            Log.i(
                TAG,
                "Retimed ${sourceFile.name}: $inputMime -> AAC ${activeSampleRate}Hz/${activeChannels}ch speed=$playbackSpeed outFrames=$totalOutputPcmFrames packets=${packets.size}",
            )
            return BufferedRetimedAudioFeed(finalFormat, packets)
        } catch (err: CancellationException) {
            throw err
        } catch (err: Exception) {
            Log.w(TAG, "Custom-speed audio retiming skipped for ${sourceFile.name}: ${err.message}", err)
            return null
        } finally {
            runCatching { chunkStretcher?.close() }
                .onFailure { Log.d(TAG, "Audio stretch session close ignored: ${it.message}") }
            runCatching { decoder?.stop() }
                .onFailure { Log.d(TAG, "Audio decoder stop ignored: ${it.message}") }
            runCatching { decoder?.release() }
                .onFailure { Log.d(TAG, "Audio decoder release ignored: ${it.message}") }
            runCatching { encoder?.stop() }
                .onFailure { Log.d(TAG, "Audio encoder stop ignored: ${it.message}") }
            runCatching { encoder?.release() }
                .onFailure { Log.d(TAG, "Audio encoder release ignored: ${it.message}") }
            runCatching { extractor.release() }
                .onFailure { Log.d(TAG, "Audio extractor release ignored: ${it.message}") }
        }
    }

    private class BufferedRetimedAudioFeed(
        override val format: MediaFormat,
        private val packets: List<EncodedAudioPacket>,
    ) : VideoAudioMuxFeed {
        private var cursor = 0
        private var lastWrittenPtsUs = -1L
        private var closed = false
        private val bufferInfo = MediaCodec.BufferInfo()

        override fun muxUpTo(state: VideoRecordingSession.ActiveRecordingState, maxVideoPtsUs: Long) {
            if (closed || !state.muxerStarted || state.audioMuxerTrackIndex < 0) return
            while (cursor < packets.size && packets[cursor].ptsUs <= maxVideoPtsUs) {
                writePacket(state, packets[cursor])
                cursor += 1
            }
        }

        override fun muxRemaining(state: VideoRecordingSession.ActiveRecordingState) {
            if (closed || !state.muxerStarted || state.audioMuxerTrackIndex < 0) return
            while (cursor < packets.size) {
                writePacket(state, packets[cursor])
                cursor += 1
            }
        }

        private fun writePacket(state: VideoRecordingSession.ActiveRecordingState, pkt: EncodedAudioPacket) {
            val safePts = if (lastWrittenPtsUs >= 0L && pkt.ptsUs <= lastWrittenPtsUs) {
                lastWrittenPtsUs + 1L
            } else {
                pkt.ptsUs
            }
            val direct = ByteBuffer.wrap(pkt.bytes)
            bufferInfo.set(0, pkt.bytes.size, safePts, pkt.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME)
            synchronized(state.muxerLock) {
                if (state.muxerStarted && state.audioMuxerTrackIndex >= 0) {
                    runCatching {
                        state.muxer?.writeSampleData(state.audioMuxerTrackIndex, direct, bufferInfo)
                        lastWrittenPtsUs = safePts
                    }.onFailure { err ->
                        Log.w(TAG, "Retimed audio packet mux skipped: ${err.message}")
                    }
                }
            }
        }

        override fun close() {
            closed = true
        }
    }
}
