package co.dmnk.filmic

import android.media.Image
import android.media.MediaCodec
import android.util.Log
import java.nio.ByteBuffer

/**
 * Low-level [MediaCodec] input-plane marshaling, continuous hardware-Surface output draining, and
 * end-of-stream finalization for [VideoRecordingSession] (`S7`, `S7b`).
 */
internal object VideoRecordingCodec {
    private const val TAG = "FilmicVideoCodec"

    private const val PLANE_Y = 0
    private const val PLANE_U = 1
    private const val PLANE_V = 2
    private const val YUV420_BYTES_PER_PIXEL_NUMERATOR = 3
    private const val YUV420_BYTES_PER_PIXEL_DENOMINATOR = 2

    private const val CODEC_TIMEOUT_US = 15_000L
    private const val SURFACE_DRAIN_POLL_TIMEOUT_US = 10_000L
    private const val MAX_CONSECUTIVE_DRAIN_RETRIES = 64
    private const val INFO_OUTPUT_BUFFERS_CHANGED_LEGACY = -3
    private const val MICROS_PER_SECOND = 1_000_000L
    private const val MICROS_PER_MILLI = 1_000L
    internal const val NANOS_PER_MICRO = 1_000L
    private const val MAX_EOS_INPUT_BUFFER_RETRIES = 10
    private const val DRAIN_EOS_SLEEP_MS = 5L
    private const val MIN_PTS_STEP_US = 1L

    fun drainSurfaceEncoderLoop(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
    ) {
        while (state.running.get()) {
            try {
                synchronized(state.codecLock) {
                    if (!state.running.get()) {
                        return
                    }
                    drainEncoderLocked(
                        state = state,
                        codec = codec,
                        endOfStream = false,
                        initialTimeoutUs = SURFACE_DRAIN_POLL_TIMEOUT_US,
                    )
                    state.stats.maybeLog(state)
                }
            } catch (err: IllegalStateException) {
                if (!state.running.get()) {
                    return
                }
                state.running.set(false)
                Log.w(TAG, "Surface encoder exited Executing state; stopping drain loop: ${err.message}", err)
                return
            } catch (err: Exception) {
                if (!state.running.get()) {
                    return
                }
                Log.w(TAG, "Surface encoder drain iteration failed: ${err.message}", err)
            }
        }
    }

