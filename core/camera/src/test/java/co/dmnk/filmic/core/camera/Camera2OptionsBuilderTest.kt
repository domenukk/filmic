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
package co.dmnk.filmic.core.camera

import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.os.Build
import androidx.camera.camera2.interop.Camera2CameraControl
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.CaptureRequestOptions
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.TestPattern
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@ExperimentalCamera2Interop
@RunWith(RobolectricTestRunner::class)
@Config(minSdk = Build.VERSION_CODES.P)
class Camera2OptionsBuilderTest {

    @Before
    fun setUp() {
        mockkStatic("androidx.camera.camera2.interop.Camera2CameraControl")
        mockkStatic("androidx.camera.camera2.interop.Camera2CameraInfo")
        val mockCamera2Info = mockk<Camera2CameraInfo>(relaxed = true)
        every { Camera2CameraInfo.from(any()) } returns mockCamera2Info
        every { mockCamera2Info.getCameraCharacteristic<Any>(any()) } returns null
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun verify_updateCamera2RequestOptions_setsBaseDisableFlags() = runBlocking {
        val mockCamera = mockk<Camera>(relaxed = true)
        val mockControl = mockk<Camera2CameraControl>(relaxed = true)
        every { Camera2CameraControl.from(any()) } returns mockControl

        val mockContext = mockk<CameraSessionContext>(relaxed = true)
        val optionsBuilder = CaptureRequestOptions.Builder()

        val transientSettings = TransientSessionSettings(
            isAudioEnabled = true,
            deviceRotation = DeviceRotation.Natural,
            flashMode = FlashMode.OFF,
            primaryLensFacing = LensFacing.BACK,
            zoomRatios = emptyMap(),
            testPattern = TestPattern.Off
        )

        updateCamera2RequestOptions(
            ctx = mockContext,
            camera = mockCamera,
            cameraConstraints = null,
            prevTransientSettings = null,
            newTransientSettings = transientSettings,
            sessionSettings = null,
            optionsBuilder = optionsBuilder
        )

        val options = optionsBuilder.build()
        assertEquals(
            CaptureRequest.NOISE_REDUCTION_MODE_OFF,
            options.getCaptureRequestOption(CaptureRequest.NOISE_REDUCTION_MODE)
        )
        assertEquals(
            CaptureRequest.EDGE_MODE_OFF,
            options.getCaptureRequestOption(CaptureRequest.EDGE_MODE)
        )
        assertEquals(
            CaptureRequest.TONEMAP_MODE_FAST,
            options.getCaptureRequestOption(CaptureRequest.TONEMAP_MODE)
        )
        assertEquals(
            CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE_OFF,
            options.getCaptureRequestOption(CaptureRequest.COLOR_CORRECTION_ABERRATION_MODE)
        )
        assertEquals(
            CaptureRequest.DISTORTION_CORRECTION_MODE_OFF,
            options.getCaptureRequestOption(CaptureRequest.DISTORTION_CORRECTION_MODE)
        )

        verify { mockControl.setCaptureRequestOptions(any()) }
    }

    @Test
    fun verify_updateCamera2RequestOptions_manualFocusDistance() = runBlocking {
        val mockCamera = mockk<Camera>(relaxed = true)
        val mockControl = mockk<Camera2CameraControl>(relaxed = true)
        every { Camera2CameraControl.from(any()) } returns mockControl

        val mockContext = mockk<CameraSessionContext>(relaxed = true)
        val optionsBuilder = CaptureRequestOptions.Builder()

        val transientSettings = TransientSessionSettings(
            isAudioEnabled = true,
            deviceRotation = DeviceRotation.Natural,
            flashMode = FlashMode.OFF,
            primaryLensFacing = LensFacing.BACK,
            zoomRatios = emptyMap(),
            testPattern = TestPattern.Off,
            manualFocusDistance = 50f
        )

        updateCamera2RequestOptions(
            ctx = mockContext,
            camera = mockCamera,
            cameraConstraints = null,
            prevTransientSettings = null,
            newTransientSettings = transientSettings,
            sessionSettings = null,
            optionsBuilder = optionsBuilder
        )

        val options = optionsBuilder.build()
        assertEquals(
            CameraMetadata.CONTROL_AF_MODE_OFF,
            options.getCaptureRequestOption(CaptureRequest.CONTROL_AF_MODE)
        )
        assertEquals(
            5.0f,
            options.getCaptureRequestOption(CaptureRequest.LENS_FOCUS_DISTANCE)
        )
    }

    @Test
    fun verify_updateCamera2RequestOptions_testPattern() = runBlocking {
        val mockCamera = mockk<Camera>(relaxed = true)
        val mockControl = mockk<Camera2CameraControl>(relaxed = true)
        every { Camera2CameraControl.from(any()) } returns mockControl

        val mockContext = mockk<CameraSessionContext>(relaxed = true)
        val optionsBuilder = CaptureRequestOptions.Builder()

        val transientSettings = TransientSessionSettings(
            isAudioEnabled = true,
            deviceRotation = DeviceRotation.Natural,
            flashMode = FlashMode.OFF,
            primaryLensFacing = LensFacing.BACK,
            zoomRatios = emptyMap(),
            testPattern = TestPattern.ColorBars
        )

        updateCamera2RequestOptions(
            ctx = mockContext,
            camera = mockCamera,
            cameraConstraints = null,
            prevTransientSettings = null,
            newTransientSettings = transientSettings,
            sessionSettings = null,
            optionsBuilder = optionsBuilder
        )

        val options = optionsBuilder.build()
        assertEquals(
            CameraMetadata.SENSOR_TEST_PATTERN_MODE_COLOR_BARS,
            options.getCaptureRequestOption(CaptureRequest.SENSOR_TEST_PATTERN_MODE)
        )
    }
}
