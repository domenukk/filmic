package com.google.jetpackcamera.core.camera.effects.processors

import android.graphics.SurfaceTexture
import android.util.Size
import android.view.Surface
import androidx.camera.core.SurfaceRequest
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import androidx.graphics.opengl.GLRenderer
import com.google.jetpackcamera.core.camera.effects.ShaderCopy
import com.google.jetpackcamera.core.camera.effects.SurfaceRequestScope
import io.mockk.mockk
import io.mockk.every
import io.mockk.verify
import io.mockk.mockkObject
import io.mockk.unmockkObject
import io.mockk.mockkConstructor
import io.mockk.unmockkConstructor
import io.mockk.coEvery
import io.mockk.just
import io.mockk.Runs
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.delay
import kotlinx.coroutines.coroutineScope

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
        val recipe = mockk<com.google.jetpackcamera.core.camera.FilmRecipe>(relaxed = true)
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
            
            coEvery { anyConstructed<SurfaceRequestScope>().withSurfaceRequest<Unit>(any()) } coAnswers {
                val block = firstArg<suspend CoroutineScope.(SurfaceRequest) -> Unit>()
                coroutineScope {
                    block(surfaceRequest)
                }
            }
            
            every { anyConstructed<GLRenderer>().start(any()) } returns Unit
            every { anyConstructed<GLRenderer>().createRenderTarget(any(), any(), any()) } returns mockk(relaxed = true)
            every { anyConstructed<GLRenderer>().attach(any(), any(), any(), any()) } returns mockk(relaxed = true)
            every { anyConstructed<ShaderCopy>().setFilmRecipe(any()) } just Runs
            
            val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))
            
            processor.onInputSurface(surfaceRequest)
            
            delay(100)
            
            val recipe = com.google.jetpackcamera.core.camera.FilmRecipe(curvesMidpoint = 0.8f)
            processor.setFilmRecipe(recipe)
            
            verify { anyConstructed<ShaderCopy>().setFilmRecipe(any()) }
        } finally {
            unmockkConstructor(GLRenderer::class)
            unmockkConstructor(SurfaceRequestScope::class)
            unmockkConstructor(ShaderCopy::class)
        }
    }
}
