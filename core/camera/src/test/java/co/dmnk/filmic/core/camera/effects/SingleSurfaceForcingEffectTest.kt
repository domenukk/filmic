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
package co.dmnk.filmic.core.camera.effects

import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SingleSurfaceForcingEffectTest {

    companion object {
        init {
            System.setProperty("java.io.tmpdir", "/tmp")
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Test
    fun setFilmRecipe_doesNotCrash() {
        val testScope = kotlinx.coroutines.test.TestScope()
        val effect = SingleSurfaceForcingEffect(testScope)
        val recipe = uniffi.filmic_engine.FilmRecipe(
            temperature = 5000.0f,
            tint = 0.0f,
            shadowLift = 0.0f,
            highlightRolloff = 0.0f,
            saturation = 1.0f,
            contrast = 1.0f,
            clarity = 0.0f,
            sharpening = 0.0f,
            denoiseChroma = 0.0f,
            denoiseLuma = 0.0f,
            facePriorityWeight = 0.0f,
            vignetteAmount = 0.0f,
            hdrIntensity = 0.0f,
            curvesMidpoint = 0.0f,
            lightLeakIntensity = 0.0f,
            halationAmount = 0.0f,
            grainAmount = 0.0f,
            grainRoughness = 0.0f,
            grainColorCorrelation = 0.0f,
            iso = 100u,
            exposureCompensation = 0.0f,
            peakingSensitivity = 0.0f,
            peakingColor = 0,
            zebraStripesEnabled = false,
            logMode = 0,
            tonemapMode = 0,
            colorMatrix = listOf(
                1.0f, 0.0f, 0.0f, 0.0f,
                0.0f, 1.0f, 0.0f, 0.0f,
                0.0f, 0.0f, 1.0f, 0.0f,
                0.0f, 0.0f, 0.0f, 1.0f
            )
        )
        effect.setFilmRecipe(recipe)
        org.junit.Assert.assertNotNull(effect.processor)
    }
}
