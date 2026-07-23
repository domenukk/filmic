/*
 * Copyright (C) 2023 The Android Open Source Project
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

import android.util.Log
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraZoomRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensToZoom
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.model.ZoomStrategy
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraSystemConstraints

private const val TAG = "CameraAppSettingsConstraints"

/**
 * Applies an appropriate Capture Mode for given settings, if necessary.
 *
 * Should be applied whenever
 * [tryApplyImageFormatConstraints],
 * [tryApplyDynamicRangeConstraints],
 * or [tryApplyConcurrentCameraModeConstraints] would be called.
 *
 * @param systemConstraints the current system constraints.
 * @param defaultCaptureMode if multiple capture modes are supported by the device, this capture
 * mode will be applied. If left null, it will not change the current capture mode.
 */
internal fun CameraAppSettings.tryApplyCaptureModeConstraints(
    systemConstraints: CameraSystemConstraints,
    defaultCaptureMode: CaptureMode? = null
): CameraAppSettings {
    Log.d(TAG, "applying capture mode constraints")
    return systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        val newCaptureMode =
            // concurrent currently only supports VIDEO_ONLY
            if (concurrentCameraMode == ConcurrentCameraMode.DUAL) {
                CaptureMode.VIDEO_ONLY
            }

            // if hdr is enabled...
            else if (imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR ||
                dynamicRange == DynamicRange.HLG10
            ) {
                // if both hdr video and image capture are supported, default to VIDEO_ONLY
                if (constraints.supportedDynamicRanges.contains(DynamicRange.HLG10) &&
                    constraints.supportedImageFormatsMap[
                        streamConfig == StreamConfig.SINGLE_STREAM
                    ]
                        ?.contains(ImageOutputFormat.JPEG_ULTRA_HDR) == true
                ) {
                    if (captureMode == CaptureMode.STANDARD) {
                        CaptureMode.VIDEO_ONLY
                    } else {
                        return this
                    }
                }
                // return appropriate capture mode if only one is supported
                else if (imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR) {
                    CaptureMode.IMAGE_ONLY
                } else {
                    CaptureMode.VIDEO_ONLY
                }
            } else {
                defaultCaptureMode ?: return this
            }

        Log.d(TAG, "new capture mode $newCaptureMode")
        this@tryApplyCaptureModeConstraints.copy(
            captureMode = newCaptureMode
        )
    } ?: this
}

internal fun CameraAppSettings.tryApplyNewZoomRatio(
    systemConstraints: CameraSystemConstraints,
    newZoomState: CameraZoomRatio
): CameraAppSettings {
    val lensFacing = when (newZoomState.changeType.lensToZoom) {
        LensToZoom.PRIMARY -> cameraLensFacing

        LensToZoom.SECONDARY -> {
            cameraLensFacing.flip()
        }
    }
    // no-op if lens doesn't exist
    if (systemConstraints.perLensConstraints[lensFacing] == null) {
        return this
    }

    return systemConstraints.perLensConstraints[lensFacing]?.let { constraints ->
        val newZoomRatio = constraints.supportedZoomRange?.let { zoomRatioRange ->
            when (val change = newZoomState.changeType) {
                is ZoomStrategy.Absolute -> change.value
                is ZoomStrategy.Scale -> (
                    this.defaultZoomRatios
                        [lensFacing]
                        ?: 1.0f
                    ) *
                    change.value

                is ZoomStrategy.Increment -> {
                    (this.defaultZoomRatios[lensFacing] ?: 1.0f) + change.value
                }
            }.coerceIn(zoomRatioRange.lower, zoomRatioRange.upper)
        } ?: 1f
        this@tryApplyNewZoomRatio
            .copy(
                defaultZoomRatios = this.defaultZoomRatios.toMutableMap().apply {
                    put(lensFacing, newZoomRatio)
                }
            )
    } ?: this
}

internal fun CameraAppSettings.tryApplyDynamicRangeConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints.supportedDynamicRanges) {
            val newDynamicRange = if (contains(dynamicRange) &&
                flashMode != FlashMode.LOW_LIGHT_BOOST
            ) {
                dynamicRange
            } else {
                DynamicRange.SDR
            }

            this@tryApplyDynamicRangeConstraints.copy(
                dynamicRange = newDynamicRange
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyAspectRatioForExternalCapture(
    captureMode: CaptureMode
): CameraAppSettings = when (captureMode) {
    CaptureMode.STANDARD -> this
    CaptureMode.IMAGE_ONLY ->
        this.copy(aspectRatio = AspectRatio.THREE_FOUR)

    CaptureMode.VIDEO_ONLY ->
        this.copy(aspectRatio = AspectRatio.NINE_SIXTEEN)
}

internal fun CameraAppSettings.tryApplyImageFormatConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints.supportedImageFormatsMap[streamConfig == StreamConfig.SINGLE_STREAM]) {
            val newImageFormat = if (this != null && contains(imageFormat)) {
                imageFormat
            } else {
                ImageOutputFormat.JPEG
            }

            this@tryApplyImageFormatConstraints.copy(
                imageFormat = newImageFormat
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyFrameRateConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints.supportedFixedFrameRates) {
            val newTargetFrameRate = if (contains(targetFrameRate)) {
                targetFrameRate
            } else {
                TARGET_FPS_AUTO
            }

            this@tryApplyFrameRateConstraints.copy(
                targetFrameRate = newTargetFrameRate
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyStabilizationConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints) {
            val newStabilizationMode = if (stabilizationMode != StabilizationMode.AUTO &&
                stabilizationMode in constraints.supportedStabilizationModes &&
                targetFrameRate !in stabilizationMode.unsupportedFpsSet
            ) {
                stabilizationMode
            } else {
                StabilizationMode.AUTO
            }

            this@tryApplyStabilizationConstraints.copy(
                stabilizationMode = newStabilizationMode
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyConcurrentCameraModeConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    when (concurrentCameraMode) {
        ConcurrentCameraMode.OFF -> this
        else ->
            if (systemConstraints.concurrentCamerasSupported &&
                dynamicRange == DynamicRange.SDR &&
                streamConfig == StreamConfig.MULTI_STREAM &&
                flashMode != FlashMode.LOW_LIGHT_BOOST
            ) {
                copy(
                    targetFrameRate = TARGET_FPS_AUTO
                )
            } else {
                copy(concurrentCameraMode = ConcurrentCameraMode.OFF)
            }
    }

internal fun CameraAppSettings.tryApplyVideoQualityConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints.supportedVideoQualitiesMap) {
            val newVideoQuality = get(dynamicRange).let {
                if (it == null) {
                    VideoQuality.UNSPECIFIED
                } else if (it.contains(videoQuality)) {
                    videoQuality
                } else {
                    VideoQuality.UNSPECIFIED
                }
            }

            this@tryApplyVideoQualityConstraints.copy(
                videoQuality = newVideoQuality
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyFlashModeConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        with(constraints.supportedFlashModes) {
            val newFlashMode = if (contains(flashMode)) {
                flashMode
            } else {
                FlashMode.OFF
            }

            this@tryApplyFlashModeConstraints.copy(
                flashMode = newFlashMode
            )
        }
    } ?: this

internal fun CameraAppSettings.tryApplyTestPatternConstraints(
    systemConstraints: CameraSystemConstraints
): CameraAppSettings =
    systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
        if (debugSettings.testPattern in constraints.supportedTestPatterns) {
            this
        } else {
            copy(debugSettings = debugSettings.copy(testPattern = TestPattern.Off))
        }
    } ?: this
