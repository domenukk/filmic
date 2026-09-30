package com.example.filmic_flutter_ui

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.os.Build
import kotlin.math.pow

/** Shared capture-request settings for preview and still requests. */
object StillRequests {
    private const val NANOS_PER_SECOND = 1_000_000_000.0
    private const val EV_BASE = 2.0

    /** Turns off ISP processing that would alter sensor data (NR, sharpening, CA, distortion). */
    fun applyRawPurity(builder: CaptureRequest.Builder) {
        builder.set(CaptureRequest.NOISE_REDUCTION_MODE, CaptureRequest.NOISE_REDUCTION_MODE_OFF)
        builder.set(CaptureRequest.EDGE_MODE, CaptureRequest.EDGE_MODE_OFF)
        builder.set(
            CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE,
            CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE_OFF,
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            builder.set(
                CaptureRequest.DISTORTION_CORRECTION_MODE,
                CaptureRequest.DISTORTION_CORRECTION_MODE_OFF,
            )
        }
    }

    /**
     * Manual ISO / shutter (shifted by [evStop] stops), clamped to the device's
     * `SENSOR_INFO_SENSITIVITY_RANGE` / `SENSOR_INFO_EXPOSURE_TIME_RANGE`.
     * Cameras without manual-sensor ranges keep auto exposure.
     */
    fun applyExposure(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics,
        request: StillRequest,
        evStop: Double,
    ) {
        val isoRange = chars.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE) ?: return
        val exposureRange = chars.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE) ?: return
        val exposureNs = (request.shutterSpeedS * EV_BASE.pow(evStop) * NANOS_PER_SECOND).toLong()
        builder.set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_OFF)
        builder.set(CaptureRequest.SENSOR_SENSITIVITY, request.iso.coerceIn(isoRange.lower, isoRange.upper))
        builder.set(
            CaptureRequest.SENSOR_EXPOSURE_TIME,
            exposureNs.coerceIn(exposureRange.lower, exposureRange.upper),
        )
    }

    /** Requests the unbinned readout for streams configured with it (API 31+). */
    fun applyReadout(builder: CaptureRequest.Builder, readout: SensorReadout) {
        if (readout == SensorReadout.MAXIMUM_RESOLUTION && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.set(CaptureRequest.SENSOR_PIXEL_MODE, CameraMetadata.SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION)
        }
    }
}

/** One shutter release as requested by Dart. */
data class StillRequest(
    val mode: CaptureModeWire,
    val iso: Int,
    val shutterSpeedS: Double,
    val orientation: TiffOrientation,
)
