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
package co.dmnk.filmic.settings.testing

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.SettingsRepository
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.DEFAULT_CAMERA_APP_SETTINGS
import co.dmnk.filmic.settings.model.FilmPreset
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow

object FakeSettingsRepository : SettingsRepository {
    private var currentCameraSettings: CameraAppSettings = DEFAULT_CAMERA_APP_SETTINGS

    override val defaultCameraAppSettings: Flow<CameraAppSettings> =
        flow { emit(currentCameraSettings) }

    override suspend fun getCurrentDefaultCameraAppSettings() = defaultCameraAppSettings.first()

    override suspend fun updateDefaultLensFacing(lensFacing: LensFacing) {
        currentCameraSettings = currentCameraSettings.copy(cameraLensFacing = lensFacing)
    }

    override suspend fun updateDarkModeStatus(darkMode: DarkMode) {
        currentCameraSettings = currentCameraSettings.copy(darkMode = darkMode)
    }

    override suspend fun updateDynamicColorStatus(isDynamicColorEnabled: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(dynamicColor = isDynamicColorEnabled)
    }

    override suspend fun updateFlashModeStatus(flashMode: FlashMode) {
        currentCameraSettings = currentCameraSettings.copy(flashMode = flashMode)
    }

    override suspend fun updateStreamConfig(streamConfig: StreamConfig) {
        currentCameraSettings =
            currentCameraSettings.copy(streamConfig = streamConfig)
    }

    override suspend fun updateLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority) {
        currentCameraSettings =
            currentCameraSettings.copy(lowLightBoostPriority = lowLightBoostPriority)
    }

    override suspend fun updateStabilizationMode(stabilizationMode: StabilizationMode) {
        currentCameraSettings =
            currentCameraSettings.copy(stabilizationMode = stabilizationMode)
    }

    override suspend fun updateDynamicRange(dynamicRange: DynamicRange) {
        currentCameraSettings =
            currentCameraSettings.copy(dynamicRange = dynamicRange)
    }

    override suspend fun updateAspectRatio(aspectRatio: AspectRatio) {
        val current = currentCameraSettings
        currentCameraSettings = co.dmnk.filmic.settings.model.CameraAppSettings(
            captureMode = current.captureMode,
            cameraLensFacing = current.cameraLensFacing,
            darkMode = current.darkMode,
            flashMode = current.flashMode,
            streamConfig = current.streamConfig,
            aspectRatio = aspectRatio,
            stabilizationMode = current.stabilizationMode,
            dynamicRange = current.dynamicRange,
            videoQuality = current.videoQuality,
            defaultZoomRatios = current.defaultZoomRatios,
            targetFrameRate = current.targetFrameRate,
            imageFormat = current.imageFormat,
            audioEnabled = current.audioEnabled,
            deviceRotation = current.deviceRotation,
            concurrentCameraMode = current.concurrentCameraMode,
            maxVideoDurationMillis = current.maxVideoDurationMillis,
            lowLightBoostPriority = current.lowLightBoostPriority,
            debugSettings = current.debugSettings,
            filmPresets = current.filmPresets,
            currentFilmPreset = current.currentFilmPreset,
            dynamicColor = current.dynamicColor,
            showHistogram = current.showHistogram,
            showLevel = current.showLevel,
            manualFocusDistance = current.manualFocusDistance,
            zebraStripesEnabled = current.zebraStripesEnabled,
            peakingSensitivity = current.peakingSensitivity,
            peakingColor = current.peakingColor,
            gridLinesEnabled = current.gridLinesEnabled,
            zslEnabled = current.zslEnabled,
            hiResEnabled = current.hiResEnabled,
            burstCount = current.burstCount
        )
    }

    override suspend fun updateTargetFrameRate(targetFrameRate: Int) {
        currentCameraSettings =
            currentCameraSettings.copy(targetFrameRate = targetFrameRate)
    }

    override suspend fun updateImageFormat(imageFormat: ImageOutputFormat) {
        currentCameraSettings = currentCameraSettings.copy(imageFormat = imageFormat)
    }

    override suspend fun updateMaxVideoDuration(durationMillis: Long) {
        currentCameraSettings = currentCameraSettings.copy(maxVideoDurationMillis = durationMillis)
    }

    override suspend fun updateVideoQuality(videoQuality: VideoQuality) {
        currentCameraSettings = currentCameraSettings.copy(videoQuality = videoQuality)
    }

    override suspend fun updateAudioEnabled(isAudioEnabled: Boolean) {
        currentCameraSettings =
            currentCameraSettings.copy(audioEnabled = isAudioEnabled)
    }

    override suspend fun saveFilmPreset(preset: co.dmnk.filmic.settings.model.FilmPreset) {
        currentCameraSettings = currentCameraSettings.copy(
            filmPresets = currentCameraSettings.filmPresets + preset
        )
    }

    override suspend fun updateShowHistogram(showHistogram: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(showHistogram = showHistogram)
    }

    override suspend fun updateShowLevel(showLevel: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(showLevel = showLevel)
    }

    override suspend fun updateZebraStripesEnabled(zebraStripesEnabled: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(
            zebraStripesEnabled = zebraStripesEnabled
        )
    }

    override suspend fun updatePeakingSensitivity(peakingSensitivity: Float) {
        currentCameraSettings = currentCameraSettings.copy(peakingSensitivity = peakingSensitivity)
    }

    override suspend fun updatePeakingColor(peakingColor: Int) {
        currentCameraSettings = currentCameraSettings.copy(peakingColor = peakingColor)
    }

    override suspend fun updateGridLinesEnabled(gridLinesEnabled: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(gridLinesEnabled = gridLinesEnabled)
    }

    override suspend fun updateZslEnabled(zslEnabled: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(zslEnabled = zslEnabled)
    }

    override suspend fun updateHiResEnabled(hiResEnabled: Boolean) {
        currentCameraSettings = currentCameraSettings.copy(hiResEnabled = hiResEnabled)
    }

    override suspend fun updateBurstCount(burstCount: Int) {
        currentCameraSettings = currentCameraSettings.copy(burstCount = burstCount)
    }

    override suspend fun updateConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        currentCameraSettings =
            currentCameraSettings.copy(concurrentCameraMode = concurrentCameraMode)
    }

    override suspend fun updateSelectedCameraEffect(selectedCameraEffect: CameraEffectId) {
        currentCameraSettings =
            currentCameraSettings.copy(selectedCameraEffect = selectedCameraEffect)
    }
}
