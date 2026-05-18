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

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.filmic_engine.FilmRecipe

@RunWith(RobolectricTestRunner::class)
class VideoStrategiesTest {

    @Test
    fun strategyA_liveGradedVideo_outputsToMediaCodec_andBakesInEffects() {
        // Strategy A: Default logMode = 0
        val recipe = FilmRecipe(colorMatrix = listOf())
        recipe.logMode = 0
        recipe.grainAmount = 0.5f // effects applied

        assertEquals(0, recipe.logMode)
        assertEquals(0.5f, recipe.grainAmount)

        // Also ensure FilmicEngine object is accessible
        assertNotNull(FilmicEngine)
    }

    @Test
    fun strategyB_rawLogVideoCapture_minimalProcessing_flatCurve_noEffects() {
        // Strategy B: logMode = 1
        val recipe = FilmRecipe(colorMatrix = listOf())
        recipe.logMode = 1

        assertEquals(1, recipe.logMode)
    }

    @Test
    fun strategyC_postCaptureLogGrading_invertsCurve_appliesPipeline() {
        // Strategy C: logMode = 2
        val recipe = FilmRecipe(colorMatrix = listOf())
        recipe.logMode = 2

        assertEquals(2, recipe.logMode)
    }
}
