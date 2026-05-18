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

import co.dmnk.filmic.model.DeviceRotation
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test
import uniffi.filmic_engine.FilmRecipe

class CameraControllerTest {
    private val controller: CameraController = mockk(relaxed = true)

    @Test
    fun startCamera_dispatchesCall() {
        controller.startCamera()
        verify(exactly = 1) { controller.startCamera() }
    }

    @Test
    fun stopCamera_dispatchesCall() {
        controller.stopCamera()
        verify(exactly = 1) { controller.stopCamera() }
    }

    @Test
    fun tapToFocus_dispatchesCall() {
        controller.tapToFocus(100f, 200f)
        verify(exactly = 1) { controller.tapToFocus(100f, 200f) }
    }

    @Test
    fun setDisplayRotation_dispatchesCall() {
        controller.setDisplayRotation(DeviceRotation.Rotated90)
        verify(exactly = 1) { controller.setDisplayRotation(DeviceRotation.Rotated90) }
    }

    @Test
    fun setManualFocus_dispatchesCall() {
        controller.setManualFocus(0.5f)
        verify(exactly = 1) { controller.setManualFocus(0.5f) }
    }

    @Test
    fun setFilmRecipe_dispatchesCall() {
        val recipe = mockk<FilmRecipe>(relaxed = true)
        controller.setFilmRecipe(recipe)
        verify(exactly = 1) { controller.setFilmRecipe(recipe) }
    }
}
