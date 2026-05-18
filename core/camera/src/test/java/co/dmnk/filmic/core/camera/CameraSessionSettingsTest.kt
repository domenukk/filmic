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

import androidx.camera.core.CameraInfo
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.VideoQuality
import io.mockk.mockk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CameraSessionSettingsTest {

    @Test
    fun verify_PerpetualSessionSettings_SingleCamera() {
        val singleCamera = PerpetualSessionSettings.SingleCamera(
            aspectRatio = AspectRatio.NINE_SIXTEEN,
            captureMode = CaptureMode.STANDARD,
            streamConfig = StreamConfig.MULTI_STREAM,
            targetFrameRate = 30,
            stabilizationMode = StabilizationMode.ON,
            dynamicRange = DynamicRange.HLG10,
            videoQuality = VideoQuality.FHD,
            imageFormat = ImageOutputFormat.JPEG_ULTRA_HDR,
            lowLightBoostPriority = LowLightBoostPriority.PRIORITIZE_AE_MODE
        )

        assertEquals(AspectRatio.NINE_SIXTEEN, singleCamera.aspectRatio)
        assertEquals(CaptureMode.STANDARD, singleCamera.captureMode)
        assertEquals(StreamConfig.MULTI_STREAM, singleCamera.streamConfig)
        assertEquals(30, singleCamera.targetFrameRate)
        assertEquals(StabilizationMode.ON, singleCamera.stabilizationMode)
        assertEquals(DynamicRange.HLG10, singleCamera.dynamicRange)
        assertEquals(VideoQuality.FHD, singleCamera.videoQuality)
        assertEquals(ImageOutputFormat.JPEG_ULTRA_HDR, singleCamera.imageFormat)
        assertEquals(LowLightBoostPriority.PRIORITIZE_AE_MODE, singleCamera.lowLightBoostPriority)
    }

    @Test
    fun verify_PerpetualSessionSettings_ConcurrentCamera() {
        val primaryInfo = mockk<CameraInfo>()
        val secondaryInfo = mockk<CameraInfo>()
        val concurrentCamera = PerpetualSessionSettings.ConcurrentCamera(
            primaryCameraInfo = primaryInfo,
            secondaryCameraInfo = secondaryInfo,
            aspectRatio = AspectRatio.THREE_FOUR
        )

        assertEquals(primaryInfo, concurrentCamera.primaryCameraInfo)
        assertEquals(secondaryInfo, concurrentCamera.secondaryCameraInfo)
        assertEquals(AspectRatio.THREE_FOUR, concurrentCamera.aspectRatio)
        assertEquals(CaptureMode.VIDEO_ONLY, concurrentCamera.captureMode)
    }

    @Test
    fun verify_TransientSessionSettings_defaults() {
        val transientSettings = TransientSessionSettings(
            isAudioEnabled = true,
            deviceRotation = DeviceRotation.Natural,
            flashMode = FlashMode.AUTO,
            primaryLensFacing = LensFacing.BACK,
            zoomRatios = mapOf(LensFacing.BACK to 2.0f),
            testPattern = TestPattern.ColorBars
        )

        assertEquals(true, transientSettings.isAudioEnabled)
        assertEquals(DeviceRotation.Natural, transientSettings.deviceRotation)
        assertEquals(FlashMode.AUTO, transientSettings.flashMode)
        assertEquals(LensFacing.BACK, transientSettings.primaryLensFacing)
        assertEquals(2.0f, transientSettings.zoomRatios[LensFacing.BACK])
        assertEquals(TestPattern.ColorBars, transientSettings.testPattern)
        assertEquals(RecipeLibrary.STANDARD, transientSettings.filmRecipe)
        assertNull(transientSettings.manualFocusDistance)
    }

    @Test
    fun verify_InitialRecordingSettings() {
        val initialRecording = InitialRecordingSettings(
            isAudioEnabled = false,
            lensFacing = LensFacing.FRONT,
            zoomRatios = mapOf(LensFacing.FRONT to 1.5f)
        )

        assertEquals(false, initialRecording.isAudioEnabled)
        assertEquals(LensFacing.FRONT, initialRecording.lensFacing)
        assertEquals(1.5f, initialRecording.zoomRatios[LensFacing.FRONT])
    }
}
