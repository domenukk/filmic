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

import co.dmnk.filmic.core.camera.CameraSystem.Companion.applyDiffs
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.NONE_EFFECT_ID
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.CameraAppSettings
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.runBlocking
import org.junit.Test

class CameraSystemTest {

    @Test
    fun verify_applyDiffs_callsSettersForChangedProperties() = runBlocking {
        val oldSettings = CameraAppSettings(
            cameraLensFacing = LensFacing.BACK,
            flashMode = FlashMode.OFF,
            selectedCameraEffect = NONE_EFFECT_ID,
            aspectRatio = AspectRatio.NINE_SIXTEEN,
            stabilizationMode = StabilizationMode.AUTO,
            targetFrameRate = 0,
            maxVideoDurationMillis = 0L,
            videoQuality = VideoQuality.UNSPECIFIED,
            audioEnabled = true,
            lowLightBoostPriority = LowLightBoostPriority.PRIORITIZE_AE_MODE,
            concurrentCameraMode = ConcurrentCameraMode.OFF
        )

        val newSettings = CameraAppSettings(
            cameraLensFacing = LensFacing.FRONT,
            flashMode = FlashMode.ON,
            selectedCameraEffect = BOKEH_EFFECT_ID,
            aspectRatio = AspectRatio.THREE_FOUR,
            stabilizationMode = StabilizationMode.ON,
            targetFrameRate = 60,
            maxVideoDurationMillis = 10000L,
            videoQuality = VideoQuality.FHD,
            audioEnabled = false,
            lowLightBoostPriority = LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES,
            concurrentCameraMode = ConcurrentCameraMode.DUAL
        )

        val cameraSystemMock = mockk<CameraSystem>(relaxed = true)

        oldSettings.applyDiffs(newSettings, cameraSystemMock)

        coVerify(exactly = 1) { cameraSystemMock.setLensFacing(LensFacing.FRONT) }
        coVerify(exactly = 1) { cameraSystemMock.setFlashMode(FlashMode.ON) }
        coVerify(exactly = 1) { cameraSystemMock.setCameraEffect(BOKEH_EFFECT_ID) }
        coVerify(exactly = 1) { cameraSystemMock.setAspectRatio(AspectRatio.THREE_FOUR) }
        coVerify(exactly = 1) { cameraSystemMock.setStabilizationMode(StabilizationMode.ON) }
        coVerify(exactly = 1) { cameraSystemMock.setTargetFrameRate(60) }
        coVerify(exactly = 1) { cameraSystemMock.setMaxVideoDuration(10000L) }
        coVerify(exactly = 1) { cameraSystemMock.setVideoQuality(VideoQuality.FHD) }
        coVerify(exactly = 1) { cameraSystemMock.setAudioEnabled(false) }
        coVerify(exactly = 1) {
            cameraSystemMock.setLowLightBoostPriority(
                LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES
            )
        }
        coVerify(exactly = 1) {
            cameraSystemMock.setConcurrentCameraMode(ConcurrentCameraMode.DUAL)
        }
    }

    @Test
    fun verify_applyDiffs_noCallsWhenSettingsIdentical() = runBlocking {
        val settings = CameraAppSettings()
        val cameraSystemMock = mockk<CameraSystem>(relaxed = true)

        settings.applyDiffs(settings, cameraSystemMock)

        coVerify(exactly = 0) { cameraSystemMock.setLensFacing(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setFlashMode(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setCameraEffect(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setAspectRatio(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setStabilizationMode(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setTargetFrameRate(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setMaxVideoDuration(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setVideoQuality(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setAudioEnabled(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setLowLightBoostPriority(any()) }
        coVerify(exactly = 0) { cameraSystemMock.setConcurrentCameraMode(any()) }
    }

    private companion object {
        val BOKEH_EFFECT_ID = CameraEffectId("bokeh")
    }
}
