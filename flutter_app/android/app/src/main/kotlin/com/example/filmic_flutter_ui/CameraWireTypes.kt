package com.example.filmic_flutter_ui

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.media.ExifInterface

/** Typed plugin failures; each maps to one [CameraErrorCode] on the channel. */
sealed class CameraPluginException(
    val code: String,
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause) {
    class InvalidArgument(message: String) :
        CameraPluginException(CameraErrorCode.INVALID_ARGUMENT, message)

    class PermissionRequired :
        CameraPluginException(CameraErrorCode.PERMISSION_REQUIRED, "CAMERA permission not granted")

    class NoCamera(message: String) : CameraPluginException(CameraErrorCode.NO_CAMERA, message)

    class OpenFailed(message: String) :
        CameraPluginException(CameraErrorCode.CAMERA_OPEN_FAILED, message)

    class SessionConfigureFailed(message: String) :
        CameraPluginException(CameraErrorCode.SESSION_CONFIGURE_FAILED, message)

    class NotActive : CameraPluginException(
        CameraErrorCode.CAMERA_NOT_ACTIVE,
        "No live camera session; call startLiveStream first",
    )

    class CaptureFailed(message: String, cause: Throwable? = null) :
        CameraPluginException(CameraErrorCode.CAPTURE_FAILED, message, cause)

    class Timeout(message: String) : CameraPluginException(CameraErrorCode.CAPTURE_TIMEOUT, message)

    class CacheWriteFailed(message: String, cause: Throwable?) :
        CameraPluginException(CameraErrorCode.CACHE_WRITE_FAILED, message, cause)
}

/** Camera direction on the channel (`CameraLensFacing` in Dart). */
enum class LensFacingWire(val wire: String, val camera2: Int) {
    BACK("back", CameraCharacteristics.LENS_FACING_BACK),
    FRONT("front", CameraCharacteristics.LENS_FACING_FRONT),
    EXTERNAL("external", CameraCharacteristics.LENS_FACING_EXTERNAL),
    ;

    companion object {
        fun fromWire(wire: String): LensFacingWire = values().firstOrNull { it.wire == wire }
            ?: throw CameraPluginException.InvalidArgument("Unknown lens facing '$wire'")

        fun fromCamera2(facing: Int?): LensFacingWire = values().firstOrNull { it.camera2 == facing }
            ?: throw CameraPluginException.NoCamera("Camera reports unknown LENS_FACING $facing")
    }
}

/** Shutter modes sent by Dart (`CaptureMode.name`). */
enum class CaptureModeWire(val wire: String, val wantsRaw: Boolean, val evStops: List<Double>) {
    SINGLE_RAW_DNG("singleRawDng", true, listOf(0.0)),
    SINGLE_FILM_JPEG("singleFilmJpeg", false, listOf(0.0)),
    BURST_STACK_4X("burstStack4x", true, List(BURST_FRAME_COUNT) { 0.0 }),
    BRACKET_HDR_3X("bracketHdr3x", true, listOf(-HDR_BRACKET_EV, 0.0, HDR_BRACKET_EV)),
    ;

    val isBurst: Boolean get() = evStops.size > 1

    companion object {
        fun fromWire(wire: String): CaptureModeWire = values().firstOrNull { it.wire == wire }
            ?: throw CameraPluginException.InvalidArgument("Unknown capture mode '$wire'")
    }
}

private const val BURST_FRAME_COUNT = 4
private const val HDR_BRACKET_EV = 1.5

/**
 * TIFF/EXIF `Orientation` tag computed in Rust; the plugin only forwards it to
 * [android.hardware.camera2.DngCreator.setOrientation].
 */