    fun queueImageFrameLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        ptsUs: Long,
        writePlanes: (Image, Int, Int, Boolean) -> Boolean,
    ): VideoRecordingSession.ImageQueueResult {
        val encodedBefore = state.encodedFrames.get()
        val droppedBefore = state.droppedFrames.get()
        queueVideoFrameIntoCodecLocked(
            state = state,
            codec = codec,
            ptsUs = ptsUs,
            encodeIntoPlanes = writePlanes,
            encodeIntoByteBuffer = { _, _, _, _, _ -> 0 },
        )
        return when {
            state.encodedFrames.get() > encodedBefore -> VideoRecordingSession.ImageQueueResult.QUEUED
            state.droppedFrames.get() > droppedBefore -> {
                state.droppedFrames.decrementAndGet()
                VideoRecordingSession.ImageQueueResult.NO_INPUT_BUFFER
            }
            else -> VideoRecordingSession.ImageQueueResult.WRITE_FAILED
        }
    }

    fun queueScratchFrameLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        ptsUs: Long,
    ) {
        queueVideoFrameIntoCodecLocked(
            state = state,
            codec = codec,
            ptsUs = ptsUs,
            encodeIntoPlanes = { img, dstWidth, dstHeight, useP010Image ->
                val yPlane = img.planes[PLANE_Y]
                val uPlane = img.planes[PLANE_U]
                val vPlane = if (img.planes.size >= 3) img.planes[PLANE_V] else null
                val pixelStartNs = System.nanoTime()
                val encoded = FilmicNativePreviewBridge.encodeScratchToYuvPlanes(
                    dstWidth = dstWidth,
                    dstHeight = dstHeight,
                    is10BitLog = useP010Image,
                    yBuf = yPlane.buffer,
                    yRowStride = yPlane.rowStride,
                    yPixelStride = yPlane.pixelStride,
                    uBuf = uPlane.buffer,
                    uRowStride = uPlane.rowStride,
                    uPixelStride = uPlane.pixelStride,
                    vBuf = vPlane?.buffer,
                    vRowStride = vPlane?.rowStride ?: uPlane.rowStride,
                    vPixelStride = vPlane?.pixelStride ?: uPlane.pixelStride,
                )
                state.stats.recordPixelWork(System.nanoTime() - pixelStartNs)
                encoded
            },
            encodeIntoByteBuffer = { inputBuf, dstWidth, dstHeight, expectedBytes, useP010Buf ->
                copyBytesToInputBuffer(
                    inputBuf,
                    FilmicNativePreviewBridge.encodeScratchToYuvByteArray(
                        dstWidth = dstWidth,
                        dstHeight = dstHeight,
                        expectedBytes = expectedBytes,
                        is10BitLog = useP010Buf,
                    ),
                )
            },
        )
    }

    fun queueRgbFrameLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        srcWidth: Int,
        srcHeight: Int,
        rgbBytes: ByteArray,
        ptsUs: Long,
    ) {
        queueVideoFrameIntoCodecLocked(
            state = state,
            codec = codec,
            ptsUs = ptsUs,
            encodeIntoPlanes = { img, dstWidth, dstHeight, useP010Image ->
                encodeRgbToImagePlanes(
                    inputImage = img,
                    dstWidth = dstWidth,
                    dstHeight = dstHeight,
                    srcWidth = srcWidth,
                    srcHeight = srcHeight,
                    rgbBytes = rgbBytes,
                    is10BitLog = useP010Image,
                )
            },
            encodeIntoByteBuffer = { inputBuf, dstWidth, dstHeight, expectedBytes, useP010Buf ->
                encodeRgbToByteBuffer(
                    inputBuf = inputBuf,
                    dstWidth = dstWidth,
                    dstHeight = dstHeight,
                    srcWidth = srcWidth,
                    srcHeight = srcHeight,
                    rgbBytes = rgbBytes,
                    expectedBytes = expectedBytes,
                    is10BitLog = useP010Buf,
                )
            },
        )
    }

    private fun copyBytesToInputBuffer(inputBuf: ByteBuffer, yuv: ByteArray): Int {
        inputBuf.clear()
        val toWrite = yuv.size.coerceAtMost(inputBuf.remaining())
        inputBuf.put(yuv, 0, toWrite)
        return toWrite
    }

    private fun queueVideoFrameIntoCodecLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        ptsUs: Long,
        encodeIntoPlanes: (Image, Int, Int, Boolean) -> Boolean,
        encodeIntoByteBuffer: (ByteBuffer, Int, Int, Int, Boolean) -> Int,
    ) {
        val inputIndex = codec.dequeueInputBuffer(CODEC_TIMEOUT_US)
        if (inputIndex < 0) {
            state.droppedFrames.incrementAndGet()
            return
        }
        val dstWidth = state.encodeWidth
        val dstHeight = state.encodeHeight
        val yuv420Bytes =
            dstWidth * dstHeight * YUV420_BYTES_PER_PIXEL_NUMERATOR / YUV420_BYTES_PER_PIXEL_DENOMINATOR
        var queued = false
        try {
            val inputImage = runCatching { codec.getInputImage(inputIndex) }
                .onFailure { err -> Log.d(TAG, "getInputImage($inputIndex) unavailable: ${err.message}") }
                .getOrNull()
            if (inputImage != null) {
                val encodedOk = inputImage.use { img ->
                    // CPU-staged frames come from 8-bit SDR YUV_420_888; never inflate via <<2 to P010.
                    encodeIntoPlanes(img, dstWidth, dstHeight, false)
                }
                if (!encodedOk) {
                    return
                }
                val bufCap = runCatching { codec.getInputBuffer(inputIndex)?.capacity() }
                    .onFailure { err -> Log.w(TAG, "getInputBuffer($inputIndex) capacity query failed: ${err.message}", err) }
                    .getOrNull()
                val queuedBytes = bufCap ?: yuv420Bytes
                codec.queueInputBuffer(inputIndex, 0, queuedBytes, ptsUs, 0)
                queued = true
                state.encodedFrames.incrementAndGet()
                return
            }

            val inputBuf = codec.getInputBuffer(inputIndex)
            if (inputBuf != null) {
                val expectedBytes = yuv420Bytes.coerceAtMost(inputBuf.capacity())
                val writtenBytes = encodeIntoByteBuffer(
                    inputBuf,
                    dstWidth,
                    dstHeight,
                    expectedBytes,
                    false,
                )
                if (writtenBytes > 0) {
                    codec.queueInputBuffer(inputIndex, 0, writtenBytes, ptsUs, 0)
                    queued = true
                    state.encodedFrames.incrementAndGet()
                }
            }
        } finally {
            if (!queued) {
                runCatching { codec.queueInputBuffer(inputIndex, 0, 0, ptsUs, 0) }
                    .onFailure { Log.d(TAG, "Empty queueInputBuffer release ignored: ${it.message}") }
            }
        }
    }

    private fun encodeRgbToImagePlanes(
        inputImage: Image,
        dstWidth: Int,
        dstHeight: Int,
        srcWidth: Int,
        srcHeight: Int,
        rgbBytes: ByteArray,
        is10BitLog: Boolean,
    ): Boolean {
        val yPlane = inputImage.planes[PLANE_Y]
        val uPlane = inputImage.planes[PLANE_U]
        val vPlane = if (inputImage.planes.size >= 3) inputImage.planes[PLANE_V] else null
        return FilmicNativePreviewBridge.encodeRgbToYuvPlanes(
            rgbBytes = rgbBytes,
            srcWidth = srcWidth,
            srcHeight = srcHeight,
            dstWidth = dstWidth,
            dstHeight = dstHeight,
            is10BitLog = is10BitLog,
            yBuf = yPlane.buffer,
            yRowStride = yPlane.rowStride,
            yPixelStride = yPlane.pixelStride,
            uBuf = uPlane.buffer,
            uRowStride = uPlane.rowStride,
            uPixelStride = uPlane.pixelStride,
            vBuf = vPlane?.buffer,
            vRowStride = vPlane?.rowStride ?: uPlane.rowStride,
            vPixelStride = vPlane?.pixelStride ?: uPlane.pixelStride,
        )
    }

    private fun encodeRgbToByteBuffer(
        inputBuf: ByteBuffer,
        dstWidth: Int,
        dstHeight: Int,
        srcWidth: Int,
        srcHeight: Int,
        rgbBytes: ByteArray,
        expectedBytes: Int,
        is10BitLog: Boolean,
    ): Int = copyBytesToInputBuffer(
        inputBuf,
        FilmicNativePreviewBridge.encodeRgbToYuvByteArray(
            rgbBytes = rgbBytes,
            srcWidth = srcWidth,
            srcHeight = srcHeight,
            dstWidth = dstWidth,
            dstHeight = dstHeight,
            expectedBytes = expectedBytes,
            is10BitLog = is10BitLog,
        ),
    )

    fun drainAndFinalizeCodec(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        durationMs: Int,
    ) {
        try {
            if (state.inputSurface == null) {
                val fallbackPoster = state.latestPosterRgb.get() ?: state.firstPosterRgb.get()
                if (state.encodedFrames.get() == 0 && fallbackPoster != null) {
                    queueRgbFrameLocked(
                        state,
                        codec,
                        fallbackPoster.width,
                        fallbackPoster.height,
                        fallbackPoster.rgbBytes,
                        0L,
                    )
                    queueRgbFrameLocked(
                        state,
                        codec,
                        fallbackPoster.width,
                        fallbackPoster.height,
                        fallbackPoster.rgbBytes,
                        durationMs.toLong() * MICROS_PER_MILLI,
                    )
                }
                var eosIndex = -1
                for (retry in 0 until MAX_EOS_INPUT_BUFFER_RETRIES) {
                    eosIndex = codec.dequeueInputBuffer(CODEC_TIMEOUT_US)
                    if (eosIndex >= 0) break
                    try {
                        Thread.sleep(DRAIN_EOS_SLEEP_MS)
                    } catch (err: InterruptedException) {
                        Log.w(TAG, "Interrupted while waiting for EOS input buffer", err)
                        Thread.currentThread().interrupt()
                        break
                    }
                }
                if (eosIndex >= 0) {
                    val frameStepUs = MICROS_PER_SECOND / state.fps.coerceAtLeast(1).toLong()
                    val eosPts = (state.lastPtsUs.coerceAtLeast(0L) + frameStepUs)
                        .coerceAtLeast(durationMs.toLong() * MICROS_PER_MILLI)
                    codec.queueInputBuffer(
                        eosIndex,
                        0,
                        0,
                        eosPts,
                        MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                    )
                } else {
                    Log.w(TAG, "Timed out waiting for input buffer to queue BUFFER_FLAG_END_OF_STREAM")
                }
                drainEncoderLocked(state, codec, endOfStream = true)
            } else {
                codec.signalEndOfInputStream()
                drainEncoderLocked(state, codec, endOfStream = true)
            }
        } catch (err: Exception) {
            Log.w(TAG, "Finalizing video encoder: ${err.message}", err)
        }
    }

    fun drainEncoderLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        endOfStream: Boolean,
        initialTimeoutUs: Long = 0L,
    ) {
        val bufferInfo = MediaCodec.BufferInfo()
        var firstPoll = true
        var consecutiveRetries = 0
        while (consecutiveRetries < MAX_CONSECUTIVE_DRAIN_RETRIES) {
            val timeoutUs = when {
                endOfStream -> CODEC_TIMEOUT_US
                firstPoll -> initialTimeoutUs
                else -> 0L
            }
            firstPoll = false
            val outIndex = codec.dequeueOutputBuffer(bufferInfo, timeoutUs)
            if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (endOfStream) {
                    consecutiveRetries++
                    try {
                        Thread.sleep(DRAIN_EOS_SLEEP_MS)
                    } catch (err: InterruptedException) {
                        Log.w(TAG, "Interrupted while draining encoder EOS output buffers", err)
                        Thread.currentThread().interrupt()
                        break
                    }
                    continue
                }
                break
            } else if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                consecutiveRetries = 0
                startMuxerIfNeededLocked(state, codec.outputFormat)
            } else if (outIndex == INFO_OUTPUT_BUFFERS_CHANGED_LEGACY) {
                consecutiveRetries = 0
                continue
            } else if (outIndex >= 0) {
                consecutiveRetries = 0
                writeEncodedBufferToMuxer(state, codec, outIndex, bufferInfo)
                if ((bufferInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) {
                    break
                }
            } else {
                break
            }
        }
    }

    private fun startMuxerIfNeededLocked(
        state: VideoRecordingSession.ActiveRecordingState,
        videoFormat: android.media.MediaFormat,
    ) {
        val aFormat = state.audioTrackFormat
            ?: runCatching { state.audioCodec?.outputFormat }
                .onFailure { Log.d(TAG, "Audio codec outputFormat unavailable before muxer start: ${it.message}") }
                .getOrNull()
        synchronized(state.muxerLock) {
            val muxer = state.muxer
            if (muxer != null && !state.muxerStarted) {
                state.muxerTrackIndex = muxer.addTrack(videoFormat)
                if (aFormat != null && state.audioMuxerTrackIndex < 0) {
                    state.audioMuxerTrackIndex = runCatching { muxer.addTrack(aFormat) }
                        .onFailure { Log.w(TAG, "Failed adding audio track to muxer: ${it.message}") }
                        .getOrDefault(-1)
                }
                muxer.start()
                state.muxerStarted = true
            }
        }
    }

    private fun writeEncodedBufferToMuxer(
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        outIndex: Int,
        bufferInfo: MediaCodec.BufferInfo,
    ) {
        try {
            val outBuf = codec.getOutputBuffer(outIndex)
            val isConfig = (bufferInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
            if (outBuf != null && !isConfig && bufferInfo.size > 0) {
                if (state.inputSurface != null) {
                    val rawPtsUs = bufferInfo.presentationTimeUs
                    val pausedOffsetUs = state.totalPausedDurationUs.get().coerceAtLeast(0L)
                    val adjustedRawPtsUs = rawPtsUs - pausedOffsetUs
                    val originUs = if (state.hasRealtimeSensorTimestamps && state.startedElapsedNanos > 0L) {
                        state.startedElapsedNanos / NANOS_PER_MICRO
                    } else {
                        Hlg10SurfaceRecording.NO_BASE_PTS_US
                    }
                    val normalized = Hlg10SurfaceRecording.normalizeSurfacePtsUs(
                        rawPtsUs = adjustedRawPtsUs,
                        currentBasePtsUs = state.surfaceBasePtsUs,
                        lastPtsUs = state.lastPtsUs,
                        recordingOriginUs = originUs,
                    )
                    state.surfaceBasePtsUs = normalized.basePtsUs
                    if (state.firstMuxedVideoPtsUs < 0L) {
                        state.firstMuxedVideoPtsUs = normalized.presentationTimeUs
                        state.surfaceRotationSpans.add(Hlg10SurfaceRecording.RotationSpan(0L, 0))
                    }
                    val switchFenceUs = state.pendingSurfaceSwitchAfterRawUs
                    if (rawPtsUs >= switchFenceUs) {
                        state.pendingSurfaceSwitchAfterRawUs = Hlg10SurfaceRecording.NO_SWITCH_FENCE_RAW_US
                        state.surfaceRotationSpans.add(
                            Hlg10SurfaceRecording.RotationSpan(
                                startPtsUs = normalized.presentationTimeUs,
                                extraRotationDegrees = state.pendingSurfaceExtraRotationDeg,
                            ),
                        )
                    }
                    state.lastPtsUs = normalized.presentationTimeUs
                    state.lastMuxedVideoPtsUs = normalized.presentationTimeUs
                    bufferInfo.presentationTimeUs = normalized.presentationTimeUs
                    state.encodedFrames.incrementAndGet()
                } else {
                    val safePtsUs = if (state.lastMuxedVideoPtsUs < 0L) {
                        bufferInfo.presentationTimeUs.coerceAtLeast(0L)
                    } else {
                        maxOf(bufferInfo.presentationTimeUs, state.lastMuxedVideoPtsUs + MIN_PTS_STEP_US)
                    }
                    bufferInfo.presentationTimeUs = safePtsUs
                    if (state.firstMuxedVideoPtsUs < 0L) {
                        state.firstMuxedVideoPtsUs = safePtsUs
                    }
                    state.lastMuxedVideoPtsUs = safePtsUs
                }
                outBuf.position(bufferInfo.offset)
                outBuf.limit(bufferInfo.offset + bufferInfo.size)
                synchronized(state.muxerLock) {
                    if (state.muxerStarted && state.muxerTrackIndex >= 0) {
                        try {
                            state.muxer?.writeSampleData(state.muxerTrackIndex, outBuf, bufferInfo)
                        } catch (err: Exception) {
                            Log.e(TAG, "Failed writing sample data to muxer; stopping recording: ${err.message}", err)
                            state.muxerError.compareAndSet(null, err)
                            state.running.set(false)
                            throw err
                        }
                    }
                }
            }
        } finally {
            codec.releaseOutputBuffer(outIndex, false)
        }
    }
}
