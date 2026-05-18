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

import android.os.Build
import androidx.camera.camera2.interop.Camera2CameraControl
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import androidx.camera.core.CameraInfo
import androidx.camera.core.CameraSelector
import androidx.camera.core.UseCaseGroup
import androidx.camera.lifecycle.ProcessCameraProvider
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.CameraConstraints
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@ExperimentalCamera2Interop
@RunWith(RobolectricTestRunner::class)
@Config(minSdk = Build.VERSION_CODES.P)
class CameraSessionTest {

    @Before
    fun setUp() {
        mockkStatic("co.dmnk.filmic.core.camera.CameraExtKt")
        mockkStatic("co.dmnk.filmic.core.camera.UseCaseGroupBuilderKt")
        mockkStatic("co.dmnk.filmic.core.camera.CoroutineCameraProviderKt")
        mockkStatic("androidx.camera.camera2.interop.Camera2CameraInfo")
        mockkStatic("androidx.camera.camera2.interop.Camera2CameraControl")
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun verify_runSingleCameraSession_lifecycleAndExecution() = kotlinx.coroutines.test.runTest {
        val mockCameraInfo = mockk<CameraInfo>(relaxed = true)
        val mockCamera2Info = mockk<Camera2CameraInfo>(relaxed = true) {
            every { cameraId } returns "0"
        }
        every { Camera2CameraInfo.from(any()) } returns mockCamera2Info

        val mockCameraControl = mockk<Camera2CameraControl>(relaxed = true)
        every { Camera2CameraControl.from(any()) } returns mockCameraControl

        val mockProvider = mockk<ProcessCameraProvider>(relaxed = true) {
            every { getCameraInfo(any()) } returns mockCameraInfo
        }

        coEvery {
            mockProvider.runWith<Unit>(
                any<CameraSelector>(),
                any<UseCaseGroup>(),
                any<suspend CoroutineScope.(Camera) -> Unit>()
            )
        } returns Unit

        every {
            createVideoUseCase(any(), any(), any(), any(), any(), any(), any())
        } returns mockk(relaxed = true)

        every {
            createUseCaseGroup(
                any(), any(), any(), any(), any(), any(), any(), any(), any(), any(), any()
            )
        } returns mockk(relaxed = true)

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

        val mockContext = CameraSessionContext(
            context = mockk(relaxed = true),
            cameraProvider = mockProvider,
            backgroundDispatcher = Dispatchers.Default,
            screenFlashEvents = mockk(relaxed = true),
            filePathGenerator = mockk(relaxed = true),
            focusMeteringEvents = mockk(relaxed = true),
            videoCaptureControlEvents = mockk(relaxed = true),
            imageCaptureEvents = mockk(relaxed = true),
            currentCameraState = MutableStateFlow(CameraState()),
            surfaceRequests = MutableStateFlow(null),
            transientSettings = transientSettingsFlow,
            histogramData = MutableStateFlow(null)
        )

        val singleCameraSettings = PerpetualSessionSettings.SingleCamera(
            aspectRatio = AspectRatio.NINE_SIXTEEN,
            captureMode = CaptureMode.STANDARD,
            streamConfig = StreamConfig.MULTI_STREAM,
            targetFrameRate = 30,
            stabilizationMode = StabilizationMode.ON,
            dynamicRange = DynamicRange.SDR,
            videoQuality = VideoQuality.FHD,
            imageFormat = ImageOutputFormat.JPEG,
            lowLightBoostPriority = LowLightBoostPriority.PRIORITIZE_AE_MODE
        )

        val constraints = CameraConstraints(
            supportedStabilizationModes = setOf(StabilizationMode.ON),
            supportedFixedFrameRates = setOf(30),
            supportedDynamicRanges = setOf(DynamicRange.SDR),
            supportedVideoQualitiesMap = mapOf(DynamicRange.SDR to listOf(VideoQuality.FHD)),
            supportedImageFormatsMap =
            mapOf(StreamConfig.MULTI_STREAM to setOf(ImageOutputFormat.JPEG)),
            supportedIlluminants = emptySet(),
            supportedFlashModes = setOf(FlashMode.OFF),
            supportedZoomRange = android.util.Range(1f, 8f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = setOf(TestPattern.Off)
        )

        val job = launch(kotlinx.coroutines.test.UnconfinedTestDispatcher(testScheduler)) {
            mockContext.runSingleCameraSession(singleCameraSettings, constraints)
        }

        testScheduler.advanceUntilIdle()

        verify { mockProvider.getCameraInfo(any()) }
        verify { mockProvider.unbindAll() }
        coVerify {
            mockProvider.runWith<Unit>(
                any<CameraSelector>(),
                any<UseCaseGroup>(),
                any<suspend CoroutineScope.(Camera) -> Unit>()
            )
        }

        job.cancel()
    }
}
