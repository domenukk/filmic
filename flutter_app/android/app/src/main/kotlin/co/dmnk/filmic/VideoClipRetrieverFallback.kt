package co.dmnk.filmic

import android.graphics.Bitmap
import android.graphics.Matrix
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.os.Build
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.nio.ByteBuffer

/**
 * Software [MediaMetadataRetriever] frame-decoding fallback, source AAC audio extraction, and
 * output MP4 audio re-muxing for [VideoClipDeveloper] (`S7`, `S7b`).
 */
internal object VideoClipRetrieverFallback {
    private const val TAG = "FilmicVideoDeveloper"
    private const val AUDIO_MAX_INPUT_BYTES = 64 * 1024
    internal const val MAX_AUDIO_INPUT_BUFFER_BYTES = 4 * 1024 * 1024
    private const val AUDIO_MIME_PREFIX = "audio/"
    private const val MAX_DEVELOP_FRAMES = 108_000
    private const val RGB_CHANNELS = 3
    private const val VIDEO_MIME_PREFIX = "video/"
    private const val MILLIS_PER_SECOND_DOUBLE = 1000.0
    private const val DEVELOP_FRAME_BATCH_SIZE = 8
    private const val DEVELOP_FRAME_BATCH_SIZE_4K = 2
    private const val UHD_4K_LONG_EDGE_PX = 3840
    private const val UHD_4K_PIXEL_THRESHOLD = 3840L * 2160L
    private const val ARGB_RED_SHIFT = 16
    private const val ARGB_GREEN_SHIFT = 8
    private const val BYTE_MASK = 0xFF
    private const val DEFAULT_RECIPE_JSON = "{}"
    private const val MIN_PTS_STEP_US = 1L
    private const val DEFAULT_PLAYBACK_SPEED = 1.0
    private const val MIN_PLAYBACK_SPEED = 0.25
    private const val MAX_PLAYBACK_SPEED = 4.0
    private const val IDENTITY_SPEED_EPSILON = 0.005

