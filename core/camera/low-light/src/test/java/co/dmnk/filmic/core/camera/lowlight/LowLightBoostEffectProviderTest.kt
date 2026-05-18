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
package co.dmnk.filmic.core.camera.lowlight

import android.hardware.camera2.TotalCaptureResult
import androidx.camera.core.CameraEffect
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class LowLightBoostEffectProviderTest {

    @Test
    fun createEffect_returnsCameraEffectInstanceAndTriggersCallbacks() {
        val cameraId = "0"
        val captureResults = MutableStateFlow<TotalCaptureResult?>(null)
        val coroutineScope: CoroutineScope = TestScope()
        var brightnessChangedCalledWith: Float? = null
        var errorCalledWith: Exception? = null

        val onBrightnessChanged: (Float) -> Unit = { brightnessChangedCalledWith = it }
        val onError: (Exception) -> Unit = { errorCalledWith = it }

        val expectedEffect: CameraEffect = mockk()

        val provider = object : LowLightBoostEffectProvider {
            override fun create(
                cameraId: String,
                captureResults: kotlinx.coroutines.flow.StateFlow<TotalCaptureResult?>,
                coroutineScope: CoroutineScope,
                onSceneBrightnessChanged: (Float) -> Unit,
                onLowLightBoostError: (Exception) -> Unit
            ): CameraEffect {
                onSceneBrightnessChanged(12.5f)
                onLowLightBoostError(RuntimeException("Low light error"))
                return expectedEffect
            }
        }

        val actualEffect = provider.create(
            cameraId = cameraId,
            captureResults = captureResults,
            coroutineScope = coroutineScope,
            onSceneBrightnessChanged = onBrightnessChanged,
            onLowLightBoostError = onError
        )

        assertSame(expectedEffect, actualEffect)
        assertEquals(12.5f, brightnessChangedCalledWith)
        assertEquals("Low light error", errorCalledWith?.message)
    }

    @Test
    fun verifyEffectProviderInvocation() {
        val cameraId = "1"
        val captureResults = MutableStateFlow<TotalCaptureResult?>(null)
        val coroutineScope: CoroutineScope = TestScope()
        val expectedEffect: CameraEffect = mockk()

        val provider: LowLightBoostEffectProvider = mockk()
        every {
            provider.create(
                cameraId = cameraId,
                captureResults = captureResults,
                coroutineScope = coroutineScope,
                onSceneBrightnessChanged = any(),
                onLowLightBoostError = any()
            )
        } returns expectedEffect

        val result = provider.create(
            cameraId = cameraId,
            captureResults = captureResults,
            coroutineScope = coroutineScope,
            onSceneBrightnessChanged = {},
            onLowLightBoostError = {}
        )

        assertSame(expectedEffect, result)
        verify(exactly = 1) {
            provider.create(
                cameraId = cameraId,
                captureResults = captureResults,
                coroutineScope = coroutineScope,
                onSceneBrightnessChanged = any(),
                onLowLightBoostError = any()
            )
        }
    }
}
