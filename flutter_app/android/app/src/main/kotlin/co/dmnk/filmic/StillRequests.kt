package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.os.Build
import android.util.Log
import android.util.Size
import kotlin.math.pow

/**
 * Where a still request takes its exposure from.
 *
 * - [LIVE_AE]: the session's running auto-exposure (repeating preview keeps it converged).
 * - [LOCKED_PREVIEW]: the live preview's last metered exposure/ISO, required on an isolated
 *   session without a repeating preview, where a cold AE would deliver a black frame.
 */
enum class StillMeteringSource { LIVE_AE, LOCKED_PREVIEW }

/**
 * Target sink for still-request focus, stabilization, and AF/AE region controls so the exact
 * decision logic in [StillRequests.applyFocusAndRegions] is deterministically unit-testable.
 */
internal interface StillFocusRequestSink {
    fun enableOpticalStabilization()
    fun setAfRegions(regions: List<WeightedMeteringRegion>)
    fun setAeRegions(regions: List<WeightedMeteringRegion>)
    fun setManualFocusDistance(diopters: Float)
    fun setLockedAutoFocusIdle()
    fun setContinuousAutoFocus(afMode: Int)
}

/** Shared capture-request settings for preview and still requests. */
object StillRequests {
    private const val NANOS_PER_SECOND = 1_000_000_000.0
    private const val EV_BASE = 2.0
    private const val NEUTRAL_POST_RAW_BOOST = 100
    private const val NEUTRAL_POST_RAW_BOOST_DOUBLE = 100.0
    internal const val PREVIEW_TARGET_HIGH_FPS = 60
    internal const val PREVIEW_TARGET_MAX_FPS = 30
    private const val PREVIEW_IDEAL_MIN_FPS = 24
    private const val PREVIEW_HIGH_FPS_IDEAL_MIN_FPS = 30
    internal const val MAX_60FPS_MIN_FRAME_DURATION_NS = 18_000_000L

    private val PREVIEW_TONEMAP_MODE_ORDER = intArrayOf(
        CameraMetadata.TONEMAP_MODE_FAST,
        CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
    )
    private val HIGH_QUALITY_TONEMAP_MODE_ORDER = intArrayOf(
        CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
        CameraMetadata.TONEMAP_MODE_FAST,
    )
    private val PREVIEW_NOISE_REDUCTION_MODE_ORDER = intArrayOf(
        CameraMetadata.NOISE_REDUCTION_MODE_FAST,
        CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
    )
    private val HIGH_QUALITY_NOISE_REDUCTION_MODE_ORDER = intArrayOf(
        CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
        CameraMetadata.NOISE_REDUCTION_MODE_FAST,
    )
    private val PREVIEW_ABERRATION_MODE_ORDER = intArrayOf(
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_FAST,
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_HIGH_QUALITY,
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF,
    )
    private val HIGH_QUALITY_ABERRATION_MODE_ORDER = intArrayOf(
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_HIGH_QUALITY,
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_FAST,
        CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF,
    )

    private fun pickFirstSupportedMode(availableModes: IntArray?, preferredOrder: IntArray): Int? {
        if (availableModes == null || availableModes.isEmpty()) {
            return null
        }
        return preferredOrder.firstOrNull { mode -> availableModes.contains(mode) }
    }

    /**
     * Selects a native hardware ISP tone-mapping mode for live `YUV_420_888` preview
     * (`preferHighQuality = false`) or processed JPEG still capture (`preferHighQuality = true`).
     *
     * Intentionally **never** selects `TONEMAP_MODE_CONTRAST_CURVE` or `TONEMAP_MODE_PRESET_CURVE`:
     * a custom `CONTRAST_CURVE` caps the hardware LUT to `TONEMAP_MAX_CURVE_POINTS` (commonly 64
     * entries in linear light), causing severe shadow quantization across the steep `12.92x`
     * near-black sRGB toe (`0 -> 34 -> 49 -> 61 -> 71` per channel in 8-bit sRGB) with hard
     * per-channel posterization and false-color contour bands on smooth dark tones. Both manual
     * modes also bypass the ISP's native smooth tone curve. Returns `null` if neither `FAST` nor
     * `HIGH_QUALITY` is advertised so the capture template default remains intact.
     */
    internal fun selectPreferredTonemapMode(
        availableModes: IntArray?,
        preferHighQuality: Boolean = false,
    ): Int? = pickFirstSupportedMode(
        availableModes,
        if (preferHighQuality) HIGH_QUALITY_TONEMAP_MODE_ORDER else PREVIEW_TONEMAP_MODE_ORDER,
    )

