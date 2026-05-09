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
package co.dmnk.filmic.core.camera.effects.processors
import android.util.Size
import androidx.camera.core.SurfaceRequest
import androidx.graphics.opengl.GLRenderer
import com.google.common.truth.Truth.assertThat
import co.dmnk.filmic.core.camera.effects.ShaderCopy
import co.dmnk.filmic.core.camera.effects.SurfaceRequestScope
import io.mockk.Runs
import io.mockk.coEvery
import io.mockk.every
import io.mockk.just
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.unmockkConstructor
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.filmic_engine.FilmRecipe

@RunWith(RobolectricTestRunner::class)
class CopyingSurfaceProcessorTest {

    companion object {
        init {
            System.setProperty("java.io.tmpdir", "/tmp")
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Test
    fun testCopyingSurfaceProcessor_initializesWithoutCrash() {
        val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))
        assertThat(processor).isNotNull()
    }

    @Test
    fun testCopyingSurfaceProcessor_setFilmRecipe() {
        val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))
        val recipe = mockk<FilmRecipe>(relaxed = true)
        every { recipe.curvesMidpoint } returns 0.8f
        processor.setFilmRecipe(recipe)
    }

    @Test
    fun testCopyingSurfaceProcessor_routesRecipeToShaderCopy() = runBlocking {
        mockkConstructor(ShaderCopy::class)
        mockkConstructor(SurfaceRequestScope::class)
        mockkConstructor(GLRenderer::class)

        try {
            val surfaceRequest = mockk<SurfaceRequest>(relaxed = true)
            every { surfaceRequest.resolution } returns Size(640, 480)
            every { surfaceRequest.dynamicRange } returns androidx.camera.core.DynamicRange.SDR

            coEvery {
                anyConstructed<SurfaceRequestScope>().withSurfaceRequest<Unit>(
                    any()
                )
            } coAnswers {
                val block = firstArg<suspend CoroutineScope.(SurfaceRequest) -> Unit>()
                coroutineScope {
                    block(surfaceRequest)
                }
            }

            every { anyConstructed<GLRenderer>().start(any()) } returns Unit
            every {
                anyConstructed<GLRenderer>().createRenderTarget(any(), any(), any())
            } returns mockk(relaxed = true)
            every {
                anyConstructed<GLRenderer>().attach(any(), any(), any(), any())
            } returns mockk(relaxed = true)
            every { anyConstructed<ShaderCopy>().setFilmRecipe(any()) } just Runs

            val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))

            processor.onInputSurface(surfaceRequest)

            for (i in 0..100) {
                org.robolectric.shadows.ShadowLooper.idleMainLooper()
                kotlinx.coroutines.yield()
            }

            val recipe = co.dmnk.filmic.core.camera.RecipeLibrary.STANDARD.copy(curvesMidpoint = 0.8f)
            processor.setFilmRecipe(recipe)

            verify { anyConstructed<ShaderCopy>().setFilmRecipe(any()) }
        } finally {
            unmockkConstructor(GLRenderer::class)
            unmockkConstructor(SurfaceRequestScope::class)
            unmockkConstructor(ShaderCopy::class)
        }
    }
}