enum class TiffOrientation(val exifValue: Int) {
    NORMAL(ExifInterface.ORIENTATION_NORMAL),
    MIRROR_HORIZONTAL(ExifInterface.ORIENTATION_FLIP_HORIZONTAL),
    ROTATE_180(ExifInterface.ORIENTATION_ROTATE_180),
    MIRROR_VERTICAL(ExifInterface.ORIENTATION_FLIP_VERTICAL),
    TRANSPOSE(ExifInterface.ORIENTATION_TRANSPOSE),
    ROTATE_90(ExifInterface.ORIENTATION_ROTATE_90),
    TRANSVERSE(ExifInterface.ORIENTATION_TRANSVERSE),
    ROTATE_270(ExifInterface.ORIENTATION_ROTATE_270),
    ;

    companion object {
        fun fromCode(code: Int): TiffOrientation = values().firstOrNull { it.exifValue == code }
            ?: throw CameraPluginException.InvalidArgument("TIFF orientation must be 1..8, got $code")
    }
}

/** Negative container written into the capture cache. */
enum class NegativeKind(val wire: String, val extension: String) {
    DNG("dng", ".dng"),
    JPEG("jpeg", ".jpg"),
}

/** Capture tier reported to Dart (`HardwareCameraCaptureTier.wire`). */
enum class CaptureTier(val wire: String) {
    RAW16_DNG("hardwareRaw16Dng"),
    RAW_BURST("hardwareBayerBurst16"),
    JPEG("hardwareJpegFallback"),
}

/** Sensor readout used for a still stream (`RawResolutionMode` in Dart). */
enum class SensorReadout(val wire: String) {
    STANDARD("standard"),
    MAXIMUM_RESOLUTION("maximumResolution"),
}

/** `RawResolutionMode.none` on the channel: the camera has no RAW stream. */
const val RAW_RESOLUTION_NONE = "none"

/** Lens focus distance calibration quality (`FocusScaleCalibration` in Dart). */
enum class FocusCalibrationWire(val wire: String, val camera2: Int) {
    UNCALIBRATED("uncalibrated", CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_UNCALIBRATED),
    APPROXIMATE("approximate", CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_APPROXIMATE),
    CALIBRATED("calibrated", CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_CALIBRATED),
    ;

    companion object {
        fun fromCamera2(value: Int?): FocusCalibrationWire =
            values().firstOrNull { it.camera2 == value } ?: UNCALIBRATED
    }
}

/** 10-bit / RAW log source capability (`HardwareLogSource` in Dart, `S7b`). */
enum class LogSourceWire(val wire: String) {
    NONE("none"),
    APPLE_LOG("appleLog"),
    HLG10("hlg10"),
    FILMIC_LOG_FROM_RAW("filmicLogFromRaw"),
}

/** Physical camera specification (`PhysicalCameraSpec` in Dart, `S3`). */
data class PhysicalCameraSpecWire(
    val cameraId: String,
    val lensFacing: LensFacingWire,
    val focalLengthMm: Double,
    val sensorWidthMm: Double,
    val sensorHeightMm: Double,
    val pixelWidth: Int,
    val pixelHeight: Int,
    val equivalentFocalMm: Double,
) {
    fun toChannelMap(): Map<String, Any> = mapOf(
        CameraKey.CAMERA_ID to cameraId,
        CameraKey.LENS_FACING to lensFacing.wire,
        CameraKey.FOCAL_LENGTH_MM to focalLengthMm,
        CameraKey.SENSOR_WIDTH_MM to sensorWidthMm,
        CameraKey.SENSOR_HEIGHT_MM to sensorHeightMm,
        CameraKey.PIXEL_WIDTH to pixelWidth,
        CameraKey.PIXEL_HEIGHT to pixelHeight,
        CameraKey.EQUIVALENT_FOCAL_MM to equivalentFocalMm,
    )
}

/** Sensor behind a gravity event (`GravitySource` in Dart). */
enum class GravitySource(val wire: String) {
    GRAVITY("gravity"),
    ACCELEROMETER("accelerometer"),
}

/** Bayer layout from `SENSOR_INFO_COLOR_FILTER_ARRANGEMENT`; the name is the channel string. */
enum class CfaArrangement(val camera2: Int) {
    RGGB(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB),
    GRBG(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GRBG),
    GBRG(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GBRG),
    BGGR(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_BGGR),
    RGB(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGB),
}
