package com.example.filmic_flutter_ui

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.params.DynamicRangeProfiles
import android.hardware.camera2.params.StreamConfigurationMap
import android.os.Build
import android.util.Log
import android.util.Size
import kotlin.math.hypot

/** A still output stream: its size and the sensor readout it needs. */
data class StillStreamSpec(val size: Size, val readout: SensorReadout)

/**
 * Everything the plugin needs to know about one physical camera to open it at
 * full resolution.
 */
data class CameraSelection(
    val cameraId: String,
    val characteristics: CameraCharacteristics,
    val lensFacing: LensFacingWire,
    val sensorOrientationDegrees: Int,
    /** Largest `RAW_SENSOR` stream, `null` when the camera has no RAW capability. */
    val raw: StillStreamSpec?,
    /** Largest `JPEG` stream (the JPEG tier). */
    val jpeg: StillStreamSpec,
    val cfaPattern: String,
    val physicalCameras: List<PhysicalCameraSpecWire>,
    val supportsFocusRegions: Boolean,
    val supportsExposureRegions: Boolean,
    val supportsAeLock: Boolean,
    val supportsAfLock: Boolean,
    val supportsManualFocus: Boolean,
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
) {
    /** Size of the full-resolution negative this camera produces. */
    val negativeSize: Size get() = raw?.size ?: jpeg.size

    fun toCapabilitiesMap(): Map<String, Any?> = mapOf(
        CameraKey.HAS_CAMERA_HARDWARE to true,
        CameraKey.SUPPORTS_RAW_SENSOR to (raw != null),
        CameraKey.CAMERA_ID to cameraId,
        CameraKey.DEVICE_MAKE to Build.MANUFACTURER,
        CameraKey.DEVICE_MODEL to Build.MODEL,
        CameraKey.CFA_PATTERN to cfaPattern,
        CameraKey.SENSOR_WIDTH to negativeSize.width,
        CameraKey.SENSOR_HEIGHT to negativeSize.height,
        CameraKey.LENS_FACING to lensFacing.wire,
        CameraKey.SENSOR_ORIENTATION_DEGREES to sensorOrientationDegrees,
        CameraKey.RAW_RESOLUTION_MODE to (raw?.readout?.wire ?: RAW_RESOLUTION_NONE),
        CameraKey.PHYSICAL_CAMERAS to physicalCameras.map { it.toChannelMap() },
        CameraKey.SUPPORTS_FOCUS_REGIONS to supportsFocusRegions,
        CameraKey.SUPPORTS_EXPOSURE_REGIONS to supportsExposureRegions,
        CameraKey.SUPPORTS_AE_LOCK to supportsAeLock,
        CameraKey.SUPPORTS_AF_LOCK to supportsAfLock,
        CameraKey.SUPPORTS_MANUAL_FOCUS to supportsManualFocus,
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
        CameraKey.FALLBACK_REASON to if (raw == null) {
            "Camera $cameraId (${Build.MANUFACTURER} ${Build.MODEL}) does not advertise RAW_SENSOR; " +
                "capturing hardware JPEG at ${jpeg.size}"
        } else {
            null
        },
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
    private const val MAX_30FPS_FRAME_DURATION_NS = 33_333_333L

    fun noHardwareMap(reason: String): Map<String, Any?> = mapOf(
        CameraKey.HAS_CAMERA_HARDWARE to false,
        CameraKey.FALLBACK_REASON to reason,
    )

    /** First camera facing [facing]; throws [CameraPluginException.NoCamera] when none exists. */
    fun select(manager: CameraManager, facing: LensFacingWire): CameraSelection {
        val ids = manager.cameraIdList
        val cameraId = ids.firstOrNull { id ->
            manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING) == facing.camera2
        } ?: throw CameraPluginException.NoCamera(
            "No ${facing.wire} camera among ${ids.size} camera(s) on ${Build.MANUFACTURER} ${Build.MODEL}",
        )
        return selectById(manager, cameraId)
    }

    /** Selects a specific camera by [cameraId]; throws [CameraPluginException.NoCamera] if invalid. */
    fun selectById(manager: CameraManager, cameraId: String): CameraSelection {
        val chars = try {
            manager.getCameraCharacteristics(cameraId)
        } catch (err: IllegalArgumentException) {
            throw CameraPluginException.NoCamera("Unknown cameraId '$cameraId'")
        }
        val streamMap = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            ?: throw CameraPluginException.NoCamera("Camera $cameraId has no stream configuration map")
        val jpegSize = largest(streamMap.getOutputSizes(ImageFormat.JPEG))
            ?: throw CameraPluginException.NoCamera("Camera $cameraId lists no JPEG output size")
        val facing = LensFacingWire.fromCamera2(chars.get(CameraCharacteristics.LENS_FACING))
        val raw = selectRawStream(chars, streamMap)
        val negativeSize = raw?.size ?: jpegSize
        val physicalCameras = enumeratePhysicalCameras(manager, cameraId, chars, facing, negativeSize)

        val maxAfRegions = chars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF) ?: 0
        val maxAeRegions = chars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AE) ?: 0
        val supportsAeLock = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            chars.get(CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE) == true
        } else {
            true
        }
        val afModes = chars.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES) ?: IntArray(0)
        val supportsAfLock = afModes.any {
            it == CameraMetadata.CONTROL_AF_MODE_AUTO ||
                it == CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE ||
                it == CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO
        }
        val minFocusDiopters = (chars.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE) ?: 0.0f).toDouble()
        val supportsManualFocus = minFocusDiopters > 0.0
        val focusCalibration = FocusCalibrationWire.fromCamera2(
            chars.get(CameraCharacteristics.LENS_INFO_FOCUS_DISTANCE_CALIBRATION),
        )

        val aeCompRange = chars.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
        val aeCompStep = chars.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP)?.toDouble() ?: 0.0
        val minEv = (aeCompRange?.lower ?: 0) * aeCompStep
        val maxEv = (aeCompRange?.upper ?: 0) * aeCompStep

        val expTimeRange = chars.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
        val minExposureTimeNs = expTimeRange?.lower ?: 0L
        val maxExposureTimeNs = expTimeRange?.upper ?: 0L

        val isoRange = chars.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
        val minIso = isoRange?.lower ?: 0
        val maxIso = isoRange?.upper ?: 0

        val (logSource, supports10BitHdr) = probeLogSource(chars, streamMap, raw)

        val selection = CameraSelection(
            cameraId = cameraId,
            characteristics = chars,
            lensFacing = facing,
            sensorOrientationDegrees = chars.get(CameraCharacteristics.SENSOR_ORIENTATION)
                ?: throw CameraPluginException.NoCamera("Camera $cameraId reports no SENSOR_ORIENTATION"),
            raw = raw,
            jpeg = StillStreamSpec(jpegSize, SensorReadout.STANDARD),
            cfaPattern = cfaPatternOf(chars),
            physicalCameras = physicalCameras,
            supportsFocusRegions = maxAfRegions > 0,
            supportsExposureRegions = maxAeRegions > 0,
            supportsAeLock = supportsAeLock,
            supportsAfLock = supportsAfLock,
            supportsManualFocus = supportsManualFocus,
            focusDistanceCalibration = focusCalibration,
            minFocusDistanceDiopters = minFocusDiopters,
            minEv = minEv,
            maxEv = maxEv,
            stepEv = aeCompStep,
            minExposureTimeNs = minExposureTimeNs,
            maxExposureTimeNs = maxExposureTimeNs,
            minIso = minIso,
            maxIso = maxIso,
            supportedLogSource = logSource,
            supports10BitHdrEncode = supports10BitHdr,
        )
        logAgainstPixelArray(selection)
        return selection
    }

    private fun enumeratePhysicalCameras(
        manager: CameraManager,
        logicalId: String,
        logicalChars: CameraCharacteristics,
        facing: LensFacingWire,
        fallbackPixelSize: Size,
    ): List<PhysicalCameraSpecWire> {
        val candidateIds = linkedSetOf<String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            candidateIds.addAll(logicalChars.physicalCameraIds)
        }
        manager.cameraIdList.forEach { id ->
            val idChars = manager.getCameraCharacteristics(id)
            if (idChars.get(CameraCharacteristics.LENS_FACING) == facing.camera2) {
                candidateIds.add(id)
            }
        }
        if (candidateIds.isEmpty()) {
            candidateIds.add(logicalId)
        }
        return candidateIds.mapNotNull { id ->
            try {
                val pChars = manager.getCameraCharacteristics(id)
                buildPhysicalSpec(id, pChars, facing, fallbackPixelSize)
            } catch (err: Exception) {
                Log.w(TAG, "Skipping physical camera $id: ${err.message}")
                null
            }
        }.sortedBy { it.equivalentFocalMm }
    }

    private fun buildPhysicalSpec(
        id: String,
        chars: CameraCharacteristics,
        facing: LensFacingWire,
        fallbackPixelSize: Size,
    ): PhysicalCameraSpecWire {
        val focalMm = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)
            ?.firstOrNull()?.toDouble() ?: DEFAULT_FOCAL_LENGTH_MM
        val physicalSize = chars.get(CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE)
        val sensorW = physicalSize?.width?.toDouble() ?: DEFAULT_SENSOR_WIDTH_MM
        val sensorH = physicalSize?.height?.toDouble() ?: DEFAULT_SENSOR_HEIGHT_MM
        val pixelSize = chars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE) ?: fallbackPixelSize
        val sensorDiag = hypot(sensorW, sensorH)
        val equivFocalMm = if (sensorDiag > 0.0) {
            focalMm * (FULL_FRAME_DIAGONAL_MM / sensorDiag)
        } else {
            DEFAULT_EQUIV_FOCAL_MM
        }
        return PhysicalCameraSpecWire(
            cameraId = id,
            lensFacing = facing,
            focalLengthMm = focalMm,
            sensorWidthMm = sensorW,
            sensorHeightMm = sensorH,
            pixelWidth = pixelSize.width.coerceAtLeast(1),
            pixelHeight = pixelSize.height.coerceAtLeast(1),
            equivalentFocalMm = equivFocalMm,
        )
    }

    /**
     * S7b LogSource probe:
     * 1. API 33+ `DynamicRangeProfiles.HLG10` -> `hlg10`
     * 2. Else `RAW_SENSOR` min frame duration <= 33_333_333 ns (30fps) -> `filmicLogFromRaw`
     * 3. Else `none` (never derive log from 8-bit ISP output).
     */
    private fun probeLogSource(
        chars: CameraCharacteristics,
        streamMap: StreamConfigurationMap,
        raw: StillStreamSpec?,
    ): Pair<LogSourceWire, Boolean> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val dynamicProfiles = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_DYNAMIC_RANGE_PROFILES)
            if (dynamicProfiles != null && dynamicProfiles.supportedProfiles.contains(DynamicRangeProfiles.HLG10)) {
                return LogSourceWire.HLG10 to true
            }
        }
        if (raw != null) {
            val minDurationNs = streamMap.getOutputMinFrameDuration(ImageFormat.RAW_SENSOR, raw.size)
            if (minDurationNs in 1L..MAX_30FPS_FRAME_DURATION_NS) {
                return LogSourceWire.FILMIC_LOG_FROM_RAW to false
            }
        }
        return LogSourceWire.NONE to false
    }

    /**
     * Largest `RAW_SENSOR` size; on API 31+ ultra-high-resolution (quad-Bayer)
     * sensors the unbinned `SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION` map is used
     * when it lists a larger RAW size.
     */
    private fun selectRawStream(
        chars: CameraCharacteristics,
        streamMap: StreamConfigurationMap,
    ): StillStreamSpec? {
        val capabilities = chars.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES) ?: IntArray(0)
        if (!capabilities.contains(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW)) {
            return null
        }
        val standard = largest(streamMap.getOutputSizes(ImageFormat.RAW_SENSOR)) ?: return null
        val unbinned = maximumResolutionRawSize(chars, capabilities)
        return if (unbinned != null && area(unbinned) > area(standard)) {
            StillStreamSpec(unbinned, SensorReadout.MAXIMUM_RESOLUTION)
        } else {
            StillStreamSpec(standard, SensorReadout.STANDARD)
        }
    }

    private fun maximumResolutionRawSize(chars: CameraCharacteristics, capabilities: IntArray): Size? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            return null
        }
        if (!capabilities.contains(
                CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_ULTRA_HIGH_RESOLUTION_SENSOR,
            )
        ) {
            return null
        }
        val maxMap = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION)
            ?: return null
        return largest(maxMap.getOutputSizes(ImageFormat.RAW_SENSOR))
    }

    private fun logAgainstPixelArray(selection: CameraSelection) {
        val raw = selection.raw ?: return
        val key = if (raw.readout == SensorReadout.MAXIMUM_RESOLUTION && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE_MAXIMUM_RESOLUTION
        } else {
            CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE
        }
        val pixelArray = selection.characteristics.get(key)
        Log.i(
            TAG,
            "Camera ${selection.cameraId}: RAW ${raw.size} (${raw.readout.wire}), " +
                "pixel array $pixelArray, JPEG ${selection.jpeg.size}",
        )
    }

    private fun cfaPatternOf(chars: CameraCharacteristics): String {
        val arrangement = chars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT)
        return CfaArrangement.values().firstOrNull { it.camera2 == arrangement }?.name ?: CFA_NONE
    }

    private fun largest(sizes: Array<Size>?): Size? = sizes?.maxByOrNull(::area)

    private fun area(size: Size): Long = size.width.toLong() * size.height.toLong()
}
