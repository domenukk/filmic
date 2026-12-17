package co.dmnk.filmic

import android.media.MediaCodec
import android.media.MediaFormat
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.nio.ByteBuffer

/**
 * Offline clip developer for recorded SDR and 10-bit Log MP4 video clips (`S7`, `S7b`).
 *
 * Hardware-decodes frames via [MediaCodec] (with [VideoClipRetrieverFallback] as fallback),
 * grades them in Rust via [FilmicNativePreviewBridge.developDecodedFrameIntoImage],
 * hardware-encodes the developed SDR H.264/HEVC stream, re-muxes extracted AAC source audio,
 * and writes matching Adobe XMP sidecar metadata.
 */
internal object VideoClipDeveloper {
    private const val TAG = "FilmicVideoDeveloper"
    private const val MICROS_PER_MILLI = 1000L
    private const val DEFAULT_DEVELOP_WIDTH = 1920
    private const val DEFAULT_DEVELOP_HEIGHT = 1080
    private const val DEFAULT_DEVELOP_FPS = 30
    private const val DEFAULT_DEVELOP_DURATION_MS = 1000
    private const val ROTATION_0_DEGREES = 0
    private const val DEVELOP_POSTER_FRAME_SEED = 1
    private const val DEFAULT_RECIPE_JSON = "{}"
    private const val EXT_MP4 = ".mp4"
    private const val EXT_XMP = ".xmp"
    private const val STAGING_PART_SUFFIX = ".part.mp4"
    private const val NANOS_PER_MILLI = 1_000_000.0
    private const val LIVE_RECORDING_YIELD_POLL_MS = 100L
    private const val DEFAULT_PLAYBACK_SPEED = 1.0
    private const val MIN_PLAYBACK_SPEED = 0.25
    private const val MAX_PLAYBACK_SPEED = 4.0
    private const val IDENTITY_SPEED_EPSILON = 0.005

    /** Optional non-destructive cut-in / cut-out range in microseconds parsed from `recipeJson`. */
    internal data class VideoTrimRangeUs(
        val startUs: Long = 0L,
        val endUs: Long? = null,
        val playbackSpeed: Double = DEFAULT_PLAYBACK_SPEED,
    ) {
        val hasTrim: Boolean
            get() = startUs > 0L || endUs != null

        val hasCustomSpeed: Boolean
            get() = kotlin.math.abs(playbackSpeed - DEFAULT_PLAYBACK_SPEED) > IDENTITY_SPEED_EPSILON

        fun scaleRebasedPtsUs(rebasedPtsUs: Long): Long {
            val safe = rebasedPtsUs.coerceAtLeast(0L)
            if (!hasCustomSpeed) return safe
            val speed = playbackSpeed.coerceIn(MIN_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED)
            return kotlin.math.round(safe.toDouble() / speed).toLong().coerceAtLeast(0L)
        }

        fun effectiveDurationMs(sourceDurationMs: Int): Int {
            val startMs = (startUs / MICROS_PER_MILLI).toInt().coerceIn(0, sourceDurationMs)
            val endMs = endUs?.let { (it / MICROS_PER_MILLI).toInt().coerceIn(startMs, sourceDurationMs) }
                ?: sourceDurationMs
            val spanMs = (endMs - startMs).coerceAtLeast(1)
            if (!hasCustomSpeed) return spanMs
            val speed = playbackSpeed.coerceIn(MIN_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED)
            return kotlin.math.round(spanMs.toDouble() / speed).toInt().coerceAtLeast(1)
        }
    }

    internal fun parseTrimRangeUs(recipeJson: String): VideoTrimRangeUs {
        if (recipeJson.isBlank()) {
            return VideoTrimRangeUs()
        }
        FilmicNativePreviewBridge.requireNativeAvailable()
        val packed = FilmicNativePreviewBridge.parseVideoTrimRangeUsNative(recipeJson)
        val startUs = packed[0].coerceAtLeast(0L)
        val endUs = packed[1].takeIf { it > startUs }
        val speed = Double.fromBits(packed[2])
        return VideoTrimRangeUs(
            startUs = startUs,
            endUs = endUs,
            playbackSpeed = speed,
        )
    }

