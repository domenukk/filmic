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

import android.content.Context
import android.view.Surface
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.core.camera.FilmicEngine
import co.dmnk.filmic.core.camera.RecipeLibrary
import io.mockk.mockk
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class ShaderCopyTest {

    companion object {
        init {
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Test
    fun filmicEngine_canBeInitialized() {
        assertNotNull(FilmicEngine)
    }

    @Test
    fun filmicEngine_gracefullyHandlesUnlinkedLutLoad() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        // Should catch UnsatisfiedLinkError and log warning rather than crashing
        FilmicEngine.loadLutFromAsset(context, "")
        FilmicEngine.loadLutFromAsset(context, "luts/kodak_portra_400.cube")
    }

    @Test
    fun filmicEngine_gracefullyHandlesUnlinkedSurfaceBindings() {
        val surface = mockk<Surface>(relaxed = true)
        val matrix = FloatArray(16)
        FilmicEngine.bindSurface(surface, matrix)
        FilmicEngine.unbindSurface()

        FilmicEngine.bindEncoderSurface(surface)
        FilmicEngine.unbindEncoderSurface()
    }

    @Test
    fun filmicEngine_gracefullyHandlesUnlinkedRecipeUpdate() {
        val recipe = RecipeLibrary.STANDARD
        val colorMatrix = FloatArray(16)
        val blackLevel = 0.05f
        FilmicEngine.updateRecipe(recipe, colorMatrix, blackLevel)
    }
}
