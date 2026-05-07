/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
package co.dmnk.filmic.core.camera

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.ColorSpaceTransform
import android.os.Build
import android.util.Log
import android.hardware.camera2.params.RggbChannelVector
import androidx.camera.camera2.interop.Camera2CameraControl
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.CaptureRequestOptions
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.Illuminant
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.settings.model.CameraConstraints

private const val TAG = "Camera2OptionsBuilder"

@ExperimentalCamera2Interop
@androidx.annotation.RequiresApi(Build.VERSION_CODES.P)
internal suspend fun updateCamera2RequestOptions(
    ctx: CameraSessionContext,
    camera: Camera,
    cameraConstraints: CameraConstraints?,
    prevTransientSettings: TransientSessionSettings?,
    newTransientSettings: TransientSessionSettings,
    sessionSettings: PerpetualSessionSettings.SingleCamera?,
    optionsBuilder: CaptureRequestOptions.Builder
) {
    var needsUpdate = false

    // Disable post-processing to keep raw data pure
    optionsBuilder.setCaptureRequestOption(
        CaptureRequest.NOISE_REDUCTION_MODE,
        CaptureRequest.NOISE_REDUCTION_MODE_OFF
    )
    optionsBuilder.setCaptureRequestOption(CaptureRequest.EDGE_MODE, CaptureRequest.EDGE_MODE_OFF)
    optionsBuilder.setCaptureRequestOption(
        CaptureRequest.TONEMAP_MODE,
        CaptureRequest.TONEMAP_MODE_FAST
    )
    optionsBuilder.setCaptureRequestOption(
        CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE,
        CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE_OFF
    )
    optionsBuilder.setCaptureRequestOption(
        CaptureRequest.DISTORTION_CORRECTION_MODE,
        CaptureRequest.DISTORTION_CORRECTION_MODE_OFF
    )
    needsUpdate = true

    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM &&
        prevTransientSettings?.flashMode != newTransientSettings.flashMode
    ) {
        when (newTransientSettings.flashMode) {
            FlashMode.LOW_LIGHT_BOOST -> {
                if (cameraConstraints?.supportedIlluminants?.contains(
                        Illuminant.LOW_LIGHT_BOOST_AE_MODE
                    ) == true
                ) {
                    Log.d(
                        TAG,
                        "Setting LLB with " +
                            "CONTROL_AE_MODE_ON_LOW_LIGHT_BOOST_BRIGHTNESS_PRIORITY"
                    )
                    val captureRequestOptions = CaptureRequestOptions.Builder()
                        .setCaptureRequestOption(
                            CaptureRequest.CONTROL_AE_MODE,
                            CameraMetadata.CONTROL_AE_MODE_ON_LOW_LIGHT_BOOST_BRIGHTNESS_PRIORITY
                        )
                        .build()

                    Camera2CameraControl.from(camera.cameraControl)
                        .addCaptureRequestOptions(captureRequestOptions)
                }
            }

            else -> {
                optionsBuilder.clearCaptureRequestOption(CaptureRequest.CONTROL_AE_MODE)
            }
        }
        needsUpdate = true
    }

    val newTestPattern = newTransientSettings.testPattern
    if (prevTransientSettings?.testPattern != newTestPattern) {
        val (mode: Int?, data: IntArray?) = when (newTestPattern) {
            TestPattern.Off -> Pair(null, null)
            TestPattern.ColorBars -> Pair(CameraMetadata.SENSOR_TEST_PATTERN_MODE_COLOR_BARS, null)
            TestPattern.ColorBarsFadeToGray -> Pair(
                CameraMetadata.SENSOR_TEST_PATTERN_MODE_COLOR_BARS_FADE_TO_GRAY,
                null
            )

            TestPattern.PN9 -> Pair(CameraMetadata.SENSOR_TEST_PATTERN_MODE_PN9, null)
            TestPattern.Custom1 -> Pair(CameraMetadata.SENSOR_TEST_PATTERN_MODE_CUSTOM1, null)
            is TestPattern.SolidColor -> {
                Pair(
                    CameraMetadata.SENSOR_TEST_PATTERN_MODE_SOLID_COLOR,
                    intArrayOf(
                        newTestPattern.red.toInt(),
                        newTestPattern.greenEven.toInt(),
                        newTestPattern.greenOdd.toInt(),
                        newTestPattern.blue.toInt()
                    )
                )
            }
        }
        if (mode != null) {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.SENSOR_TEST_PATTERN_MODE,
                mode
            )
        } else {
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.SENSOR_TEST_PATTERN_MODE)
        }

        if (data != null) {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.SENSOR_TEST_PATTERN_DATA,
                data
            )
        } else {
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.SENSOR_TEST_PATTERN_DATA)
        }
        needsUpdate = true
    }

    if (newTransientSettings.manualFocusDistance != prevTransientSettings?.manualFocusDistance) {
        val focusDistance = newTransientSettings.manualFocusDistance
        if (focusDistance != null) {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AF_MODE,
                CameraMetadata.CONTROL_AF_MODE_OFF
            )
            // scale 0-100 to 10.0f-0.0f
            // 0 is macro (e.g. 10.0f), 100 is infinity (0.0f)
            val focusDistanceFloat = (100f - focusDistance) / 10f
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.LENS_FOCUS_DISTANCE,
                focusDistanceFloat
            )
        } else {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AF_MODE,
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE
            )
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.LENS_FOCUS_DISTANCE)
        }
        needsUpdate = true
    }

    val prevRecipe = prevTransientSettings?.filmRecipe
    val newRecipe = newTransientSettings.filmRecipe
    if (prevRecipe != newRecipe) {
        if (!newRecipe.smartExposure) {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AE_MODE,
                CaptureRequest.CONTROL_AE_MODE_OFF
            )
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.SENSOR_EXPOSURE_TIME,
                newRecipe.exposureTimeNs.toLong()
            )
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.SENSOR_SENSITIVITY,
                newRecipe.iso.toInt()
            )
        } else {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AE_MODE,
                CaptureRequest.CONTROL_AE_MODE_ON
            )
            val evSteps = Math.round(newRecipe.exposureCompensation * 3f).toInt()
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION,
                evSteps
            )
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.SENSOR_EXPOSURE_TIME)
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.SENSOR_SENSITIVITY)
        }

        if (!newRecipe.smartAwb) {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AWB_MODE,
                CaptureRequest.CONTROL_AWB_MODE_OFF
            )
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.COLOR_CORRECTION_MODE,
                CaptureRequest.COLOR_CORRECTION_MODE_TRANSFORM_MATRIX
            )
            // Professional mapping for temp/tint to ColorSpaceTransform and gains
            val temp = newRecipe.temperature

            val camera2Info = Camera2CameraInfo.from(camera.cameraInfo)

            val illuminant1 = camera2Info.getCameraCharacteristic(
                android.hardware.camera2.CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT1
            ) ?: 21 // Default to D65
            val illuminant2 = camera2Info.getCameraCharacteristic(
                android.hardware.camera2.CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT2
            ) ?: 17 // Default to Standard A

            val forward1 = camera2Info.getCameraCharacteristic(
                android.hardware.camera2.CameraCharacteristics.SENSOR_FORWARD_MATRIX1
            ) as? ColorSpaceTransform
            val forward2 = camera2Info.getCameraCharacteristic(
                android.hardware.camera2.CameraCharacteristics.SENSOR_FORWARD_MATRIX2
            ) as? ColorSpaceTransform

            if (forward1 != null && forward2 != null) {
                val t1 = ColorTemperatureUtil.illuminantToKelvin(illuminant1.toInt())
                val t2 = ColorTemperatureUtil.illuminantToKelvin(illuminant2.toInt())

                // Forward matrix maps white-balanced sensor to CIE XYZ
                val interpForward = ColorTemperatureUtil.interpolateMatrices(
                    forward1,
                    forward2,
                    t1,
                    t2,
                    temp
                )
                optionsBuilder.setCaptureRequestOption(
                    CaptureRequest.COLOR_CORRECTION_TRANSFORM,
                    interpForward
                )

                // Calculate white balance gains based on target chromaticity
                val xy = ColorTemperatureUtil.kelvinToXy(temp)
                val xyz = ColorTemperatureUtil.xyToXyz(xy.first, xy.second)

                // Use the forward matrix to find the sensor gains for this white point
                // Note: Forward matrix is ReferenceSensor -> XYZ.
                // We want to find sensor gains such that sensor (1,1,1) maps to the target XYZ.
                // This is a simplified gain calculation that works well for manual Kelvin control.
                val gains = ColorTemperatureUtil.calculateGains(xyz, interpForward)
                val normalizedGains = ColorTemperatureUtil.normalizeGains(gains)

                optionsBuilder.setCaptureRequestOption(
                    CaptureRequest.COLOR_CORRECTION_GAINS,
                    RggbChannelVector(
                        normalizedGains[0],
                        normalizedGains[1],
                        normalizedGains[1],
                        normalizedGains[2]
                    )
                )
            } else {
                // Fallback for devices with limited metadata (very rare for manual-capable devices)
                val r = (temp / 5000f).coerceIn(0.5f, 2.0f)
                val b = (5000f / temp).coerceIn(0.5f, 2.0f)
                optionsBuilder.setCaptureRequestOption(
                    CaptureRequest.COLOR_CORRECTION_GAINS,
                    RggbChannelVector(r, 1.0f, 1.0f, b)
                )
            }
        } else {
            optionsBuilder.setCaptureRequestOption(
                CaptureRequest.CONTROL_AWB_MODE,
                CaptureRequest.CONTROL_AWB_MODE_AUTO
            )
            optionsBuilder.clearCaptureRequestOption(CaptureRequest.COLOR_CORRECTION_TRANSFORM)
        }
        needsUpdate = true
    }

    if (needsUpdate) {
        Camera2CameraControl.from(camera.cameraControl)
            .setCaptureRequestOptions(optionsBuilder.build())
    }
}
