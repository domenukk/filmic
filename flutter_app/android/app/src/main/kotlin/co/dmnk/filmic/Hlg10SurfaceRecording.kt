package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.params.DynamicRangeProfiles
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.util.Log
import android.view.Surface
import androidx.annotation.RequiresApi
import java.io.File
import kotlin.math.abs

/**
 * Hardware-Surface 10-bit HLG (`DynamicRangeProfiles.HLG10`) recording planner and encoder
 * factory (`S7b`).
 *
 * Routes Camera2's 10-bit HLG stream straight into a `MediaCodec` `COLOR_FormatSurface` HEVC
 * Main10 encoder over hardware Gralloc/DMA-BUF with zero per-frame CPU pixel copies during live
 * capture. Orientation is recorded lossless as the muxer container rotation hint (`tkhd`
 * matrix) with `OutputConfiguration.MIRROR_MODE_NONE` so post-capture grading rotates and grades
 * the untouched 10-bit BT.2020 HLG negative in Rust.
 */
internal object Hlg10SurfaceRecording {
    private const val TAG = "FilmicHlg10Surface"

    const val API_LEVEL_TIRAMISU = Build.VERSION_CODES.TIRAMISU
    const val API_LEVEL_SDR_SURFACE = Build.VERSION_CODES.M
    const val MODE_SURFACE_HLG10 = "surface-hlg10"
    const val MODE_SURFACE_SDR = "surface-sdr"
    const val MAX_HARDWARE_LONG_SIDE = 3840
    const val MAX_HARDWARE_SHORT_SIDE = 2160
    const val MAX_P010_PREVIEW_LONG_SIDE = 1920
    const val MAX_P010_PREVIEW_SHORT_SIDE = 1440
    const val MIN_VIDEO_DIM = 64
    const val HLG10_I_FRAME_INTERVAL_SECONDS = 1
    const val MIN_HLG10_BITRATE_BPS = 12_000_000
    const val MAX_HLG10_BITRATE_BPS = 60_000_000
    const val NO_BASE_PTS_US = Long.MIN_VALUE
    const val NO_SWITCH_FENCE_RAW_US = Long.MAX_VALUE
    const val XMP_ROTATION_SPANS_ATTR = "filmic:RotationSpans"
    private const val DEFAULT_RECIPE_JSON = "{}"
    private const val KEY_MAX_B_FRAMES_LEGACY = "max-bframes"

    private const val BITS_PER_PIXEL_HLG10 = 0.25
    private const val DEFAULT_ASPECT_TOLERANCE = 0.05
    private const val NANOS_PER_SECOND = 1_000_000_000L
    private const val FPS_DURATION_TOLERANCE_NS = 500_000L
    private const val MAX_SHARED_CLOCK_ORIGIN_SKEW_US = 5_000_000L
    private const val EVEN_PARITY_MASK = 1
    private const val MIN_PTS_STEP_US = 1L
    private const val STRAIGHT_ANGLE_DEGREES = 180
    private const val FULL_TURN_DEGREES = 360
    private const val MIN_MUXER_LAT_DEG = -90.0
    private const val MAX_MUXER_LAT_DEG = 90.0
    private const val MIN_MUXER_LON_DEG = -180.0
    private const val MAX_MUXER_LON_DEG = 180.0
    private const val EXT_MP4 = ".mp4"
    private const val EXT_XMP = ".xmp"
    private const val RDF_DESCRIPTION_OPEN = "<rdf:Description"

    /** Applies validated finite WGS-84 `(latitude, longitude)` coordinates to [muxer] before start. */
    fun applyMuxerLocationIfValid(muxer: VideoRecordingMuxer?, latitudeDeg: Double?, longitudeDeg: Double?) {
        val target = muxer ?: return
        val lat = latitudeDeg ?: return
        val lon = longitudeDeg ?: return
        if (!lat.isFinite() || !lon.isFinite()) return
        if (lat < MIN_MUXER_LAT_DEG || lat > MAX_MUXER_LAT_DEG) return
        if (lon < MIN_MUXER_LON_DEG || lon > MAX_MUXER_LON_DEG) return
        val latFloat = lat.toFloat().coerceIn(MIN_MUXER_LAT_DEG.toFloat(), MAX_MUXER_LAT_DEG.toFloat())
        val lonFloat = lon.toFloat().coerceIn(MIN_MUXER_LON_DEG.toFloat(), MAX_MUXER_LON_DEG.toFloat())
        runCatching { target.setLocation(latFloat, lonFloat) }
            .onFailure { err -> Log.w(TAG, "VideoRecordingMuxer.setLocation skipped: ${err.message}", err) }
    }

    /** Viewfinder stream strategy negotiated from `getProfileCaptureRequestConstraints(HLG10)`. */
    enum class Hlg10PreviewMode {
        /** `HLG10` co-exists with `STANDARD`: attach HLG10 encoder Surface alongside 8-bit YUV preview. */
        STANDARD_YUV_420,
        /** `HLG10` only combines with `HLG10` (e.g. Pixel Fold / Pixel 9 Pro): pair with 10-bit `YCBCR_P010` preview. */
        P010_HLG10,
    }

