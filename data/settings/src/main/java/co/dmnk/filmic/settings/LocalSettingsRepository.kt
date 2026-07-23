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
package co.dmnk.filmic.settings

import androidx.datastore.core.DataStore
import co.dmnk.filmic.core.common.DefaultCaptureModeOverride
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.DynamicRange.Companion.toProto
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.ImageOutputFormat.Companion.toProto
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LensFacing.Companion.toProto
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.LowLightBoostPriority.Companion.fromProto
import co.dmnk.filmic.model.LowLightBoostPriority.Companion.toProto
import co.dmnk.filmic.model.NONE_EFFECT_ID
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.model.VideoQuality.Companion.toProto
import co.dmnk.filmic.model.proto.AspectRatio as AspectRatioProto
import co.dmnk.filmic.model.proto.ConcurrentCameraMode as ConcurrentCameraModeProto
import co.dmnk.filmic.model.proto.DarkMode as DarkModeProto
import co.dmnk.filmic.model.proto.FlashMode as FlashModeProto
import co.dmnk.filmic.model.proto.StabilizationMode as StabilizationModeProto
import co.dmnk.filmic.model.proto.StreamConfig as StreamConfigProto
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.FilmPreset
import javax.inject.Inject
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/**
 * Implementation of [SettingsRepository] with locally stored settings.
 */