    /** Per-stage wall time of one clip development, logged once at the end (`FilmicVideoDevelopStats`). */
    internal class DevelopStageTimes {
        var frames = 0
        var decodeNs = 0L
        var unpackNs = 0L
        var gradeNs = 0L
        var encodeNs = 0L

        fun summary(totalMs: Long): String {
            val n = frames.coerceAtLeast(1)
            fun perFrame(ns: Long) = "%.1f".format(ns.toDouble() / n / NANOS_PER_MILLI)
            return "frames=$frames total=${totalMs}ms (${"%.1f".format(totalMs.toDouble() / n)}ms/frame) " +
                "decode=${perFrame(decodeNs)} unpack=${perFrame(unpackNs)} grade=${perFrame(gradeNs)} " +
                "encode=${perFrame(encodeNs)} ms/frame"
        }
    }

    /** Outcome of [developWithMediaCodec]. */
    internal enum class CodecDevelopResult {
        /** Every decoded frame was developed into the encoder. */
        COMPLETED,

        /** Failed before any frame reached the encoder: fall back to [VideoClipRetrieverFallback]. */
        NOT_STARTED,
    }

    /** Colour and container-rotation tags of decoded frames. */
    internal data class DecodedColor(
        var standard: Int,
        var transfer: Int,
        var fullRange: Boolean,
        val containerRotationDegrees: Int,
    )

    internal fun defaultDecodedColor(tenBit: Boolean, containerRotationDegrees: Int): DecodedColor =
        DecodedColor(
            standard = if (tenBit) MediaFormat.COLOR_STANDARD_BT2020 else MediaFormat.COLOR_STANDARD_BT709,
            transfer = if (tenBit) MediaFormat.COLOR_TRANSFER_HLG else MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
            fullRange = false,
            containerRotationDegrees = containerRotationDegrees,
        )

    internal fun applyDecodedColorTags(
        into: DecodedColor,
        colorStandard: Int?,
        colorTransfer: Int?,
        colorRange: Int?,
    ) {
        if (colorStandard != null) {
            into.standard = colorStandard
        }
        if (colorTransfer != null) {
            into.transfer = colorTransfer
        }
        if (colorRange != null) {
            into.fullRange = colorRange == MediaFormat.COLOR_RANGE_FULL
        }
    }

    internal fun effectiveDecodedRotationDegrees(
        containerRotationDegrees: Int,
        decodedWidth: Int,
        decodedHeight: Int,
        uprightEncodeWidth: Int,
        uprightEncodeHeight: Int,
    ): Int {
        val quarterTurnSwapsAxes = containerRotationDegrees == VideoFrameGeometry.QUARTER_TURN_DEGREES ||
            containerRotationDegrees == VideoFrameGeometry.THREE_QUARTER_TURN_DEGREES
        if (quarterTurnSwapsAxes &&
            decodedWidth != decodedHeight &&
            uprightEncodeWidth != uprightEncodeHeight &&
            (decodedWidth < decodedHeight) == (uprightEncodeWidth < uprightEncodeHeight)
        ) {
            return ROTATION_0_DEGREES
        }
        return containerRotationDegrees
    }

    internal fun computeCropPlaneByteOffsets(
        cropLeft: Int,
        cropTop: Int,
        cropWidth: Int,
        cropHeight: Int,
        yRowStride: Int,
        yPixelStride: Int,
        uRowStride: Int,
        uPixelStride: Int,
        vRowStride: Int,
        vPixelStride: Int,
        yLimitBytes: Int,
        uLimitBytes: Int,
        vLimitBytes: Int,
    ): VideoClipCodecPipeline.CropPlaneByteOffsets? = VideoClipCodecPipeline.computeCropPlaneByteOffsets(
        cropLeft = cropLeft,
        cropTop = cropTop,
        cropWidth = cropWidth,
        cropHeight = cropHeight,
        yRowStride = yRowStride,
        yPixelStride = yPixelStride,
        uRowStride = uRowStride,
        uPixelStride = uPixelStride,
        vRowStride = vRowStride,
        vPixelStride = vPixelStride,
        yLimitBytes = yLimitBytes,
        uLimitBytes = uLimitBytes,
        vLimitBytes = vLimitBytes,
    )

