package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import io.flutter.plugin.common.MethodCall

/**
 * Platform-channel names, methods, argument keys, result keys and error codes.
 *
 * Must match `flutter_app/lib/src/services/hardware_camera_channel.dart`.
 */
object CameraChannelContract {
    const val METHOD_CHANNEL = "co.dmnk.filmic.camera/hardware_camera"
    const val CONTROL_CHANNEL = "co.dmnk.filmic.camera/control"
    const val ORIENTATION_CHANNEL = "co.dmnk.filmic.camera/orientation"
    const val SHARE_CHANNEL = "co.dmnk.filmic/camera"
    const val METHOD_SHARE_FILES = "shareFiles"
    const val METHOD_SHARE_TEXT = "shareText"
    const val ARG_PATHS = "paths"
    const val ARG_DISPLAY_NAMES = "displayNames"
    const val ARG_SUBJECT = "subject"
    const val ARG_TEXT = "text"
}

/** Method names on [CameraChannelContract.METHOD_CHANNEL] and [CameraChannelContract.CONTROL_CHANNEL]. */
object CameraMethod {
    const val PROBE_CAPABILITIES = "probeCapabilities"
    const val START_LIVE_STREAM = "startLiveStream"
    const val POLL_PREVIEW_FRAME = "pollPreviewFrame"
    const val CAPTURE_STILL_PHOTO = "captureStillPhoto"
    const val STOP_LIVE_STREAM = "stopLiveStream"
    const val SELECT_PHYSICAL_CAMERA = "selectPhysicalCamera"
    const val SET_FOCUS_METERING_POINT = "setFocusMeteringPoint"
    const val SET_EXPOSURE_BIAS = "setExposureBias"
    const val SET_AE_AF_LOCK = "setAeAfLock"
    const val SET_WHITE_BALANCE_LOCK = "setWhiteBalanceLock"
    const val SET_MANUAL_FOCUS = "setManualFocus"
    const val SET_MANUAL_EXPOSURE = "setManualExposure"
    const val SET_AUTO_EXPOSURE_LIMITS = "setAutoExposureLimits"
    const val PREPARE_SHUTTER_HALF_PRESS = "prepareShutterHalfPress"
    const val CANCEL_SHUTTER_HALF_PRESS = "cancelShutterHalfPress"
    const val RELEASE_SHUTTER_FROM_ZSL_RING = "releaseShutterFromZslRing"
    const val SAVE_TO_SYSTEM_LIBRARY = "saveToSystemLibrary"
    const val DELETE_FROM_SYSTEM_LIBRARY = "deleteFromSystemLibrary"
    const val START_VIDEO_RECORDING = "startVideoRecording"
    const val STOP_VIDEO_RECORDING = "stopVideoRecording"
    const val BENCHMARK_VIDEO_MODES = "benchmarkVideoModes"
    const val DEVELOP_LOG_VIDEO_CLIP = "developLogVideoClip"
    const val DEVELOP_VIDEO_CLIP = "developVideoClip"
    const val VIDEO_DEVELOP_PROGRESS = "videoDevelopProgress"
    const val CANCEL_VIDEO_DEVELOP = "cancelVideoDevelop"
    const val EXTRACT_VIDEO_SCRUB_FRAMES = "extractVideoScrubFrames"
    const val EXTRACT_VIDEO_FRAME_AT_MS = "extractVideoFrameAtMs"
    const val INSPECT_VIDEO_CLIP = "inspectVideoClip"
    const val QUERY_GPS_LOCATION = "queryGpsLocation"
    const val REQUEST_LOCATION_PERMISSION = "requestLocationPermission"
    const val START_LOCATION_UPDATES = "startLocationUpdates"
    const val STOP_LOCATION_UPDATES = "stopLocationUpdates"
    const val SET_ZOOM_FACTOR = "setZoomFactor"
    const val CONFIGURE_VIDEO_MODE = "configureVideoMode"
    const val SET_FLASH_CONFIGURATION = "setFlashConfiguration"
    const val SET_HARDWARE_SHUTTER_ENABLED = "setHardwareShutterEnabled"
    const val SET_QR_SCANNER_ENABLED = "setQrScannerEnabled"
    const val OPEN_APP_SETTINGS = "openAppSettings"
    const val ON_HARDWARE_SHUTTER_EVENT = "onHardwareShutterEvent"
    const val ON_THERMAL_PRESSURE_CHANGED = "onThermalPressureChanged"
    const val ON_PREVIEW_TEXTURE_CHANGED = "onPreviewTextureChanged"
}

