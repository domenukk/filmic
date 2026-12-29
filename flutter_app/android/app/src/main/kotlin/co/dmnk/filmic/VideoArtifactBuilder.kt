package co.dmnk.filmic

import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Build
import android.util.Log
import java.io.File

/**
 * Builds container wrappers, NCLX color metadata boxes, XMP sidecar XML documents, and hardware
 * encoder capability probes for video recordings (`S7`, `S7b`, `S16.3`).
 *
 * All per-pixel compute (test pattern synthesis, Log encoding, ACEScct/HLG10 grading, ARGB->RGB
 * unpacking, and BMP encoding) is delegated to `libfilmic_engine.so` (Rust) via
 * [FilmicNativePreviewBridge].
 */
object VideoArtifactBuilder {
    const val POSTER_DEFAULT_WIDTH = 320
    const val POSTER_DEFAULT_HEIGHT = 180

    private const val TAG = "FilmicVideoArtifact"
    private const val MIN_SYNTHETIC_MOOV_PARSE_SIZE = 48
    private const val SOFTWARE_CODEC_PREFIX = "c2.android."
    private const val MIN_HD_ENCODE_LONG_SIDE = 1280
    private const val MIN_HD_ENCODE_SHORT_SIDE = 720
    private const val MIN_HD_ENCODE_FPS = 30

    private const val MAX_FALLBACK_ENCODE_WIDTH = 3840
    private const val MAX_FALLBACK_ENCODE_HEIGHT = 2160
    private const val MAX_FALLBACK_ENCODE_FPS = 60
    private const val JSON_CONTROL_CHAR_LIMIT = 0x20
    private const val JSON_NIBBLE_MASK = 0x0F
    private const val JSON_HIGH_NIBBLE_SHIFT = 4
    private const val JSON_HEX_DIGITS = "0123456789abcdef"

    // Default FilmRecipe parameters
    private const val DEFAULT_EXPOSURE_EV = 0.0f
    private const val DEFAULT_CONTRAST = 1.04f
    private const val DEFAULT_WARMTH = 0.0f
    private const val DEFAULT_TINT = 0.0f
    private const val DEFAULT_SATURATION = 1.05f
    private const val DEFAULT_HIGHLIGHT_ROLLOFF = 0.06f
    private const val DEFAULT_SHADOW_LIFT = 0.0f
    private const val DEFAULT_GRAIN_AMOUNT = 0.04f

    data class RecipeGradeParams(
        val exposureEv: Float = DEFAULT_EXPOSURE_EV,
        val contrast: Float = DEFAULT_CONTRAST,
        val warmth: Float = DEFAULT_WARMTH,
        val tint: Float = DEFAULT_TINT,
        val saturation: Float = DEFAULT_SATURATION,
        val highlightRolloff: Float = DEFAULT_HIGHLIGHT_ROLLOFF,
        val shadowLift: Float = DEFAULT_SHADOW_LIFT,
        val grainAmount: Float = DEFAULT_GRAIN_AMOUNT,
    )

    data class ExtractedClipSource(
        val width: Int,
        val height: Int,
        val fps: Int,
        val durationMs: Int,
        val orientationDegrees: Int,
        val posterWidth: Int,
        val posterHeight: Int,
        val posterRgb: ByteArray,
        val decodedRealFrame: Boolean,
        val frameCount: Int? = null,
        val gpsLocation: VideoGpsLocation? = null,
    )

    internal data class ResolvedClipTiming(
        val fps: Int,
        val durationMs: Int,
        val frameCount: Int?,
    )

