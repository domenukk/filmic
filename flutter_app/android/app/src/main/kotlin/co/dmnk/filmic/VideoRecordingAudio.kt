package co.dmnk.filmic

import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaRecorder
import android.os.Build
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.abs
import kotlin.math.sqrt

/** Strongly-typed wire values for [CameraArg.AUDIO_INPUT_MODE]. */
internal enum class AudioInputModeWire(val wire: String) {
    STANDARD("standard"),
    UNPROCESSED("unprocessed");

    companion object {
        fun fromWireOrDefault(raw: String?): AudioInputModeWire =
            entries.firstOrNull { it.wire == raw } ?: STANDARD
    }
}

/**
 * Sample-accurate monotonic audio PTS clock anchored to the same `elapsedRealtimeNanos` origin as
 * video recording (`anchorOffsetUs + submittedSampleFrames * 1_000_000L / sampleRateHz`).
 *
 * Eliminates cumulative per-chunk integer truncation drift, OS scheduler wakeup jitter, and
 * overlapping/backwards AAC presentation timestamps.
 */
internal class AudioPresentationClock(
    val recordingOriginNanos: Long,
    val sampleRateHz: Int = VideoRecordingAudio.AUDIO_SAMPLE_RATE,
    channelCount: Int = VideoRecordingAudio.AUDIO_CHANNEL_COUNT,
    bytesPerSample: Int = VideoRecordingAudio.PCM_16BIT_BYTES_PER_SAMPLE,
) {
    private val safeSampleRate = sampleRateHz.coerceAtLeast(1)
    val bytesPerFrame: Int = (channelCount.coerceAtLeast(1) * bytesPerSample.coerceAtLeast(1))
    private var anchorOffsetUs: Long = UNANCHORED_OFFSET_US
    private var submittedSampleFrames: Long = 0L
    private var lastSubmittedPtsUs: Long = NO_AUDIO_PTS_US

    /** Whole PCM sample-frame byte count within [availableBytes]. */
    @Synchronized
    fun alignToFrameBytes(availableBytes: Int): Int {
        val positive = availableBytes.coerceAtLeast(0)
        return positive - (positive % bytesPerFrame)
    }

    /**
     * Computes the strictly increasing PTS (µs) for a PCM chunk of [writtenBytes] whose blocking
     * `AudioRecord.read` completed at [readCompletedNanos] (in `elapsedRealtimeNanos`), advancing
     * the cumulative sample-frame counter atomically.
     */
    @Synchronized
    fun nextChunkPtsUs(writtenBytes: Int, readCompletedNanos: Long): Long {
        val alignedBytes = alignToFrameBytes(writtenBytes)
        val chunkFrames = (alignedBytes / bytesPerFrame).toLong()
        if (chunkFrames <= 0L) {
            return lastSubmittedPtsUs.coerceAtLeast(0L)
        }
        if (anchorOffsetUs == UNANCHORED_OFFSET_US) {
            val chunkDurationNanos = (chunkFrames * NANOS_PER_SECOND) / safeSampleRate.toLong()
            val firstSampleNanos = readCompletedNanos - chunkDurationNanos
            anchorOffsetUs = ((firstSampleNanos - recordingOriginNanos).coerceAtLeast(0L)) / NANOS_PER_MICRO
        }
        val samplePtsUs = anchorOffsetUs + (submittedSampleFrames * MICROS_PER_SECOND) / safeSampleRate.toLong()
        val monotonicPtsUs = if (lastSubmittedPtsUs == NO_AUDIO_PTS_US) {
            samplePtsUs
        } else {
            maxOf(samplePtsUs, lastSubmittedPtsUs + MIN_PTS_STEP_US)
        }
        submittedSampleFrames += chunkFrames
        lastSubmittedPtsUs = monotonicPtsUs
        return monotonicPtsUs
    }

    /** Exact presentation timestamp (µs) at the end of the last submitted PCM sample for AAC EOS. */
    @Synchronized
    fun endOfStreamPtsUs(): Long {
        if (anchorOffsetUs == UNANCHORED_OFFSET_US || lastSubmittedPtsUs == NO_AUDIO_PTS_US) {
            return 0L
        }
        val exactEndUs = anchorOffsetUs + (submittedSampleFrames * MICROS_PER_SECOND) / safeSampleRate.toLong()
        return maxOf(exactEndUs, lastSubmittedPtsUs + MIN_PTS_STEP_US)
    }

    @Synchronized
    fun submittedFrames(): Long = submittedSampleFrames

    @Synchronized
    fun lastPtsUs(): Long = lastSubmittedPtsUs

    companion object {
        const val NO_AUDIO_PTS_US = -1L
        private const val UNANCHORED_OFFSET_US = Long.MIN_VALUE
        private const val MICROS_PER_SECOND = 1_000_000L
        private const val NANOS_PER_SECOND = 1_000_000_000L
        private const val NANOS_PER_MICRO = 1_000L
        private const val MIN_PTS_STEP_US = 1L
    }
}

