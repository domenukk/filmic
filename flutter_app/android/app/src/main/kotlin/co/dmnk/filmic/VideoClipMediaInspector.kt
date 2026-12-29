package co.dmnk.filmic

import android.graphics.Bitmap
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.os.Build
import android.util.Log
import java.io.File

/**
 * Source clip inspection, ISO-6709 GPS extraction, poster selection, and cached timeline scrub
 * frame decoding backed by [MediaMetadataRetriever] and [MediaExtractor].
 */
internal object VideoClipMediaInspector {
    private const val TAG = "FilmicVideoInspector"
    private const val VIDEO_MIME_PREFIX = "video/"
    private const val MAX_TIMING_INSPECTION_SAMPLES = 108_000
    private const val MICROS_PER_MILLI = 1_000L
    private const val MIN_SCRUB_FRAME_COUNT = 2
    internal const val DEFAULT_SCRUB_FRAME_COUNT = 16
    private const val MAX_SCRUB_FRAME_COUNT = 24
    internal const val MIN_SCRUB_MAX_EDGE = 128
    internal const val DEFAULT_SCRUB_MAX_EDGE = 480
    internal const val DEFAULT_SINGLE_FRAME_MAX_EDGE = 1080
    internal const val MAX_SCRUB_MAX_EDGE = 1280
    private const val DEFAULT_INSPECT_FPS = 30
    private const val ISO6709_GROUP_LAT = 1
    private const val ISO6709_GROUP_LON = 2
    private const val ISO6709_GROUP_ALT = 3
    private val POSTER_CANDIDATE_TIMES_US = longArrayOf(0L, 100_000L, 500_000L)
    private val POSTER_CANDIDATE_FRACTIONS = doubleArrayOf(0.25, 0.5)
    private val ISO_6709_LOCATION_REGEX = Regex(
        """^([+-]\d+(?:\.\d+)?)([+-]\d+(?:\.\d+)?)([+-]\d+(?:\.\d+)?)?(?:CRS[^/]*)?/?$""",
    )

    internal data class InspectedVideoClip(
        val width: Int,
        val height: Int,
        val fps: Int,
        val durationMs: Int,
        val orientationDegrees: Int,
        val posterBmpBytes: ByteArray,
        val is10BitLog: Boolean = false,
        val logSource: String = LogSourceWire.NONE.wire,
    )

    internal fun resolveInspectedVideoTransfer(
        colorTransfer: Int?,
        colorStandard: Int?,
        codecProfile: Int?,
        mime: String?,
    ): Pair<Boolean, LogSourceWire> {
        if (colorTransfer == MediaFormat.COLOR_TRANSFER_HLG) {
            return true to LogSourceWire.HLG10
        }
        val lowerMime = mime?.lowercase().orEmpty()
        val isTenBitProfile = when {
            lowerMime == MediaFormat.MIMETYPE_VIDEO_HEVC && codecProfile != null ->
                codecProfile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10 ||
                    codecProfile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10 ||
                    codecProfile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10Plus
            lowerMime == MediaFormat.MIMETYPE_VIDEO_AVC && codecProfile != null ->
                codecProfile == MediaCodecInfo.CodecProfileLevel.AVCProfileHigh10
            lowerMime == MediaFormat.MIMETYPE_VIDEO_VP9 && codecProfile != null ->
                codecProfile == MediaCodecInfo.CodecProfileLevel.VP9Profile2 ||
                    codecProfile == MediaCodecInfo.CodecProfileLevel.VP9Profile2HDR
            lowerMime == MediaFormat.MIMETYPE_VIDEO_AV1 && codecProfile != null ->
                codecProfile == MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10 ||
                    codecProfile == MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10HDR10 ||
                    codecProfile == MediaCodecInfo.CodecProfileLevel.AV1ProfileMain10HDR10Plus
            else -> false
        }
        if (isTenBitProfile &&
            colorStandard == MediaFormat.COLOR_STANDARD_BT2020 &&
            colorTransfer != MediaFormat.COLOR_TRANSFER_SDR_VIDEO
        ) {
            return true to LogSourceWire.HLG10
        }
        return false to LogSourceWire.NONE
    }

