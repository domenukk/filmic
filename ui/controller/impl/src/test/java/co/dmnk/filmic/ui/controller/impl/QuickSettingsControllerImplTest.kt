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
package co.dmnk.filmic.ui.controller.impl

import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.FocusedQuickSetting
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

class QuickSettingsControllerImplTest {
    private val testDispatcher = StandardTestDispatcher()
    private val testScope = TestScope(testDispatcher)
    private val cameraSystem: CameraSystem = mockk(relaxed = true)
    private val trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState())

    private fun createController(
        externalCaptureMode: ExternalCaptureMode = ExternalCaptureMode.Standard
    ) = QuickSettingsControllerImpl(
        trackedCaptureUiState = trackedCaptureUiState,
        cameraSystem = cameraSystem,
        externalCaptureMode = externalCaptureMode,
        coroutineContext = testDispatcher
    )

    @Test
    fun toggleQuickSettings_flipsState() = testScope.runTest {
        val controller = createController()
        val initial = trackedCaptureUiState.value.isQuickSettingsOpen
        controller.toggleQuickSettings()
        assertEquals(!initial, trackedCaptureUiState.value.isQuickSettingsOpen)
    }

    @Test
    fun setFocusedSetting_updatesState() = testScope.runTest {
        val controller = createController()
        controller.setFocusedSetting(FocusedQuickSetting.ASPECT_RATIO)
        assertEquals(
            FocusedQuickSetting.ASPECT_RATIO,
            trackedCaptureUiState.value.focusedQuickSetting
        )
    }

    @Test
    fun setLensFacing_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setLensFacing(LensFacing.FRONT)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setLensFacing(LensFacing.FRONT) }
    }

    @Test
    fun setFlash_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setFlash(FlashMode.ON)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setFlashMode(FlashMode.ON) }
    }

    @Test
    fun setAspectRatio_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setAspectRatio(AspectRatio.THREE_FOUR)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setAspectRatio(AspectRatio.THREE_FOUR) }
    }

    @Test
    fun setStreamConfig_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setStreamConfig(StreamConfig.SINGLE_STREAM)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setStreamConfig(StreamConfig.SINGLE_STREAM) }
    }

    @Test
    fun setDynamicRange_standardMode_callsCameraSystem() = testScope.runTest {
        val controller = createController(ExternalCaptureMode.Standard)
        controller.setDynamicRange(DynamicRange.HLG10)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setDynamicRange(DynamicRange.HLG10) }
    }

    @Test
    fun setDynamicRange_imageCaptureMode_ignored() = testScope.runTest {
        val controller = createController(ExternalCaptureMode.ImageCapture)
        controller.setDynamicRange(DynamicRange.HLG10)
        advanceUntilIdle()
        coVerify(exactly = 0) { cameraSystem.setDynamicRange(any()) }
    }

    @Test
    fun setImageFormat_standardMode_callsCameraSystem() = testScope.runTest {
        val controller = createController(ExternalCaptureMode.Standard)
        controller.setImageFormat(ImageOutputFormat.JPEG)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setImageFormat(ImageOutputFormat.JPEG) }
    }

    @Test
    fun setImageFormat_videoCaptureMode_ignored() = testScope.runTest {
        val controller = createController(ExternalCaptureMode.VideoCapture)
        controller.setImageFormat(ImageOutputFormat.JPEG)
        advanceUntilIdle()
        coVerify(exactly = 0) { cameraSystem.setImageFormat(any()) }
    }

    @Test
    fun setConcurrentCameraMode_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setConcurrentCameraMode(ConcurrentCameraMode.DUAL)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setConcurrentCameraMode(ConcurrentCameraMode.DUAL) }
    }

    @Test
    fun setCaptureMode_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setCaptureMode(CaptureMode.STANDARD)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setCaptureMode(CaptureMode.STANDARD) }
    }

    @Test
    fun setShowHistogram_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setShowHistogram(true)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setShowHistogram(true) }
    }

    @Test
    fun setShowLevel_callsCameraSystem() = testScope.runTest {
        val controller = createController()
        controller.setShowLevel(true)
        advanceUntilIdle()
        coVerify(exactly = 1) { cameraSystem.setShowLevel(true) }
    }
}
