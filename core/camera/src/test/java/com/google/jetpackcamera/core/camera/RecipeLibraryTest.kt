package com.google.jetpackcamera.core.camera

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class RecipeLibraryTest {
    @Test
    fun hasBundledPresets() {
        val recipes = RecipeLibrary.ALL_RECIPES.map { it.filmStock }
        assertTrue(recipes.contains("Chrome 64"))
        assertTrue(recipes.contains("Portra Soft"))
        assertTrue(recipes.contains("M-Monochrome"))
    }
}