    internal fun sliceDirectPlaneBuffer(buffer: ByteBuffer, offsetBytes: Int): ByteBuffer =
        VideoClipCodecPipeline.sliceDirectPlaneBuffer(buffer, offsetBytes)

    internal fun developWithMediaCodec(
        session: VideoRecordingSession,
        sourceFile: File,
        state: VideoRecordingSession.ActiveRecordingState,
        encoder: MediaCodec,
        recipeJson: String,
        stockName: String?,
        totalFramesHint: Int,
        audioRemuxer: VideoAudioMuxFeed? = null,
        trimRangeUs: VideoTrimRangeUs = VideoTrimRangeUs(),
        onProgress: ((Double) -> Unit)?,
    ): CodecDevelopResult = VideoClipCodecPipeline.developWithMediaCodec(
        session = session,
        sourceFile = sourceFile,
        state = state,
        encoder = encoder,
        recipeJson = recipeJson,
        stockName = stockName,
        totalFramesHint = totalFramesHint,
        audioRemuxer = audioRemuxer,
        trimRangeUs = trimRangeUs,
        onProgress = onProgress,
    )

    /**
     * Pauses background development while a live recording, foreground still capture, or queued
     * photo development runs so foreground capture and photo development are never starved.
     */
    internal fun yieldToLiveRecording(session: VideoRecordingSession): Boolean {
        var waited = false
        while (session.isRecording || FilmicNativePreviewBridge.shouldPauseVideoDevelopment()) {
            waited = true
            if (Thread.currentThread().isInterrupted) {
                throw java.util.concurrent.CancellationException("Video clip decode interrupted")
            }
            if (FilmicNativePreviewBridge.isAvailable && !session.isRecording) {
                FilmicNativePreviewBridge.waitForVideoDevelopmentSlot(LIVE_RECORDING_YIELD_POLL_MS.toInt())
            } else {
                try {
                    Thread.sleep(LIVE_RECORDING_YIELD_POLL_MS)
                } catch (err: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw java.util.concurrent.CancellationException("Video clip decode interrupted").apply {
                        initCause(err)
                    }
                }
            }
        }
        return waited
    }

    private fun commitStagingFileAtomically(stagingFile: File, outputFile: File) {
        if (!stagingFile.exists() || stagingFile.length() <= 0L) return
        if (!stagingFile.renameTo(outputFile)) {
            stagingFile.copyTo(outputFile, overwrite = true)
            runCatching { stagingFile.delete() }
                .onFailure { Log.w(TAG, "Post-commit staging delete failed for ${stagingFile.name}: ${it.message}") }
        }
    }

    internal fun estimateClipFrameCount(extracted: VideoArtifactBuilder.ExtractedClipSource): Int =
        extracted.frameCount?.takeIf { it > 0 }
            ?: ((extracted.durationMs.toLong() * extracted.fps.coerceAtLeast(1).toLong()) / MICROS_PER_MILLI)
                .toInt()
                .coerceAtLeast(1)

    private fun resolveSidecarXmpFile(clipPath: String): File {
        val xmpPath = if (clipPath.endsWith(EXT_MP4, ignoreCase = true)) {
            clipPath.dropLast(EXT_MP4.length) + EXT_XMP
        } else {
            "$clipPath$EXT_XMP"
        }
        return File(xmpPath)
    }

