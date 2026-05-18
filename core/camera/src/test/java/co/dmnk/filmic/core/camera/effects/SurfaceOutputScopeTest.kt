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

import android.util.Size
import android.view.Surface
import androidx.camera.core.SurfaceOutput
import androidx.core.util.Consumer
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SurfaceOutputScopeTest {

    @Test
    fun withSurfaceOutput_providesSurfaceAndSize() = runBlocking {
        val mockSurface = mockk<Surface>(relaxed = true)
        val mockOutput = mockk<SurfaceOutput>(relaxed = true)
        every { mockOutput.size } returns Size(1920, 1080)
        every { mockOutput.getSurface(any(), any()) } returns mockSurface

        val scope = SurfaceOutputScope(mockOutput)

        val result = scope.withSurfaceOutput { surface, size, updateTransform ->
            assertThat(surface.acquire()).isEqualTo(mockSurface)
            assertThat(size).isEqualTo(Size(1920, 1080))
            updateTransform(FloatArray(16), FloatArray(16))
            "output_success"
        }

        assertThat(result).isEqualTo("output_success")
        verify { mockOutput.updateTransformMatrix(any(), any()) }
    }

    @Test
    fun surfaceClose_cancelsScopeAndClosesOutput() = runBlocking {
        val mockSurface = mockk<Surface>(relaxed = true)
        val mockOutput = mockk<SurfaceOutput>(relaxed = true)
        var closeConsumer: Consumer<SurfaceOutput.Event>? = null

        every { mockOutput.size } returns Size(1920, 1080)
        every {
            mockOutput.getSurface(any(), any())
        } answers {
            closeConsumer = secondArg()
            mockSurface
        }

        val scope = SurfaceOutputScope(mockOutput)

        val job = launch {
            try {
                scope.withSurfaceOutput { _, _, _ ->
                    delay(2000)
                }
            } catch (e: CancellationException) {
                // Expected
            }
        }

        // Trigger the close listener
        closeConsumer?.accept(mockk(relaxed = true))

        job.join()
        verify { mockOutput.close() }
    }
}