    /**
     * Resolves accurate clip frame rate, duration (ms), and frame count via Rust
     * `yuv_log::resolve_clip_timing` (median inter-frame delta immune to VFR/camera-flip gaps).
     */
    internal fun resolveClipTiming(
        sampleTimesUs: LongArray,
        trackFrameRate: Double? = null,
        captureFrameRate: Double? = null,
        retrieverFrameCount: Int? = null,
        trackDurationUs: Long? = null,
        retrieverDurationMs: Int? = null,
        fallbackFps: Int,
        fallbackDurationMs: Int,
    ): ResolvedClipTiming {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val packed = FilmicNativePreviewBridge.resolveClipTimingNative(
            sampleTimesUs = sampleTimesUs,
            trackFrameRate = trackFrameRate ?: 0.0,
            captureFrameRate = captureFrameRate ?: 0.0,
            retrieverFrameCount = retrieverFrameCount ?: 0,
            trackDurationUs = trackDurationUs ?: 0L,
            retrieverDurationMs = retrieverDurationMs ?: 0,
            fallbackFps = fallbackFps,
            fallbackDurationMs = fallbackDurationMs,
        )
        return ResolvedClipTiming(
            fps = packed[0],
            durationMs = packed[1],
            frameCount = packed[2].takeIf { it > 0 },
        )
    }

    internal fun parseIso6709Location(raw: String?): VideoGpsLocation? =
        VideoClipMediaInspector.parseIso6709Location(raw)

    private fun regularEncoderInfos(): List<MediaCodecInfo> =
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { it.isEncoder }

    /**
     * Checks whether the device's hardware [MediaCodecList] advertises a hardware-accelerated
     * 10-bit HEVC (`video/hevc` `HEVCProfileMain10`) encoder capable of at least 720p (`S7b`, `S16.3`).
     *
     * Excludes Android's software `c2.android.hevc.encoder` (`C2SoftHevcEnc`), which is capped at
     * `512x512` (`block-count 1-4096`) and rejects 10-bit `P010` buffers (`input is not YUV420`).
     */
    fun is10BitHevcSupported(): Boolean {
        return try {
            hasHardware10BitSurfaceHevcEncoder(
                width = MIN_HD_ENCODE_LONG_SIDE,
                height = MIN_HD_ENCODE_SHORT_SIDE,
                fps = MIN_HD_ENCODE_FPS,
            )
        } catch (err: Exception) {
            Log.w(TAG, "is10BitHevcSupported query failed; defaulting to false", err)
            false
        }
    }

    private fun isWithinFallbackEncodeBounds(width: Int, height: Int, fps: Int): Boolean =
        width <= MAX_FALLBACK_ENCODE_WIDTH &&
            height <= MAX_FALLBACK_ENCODE_HEIGHT &&
            fps <= MAX_FALLBACK_ENCODE_FPS

    /**
     * Checks whether [MediaCodecList] has a hardware-accelerated (`!isSoftwareOnly` and
     * `isHardwareAccelerated` on API 29+) 10-bit HEVC (`HEVCProfileMain10`) encoder that accepts
     * 10-bit `COLOR_FormatSurface` + `COLOR_FormatYUVP010` input at [width] x [height] @ [fps].
     *
     * Software Codec2 encoders (`c2.android.hevc.encoder` / `C2SoftHevcEnc`) advertise
     * `HEVCProfileMain10` and `COLOR_FormatSurface`, but reject 10-bit `P010` Gralloc buffers from
     * Camera2 `DynamicRangeProfiles.HLG10` with `E C2SoftHevcEnc: input is not YUV420`.
     */
    fun hasHardware10BitSurfaceHevcEncoder(width: Int, height: Int, fps: Int): Boolean =
        findHardware10BitSurfaceHevcEncoderName(width, height, fps) != null