    /** Selects the best supported ISP noise-reduction mode for preview or still JPEG requests. */
    internal fun selectPreferredNoiseReductionMode(
        availableModes: IntArray?,
        preferHighQuality: Boolean = false,
    ): Int? = pickFirstSupportedMode(
        availableModes,
        if (preferHighQuality) HIGH_QUALITY_NOISE_REDUCTION_MODE_ORDER else PREVIEW_NOISE_REDUCTION_MODE_ORDER,
    )

    /** Disables artificial ISP edge sharpening (`EDGE_MODE_OFF`) only when advertised by the camera. */
    internal fun selectPreferredEdgeMode(availableModes: IntArray?): Int? {
        if (availableModes == null || availableModes.isEmpty()) {
            return null
        }
        return if (availableModes.contains(CameraMetadata.EDGE_MODE_OFF)) {
            CameraMetadata.EDGE_MODE_OFF
        } else {
            null
        }
    }

    /** Selects the best supported chromatic-aberration correction mode without requesting unsupported modes. */
    internal fun selectPreferredAberrationMode(
        availableModes: IntArray?,
        preferHighQuality: Boolean = false,
    ): Int? = pickFirstSupportedMode(
        availableModes,
        if (preferHighQuality) HIGH_QUALITY_ABERRATION_MODE_ORDER else PREVIEW_ABERRATION_MODE_ORDER,
    )