    private fun transcodeRealClipToStaging(
        session: VideoRecordingSession,
        sourceFile: File,
        stagingFile: File,
        outputFile: File,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
        gradedPosterRgb: ByteArray,
        gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        recipeJson: String,
        stockName: String?,
        logSource: String,
        isAlreadyLogEncoded: Boolean,
        onProgress: ((Double) -> Unit)?,
    ): Int? {
        val (encW, encH) = session.calculateDimensionBoundsInternal(
            extracted.width,
            extracted.height,
            record10BitLog = false,
        )
        yieldToLiveRecording(session)
        val trimRangeUs = parseTrimRangeUs(recipeJson)
        val sourceSpanMs = trimRangeUs.copy(playbackSpeed = DEFAULT_PLAYBACK_SPEED)
            .effectiveDurationMs(extracted.durationMs)
        val trimmedDurationMs = trimRangeUs.effectiveDurationMs(extracted.durationMs)
        val trimmedFramesHint = ((sourceSpanMs.toDouble() / 1000.0) * extracted.fps.coerceAtLeast(1).toDouble())
            .toInt()
            .coerceAtLeast(1)
        val audioRemuxer: VideoAudioMuxFeed? = if (trimRangeUs.hasCustomSpeed) {
            VideoClipAudioRetimer.open(
                sourceFile = sourceFile,
                trimStartUs = trimRangeUs.startUs,
                trimEndUs = trimRangeUs.endUs,
                playbackSpeed = trimRangeUs.playbackSpeed,
            )
        } else {
            VideoClipRetrieverFallback.StreamingAudioRemuxer.open(
                sourceFile = sourceFile,
                trimStartUs = trimRangeUs.startUs,
                trimEndUs = trimRangeUs.endUs,
            ) ?: VideoClipAudioRetimer.open(
                sourceFile = sourceFile,
                trimStartUs = trimRangeUs.startUs,
                trimEndUs = trimRangeUs.endUs,
                playbackSpeed = DEFAULT_PLAYBACK_SPEED,
            )
        }
        var state: VideoRecordingSession.ActiveRecordingState? = null
        FilmicNativePreviewBridge.setVideoDevelopScratchRetentionActive(true)
        try {
            yieldToLiveRecording(session)
            val setup = session.initHardwareEncoderInternal(
                encodeWidth = encW,
                encodeHeight = encH,
                fps = extracted.fps,
                orientationDegrees = extracted.orientationDegrees,
                videoFile = stagingFile,
                enableAudio = false,
            )
            Hlg10SurfaceRecording.applyMuxerLocationIfValid(
                setup.muxer,
                extracted.gpsLocation?.latitudeDeg,
                extracted.gpsLocation?.longitudeDeg,
            )
            val createdState = VideoRecordingSession.ActiveRecordingState(
                width = extracted.width,
                height = extracted.height,
                encodeWidth = encW,
                encodeHeight = encH,
                fps = extracted.fps,
                orientationDegrees = extracted.orientationDegrees,
                record10BitLog = false,
                logSource = LogSourceWire.NONE.wire,
                recipeJson = recipeJson,
                gradeParams = gradeParams,
                videoFile = stagingFile,
                xmpSidecarFile = null,
                videoCodec = setup.codec,
                inputSurface = setup.surface,
                muxer = setup.muxer,
                audioRecord = null,
                audioTrackFormat = audioRemuxer?.format,
                startedElapsedMs = SystemClock.elapsedRealtime(),
            )
            state = createdState
            val poster = VideoRecordingSession.PosterFrameRgb(
                extracted.posterWidth,
                extracted.posterHeight,
                gradedPosterRgb,
            )
            createdState.firstPosterRgb.set(poster)
            createdState.latestPosterRgb.set(poster)
            setup.codec?.let { codec ->
                val codecResult = developWithMediaCodec(
                    session = session,
                    sourceFile = sourceFile,
                    state = createdState,
                    encoder = codec,
                    recipeJson = recipeJson,
                    stockName = stockName,
                    totalFramesHint = if (trimRangeUs.hasTrim) trimmedFramesHint else estimateClipFrameCount(extracted),
                    audioRemuxer = audioRemuxer,
                    trimRangeUs = trimRangeUs,
                    onProgress = onProgress,
                )
                if (codecResult == CodecDevelopResult.NOT_STARTED) {
                    VideoClipRetrieverFallback.developWithRetrieverFallback(
                        session = session,
                        sourceFile = sourceFile,
                        state = createdState,
                        codec = codec,
                        extracted = extracted,
                        recipeJson = recipeJson,
                        stockName = stockName,
                        logSource = logSource,
                        gradeParams = gradeParams,
                        isAlreadyLogEncoded = isAlreadyLogEncoded,
                        audioRemuxer = audioRemuxer,
                        trimStartUs = trimRangeUs.startUs,
                        trimEndUs = trimRangeUs.endUs,
                        playbackSpeed = trimRangeUs.playbackSpeed,
                        onProgress = onProgress,
                    )
                }
                session.drainAndFinalizeCodecInternal(createdState, codec, trimmedDurationMs)
            }
            val audioTailCapPtsUs = VideoClipAudioRetimer.resolveAudioTailCapPtsUs(
                firstMuxedVideoPtsUs = createdState.firstMuxedVideoPtsUs,
                lastMuxedVideoPtsUs = createdState.lastMuxedVideoPtsUs,
            )
            if (audioTailCapPtsUs != null) {
                audioRemuxer?.muxUpTo(createdState, audioTailCapPtsUs)
            } else {
                audioRemuxer?.muxRemaining(createdState)
            }
        } finally {
            FilmicNativePreviewBridge.setVideoDevelopScratchRetentionActive(false)
            runCatching { audioRemuxer?.close() }
                .onFailure { Log.d(TAG, "Audio remuxer close ignored: ${it.message}") }
            state?.let { session.releaseRecordingResourcesInternal(it) }
        }
        val encodedCount = state.encodedFrames.get()
        try {
            if (encodedCount <= 0 || !stagingFile.exists() || stagingFile.length() <= 0L) {
                return null
            }
            commitStagingFileAtomically(stagingFile, outputFile)
            return if (outputFile.exists() && outputFile.length() > 0L) {
                encodedCount
            } else {
                runCatching { outputFile.delete() }
                    .onFailure { Log.d(TAG, "Empty output cleanup ignored: ${it.message}") }
                null
            }
        } finally {
            if (stagingFile.exists()) {
                runCatching { stagingFile.delete() }
                    .onFailure { Log.w(TAG, "Residual staging delete failed for ${stagingFile.name}: ${it.message}") }
            }
        }
    }

