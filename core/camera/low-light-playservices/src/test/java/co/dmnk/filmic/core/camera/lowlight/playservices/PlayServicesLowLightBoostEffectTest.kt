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

import android.os.Build
import androidx.camera.core.CameraEffect
import com.google.android.gms.cameralowlight.LowLightBoostClient
import io.mockk.mockk
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.R])
class PlayServicesLowLightBoostEffectTest {

    @Test
    fun verify_effectConfiguration() {
        val mockClient = mockk<LowLightBoostClient>(relaxed = true)
        val scope = CoroutineScope(Dispatchers.Unconfined)
        val captureResults = MutableStateFlow(null)

        val effect = PlayServicesLowLightBoostEffect(
            cameraId = "0",
            lowLightBoostClient = mockClient,
            captureResults = captureResults,
            coroutineScope = scope
        )

        val expectedTargets = CameraEffect.PREVIEW or
            CameraEffect.IMAGE_CAPTURE or
            CameraEffect.VIDEO_CAPTURE

        assertEquals(expectedTargets, effect.targets)
        assertTrue(effect.surfaceProcessor is PlayServicesLowLightBoostSurfaceProcessor)
    }
}
