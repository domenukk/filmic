package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.params.DynamicRangeProfiles
import android.hardware.camera2.params.StreamConfigurationMap
import android.os.Build
import android.util.Log
import android.util.Size
import kotlin.math.abs
import kotlin.math.hypot

/** A still output stream: its size, sensor readout, and ImageFormat. */
data class StillStreamSpec(
    val size: Size,
    val readout: SensorReadout,
    val format: Int = ImageFormat.RAW_SENSOR,
)

/**
 * Everything the plugin needs to know about one physical camera to open it at
 * standard or optional maximum sensor resolution.
 */
data class CameraSelection(
    val cameraId: String,
    val openableCameraId: String = cameraId,
    val physicalCameraId: String? = null,
    val characteristics: CameraCharacteristics,
    val logicalCharacteristics: CameraCharacteristics = characteristics,
    val lensFacing: LensFacingWire,
    val sensorOrientationDegrees: Int,
    /** Largest standard-readout RAW stream, `null` when the camera has no RAW capability. */
    val raw: StillStreamSpec?,
    /** Largest standard-readout `JPEG` stream (the JPEG tier). */
    val jpeg: StillStreamSpec,
    /** Optional unbinned (`SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION`) RAW stream when larger than [raw]. */
    val maxRaw: StillStreamSpec? = null,
    /** Optional unbinned (`SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION`) JPEG stream when larger than [jpeg]. */
    val maxJpeg: StillStreamSpec? = null,
    val cfaPattern: String,
    val physicalCameras: List<PhysicalCameraSpecWire>,
    val supportsFocusRegions: Boolean,
    val supportsExposureRegions: Boolean,
    val maxAfRegions: Int = if (supportsFocusRegions) 1 else 0,
    val supportsAeLock: Boolean,
    val supportsAfLock: Boolean,
    val supportsManualFocus: Boolean,
    val supportsFaceDetection: Boolean,
    val maxFaceDetectMode: Int,
    val focusDistanceCalibration: FocusCalibrationWire,
    val minFocusDistanceDiopters: Double,
    val minEv: Double,
    val maxEv: Double,
    val stepEv: Double,
    val minExposureTimeNs: Long,
    val maxExposureTimeNs: Long,
    val minIso: Int,
    val maxIso: Int,
    val supportedLogSource: LogSourceWire,
    val supports10BitHdrEncode: Boolean,
    val supportsFlash: Boolean = false,
    val supportsTorch: Boolean = false,
    val maxTorchStrengthLevel: Int = 0,
    val defaultTorchStrengthLevel: Int = 0,
    val supportsVariableTorchStrength: Boolean = false,
    val supportsVariableAperture: Boolean = false,
    val baseEquivalentFocalMm: Double = 24.0,
    val logicalBaseEquivalentFocalMm: Double = baseEquivalentFocalMm,
    val physicalCharacteristicsById: Map<String, CameraCharacteristics> = emptyMap(),
) {
    /** Resolves the [CameraCharacteristics] of [physicalId] when known, else [characteristics]. */
    fun characteristicsForPhysicalId(physicalId: String?): CameraCharacteristics =
        if (!physicalId.isNullOrEmpty()) {
            physicalCharacteristicsById[physicalId] ?: characteristics
        } else {
            characteristics
        }
    /** Size of the standard-readout negative this camera produces. */
    val negativeSize: Size get() = raw?.size ?: jpeg.size

    /** Size of the optional maximum-resolution negative when larger than [negativeSize]. */
    val maxNegativeSize: Size? get() = maxRaw?.size ?: maxJpeg?.size

    /** `Image.timestamp` uses the `elapsedRealtimeNanos` base (checked once per camera). */
    val hasRealtimeSensorTimestamps: Boolean by lazy {
        VideoRecordingRequests.hasRealtimeSensorTimestamps(characteristics)
    }

    /** Maximum frame rate advertised by `CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES` (`0` when unspecified). */
    val maxVideoFps: Int by lazy {
        characteristics.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)
            ?.maxOfOrNull { it.upper }
            ?.coerceAtLeast(0)
            ?: 0
    }

    /** `true` when the active lens advertises hardware optical image stabilization (`OIS`). */
    val supportsOpticalStabilization: Boolean by lazy {
        VideoRecordingRequests.supportsOpticalStabilization(
            characteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION),
        )
    }

    /** `true` when the active lens advertises electronic video stabilization (`EIS`). */
    val supportsVideoStabilization: Boolean by lazy {
        val eisModes = characteristics.get(CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES)
            ?.toList()
            .orEmpty()
        VideoRecordingRequests.selectVideoStabilizationMode(eisModes, Build.VERSION.SDK_INT) != null
    }

    /**
     * Logical `CONTROL_ZOOM_RATIO` that yields an uncropped 1.0x field of view on this physical
     * sub-camera when opened via [openableCameraId]. Ultra-wide sub-cameras (`baseEquivalentFocalMm`
     * wider than [logicalBaseEquivalentFocalMm]) must request `logicalRange.lower` (`< 1.0f`) so
     * the logical HAL does not digitally crop their YUV/JPEG streams up to 1.0x (`24mm`).
     */
    val unzoomedControlZoomRatio: Float by lazy {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
            physicalCameraId != null &&
            logicalBaseEquivalentFocalMm > 0.0 &&
            baseEquivalentFocalMm < logicalBaseEquivalentFocalMm * ULTRA_WIDE_FOCAL_RATIO_THRESHOLD
        ) {
            val logicalRange = logicalCharacteristics.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
            if (logicalRange != null && logicalRange.lower < 1.0f) {
                return@lazy logicalRange.lower
            }
        }
        1.0f
    }

    /**
     * Base logical `CONTROL_ZOOM_RATIO` multiplier for hardware ISP zoom during HLG10 Surface
     * recording on this sub-camera.
     */
    val ispZoomBaseRatio: Float by lazy {
        ispZoomRatioForEquivalentFocalMm(baseEquivalentFocalMm, requirePhysicalSubCamera = true)
    }

    /** Logical Camera2 `CONTROL_ZOOM_RATIO` that activates physical sub-camera [physicalId] at 1x crop. */
    fun ispZoomRatioForPhysicalId(physicalId: String): Float {
        val spec = physicalCameras.firstOrNull { it.cameraId == physicalId }
            ?: return ispZoomBaseRatio
        return ispZoomRatioForEquivalentFocalMm(spec.equivalentFocalMm, requirePhysicalSubCamera = false)
    }

    private fun ispZoomRatioForEquivalentFocalMm(
        targetEquivFocalMm: Double,
        requirePhysicalSubCamera: Boolean,
    ): Float {
        if ((requirePhysicalSubCamera && physicalCameraId == null) || logicalBaseEquivalentFocalMm <= 0.0) {
            return 1.0f
        }
        if (targetEquivFocalMm < logicalBaseEquivalentFocalMm * ULTRA_WIDE_FOCAL_RATIO_THRESHOLD) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val logicalRange = logicalCharacteristics.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
                if (logicalRange != null && logicalRange.lower < 1.0f) {
                    return logicalRange.lower
                }
            }
            return 1.0f
        }
        return (targetEquivFocalMm / logicalBaseEquivalentFocalMm).toFloat().coerceAtLeast(1.0f)
    }

    companion object {
        private const val ULTRA_WIDE_FOCAL_RATIO_THRESHOLD = 0.92
    }

    fun toCapabilitiesMap(
        supportsCameraFlip: Boolean = true,
        supportsCameraSwitchWhileRecording: Boolean = true,
        supportsStillCaptureWhileRecording: Boolean = true,
    ): Map<String, Any?> = mapOf(
        CameraKey.HAS_CAMERA_HARDWARE to true,
        CameraKey.SUPPORTS_RAW_SENSOR to (raw != null || maxRaw != null),
        CameraKey.CAMERA_ID to cameraId,
        CameraKey.DEVICE_MAKE to Build.MANUFACTURER,
        CameraKey.DEVICE_MODEL to Build.MODEL,
        CameraKey.CFA_PATTERN to cfaPattern,
        CameraKey.SENSOR_WIDTH to negativeSize.width,
        CameraKey.SENSOR_HEIGHT to negativeSize.height,
        CameraKey.MAX_SENSOR_WIDTH to (maxNegativeSize?.width ?: 0),
        CameraKey.MAX_SENSOR_HEIGHT to (maxNegativeSize?.height ?: 0),
        CameraKey.LENS_FACING to lensFacing.wire,
        CameraKey.SENSOR_ORIENTATION_DEGREES to sensorOrientationDegrees,
        CameraKey.RAW_RESOLUTION_MODE to ((maxRaw?.readout ?: raw?.readout)?.wire ?: RAW_RESOLUTION_NONE),
        CameraKey.PHYSICAL_CAMERAS to physicalCameras.map { it.toChannelMap() },
        CameraKey.SUPPORTS_FOCUS_REGIONS to supportsFocusRegions,
        CameraKey.SUPPORTS_EXPOSURE_REGIONS to supportsExposureRegions,
        CameraKey.SUPPORTS_AE_LOCK to supportsAeLock,
        CameraKey.SUPPORTS_AF_LOCK to supportsAfLock,
        CameraKey.SUPPORTS_MANUAL_FOCUS to supportsManualFocus,
        CameraKey.SUPPORTS_FACE_DETECTION to supportsFaceDetection,
        CameraKey.FOCUS_DISTANCE_CALIBRATION to focusDistanceCalibration.wire,
        CameraKey.MIN_FOCUS_DISTANCE_DIOPTERS to minFocusDistanceDiopters,
        CameraKey.EXPOSURE_COMPENSATION_RANGE_STOPS to mapOf(
            CameraKey.MIN_EV to minEv,
            CameraKey.MAX_EV to maxEv,
            CameraKey.STEP_EV to stepEv,
        ),
        CameraKey.EXPOSURE_TIME_RANGE_NS to mapOf(
            CameraKey.MIN_NS to minExposureTimeNs,
            CameraKey.MAX_NS to maxExposureTimeNs,
        ),
        CameraKey.ISO_RANGE to mapOf(
            CameraKey.MIN_ISO to minIso,
            CameraKey.MAX_ISO to maxIso,
        ),
        CameraKey.SUPPORTED_LOG_SOURCE to supportedLogSource.wire,
        CameraKey.SUPPORTS_10_BIT_HDR_ENCODE to supports10BitHdrEncode,
        CameraKey.SUPPORTS_FLASH to supportsFlash,
        CameraKey.SUPPORTS_TORCH to supportsTorch,
        CameraKey.SUPPORTS_VARIABLE_TORCH_STRENGTH to supportsVariableTorchStrength,
        CameraKey.SUPPORTS_VARIABLE_APERTURE to supportsVariableAperture,
        CameraKey.SUPPORTS_CAMERA_FLIP to supportsCameraFlip,
        CameraKey.SUPPORTS_CAMERA_SWITCH_WHILE_RECORDING to supportsCameraSwitchWhileRecording,
        CameraKey.SUPPORTS_STILL_CAPTURE_WHILE_RECORDING to supportsStillCaptureWhileRecording,
        CameraKey.MAX_VIDEO_FPS to maxVideoFps,
        CameraKey.SUPPORTS_OPTICAL_STABILIZATION to supportsOpticalStabilization,
        CameraKey.SUPPORTS_VIDEO_STABILIZATION to supportsVideoStabilization,
        CameraKey.FALLBACK_REASON to if (raw == null) {
            "Camera $cameraId (${Build.MANUFACTURER} ${Build.MODEL}) does not advertise RAW_SENSOR; " +
                "capturing hardware JPEG at ${jpeg.size}"
        } else {
            null
        }
    )
}