    internal fun writeDevelopedSdrClip(
        session: VideoRecordingSession,
        sourceFile: File,
        outputFile: File,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
        gradedPosterRgb: ByteArray,
        gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        recipeJson: String,
        stockName: String? = null,
        logSource: String = LogSourceWire.NONE.wire,
        isAlreadyLogEncoded: Boolean = false,
        onProgress: ((Double) -> Unit)? = null,
        availableBytesProvider: (File) -> Long = VideoStorageGuard::queryAvailableBytes,
    ): Int {
        val outputDir = outputFile.parentFile ?: outputFile
        outputDir.mkdirs()
        val stagingFile = File("${outputFile.absolutePath}$STAGING_PART_SUFFIX")
        runCatching { stagingFile.delete() }
            .onFailure { Log.d(TAG, "Initial staging delete ignored: ${it.message}") }
        if (!sourceFile.isFile || sourceFile.length() <= 0L) {
            throw CameraPluginException.CaptureFailed(
                "Source video clip is missing or empty: ${sourceFile.absolutePath}",
            )
        }
        if (!extracted.decodedRealFrame) {
            throw CameraPluginException.CaptureFailed(
                "Could not decode any video frames from source clip: ${sourceFile.name}",
            )
        }
        VideoStorageGuard.ensureDevelopSpace(
            outputDirectory = outputDir,
            sourceFileBytes = sourceFile.length(),
            availableBytesProvider = availableBytesProvider,
        )
        val existedBefore = outputFile.exists()
        val transcodedFrames = try {
            transcodeRealClipToStaging(
                session = session,
                sourceFile = sourceFile,
                stagingFile = stagingFile,
                outputFile = outputFile,
                extracted = extracted,
                gradedPosterRgb = gradedPosterRgb,
                gradeParams = gradeParams,
                recipeJson = recipeJson,
                stockName = stockName,
                logSource = logSource,
                isAlreadyLogEncoded = isAlreadyLogEncoded,
                onProgress = onProgress,
            )
        } catch (err: Exception) {
            cleanupPartialDevelopOutputs(stagingFile, outputFile, existedBefore)
            if (err is java.util.concurrent.CancellationException || err is CameraPluginException) {
                throw err
            }
            throw CameraPluginException.CaptureFailed(
                "Video grading failed for ${sourceFile.name}: ${err.message}",
                err,
            )
        }
        if (transcodedFrames == null || transcodedFrames <= 0 || !outputFile.exists() || outputFile.length() <= 0L) {
            cleanupPartialDevelopOutputs(stagingFile, outputFile, existedBefore)
            throw CameraPluginException.CaptureFailed(
                "Video grading produced no encoded output frames for ${sourceFile.name}",
            )
        }
        if (stagingFile.exists()) {
            runCatching { stagingFile.delete() }
                .onFailure { Log.w(TAG, "Failed deleting completed staging file ${stagingFile.name}: ${it.message}") }
        }
        return transcodedFrames
    }