    data class Hlg10SurfacePlan(
        val sensorSize: EncodeSize,
        val uprightSize: EncodeSize,
        val muxerRotationDegrees: Int,
        val fps: Int,
        val bitrateBps: Int,
        val previewMode: Hlg10PreviewMode = Hlg10PreviewMode.STANDARD_YUV_420,
        val p010PreviewSize: EncodeSize? = null,
        val is10BitLog: Boolean = true,
        val codecMime: String = MediaFormat.MIMETYPE_VIDEO_HEVC,
    ) {
        val telemetryMode: String
            get() = if (is10BitLog) MODE_SURFACE_HLG10 else MODE_SURFACE_SDR
    }

    /** Pure, JVM-testable hardware `COLOR_FormatSurface` encoder format specification. */
    data class SurfaceEncoderFormatSpec(
        val mime: String,
        val width: Int,
        val height: Int,
        val colorFormat: Int,
        val profile: Int,
        val bitrateBps: Int,
        val bitrateMode: Int?,
        val fps: Int,
        val iFrameIntervalSeconds: Int,
        val colorStandard: Int,
        val colorTransfer: Int,
        val colorRange: Int,
        val recorded10BitLog: Boolean,
        val logSource: String,
        val telemetryMode: String,
    )

    data class NormalizedSurfacePts(
        val basePtsUs: Long,
        val presentationTimeUs: Long,
    )

    /**
     * Per-segment clockwise rotation delta (relative to the container `tkhd` rotation hint) recorded
     * when switching between rear and front cameras on a persistent `HLG10` `MediaCodec` `Surface`.
     */
    data class RotationSpan(
        val startPtsUs: Long,
        val extraRotationDegrees: Int,
    )

    /** Extra clockwise degrees (`0`, `90`, `180`, `270`) needed on top of [initialMuxerRotation]. */
    fun computeExtraRotationDegrees(initialMuxerRotation: Int, targetMuxerRotation: Int): Int {
        val raw = (targetMuxerRotation - initialMuxerRotation) % FULL_TURN_DEGREES
        return if (raw < 0) raw + FULL_TURN_DEGREES else raw
    }