/** Argument keys sent by Dart. */
object CameraArg {
    const val LENS_FACING = "lensFacing"
    const val WIDTH = "width"
    const val HEIGHT = "height"
    const val CAPTURE_MODE = "captureMode"
    const val ISO = "iso"
    const val SHUTTER_SPEED_S = "shutterSpeedS"
    const val TIFF_ORIENTATION = "tiffOrientation"
    const val CAMERA_ID = "cameraId"
    const val NORM_X = "normX"
    const val NORM_Y = "normY"
    const val SENSOR_LEFT = "sensorLeft"
    const val SENSOR_TOP = "sensorTop"
    const val SENSOR_RIGHT = "sensorRight"
    const val SENSOR_BOTTOM = "sensorBottom"
    const val EV_STOPS = "evStops"
    const val LOCKED = "locked"
    const val FOCUS_DIOPTERS_OR_NORM = "focusDioptersOrNorm"
    const val EXPOSURE_TIME_NS = "exposureTimeNs"
    const val JPEG_PATH = "jpegPath"
    const val DNG_PATH = "dngPath"
    const val VIDEO_PATH = "videoPath"
    const val BASENAME = "basename"
    const val RELATIVE_PATH = "relativePath"
    const val FPS = "fps"
    const val ORIENTATION_DEGREES = "orientationDegrees"
    const val RECORD_10_BIT_LOG = "record10BitLog"
    const val LOG_SOURCE = "logSource"
    const val RECIPE_JSON = "recipeJson"
    const val ENABLE_AUDIO = "enableAudio"
    const val SOURCE_CLIP_PATH = "sourceClipPath"
    const val OUTPUT_CLIP_PATH = "outputClipPath"
    const val DEVELOP_JOB_ID = "developJobId"
    const val STOCK_ID = "stockId"
    const val CONTINUOUS_TRACKING = "continuousTracking"
    const val ZOOM_FACTOR = "zoomFactor"
    const val PREFER_MAX_RESOLUTION = "preferMaxResolution"
    const val PREFER_FULL_RATE = "preferFullRate"
    /** Persistent folder for a recorded clip (originals are kept for grading in post). */
    const val OUTPUT_DIRECTORY = "outputDirectory"
    const val ENFORCE_BOUNDED_EXPOSURE = "enforceBoundedExposure"
    const val MIN_EXPOSURE_TIME_NS = "minExposureTimeNs"
    const val MAX_EXPOSURE_TIME_NS = "maxExposureTimeNs"
    const val MIN_ISO = "minIso"
    const val MAX_ISO = "maxIso"
    const val SLOWEST_SHUTTER_SECONDS = "slowestShutterSeconds"
    const val FASTEST_SHUTTER_SECONDS = "fastestShutterSeconds"
    const val ENFORCE_RECIPROCAL_SHUTTER = "enforceReciprocalShutter"
    const val RECIPROCAL_SAFETY_FACTOR = "reciprocalSafetyFactor"
    const val EFFECTIVE_FOCAL_LENGTH_MM = "effectiveFocalLengthMm"
    const val FLASH_MODE = "flashMode"
    const val AF_ASSIST_LIGHT = "afAssistLight"
    const val AF_ASSIST_TORCH_FRACTION = "afAssistTorchFraction"
    const val ENABLED = "enabled"
    const val SHUTTER_ACTION = "shutterAction"
    const val URIS = "uris"
    const val REPLACE_JPEG_URI = "replaceJpegUri"
    const val REPLACE_PHOTO_URI = "replacePhotoUri"
    const val CAPTURED_AT_EPOCH_MS = "capturedAtEpochMs"
    const val VIDEO_STABILIZATION_MODE = "videoStabilizationMode"
    const val LOCK_180_SHUTTER_ANGLE = "lock180ShutterAngle"
    const val AUDIO_INPUT_MODE = "audioInputMode"
    const val GPS_LATITUDE = "gpsLatitude"
    const val GPS_LONGITUDE = "gpsLongitude"
    const val GPS_ALTITUDE = "gpsAltitude"
    const val FRAME_COUNT = "frameCount"
    const val MAX_EDGE = "maxEdge"
    const val TIME_MS = "timeMs"
    const val EXACT_FRAME = "exactFrame"
}