    internal fun cleanupPartialDevelopOutputs(
        stagingFile: File,
        outputFile: File,
        existedBefore: Boolean,
        checkpointFile: File? = null,
    ) {
        if (stagingFile.exists()) {
            runCatching { stagingFile.delete() }
                .onFailure { Log.w(TAG, "Failed deleting partial staging file ${stagingFile.name}: ${it.message}") }
        }
        if (checkpointFile != null && checkpointFile.exists()) {
            runCatching { checkpointFile.delete() }
                .onFailure { Log.w(TAG, "Failed deleting partial checkpoint ${checkpointFile.name}: ${it.message}") }
        }
        if (!existedBefore && outputFile.exists()) {
            runCatching { outputFile.delete() }
                .onFailure { Log.w(TAG, "Failed deleting partial output file ${outputFile.name}: ${it.message}") }
        }
    }

    internal fun isSameSdrRecipeAsSidecar(sourceFile: File, targetRecipeJson: String): Boolean {
        val xmpFile = resolveSidecarXmpFile(sourceFile.absolutePath)
        if (!xmpFile.exists()) return false
        return try {
            val xml = xmpFile.readText()
            VideoArtifactBuilder.xmpSidecarMatchesRecipe(xml, targetRecipeJson)
        } catch (err: Exception) {
            Log.w(TAG, "Could not compare sidecar recipe for ${sourceFile.name}: ${err.message}")
            false
        }
    }

    internal fun mergeRecipeJsonWithMap(
        recipeJson: String,
        recipe: Map<String, Any?>?,
        fallbackStockName: String? = null,
    ): String = VideoArtifactBuilder.mergeRecipeJsonWithMap(recipeJson, recipe, fallbackStockName)

    private class PreparedClipPoster(
        val extracted: VideoArtifactBuilder.ExtractedClipSource,
        val gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        val effectiveRecipeJson: String,
        val posterRgb: ByteArray,
        val posterBmpBytes: ByteArray,
        val estimatedFrames: Int,
    )

    private fun inspectAndGradeClipPoster(
        sourceFile: File,
        recipeJson: String,
        stockName: String?,
        logSource: String,
        recipe: Map<String, Any?>? = null,
    ): PreparedClipPoster {
        val extracted = VideoArtifactBuilder.inspectAndExtractSourceClip(
            sourceFile = sourceFile,
            defaultWidth = DEFAULT_DEVELOP_WIDTH,
            defaultHeight = DEFAULT_DEVELOP_HEIGHT,
            defaultFps = DEFAULT_DEVELOP_FPS,
            defaultDurationMs = DEFAULT_DEVELOP_DURATION_MS,
            defaultOrientationDegrees = ROTATION_0_DEGREES,
        )
        val effectiveRecipeJson = mergeRecipeJsonWithMap(recipeJson, recipe, fallbackStockName = stockName)
        val gradeParams = VideoArtifactBuilder.parseRecipeGradeParams(effectiveRecipeJson)
        val posterRgb = extracted.posterRgb.copyOf()
        VideoArtifactBuilder.gradeRgbWithRecipeInPlace(
            rgbBytes = posterRgb,
            width = extracted.posterWidth,
            height = extracted.posterHeight,
            recipeJson = effectiveRecipeJson,
            stockName = stockName,
            frameSeed = DEVELOP_POSTER_FRAME_SEED.toLong(),
            fallbackParams = gradeParams,
            logSource = logSource,
        )
        val posterBmpBytes = VideoArtifactBuilder.encodeRgbToBmp(
            width = extracted.posterWidth,
            height = extracted.posterHeight,
            rgbBytes = posterRgb,
        )
        return PreparedClipPoster(
            extracted = extracted,
            gradeParams = gradeParams,
            effectiveRecipeJson = effectiveRecipeJson,
            posterRgb = posterRgb,
            posterBmpBytes = posterBmpBytes,
            estimatedFrames = estimateClipFrameCount(extracted),
        )
    }

