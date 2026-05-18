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
package co.dmnk.filmic.settings.testing

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.FilmPreset
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FakeSettingsRepositoryTest {

    @Test
    fun canUpdateAndGetSettings() = runTest {
        val repository = FakeSettingsRepository

        repository.updateDefaultLensFacing(LensFacing.FRONT)
        assertThat(repository.getCurrentDefaultCameraAppSettings().cameraLensFacing)
            .isEqualTo(LensFacing.FRONT)

        repository.updateDarkModeStatus(DarkMode.DARK)
        assertThat(repository.getCurrentDefaultCameraAppSettings().darkMode)
            .isEqualTo(DarkMode.DARK)

        repository.updateDynamicColorStatus(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().dynamicColor)
            .isTrue()

        repository.updateFlashModeStatus(FlashMode.ON)
        assertThat(repository.getCurrentDefaultCameraAppSettings().flashMode)
            .isEqualTo(FlashMode.ON)

        repository.updateStreamConfig(StreamConfig.MULTI_STREAM)
        assertThat(repository.getCurrentDefaultCameraAppSettings().streamConfig)
            .isEqualTo(StreamConfig.MULTI_STREAM)

        repository.updateLowLightBoostPriority(LowLightBoostPriority.PRIORITIZE_AE_MODE)
        assertThat(repository.getCurrentDefaultCameraAppSettings().lowLightBoostPriority)
            .isEqualTo(LowLightBoostPriority.PRIORITIZE_AE_MODE)

        repository.updateStabilizationMode(StabilizationMode.ON)
        assertThat(repository.getCurrentDefaultCameraAppSettings().stabilizationMode)
            .isEqualTo(StabilizationMode.ON)

        repository.updateDynamicRange(DynamicRange.HLG10)
        assertThat(repository.getCurrentDefaultCameraAppSettings().dynamicRange)
            .isEqualTo(DynamicRange.HLG10)

        repository.updateAspectRatio(AspectRatio.THREE_FOUR)
        assertThat(repository.getCurrentDefaultCameraAppSettings().aspectRatio)
            .isEqualTo(AspectRatio.THREE_FOUR)

        repository.updateTargetFrameRate(60)
        assertThat(repository.getCurrentDefaultCameraAppSettings().targetFrameRate)
            .isEqualTo(60)

        repository.updateImageFormat(ImageOutputFormat.JPEG_ULTRA_HDR)
        assertThat(repository.getCurrentDefaultCameraAppSettings().imageFormat)
            .isEqualTo(ImageOutputFormat.JPEG_ULTRA_HDR)

        repository.updateMaxVideoDuration(10000L)
        assertThat(repository.getCurrentDefaultCameraAppSettings().maxVideoDurationMillis)
            .isEqualTo(10000L)

        repository.updateVideoQuality(VideoQuality.UHD)
        assertThat(repository.getCurrentDefaultCameraAppSettings().videoQuality)
            .isEqualTo(VideoQuality.UHD)

        repository.updateAudioEnabled(false)
        assertThat(repository.getCurrentDefaultCameraAppSettings().audioEnabled)
            .isFalse()

        val filmPreset = FilmPreset(name = "Custom Preset")
        repository.saveFilmPreset(filmPreset)
        assertThat(repository.getCurrentDefaultCameraAppSettings().filmPresets)
            .contains(filmPreset)

        repository.updateShowHistogram(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().showHistogram)
            .isTrue()

        repository.updateShowLevel(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().showLevel)
            .isTrue()

        repository.updateZebraStripesEnabled(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().zebraStripesEnabled)
            .isTrue()

        repository.updatePeakingSensitivity(0.8f)
        assertThat(repository.getCurrentDefaultCameraAppSettings().peakingSensitivity)
            .isEqualTo(0.8f)

        repository.updatePeakingColor(42)
        assertThat(repository.getCurrentDefaultCameraAppSettings().peakingColor)
            .isEqualTo(42)

        repository.updateGridLinesEnabled(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().gridLinesEnabled)
            .isTrue()

        repository.updateZslEnabled(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().zslEnabled)
            .isTrue()

        repository.updateHiResEnabled(true)
        assertThat(repository.getCurrentDefaultCameraAppSettings().hiResEnabled)
            .isTrue()

        repository.updateBurstCount(5)
        assertThat(repository.getCurrentDefaultCameraAppSettings().burstCount)
            .isEqualTo(5)

        // Also test flow collection
        val fromFlow = repository.defaultCameraAppSettings.first()
        assertThat(fromFlow.burstCount).isEqualTo(5)
    }
}
