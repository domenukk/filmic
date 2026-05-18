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
package co.dmnk.filmic.feature.preview

import androidx.compose.ui.test.junit4.createComposeRule
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeControllerImpl
import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class FilmRecipeControlsTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun controller_setTemperature_updatesStateCorrectly() {
        val trackedState = MutableStateFlow(TrackedCaptureUiState())
        val controller = FilmRecipeControllerImpl(trackedState)

        controller.setTemperature(5500f)
        assertEquals(5500f, controller.getTemperature())
        assertEquals(5500f, controller.getRecipeState().temperature)
    }

    @Test
    fun controller_setTint_updatesStateCorrectly() {
        val trackedState = MutableStateFlow(TrackedCaptureUiState())
        val controller = FilmRecipeControllerImpl(trackedState)

        controller.setTint(12f)
        assertEquals(12f, controller.getTint())
        assertEquals(12f, controller.getRecipeState().tint)
    }

    @Test
    fun controller_setGrainAndTonemap_updatesStateCorrectly() {
        val trackedState = MutableStateFlow(TrackedCaptureUiState())
        val controller = FilmRecipeControllerImpl(trackedState)

        controller.setGrain(0.8f)
        controller.setTonemapMode(2)
        assertEquals(0.8f, controller.getGrain())
        assertEquals(2, controller.getTonemapMode())
    }

    @Test
    fun controller_resetToDefault_restoresInitialState() {
        val trackedState = MutableStateFlow(TrackedCaptureUiState())
        val controller = FilmRecipeControllerImpl(trackedState)

        controller.setTemperature(3200f)
        controller.setSaturation(1.5f)
        controller.resetToDefault()

        val defaultState = FilmRecipeUiState()
        assertEquals(defaultState.temperature, controller.getTemperature())
        assertEquals(defaultState.saturation, controller.getRecipeState().saturation)
    }

    @Test
    fun launchers_canBeInstantiatedInComposeRule() {
        composeTestRule.setContent {
            val state = FilmRecipeUiState()
            val exportLauncher = filmRecipeExportLauncher(state = state)
            val importLauncher = filmRecipeImportLauncher(controller = null)
            val rawLauncher =
                rawPickerLauncher(controller = null, onRawBytesLoaded = { _, _, _ -> })

            assertNotNull(exportLauncher)
            assertNotNull(importLauncher)
            assertNotNull(rawLauncher)
        }
    }
}
