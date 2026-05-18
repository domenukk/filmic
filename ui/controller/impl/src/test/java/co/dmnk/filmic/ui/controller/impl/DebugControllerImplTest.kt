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
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Test

class DebugControllerImplTest {
    private val cameraSystem: CameraSystem = mockk(relaxed = true)
    private val trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState())
    private val controller = DebugControllerImpl(cameraSystem, trackedCaptureUiState)

    @Test
    fun toggleDebugHidingComponents_flipsState() {
        val initial = trackedCaptureUiState.value.debugHidingComponents
        controller.toggleDebugHidingComponents()
        assertEquals(!initial, trackedCaptureUiState.value.debugHidingComponents)
    }

    @Test
    fun toggleDebugOverlay_flipsState() {
        val initial = trackedCaptureUiState.value.isDebugOverlayOpen
        controller.toggleDebugOverlay()
        assertEquals(!initial, trackedCaptureUiState.value.isDebugOverlayOpen)
    }

    @Test
    fun setTestPattern_callsCameraSystem() {
        controller.setTestPattern(TestPattern.Off)
        verify(exactly = 1) { cameraSystem.setTestPattern(TestPattern.Off) }
    }
}
