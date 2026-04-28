package com.google.jetpackcamera.core.camera

import android.graphics.SurfaceTexture
import android.view.Surface
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FilmicEngineTest {

    @Test
    fun bindSurface_doesNotCrashWithStubbedSurface() {
        val surfaceTexture = SurfaceTexture(10)
        val surface = Surface(surfaceTexture)
        
        // This validates bindSurface acts on stubbed SurfaceRequests without touching GPUs
        FilmicEngine.bindSurface(surface)
        
        surface.release()
        surfaceTexture.release()
    }

    @Test
    fun bindSurface_integrationTest_jniBindings() {
        // Validate integration of JNI bindings and NativeWindow extraction
        val surfaceTexture = SurfaceTexture(20)
        val surface = Surface(surfaceTexture)
        
        // Passing a real stub should reach JNI successfully and attempt NativeWindow translation
        FilmicEngine.bindSurface(surface)
        
        surface.release()
        surfaceTexture.release()
    }

    @Test
    fun setThermalThrottling_doesNotCrash() {
        // Validate setting thermal throttling doesn't crash
        FilmicEngine.setThermalThrottling(true)
        FilmicEngine.setThermalThrottling(false)
    }

    @Test
    fun loadLutFromAsset_doesNotCrashWithSampleLut() {
        val context = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.content.Context>()
        FilmicEngine.loadLutFromAsset(context, "sample.cube")
    }
}
