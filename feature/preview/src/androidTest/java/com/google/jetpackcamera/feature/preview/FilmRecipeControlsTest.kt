package com.google.jetpackcamera.feature.preview

import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Rule
import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull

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
