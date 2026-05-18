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

import androidx.camera.core.SurfaceRequest
import com.google.common.truth.Truth.assertThat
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
class SurfaceRequestScopeTest {

    @Test
    fun withSurfaceRequest_executesBlockAndReturnsResult() = runBlocking {
        val mockRequest = mockk<SurfaceRequest>(relaxed = true)
        val scope = SurfaceRequestScope(mockRequest)

        val result = scope.withSurfaceRequest { request ->
            assertThat(request).isEqualTo(mockRequest)
            "success"
        }

        assertThat(result).isEqualTo("success")
    }

    @Test
    fun cancel_callsWillNotProvideSurfaceAndCancelsJob() = runBlocking {
        val mockRequest = mockk<SurfaceRequest>(relaxed = true)
        val scope = SurfaceRequestScope(mockRequest)

        val job = launch {
            try {
                scope.withSurfaceRequest {
                    delay(1000)
                }
            } catch (e: CancellationException) {
                // Expected
            }
        }

        scope.cancel("Test cancellation")
        verify { mockRequest.willNotProvideSurface() }
        job.join()
    }
}