/** Keys of maps returned to Dart. */
object CameraKey {
    const val HAS_CAMERA_HARDWARE = "hasCameraHardware"
    const val SUPPORTS_RAW_SENSOR = "supportsRawSensor"
    const val CAMERA_ID = "cameraId"
    const val DEVICE_MAKE = "deviceMake"
    const val DEVICE_MODEL = "deviceModel"
    const val CFA_PATTERN = "cfaPattern"
    const val SENSOR_WIDTH = "sensorWidth"
    const val SENSOR_HEIGHT = "sensorHeight"
    const val MAX_SENSOR_WIDTH = "maxSensorWidth"
    const val MAX_SENSOR_HEIGHT = "maxSensorHeight"
    const val LENS_FACING = "lensFacing"
    const val SENSOR_ORIENTATION_DEGREES = "sensorOrientationDegrees"
    const val DISPLAY_ROTATION_DEGREES = "displayRotationDegrees"
    const val RAW_RESOLUTION_MODE = "rawResolutionMode"
    const val FALLBACK_REASON = "fallbackReason"
    const val PHYSICAL_CAMERAS = "physicalCameras"
    const val FOCAL_LENGTH_MM = "focalLengthMm"
    const val SENSOR_WIDTH_MM = "sensorWidthMm"
    const val SENSOR_HEIGHT_MM = "sensorHeightMm"
    const val PIXEL_WIDTH = "pixelWidth"
    const val PIXEL_HEIGHT = "pixelHeight"
    const val EQUIVALENT_FOCAL_MM = "equivalentFocalMm"
    const val HAS_CALIBRATED_FOCAL_LENGTH = "hasCalibratedFocalLength"
    const val APERTURE_F_NUMBER = "apertureFNumber"
    const val SUPPORTS_FOCUS_REGIONS = "supportsFocusRegions"
    const val SUPPORTS_EXPOSURE_REGIONS = "supportsExposureRegions"
    const val SUPPORTS_AE_LOCK = "supportsAeLock"
    const val SUPPORTS_AF_LOCK = "supportsAfLock"
    const val SUPPORTS_MANUAL_FOCUS = "supportsManualFocus"
    const val SUPPORTS_FACE_DETECTION = "supportsFaceDetection"
    const val FOCUS_DISTANCE_CALIBRATION = "focusDistanceCalibration"
    const val MIN_FOCUS_DISTANCE_DIOPTERS = "minFocusDistanceDiopters"
    const val EXPOSURE_COMPENSATION_RANGE_STOPS = "exposureCompensationRangeStops"
    const val MIN_EV = "minEv"
    const val MAX_EV = "maxEv"
    const val STEP_EV = "stepEv"
    const val EXPOSURE_TIME_RANGE_NS = "exposureTimeRangeNs"
    const val MIN_NS = "minNs"
    const val MAX_NS = "maxNs"
    const val ISO_RANGE = "isoRange"
    const val MIN_ISO = "minIso"
    const val MAX_ISO = "maxIso"
    const val SUPPORTED_LOG_SOURCE = "supportedLogSource"
    const val SUPPORTS_10_BIT_HDR_ENCODE = "supports10BitHdrEncode"
    const val SUPPORTS_FLASH = "supportsFlash"
    const val SUPPORTS_TORCH = "supportsTorch"
    const val SUPPORTS_VARIABLE_TORCH_STRENGTH = "supportsVariableTorchStrength"
    const val SUPPORTS_CAMERA_FLIP = "supportsCameraFlip"
    const val SUPPORTS_CAMERA_SWITCH_WHILE_RECORDING = "supportsCameraSwitchWhileRecording"
    const val SUPPORTS_STILL_CAPTURE_WHILE_RECORDING = "supportsStillCaptureWhileRecording"
    const val MAX_VIDEO_FPS = "maxVideoFps"
    const val SUPPORTS_OPTICAL_STABILIZATION = "supportsOpticalStabilization"
    const val SUPPORTS_VIDEO_STABILIZATION = "supportsVideoStabilization"
    const val STARTED = "started"
    const val AUDIO_PERMISSION_DENIED = "audioPermissionDenied"
    const val PREVIEW_TEXTURE_ID = "previewTextureId"
    const val PREVIEW_TEXTURE_WIDTH = "previewTextureWidth"
    const val PREVIEW_TEXTURE_HEIGHT = "previewTextureHeight"
    const val PREVIEW_RENDER_MODE = "previewRenderMode"
    const val TIER = "tier"
    const val WIDTH = "width"
    const val HEIGHT = "height"
    const val NEGATIVES = "negatives"
    const val PATH = "path"
    const val KIND = "kind"
    const val EXPOSURE_LATENCY_MS = "exposureLatencyMs"
    const val RGB_BYTES = "rgbBytes"
    const val CROP_FACTOR = "cropFactor"
    const val DETECTED_FACES = "detectedFaces"
    const val CENTER_X_NORM = "centerXNorm"
    const val CENTER_Y_NORM = "centerYNorm"
    const val WIDTH_NORM = "widthNorm"
    const val HEIGHT_NORM = "heightNorm"
    const val CONFIDENCE = "confidence"
    const val GRAVITY_X = "x"
    const val GRAVITY_Y = "y"
    const val GRAVITY_Z = "z"
    const val GRAVITY_SOURCE = "source"
    const val SAVED = "saved"
    const val SAVED_JPEG_URI = "savedJpegUri"
    const val SAVED_DNG_URI = "savedDngUri"
    const val SAVED_VIDEO_URI = "savedVideoUri"
    const val VIDEO_FILE_PATH = "videoFilePath"
    const val XMP_SIDECAR_PATH = "xmpSidecarPath"
    const val POSTER_BMP_BYTES = "posterBmpBytes"
    const val FPS = "fps"
    const val DURATION_MS = "durationMs"
    const val DROPPED_FRAMES = "droppedFrames"
    const val ORIENTATION_DEGREES = "orientationDegrees"
    const val IS_10_BIT_LOG = "is10BitLog"
    const val LOG_SOURCE = "logSource"
    const val MP4_COLR_BOX_BYTES = "mp4ColrBoxBytes"
    const val IS_SUSTAINABLE = "isSustainable"
    const val MEASURED_FRAME_MS = "measuredFrameMs"
    const val LATITUDE = "latitude"
    const val LONGITUDE = "longitude"
    const val ALTITUDE = "altitude"
    const val TIMESTAMP_UTC_S = "timestampUtcS"
    const val STATUS = "status"
    const val DEVELOP_PROGRESS = "developProgress"
    const val DEVELOPED_FRAMES = "developedFrames"
    const val DEVELOP_ELAPSED_MS = "developElapsedMs"
    const val AF_STATE = "afState"
    const val AF_SCENE_CHANGED = "afSceneChanged"
    const val SUPPORTS_VARIABLE_APERTURE = "supportsVariableAperture"
    const val ACTIVE_PHYSICAL_CAMERA_ID = "activePhysicalCameraId"
    const val AUDIO_RMS_LINEAR = "audioRmsLinear"
    const val AUDIO_PEAK_LINEAR = "audioPeakLinear"
    const val DELETED_COUNT = "deletedCount"
    const val SCRUB_FRAME_BMPS = "scrubFrameBmps"
    const val FRAME_BMP_BYTES = "frameBmpBytes"
    const val FRAME_COUNT = "frameCount"
    const val THERMAL_STATE = "thermalState"
    const val SYSTEM_PRESSURE_LEVEL = "systemPressureLevel"
    const val SYSTEM_PRESSURE_FACTORS = "systemPressureFactors"
    const val VALID = "valid"
    const val QR_DETECTION_JSON = "qrDetectionJson"
}

