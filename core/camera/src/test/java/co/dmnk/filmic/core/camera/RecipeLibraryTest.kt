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
package co.dmnk.filmic.core.camera

import org.junit.Assert.assertTrue
import org.junit.Test

class RecipeLibraryTest {
    @Test
    fun hasBundledPresets() {
        val recipes = RecipeLibrary.ALL_RECIPES.map { it.filmStock }
        assertTrue(recipes.contains("Chrome 64"))
        assertTrue(recipes.contains("Portra Soft"))
        assertTrue(recipes.contains("M-Monochrome"))
        assertTrue(recipes.contains("Standard"))
        assertTrue(recipes.contains("Nostalgic Sun"))
        assertTrue(recipes.contains("Vivid 400"))
        assertTrue(recipes.contains("Golden 200"))
        assertTrue(recipes.contains("Classic B&W"))
    }

    @Test
    fun getLutAssetPathReturnsCorrectPath() {
        org.junit.Assert.assertEquals(
            "luts/chrome_64.cube",
            RecipeLibrary.getLutAssetPath("Chrome 64")
        )
        org.junit.Assert.assertEquals(
            "luts/kodak_portra_400.cube",
            RecipeLibrary.getLutAssetPath("Portra Soft")
        )
        org.junit.Assert.assertEquals(
            "luts/m_monochrome.cube",
            RecipeLibrary.getLutAssetPath("M-Monochrome")
        )
        org.junit.Assert.assertEquals(
            "luts/fuji_superia_400.cube",
            RecipeLibrary.getLutAssetPath("Vivid 400")
        )
        org.junit.Assert.assertEquals(
            "luts/golden_200.cube",
            RecipeLibrary.getLutAssetPath("Golden 200")
        )
        org.junit.Assert.assertEquals(
            "luts/classic_bw.cube",
            RecipeLibrary.getLutAssetPath("Classic B&W")
        )
        org.junit.Assert.assertEquals(
            "luts/cinestill_800t.cube",
            RecipeLibrary.getLutAssetPath("Nostalgic Sun")
        )
        org.junit.Assert.assertEquals(
            "",
            RecipeLibrary.getLutAssetPath("Standard")
        )
        org.junit.Assert.assertEquals("", RecipeLibrary.getLutAssetPath("Unknown"))
    }

    @Test
    fun allRecipesHaveValidProperties() {
        RecipeLibrary.ALL_RECIPES.forEach { recipe ->
            org.junit.Assert.assertNotNull(recipe.filmStock)
            org.junit.Assert.assertNotNull(recipe.description)
            assertTrue(recipe.saturation >= 0.0f)
            assertTrue(recipe.contrast >= 0.0f)
        }
    }
}