/**
 * Audio recording and AAC-LC encoding pipeline for [VideoRecordingSession].
 *
 * Configures [AudioRecord] (PCM 16-bit, 48 kHz mono) and [MediaCodec] (AAC-LC), stamps PCM frames
 * with sample-accurate PTS aligned to the video `elapsedRealtimeNanos` origin, signals clean AAC
 * EOS on stop, and guarantees strictly monotonic muxer output timestamps.
 */
internal object VideoRecordingAudio {
    private const val TAG = "FilmicVideoAudio"
    private const val AUDIO_THREAD_NAME = "FilmicAudioRecorder"

    const val AUDIO_SAMPLE_RATE = 48_000
    const val AUDIO_CHANNEL_COUNT = 1
    const val PCM_16BIT_BYTES_PER_SAMPLE = 2
    const val AUDIO_BIT_RATE = 128_000
    const val AUDIO_PCM_CHUNK_BYTES = 2048
    const val AUDIO_MAX_INPUT_BYTES = 16384
    const val AUDIO_FORMAT_PRIME_RETRIES = 15
    const val AUDIO_PRIME_TIMEOUT_US = 10_000L
    const val AUDIO_CHUNK_DURATION_US = 21_333L
    const val AUDIO_DRAIN_MAX_LOOPS = 16
    const val AUDIO_EOS_DRAIN_MAX_LOOPS = 48
    const val AUDIO_EOS_INPUT_MAX_RETRIES = 10
    const val AUDIO_THREAD_JOIN_TIMEOUT_MS = 400L
    private const val CODEC_TIMEOUT_US = 15_000L
    private const val PRIME_SENTINEL_PTS_US = 0L
    private const val EOS_RETRY_SLEEP_MS = 4L
    private const val AUDIO_ZERO_READ_SLEEP_MS = 5L
    private const val MIN_PTS_STEP_US = 1L
    private const val PCM16_FULL_SCALE = 32_768.0
    private const val LOW_32_MASK = 0xFFFF_FFFFL

    /** Lock-free packed `(rmsLinear: f32 << 32 | peakLinear: f32)` updated on every live PCM chunk. */
    private val packedLiveAmplitude = AtomicLong(0L)

    /** Zero-allocation RMS & peak linear amplitude (`0.0..=1.0`) delegated to Rust `yuv-log`. */
    internal fun computePcm16Amplitude(pcm: ByteArray, length: Int): Pair<Float, Float> {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.computePcm16AmplitudeNative(pcm, length)
        return pair[0] to pair[1]
    }

    internal fun publishLiveAmplitude(rmsLinear: Float, peakLinear: Float) {
        val rmsBits = rmsLinear.coerceIn(0f, 1f).toRawBits().toLong() and LOW_32_MASK
        val peakBits = peakLinear.coerceIn(0f, 1f).toRawBits().toLong() and LOW_32_MASK
        packedLiveAmplitude.set((rmsBits shl 32) or peakBits)
    }