class LocalSettingsRepository @Inject constructor(
    private val jcaSettings: DataStore<JcaSettings>,
    @DefaultCaptureModeOverride private val defaultCaptureModeOverride: CaptureMode
) :
    SettingsRepository {

    override val defaultCameraAppSettings = jcaSettings.data
        .map {
            CameraAppSettings(
                cameraLensFacing = LensFacing.fromProto(it.defaultLensFacing),
                darkMode = when (it.darkModeStatus) {
                    DarkModeProto.DARK_MODE_DARK -> DarkMode.DARK
                    DarkModeProto.DARK_MODE_LIGHT -> DarkMode.LIGHT
                    DarkModeProto.DARK_MODE_SYSTEM -> DarkMode.SYSTEM
                    else -> DarkMode.SYSTEM
                },
                flashMode = when (it.flashModeStatus) {
                    FlashModeProto.FLASH_MODE_AUTO -> FlashMode.AUTO
                    FlashModeProto.FLASH_MODE_ON -> FlashMode.ON
                    FlashModeProto.FLASH_MODE_OFF -> FlashMode.OFF
                    FlashModeProto.FLASH_MODE_LOW_LIGHT_BOOST -> FlashMode.LOW_LIGHT_BOOST
                    else -> FlashMode.OFF
                },
                aspectRatio = AspectRatio.fromProto(it.aspectRatioStatus),
                stabilizationMode = StabilizationMode.fromProto(it.stabilizationMode),
                targetFrameRate = it.targetFrameRate,
                streamConfig = when (it.streamConfigStatus) {
                    StreamConfigProto.STREAM_CONFIG_SINGLE_STREAM -> StreamConfig.SINGLE_STREAM
                    StreamConfigProto.STREAM_CONFIG_MULTI_STREAM -> StreamConfig.MULTI_STREAM
                    else -> StreamConfig.MULTI_STREAM
                },
                lowLightBoostPriority = fromProto(it.lowLightBoostPriority),
                dynamicRange = DynamicRange.fromProto(it.dynamicRangeStatus),
                imageFormat = ImageOutputFormat.fromProto(it.imageFormatStatus),
                maxVideoDurationMillis = it.maxVideoDurationMillis,
                videoQuality = VideoQuality.fromProto(it.videoQuality),
                audioEnabled = it.audioEnabledStatus,
                dynamicColor = it.dynamicColorStatus,
                captureMode = defaultCaptureModeOverride,
                filmPresets = it.filmPresetsList.map { protoPreset ->
                    FilmPreset(
                        name = protoPreset.name,
                        temperature = protoPreset.temperature,
                        tint = protoPreset.tint,
                        shadowLift = protoPreset.shadowLift,
                        highlightRolloff = protoPreset.highlightRolloff,
                        clarity = protoPreset.clarity,
                        grain = protoPreset.grain,
                        vignetteAmount = protoPreset.vignetteAmount,
                        hdrIntensity = protoPreset.hdrIntensity,
                        curvesMidpoint = protoPreset.curvesMidpoint,
                        lightLeakIntensity = protoPreset.lightLeakIntensity,
                        halationAmount = protoPreset.halationAmount,
                        saturation = protoPreset.saturation,
                        contrast = protoPreset.contrast,
                        filmStock = protoPreset.filmStock,
                        description = protoPreset.description
                    )
                },
                showHistogram = it.showHistogram,
                showLevel = it.showLevel,
                zebraStripesEnabled = it.zebraStripesEnabled,
                peakingSensitivity = it.peakingSensitivity,
                peakingColor = it.peakingColor,
                gridLinesEnabled = it.gridLinesEnabled,
                zslEnabled = it.zslEnabled,
                hiResEnabled = it.hiResEnabled,
                burstCount = it.burstCount,
                selectedCameraEffect = it.selectedCameraEffect
                    .takeIf(String::isNotEmpty)
                    ?.let(::CameraEffectId)
                    ?: NONE_EFFECT_ID,
                concurrentCameraMode = when (it.concurrentCameraModeStatus) {
                    ConcurrentCameraModeProto.CONCURRENT_CAMERA_MODE_OFF ->
                        ConcurrentCameraMode.OFF

                    ConcurrentCameraModeProto.CONCURRENT_CAMERA_MODE_DUAL ->
                        ConcurrentCameraMode.DUAL

                    else -> ConcurrentCameraMode.OFF
                }
            )
        }

    override suspend fun getCurrentDefaultCameraAppSettings(): CameraAppSettings =
        defaultCameraAppSettings.first()

    override suspend fun updateDefaultLensFacing(lensFacing: LensFacing) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setDefaultLensFacing(lensFacing.toProto())
                .build()
        }
    }

    override suspend fun updateDarkModeStatus(darkMode: DarkMode) {
        val newStatus = when (darkMode) {
            DarkMode.DARK -> DarkModeProto.DARK_MODE_DARK
            DarkMode.LIGHT -> DarkModeProto.DARK_MODE_LIGHT
            DarkMode.SYSTEM -> DarkModeProto.DARK_MODE_SYSTEM
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setDarkModeStatus(newStatus)
                .build()
        }
    }

    override suspend fun updateDynamicColorStatus(isDynamicColorEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setDynamicColorStatus(isDynamicColorEnabled)
                .build()
        }
    }

    override suspend fun updateFlashModeStatus(flashMode: FlashMode) {
        val newStatus = when (flashMode) {
            FlashMode.AUTO -> FlashModeProto.FLASH_MODE_AUTO
            FlashMode.ON -> FlashModeProto.FLASH_MODE_ON
            FlashMode.OFF -> FlashModeProto.FLASH_MODE_OFF
            FlashMode.LOW_LIGHT_BOOST -> FlashModeProto.FLASH_MODE_LOW_LIGHT_BOOST
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setFlashModeStatus(newStatus)
                .build()
        }
    }

    override suspend fun updateTargetFrameRate(targetFrameRate: Int) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setTargetFrameRate(targetFrameRate)
                .build()
        }
    }

    override suspend fun updateAspectRatio(aspectRatio: AspectRatio) {
        val newStatus = when (aspectRatio) {
            AspectRatio.NINE_SIXTEEN -> AspectRatioProto.ASPECT_RATIO_NINE_SIXTEEN
            AspectRatio.THREE_FOUR -> AspectRatioProto.ASPECT_RATIO_THREE_FOUR
            AspectRatio.ONE_ONE -> AspectRatioProto.ASPECT_RATIO_ONE_ONE
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setAspectRatioStatus(newStatus)
                .build()
        }
    }

    override suspend fun updateStreamConfig(streamConfig: StreamConfig) {
        val newStatus = when (streamConfig) {
            StreamConfig.MULTI_STREAM -> StreamConfigProto.STREAM_CONFIG_MULTI_STREAM
            StreamConfig.SINGLE_STREAM -> StreamConfigProto.STREAM_CONFIG_SINGLE_STREAM
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setStreamConfigStatus(newStatus)
                .build()
        }
    }

    override suspend fun updateStabilizationMode(stabilizationMode: StabilizationMode) {
        val newStatus = when (stabilizationMode) {
            StabilizationMode.OFF -> StabilizationModeProto.STABILIZATION_MODE_OFF
            StabilizationMode.AUTO -> StabilizationModeProto.STABILIZATION_MODE_AUTO
            StabilizationMode.ON -> StabilizationModeProto.STABILIZATION_MODE_ON
            StabilizationMode.HIGH_QUALITY -> StabilizationModeProto.STABILIZATION_MODE_HIGH_QUALITY
            StabilizationMode.OPTICAL -> StabilizationModeProto.STABILIZATION_MODE_OPTICAL
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setStabilizationMode(newStatus)
                .build()
        }
    }

    override suspend fun updateDynamicRange(dynamicRange: DynamicRange) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setDynamicRangeStatus(dynamicRange.toProto())
                .build()
        }
    }

    override suspend fun updateImageFormat(imageFormat: ImageOutputFormat) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setImageFormatStatus(imageFormat.toProto())
                .build()
        }
    }

    override suspend fun updateMaxVideoDuration(durationMillis: Long) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setMaxVideoDurationMillis(durationMillis)
                .build()
        }
    }

    override suspend fun updateVideoQuality(videoQuality: VideoQuality) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setVideoQuality(videoQuality.toProto())
                .build()
        }
    }

    override suspend fun updateLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setLowLightBoostPriority(lowLightBoostPriority.toProto())
                .build()
        }
    }

    override suspend fun updateAudioEnabled(isAudioEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setAudioEnabledStatus(isAudioEnabled)
                .build()
        }
    }

    override suspend fun saveFilmPreset(preset: FilmPreset) {
        jcaSettings.updateData { currentSettings ->
            val protoPreset = co.dmnk.filmic.settings.FilmPresetProto.newBuilder()
                .setName(preset.name)
                .setTemperature(preset.temperature)
                .setTint(preset.tint)
                .setShadowLift(preset.shadowLift)
                .setHighlightRolloff(preset.highlightRolloff)
                .setClarity(preset.clarity)
                .setGrain(preset.grain)
                .setVignetteAmount(preset.vignetteAmount)
                .setHdrIntensity(preset.hdrIntensity)
                .setCurvesMidpoint(preset.curvesMidpoint)
                .setLightLeakIntensity(preset.lightLeakIntensity)
                .setHalationAmount(preset.halationAmount)
                .setSaturation(preset.saturation)
                .setContrast(preset.contrast)
                .setFilmStock(preset.filmStock)
                .setDescription(preset.description)
                .build()
            currentSettings.toBuilder()
                .addFilmPresets(protoPreset)
                .build()
        }
    }

    override suspend fun updateShowHistogram(showHistogram: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setShowHistogram(showHistogram)
                .build()
        }
    }

    override suspend fun updateShowLevel(showLevel: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setShowLevel(showLevel)
                .build()
        }
    }

    override suspend fun updateZebraStripesEnabled(zebraStripesEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setZebraStripesEnabled(zebraStripesEnabled)
                .build()
        }
    }

    override suspend fun updatePeakingSensitivity(peakingSensitivity: Float) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setPeakingSensitivity(peakingSensitivity)
                .build()
        }
    }

    override suspend fun updatePeakingColor(peakingColor: Int) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setPeakingColor(peakingColor)
                .build()
        }
    }

    override suspend fun updateGridLinesEnabled(gridLinesEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setGridLinesEnabled(gridLinesEnabled)
                .build()
        }
    }

    override suspend fun updateZslEnabled(zslEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setZslEnabled(zslEnabled)
                .build()
        }
    }

    override suspend fun updateHiResEnabled(hiResEnabled: Boolean) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setHiResEnabled(hiResEnabled)
                .build()
        }
    }

    override suspend fun updateBurstCount(burstCount: Int) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setBurstCount(burstCount)
                .build()
        }
    }

    override suspend fun updateConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        val newStatus = when (concurrentCameraMode) {
            ConcurrentCameraMode.OFF -> ConcurrentCameraModeProto.CONCURRENT_CAMERA_MODE_OFF
            ConcurrentCameraMode.DUAL -> ConcurrentCameraModeProto.CONCURRENT_CAMERA_MODE_DUAL
        }
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setConcurrentCameraModeStatus(newStatus)
                .build()
        }
    }

    override suspend fun updateSelectedCameraEffect(selectedCameraEffect: CameraEffectId) {
        jcaSettings.updateData { currentSettings ->
            currentSettings.toBuilder()
                .setSelectedCameraEffect(selectedCameraEffect.value)
                .build()
        }
    }
}
