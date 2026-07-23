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
package co.dmnk.filmic.settings.model

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.ExternalCaptureMode.Companion.toCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.NONE_EFFECT_ID
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.UNLIMITED_VIDEO_DURATION
import co.dmnk.filmic.model.VideoQuality

/**
 * Data layer representation for settings.
 */
data class CameraAppSettings(
    val captureMode: CaptureMode = CaptureMode.STANDARD,
    val cameraLensFacing: LensFacing = LensFacing.BACK,
    val darkMode: DarkMode = DarkMode.DARK,
    val flashMode: FlashMode = FlashMode.OFF,
    val selectedCameraEffect: CameraEffectId = NONE_EFFECT_ID,
    val streamConfig: StreamConfig = StreamConfig.MULTI_STREAM,
    val aspectRatio: AspectRatio = AspectRatio.NINE_SIXTEEN,
    val stabilizationMode: StabilizationMode = StabilizationMode.AUTO,
    val dynamicRange: DynamicRange = DynamicRange.SDR,
    val videoQuality: VideoQuality = VideoQuality.UNSPECIFIED,
    val defaultZoomRatios: Map<LensFacing, Float> = mapOf(),
    val targetFrameRate: Int = TARGET_FPS_AUTO,
    val imageFormat: ImageOutputFormat = ImageOutputFormat.JPEG,
    val audioEnabled: Boolean = true,
    val deviceRotation: DeviceRotation = DeviceRotation.Natural,
    val concurrentCameraMode: ConcurrentCameraMode = ConcurrentCameraMode.OFF,
    val maxVideoDurationMillis: Long = UNLIMITED_VIDEO_DURATION,
    val lowLightBoostPriority: LowLightBoostPriority = LowLightBoostPriority.PRIORITIZE_AE_MODE,
    val debugSettings: DebugSettings = DebugSettings(),
    val filmPresets: List<FilmPreset> = emptyList(),
    val currentFilmPreset: FilmPreset? = null,
    val dynamicColor: Boolean = true,
    val showHistogram: Boolean = false,
    val showLevel: Boolean = false,
    val manualFocusDistance: Float? = null,
    val zebraStripesEnabled: Boolean = false,
    val peakingSensitivity: Float = 0f,
    val peakingColor: Int = 0,
    val gridLinesEnabled: Boolean = false,
    val zslEnabled: Boolean = false,
    val hiResEnabled: Boolean = false,
    val burstCount: Int = 1
)

fun CameraSystemConstraints.forCurrentLens(
    cameraAppSettings: CameraAppSettings
): CameraConstraints? = perLensConstraints[cameraAppSettings.cameraLensFacing]

/**
 * updates the capture mode based on the preview mode
 */
fun CameraAppSettings.applyExternalCaptureMode(
    externalCaptureMode: ExternalCaptureMode
): CameraAppSettings {
    val requiredCaptureModeOverride = externalCaptureMode.toCaptureMode()
    return if (requiredCaptureModeOverride == null ||
        requiredCaptureModeOverride == this.captureMode
    ) {
        this
    } else {
        this.copy(captureMode = requiredCaptureModeOverride)
    }
}

val DEFAULT_CAMERA_APP_SETTINGS = CameraAppSettings()