/** Picks the camera for a lens direction and its largest RAW / JPEG streams. */
object CameraSelector {
    private const val TAG = "FilmicCameraSelector"
    private const val CFA_NONE = "NONE"
    private const val FULL_FRAME_DIAGONAL_MM = 43.266615305567875
    private const val DEFAULT_FOCAL_LENGTH_MM = 4.5
    private const val DEFAULT_SENSOR_WIDTH_MM = 6.4
    private const val DEFAULT_SENSOR_HEIGHT_MM = 4.8
    private const val DEFAULT_EQUIV_FOCAL_MM = 24.0
    private const val MIN_PLAUSIBLE_FOCAL_MM = 0.5f
    private const val MAX_PLAUSIBLE_FOCAL_MM = 250.0f
    private const val MIN_PLAUSIBLE_SENSOR_MM = 0.6f
    private const val MAX_PLAUSIBLE_SENSOR_MM = 60.0f
    private const val MIN_PLAUSIBLE_EQUIV_MM = 6.0
    private const val MAX_PLAUSIBLE_EQUIV_MM = 1200.0
    private const val FOCAL_DEDUP_TOLERANCE_MM = 0.05
    private const val MIN_VARIABLE_APERTURE_STOP_COUNT = 1
    private val selectionByIdCache = java.util.concurrent.ConcurrentHashMap<String, CameraSelection>()
    private val selectionByFacingCache = java.util.concurrent.ConcurrentHashMap<LensFacingWire, CameraSelection>()

