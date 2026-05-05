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
package com.google.jetpackcamera.feature.preview

import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test

class FilmRecipeControlsTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun filmRecipeState_initializesWithDefaultValues() {
        var state: FilmRecipeState? = null
        composeTestRule.setContent {
            state = rememberFilmRecipeState()
        }

        assertNotNull(state)
        assertEquals(5500f, state!!.temperature)
        assertEquals(0f, state!!.tint)
        assertEquals("Standard", state!!.filmStock)
        assertEquals(1.0f, state!!.saturation)
        assertEquals(1.0f, state!!.contrast)
    }

    @Test
    fun filmRecipeState_updatesValues() {
        var state: FilmRecipeState? = null
        composeTestRule.setContent {
            state = rememberFilmRecipeState()
        }

        composeTestRule.runOnIdle {
            state!!.temperature = 6000f
            state!!.filmStock = "Vintage"
            state!!.gridEnabled = false
        }

        composeTestRule.runOnIdle {
            assertEquals(6000f, state!!.temperature)
            assertEquals("Vintage", state!!.filmStock)
            assertEquals(false, state!!.gridEnabled)
        }
    }
}
