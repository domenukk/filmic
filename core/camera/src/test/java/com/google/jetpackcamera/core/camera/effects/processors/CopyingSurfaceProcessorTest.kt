package com.google.jetpackcamera.core.camera.effects.processors

import android.graphics.SurfaceTexture
import android.util.Size
import android.view.Surface
import androidx.camera.core.SurfaceRequest
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.google.common.truth.Truth.assertThat
import com.google.jetpackcamera.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import io.mockk.mockk
import io.mockk.every
import io.mockk.verify
import io.mockk.mockkObject
import io.mockk.unmockkObject
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.delay

@RunWith(RobolectricTestRunner::class)
class CopyingSurfaceProcessorTest {

    @Test
    fun testCopyingSurfaceProcessor_initializesWithoutCrash() {
        val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))
        assertThat(processor).isNotNull()
    }

    @Test
    fun testFilmicEngine_bindSurface_withStubbedSurface() {
        val surfaceTexture = SurfaceTexture(10)
        val surface = Surface(surfaceTexture)
        
        var noCrash = true
        try {
            // Validate FilmicEngine.bindSurface() acts on stubbed SurfaceRequests
            FilmicEngine.bindSurface(surface)
        } catch (e: Exception) {
            noCrash = false
        } finally {
            surface.release()
            surfaceTexture.release()
        }
        
        assertThat(noCrash).isTrue()
    }

    @Test
    fun testCopyingSurfaceProcessor_bindsSurfaceToFilmicEngine() {
        runBlocking {
            val processor = CopyingSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined))
            mockkObject(FilmicEngine)
            every { FilmicEngine.bindSurface(any()) } returns Unit

            val surfaceTexture = SurfaceTexture(10)
            surfaceTexture.setDefaultBufferSize(640, 480)
            val surface = Surface(surfaceTexture)
            
            val surfaceOutputMock = mockk<androidx.camera.core.SurfaceOutput>()
            every { surfaceOutputMock.getSurface(any(), any()) } returns surface
            every { surfaceOutputMock.size } returns Size(640, 480)
            
            val cameraInternalMock = mockk<androidx.camera.core.impl.CameraInternal>(relaxed = true)
            val surfaceRequest = SurfaceRequest(Size(640, 480), cameraInternalMock, {})
            processor.onInputSurface(surfaceRequest)
            processor.onOutputSurface(surfaceOutputMock)
            
            // Let coroutines run
            delay(500)
            
            verify(timeout = 1000) { FilmicEngine.bindSurface(surface) }
            
            unmockkObject(FilmicEngine)
            surface.release()
            surfaceTexture.release()
            surfaceRequest.willNotProvideSurface()
        }
    }
}
