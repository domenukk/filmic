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

import android.graphics.SurfaceTexture
import android.opengl.EGLConfig
import android.opengl.EGLSurface
import android.view.Surface
import androidx.graphics.opengl.egl.EGLManager
import androidx.graphics.opengl.egl.EGLSpec
import com.google.common.truth.Truth.assertThat
import io.mockk.mockk
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class RenderCallbacksTest {

    @Test
    fun testRenderCallbacks_invocation() {
        val mockSpec = mockk<EGLSpec>(relaxed = true)
        val mockConfig = mockk<EGLConfig>(relaxed = true)
        val mockSurfaceTexture = mockk<SurfaceTexture>(relaxed = true)
        val mockEglSurface = mockk<EGLSurface>(relaxed = true)
        val mockSurface = mockk<Surface>(relaxed = true)

        var rendererInitialized = false
        var frameDrawn = false

        val callbacks = object : RenderCallbacks {
            override val glThreadName: String = "TestThread"
            override val provideEGLSpec: () -> EGLSpec = { mockSpec }
            override val initConfig: EGLManager.() -> EGLConfig = { mockConfig }
            override val initRenderer: () -> Unit = { rendererInitialized = true }
            override val createSurfaceTexture: (
                Int,
                Int
            ) -> SurfaceTexture = { _, _ -> mockSurfaceTexture }
            override val createOutputSurface: (
                EGLSpec,
                EGLConfig,
                Surface,
                Int,
                Int
            ) -> EGLSurface = { _, _, _, _, _ -> mockEglSurface }
            override val drawFrame: (
                Int,
                Int,
                FloatArray
            ) -> Unit = { _, _, _ -> frameDrawn = true }
        }

        assertThat(callbacks.glThreadName).isEqualTo("TestThread")
        assertThat(callbacks.provideEGLSpec()).isEqualTo(mockSpec)

        callbacks.initRenderer()
        assertThat(rendererInitialized).isTrue()

        assertThat(callbacks.createSurfaceTexture(100, 100)).isEqualTo(mockSurfaceTexture)

        assertThat(
            callbacks.createOutputSurface(mockSpec, mockConfig, mockSurface, 100, 100)
        ).isEqualTo(mockEglSurface)

        callbacks.drawFrame(100, 100, FloatArray(16))
        assertThat(frameDrawn).isTrue()
    }
}
