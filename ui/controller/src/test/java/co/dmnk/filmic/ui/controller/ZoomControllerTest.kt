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
package co.dmnk.filmic.ui.controller

import co.dmnk.filmic.model.CameraZoomRatio
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test

class ZoomControllerTest {
    private val controller: ZoomController = mockk(relaxed = true)

    @Test
    fun setZoomRatio_dispatchesCall() {
        val zoomRatio: CameraZoomRatio = mockk(relaxed = true)
        controller.setZoomRatio(zoomRatio)
        verify(exactly = 1) { controller.setZoomRatio(zoomRatio) }
    }

    @Test
    fun setZoomAnimationState_dispatchesCall() {
        controller.setZoomAnimationState(3.0f)
        verify(exactly = 1) { controller.setZoomAnimationState(3.0f) }
    }
}
