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

import android.hardware.camera2.CameraCharacteristics
import androidx.camera.lifecycle.ProcessCameraProvider
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.settings.model.CameraConstraints
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ConcurrentCameraSessionTest {

    @org.junit.Before
    fun setUp() {
        io.mockk.mockkStatic("co.dmnk.filmic.core.camera.CameraExtKt")
        io.mockk.mockkStatic("co.dmnk.filmic.core.camera.CameraSessionKt")
        io.mockk.mockkStatic("co.dmnk.filmic.core.camera.CoroutineCameraProviderKt")
        io.mockk.mockkStatic("androidx.camera.camera2.interop.Camera2CameraInfo")
        io.mockk.mockkStatic("androidx.camera.camera2.interop.Camera2CameraControl")
    }

    @org.junit.After
    fun tearDown() {
        io.mockk.unmockkAll()
    }

    @Test
    fun testRunConcurrentCameraSession_callsProvider() = runBlocking {
        val mockProvider = mockk<ProcessCameraProvider>(relaxed = true)

        val transientSettingsFlow = MutableStateFlow<TransientSessionSettings?>(
            TransientSessionSettings(
                isAudioEnabled = true,
                deviceRotation = DeviceRotation.Natural,
                flashMode = FlashMode.OFF,
                primaryLensFacing = LensFacing.BACK,
                zoomRatios = emptyMap(),
                testPattern = TestPattern.Off
            )
        )

        val mockCtx = mockk<CameraSessionContext>(relaxed = true) {
            every { cameraProvider } returns mockProvider
            every { transientSettings } returns transientSettingsFlow
        }

        val primaryCameraInfo = mockk<androidx.camera.core.impl.CameraInfoInternal>(relaxed = true)
        val secondaryCameraInfo =
            mockk<androidx.camera.core.impl.CameraInfoInternal>(relaxed = true)

        every { primaryCameraInfo.appLensFacing } returns LensFacing.BACK
        every { secondaryCameraInfo.appLensFacing } returns LensFacing.FRONT

        val mockCamera2CameraInfo =
            mockk<androidx.camera.camera2.interop.Camera2CameraInfo>(relaxed = true)
        every {
            androidx.camera.camera2.interop.Camera2CameraInfo.from(any())
        } returns mockCamera2CameraInfo
        every {
            mockCamera2CameraInfo.getCameraCharacteristic(
                CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT1
            )
        } returns 21
        every {
            mockCamera2CameraInfo.getCameraCharacteristic(
                CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT2
            )
        } returns 17

        val mockCamera2CameraControl =
            mockk<androidx.camera.camera2.interop.Camera2CameraControl>(relaxed = true)
        every {
            androidx.camera.camera2.interop.Camera2CameraControl.from(any())
        } returns mockCamera2CameraControl

        every {
            with(mockCtx) {
                createUseCaseGroup(
                    any(), any(), any(), any(), any(), any(), any(), any(), any()
                )
            }
        } returns mockk(relaxed = true)
        every {
            createVideoUseCase(any(), any(), any(), any(), any(), any(), any())
        } returns mockk(relaxed = true)

        val mockSettings = PerpetualSessionSettings.ConcurrentCamera(
            primaryCameraInfo = primaryCameraInfo,
            secondaryCameraInfo = secondaryCameraInfo,
            aspectRatio = AspectRatio.THREE_FOUR
        )
        val mockConstraints = mockk<CameraConstraints>(relaxed = true)

        // Mock getCameraInfo to return one of our mock infos
        every { mockProvider.getCameraInfo(any()) } returns primaryCameraInfo

        val mockConcurrentCamera = mockk<androidx.camera.core.ConcurrentCamera>(relaxed = true)
        val mockPrimaryCamera = mockk<androidx.camera.core.Camera>(relaxed = true) {
            every { cameraInfo } returns primaryCameraInfo
        }
        every { mockConcurrentCamera.cameras } returns listOf(mockPrimaryCamera)

        io.mockk.coEvery {
            mockProvider.runWithConcurrent<Any>(
                any<
                    List<
                        Pair<
                            androidx.camera.core.CameraSelector,
                            androidx.camera.core.CompositionSettings
                            >
                        >
                    >(),
                any<androidx.camera.core.UseCaseGroup>(),
                any<
                    suspend kotlinx.coroutines.CoroutineScope.(
                        androidx.camera.core.ConcurrentCamera
                    ) -> Any
                    >()
            )
        } returns mockk(relaxed = true)

        with(mockCtx) { runConcurrentCameraSession(mockSettings, mockConstraints) }

        // Verify that the provider was used to get camera info for use case creation
        verify { mockProvider.getCameraInfo(any()) }
        // Verify runWithConcurrent was called
        coVerify { mockProvider.runWithConcurrent(any(), any(), any()) }
    }
}
