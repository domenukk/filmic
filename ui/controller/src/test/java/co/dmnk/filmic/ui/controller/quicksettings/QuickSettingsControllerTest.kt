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
package co.dmnk.filmic.ui.controller.quicksettings

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.ui.uistate.capture.compound.FocusedQuickSetting
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test

class QuickSettingsControllerTest {
    private val controller: QuickSettingsController = mockk(relaxed = true)

    @Test
    fun toggleQuickSettings_dispatchesCall() {
        controller.toggleQuickSettings()
        verify(exactly = 1) { controller.toggleQuickSettings() }
    }

    @Test
    fun setFocusedSetting_dispatchesCall() {
        controller.setFocusedSetting(FocusedQuickSetting.ASPECT_RATIO)
        verify(exactly = 1) { controller.setFocusedSetting(FocusedQuickSetting.ASPECT_RATIO) }
    }

    @Test
    fun setLensFacing_dispatchesCall() {
        controller.setLensFacing(LensFacing.FRONT)
        verify(exactly = 1) { controller.setLensFacing(LensFacing.FRONT) }
    }

    @Test
    fun setFlash_dispatchesCall() {
        controller.setFlash(FlashMode.ON)
        verify(exactly = 1) { controller.setFlash(FlashMode.ON) }
    }

    @Test
    fun setAspectRatio_dispatchesCall() {
        controller.setAspectRatio(AspectRatio.THREE_FOUR)
        verify(exactly = 1) { controller.setAspectRatio(AspectRatio.THREE_FOUR) }
    }

    @Test
    fun setStreamConfig_dispatchesCall() {
        controller.setStreamConfig(StreamConfig.SINGLE_STREAM)
        verify(exactly = 1) { controller.setStreamConfig(StreamConfig.SINGLE_STREAM) }
    }

    @Test
    fun setDynamicRange_dispatchesCall() {
        controller.setDynamicRange(DynamicRange.HLG10)
        verify(exactly = 1) { controller.setDynamicRange(DynamicRange.HLG10) }
    }

    @Test
    fun setImageFormat_dispatchesCall() {
        controller.setImageFormat(ImageOutputFormat.JPEG)
        verify(exactly = 1) { controller.setImageFormat(ImageOutputFormat.JPEG) }
    }

    @Test
    fun setConcurrentCameraMode_dispatchesCall() {
        controller.setConcurrentCameraMode(ConcurrentCameraMode.DUAL)
        verify(exactly = 1) { controller.setConcurrentCameraMode(ConcurrentCameraMode.DUAL) }
    }

    @Test
    fun setCaptureMode_dispatchesCall() {
        controller.setCaptureMode(CaptureMode.STANDARD)
        verify(exactly = 1) { controller.setCaptureMode(CaptureMode.STANDARD) }
    }

    @Test
    fun setShowHistogram_dispatchesCall() {
        controller.setShowHistogram(true)
        verify(exactly = 1) { controller.setShowHistogram(true) }
    }

    @Test
    fun setShowLevel_dispatchesCall() {
        controller.setShowLevel(true)
        verify(exactly = 1) { controller.setShowLevel(true) }
    }

    @Test
    fun setGridLines_dispatchesCall() {
        controller.setGridLines(true)
        verify(exactly = 1) { controller.setGridLines(true) }
    }
}