    /**
     * Resolves a compatible [Hlg10SurfacePlan] for hot-swapping [targetSelection] onto an already
     * running hardware `MediaCodec` `Surface` (both 10-bit `HLG10` and 8-bit BT.709 SDR) configured
     * with [activePlan], or `null` when dimensions, dynamic range, codec, clock domain, or upright
     * aspect ratio are incompatible.
     */
    fun resolveCompatibleSwitchPlan(
        activePlan: Hlg10SurfacePlan,
        activeHasRealtimeTimestamps: Boolean,
        targetSelection: CameraSelection,
        deviceOrientationDegrees: Int,
    ): Hlg10SurfacePlan? {
        if (!activeHasRealtimeTimestamps || !targetSelection.hasRealtimeSensorTimestamps) {
            return null
        }
        val targetPlan = if (activePlan.is10BitLog) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                targetSelection.supportedLogSource != LogSourceWire.HLG10 ||
                !targetSelection.supports10BitHdrEncode
            ) {
                return null
            }
            resolveSurfacePlan(
                selection = targetSelection,
                requestedWidth = activePlan.uprightSize.width,
                requestedHeight = activePlan.uprightSize.height,
                fps = activePlan.fps,
                deviceOrientationDegrees = deviceOrientationDegrees,
            )
        } else {
            resolveSdrSurfacePlan(
                selection = targetSelection,
                requestedWidth = activePlan.uprightSize.width,
                requestedHeight = activePlan.uprightSize.height,
                fps = activePlan.fps,
                deviceOrientationDegrees = deviceOrientationDegrees,
                preferredMime = activePlan.codecMime,
            )
        } ?: return null
        if (targetPlan.is10BitLog != activePlan.is10BitLog ||
            !targetPlan.codecMime.equals(activePlan.codecMime, ignoreCase = true) ||
            targetPlan.sensorSize != activePlan.sensorSize ||
            targetPlan.uprightSize != activePlan.uprightSize
        ) {
            return null
        }
        val extraDeg = computeExtraRotationDegrees(
            initialMuxerRotation = activePlan.muxerRotationDegrees,
            targetMuxerRotation = targetPlan.muxerRotationDegrees,
        )
        return if (extraDeg % STRAIGHT_ANGLE_DEGREES == 0) targetPlan else null
    }

    fun serializeRotationSpans(spans: List<RotationSpan>): String =
        spans
            .sortedBy { it.startPtsUs }
            .joinToString(",") { span ->
                val normDeg = ((span.extraRotationDegrees % FULL_TURN_DEGREES) + FULL_TURN_DEGREES) % FULL_TURN_DEGREES
                "${span.startPtsUs.coerceAtLeast(0L)}:$normDeg"
            }

    fun parseRotationSpans(encoded: String?): List<RotationSpan> {
        if (encoded.isNullOrBlank()) return emptyList()
        return encoded.split(',').mapNotNull { token ->
            val parts = token.trim().split(':')
            if (parts.size != 2) return@mapNotNull null
            val pts = parts[0].toLongOrNull() ?: return@mapNotNull null
            val deg = parts[1].toIntOrNull() ?: return@mapNotNull null
            val normDeg = ((deg % FULL_TURN_DEGREES) + FULL_TURN_DEGREES) % FULL_TURN_DEGREES
            if (pts >= 0L && normDeg % VideoFrameGeometry.QUARTER_TURN_DEGREES == 0) {
                RotationSpan(startPtsUs = pts, extraRotationDegrees = normDeg)
            } else {
                null
            }
        }.sortedBy { it.startPtsUs }
    }

    fun extraRotationAtPtsUs(spans: List<RotationSpan>, ptsUs: Long): Int {
        var active = 0
        for (span in spans) {
            if (ptsUs >= span.startPtsUs) {
                active = span.extraRotationDegrees
            } else {
                break
            }
        }
        return active
    }

    fun injectRotationSpansIntoXmp(xmpXml: String, spans: List<RotationSpan>): String {
        if (xmpXml.isBlank() || spans.none { it.extraRotationDegrees != 0 }) {
            return xmpXml
        }
        val serialized = serializeRotationSpans(spans)
        val descIdx = xmpXml.indexOf(RDF_DESCRIPTION_OPEN)
        if (descIdx < 0) return xmpXml
        val insertAt = descIdx + RDF_DESCRIPTION_OPEN.length
        return buildString(xmpXml.length + serialized.length + 32) {
            append(xmpXml, 0, insertAt)
            append(' ')
            append(XMP_ROTATION_SPANS_ATTR)
            append("=\"")
            append(serialized)
            append('"')
            append(xmpXml, insertAt, xmpXml.length)
        }
    }

    fun extractRotationSpansFromXmp(xmpXml: String): List<RotationSpan> {
        val marker = "$XMP_ROTATION_SPANS_ATTR=\""
        val start = xmpXml.indexOf(marker)
        if (start < 0) return emptyList()
        val valStart = start + marker.length
        val valEnd = xmpXml.indexOf('"', valStart)
        if (valEnd <= valStart) return emptyList()
        return parseRotationSpans(xmpXml.substring(valStart, valEnd))
    }

    fun readRotationSpansFromSidecar(videoFile: File): List<RotationSpan> {
        val name = videoFile.name
        val xmpName = if (name.endsWith(EXT_MP4, ignoreCase = true)) {
            name.dropLast(EXT_MP4.length) + EXT_XMP
        } else {
            name + EXT_XMP
        }
        val xmpFile = File(videoFile.parentFile, xmpName)
        if (!xmpFile.isFile) return emptyList()
        val text = runCatching { xmpFile.readText() }
            .onFailure { Log.w(TAG, "Failed reading XMP rotation spans from ${xmpFile.name}: ${it.message}") }
            .getOrNull() ?: return emptyList()
        return extractRotationSpansFromXmp(text)
    }

    /**
     * Rebases hardware `Surface` encoder timestamps (Camera2 `SENSOR_TIMESTAMP` in µs) onto a
     * monotonic timeline shared with [AudioPresentationClock] when [recordingOriginUs] lies in the
     * same `elapsedRealtime` domain, falling back to first-frame rebase on `UPTIME` sensors.
     */
    fun normalizeSurfacePtsUs(
        rawPtsUs: Long,
        currentBasePtsUs: Long,
        lastPtsUs: Long,
        recordingOriginUs: Long = NO_BASE_PTS_US,
    ): NormalizedSurfacePts {
        val base = when {
            currentBasePtsUs != NO_BASE_PTS_US -> currentBasePtsUs
            recordingOriginUs != NO_BASE_PTS_US &&
                rawPtsUs >= recordingOriginUs &&
                (rawPtsUs - recordingOriginUs) <= MAX_SHARED_CLOCK_ORIGIN_SKEW_US -> recordingOriginUs
            else -> rawPtsUs
        }
        val rebased = (rawPtsUs - base).coerceAtLeast(0L)
        val monotonic = if (lastPtsUs < 0L) {
            rebased
        } else {
            maxOf(rebased, lastPtsUs + MIN_PTS_STEP_US)
        }
        return NormalizedSurfacePts(basePtsUs = base, presentationTimeUs = monotonic)
    }

    /**
     * Whether a preview frame captured at [captureNanos] comes from the capture session set up by
     * the last Surface attach / detach (finished at [switchedAtNanos]): the two sessions crop the
     * preview with different ISP zoom ratios. `false` while that switch still runs ([switching]).
     */
    fun isPreviewFrameAfterSessionSwitch(
        switching: Boolean,
        captureNanos: Long,
        switchedAtNanos: Long,
    ): Boolean = !switching && captureNanos >= switchedAtNanos

    /**
     * Pure capability gate for zero-copy Camera2 `HLG10` `Surface` recording.
     */
    fun canUseHlg10Surface(
        sdkInt: Int,
        record10BitLog: Boolean,
        effectiveLogSource: String,
        supportedLogSource: LogSourceWire,
        supports10BitHdrEncode: Boolean,
    ): Boolean = sdkInt >= API_LEVEL_TIRAMISU &&
        record10BitLog &&
        supports10BitHdrEncode &&
        supportedLogSource == LogSourceWire.HLG10 &&
        effectiveLogSource == LogSourceWire.HLG10.wire

    /**
     * Pure capability gate for zero-copy Camera2 8-bit BT.709 SDR `COLOR_FormatSurface` recording.
     */
    fun canUseSdrSurface(
        sdkInt: Int,
        record10BitLog: Boolean,
        surfaceEncoderMime: String?,
    ): Boolean = sdkInt >= API_LEVEL_SDR_SURFACE &&
        !record10BitLog &&
        !surfaceEncoderMime.isNullOrBlank()

    /**
     * Normalizes the captured [FilmRecipe] JSON persisted into the companion `.xmp` sidecar for
     * zero-copy 8-bit SDR `COLOR_FormatSurface` clips so Darkroom / Film Lab always grades the
     * clip non-destructively with its capture-time recipe.
     */
    fun resolveEffectiveRecipeJson(recipeJson: String?): String =
        recipeJson?.trim()?.takeIf { it.isNotEmpty() } ?: DEFAULT_RECIPE_JSON

    /**
     * Builds a pure [Hlg10SurfacePlan] for standard 8-bit BT.709 SDR hardware `Surface` recording.
     */
    fun buildSdrSurfacePlan(
        availableSizes: List<EncodeSize>,
        requestedWidth: Int,
        requestedHeight: Int,
        fps: Int,
        sensorOrientationDegrees: Int,
        facing: LensFacingWire,
        deviceOrientationDegrees: Int,
        codecMime: String,
    ): Hlg10SurfacePlan? {
        val safeFps = fps.coerceAtLeast(1)
        val sensorSize = selectSensorVideoSize(
            availableSizes = availableSizes,
            requestedWidth = requestedWidth,
            requestedHeight = requestedHeight,
        ) ?: return null
        val muxerRotation = muxerOrientationHint(
            sensorOrientationDegrees = sensorOrientationDegrees,
            facing = facing,
            deviceOrientationDegrees = deviceOrientationDegrees,
        )
        val isHevc = codecMime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)
        val bitrateBps = VideoEncoderConfigurator.calculateTargetBitrate(
            encodeWidth = sensorSize.width,
            encodeHeight = sensorSize.height,
            fps = safeFps,
            isTrue10BitLog = false,
            useHevcSdr = isHevc,
        )
        return Hlg10SurfacePlan(
            sensorSize = sensorSize,
            uprightSize = uprightDisplaySize(sensorSize, muxerRotation),
            muxerRotationDegrees = muxerRotation,
            fps = safeFps,
            bitrateBps = bitrateBps,
            previewMode = Hlg10PreviewMode.STANDARD_YUV_420,
            p010PreviewSize = null,
            is10BitLog = false,
            codecMime = codecMime,
        )
    }

    /**
     * Builds the exact [SurfaceEncoderFormatSpec] for either 10-bit BT.2020 HLG10 or standard
     * 8-bit BT.709 SDR (`COLOR_STANDARD_BT709`, `COLOR_TRANSFER_SDR_VIDEO`, `COLOR_RANGE_LIMITED`)
     * zero-copy `COLOR_FormatSurface` recording.
     */
    fun buildSurfaceEncoderFormatSpec(plan: Hlg10SurfacePlan): SurfaceEncoderFormatSpec {
        val is10Bit = plan.is10BitLog
        val logSource = if (is10Bit) LogSourceWire.HLG10.wire else LogSourceWire.NONE.wire
        val colorMeta = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = is10Bit,
            logSource = logSource,
            isHardwareSurface = true,
        )
        val mime = if (is10Bit) MediaFormat.MIMETYPE_VIDEO_HEVC else plan.codecMime
        val isHevc = mime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)
        val profile = when {
            is10Bit -> colorMeta.hevcProfileOrNull ?: MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10
            isHevc -> MediaCodecInfo.CodecProfileLevel.HEVCProfileMain
            else -> MediaCodecInfo.CodecProfileLevel.AVCProfileHigh
        }
        val bitrateMode = if (is10Bit) null else MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR
        return SurfaceEncoderFormatSpec(
            mime = mime,
            width = plan.sensorSize.width,
            height = plan.sensorSize.height,
            colorFormat = MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
            profile = profile,
            bitrateBps = plan.bitrateBps,
            bitrateMode = bitrateMode,
            fps = plan.fps.coerceAtLeast(1),
            iFrameIntervalSeconds = HLG10_I_FRAME_INTERVAL_SECONDS,
            colorStandard = colorMeta.colorStandard,
            colorTransfer = colorMeta.colorTransfer,
            colorRange = colorMeta.colorRange,
            recorded10BitLog = is10Bit,
            logSource = logSource,
            telemetryMode = plan.telemetryMode,
        )
    }

    /**
     * Selects the best even-dimensioned sensor `MediaCodec` output size from [availableSizes] for
     * `(requestedWidth, requestedHeight)` within `(maxLongSide, maxShortSide)`.
     */
    fun selectSensorVideoSize(
        availableSizes: List<EncodeSize>,
        requestedWidth: Int,
        requestedHeight: Int,
        maxLongSide: Int = MAX_HARDWARE_LONG_SIDE,
        maxShortSide: Int = MAX_HARDWARE_SHORT_SIDE,
        aspectTolerance: Double = DEFAULT_ASPECT_TOLERANCE,
    ): EncodeSize? {
        val valid = availableSizes.filter { size ->
            size.width >= MIN_VIDEO_DIM &&
                size.height >= MIN_VIDEO_DIM &&
                (size.width and EVEN_PARITY_MASK) == 0 &&
                (size.height and EVEN_PARITY_MASK) == 0 &&
                maxOf(size.width, size.height) <= maxLongSide &&
                minOf(size.width, size.height) <= maxShortSide
        }
        if (valid.isEmpty()) return null

        val targetLong = maxOf(requestedWidth, requestedHeight).coerceIn(MIN_VIDEO_DIM, maxLongSide)
        val targetShort = minOf(requestedWidth, requestedHeight).coerceIn(MIN_VIDEO_DIM, maxShortSide)
        val targetAspect = targetLong.toDouble() / targetShort.toDouble()

        val aspectMatched = valid.filter { size ->
            val candLong = maxOf(size.width, size.height).toDouble()
            val candShort = minOf(size.width, size.height).toDouble()
            abs((candLong / candShort) - targetAspect) <= aspectTolerance
        }.ifEmpty { valid }

        val withinTarget = aspectMatched.filter { size ->
            maxOf(size.width, size.height) <= targetLong &&
                minOf(size.width, size.height) <= targetShort
        }.ifEmpty { aspectMatched }

        return withinTarget.minByOrNull { size ->
            abs(maxOf(size.width, size.height) - targetLong) +
                abs(minOf(size.width, size.height) - targetShort)
        }
    }

    /**
     * Clockwise `MediaMuxer.setOrientationHint` angle (`0`, `90`, `180`, `270`) that displays an
     * unmirrored (`OutputConfiguration.MIRROR_MODE_NONE`) sensor stream upright.
     */
    fun muxerOrientationHint(
        sensorOrientationDegrees: Int,
        facing: LensFacingWire,
        deviceOrientationDegrees: Int,
    ): Int = VideoFrameGeometry.stageTransform(
        sensorOrientationDegrees = sensorOrientationDegrees,
        facing = facing,
        deviceOrientationDegrees = deviceOrientationDegrees,
    ).rotationDegrees

    /**
     * Upright display dimensions after applying [muxerRotationDegrees] to [sensorSize].
     */
    fun uprightDisplaySize(sensorSize: EncodeSize, muxerRotationDegrees: Int): EncodeSize {
        val snapped = VideoFrameGeometry.snapToQuarterTurn(muxerRotationDegrees)
        return if (snapped == VideoFrameGeometry.QUARTER_TURN_DEGREES ||
            snapped == VideoFrameGeometry.THREE_QUARTER_TURN_DEGREES
        ) {
            EncodeSize(sensorSize.height, sensorSize.width)
        } else {
            sensorSize
        }
    }

    fun targetBitrateBps(sensorWidth: Int, sensorHeight: Int, fps: Int): Int {
        val pixelsPerSecond = sensorWidth.toLong() * sensorHeight.toLong() * fps.coerceAtLeast(1).toLong()
        return (pixelsPerSecond * BITS_PER_PIXEL_HLG10).toLong()
            .coerceIn(MIN_HLG10_BITRATE_BPS.toLong(), MAX_HLG10_BITRATE_BPS.toLong())
            .toInt()
    }

    /**
     * Whether `HLG10` may share a capture request with `STANDARD` streams, given the HAL's
     * [DynamicRangeProfiles.getProfileCaptureRequestConstraints] for `HLG10` ([constraints]; an
     * empty set means "no constraints").
     */
    fun hlg10CombinesWithStandard(constraints: Set<Long>, standardProfile: Long): Boolean =
        constraints.isEmpty() || constraints.contains(standardProfile)

    /**
     * Resolves the live preview stream mode for an `HLG10` session:
     * - [Hlg10PreviewMode.STANDARD_YUV_420] when [constraints] is empty or contains [standardProfile].
     * - [Hlg10PreviewMode.P010_HLG10] when `HLG10` only combines with itself (e.g. `{HLG10}`) and
     *   the sensor exposes an even-dimensioned `ImageFormat.YCBCR_P010` stream.
     * - `null` when neither co-existence mode is available (must fall back honestly to 8-bit SDR).
     */
    fun resolvePreviewMode(
        constraints: Set<Long>,
        standardProfile: Long,
        hasP010PreviewOutput: Boolean,
    ): Hlg10PreviewMode? = when {
        hlg10CombinesWithStandard(constraints, standardProfile) -> Hlg10PreviewMode.STANDARD_YUV_420
        hasP010PreviewOutput -> Hlg10PreviewMode.P010_HLG10
        else -> null
    }

    /** Selects the best even-dimensioned `ImageFormat.YCBCR_P010` preview size for HLG10-only sessions. */
    fun selectP010PreviewSize(
        availableP010Sizes: List<EncodeSize>,
        aspectReferenceWidth: Int = MAX_P010_PREVIEW_LONG_SIDE,
        aspectReferenceHeight: Int = MAX_P010_PREVIEW_SHORT_SIDE,
    ): EncodeSize? {
        val refLong = maxOf(aspectReferenceWidth, aspectReferenceHeight).coerceAtLeast(MIN_VIDEO_DIM)
        val refShort = minOf(aspectReferenceWidth, aspectReferenceHeight).coerceAtLeast(MIN_VIDEO_DIM)
        val cappedShort = ((MAX_P010_PREVIEW_LONG_SIDE.toLong() * refShort.toLong()) / refLong.toLong())
            .toInt()
            .coerceIn(MIN_VIDEO_DIM, MAX_P010_PREVIEW_SHORT_SIDE)
        return selectSensorVideoSize(
            availableSizes = availableP010Sizes,
            requestedWidth = MAX_P010_PREVIEW_LONG_SIDE,
            requestedHeight = cappedShort,
            maxLongSide = MAX_P010_PREVIEW_LONG_SIDE,
            maxShortSide = MAX_P010_PREVIEW_SHORT_SIDE,
        )
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    fun resolveSurfacePlan(
        selection: CameraSelection,
        requestedWidth: Int,
        requestedHeight: Int,
        fps: Int,
        deviceOrientationDegrees: Int,
    ): Hlg10SurfacePlan? {
        if (!canUseHlg10Surface(
                sdkInt = Build.VERSION.SDK_INT,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = selection.supportedLogSource,
                supports10BitHdrEncode = selection.supports10BitHdrEncode,
            )
        ) {
            return null
        }
        val profiles = selection.characteristics.get(CameraCharacteristics.REQUEST_AVAILABLE_DYNAMIC_RANGE_PROFILES)
            ?: return null
        if (!profiles.supportedProfiles.contains(DynamicRangeProfiles.HLG10)) {
            return null
        }
        val hlg10Constraints = runCatching {
            profiles.getProfileCaptureRequestConstraints(DynamicRangeProfiles.HLG10)
        }.onFailure { err ->
            Log.w(TAG, "Failed reading HLG10 profile constraints: ${err.message}", err)
        }.getOrNull() ?: return null
        val streamMap = selection.characteristics.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            ?: return null
        val rawSizes = streamMap.getOutputSizes(MediaCodec::class.java) ?: return null
        if (rawSizes.isEmpty()) return null

        val safeFps = fps.coerceAtLeast(1)
        val maxFrameDurationNs = (NANOS_PER_SECOND / safeFps.toLong()) + FPS_DURATION_TOLERANCE_NS
        val rateCompatible = rawSizes.filter { size ->
            val minDurationNs = runCatching {
                streamMap.getOutputMinFrameDuration(MediaCodec::class.java, size)
            }.onFailure { err ->
                Log.w(TAG, "getOutputMinFrameDuration($size) failed: ${err.message}", err)
            }.getOrDefault(0L)
            minDurationNs <= 0L || minDurationNs <= maxFrameDurationNs
        }.ifEmpty { rawSizes.toList() }

        val candidates = rateCompatible.map { EncodeSize(it.width, it.height) }
        val sensorSize = selectSensorVideoSize(
            availableSizes = candidates,
            requestedWidth = requestedWidth,
            requestedHeight = requestedHeight,
        ) ?: return null

        val p010Candidates = runCatching { streamMap.getOutputSizes(ImageFormat.YCBCR_P010) }
            .onFailure { err -> Log.d(TAG, "YCBCR_P010 query skipped: ${err.message}") }
            .getOrNull()
            ?.map { EncodeSize(it.width, it.height) }
            .orEmpty()
        val p010PreviewSize = selectP010PreviewSize(
            availableP010Sizes = p010Candidates,
            aspectReferenceWidth = sensorSize.width,
            aspectReferenceHeight = sensorSize.height,
        )
        val previewMode = resolvePreviewMode(
            constraints = hlg10Constraints,
            standardProfile = DynamicRangeProfiles.STANDARD,
            hasP010PreviewOutput = p010PreviewSize != null,
        )
        if (previewMode == null) {
            Log.i(
                TAG,
                "Camera ${selection.cameraId} constrains HLG10 to $hlg10Constraints without YCBCR_P010; " +
                    "falling back to honest 8-bit BT.709 CPU staging",
            )
            return null
        }

        if (!VideoArtifactBuilder.hasHardware10BitSurfaceHevcEncoder(sensorSize.width, sensorSize.height, safeFps)) {
            Log.i(
                TAG,
                "No hardware 10-bit HEVC Surface encoder for ${sensorSize.width}x${sensorSize.height}@$safeFps; " +
                    "falling back to honest 8-bit BT.709 CPU staging",
            )
            return null
        }

        val muxerRotation = muxerOrientationHint(
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            facing = selection.lensFacing,
            deviceOrientationDegrees = deviceOrientationDegrees,
        )
        return Hlg10SurfacePlan(
            sensorSize = sensorSize,
            uprightSize = uprightDisplaySize(sensorSize, muxerRotation),
            muxerRotationDegrees = muxerRotation,
            fps = safeFps,
            bitrateBps = targetBitrateBps(sensorSize.width, sensorSize.height, safeFps),
            previewMode = previewMode,
            p010PreviewSize = if (previewMode == Hlg10PreviewMode.P010_HLG10) p010PreviewSize else null,
        )
    }

    /**
     * Resolves a zero-copy 8-bit BT.709 SDR hardware `COLOR_FormatSurface` plan using standard
     * Camera2 `OutputConfiguration(recordingSurface)` (`DynamicRangeProfiles.STANDARD` on API 33+).
     */
    fun resolveSdrSurfacePlan(
        selection: CameraSelection,
        requestedWidth: Int,
        requestedHeight: Int,
        fps: Int,
        deviceOrientationDegrees: Int,
        preferredMime: String? = null,
    ): Hlg10SurfacePlan? {
        if (Build.VERSION.SDK_INT < API_LEVEL_SDR_SURFACE) {
            return null
        }
        val streamMap = selection.characteristics.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            ?: return null
        val rawSizes = streamMap.getOutputSizes(MediaCodec::class.java) ?: return null
        if (rawSizes.isEmpty()) return null

        val safeFps = fps.coerceAtLeast(1)
        val maxFrameDurationNs = (NANOS_PER_SECOND / safeFps.toLong()) + FPS_DURATION_TOLERANCE_NS
        val rateCompatible = rawSizes.filter { size ->
            val minDurationNs = runCatching {
                streamMap.getOutputMinFrameDuration(MediaCodec::class.java, size)
            }.onFailure { err ->
                Log.w(TAG, "getOutputMinFrameDuration($size) failed: ${err.message}", err)
            }.getOrDefault(0L)
            minDurationNs <= 0L || minDurationNs <= maxFrameDurationNs
        }.ifEmpty { rawSizes.toList() }

        val candidates = rateCompatible.map { EncodeSize(it.width, it.height) }
        val sensorSize = selectSensorVideoSize(
            availableSizes = candidates,
            requestedWidth = requestedWidth,
            requestedHeight = requestedHeight,
        ) ?: return null

        val detectedMime = VideoArtifactBuilder.selectHardware8BitSurfaceEncoderMime(
            width = sensorSize.width,
            height = sensorSize.height,
            fps = safeFps,
        )
        val effectiveMime = if (preferredMime != null) {
            detectedMime?.takeIf { it.equals(preferredMime, ignoreCase = true) }
                ?: if (preferredMime.equals(MediaFormat.MIMETYPE_VIDEO_AVC, ignoreCase = true) &&
                    detectedMime != null
                ) {
                    MediaFormat.MIMETYPE_VIDEO_AVC
                } else {
                    null
                }
        } else {
            detectedMime
        }
        if (!canUseSdrSurface(Build.VERSION.SDK_INT, record10BitLog = false, surfaceEncoderMime = effectiveMime)) {
            Log.i(
                TAG,
                "No hardware 8-bit Surface encoder for ${sensorSize.width}x${sensorSize.height}@$safeFps; " +
                    "falling back to CPU-staged SDR",
            )
            return null
        }
        return buildSdrSurfacePlan(
            availableSizes = listOf(sensorSize),
            requestedWidth = requestedWidth,
            requestedHeight = requestedHeight,
            fps = safeFps,
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            facing = selection.lensFacing,
            deviceOrientationDegrees = deviceOrientationDegrees,
            codecMime = requireNotNull(effectiveMime),
        )
    }

    private fun createConfiguredSurfaceEncoder(spec: SurfaceEncoderFormatSpec): Pair<MediaCodec, Surface> {
        val format = MediaFormat.createVideoFormat(spec.mime, spec.width, spec.height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, spec.colorFormat)
            setInteger(MediaFormat.KEY_PROFILE, spec.profile)
            setInteger(MediaFormat.KEY_BIT_RATE, spec.bitrateBps)
            spec.bitrateMode?.let { mode -> setInteger(MediaFormat.KEY_BITRATE_MODE, mode) }
            setInteger(MediaFormat.KEY_FRAME_RATE, spec.fps)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, spec.iFrameIntervalSeconds)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                runCatching { setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0) }
                    .onFailure { err -> Log.w(TAG, "KEY_MAX_B_FRAMES ignored: ${err.message}") }
            } else {
                setInteger(KEY_MAX_B_FRAMES_LEGACY, 0)
            }
            setInteger(MediaFormat.KEY_COLOR_STANDARD, spec.colorStandard)
            setInteger(MediaFormat.KEY_COLOR_TRANSFER, spec.colorTransfer)
            setInteger(MediaFormat.KEY_COLOR_RANGE, spec.colorRange)
        }
        val preferredCodecName = VideoArtifactBuilder.findHardwareSurfaceEncoderName(
            mime = spec.mime,
            width = spec.width,
            height = spec.height,
            fps = spec.fps,
            is10BitLog = spec.recorded10BitLog,
        )
        val codec = if (preferredCodecName != null) {
            MediaCodec.createByCodecName(preferredCodecName)
        } else {
            MediaCodec.createEncoderByType(spec.mime)
        }
        var surface: Surface? = null
        return try {
            val caps = runCatching { codec.codecInfo.getCapabilitiesForType(spec.mime) }
                .onFailure { err ->
                    Log.w(TAG, "getCapabilitiesForType(${spec.mime}) failed: ${err.message}", err)
                }
                .getOrNull()
            val videoCaps = caps?.videoCapabilities
            if (videoCaps != null) {
                val clampedBitrate = videoCaps.bitrateRange.clamp(spec.bitrateBps)
                if (clampedBitrate != spec.bitrateBps) {
                    format.setInteger(MediaFormat.KEY_BIT_RATE, clampedBitrate)
                }
            }
            if (caps != null) {
                val matchingLevel = caps.profileLevels
                    .filter { it.profile == spec.profile }
                    .maxByOrNull { it.level }
                if (matchingLevel != null) {
                    format.setInteger(MediaFormat.KEY_LEVEL, matchingLevel.level)
                } else if (!spec.recorded10BitLog) {
                    format.removeKey(MediaFormat.KEY_PROFILE)
                }
            }
            val persistentSurface = MediaCodec.createPersistentInputSurface()
            surface = persistentSurface
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.setInputSurface(persistentSurface)
            codec.start()
            Pair(codec, persistentSurface)
        } catch (err: Exception) {
            Log.w(
                TAG,
                "Failed configuring ${spec.telemetryMode} encoder (${spec.mime} ${spec.width}x${spec.height}): ${err.message}",
                err,
            )
            runCatching { surface?.release() }
                .onFailure { Log.d(TAG, "Surface cleanup ignored: ${it.message}") }
            runCatching { codec.release() }
                .onFailure { Log.d(TAG, "Codec cleanup ignored: ${it.message}") }
            throw err
        }
    }

    /**
     * Opens a persistent-Surface hardware [MediaCodec] encoder for [plan] (either 10-bit BT.2020
     * HLG10 HEVC Main10 or 8-bit BT.709 SDR HEVC Main with automatic H.264 AVC fallback).
     */
    fun createSurfaceEncoder(plan: Hlg10SurfacePlan): Pair<MediaCodec, Surface> {
        val primarySpec = buildSurfaceEncoderFormatSpec(plan)
        return try {
            createConfiguredSurfaceEncoder(primarySpec)
        } catch (err: Exception) {
            if (!plan.is10BitLog && plan.codecMime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)) {
                Log.w(
                    TAG,
                    "8-bit HEVC Surface encoder rejected ${plan.sensorSize}@${plan.fps}; retrying AVC Surface: ${err.message}",
                )
                val avcBitrate = VideoEncoderConfigurator.calculateTargetBitrate(
                    encodeWidth = plan.sensorSize.width,
                    encodeHeight = plan.sensorSize.height,
                    fps = plan.fps,
                    isTrue10BitLog = false,
                    useHevcSdr = false,
                )
                val avcPlan = plan.copy(codecMime = MediaFormat.MIMETYPE_VIDEO_AVC, bitrateBps = avcBitrate)
                createConfiguredSurfaceEncoder(buildSurfaceEncoderFormatSpec(avcPlan))
            } else {
                throw err
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    fun createHlg10SurfaceEncoder(plan: Hlg10SurfacePlan): Pair<MediaCodec, Surface> =
        createSurfaceEncoder(plan.copy(is10BitLog = true, codecMime = MediaFormat.MIMETYPE_VIDEO_HEVC))
}