    internal fun resetLiveAmplitude() {
        packedLiveAmplitude.set(0L)
    }

    internal fun latestLiveAmplitude(): Pair<Double, Double> {
        val packed = packedLiveAmplitude.get()
        val rms = Float.fromBits((packed ushr 32).toInt()).toDouble()
        val peak = Float.fromBits((packed and LOW_32_MASK).toInt()).toDouble()
        return rms to peak
    }

    /** Enforces non-negative strictly increasing AAC muxer timestamps with zero backwards/duplicate PTS. */
    internal fun normalizeMuxedAudioPtsUs(rawPtsUs: Long, lastMuxedPtsUs: Long): Long {
        val clamped = rawPtsUs.coerceAtLeast(0L)
        return if (lastMuxedPtsUs < 0L) {
            clamped
        } else {
            maxOf(clamped, lastMuxedPtsUs + MIN_PTS_STEP_US)
        }
    }

    /** Selects `MediaRecorder.AudioSource.UNPROCESSED` (API 24+) when requested, else `CAMCORDER`. */
    internal fun resolvePreferredAudioSource(unprocessedAudio: Boolean, apiLevel: Int): Int =
        if (unprocessedAudio && apiLevel >= Build.VERSION_CODES.N) {
            MediaRecorder.AudioSource.UNPROCESSED
        } else {
            MediaRecorder.AudioSource.CAMCORDER
        }