    internal fun findHardware10BitSurfaceHevcEncoderName(width: Int, height: Int, fps: Int): String? {
        return try {
            regularEncoderInfos().firstOrNull { info ->
                val hardwareAccelerated = isHardwareAcceleratedEncoder(info)
                if (!hardwareAccelerated) {
                    return@firstOrNull false
                }
                val supportsHevc = info.supportedTypes.any {
                    it.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)
                }
                if (!supportsHevc) {
                    return@firstOrNull false
                }
                val caps = info.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_HEVC)
                val hasMain10 = caps.profileLevels.any { pl ->
                    pl.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10 ||
                        pl.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10 ||
                        pl.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10Plus
                }
                val hasSurfaceAndP010 = caps.colorFormats.contains(
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
                ) && (
                    Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                        caps.colorFormats.contains(MediaCodecInfo.CodecCapabilities.COLOR_FormatYUVP010)
                    )
                val videoCaps = caps.videoCapabilities
                val supportsSize = videoCaps != null && (
                    videoCaps.areSizeAndRateSupported(width, height, fps.toDouble()) ||
                        videoCaps.isSizeSupported(width, height)
                    )
                hasMain10 && hasSurfaceAndP010 && supportsSize
            }?.name
        } catch (err: Exception) {
            Log.w(TAG, "hasHardware10BitSurfaceHevcEncoder query failed for ${width}x${height}@$fps", err)
            null
        }
    }

    /**
     * Checks whether [MediaCodecList] exposes a hardware-accelerated 8-bit `HEVC Main`
     * (`video/hevc`) encoder accepting flexible YUV420 buffers for [width] × [height] @ [fps].
     */
    fun hasHardware8BitHevcEncoder(width: Int, height: Int, fps: Int): Boolean =
        findHardware8BitHevcEncoderName(width, height, fps) != null

    internal fun findHardware8BitHevcEncoderName(width: Int, height: Int, fps: Int): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return null
        }
        return try {
            regularEncoderInfos().firstOrNull { info ->
                if (!info.isHardwareAccelerated || info.isSoftwareOnly) {
                    return@firstOrNull false
                }
                val supportsHevc = info.supportedTypes.any {
                    it.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)
                }
                if (!supportsHevc) {
                    return@firstOrNull false
                }
                val caps = info.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_HEVC)
                val hasMain = caps.profileLevels.any { pl ->
                    pl.profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain
                }
                val hasFlexibleYuv = caps.colorFormats.contains(
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible,
                )
                val videoCaps = caps.videoCapabilities
                val supportsSize = videoCaps != null && (
                    videoCaps.areSizeAndRateSupported(width, height, fps.toDouble()) ||
                        videoCaps.isSizeSupported(width, height)
                    )
                hasMain && hasFlexibleYuv && supportsSize
            }?.name
        } catch (err: Exception) {
            Log.w(TAG, "hasHardware8BitHevcEncoder query failed for ${width}x${height}@$fps", err)
            null
        }
    }

    internal fun findHardwareSurfaceEncoderName(
        mime: String,
        width: Int,
        height: Int,
        fps: Int,
        is10BitLog: Boolean,
    ): String? {
        if (is10BitLog) {
            return findHardware10BitSurfaceHevcEncoderName(width, height, fps)
        }
        val requiredProfile = if (mime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)) {
            MediaCodecInfo.CodecProfileLevel.HEVCProfileMain
        } else {
            null
        }
        return try {
            regularEncoderInfos().firstOrNull { info ->
                isHardwareAcceleratedEncoder(info) &&
                    supports8BitSurfaceMime(info, mime, width, height, fps, requiredProfile)
            }?.name
        } catch (err: Exception) {
            Log.w(TAG, "findHardwareSurfaceEncoderName query failed for $mime ${width}x${height}@$fps", err)
            null
        }
    }

    /**
     * Selects the best hardware-accelerated 8-bit `COLOR_FormatSurface` video encoder MIME type
     * (`video/hevc` Main preferred, falling back to `video/avc`) for [width] × [height] @ [fps],
     * or `null` when only software encoders exist (allowing graceful fallback to CPU staging).
     */
    fun selectHardware8BitSurfaceEncoderMime(width: Int, height: Int, fps: Int): String? {
        return try {
            val infos = regularEncoderInfos()
            val supportsHevcSurface = infos.any { info ->
                isHardwareAcceleratedEncoder(info) &&
                    supports8BitSurfaceMime(
                        info = info,
                        mime = MediaFormat.MIMETYPE_VIDEO_HEVC,
                        width = width,
                        height = height,
                        fps = fps,
                        requiredProfile = MediaCodecInfo.CodecProfileLevel.HEVCProfileMain,
                    )
            }
            if (supportsHevcSurface) {
                return MediaFormat.MIMETYPE_VIDEO_HEVC
            }
            val supportsAvcSurface = infos.any { info ->
                isHardwareAcceleratedEncoder(info) &&
                    supports8BitSurfaceMime(
                        info = info,
                        mime = MediaFormat.MIMETYPE_VIDEO_AVC,
                        width = width,
                        height = height,
                        fps = fps,
                        requiredProfile = null,
                    )
            }
            if (supportsAvcSurface) MediaFormat.MIMETYPE_VIDEO_AVC else null
        } catch (err: Exception) {
            Log.w(TAG, "selectHardware8BitSurfaceEncoderMime query failed for ${width}x${height}@$fps", err)
            null
        }
    }

    private fun isHardwareAcceleratedEncoder(info: MediaCodecInfo): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            info.isHardwareAccelerated && !info.isSoftwareOnly
        } else {
            !info.name.startsWith(SOFTWARE_CODEC_PREFIX, ignoreCase = true)
        }

    private fun supports8BitSurfaceMime(
        info: MediaCodecInfo,
        mime: String,
        width: Int,
        height: Int,
        fps: Int,
        requiredProfile: Int?,
    ): Boolean {
        if (info.supportedTypes.none { it.equals(mime, ignoreCase = true) }) {
            return false
        }
        val caps = info.getCapabilitiesForType(mime)
        val hasSurface = caps.colorFormats.contains(
            MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
        )
        if (!hasSurface) {
            return false
        }
        if (requiredProfile != null && caps.profileLevels.none { it.profile == requiredProfile }) {
            return false
        }
        val videoCaps = caps.videoCapabilities ?: return false
        return videoCaps.areSizeAndRateSupported(width, height, fps.toDouble()) ||
            videoCaps.isSizeSupported(width, height)
    }

    /**
     * Checks whether [MediaCodecList] has a hardware/regular video encoder supporting
     * [width] x [height] @ [fps] (`S7`, `S16.3`).
     */
    fun isVideoModeSupportedByEncoder(width: Int, height: Int, fps: Int): Boolean {
        return try {
            val infos = regularEncoderInfos()
            if (infos.isEmpty()) {
                return isWithinFallbackEncodeBounds(width, height, fps)
            }
            infos.any { info ->
                info.supportedTypes.any { mime ->
                    if (mime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true) ||
                        mime.equals(MediaFormat.MIMETYPE_VIDEO_AVC, ignoreCase = true)
                    ) {
                        val videoCaps = info.getCapabilitiesForType(mime).videoCapabilities
                        videoCaps != null && (
                            videoCaps.areSizeAndRateSupported(width, height, fps.toDouble()) ||
                                videoCaps.isSizeSupported(width, height)
                            )
                    } else {
                        false
                    }
                }
            }
        } catch (err: Exception) {
            Log.w(TAG, "isVideoModeSupportedByEncoder query failed for ${width}x${height}@$fps", err)
            isWithinFallbackEncodeBounds(width, height, fps)
        }
    }

    private fun escapeJsonString(raw: String): String {
        val sb = StringBuilder(raw.length + 2).append('"')
        for (ch in raw) {
            when {
                ch == '"' -> sb.append("\\\"")
                ch == '\\' -> sb.append("\\\\")
                ch == '\b' -> sb.append("\\b")
                ch == '\u000C' -> sb.append("\\f")
                ch == '\n' -> sb.append("\\n")
                ch == '\r' -> sb.append("\\r")
                ch == '\t' -> sb.append("\\t")
                ch.code < JSON_CONTROL_CHAR_LIMIT -> sb.append("\\u00")
                    .append(JSON_HEX_DIGITS[(ch.code ushr JSON_HIGH_NIBBLE_SHIFT) and JSON_NIBBLE_MASK])
                    .append(JSON_HEX_DIGITS[ch.code and JSON_NIBBLE_MASK])
                else -> sb.append(ch)
            }
        }
        return sb.append('"').toString()
    }

    private fun encodeJsonValue(value: Any?): String = when (value) {
        null -> "null"
        is Boolean -> value.toString()
        is Number -> if (value.toDouble().isFinite()) value.toString() else "0"
        is String -> escapeJsonString(value)
        is BooleanArray -> value.joinToString(",", "[", "]") { it.toString() }
        is ByteArray -> value.joinToString(",", "[", "]") { it.toString() }
        is ShortArray -> value.joinToString(",", "[", "]") { it.toString() }
        is IntArray -> value.joinToString(",", "[", "]") { it.toString() }
        is LongArray -> value.joinToString(",", "[", "]") { it.toString() }
        is FloatArray -> value.joinToString(",", "[", "]") { if (it.isFinite()) it.toString() else "0" }
        is DoubleArray -> value.joinToString(",", "[", "]") { if (it.isFinite()) it.toString() else "0" }
        is Array<*> -> value.joinToString(",", "[", "]") { encodeJsonValue(it) }
        is Iterable<*> -> value.joinToString(",", "[", "]") { encodeJsonValue(it) }
        is Map<*, *> -> value.entries.joinToString(",", "{", "}") { (k, v) ->
            "${escapeJsonString(k.toString())}:${encodeJsonValue(v)}"
        }
        else -> escapeJsonString(value.toString())
    }

    /**
     * Delegates RFC 8259 recipe JSON parsing, merging, and `"film_stock"` fallback injection to
     * Rust `serde_json` (`video_pipeline::merge_recipe_json_with_overrides`).
     */
    internal fun mergeRecipeJsonWithMap(
        recipeJson: String,
        recipe: Map<String, Any?>? = null,
        fallbackStockName: String? = null,
    ): String {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val overrideJson = recipe?.takeIf { it.isNotEmpty() }?.let { encodeJsonValue(it) }
        return FilmicNativePreviewBridge.mergeRecipeJsonWithOverridesNative(
            baseJson = recipeJson,
            overrideJson = overrideJson,
            fallbackStock = fallbackStockName,
        )
    }

    /**
     * Scopes Rust's thread-local video recipe override to [block] on the active grading worker
     * thread, unconditionally clearing it (`""`) in `finally` so pooled/UI threads never leak state.
     */
    internal inline fun <T> withScopedNativeVideoRecipe(
        recipeJson: String,
        enabled: Boolean = true,
        syncNative: (String) -> Unit = { FilmicNativePreviewBridge.parseRecipeGradeParams(it) },
        block: () -> T,
    ): T {
        val shouldSync = enabled && recipeJson.isNotBlank()
        if (shouldSync) syncNative(recipeJson)
        return try {
            block()
        } finally {
            if (shouldSync) syncNative("")
        }
    }

    /**
     * Purely parses 8-float grading parameters from [recipeJson] and optional [recipeMap] in Rust
     * (`S16.3`), clearing Rust's thread-local recipe override in `finally` so MethodChannel callers
     * (such as [VideoRecordingSession]) never retain stale `THREAD_VIDEO_RECIPE_OVERRIDE` state.
     */
    fun parseRecipeGradeParams(
        recipeJson: String,
        recipeMap: Map<String, Any?>? = null,
        nativeParse: ((String) -> FloatArray?)? = null,
    ): RecipeGradeParams {
        val effectiveJson = mergeRecipeJsonWithMap(recipeJson, recipeMap)
        val nativeFloats = if (nativeParse != null) {
            try {
                nativeParse(effectiveJson)
            } finally {
                nativeParse("")
            }
        } else {
            FilmicNativePreviewBridge.parseRecipeGradeParamsPure(effectiveJson)
        }
        if (nativeFloats != null && nativeFloats.size >= 8) {
            return RecipeGradeParams(
                exposureEv = nativeFloats[0], contrast = nativeFloats[1],
                warmth = nativeFloats[2], tint = nativeFloats[3],
                saturation = nativeFloats[4], highlightRolloff = nativeFloats[5],
                shadowLift = nativeFloats[6], grainAmount = nativeFloats[7],
            )
        }
        return RecipeGradeParams()
    }

    /**
     * Generates a structured 8-bar color + luma gradient RGB test pattern (`width * height * 3`)
     * in Rust via [FilmicNativePreviewBridge].
     */
    fun buildStructuredTestPatternRgb(width: Int, height: Int): ByteArray =
        FilmicNativePreviewBridge.buildStructuredTestPatternRgb(width, height)

    /**
     * Performs ACEScct / HLG10 Log-to-linear decoding, 3x3 AP1->sRGB color matrix multiplication,
     * exposure/warmth/tint/saturation grading, S-curve tone mapping, and silver-halide film grain
     * synthesis across [rgbBytes] in place in Rust (`S7`, `S7b`, `S16.3`).
     */
    fun gradeRgbFrameInPlace(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
        logSource: String,
        params: RecipeGradeParams,
        frameSeed: Int,
        isAlreadyLogEncoded: Boolean = false,
    ): Boolean {
        val isHlg = logSource == LogSourceWire.HLG10.wire
        val ok = FilmicNativePreviewBridge.gradeRgbFrameInPlace(
            rgbBytes = rgbBytes,
            width = width,
            height = height,
            isHlg = isHlg,
            exposureEv = params.exposureEv,
            contrast = params.contrast,
            warmth = params.warmth,
            tint = params.tint,
            saturation = params.saturation,
            highlightRolloff = params.highlightRolloff,
            shadowLift = params.shadowLift,
            grainAmount = params.grainAmount,
            frameSeed = frameSeed,
            isAlreadyLogEncoded = isAlreadyLogEncoded,
        )
        if (!ok) {
            Log.w(TAG, "gradeRgbFrameInPlace failed for ${width}x$height ($logSource)")
        }
        return ok
    }

    /**
     * Grades [rgbBytes] in place using the full `DevelopmentRecipe` still-image pipeline (`S22.2`).
     */
    fun gradeRgbWithRecipeInPlace(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
        recipeJson: String?,
        stockName: String?,
        frameSeed: Long,
        fallbackParams: RecipeGradeParams,
        logSource: String = LogSourceWire.NONE.wire,
    ) {
        val graded = FilmicNativePreviewBridge.gradeRgbWithRecipeInPlace(
            rgbBytes = rgbBytes,
            width = width,
            height = height,
            recipeJson = recipeJson,
            stockName = stockName,
            frameSeed = frameSeed,
        )
        if (!graded) {
            val effectiveJson = mergeRecipeJsonWithMap(recipeJson.orEmpty(), fallbackStockName = stockName)
            withScopedNativeVideoRecipe(effectiveJson) {
                gradeRgbFrameInPlace(
                    rgbBytes = rgbBytes, width = width, height = height, logSource = logSource,
                    params = fallbackParams, frameSeed = frameSeed.toInt(), isAlreadyLogEncoded = false,
                )
            }
        }
    }

    /**
     * Inspects [sourceFile] using [MediaMetadataRetriever] to read real video dimensions,
     * duration, frame rate, orientation, and the first video frame at `t = 0`.
     * If [MediaMetadataRetriever] cannot decode a synthetic test file, logs with [Log.w]
     * and falls back to synthetic container header inspection + a structured test pattern.
     */
    fun inspectAndExtractSourceClip(
        sourceFile: File,
        defaultWidth: Int,
        defaultHeight: Int,
        defaultFps: Int,
        defaultDurationMs: Int,
        defaultOrientationDegrees: Int,
    ): ExtractedClipSource {
        var width = defaultWidth
        var height = defaultHeight
        var fps = defaultFps
        var durationMs = defaultDurationMs
        var orientationDegrees = defaultOrientationDegrees

        parseSyntheticMp4Header(sourceFile)?.let { header ->
            width = header.width
            height = header.height
            fps = header.fps
            durationMs = header.durationMs
            orientationDegrees = header.orientationDegrees
        }

        val extractedFromRetriever = if (sourceFile.exists() && sourceFile.length() > 0L) {
            VideoClipMediaInspector.extractFrameFromRetriever(
                sourceFile, width, height, fps, durationMs, orientationDegrees,
            )
        } else {
            Log.w(TAG, "Source clip missing or empty at ${sourceFile.absolutePath}; using structured test pattern")
            null
        }

        if (extractedFromRetriever != null) {
            width = extractedFromRetriever.width
            height = extractedFromRetriever.height
            fps = extractedFromRetriever.fps
            durationMs = extractedFromRetriever.durationMs
            orientationDegrees = extractedFromRetriever.orientationDegrees
        }

        val posterW = extractedFromRetriever?.posterWidth ?: POSTER_DEFAULT_WIDTH
        val posterH = extractedFromRetriever?.posterHeight ?: POSTER_DEFAULT_HEIGHT
        val finalPosterRgb = extractedFromRetriever?.posterRgb ?: buildStructuredTestPatternRgb(posterW, posterH)
        return ExtractedClipSource(
            width = width,
            height = height,
            fps = fps,
            durationMs = durationMs,
            orientationDegrees = orientationDegrees,
            posterWidth = posterW,
            posterHeight = posterH,
            posterRgb = finalPosterRgb,
            decodedRealFrame = extractedFromRetriever?.decodedRealFrame ?: false,
            frameCount = extractedFromRetriever?.frameCount,
            gpsLocation = extractedFromRetriever?.gpsLocation,
        )
    }

    /**
     * BMP poster (`S7`) of the first non-black frame of the MP4 at [clipFile], or `null` when the
     * file has no decodable video frame.
     */
    fun extractPosterBmpFromClip(clipFile: File): ByteArray? =
        VideoClipMediaInspector.extractPosterBmpFromClip(clipFile)

    /**
     * Inspects a recorded or interrupted fragmented MP4 clip at [clipFile] for crash-recovery
     * adoption, returning `null` when missing, empty, or containing zero decodable video samples.
     */
    internal fun inspectVideoClip(clipFile: File): VideoClipMediaInspector.InspectedVideoClip? =
        VideoClipMediaInspector.inspectVideoClip(clipFile)

    /**
     * Extracts [frameCount] evenly spaced downscaled BMP preview frames from [clipFile]
     * so Film Lab's continuous video timeline scrubber can inspect real frames across any
     * recorded clip without retaining full-resolution bitmaps in RAM.
     */
    fun extractScrubFrameBmpsFromClip(
        clipFile: File,
        frameCount: Int = DEFAULT_SCRUB_FRAME_COUNT,
        maxEdge: Int = DEFAULT_SCRUB_MAX_EDGE,
    ): List<ByteArray> = VideoClipMediaInspector.extractScrubFrameBmpsFromClip(clipFile, frameCount, maxEdge)

    /** Releases the cached interactive timeline scrub [android.media.MediaMetadataRetriever], if open. */
    fun releaseCachedScrubRetriever() = VideoClipMediaInspector.releaseCachedScrubRetriever()

    /**
     * Decodes a single frame near [timeMs] from [clipFile] as a downscaled BMP, reusing a cached
     * [android.media.MediaMetadataRetriever] across interactive timeline drags.
     */
    fun extractFrameBmpAtTimeMs(
        clipFile: File,
        timeMs: Long,
        maxEdge: Int = DEFAULT_SINGLE_FRAME_MAX_EDGE,
        exactFrame: Boolean = true,
    ): ByteArray? = VideoClipMediaInspector.extractFrameBmpAtTimeMs(clipFile, timeMs, maxEdge, exactFrame)

    private data class SyntheticMp4Header(
        val width: Int,
        val height: Int,
        val fps: Int,
        val durationMs: Int,
        val orientationDegrees: Int,
    )

    private fun parseSyntheticMp4Header(file: File): SyntheticMp4Header? {
        if (!file.exists() || file.length() < MIN_SYNTHETIC_MOOV_PARSE_SIZE) {
            return null
        }
        return try {
            val bytes = file.inputStream().use { stream ->
                val headerBuf = ByteArray(MIN_SYNTHETIC_MOOV_PARSE_SIZE)
                val read = stream.read(headerBuf)
                if (read < MIN_SYNTHETIC_MOOV_PARSE_SIZE) null else headerBuf
            } ?: return null
            val parsed = FilmicNativePreviewBridge.parseSyntheticMp4Header(bytes)
            if (parsed != null && parsed.size >= 5) {
                SyntheticMp4Header(
                    width = parsed[0],
                    height = parsed[1],
                    fps = parsed[2],
                    durationMs = parsed[3],
                    orientationDegrees = parsed[4],
                )
            } else {
                null
            }
        } catch (err: Exception) {
            Log.w(TAG, "Synthetic MP4 header check skipped for ${file.name}: ${err.message}", err)
            null
        }
    }

    fun buildXmpSidecarXml(
        recipeJson: String,
        logSource: String,
        width: Int,
        height: Int,
        fps: Int,
    ): String = FilmicNativePreviewBridge.buildXmpSidecarXml(
        recipeJson = recipeJson,
        logSource = logSource,
        width = width,
        height = height,
        fps = fps,
    ) ?: ""

    fun xmpSidecarMatchesRecipe(xmpXml: String, targetRecipeJson: String): Boolean =
        FilmicNativePreviewBridge.xmpSidecarMatchesRecipe(xmpXml, targetRecipeJson)

    fun buildMp4ColrBox10Bit(logSource: String): ByteArray =
        FilmicNativePreviewBridge.buildMp4ColrBox10Bit(logSource)

    fun encodeRgbToBmp(width: Int, height: Int, rgbBytes: ByteArray): ByteArray =
        FilmicNativePreviewBridge.encodeRgbToBmpBottomUp(rgbBytes, width, height)

    fun benchmarkVideoModes(): List<Map<String, Any>> {
        val canExport4k = isVideoModeSupportedByEncoder(RES_4K_W, RES_4K_H, FPS_24)
        val canExport1080p = isVideoModeSupportedByEncoder(RES_1080P_W, RES_1080P_H, FPS_24)
        val canExport720p = isVideoModeSupportedByEncoder(RES_720P_W, RES_720P_H, FPS_24)
        val entries = FilmicNativePreviewBridge.planAndBenchmarkVideoModes(
            hardwareFormats = IntArray(0),
            canExport4k = canExport4k,
            canExport1080p = canExport1080p,
            canExport720p = canExport720p,
        )
        val modeCount = entries.size / BENCHMARK_FIELD_STRIDE
        val results = ArrayList<Map<String, Any>>(modeCount)
        for (idx in 0 until modeCount) {
            val base = idx * BENCHMARK_FIELD_STRIDE
            val w = entries[base].toInt()
            val h = entries[base + 1].toInt()
            val fps = entries[base + 2].toInt()
            val measuredMs = entries[base + 3]
            val budgetMs = entries[base + 4]
            val dropped = entries[base + 5].toInt()
            val hwEncoderSupported = isVideoModeSupportedByEncoder(w, h, fps)
            val sustainable = hwEncoderSupported && entries[base + 6] > 0.5 && measuredMs <= budgetMs && dropped == 0
            results.add(
                mapOf(
                    CameraKey.WIDTH to w,
                    CameraKey.HEIGHT to h,
                    CameraKey.FPS to fps,
                    CameraKey.MEASURED_FRAME_MS to measuredMs,
                    CameraKey.DROPPED_FRAMES to if (hwEncoderSupported) dropped else 1,
                    CameraKey.IS_SUSTAINABLE to sustainable,
                ),
            )
        }
        return results
    }

    private const val BENCHMARK_FIELD_STRIDE = 7
    private const val RES_720P_W = 1280
    private const val RES_720P_H = 720
    private const val RES_1080P_W = 1920
    private const val RES_1080P_H = 1080
    private const val RES_4K_W = 3840
    private const val RES_4K_H = 2160
    private const val FPS_24 = 24
    private const val DEFAULT_SCRUB_FRAME_COUNT = VideoClipMediaInspector.DEFAULT_SCRUB_FRAME_COUNT
    private const val DEFAULT_SCRUB_MAX_EDGE = VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE
    private const val DEFAULT_SINGLE_FRAME_MAX_EDGE = VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE
}
