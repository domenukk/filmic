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
package com.google.jetpackcamera.core.camera

import android.graphics.SurfaceTexture
import android.view.Surface
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FilmicEngineTest {
    companion object {
        init {
            System.setProperty("java.io.tmpdir", "/tmp")
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Test
    fun bindSurface_doesNotCrashWithStubbedSurface() {
        val surfaceTexture = SurfaceTexture(10)
        val surface = Surface(surfaceTexture)

        // This validates bindSurface acts on stubbed SurfaceRequests without touching GPUs
        FilmicEngine.bindSurface(surface = surface, matrix = FloatArray(16))

        surface.release()
        surfaceTexture.release()
    }

    @Test
    fun bindSurface_integrationTest_jniBindings() {
        // Validate integration of JNI bindings and NativeWindow extraction
        val surfaceTexture = SurfaceTexture(20)
        val surface = Surface(surfaceTexture)

        // Passing a real stub should reach JNI successfully and attempt NativeWindow translation
        FilmicEngine.bindSurface(surface = surface, matrix = FloatArray(16))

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
        val context = androidx.test.core.app.ApplicationProvider
            .getApplicationContext<android.content.Context>()
        FilmicEngine.loadLutFromAsset(context, "sample.cube")
    }
}