    internal fun writeSidecarXmp(
        xmpFile: File,
        recipeJson: String,
        logSource: String,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
    ) {
        xmpFile.writeText(
            VideoArtifactBuilder.buildXmpSidecarXml(
                recipeJson = if (recipeJson.isNotBlank()) recipeJson else DEFAULT_RECIPE_JSON,
                logSource = logSource,
                width = extracted.width,
                height = extracted.height,
                fps = extracted.fps,
            ),
        )
    }

    /** Writes an XMP sidecar for a developed 8-bit SDR MP4 (always stamps `logSource = "none"`). */
    internal fun writeDevelopedSdrSidecarXmp(
        xmpFile: File,
        recipeJson: String,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
    ) = writeSidecarXmp(
        xmpFile = xmpFile,
        recipeJson = recipeJson,
        logSource = LogSourceWire.NONE.wire,
        extracted = extracted,
    )

    private fun buildSdrClipResultMap(
        outputFile: File,
        posterBmpBytes: ByteArray,
        frames: Int,
    ): Map<String, Any?> = mapOf(
        CameraKey.VIDEO_FILE_PATH to outputFile.absolutePath,
        CameraKey.POSTER_BMP_BYTES to posterBmpBytes,
        CameraKey.DEVELOPED_FRAMES to frames,
    )

    internal fun developVideoClip(
        session: VideoRecordingSession,
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        logSource: String,
        stockName: String? = null,
        onProgress: ((Double) -> Unit)? = null,
    ): Map<String, Any?> {
        val isLogClip = logSource.isNotEmpty() && logSource != LogSourceWire.NONE.wire
        if (isLogClip) {
            return developLogVideoClip(
                session = session,
                sourceClipPath = sourceClipPath,
                outputClipPath = outputClipPath,
                recipeJson = recipeJson,
                logSource = logSource,
                stockName = stockName,
                onProgress = onProgress,
            )
        }
        val sourceFile = File(sourceClipPath)
        val outputFile = File(outputClipPath)
        outputFile.parentFile?.mkdirs()
        yieldToLiveRecording(session)
        return try {
            val prepared = inspectAndGradeClipPoster(sourceFile, recipeJson, stockName, logSource)
            if (outputFile.exists() && outputFile.length() > 0L &&
                isSameSdrRecipeAsSidecar(outputFile, prepared.effectiveRecipeJson)
            ) {
                onProgress?.invoke(1.0)
                return buildSdrClipResultMap(outputFile, prepared.posterBmpBytes, prepared.estimatedFrames)
            }
            val developedFrames = writeDevelopedSdrClip(
                session = session,
                sourceFile = sourceFile,
                outputFile = outputFile,
                extracted = prepared.extracted,
                gradedPosterRgb = prepared.posterRgb,
                gradeParams = prepared.gradeParams,
                recipeJson = prepared.effectiveRecipeJson,
                stockName = stockName,
                logSource = logSource,
                isAlreadyLogEncoded = false,
                onProgress = onProgress,
            )
            runCatching {
                writeDevelopedSdrSidecarXmp(
                    xmpFile = resolveSidecarXmpFile(outputFile.absolutePath),
                    recipeJson = prepared.effectiveRecipeJson,
                    extracted = prepared.extracted,
                )
            }.onFailure { Log.w(TAG, "Failed writing XMP sidecar for ${outputFile.name}: ${it.message}") }
            buildSdrClipResultMap(outputFile, prepared.posterBmpBytes, developedFrames)
        } finally {
            FilmicNativePreviewBridge.parseRecipeGradeParams("")
        }
    }

    private fun validateDevelopLogInputs(
        sourceFile: File,
        outputFile: File,
        recipeJson: String,
        logSource: String,
        recipe: Map<String, Any?>?,
    ) {
        if (logSource.isEmpty() || logSource == LogSourceWire.NONE.wire) {
            throw CameraPluginException.InvalidArgument("developLogVideoClip requires a 10-bit Log source clip")
        }
        if (recipeJson.isBlank() && recipe.isNullOrEmpty()) {
            throw CameraPluginException.InvalidArgument("developLogVideoClip requires a non-blank recipeJson or recipe map")
        }
        if (sourceFile.exists() && sourceFile.canonicalPath == outputFile.canonicalPath) {
            throw CameraPluginException.InvalidArgument("outputClipPath must not overwrite original Log clip")
        }
    }