/** Strongly-typed wire values for [CameraMethod.ON_THERMAL_PRESSURE_CHANGED] (matches `ThermalPressureLevel`). */
enum class ThermalPressureWire(val wire: String) {
    NOMINAL("nominal"),
    FAIR("fair"),
    SERIOUS("serious"),
    CRITICAL("critical");

    val shouldThrottlePreview: Boolean
        get() = this == SERIOUS || this == CRITICAL

    companion object {
        const val FACTOR_SYSTEM_TEMPERATURE = "systemTemperature"
    }
}

enum class AfStateWire(val wire: String) {
    INACTIVE("inactive"),
    PASSIVE_SCAN("passiveScan"),
    PASSIVE_FOCUSED("passiveFocused"),
    ACTIVE_SCAN("activeScan"),
    FOCUSED_LOCKED("focusedLocked"),
    NOT_FOCUSED_LOCKED("notFocusedLocked"),
    PASSIVE_UNFOCUSED("passiveUnfocused");

    companion object {
        fun fromCamera2(state: Int?): AfStateWire = when (state) {
            CameraMetadata.CONTROL_AF_STATE_PASSIVE_SCAN -> PASSIVE_SCAN
            CameraMetadata.CONTROL_AF_STATE_PASSIVE_FOCUSED -> PASSIVE_FOCUSED
            CameraMetadata.CONTROL_AF_STATE_ACTIVE_SCAN -> ACTIVE_SCAN
            CameraMetadata.CONTROL_AF_STATE_FOCUSED_LOCKED -> FOCUSED_LOCKED
            CameraMetadata.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED -> NOT_FOCUSED_LOCKED
            CameraMetadata.CONTROL_AF_STATE_PASSIVE_UNFOCUSED -> PASSIVE_UNFOCUSED
            else -> INACTIVE
        }
    }
}

