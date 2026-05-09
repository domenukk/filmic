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

import android.app.Application
import android.content.Context
import android.os.Environment
import android.os.PowerManager
import androidx.camera.core.ImageCapture
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.core.common.testing.FakeFilePathGenerator
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkObject
import io.mockk.unmockkObject
import io.mockk.verify
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowStatFs

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29])
class ConcurrencyAndThermalTest {

    @Test
    fun testPowerManager_thermalStatusSevere_throttlesShaders() = runTest {
        mockkObject(FilmicEngine)
        every { FilmicEngine.setThermalThrottling(any()) } returns Unit

        val app = ApplicationProvider.getApplicationContext<Application>()
        val pm = app.getSystemService(Context.POWER_SERVICE) as PowerManager
        val shadowPm = Shadows.shadowOf(pm)

        val testDispatcher = StandardTestDispatcher(testScheduler)

        val cameraSystem = CameraXCameraSystem(
            application = app,
            defaultDispatcher = testDispatcher,
            iODispatcher = testDispatcher,
            availabilityCheckers = emptyMap(),
            effectProviders = emptyMap(),
            imagePostProcessors = emptyMap(),
            filePathGenerator = FakeFilePathGenerator()
        )

        val job = launch {
            cameraSystem.runCamera()
        }

        advanceUntilIdle()

        // Trigger severe thermal status
        shadowPm.setCurrentThermalStatus(PowerManager.THERMAL_STATUS_SEVERE)
        advanceUntilIdle()
        verify { FilmicEngine.setThermalThrottling(true) }

        // Trigger light thermal status
        shadowPm.setCurrentThermalStatus(PowerManager.THERMAL_STATUS_LIGHT)
        advanceUntilIdle()
        verify { FilmicEngine.setThermalThrottling(false) }

        job.cancel()
        unmockkObject(FilmicEngine)
    }

    @Test
    fun testTakePicture_pushesToMemoryQueue() = runTest {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val testDispatcher = StandardTestDispatcher(testScheduler)

        val cameraSystem = CameraXCameraSystem(
            application = app,
            defaultDispatcher = testDispatcher,
            iODispatcher = testDispatcher,
            availabilityCheckers = emptyMap(),
            effectProviders = emptyMap(),
            imagePostProcessors = emptyMap(),
            filePathGenerator = FakeFilePathGenerator()
        )

        val imageCaptureMock = mockk<ImageCapture>()
        val imageProxyMock = mockk<androidx.camera.core.ImageProxy>()
        val planeProxyMock = mockk<androidx.camera.core.ImageProxy.PlaneProxy>()
        val byteBuffer = java.nio.ByteBuffer.allocateDirect(1024)

        every { imageProxyMock.width } returns 1920
        every { imageProxyMock.height } returns 1080
        every { imageProxyMock.planes } returns arrayOf(planeProxyMock)
        every { planeProxyMock.buffer } returns byteBuffer
        every { imageProxyMock.close() } returns Unit

        every {
            imageCaptureMock.takePicture(
                any<java.util.concurrent.Executor>(),
                any<ImageCapture.OnImageCapturedCallback>()
            )
        } answers {
            val callback = it.invocation.args[1] as ImageCapture.OnImageCapturedCallback
            callback.onCaptureSuccess(imageProxyMock)
        }

        // Set imageCaptureUseCase via reflection FIRST
        val field = CameraXCameraSystem::class.java.getDeclaredField("imageCaptureUseCase")
        field.isAccessible = true
        field.set(cameraSystem, imageCaptureMock)

        val cameraJob = launch { cameraSystem.runCamera() }
        advanceUntilIdle()

        ShadowStatFs.registerStats(
            Environment.getDataDirectory().path,
            10,
            100_000_000,
            100_000_000
        )
        co.dmnk.filmic.core.camera.service.RawProcessingService.memoryQueue.clear()

        val takePicJob = launch(kotlinx.coroutines.Dispatchers.Default) {
            cameraSystem.takePicture {}
        }

        var retries = 0
        while (!takePicJob.isCompleted && retries < 1000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        advanceUntilIdle()

        assert(co.dmnk.filmic.core.camera.service.RawProcessingService.memoryQueue.size == 1)
        val frame = co.dmnk.filmic.core.camera.service.RawProcessingService.memoryQueue.poll()
        assert(frame?.width == 1920)
        assert(frame?.height == 1080)

        verify { imageProxyMock.close() }
        cameraJob.cancel()
    }
}
