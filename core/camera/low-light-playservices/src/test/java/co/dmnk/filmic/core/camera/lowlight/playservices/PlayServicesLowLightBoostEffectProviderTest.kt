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
package co.dmnk.filmic.core.camera.lowlight.playservices

import android.content.Context
import android.os.Build
import com.google.android.gms.cameralowlight.LowLightBoost
import com.google.android.gms.cameralowlight.LowLightBoostClient
import com.google.android.gms.cameralowlight.LowLightBoostSession
import com.google.android.gms.cameralowlight.SceneDetectorCallback
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.R])
class PlayServicesLowLightBoostEffectProviderTest {

    private lateinit var context: Context
    private lateinit var lowLightBoostClient: LowLightBoostClient
    private lateinit var effectProvider: PlayServicesLowLightBoostEffectProvider

    @Before
    fun setUp() {
        context = mockk(relaxed = true)
        lowLightBoostClient = mockk(relaxed = true)

        mockkStatic(LowLightBoost::class)
        every { LowLightBoost.getClient(context) } returns lowLightBoostClient

        effectProvider = PlayServicesLowLightBoostEffectProvider(context)
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun verify_create_returnsCameraEffectAndPlumbsCallbacks() {
        var brightnessChangedValue: Float? = null
        var errorReceived: Exception? = null

        val effect = effectProvider.create(
            cameraId = "0",
            captureResults = MutableStateFlow(null),
            coroutineScope = CoroutineScope(Dispatchers.Unconfined),
            onSceneBrightnessChanged = { brightnessChangedValue = it },
            onLowLightBoostError = { errorReceived = it }
        )

        assertNotNull(effect)
        assertTrue(effect is PlayServicesLowLightBoostEffect)
        verify { LowLightBoost.getClient(context) }

        val processor = effect.surfaceProcessor as PlayServicesLowLightBoostSurfaceProcessor

        // Verify SceneDetectorCallback plumbing
        val callbackField = PlayServicesLowLightBoostSurfaceProcessor::class.java
            .getDeclaredField("sceneDetectorCallback")
        callbackField.isAccessible = true
        val sceneDetectorCallback = callbackField.get(processor) as SceneDetectorCallback

        val mockSession = mockk<LowLightBoostSession>(relaxed = true)
        sceneDetectorCallback.onSceneBrightnessChanged(mockSession, 3.5f)
        assertEquals(3.5f, brightnessChangedValue)

        // Verify Error callback plumbing
        val errorCallbackField = PlayServicesLowLightBoostSurfaceProcessor::class.java
            .getDeclaredField("onLowLightBoostErrorCallback")
        errorCallbackField.isAccessible = true
        @Suppress("UNCHECKED_CAST")
        val errorCallback = errorCallbackField.get(processor) as (Exception) -> Unit

        val expectedError = RuntimeException("Low light boost failure")
        errorCallback(expectedError)
        assertEquals(expectedError, errorReceived)
    }
}