/** Error codes returned through `MethodChannel.Result.error` / `EventSink.error`. */
object CameraErrorCode {
    const val INVALID_ARGUMENT = "INVALID_ARGUMENT"
    const val PERMISSION_REQUIRED = "CAMERA_PERMISSION_REQUIRED"
    const val NO_CAMERA = "NO_CAMERA"
    const val CAMERA_OPEN_FAILED = "CAMERA_OPEN_FAILED"
    const val SESSION_CONFIGURE_FAILED = "SESSION_CONFIGURE_FAILED"
    const val CAMERA_NOT_ACTIVE = "CAMERA_NOT_ACTIVE"
    const val CAPTURE_FAILED = "CAPTURE_FAILED"
    const val CAPTURE_TIMEOUT = "CAPTURE_TIMEOUT"
    const val CACHE_WRITE_FAILED = "CACHE_WRITE_FAILED"
    const val MEDIA_STORE_WRITE_FAILED = "MEDIA_STORE_WRITE_FAILED"
    const val INSUFFICIENT_STORAGE = "INSUFFICIENT_STORAGE"
    const val GRAVITY_SENSOR_UNAVAILABLE = "GRAVITY_SENSOR_UNAVAILABLE"
}

object CameraGpsStatus {
    const val DENIED = "denied"
    const val UNAVAILABLE = "unavailable"
    const val LOCKED = "locked"
}

