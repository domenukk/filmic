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
import co.dmnk.filmic.model.CameraZoomRatio
import co.dmnk.filmic.model.ZoomStrategy
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Test

class ZoomControllerImplTest {
    private val cameraSystem: CameraSystem = mockk(relaxed = true)
    private val trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState())
    private val controller = ZoomControllerImpl(cameraSystem, trackedCaptureUiState)

    @Test
    fun setZoomRatio_callsCameraSystem() {
        val ratio = CameraZoomRatio(ZoomStrategy.Absolute(2.0f))
        controller.setZoomRatio(ratio)
        verify(exactly = 1) { cameraSystem.changeZoomRatio(ratio) }
    }

    @Test
    fun setZoomAnimationState_updatesState() {
        controller.setZoomAnimationState(3.5f)
        assertEquals(3.5f, trackedCaptureUiState.value.zoomAnimationTarget)

        controller.setZoomAnimationState(null)
        assertEquals(null, trackedCaptureUiState.value.zoomAnimationTarget)
    }
}