    internal data class RetrieverResult(
        val width: Int,
        val height: Int,
        val fps: Int,
        val durationMs: Int,
        val orientationDegrees: Int,
        val posterWidth: Int,
        val posterHeight: Int,
        val posterRgb: ByteArray?,
        val decodedRealFrame: Boolean,
        val frameCount: Int?,
        val gpsLocation: VideoGpsLocation? = null,
    )

    private data class ExtractedTrackTiming(
        val sampleTimesUs: LongArray,
        val trackFrameRate: Double?,
        val trackDurationUs: Long?,
        val trackWidth: Int?,
        val trackHeight: Int?,
        val trackRotationDegrees: Int?,
        val colorTransfer: Int? = null,
        val colorStandard: Int? = null,
        val codecProfile: Int? = null,
        val mime: String? = null,
    )

    /** Downscaled RGB poster plus the full decoded frame size it came from. */
    private class PosterCandidate(
        val frameWidth: Int,
        val frameHeight: Int,
        val width: Int,
        val height: Int,
        val rgb: ByteArray,
    )

    private class CachedScrubRetriever(
        val path: String,
        val length: Long,
        val lastModified: Long,
        val durationMs: Long,
        val retriever: MediaMetadataRetriever,
    )

    private val scrubRetrieverLock = Any()
    private var cachedScrubRetriever: CachedScrubRetriever? = null

    /**
     * Parses an ISO-6709 coordinate string from [MediaMetadataRetriever.METADATA_KEY_LOCATION]
     * (e.g. `"+37.4219-122.0840/"` or `"+47.3769+008.5417+408.2/"`) into a validated
     * [VideoGpsLocation], or returns `null` when absent or invalid.
     */
    internal fun parseIso6709Location(raw: String?): VideoGpsLocation? {
        val trimmed = raw?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val match = ISO_6709_LOCATION_REGEX.matchEntire(trimmed) ?: return null
        val lat = match.groupValues[ISO6709_GROUP_LAT].toDoubleOrNull() ?: return null
        val lon = match.groupValues[ISO6709_GROUP_LON].toDoubleOrNull() ?: return null
        val altRaw = match.groupValues[ISO6709_GROUP_ALT]
        val alt = if (altRaw.isNotEmpty()) altRaw.toDoubleOrNull() else null
        return VideoGpsLocation.fromCoordinatesOrNull(lat, lon, alt)
    }

    private fun readNumericFrameRate(format: MediaFormat): Double? {
        if (!format.containsKey(MediaFormat.KEY_FRAME_RATE)) return null
        return runCatching { format.getFloat(MediaFormat.KEY_FRAME_RATE).toDouble() }
            .onFailure { err -> Log.d(TAG, "KEY_FRAME_RATE float read fallback: ${err.message}") }
            .getOrElse {
                runCatching { format.getInteger(MediaFormat.KEY_FRAME_RATE).toDouble() }
                    .onFailure { err -> Log.d(TAG, "KEY_FRAME_RATE int read failed: ${err.message}") }
                    .getOrNull()
            }
            ?.takeIf { it.isFinite() && it > 0.0 }
    }