/** Validated finite WGS-84 coordinates attached to recorded video containers. */
data class VideoGpsLocation(
    val latitudeDeg: Double,
    val longitudeDeg: Double,
    val altitudeM: Double? = null,
) {
    companion object {
        const val MIN_LATITUDE_DEG = -90.0
        const val MAX_LATITUDE_DEG = 90.0
        const val MIN_LONGITUDE_DEG = -180.0
        const val MAX_LONGITUDE_DEG = 180.0

        fun fromCoordinatesOrNull(
            latitudeDeg: Double?,
            longitudeDeg: Double?,
            altitudeM: Double? = null,
        ): VideoGpsLocation? {
            val lat = latitudeDeg ?: return null
            val lon = longitudeDeg ?: return null
            if (!lat.isFinite() || !lon.isFinite()) return null
            if (lat < MIN_LATITUDE_DEG || lat > MAX_LATITUDE_DEG) return null
            if (lon < MIN_LONGITUDE_DEG || lon > MAX_LONGITUDE_DEG) return null
            return VideoGpsLocation(lat, lon, altitudeM?.takeIf { it.isFinite() })
        }

        fun fromCallOrNull(call: MethodCall): VideoGpsLocation? = fromCoordinatesOrNull(
            latitudeDeg = call.argument<Number>(CameraArg.GPS_LATITUDE)?.toDouble(),
            longitudeDeg = call.argument<Number>(CameraArg.GPS_LONGITUDE)?.toDouble(),
            altitudeM = call.argument<Number>(CameraArg.GPS_ALTITUDE)?.toDouble(),
        )
    }
}

const val RAW_RESOLUTION_NONE = "none"

enum class SensorReadout(val wire: String) {
    STANDARD("standard"),
    MAXIMUM_RESOLUTION("maximumResolution"),
}

enum class LensFacingWire(val wire: String, val camera2: Int) {
    BACK("back", CameraCharacteristics.LENS_FACING_BACK),
    FRONT("front", CameraCharacteristics.LENS_FACING_FRONT),
    EXTERNAL("external", CameraCharacteristics.LENS_FACING_EXTERNAL);

    companion object {
        fun fromWire(wire: String): LensFacingWire =
            entries.firstOrNull { it.wire == wire }
                ?: throw CameraPluginException.InvalidArgument("Unknown lens facing '$wire'")

        fun fromCamera2(facing: Int?): LensFacingWire = when (facing) {
            CameraCharacteristics.LENS_FACING_FRONT -> FRONT
            CameraCharacteristics.LENS_FACING_EXTERNAL -> EXTERNAL
            else -> BACK
        }
    }
}

enum class FocusCalibrationWire(val wire: String) {
    UNCALIBRATED("uncalibrated"),
    APPROXIMATE("approximate"),
    CALIBRATED("calibrated");

    companion object {
        fun fromCamera2(calibration: Int?): FocusCalibrationWire = when (calibration) {
            CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_CALIBRATED -> CALIBRATED
            CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_APPROXIMATE -> APPROXIMATE
            else -> UNCALIBRATED
        }
    }
}

enum class LogSourceWire(val wire: String) {
    NONE("none"),
    HLG10("hlg10"),
    FILMIC_LOG_FROM_RAW("filmicLogFromRaw"),
}

enum class CfaArrangement(val camera2: Int, val isBayerMosaic: Boolean) {
    RGGB(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB, isBayerMosaic = true),
    GRBG(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GRBG, isBayerMosaic = true),
    GBRG(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GBRG, isBayerMosaic = true),
    BGGR(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_BGGR, isBayerMosaic = true),
    RGB(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGB, isBayerMosaic = false),
    MONO(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_MONO, isBayerMosaic = false),
    NIR(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_NIR, isBayerMosaic = false);