    internal fun buildDevelopedLogClipResultMap(
        outputFile: File,
        outputXmpFile: File,
        posterBmpBytes: ByteArray,
        extracted: VideoArtifactBuilder.ExtractedClipSource,
        frames: Int,
        durationMs: Int,
    ): Map<String, Any?> = mapOf(
        CameraKey.VIDEO_FILE_PATH to outputFile.absolutePath,
        CameraKey.XMP_SIDECAR_PATH to outputXmpFile.absolutePath,
        CameraKey.POSTER_BMP_BYTES to posterBmpBytes,
        CameraKey.WIDTH to extracted.width,
        CameraKey.HEIGHT to extracted.height,
        CameraKey.FPS to extracted.fps,
        CameraKey.DURATION_MS to durationMs,
        CameraKey.DROPPED_FRAMES to 0,
        CameraKey.DEVELOPED_FRAMES to frames,
        CameraKey.ORIENTATION_DEGREES to extracted.orientationDegrees,
        CameraKey.IS_10_BIT_LOG to false,
        CameraKey.LOG_SOURCE to LogSourceWire.NONE.wire,
        CameraKey.MP4_COLR_BOX_BYTES to null,
    )

    internal fun developLogVideoClip(
        session: VideoRecordingSession,
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        logSource: String,
        stockName: String? = null,
        recipe: Map<String, Any?>? = null,
        onProgress: ((Double) -> Unit)? = null,
    ): Map<String, Any?> {
        val sourceFile = File(sourceClipPath)
        val outputFile = File(outputClipPath)
        validateDevelopLogInputs(sourceFile, outputFile, recipeJson, logSource, recipe)
        yieldToLiveRecording(session)
        return try {
            val prepared = inspectAndGradeClipPoster(sourceFile, recipeJson, stockName, logSource, recipe)
            val trimRangeUs = parseTrimRangeUs(prepared.effectiveRecipeJson)
            val trimmedDurationMs = trimRangeUs.effectiveDurationMs(prepared.extracted.durationMs)
            val outputXmpFile = resolveSidecarXmpFile(outputClipPath)
            if (outputFile.exists() && outputFile.length() > 0L &&
                isSameSdrRecipeAsSidecar(outputFile, prepared.effectiveRecipeJson)
            ) {
                onProgress?.invoke(1.0)
                return buildDevelopedLogClipResultMap(
                    outputFile = outputFile,
                    outputXmpFile = outputXmpFile,
                    posterBmpBytes = prepared.posterBmpBytes,
                    extracted = prepared.extracted,
                    frames = prepared.estimatedFrames,
                    durationMs = trimmedDurationMs,
                )
            }
            val developedFrames = writeDevelopedSdrClip(
                session = session,
                sourceFile = sourceFile,
                outputFile = outputFile,
                extracted = prepared.extracted,
                gradedPosterRgb = prepared.posterRgb,
                gradeParams = prepared.gradeParams,
                recipeJson = prepared.effectiveRecipeJson,
                stockName = stockName,
                logSource = logSource,
                isAlreadyLogEncoded = prepared.extracted.decodedRealFrame,
                onProgress = onProgress,
            )
            if (!outputFile.exists() || outputFile.length() <= 0L) {
                throw CameraPluginException.CaptureFailed("Failed writing developed MP4 clip to ${outputFile.absolutePath}")
            }
            writeDevelopedSdrSidecarXmp(
                xmpFile = outputXmpFile,
                recipeJson = prepared.effectiveRecipeJson,
                extracted = prepared.extracted,
            )
            buildDevelopedLogClipResultMap(
                outputFile = outputFile,
                outputXmpFile = outputXmpFile,
                posterBmpBytes = prepared.posterBmpBytes,
                extracted = prepared.extracted,
                frames = developedFrames,
                durationMs = trimmedDurationMs,
            )
        } finally {
            FilmicNativePreviewBridge.parseRecipeGradeParams("")
        }
    }
}