    fun setPhysicalCameraAvailability(
        logicalCameraId: String,
        physicalCameraId: String,
        available: Boolean,
    ) {
        if (FoldableCameraPostureFilter.recordAvailability(logicalCameraId, physicalCameraId, available)) {
            selectionByIdCache.remove(logicalCameraId)
            selectionByIdCache.remove(physicalCameraId)
            selectionByFacingCache.entries.removeIf { (_, sel) ->
                sel.openableCameraId == logicalCameraId || sel.cameraId == physicalCameraId
            }
        }
    }

    fun noHardwareMap(reason: String): Map<String, Any?> = mapOf(
        CameraKey.HAS_CAMERA_HARDWARE to false,
        CameraKey.FALLBACK_REASON to reason,
    )

    /**
     * Resolves a requested camera ID (which may be a hidden physical sub-camera of a
     * logical multi-camera on API 28+) to an openable top-level camera ID in
     * [CameraManager.getCameraIdList].
     */
    fun resolveOpenableCameraId(manager: CameraManager, requestedId: String): String {
        val topLevelIds = manager.cameraIdList
        if (topLevelIds.contains(requestedId)) {
            return requestedId
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            for (logicalId in topLevelIds) {
                try {
                    val chars = manager.getCameraCharacteristics(logicalId)
                    if (chars.physicalCameraIds.contains(requestedId)) {
                        return logicalId
                    }
                } catch (err: Exception) {
                    Log.w(TAG, "Failed inspecting logical camera $logicalId for sub-camera $requestedId", err)
                }
            }
        }
        return requestedId
    }