    private fun inspectVideoTrackTiming(sourceFile: File): ExtractedTrackTiming? {
        if (!sourceFile.isFile || sourceFile.length() <= 0L) return null
        val extractor = MediaExtractor()
        return try {
            extractor.setDataSource(sourceFile.absolutePath)
            val videoIdx = (0 until extractor.trackCount).firstOrNull { idx ->
                extractor.getTrackFormat(idx).getString(MediaFormat.KEY_MIME)?.startsWith(VIDEO_MIME_PREFIX) == true
            } ?: return null
            val fmt = extractor.getTrackFormat(videoIdx)
            val trackRate = readNumericFrameRate(fmt)
            val trackDurationUs = if (fmt.containsKey(MediaFormat.KEY_DURATION)) {
                runCatching { fmt.getLong(MediaFormat.KEY_DURATION) }
                    .onFailure { err -> Log.d(TAG, "KEY_DURATION read failed: ${err.message}") }
                    .getOrNull()
                    ?.takeIf { it > 0L }
            } else {
                null
            }
            val trackWidth = if (fmt.containsKey(MediaFormat.KEY_WIDTH)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_WIDTH) }
                    .onFailure { err -> Log.d(TAG, "KEY_WIDTH read failed: ${err.message}") }
                    .getOrNull()
                    ?.takeIf { it > 0 }
            } else {
                null
            }
            val trackHeight = if (fmt.containsKey(MediaFormat.KEY_HEIGHT)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_HEIGHT) }
                    .onFailure { err -> Log.d(TAG, "KEY_HEIGHT read failed: ${err.message}") }
                    .getOrNull()
                    ?.takeIf { it > 0 }
            } else {
                null
            }
            val trackRotation = if (fmt.containsKey(MediaFormat.KEY_ROTATION)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_ROTATION) }
                    .onFailure { err -> Log.d(TAG, "KEY_ROTATION read failed: ${err.message}") }
                    .getOrNull()
            } else {
                null
            }
            val trackColorTransfer = if (fmt.containsKey(MediaFormat.KEY_COLOR_TRANSFER)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_COLOR_TRANSFER) }
                    .onFailure { err -> Log.d(TAG, "KEY_COLOR_TRANSFER read failed: ${err.message}") }
                    .getOrNull()
            } else {
                null
            }
            val trackColorStandard = if (fmt.containsKey(MediaFormat.KEY_COLOR_STANDARD)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_COLOR_STANDARD) }
                    .onFailure { err -> Log.d(TAG, "KEY_COLOR_STANDARD read failed: ${err.message}") }
                    .getOrNull()
            } else {
                null
            }
            val trackProfile = if (fmt.containsKey(MediaFormat.KEY_PROFILE)) {
                runCatching { fmt.getInteger(MediaFormat.KEY_PROFILE) }
                    .onFailure { err -> Log.d(TAG, "KEY_PROFILE read failed: ${err.message}") }
                    .getOrNull()
            } else {
                null
            }
            val trackMime = fmt.getString(MediaFormat.KEY_MIME)
            extractor.selectTrack(videoIdx)
            val times = ArrayList<Long>()
            while (times.size < MAX_TIMING_INSPECTION_SAMPLES) {
                val sampleTime = extractor.sampleTime
                if (sampleTime < 0L) break
                times.add(sampleTime)
                if (!extractor.advance()) break
            }
            ExtractedTrackTiming(
                sampleTimesUs = times.toLongArray(),
                trackFrameRate = trackRate,
                trackDurationUs = trackDurationUs,
                trackWidth = trackWidth,
                trackHeight = trackHeight,
                trackRotationDegrees = trackRotation,
                colorTransfer = trackColorTransfer,
                colorStandard = trackColorStandard,
                codecProfile = trackProfile,
                mime = trackMime,
            )
        } catch (err: Exception) {
            Log.d(TAG, "MediaExtractor timing inspection skipped for ${sourceFile.name}: ${err.message}")
            null
        } finally {
            runCatching { extractor.release() }
                .onFailure { Log.d(TAG, "MediaExtractor release ignored: ${it.message}") }
        }
    }

    private fun MediaMetadataRetriever.extractPositiveInt(keyCode: Int): Int? =
        extractMetadata(keyCode)?.toIntOrNull()?.takeIf { it > 0 }

    internal fun extractFrameFromRetriever(
        sourceFile: File,
        defaultWidth: Int,
        defaultHeight: Int,
        defaultFps: Int,
        defaultDurationMs: Int,
        defaultOrientationDegrees: Int,
    ): RetrieverResult {
        val trackTiming = inspectVideoTrackTiming(sourceFile)
        var width = trackTiming?.trackWidth ?: defaultWidth
        var height = trackTiming?.trackHeight ?: defaultHeight
        var orientationDegrees = trackTiming?.trackRotationDegrees ?: defaultOrientationDegrees
        var retrieverDurationMs: Int? = null
        var captureFrameRate: Double? = null
        var retrieverFrameCount: Int? = null
        var gpsLocation: VideoGpsLocation? = null
        var posterW = VideoArtifactBuilder.POSTER_DEFAULT_WIDTH
        var posterH = VideoArtifactBuilder.POSTER_DEFAULT_HEIGHT
        var extractedRgb: ByteArray? = null
        var decodedRealFrame = false

        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(sourceFile.absolutePath)
            retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.let { width = it }
            retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.let { height = it }
            retrieverDurationMs = retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_DURATION)
            captureFrameRate = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CAPTURE_FRAMERATE)
                ?.toDoubleOrNull()
                ?.takeIf { it.isFinite() && it > 0.0 }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                retrieverFrameCount = retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT)
            }
            retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)
                ?.toIntOrNull()
                ?.let { orientationDegrees = it }
            gpsLocation = parseIso6709Location(
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_LOCATION),
            )

            val provisionalTiming = VideoArtifactBuilder.resolveClipTiming(
                sampleTimesUs = trackTiming?.sampleTimesUs ?: LongArray(0),
                trackFrameRate = trackTiming?.trackFrameRate,
                captureFrameRate = captureFrameRate,
                retrieverFrameCount = retrieverFrameCount,
                trackDurationUs = trackTiming?.trackDurationUs,
                retrieverDurationMs = retrieverDurationMs,
                fallbackFps = defaultFps,
                fallbackDurationMs = defaultDurationMs,
            )
            val poster = decodePosterCandidate(retriever, provisionalTiming.durationMs)
            if (poster != null) {
                // Retriever frames are already rotated upright, so the developed clip is too.
                width = poster.frameWidth
                height = poster.frameHeight
                orientationDegrees = VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES
                posterW = poster.width
                posterH = poster.height
                extractedRgb = poster.rgb
                decodedRealFrame = true
            } else {
                Log.w(
                    TAG,
                    "MediaMetadataRetriever returned null frame at t=0 for ${sourceFile.absolutePath}; " +
                        "falling back to structured test pattern",
                )
            }
        } catch (err: Exception) {
            Log.w(
                TAG,
                "MediaMetadataRetriever could not decode ${sourceFile.absolutePath}; " +
                    "falling back to structured test pattern: ${err.message}",
                err,
            )
        } finally {
            try {
                retriever.release()
            } catch (releaseErr: Exception) {
                Log.w(TAG, "MediaMetadataRetriever release exception: ${releaseErr.message}", releaseErr)
            }
        }

        val resolvedTiming = VideoArtifactBuilder.resolveClipTiming(
            sampleTimesUs = trackTiming?.sampleTimesUs ?: LongArray(0),
            trackFrameRate = trackTiming?.trackFrameRate,
            captureFrameRate = captureFrameRate,
            retrieverFrameCount = retrieverFrameCount,
            trackDurationUs = trackTiming?.trackDurationUs,
            retrieverDurationMs = retrieverDurationMs,
            fallbackFps = defaultFps,
            fallbackDurationMs = defaultDurationMs,
        )

        return RetrieverResult(
            width = width,
            height = height,
            fps = resolvedTiming.fps,
            durationMs = resolvedTiming.durationMs,
            orientationDegrees = orientationDegrees,
            posterWidth = posterW,
            posterHeight = posterH,
            posterRgb = extractedRgb,
            decodedRealFrame = decodedRealFrame,
            frameCount = resolvedTiming.frameCount,
            gpsLocation = gpsLocation,
        )
    }

    /**
     * Inspects a recorded or interrupted fragmented MP4 clip at [clipFile] without relying on a
     * finalized `mvhd` duration box. Returns `null` when the file is missing, empty, lacks any
     * decodable video samples, or reports non-positive geometry/duration.
     */
    internal fun inspectVideoClip(clipFile: File): InspectedVideoClip? {
        if (!clipFile.isFile || clipFile.length() <= 0L) {
            return null
        }
        val trackTiming = inspectVideoTrackTiming(clipFile)
        if (trackTiming == null || trackTiming.sampleTimesUs.isEmpty()) {
            return null
        }
        var rawWidth = trackTiming.trackWidth ?: 0
        var rawHeight = trackTiming.trackHeight ?: 0
        var orientationDegrees = trackTiming.trackRotationDegrees ?: VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES
        var retrieverDurationMs: Int? = null
        var captureFrameRate: Double? = null
        var retrieverFrameCount: Int? = null
        var posterBmp = ByteArray(0)
        var uprightWidth = 0
        var uprightHeight = 0

        var retrieverColorTransfer: Int? = null
        var retrieverColorStandard: Int? = null
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(clipFile.absolutePath)
            retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.let { rawWidth = it }
            retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.let { rawHeight = it }
            retrieverDurationMs = retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_DURATION)
            captureFrameRate = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CAPTURE_FRAMERATE)
                ?.toDoubleOrNull()
                ?.takeIf { it.isFinite() && it > 0.0 }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                retrieverFrameCount = retriever.extractPositiveInt(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                retrieverColorTransfer = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_COLOR_TRANSFER)?.toIntOrNull()
                retrieverColorStandard = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_COLOR_STANDARD)?.toIntOrNull()
            }
            retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)
                ?.toIntOrNull()
                ?.let { orientationDegrees = it }
            val timingForPoster = VideoArtifactBuilder.resolveClipTiming(
                sampleTimesUs = trackTiming.sampleTimesUs,
                trackFrameRate = trackTiming.trackFrameRate,
                captureFrameRate = captureFrameRate,
                retrieverFrameCount = retrieverFrameCount,
                trackDurationUs = trackTiming.trackDurationUs,
                retrieverDurationMs = retrieverDurationMs,
                fallbackFps = DEFAULT_INSPECT_FPS,
                fallbackDurationMs = 0,
            )
            decodePosterCandidate(retriever, timingForPoster.durationMs)?.let { poster ->
                uprightWidth = poster.frameWidth
                uprightHeight = poster.frameHeight
                orientationDegrees = VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES
                posterBmp = VideoArtifactBuilder.encodeRgbToBmp(poster.width, poster.height, poster.rgb)
            }
        } catch (err: Exception) {
            Log.w(TAG, "inspectVideoClip retriever pass skipped for ${clipFile.name}: ${err.message}", err)
        } finally {
            runCatching { retriever.release() }
                .onFailure { releaseErr ->
                    Log.w(TAG, "MediaMetadataRetriever release exception: ${releaseErr.message}", releaseErr)
                }
        }

        val resolvedTiming = VideoArtifactBuilder.resolveClipTiming(
            sampleTimesUs = trackTiming.sampleTimesUs,
            trackFrameRate = trackTiming.trackFrameRate,
            captureFrameRate = captureFrameRate,
            retrieverFrameCount = retrieverFrameCount,
            trackDurationUs = trackTiming.trackDurationUs,
            retrieverDurationMs = retrieverDurationMs,
            fallbackFps = DEFAULT_INSPECT_FPS,
            fallbackDurationMs = 0,
        )
        if (uprightWidth <= 0 || uprightHeight <= 0) {
            if (rawWidth <= 0 || rawHeight <= 0) {
                return null
            }
            val upright = Hlg10SurfaceRecording.uprightDisplaySize(
                EncodeSize(rawWidth, rawHeight),
                orientationDegrees,
            )
            uprightWidth = upright.width
            uprightHeight = upright.height
            orientationDegrees = VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES
        }
        if (resolvedTiming.durationMs <= 0) {
            return null
        }
        val (is10BitLog, logSource) = resolveInspectedVideoTransfer(
            colorTransfer = trackTiming.colorTransfer ?: retrieverColorTransfer,
            colorStandard = trackTiming.colorStandard ?: retrieverColorStandard,
            codecProfile = trackTiming.codecProfile,
            mime = trackTiming.mime,
        )
        return InspectedVideoClip(
            width = uprightWidth,
            height = uprightHeight,
            fps = resolvedTiming.fps,
            durationMs = resolvedTiming.durationMs,
            orientationDegrees = VideoFrameGeometry.snapToQuarterTurn(orientationDegrees),
            posterBmpBytes = posterBmp,
            is10BitLog = is10BitLog,
            logSource = logSource.wire,
        )
    }

    private fun decodePosterCandidate(retriever: MediaMetadataRetriever, durationMs: Int): PosterCandidate? {
        val durationUs = durationMs.toLong().coerceAtLeast(0L) * MICROS_PER_MILLI
        val times = (POSTER_CANDIDATE_TIMES_US.toList() + POSTER_CANDIDATE_FRACTIONS.map { (durationUs * it).toLong() })
            .filter { it <= durationUs || it == 0L }
            .distinct()
        var firstDecoded: PosterCandidate? = null
        for (timeUs in times) {
            val option = if (timeUs == 0L) MediaMetadataRetriever.OPTION_CLOSEST_SYNC else MediaMetadataRetriever.OPTION_CLOSEST
            val bitmap = try {
                retriever.getFrameAtTime(timeUs, option)
            } catch (err: RuntimeException) {
                Log.w(TAG, "Poster frame decode failed at ${timeUs}us: ${err.message}", err)
                null
            } ?: continue
            val candidate = try {
                val (w, h, rgb) = extractRgbFromBitmap(bitmap)
                PosterCandidate(bitmap.width, bitmap.height, w, h, rgb)
            } finally {
                bitmap.recycle()
            }
            if (!PosterFrameCheck.isEffectivelyBlack(candidate.rgb, candidate.width, candidate.height)) {
                return candidate
            }
            if (firstDecoded == null) {
                firstDecoded = candidate
            }
        }
        return firstDecoded
    }

    internal fun extractPosterBmpFromClip(clipFile: File): ByteArray? {
        if (!clipFile.exists() || clipFile.length() <= 0L) {
            return null
        }
        val retriever = MediaMetadataRetriever()
        return try {
            retriever.setDataSource(clipFile.absolutePath)
            val durationMs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                ?.toIntOrNull() ?: 0
            decodePosterCandidate(retriever, durationMs)?.let { poster ->
                VideoArtifactBuilder.encodeRgbToBmp(poster.width, poster.height, poster.rgb)
                    .takeIf { it.isNotEmpty() }
            }
        } catch (err: RuntimeException) {
            Log.w(TAG, "Poster extraction failed for ${clipFile.name}: ${err.message}", err)
            null
        } finally {
            try {
                retriever.release()
            } catch (releaseErr: Exception) {
                Log.w(TAG, "MediaMetadataRetriever release exception: ${releaseErr.message}", releaseErr)
            }
        }
    }

    internal fun inspectClipTiming(
        clipFile: File,
        fallbackFps: Int = DEFAULT_INSPECT_FPS,
        fallbackDurationMs: Int = 0,
    ): VideoArtifactBuilder.ResolvedClipTiming {
        val trackTiming = inspectVideoTrackTiming(clipFile)
            ?: return VideoArtifactBuilder.ResolvedClipTiming(
                fps = fallbackFps,
                durationMs = fallbackDurationMs,
                frameCount = null,
            )
        return VideoArtifactBuilder.resolveClipTiming(
            sampleTimesUs = trackTiming.sampleTimesUs,
            trackFrameRate = trackTiming.trackFrameRate,
            trackDurationUs = trackTiming.trackDurationUs,
            fallbackFps = fallbackFps,
            fallbackDurationMs = fallbackDurationMs,
        )
    }

    internal fun extractScrubFrameBmpsFromClip(
        clipFile: File,
        frameCount: Int = DEFAULT_SCRUB_FRAME_COUNT,
        maxEdge: Int = DEFAULT_SCRUB_MAX_EDGE,
    ): List<ByteArray> {
        if (!clipFile.exists() || clipFile.length() <= 0L) {
            return emptyList()
        }
        val targetCount = frameCount.coerceIn(MIN_SCRUB_FRAME_COUNT, MAX_SCRUB_FRAME_COUNT)
        val clampedMaxEdge = maxEdge.coerceIn(MIN_SCRUB_MAX_EDGE, MAX_SCRUB_MAX_EDGE)
        val retriever = MediaMetadataRetriever()
        val frames = ArrayList<ByteArray>(targetCount)
        try {
            retriever.setDataSource(clipFile.absolutePath)
            val retrieverDurationMs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                ?.toLongOrNull()
                ?.coerceAtLeast(0L)
                ?: 0L
            val durationMs = if (retrieverDurationMs > 0L) {
                retrieverDurationMs
            } else {
                runCatching {
                    inspectClipTiming(
                        clipFile = clipFile,
                        fallbackFps = DEFAULT_INSPECT_FPS,
                        fallbackDurationMs = 0,
                    ).durationMs.toLong().coerceAtLeast(0L)
                }.onFailure { err ->
                    Log.w(TAG, "Scrub fallback timing inspection skipped for ${clipFile.name}: ${err.message}", err)
                }.getOrDefault(0L)
            }
            val maxTimeUs = (durationMs * MICROS_PER_MILLI).coerceAtLeast(0L)
            for (idx in 0 until targetCount) {
                val timeUs = if (targetCount <= 1 || maxTimeUs == 0L) {
                    0L
                } else {
                    (maxTimeUs * idx.toLong()) / (targetCount - 1).toLong()
                }
                val option = if (idx == 0) {
                    MediaMetadataRetriever.OPTION_CLOSEST_SYNC
                } else {
                    MediaMetadataRetriever.OPTION_CLOSEST
                }
                val bitmap = try {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                        retriever.getScaledFrameAtTime(timeUs, option, clampedMaxEdge, clampedMaxEdge)
                    } else {
                        retriever.getFrameAtTime(timeUs, option)
                    }
                } catch (err: RuntimeException) {
                    Log.w(TAG, "Scrub frame decode failed at ${timeUs}us for ${clipFile.name}: ${err.message}", err)
                    null
                } ?: continue
                try {
                    val bmp = encodeBitmapPosterZeroCopy(bitmap, clampedMaxEdge)
                    if (bmp.isNotEmpty()) {
                        frames.add(bmp)
                    }
                } finally {
                    bitmap.recycle()
                }
            }
        } catch (err: RuntimeException) {
            Log.w(TAG, "Scrub frame extraction failed for ${clipFile.name}: ${err.message}", err)
        } finally {
            try {
                retriever.release()
            } catch (releaseErr: Exception) {
                Log.w(TAG, "MediaMetadataRetriever release exception: ${releaseErr.message}", releaseErr)
            }
        }
        return frames
    }

    internal fun releaseCachedScrubRetriever() {
        val stale = synchronized(scrubRetrieverLock) {
            cachedScrubRetriever.also { cachedScrubRetriever = null }
        } ?: return
        runCatching { stale.retriever.release() }
            .onFailure { err ->
                Log.d(TAG, "Cached scrub MediaMetadataRetriever release ignored: ${err.message}")
            }
    }

    internal fun extractFrameBmpAtTimeMs(
        clipFile: File,
        timeMs: Long,
        maxEdge: Int = DEFAULT_SINGLE_FRAME_MAX_EDGE,
        exactFrame: Boolean = true,
    ): ByteArray? {
        val fileLen = clipFile.length()
        if (!clipFile.exists() || fileLen <= 0L) {
            return null
        }
        val absPath = clipFile.absolutePath
        val fileMtime = clipFile.lastModified()
        val clampedMaxEdge = maxEdge.coerceIn(MIN_SCRUB_MAX_EDGE, MAX_SCRUB_MAX_EDGE)
        return synchronized(scrubRetrieverLock) {
            var entry = cachedScrubRetriever
            if (entry == null ||
                entry.path != absPath ||
                entry.length != fileLen ||
                entry.lastModified != fileMtime
            ) {
                entry?.let { old ->
                    runCatching { old.retriever.release() }
                        .onFailure { err -> Log.d(TAG, "Old scrub retriever release: ${err.message}") }
                }
                cachedScrubRetriever = null
                val fresh = MediaMetadataRetriever()
                try {
                    fresh.setDataSource(absPath)
                    val durMs = fresh.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                        ?.toLongOrNull()
                        ?.coerceAtLeast(0L)
                        ?: 0L
                    entry = CachedScrubRetriever(absPath, fileLen, fileMtime, durMs, fresh)
                    cachedScrubRetriever = entry
                } catch (err: RuntimeException) {
                    Log.w(TAG, "Scrub retriever open failed for ${clipFile.name}: ${err.message}", err)
                    runCatching { fresh.release() }
                        .onFailure { relErr -> Log.d(TAG, "Failed retriever release: ${relErr.message}") }
                    return@synchronized null
                }
            }
            try {
                val clampedMs = if (entry.durationMs > 0L) {
                    timeMs.coerceIn(0L, entry.durationMs)
                } else {
                    timeMs.coerceAtLeast(0L)
                }
                val timeUs = clampedMs * MICROS_PER_MILLI
                val option = if (!exactFrame || timeUs == 0L) {
                    MediaMetadataRetriever.OPTION_CLOSEST_SYNC
                } else {
                    MediaMetadataRetriever.OPTION_CLOSEST
                }
                val bitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                    entry.retriever.getScaledFrameAtTime(timeUs, option, clampedMaxEdge, clampedMaxEdge)
                } else {
                    entry.retriever.getFrameAtTime(timeUs, option)
                } ?: return@synchronized null
                try {
                    encodeBitmapPosterZeroCopy(bitmap, clampedMaxEdge).takeIf { it.isNotEmpty() }
                } finally {
                    bitmap.recycle()
                }
            } catch (err: RuntimeException) {
                Log.w(TAG, "Scrub frame decode failed at ${timeMs}ms for ${clipFile.name}: ${err.message}", err)
                cachedScrubRetriever = null
                runCatching { entry.retriever.release() }
                    .onFailure { relErr -> Log.d(TAG, "Faulted retriever release: ${relErr.message}") }
                null
            }
        }
    }

    private fun encodeBitmapPosterZeroCopy(
        bitmap: Bitmap,
        targetMaxEdge: Int = maxOf(VideoArtifactBuilder.POSTER_DEFAULT_WIDTH, VideoArtifactBuilder.POSTER_DEFAULT_HEIGHT),
    ): ByteArray {
        val maxEdge = targetMaxEdge.coerceIn(MIN_SCRUB_MAX_EDGE, MAX_SCRUB_MAX_EDGE)
        FilmicNativePreviewBridge.extractBitmapPosterBmp(bitmap, maxEdge, rejectIfBlack = false)
            ?.takeIf { it.isNotEmpty() }
            ?.let { return it }
        val (w, h, rgb) = extractRgbFromBitmap(bitmap, maxEdge)
        return VideoArtifactBuilder.encodeRgbToBmp(w, h, rgb)
    }

    private fun extractRgbFromBitmap(
        bitmap: Bitmap,
        targetMaxEdge: Int = maxOf(VideoArtifactBuilder.POSTER_DEFAULT_WIDTH, VideoArtifactBuilder.POSTER_DEFAULT_HEIGHT),
    ): Triple<Int, Int, ByteArray> {
        val srcW = bitmap.width.coerceAtLeast(1)
        val srcH = bitmap.height.coerceAtLeast(1)
        val maxEdge = targetMaxEdge.coerceIn(MIN_SCRUB_MAX_EDGE, MAX_SCRUB_MAX_EDGE)
        val fitted = FilmicNativePreviewBridge.fitDimensionsWithin(srcW, srcH, maxEdge, maxEdge)
        val dstW = (fitted?.first ?: srcW).coerceAtLeast(1)
        val dstH = (fitted?.second ?: srcH).coerceAtLeast(1)
        var readable: Bitmap? = null
        var scaled: Bitmap? = null
        val argbPixels = IntArray(dstW * dstH)
        try {
            val srcBitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                bitmap.config == Bitmap.Config.HARDWARE
            ) {
                bitmap.copy(Bitmap.Config.ARGB_8888, false)
                    ?: throw IllegalStateException("Failed copying HARDWARE bitmap to ARGB_8888")
            } else {
                bitmap
            }
            readable = srcBitmap
            val dstBitmap = if (dstW != srcW || dstH != srcH) {
                Bitmap.createScaledBitmap(srcBitmap, dstW, dstH, true)
            } else {
                srcBitmap
            }
            scaled = dstBitmap
            dstBitmap.getPixels(argbPixels, 0, dstW, 0, 0, dstW, dstH)
        } finally {
            if (scaled != null && scaled !== readable && scaled !== bitmap && !scaled.isRecycled) {
                scaled.recycle()
            }
            if (readable != null && readable !== bitmap && !readable.isRecycled) {
                readable.recycle()
            }
        }
        val rgb = FilmicNativePreviewBridge.unpackArgbToRgb(argbPixels)
        return Triple(dstW, dstH, rgb)
    }
}