    /**
     * Streaming, zero-heap-accumulation AAC remuxer that interleaves source audio samples directly
     * alongside encoded video packets as the [android.media.MediaMuxer] advances in PTS order.
     */
    internal class StreamingAudioRemuxer private constructor(
        private val extractor: MediaExtractor,
        override val format: MediaFormat,
        initialMaxInputBytes: Int,
        private val trimStartUs: Long = 0L,
        private val trimEndUs: Long? = null,
    ) : VideoAudioMuxFeed {
        private var sampleBuffer: ByteBuffer = ByteBuffer.allocateDirect(
            initialMaxInputBytes.coerceIn(AUDIO_MAX_INPUT_BYTES, MAX_AUDIO_INPUT_BUFFER_BYTES),
        )
        private val bufferInfo = MediaCodec.BufferInfo()
        private var originPtsUs: Long = if (trimStartUs > 0L) trimStartUs else UNSET_ORIGIN_PTS_US
        private var lastWrittenPtsUs: Long = -1L
        private var reachedEndOfStream: Boolean = false
        private var closed: Boolean = false

        override fun muxUpTo(state: VideoRecordingSession.ActiveRecordingState, maxVideoPtsUs: Long) {
            if (closed || reachedEndOfStream || !state.muxerStarted || state.audioMuxerTrackIndex < 0) {
                return
            }
            muxWhile(state) { rebasedPtsUs -> rebasedPtsUs <= maxVideoPtsUs }
        }

        override fun muxRemaining(state: VideoRecordingSession.ActiveRecordingState) {
            if (closed || reachedEndOfStream || !state.muxerStarted || state.audioMuxerTrackIndex < 0) {
                return
            }
            muxWhile(state) { true }
        }

        private inline fun muxWhile(
            state: VideoRecordingSession.ActiveRecordingState,
            shouldWrite: (Long) -> Boolean,
        ) {
            while (!reachedEndOfStream) {
                if (extractor.sampleTrackIndex < 0) {
                    reachedEndOfStream = true
                    break
                }
                val rawSampleTime = extractor.sampleTime
                if (rawSampleTime < 0L) {
                    // Skip negative edit-list priming packets (e.g. AAC -21333 us) rather than
                    // treating them as end-of-stream (EOS is sampleTrackIndex < 0).
                    if (!extractor.advance()) {
                        reachedEndOfStream = true
                    }
                    continue
                }
                if (trimStartUs > 0L && rawSampleTime < trimStartUs) {
                    if (!extractor.advance()) {
                        reachedEndOfStream = true
                    }
                    continue
                }
                if (trimEndUs != null && rawSampleTime > trimEndUs) {
                    reachedEndOfStream = true
                    break
                }
                if (originPtsUs == UNSET_ORIGIN_PTS_US) {
                    originPtsUs = rawSampleTime.coerceAtLeast(0L)
                }
                val rebasedPtsUs = (rawSampleTime - originPtsUs).coerceAtLeast(0L)
                if (!shouldWrite(rebasedPtsUs)) {
                    break
                }
                sampleBuffer.clear()
                val sampleSize = extractor.readSampleData(sampleBuffer, 0)
                if (sampleSize < 0) {
                    reachedEndOfStream = true
                    break
                }
                if (sampleSize > 0) {
                    val safePtsUs = nextInterleavedAudioPtsUs(rawSampleTime, originPtsUs, lastWrittenPtsUs)
                    sampleBuffer.position(0)
                    sampleBuffer.limit(sampleSize)
                    bufferInfo.set(
                        0,
                        sampleSize,
                        safePtsUs,
                        if ((extractor.sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC) != 0) {
                            MediaCodec.BUFFER_FLAG_KEY_FRAME
                        } else {
                            0
                        },
                    )
                    synchronized(state.muxerLock) {
                        if (state.muxerStarted && state.audioMuxerTrackIndex >= 0) {
                            runCatching {
                                state.muxer?.writeSampleData(state.audioMuxerTrackIndex, sampleBuffer, bufferInfo)
                                lastWrittenPtsUs = safePtsUs
                            }.onFailure { err ->
                                Log.w(TAG, "Interleaved audio sample muxing skipped: ${err.message}")
                            }
                        }
                    }
                }
                if (!extractor.advance()) {
                    reachedEndOfStream = true
                }
            }
        }

        override fun close() {
            if (closed) return
            closed = true
            reachedEndOfStream = true
            runCatching { extractor.release() }
                .onFailure { Log.d(TAG, "Audio MediaExtractor release ignored: ${it.message}") }
        }

        companion object {
            private const val UNSET_ORIGIN_PTS_US = Long.MIN_VALUE

            fun open(
                sourceFile: File,
                trimStartUs: Long = 0L,
                trimEndUs: Long? = null,
            ): StreamingAudioRemuxer? {
                if (!sourceFile.isFile || sourceFile.length() <= 0L) return null
                val extractor = MediaExtractor()
                try {
                    extractor.setDataSource(sourceFile.absolutePath)
                    for (idx in 0 until extractor.trackCount) {
                        val fmt = extractor.getTrackFormat(idx)
                        val mime = fmt.getString(MediaFormat.KEY_MIME).orEmpty()
                        if (mime.startsWith(AUDIO_MIME_PREFIX)) {
                            if (!VideoClipAudioRetimer.isMp4DirectRemuxAudioMime(mime)) {
                                extractor.release()
                                return null
                            }
                            extractor.selectTrack(idx)
                            if (trimStartUs > 0L) {
                                extractor.seekTo(trimStartUs, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
                            }
                            // Advance past negative edit-list priming samples (e.g. AAC -21333 us)
                            // without mistaking them for EOF (which is sampleTrackIndex < 0).
                            while (extractor.sampleTrackIndex >= 0 && extractor.sampleTime < 0L) {
                                if (!extractor.advance()) {
                                    break
                                }
                            }
                            if (extractor.sampleTrackIndex < 0) {
                                extractor.release()
                                return null
                            }
                            val declaredMax = if (fmt.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE)) {
                                fmt.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE)
                            } else {
                                AUDIO_MAX_INPUT_BYTES
                            }
                            return StreamingAudioRemuxer(extractor, fmt, declaredMax, trimStartUs, trimEndUs)
                        }
                    }
                    extractor.release()
                    return null
                } catch (err: Exception) {
                    Log.w(TAG, "Audio track open skipped for ${sourceFile.name}: ${err.message}")
                    runCatching { extractor.release() }
                        .onFailure { Log.d(TAG, "Audio extractor cleanup ignored: ${it.message}") }
                    return null
                }
            }
        }
    }

    internal fun nextInterleavedAudioPtsUs(
        rawSampleTimeUs: Long,
        originPtsUs: Long,
        lastWrittenPtsUs: Long,
    ): Long {
        val rebased = (rawSampleTimeUs - originPtsUs.coerceAtLeast(0L)).coerceAtLeast(0L)
        return if (lastWrittenPtsUs < 0L) {
            rebased
        } else {
            maxOf(rebased, lastWrittenPtsUs + MIN_PTS_STEP_US)
        }
    }

    internal fun readVideoSampleTimesUs(sourceFile: File): LongArray {
        val extractor = MediaExtractor()
        return try {
            extractor.setDataSource(sourceFile.absolutePath)
            val videoTrack = (0 until extractor.trackCount).firstOrNull { idx ->
                extractor.getTrackFormat(idx).getString(MediaFormat.KEY_MIME)?.startsWith(VIDEO_MIME_PREFIX) == true
            }
            if (videoTrack == null) {
                LongArray(0)
            } else {
                extractor.selectTrack(videoTrack)
                val times = ArrayList<Long>()
                while (times.size < MAX_DEVELOP_FRAMES) {
                    val sampleTime = extractor.sampleTime
                    if (sampleTime < 0L) break
                    times.add(sampleTime)
                    if (!extractor.advance()) break
                }
                times.toLongArray()
            }
        } catch (err: Exception) {
            Log.w(TAG, "Video sample timeline unavailable for ${sourceFile.name}: ${err.message}", err)
            LongArray(0)
        } finally {
            runCatching { extractor.release() }
                .onFailure { Log.d(TAG, "MediaExtractor release ignored: ${it.message}") }
        }
    }

    internal fun developWithRetrieverFallback(
        session: VideoRecordingSession,
        sourceFile: File,
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
        recipeJson: String = DEFAULT_RECIPE_JSON,
        stockName: String? = null,
        logSource: String,
        gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        isAlreadyLogEncoded: Boolean,
        audioRemuxer: VideoAudioMuxFeed? = null,
        trimStartUs: Long = 0L,
        trimEndUs: Long? = null,
        playbackSpeed: Double = DEFAULT_PLAYBACK_SPEED,
        onProgress: ((Double) -> Unit)?,
    ) {
        var retriever = MediaMetadataRetriever()
        val effectiveRecipeJson = VideoArtifactBuilder.mergeRecipeJsonWithMap(
            recipeJson = recipeJson,
            recipe = null,
            fallbackStockName = stockName,
        )
        try {
            // Scope Rust's thread-local video FilmRecipe override strictly to this grading worker
            // loop so 8-bit Log fallback runs VideoFast/SceneLinearRec2020 with stockName
            // preserved and always clears THREAD_VIDEO_RECIPE_OVERRIDE in finally.
            VideoArtifactBuilder.withScopedNativeVideoRecipe(
                recipeJson = effectiveRecipeJson,
                enabled = isAlreadyLogEncoded,
            ) {
                retriever.setDataSource(sourceFile.absolutePath)
                val actualFrameCount = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT)
                        ?.toIntOrNull()
                        ?.takeIf { it > 0 }
                } else {
                    null
                }
                val estimatedFrames = ((extracted.durationMs.toDouble() / MILLIS_PER_SECOND_DOUBLE) * extracted.fps.toDouble())
                    .toInt()
                val timeline = ClipFrameTimeline.fromSampleTimes(readVideoSampleTimesUs(sourceFile), extracted.fps)
                val rotationSpans = Hlg10SurfaceRecording.readRotationSpansFromSidecar(sourceFile)
                val knownFrames = timeline.frameCount.takeIf { it > 0 } ?: actualFrameCount ?: estimatedFrames
                val totalFrames = knownFrames.coerceIn(1, MAX_DEVELOP_FRAMES)
                val argbBuf = IntArray(state.encodeWidth * state.encodeHeight)
                val rgbBuf = ByteArray(state.encodeWidth * state.encodeHeight * RGB_CHANNELS)
                val times = VideoClipDeveloper.DevelopStageTimes()
                val developStartMs = SystemClock.elapsedRealtime()
                var outputFrameIdx = 0
                fun gradeFrameAndReport(bmp: Bitmap, currentIdx: Int): Boolean {
                    val rawPtsUs = timeline.ptsUsFor(currentIdx)
                    if (trimStartUs > 0L && rawPtsUs < trimStartUs) {
                        return true
                    }
                    if (trimEndUs != null && rawPtsUs > trimEndUs) {
                        return false
                    }
                    val rebasedPtsUs = (rawPtsUs - trimStartUs).coerceAtLeast(0L)
                    val safeSpeed = playbackSpeed.takeIf { it.isFinite() && it > 0.0 }
                        ?.coerceIn(MIN_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED)
                        ?: DEFAULT_PLAYBACK_SPEED
                    val ptsUs = if (kotlin.math.abs(safeSpeed - DEFAULT_PLAYBACK_SPEED) > IDENTITY_SPEED_EPSILON) {
                        kotlin.math.round(rebasedPtsUs.toDouble() / safeSpeed).toLong().coerceAtLeast(0L)
                    } else {
                        rebasedPtsUs
                    }
                    val extraRotationDegrees = Hlg10SurfaceRecording.extraRotationAtPtsUs(rotationSpans, rawPtsUs)
                    gradeAndQueueDecodedBitmap(
                        session = session,
                        state = state,
                        codec = codec,
                        bmp = bmp,
                        extraRotationDegrees = extraRotationDegrees,
                        argbBuf = argbBuf,
                        rgbBuf = rgbBuf,
                        recipeJson = effectiveRecipeJson,
                        stockName = stockName,
                        logSource = logSource,
                        gradeParams = gradeParams,
                        isAlreadyLogEncoded = isAlreadyLogEncoded,
                        frameIdx = outputFrameIdx,
                        ptsUs = ptsUs,
                        times = times,
                    )
                    outputFrameIdx += 1
                    audioRemuxer?.muxUpTo(state, state.lastMuxedVideoPtsUs.coerceAtLeast(ptsUs))
                    onProgress?.invoke((currentIdx + 1).toDouble() / totalFrames.toDouble())
                    return true
                }
                var frameIdx = 0
                var reachedTrimEnd = false
                while (frameIdx < totalFrames && !reachedTrimEnd) {
                    if (Thread.currentThread().isInterrupted) {
                        throw java.util.concurrent.CancellationException("Video clip decode interrupted")
                    }
                    VideoClipDeveloper.yieldToLiveRecording(session)
                    val maxBatch = if (maxOf(state.encodeWidth, state.encodeHeight) >= UHD_4K_LONG_EDGE_PX ||
                        state.encodeWidth.toLong() * state.encodeHeight.toLong() >= UHD_4K_PIXEL_THRESHOLD
                    ) {
                        DEVELOP_FRAME_BATCH_SIZE_4K
                    } else {
                        DEVELOP_FRAME_BATCH_SIZE
                    }
                    val batchCount = minOf(maxBatch, totalFrames - frameIdx)
                    val decodeStartNs = System.nanoTime()
                    val batchBitmaps = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && batchCount > 1) {
                        runCatching { retriever.getFramesAtIndex(frameIdx, batchCount) }
                            .onFailure { err -> Log.d(TAG, "Batch frame decode at $frameIdx failed: ${err.message}", err) }
                            .getOrNull()
                    } else {
                        null
                    }
                    times.decodeNs += System.nanoTime() - decodeStartNs
                    if (!batchBitmaps.isNullOrEmpty()) {
                        try {
                            for (offset in batchBitmaps.indices) {
                                VideoClipDeveloper.yieldToLiveRecording(session)
                                if (!gradeFrameAndReport(batchBitmaps[offset], frameIdx + offset)) {
                                    reachedTrimEnd = true
                                    break
                                }
                            }
                        } finally {
                            for (bm in batchBitmaps) {
                                if (!bm.isRecycled) {
                                    bm.recycle()
                                }
                            }
                        }
                        frameIdx += batchBitmaps.size
                        continue
                    }
                    val ptsUs = timeline.ptsUsFor(frameIdx)
                    if (trimEndUs != null && ptsUs > trimEndUs) {
                        break
                    }
                    val singleDecodeStartNs = System.nanoTime()
                    val (nextRetriever, bmp) = decodeSingleClipFrame(retriever, sourceFile, frameIdx, ptsUs)
                    times.decodeNs += System.nanoTime() - singleDecodeStartNs
                    retriever = nextRetriever
                    if (bmp == null) {
                        if (frameIdx > 0) break
                        frameIdx += 1
                        continue
                    }
                    val keepGoing = try {
                        gradeFrameAndReport(bmp, frameIdx)
                    } finally {
                        if (!bmp.isRecycled) {
                            bmp.recycle()
                        }
                    }
                    if (!keepGoing) {
                        break
                    }
                    frameIdx += 1
                }
                Log.i(
                    TAG,
                    "FilmicVideoDevelopStats: ${times.summary(SystemClock.elapsedRealtime() - developStartMs)} " +
                        "${state.encodeWidth}x${state.encodeHeight}",
                )
            }
        } catch (err: Exception) {
            if (err is java.util.concurrent.CancellationException || state.encodedFrames.get() <= 0) {
                throw err
            }
            Log.w(TAG, "Multi-frame decode stopped after ${state.encodedFrames.get()} frames: ${err.message}", err)
        } finally {
            runCatching { retriever.release() }
                .onFailure { Log.d(TAG, "Retriever release ignored: ${it.message}") }
        }
    }

    private fun decodeSingleClipFrame(
        retriever: MediaMetadataRetriever,
        sourceFile: File,
        frameIdx: Int,
        ptsUs: Long,
    ): Pair<MediaMetadataRetriever, Bitmap?> {
        var currentRetriever = retriever
        var bmp = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                currentRetriever.getFrameAtIndex(frameIdx)
            } else {
                currentRetriever.getFrameAtTime(ptsUs, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
            }
        }.onFailure { err ->
            Log.d(TAG, "Single-frame decode at index $frameIdx failed: ${err.message}", err)
        }.getOrNull()
        if (bmp == null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && frameIdx > 0) {
            runCatching { currentRetriever.release() }
                .onFailure { Log.d(TAG, "Retriever release before reopen ignored: ${it.message}") }
            currentRetriever = MediaMetadataRetriever().apply { setDataSource(sourceFile.absolutePath) }
            bmp = runCatching { currentRetriever.getFrameAtIndex(frameIdx) }
                .onFailure { err ->
                    Log.d(TAG, "Reopened single-frame decode at index $frameIdx failed: ${err.message}", err)
                }
                .getOrNull()
        }
        if (bmp == null && frameIdx == 0) {
            bmp = runCatching {
                currentRetriever.getFrameAtTime(0L, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
            }.onFailure { err ->
                Log.d(TAG, "Fallback frame-0 sync decode failed: ${err.message}", err)
            }.getOrNull()
        }
        return Pair(currentRetriever, bmp)
    }

    private fun unpackArgbIntoRgb(argbBuf: IntArray, rgbBuf: ByteArray, pixelCount: Int) {
        var dstIdx = 0
        for (i in 0 until pixelCount) {
            val px = argbBuf[i]
            rgbBuf[dstIdx] = ((px ushr ARGB_RED_SHIFT) and BYTE_MASK).toByte()
            rgbBuf[dstIdx + 1] = ((px ushr ARGB_GREEN_SHIFT) and BYTE_MASK).toByte()
            rgbBuf[dstIdx + 2] = (px and BYTE_MASK).toByte()
            dstIdx += RGB_CHANNELS
        }
    }

    private fun gradeAndQueueDecodedBitmap(
        session: VideoRecordingSession,
        state: VideoRecordingSession.ActiveRecordingState,
        codec: MediaCodec,
        bmp: Bitmap,
        extraRotationDegrees: Int,
        argbBuf: IntArray,
        rgbBuf: ByteArray,
        recipeJson: String,
        stockName: String?,
        logSource: String,
        gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        isAlreadyLogEncoded: Boolean,
        frameIdx: Int,
        ptsUs: Long,
        times: VideoClipDeveloper.DevelopStageTimes,
    ) {
        val unpackStartNs = System.nanoTime()
        var readable: Bitmap? = null
        var oriented: Bitmap? = null
        var scaled: Bitmap? = null
        try {
            val srcBitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                bmp.config == Bitmap.Config.HARDWARE
            ) {
                bmp.copy(Bitmap.Config.ARGB_8888, false)
                    ?: throw IllegalStateException("Failed copying HARDWARE bitmap to ARGB_8888")
            } else {
                bmp
            }
            readable = srcBitmap
            val rotBitmap = if (extraRotationDegrees != 0) {
                val matrix = Matrix().apply { postRotate(extraRotationDegrees.toFloat()) }
                Bitmap.createBitmap(srcBitmap, 0, 0, srcBitmap.width, srcBitmap.height, matrix, true)
            } else {
                srcBitmap
            }
            oriented = rotBitmap
            val dstBitmap = if (rotBitmap.width != state.encodeWidth || rotBitmap.height != state.encodeHeight) {
                Bitmap.createScaledBitmap(rotBitmap, state.encodeWidth, state.encodeHeight, true)
            } else {
                rotBitmap
            }
            scaled = dstBitmap
            dstBitmap.getPixels(argbBuf, 0, state.encodeWidth, 0, 0, state.encodeWidth, state.encodeHeight)
        } finally {
            if (scaled != null && scaled !== oriented && scaled !== readable && scaled !== bmp && !scaled.isRecycled) {
                scaled.recycle()
            }
            if (oriented != null && oriented !== readable && oriented !== bmp && !oriented.isRecycled) {
                oriented.recycle()
            }
            if (readable != null && readable !== bmp && !readable.isRecycled) {
                readable.recycle()
            }
            if (!bmp.isRecycled) {
                bmp.recycle()
            }
        }
        val pixelCount = state.encodeWidth * state.encodeHeight
        if (rgbBuf.size < pixelCount * RGB_CHANNELS) {
            Log.w(TAG, "ARGB unpack buffer too small for frame $frameIdx; frame skipped")
            state.droppedFrames.incrementAndGet()
            return
        }
        unpackArgbIntoRgb(argbBuf, rgbBuf, pixelCount)
        val gradeStartNs = System.nanoTime()
        times.unpackNs += gradeStartNs - unpackStartNs
        val gradedWithRecipe = if (!isAlreadyLogEncoded) {
            FilmicNativePreviewBridge.gradeRgbWithRecipeInPlace(
                rgbBytes = rgbBuf,
                width = state.encodeWidth,
                height = state.encodeHeight,
                recipeJson = recipeJson,
                stockName = stockName,
                frameSeed = frameIdx.toLong(),
            )
        } else {
            false
        }
        if (!gradedWithRecipe) {
            VideoArtifactBuilder.gradeRgbFrameInPlace(
                rgbBytes = rgbBuf,
                width = state.encodeWidth,
                height = state.encodeHeight,
                logSource = logSource,
                params = gradeParams,
                frameSeed = frameIdx + 1,
                isAlreadyLogEncoded = isAlreadyLogEncoded,
            )
        }
        val encodeStartNs = System.nanoTime()
        times.gradeNs += encodeStartNs - gradeStartNs
        state.lastPtsUs = ptsUs
        session.queueRgbFrameInternal(state, codec, state.encodeWidth, state.encodeHeight, rgbBuf, ptsUs)
        session.drainEncoderInternal(state, codec, endOfStream = false)
        times.encodeNs += System.nanoTime() - encodeStartNs
        times.frames += 1
    }
}