    internal fun supportsCapability(chars: CameraCharacteristics?, capability: Int): Boolean =
        chars?.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)?.contains(capability) == true

    internal fun supportsManualSensor(
        chars: CameraCharacteristics?,
        logicalChars: CameraCharacteristics? = null,
    ): Boolean {
        val hasCap = supportsCapability(chars, CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR) ||
            supportsCapability(logicalChars, CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR)
        if (!hasCap) {
            return false
        }
        val aeModes = chars?.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
            ?: logicalChars?.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
        return aeModes?.contains(CameraMetadata.CONTROL_AE_MODE_OFF) == true
    }

    internal fun supportsAwbLock(
        chars: CameraCharacteristics?,
        logicalChars: CameraCharacteristics? = null,
    ): Boolean = chars?.get(CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE) == true ||
        logicalChars?.get(CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE) == true

    internal fun supportsLensShadingMap(chars: CameraCharacteristics?): Boolean =
        chars?.get(CameraCharacteristics.STATISTICS_INFO_AVAILABLE_LENS_SHADING_MAP_MODES)
            ?.contains(CameraMetadata.STATISTICS_LENS_SHADING_MAP_MODE_ON) == true

    /** Turns off ISP processing that would alter sensor data (NR, sharpening, CA, distortion). */
    fun applyRawPurity(builder: CaptureRequest.Builder, chars: CameraCharacteristics? = null) {
        if (chars == null || chars.get(CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES)
                ?.contains(CaptureRequest.NOISE_REDUCTION_MODE_OFF) == true
        ) {
            builder.set(CaptureRequest.NOISE_REDUCTION_MODE, CaptureRequest.NOISE_REDUCTION_MODE_OFF)
        }
        if (chars == null || chars.get(CameraCharacteristics.EDGE_AVAILABLE_EDGE_MODES)
                ?.contains(CaptureRequest.EDGE_MODE_OFF) == true
        ) {
            builder.set(CaptureRequest.EDGE_MODE, CaptureRequest.EDGE_MODE_OFF)
        }
        if (chars == null || chars.get(CameraCharacteristics.COLOR_CORRECTION_AVAILABLE_ABERRATION_MODES)
                ?.contains(CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE_OFF) == true
        ) {
            builder.set(
                CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE,
                CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE_OFF,
            )
        }
        if (chars == null || chars.get(CameraCharacteristics.SHADING_AVAILABLE_MODES)
                ?.contains(CaptureRequest.SHADING_MODE_HIGH_QUALITY) == true
        ) {
            builder.set(CaptureRequest.SHADING_MODE, CaptureRequest.SHADING_MODE_HIGH_QUALITY)
        }
        if (chars == null || supportsLensShadingMap(chars)) {
            builder.set(
                CaptureRequest.STATISTICS_LENS_SHADING_MAP_MODE,
                CaptureRequest.STATISTICS_LENS_SHADING_MAP_MODE_ON,
            )
        }
        if (chars == null || chars.get(CameraCharacteristics.STATISTICS_INFO_AVAILABLE_HOT_PIXEL_MAP_MODES)
                ?.contains(true) == true
        ) {
            builder.set(
                CaptureRequest.STATISTICS_HOT_PIXEL_MAP_MODE,
                true,
            )
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            (chars == null || chars.get(CameraCharacteristics.DISTORTION_CORRECTION_AVAILABLE_MODES)
                ?.contains(CaptureRequest.DISTORTION_CORRECTION_MODE_OFF) == true)
        ) {
            builder.set(
                CaptureRequest.DISTORTION_CORRECTION_MODE,
                CaptureRequest.DISTORTION_CORRECTION_MODE_OFF,
            )
        }
    }

    /**
     * Configures the live `YUV_420_888` viewfinder (`preferHighQuality = false`) and processed
     * JPEG still streams (`preferHighQuality = true`) for clean optical quality using only
     * hardware-advertised ISP modes:
     * - Enables chroma/temporal noise reduction (`FAST` for preview, `HIGH_QUALITY` for stills)
     *   so smaller-pixel telephoto and ultra-wide sensors do not flood the preview with raw CMOS
     *   chroma noise.
     * - Disables artificial ISP edge oversharpening (`EDGE_MODE_OFF`) when advertised so the
     *   Rust film grain and halation pipeline grades a clean optical signal.
     * - Applies native smooth hardware tone mapping (`TONEMAP_MODE_FAST` / `HIGH_QUALITY`),
     *   never `TONEMAP_MODE_CONTRAST_CURVE` or `PRESET_CURVE`, unless [preserveHdrTonemap] leaves
     *   the recording template's HDR/HLG10 curve untouched.
     * - Requests only advertised chromatic aberration correction modes.
     */
    fun applyPreviewQuality(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics? = null,
        preserveHdrTonemap: Boolean = false,
        preferHighQuality: Boolean = false,
    ) {
        val noiseReductionMode = if (chars != null) {
            selectPreferredNoiseReductionMode(
                chars.get(CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES),
                preferHighQuality = preferHighQuality,
            )
        } else {
            if (preferHighQuality) {
                CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY
            } else {
                CameraMetadata.NOISE_REDUCTION_MODE_FAST
            }
        }
        if (noiseReductionMode != null) {
            builder.set(CaptureRequest.NOISE_REDUCTION_MODE, noiseReductionMode)
        }

        val edgeMode = if (chars != null) {
            selectPreferredEdgeMode(chars.get(CameraCharacteristics.EDGE_AVAILABLE_EDGE_MODES))
        } else {
            CameraMetadata.EDGE_MODE_OFF
        }
        if (edgeMode != null) {
            builder.set(CaptureRequest.EDGE_MODE, edgeMode)
        }

        if (chars != null) {
            selectPreferredAberrationMode(
                chars.get(CameraCharacteristics.COLOR_CORRECTION_AVAILABLE_ABERRATION_MODES),
                preferHighQuality = preferHighQuality,
            )?.let { aberrationMode ->
                builder.set(CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE, aberrationMode)
            }
        }
        if (chars == null || supportsLensShadingMap(chars)) {
            builder.set(
                CaptureRequest.STATISTICS_LENS_SHADING_MAP_MODE,
                CaptureRequest.STATISTICS_LENS_SHADING_MAP_MODE_ON,
            )
        }
        if (chars != null && !preserveHdrTonemap) {
            selectPreferredTonemapMode(
                chars.get(CameraCharacteristics.TONEMAP_AVAILABLE_TONE_MAP_MODES),
                preferHighQuality = preferHighQuality,
            )?.let { tonemapMode ->
                builder.set(CaptureRequest.TONEMAP_MODE, tonemapMode)
            }
        }
        // The ISP's distortion correction crops the processed YUV/JPEG field
        // of view relative to RAW_SENSOR (which is never corrected), so the
        // viewfinder would frame tighter than the developed negative.
        if (chars != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val modes = chars.get(CameraCharacteristics.DISTORTION_CORRECTION_AVAILABLE_MODES)
            if (modes != null && modes.contains(CaptureRequest.DISTORTION_CORRECTION_MODE_OFF)) {
                builder.set(
                    CaptureRequest.DISTORTION_CORRECTION_MODE,
                    CaptureRequest.DISTORTION_CORRECTION_MODE_OFF,
                )
            }
        }
        // Disable framework auto rotate-and-crop on API 31+ (e.g. unfolded foldables where
        // SCALER_ROTATE_AND_CROP=AUTO silently rotates & center-crops YUV/HLG10 by 90° while
        // leaving RAW_SENSOR unrotated, diverging from our explicit sensor-orientation rotation).
        if (chars != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            selectPreferredRotateAndCropMode(
                chars.get(CameraCharacteristics.SCALER_AVAILABLE_ROTATE_AND_CROP_MODES),
            )?.let { rotateAndCropMode ->
                builder.set(CaptureRequest.SCALER_ROTATE_AND_CROP, rotateAndCropMode)
            }
        }
    }

    /**
     * Selects `SCALER_ROTATE_AND_CROP_NONE` when advertised so foldable Camera2 HALs do not
     * silently rotate and crop processed YUV/video/JPEG streams relative to `RAW_SENSOR`.
     */
    internal fun selectPreferredRotateAndCropMode(availableModes: IntArray?): Int? {
        if (availableModes == null || availableModes.isEmpty()) {
            return null
        }
        return if (availableModes.contains(CameraMetadata.SCALER_ROTATE_AND_CROP_NONE)) {
            CameraMetadata.SCALER_ROTATE_AND_CROP_NONE
        } else {
            null
        }
    }

    /**
     * Returns `true` only when a still capture must override hardware auto-exposure with
     * `CONTROL_AE_MODE_OFF`: either manual exposure is active, native bounded AE is actively
     * clamping out-of-range lighting, or bounded exposure was requested without native AE limits.
     * When [hasNativeAutoExposureLimits] is `true` and [isBoundedAutoExposureActive] is `false`,
     * the live Camera2 session has already verified lighting is within guardrails, keeping
     * `CONTROL_AE_MODE_ON` and `TEMPLATE_ZERO_SHUTTER_LAG` active without pipeline stalls.
     */
    internal fun shouldLockStillExposureToManual(
        isManualExposureActive: Boolean,
        isBoundedAutoExposureActive: Boolean,
        hasNativeAutoExposureLimits: Boolean,
        enforceBoundedExposure: Boolean,
    ): Boolean =
        isManualExposureActive ||
            isBoundedAutoExposureActive ||
            (enforceBoundedExposure && !hasNativeAutoExposureLimits)

    /**
     * Applies manual ISO / shutter when [shouldLockStillExposureToManual] is true,
     * or locks to the live preview's metered [ActiveCameraSession.latestPreviewExposureTimeNs]
     * and [ActiveCameraSession.latestPreviewIso] (shifted by [evStop] stops) when auto-exposure
     * is active on a bracket or isolated session so still RAW/JPEG captures match the viewfinder.
     */
    fun applyExposure(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics,
        active: ActiveCameraSession,
        request: StillRequest,
        evStop: Double,
        meteringSource: StillMeteringSource = StillMeteringSource.LIVE_AE,
    ) {
        val isoRange = chars.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
        val exposureRange = chars.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
        val logicalChars = active.selection.logicalCharacteristics
        val canUseManualAe = isoRange != null &&
            exposureRange != null &&
            supportsManualSensor(chars, logicalChars)
        val isRawCapture = request.mode.wantsRaw && active.rawReader != null && active.selection.raw != null
        val baseExposureNs: Long?
        val baseIso: Int?
        val postRawBoost: Int
        if (shouldLockStillExposureToManual(
                isManualExposureActive = active.isManualExposureActive,
                isBoundedAutoExposureActive = active.isBoundedAutoExposureActive,
                hasNativeAutoExposureLimits = active.hasAutoExposureLimits,
                enforceBoundedExposure = request.enforceBoundedExposure,
            )
        ) {
            baseExposureNs = active.activeManualExposureTimeNs
                ?: active.activeBoundedAeExposureTimeNs
                ?: (request.shutterSpeedS * NANOS_PER_SECOND).toLong()
            baseIso = active.activeManualIso
                ?: active.activeBoundedAeIso
                ?: request.iso
            postRawBoost = NEUTRAL_POST_RAW_BOOST
        } else if (evStop != 0.0 || meteringSource == StillMeteringSource.LOCKED_PREVIEW) {
            baseExposureNs = active.latestPreviewExposureTimeNs ?: (request.shutterSpeedS * NANOS_PER_SECOND).toLong()
            baseIso = active.latestPreviewIso ?: request.iso
            postRawBoost = if (isRawCapture) {
                active.latestPreviewPostRawSensitivityBoost.coerceAtLeast(NEUTRAL_POST_RAW_BOOST)
            } else {
                NEUTRAL_POST_RAW_BOOST
            }
        } else {
            baseExposureNs = null
            baseIso = null
            postRawBoost = NEUTRAL_POST_RAW_BOOST
        }

        val effectiveFlashMode = if (request.flashMode != FlashModeWire.OFF) {
            request.flashMode
        } else {
            active.activeFlashConfiguration.flashMode
        }
        val sceneIsLowLight = FlashControl.isSceneLowLight(
            referenceLumaY = active.currentReferenceLumaY,
            latestPreviewIso = active.latestPreviewIso,
        )
        if (baseExposureNs != null && baseIso != null && canUseManualAe && isoRange != null && exposureRange != null) {
            val boostFactor = postRawBoost.toDouble() / NEUTRAL_POST_RAW_BOOST_DOUBLE
            val desiredIso = (baseIso.toDouble() * boostFactor).toInt()
            val clampedIso = desiredIso.coerceIn(isoRange.lower, isoRange.upper)
            val residualBoost = if (clampedIso > 0) {
                (baseIso.toDouble() * boostFactor) / clampedIso.toDouble()
            } else {
                1.0
            }
            val shiftedExposureNs =
                (baseExposureNs.toDouble() * residualBoost * EV_BASE.pow(evStop)).toLong()
            val manualFlashMode = FlashControl.resolveManualExposedStillFlashMode(
                supportsFlash = active.selection.supportsFlash,
                supportsTorch = active.selection.supportsTorch,
                flashMode = effectiveFlashMode,
                isBurstOrBracket = request.mode.isBurst,
                duringVideoRecording = request.duringVideoRecording,
                sceneIsLowLight = sceneIsLowLight,
            )
            builder.set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_OFF)
            builder.set(CaptureRequest.FLASH_MODE, manualFlashMode)
            builder.set(CaptureRequest.SENSOR_SENSITIVITY, clampedIso)
            builder.set(
                CaptureRequest.SENSOR_EXPOSURE_TIME,
                shiftedExposureNs.coerceIn(exposureRange.lower, exposureRange.upper),
            )
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                builder.set(CaptureRequest.CONTROL_POST_RAW_SENSITIVITY_BOOST, NEUTRAL_POST_RAW_BOOST)
            }
        } else {
            val availableAeModes = chars.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
                ?: active.selection.logicalCharacteristics.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
            val (aeMode, flashMode) = FlashControl.resolveAutoExposedStillFlashModes(
                availableAeModes = availableAeModes,
                supportsFlash = active.selection.supportsFlash,
                supportsTorch = active.selection.supportsTorch,
                flashMode = effectiveFlashMode,
                isBurstOrBracket = request.mode.isBurst,
                duringVideoRecording = request.duringVideoRecording,
                sceneIsLowLight = sceneIsLowLight,
            )
            builder.set(CaptureRequest.CONTROL_AE_MODE, aeMode)
            builder.set(CaptureRequest.FLASH_MODE, flashMode)
            builder.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, active.activeExposureCompensationIndex)
            if (active.selection.supportsAeLock) {
                builder.set(
                    CaptureRequest.CONTROL_AE_LOCK,
                    active.activeAeLocked && aeMode == CameraMetadata.CONTROL_AE_MODE_ON,
                )
            }
        }
        builder.set(CaptureRequest.CONTROL_AWB_MODE, CameraMetadata.CONTROL_AWB_MODE_AUTO)
        if (supportsAwbLock(chars, logicalChars)) {
            builder.set(
                CaptureRequest.CONTROL_AWB_LOCK,
                active.activeAwbLocked || !effectiveFlashMode.wantsStillStrobe || request.mode.isBurst || request.duringVideoRecording,
            )
        }
    }

    internal fun selectPreferredContinuousAfMode(
        availableModes: IntArray?,
        videoRecordingActive: Boolean,
    ): Int {
        if (availableModes == null || availableModes.isEmpty()) {
            return CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE
        }
        if (videoRecordingActive && availableModes.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO)) {
            return CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE)) {
            return CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO)) {
            return CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_AUTO)) {
            return CameraMetadata.CONTROL_AF_MODE_AUTO
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_MACRO)) {
            return CameraMetadata.CONTROL_AF_MODE_MACRO
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_EDOF)) {
            return CameraMetadata.CONTROL_AF_MODE_EDOF
        }
        if (availableModes.contains(CameraMetadata.CONTROL_AF_MODE_OFF)) {
            return CameraMetadata.CONTROL_AF_MODE_OFF
        }
        return availableModes.first()
    }

    internal fun applyFocusAndRegionsToSink(
        sink: StillFocusRequestSink,
        supportsOpticalStabilization: Boolean,
        supportsFocusRegions: Boolean,
        supportsExposureRegions: Boolean,
        afRegions: List<WeightedMeteringRegion>?,
        aeRegions: List<WeightedMeteringRegion>?,
        manualFocusDiopters: Float?,
        latestPreviewFocusDistanceDiopters: Float?,
        isAfLockedOrTapPinned: Boolean,
        preferredContinuousAfMode: Int,
        meteringSource: StillMeteringSource = StillMeteringSource.LIVE_AE,
        supportsAfLock: Boolean = true,
        supportsManualFocus: Boolean = true,
    ) {
        if (supportsOpticalStabilization) {
            sink.enableOpticalStabilization()
        }
        if (supportsFocusRegions && !afRegions.isNullOrEmpty()) {
            sink.setAfRegions(afRegions)
        }
        if (supportsExposureRegions && !aeRegions.isNullOrEmpty()) {
            sink.setAeRegions(aeRegions)
        }
        val lockedDiopters = when {
            !supportsManualFocus -> null
            manualFocusDiopters != null -> manualFocusDiopters
            meteringSource == StillMeteringSource.LOCKED_PREVIEW -> latestPreviewFocusDistanceDiopters
            else -> null
        }
        when {
            lockedDiopters != null -> sink.setManualFocusDistance(lockedDiopters)
            isAfLockedOrTapPinned && supportsAfLock -> sink.setLockedAutoFocusIdle()
            else -> sink.setContinuousAutoFocus(preferredContinuousAfMode)
        }
    }

    /**
     * Preserves OIS, active AF/AE metering regions, manual focus (`CONTROL_AF_MODE_OFF` +
     * `LENS_FOCUS_DISTANCE`), locked/tap-pinned VCM focus (`CONTROL_AF_MODE_AUTO` +
     * `CONTROL_AF_TRIGGER_IDLE`), or continuous AF across both RAW and JPEG still requests.
     */
    fun applyFocusAndRegions(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics,
        active: ActiveCameraSession,
        meteringSource: StillMeteringSource = StillMeteringSource.LIVE_AE,
    ) {
        val prebuiltAfRects = active.activeAfMeteringRegions
        val prebuiltAeRects = active.activeMeteringRegions
        val sink = object : StillFocusRequestSink {
            override fun enableOpticalStabilization() {
                VideoRecordingRequests.applyOpticalStabilization(builder, chars)
            }

            override fun setAfRegions(regions: List<WeightedMeteringRegion>) {
                val rects = prebuiltAfRects ?: regions.map { it.toMeteringRectangle() }.toTypedArray()
                if (rects.isNotEmpty()) {
                    builder.set(CaptureRequest.CONTROL_AF_REGIONS, rects)
                }
            }

            override fun setAeRegions(regions: List<WeightedMeteringRegion>) {
                val rects = prebuiltAeRects ?: regions.map { it.toMeteringRectangle() }.toTypedArray()
                if (rects.isNotEmpty()) {
                    builder.set(CaptureRequest.CONTROL_AE_REGIONS, rects)
                }
            }

            override fun setManualFocusDistance(diopters: Float) {
                builder.set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_OFF)
                builder.set(CaptureRequest.LENS_FOCUS_DISTANCE, diopters)
            }

            override fun setLockedAutoFocusIdle() {
                builder.set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_AUTO)
                builder.set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_IDLE)
            }

            override fun setContinuousAutoFocus(afMode: Int) {
                builder.set(CaptureRequest.CONTROL_AF_MODE, afMode)
            }
        }
        applyFocusAndRegionsToSink(
            sink = sink,
            supportsOpticalStabilization = VideoRecordingRequests.supportsOpticalStabilization(
                chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION),
            ),
            supportsFocusRegions = active.selection.supportsFocusRegions,
            supportsExposureRegions = active.selection.supportsExposureRegions,
            afRegions = active.activeAfRegionSpecs,
            aeRegions = active.activeAeRegionSpecs,
            manualFocusDiopters = active.activeManualFocusDiopters,
            latestPreviewFocusDistanceDiopters = active.latestPreviewFocusDistanceDiopters,
            isAfLockedOrTapPinned = active.isAfLockedOrTapPinned,
            preferredContinuousAfMode = active.preferredContinuousAfMode(),
            meteringSource = meteringSource,
            supportsAfLock = active.selection.supportsAfLock,
            supportsManualFocus = active.selection.supportsManualFocus,
        )
    }

    /** Requests the unbinned readout for streams configured with it (API 31+). */
    fun applyReadout(builder: CaptureRequest.Builder, readout: SensorReadout) {
        if (readout == SensorReadout.MAXIMUM_RESOLUTION && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.set(CaptureRequest.SENSOR_PIXEL_MODE, CameraMetadata.SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION)
        }
    }

    /** Applies the active physical sub-camera optical zoom ratio on API 30+ logical cameras. */
    fun applyZoom(builder: CaptureRequest.Builder, chars: CameraCharacteristics, zoomRatio: Float) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val range = chars.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
            if (range != null) {
                builder.set(CaptureRequest.CONTROL_ZOOM_RATIO, zoomRatio.coerceIn(range.lower, range.upper))
            }
        }
    }

    private const val TAG = "FilmicStillRequests"

    /**
     * Returns `true` iff the active preview session may target 60 fps without stalling the HAL
     * or overheating: requires no `SEVERE+` thermal throttling and either no configured RAW stream
     * (e.g. JPEG-only mode) or a `RAW_SENSOR` output whose advertised minimum frame duration fits
     * within [MAX_60FPS_MIN_FRAME_DURATION_NS] (`<= 18 ms`).
     */
    internal fun canStreamPreviewAt60Fps(
        hasRawStream: Boolean,
        rawMinFrameDurationNs: Long,
        isThermalThrottled: Boolean,
    ): Boolean {
        if (isThermalThrottled) {
            return false
        }
        if (!hasRawStream) {
            return true
        }
        return rawMinFrameDurationNs in 1L..MAX_60FPS_MIN_FRAME_DURATION_NS
    }

    /**
     * Selects the optimal live viewfinder AE target FPS range:
     * - When [allow60Fps] is `true`, prefers flexible 60 fps ranges (`[30, 60]` / `[24, 60]` /
     *   `[15, 60]`) so daylight/indoor live preview streams smoothly up to 60 fps while still
     *   exposing cleanly in low light.
     * - Otherwise (or when no 60 fps range exists), targets [targetMaxFps] (`30 fps`), preferring
     *   flexible `[24, 30]` / `[15, 30]` (or `[30, 30]` when fixed-only), never capping below 30.
     */
    internal fun selectPreviewFpsRangeIndex(
        ranges: List<Pair<Int, Int>>,
        targetMaxFps: Int = PREVIEW_TARGET_MAX_FPS,
        allow60Fps: Boolean = false,
    ): Int? {
        if (allow60Fps) {
            val highCandidates = ranges.withIndex().filter { (_, r) -> r.second == PREVIEW_TARGET_HIGH_FPS }
            if (highCandidates.isNotEmpty()) {
                return (highCandidates.filter { (_, r) -> r.first <= PREVIEW_HIGH_FPS_IDEAL_MIN_FPS }
                    .maxByOrNull { (_, r) -> r.first }
                    ?: highCandidates.minByOrNull { (_, r) -> r.first })
                    ?.index
            }
        }
        val candidates = ranges.withIndex().filter { (_, r) -> r.second == targetMaxFps }
        if (candidates.isEmpty()) return null
        return (candidates.filter { (_, r) -> r.first <= PREVIEW_IDEAL_MIN_FPS }
            .maxByOrNull { (_, r) -> r.first }
            ?: candidates.minByOrNull { (_, r) -> r.first })
            ?.index
    }

    /**
     * Applies the optimal 30–60 fps live preview target FPS range when not overridden by video
     * recording, respecting `RAW_SENSOR` HAL frame-duration limits and thermal pressure.
     */
    fun applyPreviewTargetFpsRange(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics,
        hasRawStream: Boolean = false,
        rawFormat: Int? = null,
        rawSize: Size? = null,
        isThermalThrottled: Boolean = false,
    ) {
        val ranges = chars.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES) ?: return
        val rawMinDurationNs = if (hasRawStream && rawFormat != null && rawSize != null) {
            runCatching {
                chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
                    ?.getOutputMinFrameDuration(rawFormat, rawSize) ?: 0L
            }.onFailure { err ->
                Log.d(TAG, "getOutputMinFrameDuration($rawFormat, $rawSize) failed: ${err.message}")
            }.getOrDefault(0L)
        } else {
            0L
        }
        val allow60Fps = canStreamPreviewAt60Fps(
            hasRawStream = hasRawStream,
            rawMinFrameDurationNs = rawMinDurationNs,
            isThermalThrottled = isThermalThrottled,
        )
        val idx = selectPreviewFpsRangeIndex(
            ranges = ranges.map { it.lower to it.upper },
            allow60Fps = allow60Fps,
        ) ?: return
        builder.set(
            CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE,
            android.util.Range(ranges[idx].lower, ranges[idx].upper),
        )
    }

    /**
     * Zoom ratio of a still capture request. Stills are captured at the uncropped
     * [baseZoomRatio] whenever HLG10 Surface recording drives the lens crop through the ISP
     * zoom ([activeZoomRatio]), because the still's finishing applies the crop factor itself.
     */
    fun stillZoomRatio(surfaceRecording: Boolean, activeZoomRatio: Float, baseZoomRatio: Float): Float =
        if (surfaceRecording) baseZoomRatio else activeZoomRatio
}

/** One shutter release as requested by Dart. */
data class StillRequest(
    val mode: CaptureModeWire,
    val iso: Int,
    val shutterSpeedS: Double,
    val orientation: TiffOrientation,
    val preferMaxResolution: Boolean = false,
    val enforceBoundedExposure: Boolean = false,
    val flashMode: FlashModeWire = FlashModeWire.OFF,
    /** Set while a video recording runs: the capture session must not be reconfigured. */
    val duringVideoRecording: Boolean = false,
)