    companion object {
        fun fromCamera2(arrangement: Int?): CfaArrangement? =
            entries.firstOrNull { it.camera2 == arrangement }

        fun isBayerMosaic(arrangement: Int?): Boolean =
            fromCamera2(arrangement)?.isBayerMosaic == true
    }
}

enum class CaptureModeWire(
    val wire: String,
    val wantsRaw: Boolean,
    val isBurst: Boolean,
    val evStops: List<Double>,
) {
    SINGLE_RAW_DNG("singleRawDng", wantsRaw = true, isBurst = false, evStops = listOf(0.0)),
    SINGLE_FILM_JPEG("singleFilmJpeg", wantsRaw = false, isBurst = false, evStops = listOf(0.0)),
    BURST_STACK_4X("burstStack4x", wantsRaw = true, isBurst = true, evStops = listOf(0.0, 0.0, 0.0, 0.0)),
    BRACKET_HDR_3X("bracketHdr3x", wantsRaw = true, isBurst = true, evStops = listOf(-1.5, 0.0, 1.5)),
    MULTI_EXPOSURE_2X("multiExposure2x", wantsRaw = true, isBurst = false, evStops = listOf(0.0)),
    PHOTO("photo", wantsRaw = true, isBurst = false, evStops = listOf(0.0)),
    VIDEO("video", wantsRaw = false, isBurst = false, evStops = listOf(0.0));

    companion object {
        fun fromWire(wire: String): CaptureModeWire =
            entries.firstOrNull { it.wire == wire }
                ?: throw CameraPluginException.InvalidArgument("Unknown capture mode '$wire'")
    }
}

enum class TiffOrientation(val code: Int, val exifValue: Int) {
    NORMAL(1, 1),
    MIRROR_HORIZONTAL(2, 2),
    ROTATE_180(3, 3),
    MIRROR_VERTICAL(4, 4),
    TRANSPOSE(5, 5),
    ROTATE_90(6, 6),
    TRANSVERSE(7, 7),
    ROTATE_270(8, 8);

    companion object {
        private const val FULL_CIRCLE_DEGREES = 360
        private const val ROTATE_90_DEGREES = 90
        private const val ROTATE_180_DEGREES = 180
        private const val ROTATE_270_DEGREES = 270

        fun fromCode(code: Int): TiffOrientation =
            entries.firstOrNull { it.code == code } ?: NORMAL

        fun fromClockwiseDegrees(degrees: Int): TiffOrientation =
            when (Math.floorMod(degrees, FULL_CIRCLE_DEGREES)) {
                ROTATE_90_DEGREES -> ROTATE_90
                ROTATE_180_DEGREES -> ROTATE_180
                ROTATE_270_DEGREES -> ROTATE_270
                else -> NORMAL
            }
    }
}

enum class CaptureTier(val wire: String) {
    RAW16_DNG("hardwareRaw16Dng"),
    RAW_BURST("hardwareBayerBurst16"),
    JPEG("hardwareJpegFallback"),
}

enum class NegativeKind(val wire: String, val extension: String) {
    DNG("dng", ".dng"),
    JPEG("jpeg", ".jpg"),
}

enum class GravitySource(val wire: String) {
    GRAVITY("gravity"),
    ACCELEROMETER("accelerometer"),
}

enum class HardwareShutterActionWire(val wire: String) {
    TRIGGER_SHUTTER("triggerShutter"),
    HALF_PRESS_FOCUS("halfPressFocus"),
}

data class HardwareKeyDecision(
    val consumed: Boolean,
    val dispatchAction: HardwareShutterActionWire? = null,
)