    fun tryCreateAudioPipeline(
        unprocessedAudio: Boolean = false,
    ): Triple<AudioRecord, MediaCodec, MediaFormat?>? {
        var record: AudioRecord? = null
        var codec: MediaCodec? = null
        try {
            val minBuf = AudioRecord.getMinBufferSize(
                AUDIO_SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
            )
            if (minBuf <= 0) {
                return null
            }
            val bufferSize = maxOf(minBuf * 2, AUDIO_PCM_CHUNK_BYTES * 4)
            val preferredSource = resolvePreferredAudioSource(unprocessedAudio, Build.VERSION.SDK_INT)
            record = try {
                AudioRecord(
                    preferredSource,
                    AUDIO_SAMPLE_RATE,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    bufferSize,
                )
            } catch (err: SecurityException) {
                Log.w(TAG, "RECORD_AUDIO permission not granted: ${err.message}")
                return null
            }
            if (record.state != AudioRecord.STATE_INITIALIZED &&
                preferredSource != MediaRecorder.AudioSource.CAMCORDER
            ) {
                Log.w(TAG, "AudioSource.UNPROCESSED failed init; falling back to CAMCORDER")
                record.release()
                record = try {
                    AudioRecord(
                        MediaRecorder.AudioSource.CAMCORDER,
                        AUDIO_SAMPLE_RATE,
                        AudioFormat.CHANNEL_IN_MONO,
                        AudioFormat.ENCODING_PCM_16BIT,
                        bufferSize,
                    )
                } catch (err: SecurityException) {
                    Log.w(TAG, "RECORD_AUDIO permission not granted on fallback: ${err.message}")
                    return null
                }
            }
            if (record.state != AudioRecord.STATE_INITIALIZED) {
                record.release()
                return null
            }
            val format = MediaFormat.createAudioFormat(
                MediaFormat.MIMETYPE_AUDIO_AAC,
                AUDIO_SAMPLE_RATE,
                AUDIO_CHANNEL_COUNT,
            ).apply {
                setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
                setInteger(MediaFormat.KEY_BIT_RATE, AUDIO_BIT_RATE)
                setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, AUDIO_MAX_INPUT_BYTES)
            }
            codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val trackFormat = primeAacOutputFormat(codec)
            record.startRecording()
            return Triple(record, codec, trackFormat)
        } catch (err: Exception) {
            Log.w(TAG, "Audio AAC pipeline unavailable; recording video without audio: ${err.message}")
            runCatching { record?.stop() }.onFailure { Log.d(TAG, "AudioRecord stop ignored: ${it.message}") }
            runCatching { record?.release() }.onFailure { Log.d(TAG, "AudioRecord release ignored: ${it.message}") }
            runCatching { codec?.stop() }.onFailure { Log.d(TAG, "AudioCodec stop ignored: ${it.message}") }
            runCatching { codec?.release() }.onFailure { Log.d(TAG, "AudioCodec release ignored: ${it.message}") }
            return null
        }
    }

    /**
     * Primes the AAC encoder so `outputFormat` (containing `csd-0`) is ready before `MediaMuxer.start`,
     * draining and discarding the silent prime access unit so live microphone PTS starts cleanly at `0`.
     */
    private fun primeAacOutputFormat(codec: MediaCodec): MediaFormat? {
        val inIdx = codec.dequeueInputBuffer(CODEC_TIMEOUT_US)
        if (inIdx >= 0) {
            queuePcmInputBuffer(
                codec = codec,
                inIdx = inIdx,
                pcm = ByteArray(AUDIO_PCM_CHUNK_BYTES),
                length = AUDIO_PCM_CHUNK_BYTES,
                ptsUs = PRIME_SENTINEL_PTS_US,
            )
        }
        var trackFormat: MediaFormat? = null
        var discardedPrimeData = false
        val info = MediaCodec.BufferInfo()
        for (attempt in 0 until AUDIO_FORMAT_PRIME_RETRIES) {
            val outIdx = codec.dequeueOutputBuffer(info, AUDIO_PRIME_TIMEOUT_US)
            if (outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                trackFormat = codec.outputFormat
            } else if (outIdx >= 0) {
                val isConfig = (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
                codec.releaseOutputBuffer(outIdx, false)
                if (trackFormat == null) {
                    trackFormat = runCatching { codec.outputFormat }
                        .onFailure { err -> Log.w(TAG, "Audio prime outputFormat read failed: ${err.message}", err) }
                        .getOrNull()
                }
                if (!isConfig) {
                    discardedPrimeData = true
                    break
                }
            } else if (trackFormat != null) {
                break
            }
        }
        if (discardedPrimeData) {
            runCatching { codec.flush() }
                .onFailure { Log.d(TAG, "Post-prime AAC flush skipped: ${it.message}") }
            runCatching { codec.start() }
                .onFailure { Log.d(TAG, "Post-prime AAC restart not needed: ${it.message}") }
        }
        return trackFormat
    }

    private fun queuePcmInputBuffer(
        codec: MediaCodec,
        inIdx: Int,
        pcm: ByteArray,
        length: Int,
        ptsUs: Long,
        frameAlignBytes: Int = AUDIO_CHANNEL_COUNT * PCM_16BIT_BYTES_PER_SAMPLE,
    ): Int {
        val inBuf = codec.getInputBuffer(inIdx) ?: return 0
        inBuf.clear()
        val rawToWrite = length.coerceAtMost(inBuf.remaining()).coerceAtLeast(0)
        val alignedToWrite = rawToWrite - (rawToWrite % frameAlignBytes.coerceAtLeast(1))
        if (alignedToWrite <= 0) {
            codec.queueInputBuffer(inIdx, 0, 0, ptsUs.coerceAtLeast(0L), 0)
            return 0
        }
        inBuf.put(pcm, 0, alignedToWrite)
        codec.queueInputBuffer(inIdx, 0, alignedToWrite, ptsUs.coerceAtLeast(0L), 0)
        return alignedToWrite
    }

    fun startAudioRecordLoop(
        state: VideoRecordingSession.ActiveRecordingState,
        audioRecord: AudioRecord,
        audioCodec: MediaCodec,
    ): Thread {
        val audioClock = state.audioClock ?: AudioPresentationClock(state.startedElapsedNanos).also {
            state.audioClock = it
        }
        return Thread(
            {
                val pcmBuf = ByteArray(AUDIO_PCM_CHUNK_BYTES)
                try {
                    while (state.running.get()) {
                        val readBytes = try {
                            audioRecord.read(pcmBuf, 0, pcmBuf.size)
                        } catch (err: Exception) {
                            Log.w(TAG, "AudioRecord.read failed: ${err.message}")
                            break
                        }
                        if (readBytes < 0) {
                            Log.w(TAG, "AudioRecord.read returned error code $readBytes; stopping audio loop")
                            break
                        }
                        if (readBytes == 0) {
                            try {
                                Thread.sleep(AUDIO_ZERO_READ_SLEEP_MS)
                            } catch (err: InterruptedException) {
                                Log.d(TAG, "Audio zero-read sleep interrupted: ${err.message}")
                                Thread.currentThread().interrupt()
                                break
                            }
                            continue
                        }
                        runCatching { computePcm16Amplitude(pcmBuf, readBytes) }
                            .onSuccess { (rms, peak) -> publishLiveAmplitude(rms, peak) }
                            .onFailure { err -> Log.d(TAG, "PCM amplitude metering skipped: ${err.message}") }
                        val readCompletedNanos = SystemClock.elapsedRealtimeNanos()
                        var audioCodecExited = false
                        synchronized(state.audioCodecLock) {
                            if (state.running.get()) {
                                try {
                                    encodePcmChunkLocked(
                                        state = state,
                                        audioCodec = audioCodec,
                                        audioClock = audioClock,
                                        pcmBuf = pcmBuf,
                                        readBytes = readBytes,
                                        readCompletedNanos = readCompletedNanos,
                                    )
                                    drainAudioCodecLocked(state, audioCodec, endOfStream = false)
                                } catch (err: IllegalStateException) {
                                    Log.w(TAG, "Audio encoder exited Executing state; stopping loop: ${err.message}")
                                    audioCodecExited = true
                                } catch (err: Exception) {
                                    Log.w(TAG, "Audio frame encode skipped: ${err.message}")
                                }
                            }
                        }
                        if (audioCodecExited) {
                            break
                        }
                    }
                } finally {
                    resetLiveAmplitude()
                }
            },
            AUDIO_THREAD_NAME,
        ).apply {
            isDaemon = true
            start()
        }
    }

    private fun encodePcmChunkLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        audioCodec: MediaCodec,
        audioClock: AudioPresentationClock,
        pcmBuf: ByteArray,
        readBytes: Int,
        readCompletedNanos: Long,
    ) {
        val alignedTotal = audioClock.alignToFrameBytes(readBytes)
        if (alignedTotal <= 0) {
            return
        }
        val inIdx = audioCodec.dequeueInputBuffer(AUDIO_PRIME_TIMEOUT_US)
        if (inIdx < 0) {
            return
        }
        val inBuf = audioCodec.getInputBuffer(inIdx)
        if (inBuf == null) {
            audioCodec.queueInputBuffer(inIdx, 0, 0, state.lastAudioPtsUs.coerceAtLeast(0L), 0)
            return
        }
        inBuf.clear()
        val writableBytes = audioClock.alignToFrameBytes(alignedTotal.coerceAtMost(inBuf.remaining()))
        if (writableBytes <= 0) {
            audioCodec.queueInputBuffer(inIdx, 0, 0, state.lastAudioPtsUs.coerceAtLeast(0L), 0)
            return
        }
        val ptsUs = audioClock.nextChunkPtsUs(writableBytes, readCompletedNanos)
        inBuf.put(pcmBuf, 0, writableBytes)
        audioCodec.queueInputBuffer(inIdx, 0, writableBytes, ptsUs, 0)
        state.lastAudioPtsUs = ptsUs
    }

    /** Queues a sample-accurate `BUFFER_FLAG_END_OF_STREAM` input buffer and drains remaining AAC packets. */
    fun signalEndOfStreamAndDrainLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        audioCodec: MediaCodec,
    ) {
        try {
            var eosInIdx = -1
            for (retry in 0 until AUDIO_EOS_INPUT_MAX_RETRIES) {
                drainAudioCodecLocked(state, audioCodec, endOfStream = false)
                eosInIdx = audioCodec.dequeueInputBuffer(AUDIO_PRIME_TIMEOUT_US)
                if (eosInIdx >= 0) {
                    break
                }
                try {
                    Thread.sleep(EOS_RETRY_SLEEP_MS)
                } catch (err: InterruptedException) {
                    Log.w(TAG, "Interrupted while acquiring audio EOS input buffer", err)
                    Thread.currentThread().interrupt()
                    break
                }
            }
            if (eosInIdx >= 0) {
                val eosPtsUs = state.audioClock?.endOfStreamPtsUs()
                    ?: if (state.lastAudioPtsUs >= 0L) state.lastAudioPtsUs + MIN_PTS_STEP_US else 0L
                audioCodec.queueInputBuffer(
                    eosInIdx,
                    0,
                    0,
                    eosPtsUs,
                    MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                )
            } else {
                Log.w(TAG, "Timed out acquiring AAC input buffer for BUFFER_FLAG_END_OF_STREAM")
            }
            drainAudioCodecLocked(state, audioCodec, endOfStream = true)
        } catch (err: Exception) {
            Log.w(TAG, "Finalizing AAC audio encoder failed: ${err.message}", err)
        }
    }

    fun drainAudioCodecLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        audioCodec: MediaCodec,
        endOfStream: Boolean,
    ) {
        val info = MediaCodec.BufferInfo()
        val timeoutUs = if (endOfStream) AUDIO_PRIME_TIMEOUT_US else 0L
        val maxLoops = if (endOfStream) AUDIO_EOS_DRAIN_MAX_LOOPS else AUDIO_DRAIN_MAX_LOOPS
        var emptyPolls = 0
        var loops = 0
        while (loops < maxLoops) {
            loops++
            val outIdx = try {
                audioCodec.dequeueOutputBuffer(info, timeoutUs)
            } catch (err: Exception) {
                Log.w(TAG, "Audio dequeueOutputBuffer failed: ${err.message}", err)
                break
            }
            if (outIdx == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!endOfStream) break
                emptyPolls += 1
                if (emptyPolls >= AUDIO_FORMAT_PRIME_RETRIES) break
                continue
            } else if (outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                emptyPolls = 0
                state.audioTrackFormat = runCatching { audioCodec.outputFormat }
                    .onFailure { err -> Log.w(TAG, "Audio drain outputFormat read failed: ${err.message}", err) }
                    .getOrNull()
                continue
            } else if (outIdx >= 0) {
                emptyPolls = 0
                try {
                    val outBuf = audioCodec.getOutputBuffer(outIdx)
                    val isConfig = (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
                    if (outBuf != null && !isConfig && info.size > 0) {
                        val safePtsUs = normalizeMuxedAudioPtsUs(info.presentationTimeUs, state.lastMuxedAudioPtsUs)
                        info.presentationTimeUs = safePtsUs
                        outBuf.position(info.offset)
                        outBuf.limit(info.offset + info.size)
                        synchronized(state.muxerLock) {
                            if (state.muxerStarted && state.audioMuxerTrackIndex >= 0) {
                                try {
                                    state.muxer?.writeSampleData(state.audioMuxerTrackIndex, outBuf, info)
                                    state.lastMuxedAudioPtsUs = safePtsUs
                                } catch (err: Exception) {
                                    Log.e(TAG, "Audio writeSampleData failed; stopping recording: ${err.message}", err)
                                    state.muxerError.compareAndSet(null, err)
                                    state.running.set(false)
                                }
                            }
                        }
                    }
                } finally {
                    runCatching { audioCodec.releaseOutputBuffer(outIdx, false) }
                        .onFailure { Log.d(TAG, "Audio releaseOutputBuffer ignored: ${it.message}") }
                }
                if (state.muxerError.get() != null || (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) {
                    break
                }
            } else {
                break
            }
        }
    }
}