    private fun isLogicalMultiCamera(chars: CameraCharacteristics): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return false
        val caps = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES) ?: return false
        return caps.contains(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_LOGICAL_MULTI_CAMERA)
    }

    private fun isRedactedLogicalMultiCamera(chars: CameraCharacteristics): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            isLogicalMultiCamera(chars) &&
            chars.physicalCameraIds.isEmpty()

    private fun isCompleteSelection(selection: CameraSelection): Boolean {
        val logicalChars = selection.logicalCharacteristics
        if (isRedactedLogicalMultiCamera(logicalChars)) return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            isLogicalMultiCamera(logicalChars) &&
            selection.lensFacing != LensFacingWire.FRONT &&
            selection.physicalCameras.size <= 1 &&
            logicalChars.physicalCameraIds.size > 1
        ) {
            return false
        }
        return selection.physicalCameras.isNotEmpty()
    }

    private fun isPostureCurrent(manager: CameraManager, selection: CameraSelection): Boolean =
        FoldableCameraPostureFilter.isPostureCurrent(manager, selection)

    /** First camera facing [facing]; throws [CameraPluginException.NoCamera] when none exists. */
    fun select(manager: CameraManager, facing: LensFacingWire): CameraSelection {
        selectionByFacingCache[facing]
            ?.takeIf { isCompleteSelection(it) && isPostureCurrent(manager, it) }
            ?.let { return it }
        val ids = manager.cameraIdList
        val matchingIds = ids.filter { id ->
            runCatching { manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING) }
                .onFailure { err -> Log.w(TAG, "Skipping camera $id during facing scan: ${err.message}") }
                .getOrNull() == facing.camera2
        }
        val cameraId = matchingIds.firstOrNull { id ->
            runCatching { isLogicalMultiCamera(manager.getCameraCharacteristics(id)) }
                .onFailure { err -> Log.w(TAG, "Skipping camera $id during logical scan: ${err.message}") }
                .getOrDefault(false)
        } ?: matchingIds.firstOrNull() ?: throw CameraPluginException.NoCamera(
            "No ${facing.wire} camera among ${ids.size} camera(s) on ${Build.MANUFACTURER} ${Build.MODEL}",
        )
        return selectById(manager, cameraId).also {
            if (isCompleteSelection(it)) {
                selectionByFacingCache[facing] = it
            }
        }
    }

    internal data class ControlCapabilities(
        val maxAfRegions: Int,
        val maxAeRegions: Int,
        val supportsAeLock: Boolean,
        val supportsAfLock: Boolean,
        val minFocusDiopters: Double,
        val supportsManualFocus: Boolean,
        val maxFaceDetectMode: Int,
        val supportsFaceDetection: Boolean,
        val focusCalibration: FocusCalibrationWire,
    ) {
        val supportsFocusRegions: Boolean get() = maxAfRegions > 0
        val supportsExposureRegions: Boolean get() = maxAeRegions > 0
    }

    private data class ExposureRanges(
        val minEv: Double,
        val maxEv: Double,
        val stepEv: Double,
        val minExposureTimeNs: Long,
        val maxExposureTimeNs: Long,
        val minIso: Int,
        val maxIso: Int,
    )

    /** Selects a specific camera by [cameraId]; throws [CameraPluginException.NoCamera] if invalid. */
    fun selectById(manager: CameraManager, cameraId: String): CameraSelection {
        selectionByIdCache[cameraId]
            ?.takeIf { isCompleteSelection(it) && isPostureCurrent(manager, it) }
            ?.let { return it }
        val openableId = resolveOpenableCameraId(manager, cameraId)
        val logicalChars = try {
            manager.getCameraCharacteristics(openableId)
        } catch (err: Exception) {
            Log.w(TAG, "Unavailable cameraId '$cameraId' (openableId '$openableId')", err)
            throw CameraPluginException.NoCamera("Unavailable cameraId '$cameraId'", err)
        }
        val logicalStreamMap = logicalChars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            ?: throw CameraPluginException.NoCamera("Camera $openableId has no stream configuration map")
        val logicalJpegSize = largest(logicalStreamMap.getOutputSizes(ImageFormat.JPEG))
            ?: throw CameraPluginException.NoCamera("Camera $openableId lists no JPEG output size")
        val facing = LensFacingWire.fromCamera2(logicalChars.get(CameraCharacteristics.LENS_FACING))
        val logicalRaw = selectRawStream(logicalChars, logicalStreamMap)
        val logicalNegativeSize = logicalRaw?.size ?: logicalJpegSize
        val logicalBaseSpec = buildPhysicalSpec(openableId, logicalChars, facing, logicalNegativeSize)
        val physicalCameras = enumeratePhysicalCameras(
            manager = manager,
            logicalId = openableId,
            logicalChars = logicalChars,
            facing = facing,
            fallbackPixelSize = logicalNegativeSize,
        )

        val effectiveCameraId = resolveEffectiveCameraId(
            cameraId = cameraId,
            openableId = openableId,
            facing = facing,
            logicalBaseSpec = logicalBaseSpec,
            physicalCameras = physicalCameras,
        )
        val physicalSubCameraId = resolvePhysicalSubCameraId(effectiveCameraId, openableId, logicalChars)
        val chars = resolveTargetCharacteristics(manager, effectiveCameraId, openableId, logicalChars)
        val streamMap = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP) ?: logicalStreamMap
        val jpegSize = largest(streamMap.getOutputSizes(ImageFormat.JPEG)) ?: logicalJpegSize
        val raw = selectRawStream(chars, streamMap)
        val maxRaw = selectMaxRawStream(chars, logicalChars, raw)
        val maxJpeg = selectMaxJpegStream(chars, logicalChars, jpegSize)
        val negativeSize = raw?.size ?: jpegSize
        val baseSpec = buildPhysicalSpec(effectiveCameraId, chars, facing, negativeSize)

        val ctrl = resolveControlCapabilities(chars, logicalChars, isPhysicalSubCamera = physicalSubCameraId != null)
        val exp = resolveExposureRanges(chars, logicalChars)
        val (logSource, supports10BitHdr) = probeLogSource(chars, streamMap)
        val flashCaps = FlashControl.probeCapabilities(chars, logicalChars)
        val availableApertures = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES)
            ?: logicalChars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES)
        val physicalCharsById = collectPhysicalCharacteristics(manager, openableId, logicalChars, physicalCameras)

        val selection = CameraSelection(
            cameraId = effectiveCameraId,
            openableCameraId = openableId,
            physicalCameraId = physicalSubCameraId,
            characteristics = chars,
            logicalCharacteristics = logicalChars,
            lensFacing = facing,
            sensorOrientationDegrees = getOrLogical(chars, logicalChars, CameraCharacteristics.SENSOR_ORIENTATION)
                ?: throw CameraPluginException.NoCamera("Camera $effectiveCameraId reports no SENSOR_ORIENTATION"),
            raw = raw,
            jpeg = StillStreamSpec(jpegSize, SensorReadout.STANDARD, ImageFormat.JPEG),
            maxRaw = maxRaw,
            maxJpeg = maxJpeg,
            cfaPattern = cfaPatternOf(chars),
            physicalCameras = physicalCameras,
            supportsFocusRegions = ctrl.maxAfRegions > 0,
            supportsExposureRegions = ctrl.maxAeRegions > 0,
            maxAfRegions = ctrl.maxAfRegions,
            supportsAeLock = ctrl.supportsAeLock,
            supportsAfLock = ctrl.supportsAfLock,
            supportsManualFocus = ctrl.supportsManualFocus,
            supportsFaceDetection = ctrl.supportsFaceDetection,
            maxFaceDetectMode = ctrl.maxFaceDetectMode,
            focusDistanceCalibration = ctrl.focusCalibration,
            minFocusDistanceDiopters = ctrl.minFocusDiopters,
            minEv = exp.minEv,
            maxEv = exp.maxEv,
            stepEv = exp.stepEv,
            minExposureTimeNs = exp.minExposureTimeNs,
            maxExposureTimeNs = exp.maxExposureTimeNs,
            minIso = exp.minIso,
            maxIso = exp.maxIso,
            supportedLogSource = logSource,
            supports10BitHdrEncode = supports10BitHdr,
            supportsFlash = flashCaps.supportsFlash,
            supportsTorch = flashCaps.supportsTorch,
            maxTorchStrengthLevel = flashCaps.maxTorchStrengthLevel,
            defaultTorchStrengthLevel = flashCaps.defaultTorchStrengthLevel,
            supportsVariableTorchStrength = flashCaps.supportsVariableTorchStrength,
            supportsVariableAperture = computeSupportsVariableAperture(availableApertures),
            baseEquivalentFocalMm = baseSpec.equivalentFocalMm,
            logicalBaseEquivalentFocalMm = logicalBaseSpec.equivalentFocalMm,
            physicalCharacteristicsById = physicalCharsById,
        )
        logAgainstPixelArray(selection)
        if (isCompleteSelection(selection)) {
            if (cameraId == effectiveCameraId || cameraId == openableId) {
                selectionByIdCache[cameraId] = selection
            }
            selectionByIdCache[effectiveCameraId] = selection
        }
        return selection
    }

    internal fun resolveEffectiveCameraId(
        cameraId: String,
        openableId: String,
        facing: LensFacingWire,
        logicalBaseSpec: PhysicalCameraSpecWire,
        physicalCameras: List<PhysicalCameraSpecWire>,
    ): String {
        val isFilteredOutFrontSubCamera = facing == LensFacingWire.FRONT &&
            physicalCameras.isNotEmpty() &&
            physicalCameras.none { it.cameraId == cameraId }
        if ((cameraId == openableId || isFilteredOutFrontSubCamera) && physicalCameras.isNotEmpty()) {
            val defaultSub = physicalCameras.firstOrNull {
                abs(it.focalLengthMm - logicalBaseSpec.focalLengthMm) <= FOCAL_DEDUP_TOLERANCE_MM
            } ?: physicalCameras.minByOrNull {
                abs(it.equivalentFocalMm - logicalBaseSpec.equivalentFocalMm)
            }
            return defaultSub?.cameraId ?: cameraId
        }
        return cameraId
    }

    private fun resolvePhysicalSubCameraId(
        effectiveCameraId: String,
        openableId: String,
        logicalChars: CameraCharacteristics,
    ): String? {
        return if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            effectiveCameraId != openableId &&
            logicalChars.physicalCameraIds.contains(effectiveCameraId)
        ) {
            effectiveCameraId
        } else {
            null
        }
    }

    private fun resolveTargetCharacteristics(
        manager: CameraManager,
        effectiveCameraId: String,
        openableId: String,
        logicalChars: CameraCharacteristics,
    ): CameraCharacteristics {
        if (effectiveCameraId != openableId) {
            return try {
                manager.getCameraCharacteristics(effectiveCameraId)
            } catch (err: Exception) {
                Log.w(TAG, "Falling back to logical characteristics for $effectiveCameraId", err)
                logicalChars
            }
        }
        return logicalChars
    }

    private fun <T> getOrLogical(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
        key: CameraCharacteristics.Key<T>,
    ): T? = chars.get(key) ?: logicalChars.get(key)

    internal fun hasActiveAutoFocusMode(afModes: IntArray?): Boolean =
        afModes?.any { mode ->
            mode == CameraMetadata.CONTROL_AF_MODE_AUTO ||
                mode == CameraMetadata.CONTROL_AF_MODE_MACRO ||
                mode == CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE ||
                mode == CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO
        } == true

    internal fun resolveControlCapabilitiesFromMetadata(
        physicalMaxAfRegions: Int?,
        logicalMaxAfRegions: Int?,
        physicalMaxAeRegions: Int?,
        logicalMaxAeRegions: Int?,
        physicalAeLockAvailable: Boolean?,
        logicalAeLockAvailable: Boolean?,
        afModes: IntArray?,
        rawMinFocusDiopters: Float?,
        faceDetectModes: IntArray?,
        rawFocusCalibration: Int?,
        isPhysicalSubCamera: Boolean,
        aeLockSupportedByApiDefault: Boolean = false,
        hasManualSensorCapability: Boolean = true,
    ): ControlCapabilities {
        val cleanMinDiopters = rawMinFocusDiopters
            ?.takeIf { it.isFinite() && it > 0.0f }
            ?.toDouble() ?: 0.0
        val hasActiveAf = hasActiveAutoFocusMode(afModes)
        val fixedFocus = cleanMinDiopters <= CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS && !hasActiveAf
        val maxAfRegions = when {
            fixedFocus || !hasActiveAf -> 0
            cleanMinDiopters <= CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS -> {
                // Never leak logical AF region counts onto a physical camera whose own MFD is 0 / omitted.
                (physicalMaxAfRegions ?: 0).coerceAtLeast(0)
            }
            else -> (physicalMaxAfRegions ?: logicalMaxAfRegions ?: 0).coerceAtLeast(0)
        }
        val maxAeRegions = (
            physicalMaxAeRegions?.takeIf { it > 0 }
                ?: if (isPhysicalSubCamera) {
                    logicalMaxAeRegions ?: physicalMaxAeRegions
                } else {
                    physicalMaxAeRegions ?: logicalMaxAeRegions
                }
                ?: 0
            ).coerceAtLeast(0)
        val supportsAeLock = if (aeLockSupportedByApiDefault) {
            true
        } else {
            physicalAeLockAvailable == true || logicalAeLockAvailable == true
        }
        val supportsAfLock = !fixedFocus && hasActiveAf
        val supportsAfOff = afModes == null || afModes.isEmpty() || afModes.contains(CameraMetadata.CONTROL_AF_MODE_OFF)
        val supportsManualFocus = !fixedFocus &&
            cleanMinDiopters > CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS &&
            hasManualSensorCapability &&
            supportsAfOff
        val maxFaceDetectMode = faceDetectModes
            ?.filter { it <= CameraMetadata.STATISTICS_FACE_DETECT_MODE_FULL }
            ?.maxOrNull()
            ?: CameraMetadata.STATISTICS_FACE_DETECT_MODE_OFF
        val supportsFaceDetection = maxFaceDetectMode > CameraMetadata.STATISTICS_FACE_DETECT_MODE_OFF
        val focusCalibration = if (fixedFocus) {
            FocusCalibrationWire.UNCALIBRATED
        } else {
            FocusCalibrationWire.fromCamera2(rawFocusCalibration)
        }
        return ControlCapabilities(
            maxAfRegions = maxAfRegions,
            maxAeRegions = maxAeRegions,
            supportsAeLock = supportsAeLock,
            supportsAfLock = supportsAfLock,
            minFocusDiopters = cleanMinDiopters,
            supportsManualFocus = supportsManualFocus,
            maxFaceDetectMode = maxFaceDetectMode,
            supportsFaceDetection = supportsFaceDetection,
            focusCalibration = focusCalibration,
        )
    }

    private fun resolveControlCapabilities(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
        isPhysicalSubCamera: Boolean,
    ): ControlCapabilities = resolveControlCapabilitiesFromMetadata(
        physicalMaxAfRegions = chars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF),
        logicalMaxAfRegions = logicalChars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF),
        physicalMaxAeRegions = chars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AE),
        logicalMaxAeRegions = logicalChars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AE),
        physicalAeLockAvailable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            chars.get(CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE)
        } else {
            null
        },
        logicalAeLockAvailable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            logicalChars.get(CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE)
        } else {
            null
        },
        afModes = chars.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES),
        rawMinFocusDiopters = chars.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE),
        faceDetectModes = chars.get(CameraCharacteristics.STATISTICS_INFO_AVAILABLE_FACE_DETECT_MODES),
        rawFocusCalibration = chars.get(CameraCharacteristics.LENS_INFO_FOCUS_DISTANCE_CALIBRATION),
        isPhysicalSubCamera = isPhysicalSubCamera || chars !== logicalChars,
        aeLockSupportedByApiDefault = Build.VERSION.SDK_INT < Build.VERSION_CODES.M,
        hasManualSensorCapability = StillRequests.supportsCapability(
            chars,
            CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR,
        ) || StillRequests.supportsCapability(
            logicalChars,
            CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR,
        ),
    )

    private fun resolveExposureRanges(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
    ): ExposureRanges {
        val aeCompRange = getOrLogical(chars, logicalChars, CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
        val aeCompStep = getOrLogical(chars, logicalChars, CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP)
            ?.toDouble() ?: 0.0
        val minEv = (aeCompRange?.lower ?: 0) * aeCompStep
        val maxEv = (aeCompRange?.upper ?: 0) * aeCompStep

        val expTimeRange = getOrLogical(chars, logicalChars, CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
        val minExposureTimeNs = expTimeRange?.lower ?: 0L
        val maxExposureTimeNs = expTimeRange?.upper ?: 0L

        val isoRange = getOrLogical(chars, logicalChars, CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
        val minIso = isoRange?.lower ?: 0
        val maxIso = isoRange?.upper ?: 0

        return ExposureRanges(
            minEv = minEv,
            maxEv = maxEv,
            stepEv = aeCompStep,
            minExposureTimeNs = minExposureTimeNs,
            maxExposureTimeNs = maxExposureTimeNs,
            minIso = minIso,
            maxIso = maxIso,
        )
    }

    /**
     * On foldable logical front cameras (whose physical constituents sit on opposite outer-cover vs
     * inner-main displays with distinct `SENSOR_ORIENTATION` values), retains only the constituent(s)
     * matching the logical camera's active-posture [logicalOrientation] so flipping never opens a
     * folded-shut inner sensor or a backward-facing outer sensor.
     */
    /** True when [manager] exposes at least one camera on a lens facing other than [facing]. */
    fun hasAlternateFacingCamera(manager: CameraManager, facing: LensFacingWire): Boolean =
        runCatching {
            manager.cameraIdList.any { id ->
                val candidateFacing = runCatching {
                    manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING)
                }.onFailure { err ->
                    Log.w(TAG, "Camera characteristics query failed for id=$id: ${err.message}")
                }.getOrNull()
                candidateFacing != null && candidateFacing != facing.camera2
            }
        }.onFailure { err -> Log.w(TAG, "Alternate camera facing query failed: ${err.message}", err) }
            .getOrDefault(false)

    internal fun selectPostureActivePhysicalIds(
        ids: Collection<String>,
        facing: LensFacingWire,
        logicalOrientation: Int?,
        orientationForId: (String) -> Int?,
        unavailableIds: Set<String> = emptySet(),
        logicalSignature: FoldableCameraPostureFilter.PhysicalSignature? = null,
        signatureForId: ((String) -> FoldableCameraPostureFilter.PhysicalSignature?)? = null,
    ): Collection<String> = FoldableCameraPostureFilter.selectActivePhysicalIds(
        ids = ids,
        facing = facing,
        logicalOrientation = logicalOrientation,
        orientationForId = orientationForId,
        unavailableIds = unavailableIds,
        logicalSignature = logicalSignature,
        signatureForId = signatureForId,
    )

    private fun filterPhysicalIdsForActivePosture(
        manager: CameraManager,
        logicalId: String,
        logicalChars: CameraCharacteristics,
        ids: Set<String>,
        facing: LensFacingWire,
    ): Collection<String> = FoldableCameraPostureFilter.filterForActivePosture(
        manager = manager,
        logicalId = logicalId,
        logicalChars = logicalChars,
        ids = ids,
        facing = facing,
    )

    private fun buildPhysicalSpecsForIds(
        manager: CameraManager,
        ids: Collection<String>,
        facing: LensFacingWire,
        fallbackPixelSize: Size,
    ): List<PhysicalCameraSpecWire> = ids.mapNotNull { id ->
        try {
            val pChars = manager.getCameraCharacteristics(id)
            buildPhysicalSpec(id, pChars, facing, fallbackPixelSize)
        } catch (err: Exception) {
            Log.w(TAG, "Skipping physical camera $id", err)
            null
        }
    }

    private fun deduplicateSpecsByFocalLength(
        rawSubSpecs: List<PhysicalCameraSpecWire>,
    ): List<PhysicalCameraSpecWire> {
        val deduplicated = mutableListOf<PhysicalCameraSpecWire>()
        for (spec in rawSubSpecs) {
            val existingIdx = deduplicated.indexOfFirst {
                abs(it.focalLengthMm - spec.focalLengthMm) <= FOCAL_DEDUP_TOLERANCE_MM
            }
            if (existingIdx < 0) {
                deduplicated.add(spec)
            } else {
                val existing = deduplicated[existingIdx]
                val existingArea = existing.sensorWidthMm * existing.sensorHeightMm
                val candidateArea = spec.sensorWidthMm * spec.sensorHeightMm
                if (candidateArea > existingArea) {
                    deduplicated[existingIdx] = spec
                }
            }
        }
        return deduplicated.sortedBy { it.equivalentFocalMm }
    }

    private fun findLogicalSiblingPhysicalIds(
        manager: CameraManager,
        facing: LensFacingWire,
    ): Set<String> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return emptySet()
        for (id in manager.cameraIdList) {
            try {
                val idChars = manager.getCameraCharacteristics(id)
                if (idChars.get(CameraCharacteristics.LENS_FACING) == facing.camera2 &&
                    idChars.physicalCameraIds.isNotEmpty()
                ) {
                    return idChars.physicalCameraIds
                }
            } catch (err: Exception) {
                Log.w(TAG, "Skipping logical camera scan for $id", err)
            }
        }
        return emptySet()
    }

    private fun enumeratePhysicalCameras(
        manager: CameraManager,
        logicalId: String,
        logicalChars: CameraCharacteristics,
        facing: LensFacingWire,
        fallbackPixelSize: Size,
    ): List<PhysicalCameraSpecWire> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val subIds = logicalChars.physicalCameraIds.ifEmpty {
                findLogicalSiblingPhysicalIds(manager, facing)
            }
            if (subIds.isNotEmpty()) {
                val postureFilteredIds = filterPhysicalIdsForActivePosture(
                    manager = manager,
                    logicalId = logicalId,
                    logicalChars = logicalChars,
                    ids = subIds,
                    facing = facing,
                )
                val rawSubSpecs = buildPhysicalSpecsForIds(manager, postureFilteredIds, facing, fallbackPixelSize)
                if (rawSubSpecs.isNotEmpty()) {
                    // Deduplicate virtual 2x in-sensor crop proxy IDs that share the same
                    // physical focal length (e.g. Pixel 9 Pro IDs 9/5/6 vs real optical
                    // sensors 3/2/4) by keeping the full-sensor entry with the largest
                    // physical sensor area.
                    return deduplicateSpecsByFocalLength(rawSubSpecs)
                }
            }
        }

        val candidateIds = linkedSetOf<String>()
        manager.cameraIdList.forEach { id ->
            val idChars = runCatching { manager.getCameraCharacteristics(id) }
                .onFailure { err -> Log.w(TAG, "Skipping camera $id during physical enumeration: ${err.message}") }
                .getOrNull() ?: return@forEach
            val capabilities = idChars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES) ?: IntArray(0)
            if (idChars.get(CameraCharacteristics.LENS_FACING) == facing.camera2 &&
                capabilities.contains(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE)
            ) {
                candidateIds.add(id)
            }
        }

        if (candidateIds.isEmpty()) {
            candidateIds.add(logicalId)
        }
        return deduplicateSpecsByFocalLength(
            buildPhysicalSpecsForIds(manager, candidateIds, facing, fallbackPixelSize),
        )
    }

    private fun buildPhysicalSpec(
        id: String,
        chars: CameraCharacteristics,
        facing: LensFacingWire,
        fallbackPixelSize: Size,
    ): PhysicalCameraSpecWire {
        val reportedFocalMm = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)
            ?.firstOrNull()
            ?.takeIf { it.isFinite() && it in MIN_PLAUSIBLE_FOCAL_MM..MAX_PLAUSIBLE_FOCAL_MM }
            ?.toDouble()
        val reportedPhysicalSize = chars.get(CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE)
            ?.takeIf {
                it.width.isFinite() && it.height.isFinite() &&
                    it.width in MIN_PLAUSIBLE_SENSOR_MM..MAX_PLAUSIBLE_SENSOR_MM &&
                    it.height in MIN_PLAUSIBLE_SENSOR_MM..MAX_PLAUSIBLE_SENSOR_MM
            }
        val fullPixelSize = chars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
        val activeArray = chars.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
        val activeW = activeArray?.width()?.takeIf { it > 0 }
        val activeH = activeArray?.height()?.takeIf { it > 0 }
        val activeScaleW = if (fullPixelSize != null && activeW != null && fullPixelSize.width >= activeW) {
            activeW.toDouble() / fullPixelSize.width.toDouble()
        } else {
            1.0
        }
        val activeScaleH = if (fullPixelSize != null && activeH != null && fullPixelSize.height >= activeH) {
            activeH.toDouble() / fullPixelSize.height.toDouble()
        } else {
            1.0
        }
        val focalMm = reportedFocalMm ?: DEFAULT_FOCAL_LENGTH_MM
        val sensorW = reportedPhysicalSize?.let { it.width.toDouble() * activeScaleW } ?: DEFAULT_SENSOR_WIDTH_MM
        val sensorH = reportedPhysicalSize?.let { it.height.toDouble() * activeScaleH } ?: DEFAULT_SENSOR_HEIGHT_MM
        val pixelSize = if (activeW != null && activeH != null) {
            Size(activeW, activeH)
        } else {
            fullPixelSize ?: fallbackPixelSize
        }
        val equivFocalMm = FilmicNativePreviewBridge.equivalentFocalFromSensorMm(focalMm, sensorW, sensorH)
            ?: run {
                val sensorDiag = hypot(sensorW, sensorH)
                if (sensorDiag > 0.0) focalMm * (FULL_FRAME_DIAGONAL_MM / sensorDiag) else DEFAULT_EQUIV_FOCAL_MM
            }
        val isCalibrated = facing != LensFacingWire.EXTERNAL &&
            reportedFocalMm != null &&
            reportedPhysicalSize != null &&
            equivFocalMm.isFinite() &&
            equivFocalMm in MIN_PLAUSIBLE_EQUIV_MM..MAX_PLAUSIBLE_EQUIV_MM
        val minFocusDiopters = chars.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE)
            ?.takeIf { it.isFinite() && it >= 0.0f }
            ?.toDouble() ?: 0.0
        return PhysicalCameraSpecWire(
            cameraId = id,
            lensFacing = facing,
            focalLengthMm = focalMm,
            sensorWidthMm = sensorW,
            sensorHeightMm = sensorH,
            pixelWidth = pixelSize.width.coerceAtLeast(1),
            pixelHeight = pixelSize.height.coerceAtLeast(1),
            equivalentFocalMm = equivFocalMm,
            apertureFNumber = minPositiveApertureOrNull(
                chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES),
            )?.toDouble(),
            minFocusDistanceDiopters = minFocusDiopters,
            hasCalibratedFocalLength = isCalibrated,
        )
    }

    internal fun computeSupportsVariableAperture(apertures: FloatArray?): Boolean =
        (apertures?.filter { it.isFinite() && it > 0f }?.distinct()?.size ?: 0) > MIN_VARIABLE_APERTURE_STOP_COUNT

    internal fun minPositiveApertureOrNull(apertures: FloatArray?): Float? =
        apertures?.filter { it.isFinite() && it > 0f }?.minOrNull()

    private fun collectPhysicalCharacteristics(
        manager: CameraManager,
        openableId: String,
        logicalChars: CameraCharacteristics,
        physicalCameras: List<PhysicalCameraSpecWire>,
    ): Map<String, CameraCharacteristics> {
        val ids = linkedSetOf<String>()
        ids.add(openableId)
        physicalCameras.forEach { ids.add(it.cameraId) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            ids.addAll(logicalChars.physicalCameraIds)
        }
        val map = LinkedHashMap<String, CameraCharacteristics>(ids.size)
        map[openableId] = logicalChars
        for (id in ids) {
            if (id == openableId) continue
            try {
                map[id] = manager.getCameraCharacteristics(id)
            } catch (err: Exception) {
                Log.w(TAG, "Skipping characteristics cache for physical camera $id", err)
            }
        }
        return map
    }

    /**
     * Honest 10-bit Log capability resolver:
     * - Advertises [LogSourceWire.HLG10] on API 33+ only when Camera2 publishes
     *   `DynamicRangeProfiles.HLG10` AND its capture-request constraints allow pairing the 10-bit
     *   `MediaCodec` Surface with either the standard 8-bit viewfinder or a 10-bit `YCBCR_P010`
     *   preview reader.
     * - Never advertises unimplemented `FILMIC_LOG_FROM_RAW` or inflated 8-bit `YUV_420_888` as Log.
     */
    internal fun resolveLogSourceCapability(
        sdkInt: Int,
        supportsHlg10Profile: Boolean,
        hlg10Constraints: Set<Long>?,
        standardProfile: Long,
        hasP010PreviewOutput: Boolean,
        hasHardware10BitEncoder: Boolean,
    ): Pair<LogSourceWire, Boolean> {
        if (sdkInt < Build.VERSION_CODES.TIRAMISU || !supportsHlg10Profile) {
            return LogSourceWire.NONE to false
        }
        val constraints = hlg10Constraints ?: return LogSourceWire.NONE to false
        val previewMode = Hlg10SurfaceRecording.resolvePreviewMode(
            constraints = constraints,
            standardProfile = standardProfile,
            hasP010PreviewOutput = hasP010PreviewOutput,
        )
        if (previewMode == null) {
            return LogSourceWire.NONE to false
        }
        return LogSourceWire.HLG10 to hasHardware10BitEncoder
    }

    private fun probeLogSource(
        chars: CameraCharacteristics,
        streamMap: StreamConfigurationMap,
    ): Pair<LogSourceWire, Boolean> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return LogSourceWire.NONE to false
        }
        val dynamicProfiles = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_DYNAMIC_RANGE_PROFILES)
            ?: return LogSourceWire.NONE to false
        val supportsHlg10 = dynamicProfiles.supportedProfiles.contains(DynamicRangeProfiles.HLG10)
        if (!supportsHlg10) {
            return LogSourceWire.NONE to false
        }
        val constraints = runCatching {
            dynamicProfiles.getProfileCaptureRequestConstraints(DynamicRangeProfiles.HLG10)
        }.onFailure { err ->
            Log.w(TAG, "Failed querying HLG10 dynamic range constraints", err)
        }.getOrNull()
        val p010Sizes = runCatching { streamMap.getOutputSizes(ImageFormat.YCBCR_P010) }
            .onFailure { err -> Log.d(TAG, "YCBCR_P010 output sizes unavailable: ${err.message}") }
            .getOrNull()
            ?.map { EncodeSize(it.width, it.height) }
            .orEmpty()
        val hasP010Preview = Hlg10SurfaceRecording.selectP010PreviewSize(p010Sizes) != null
        return resolveLogSourceCapability(
            sdkInt = Build.VERSION.SDK_INT,
            supportsHlg10Profile = true,
            hlg10Constraints = constraints,
            standardProfile = DynamicRangeProfiles.STANDARD,
            hasP010PreviewOutput = hasP010Preview,
            hasHardware10BitEncoder = VideoArtifactBuilder.is10BitHevcSupported(),
        )
    }

    private val RAW_CANDIDATE_FORMATS = intArrayOf(
        ImageFormat.RAW_SENSOR,
        ImageFormat.RAW10,
        ImageFormat.RAW12,
    )

    /** Returns `true` strictly for 2x2 Bayer mosaic sensors (`RGGB`, `GRBG`, `GBRG`, `BGGR`), rejecting `MONO`/`NIR`/`RGB`. */
    internal fun isSupportedBayerRawCapability(
        capabilities: IntArray?,
        cfaArrangement: Int?,
    ): Boolean = capabilities?.contains(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW) == true &&
        CfaArrangement.isBayerMosaic(cfaArrangement)

    internal fun cfaPatternNameForArrangement(cfaArrangement: Int?): String =
        CfaArrangement.fromCamera2(cfaArrangement)
            ?.takeIf { it.isBayerMosaic }
            ?.name ?: CFA_NONE

    /**
     * Largest standard-readout Bayer RAW stream (`RAW_SENSOR`, `RAW10`, or `RAW12`), rejecting
     * non-Bayer `MONO` / `NIR` / `RGB` sensors.
     */
    private fun selectRawStream(
        chars: CameraCharacteristics,
        streamMap: StreamConfigurationMap,
    ): StillStreamSpec? {
        val capabilities = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
        val cfaArrangement = chars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT)
        if (!isSupportedBayerRawCapability(capabilities, cfaArrangement)) {
            return null
        }
        for (format in RAW_CANDIDATE_FORMATS) {
            val standard = largest(streamMap.getOutputSizes(format))
            if (standard != null) {
                return StillStreamSpec(standard, SensorReadout.STANDARD, format)
            }
        }
        return null
    }

    /**
     * Optional unbinned (`SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION`) Bayer RAW stream on API 31+ sensors
     * when `SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION` advertises a larger RAW stream
     * (`RAW_SENSOR`, `RAW10`, or `RAW12`) than the standard binned stream. Rejects `MONO`/`NIR`/`RGB`.
     */
    private fun selectMaxRawStream(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
        standardRaw: StillStreamSpec?,
    ): StillStreamSpec? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            return null
        }
        val capabilities = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
            ?: logicalChars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
        val cfaArrangement = chars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT)
            ?: logicalChars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT)
        if (!isSupportedBayerRawCapability(capabilities, cfaArrangement)) {
            return null
        }
        val maxMap = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION)
            ?: logicalChars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION)
            ?: return null
        val baselineArea = standardRaw?.size?.let(::area) ?: 0L
        var bestSpec: StillStreamSpec? = null
        var bestArea = baselineArea
        for (format in RAW_CANDIDATE_FORMATS) {
            val candidateSize = largest(maxMap.getOutputSizes(format)) ?: continue
            val candidateArea = area(candidateSize)
            if (candidateArea > bestArea) {
                bestArea = candidateArea
                bestSpec = StillStreamSpec(candidateSize, SensorReadout.MAXIMUM_RESOLUTION, format)
            }
        }
        return bestSpec
    }

    private fun selectMaxJpegStream(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
        standardJpegSize: Size,
    ): StillStreamSpec? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            return null
        }
        val maxMap = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION)
            ?: logicalChars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION)
            ?: return null
        val maxJpegSize = largest(maxMap.getOutputSizes(ImageFormat.JPEG)) ?: return null
        return if (area(maxJpegSize) > area(standardJpegSize)) {
            StillStreamSpec(maxJpegSize, SensorReadout.MAXIMUM_RESOLUTION, ImageFormat.JPEG)
        } else {
            null
        }
    }

    private fun logAgainstPixelArray(selection: CameraSelection) {
        val raw = selection.raw ?: return
        val pixelArray = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
        val maxPixelArray = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE_MAXIMUM_RESOLUTION)
        } else {
            null
        }
        Log.i(
            TAG,
            "Camera ${selection.cameraId}: RAW ${raw.size} (${raw.readout.wire}, fmt=${raw.format}), " +
                "maxRAW=${selection.maxRaw?.size} (fmt=${selection.maxRaw?.format}), " +
                "pixelArray=$pixelArray (max=$maxPixelArray), JPEG=${selection.jpeg.size} (maxJPEG=${selection.maxJpeg?.size})",
        )
    }

    private fun cfaPatternOf(chars: CameraCharacteristics): String =
        cfaPatternNameForArrangement(chars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT))

    private fun largest(sizes: Array<Size>?): Size? = sizes?.maxByOrNull(::area)

    private fun area(size: Size): Long = size.width.toLong() * size.height.toLong()
}
