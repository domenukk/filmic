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

import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import androidx.graphics.opengl.egl.EGLSpec
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkStatic
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class EGLSpecV14ES3Test {

    @Before
    fun setup() {
        EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        mockkStatic(EGL14::class)
    }

    @After
    fun teardown() {
        unmockkStatic(EGL14::class)
    }

    @Test
    fun testV14ES3Spec_isNotNull() {
        val spec = EGLSpec.V14ES3
        assertThat(spec).isNotNull()
    }

    @Test
    fun testV14ES3Spec_eglCreateContext() {
        val mockDisplay = mockk<EGLDisplay>(relaxed = true)
        val mockConfig = mockk<EGLConfig>(relaxed = true)
        val mockContext = mockk<EGLContext>(relaxed = true)
        every { EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY) } returns mockDisplay
        every {
            EGL14.eglCreateContext(
                mockDisplay,
                mockConfig,
                any(),
                any(),
                0
            )
        } returns mockContext

        val spec = EGLSpec.V14ES3
        val context = spec.eglCreateContext(mockConfig)
        assertThat(context).isEqualTo(mockContext)
    }
}