data class PhysicalCameraSpecWire(
    val cameraId: String,
    val lensFacing: LensFacingWire,
    val focalLengthMm: Double,
    val sensorWidthMm: Double,
    val sensorHeightMm: Double,
    val pixelWidth: Int,
    val pixelHeight: Int,
    val equivalentFocalMm: Double,
    /** Maximum aperture (`LENS_INFO_AVAILABLE_APERTURES`), or `null` when unreported. */
    val apertureFNumber: Double? = null,
    /** Closest focus distance in diopters (`LENS_INFO_MINIMUM_FOCUS_DISTANCE`, `0.0` when fixed-focus). */
    val minFocusDistanceDiopters: Double? = null,
    /**
     * `true` iff both `LENS_INFO_AVAILABLE_FOCAL_LENGTHS` and `SENSOR_INFO_PHYSICAL_SIZE` were
     * genuinely reported by the hardware camera (not fabricated on an external/virtual webcam).
     */
    val hasCalibratedFocalLength: Boolean = true,
) {
    fun toChannelMap(): Map<String, Any?> = mapOf(
        CameraKey.CAMERA_ID to cameraId,
        CameraKey.LENS_FACING to lensFacing.wire,
        CameraKey.FOCAL_LENGTH_MM to focalLengthMm,
        CameraKey.SENSOR_WIDTH_MM to sensorWidthMm,
        CameraKey.SENSOR_HEIGHT_MM to sensorHeightMm,
        CameraKey.PIXEL_WIDTH to pixelWidth,
        CameraKey.PIXEL_HEIGHT to pixelHeight,
        CameraKey.EQUIVALENT_FOCAL_MM to equivalentFocalMm,
        CameraKey.HAS_CALIBRATED_FOCAL_LENGTH to hasCalibratedFocalLength,
        CameraKey.APERTURE_F_NUMBER to apertureFNumber,
        CameraKey.MIN_FOCUS_DISTANCE_DIOPTERS to minFocusDistanceDiopters,
    )
}

sealed class CameraPluginException(
    val code: String,
    override val message: String,
    override val cause: Throwable? = null,
) : RuntimeException(message, cause) {
    class InvalidArgument(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.INVALID_ARGUMENT, message, cause)
    class PermissionRequired(message: String = "Camera permission is required", cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.PERMISSION_REQUIRED, message, cause)
    class NoCamera(message: String = "No suitable camera found", cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.NO_CAMERA, message, cause)
    class OpenFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CAMERA_OPEN_FAILED, message, cause)
    class SessionConfigureFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.SESSION_CONFIGURE_FAILED, message, cause)
    class NotActive(message: String = "No active camera session", cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CAMERA_NOT_ACTIVE, message, cause)
    class CaptureFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CAPTURE_FAILED, message, cause)
    class Timeout(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CAPTURE_TIMEOUT, message, cause)
    class CacheWriteFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CACHE_WRITE_FAILED, message, cause)
    class MediaStoreWriteFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.MEDIA_STORE_WRITE_FAILED, message, cause)
    class InsufficientStorage(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.INSUFFICIENT_STORAGE, message, cause)
}

/** Typed required argument; missing or mistyped values are [CameraPluginException.InvalidArgument]. */
internal inline fun <reified T> MethodCall.requireArg(key: String): T {
    val value: Any? = argument(key)
    return value as? T
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be ${T::class.java.simpleName}, got $value")
}

internal inline fun <T> MethodCall.requireNumberArg(
    key: String,
    typeName: String,
    convert: (Number) -> T,
): T {
    val value: Any? = argument(key)
    return (value as? Number)?.let(convert)
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be $typeName, got $value")
}

internal fun MethodCall.requireIntArg(key: String): Int =
    requireNumberArg(key, "Int", Number::toInt)

internal fun MethodCall.requireLongArg(key: String): Long =
    requireNumberArg(key, "Long", Number::toLong)

internal fun MethodCall.requireDoubleArg(key: String): Double =
    requireNumberArg(key, "Double", Number::toDouble)
