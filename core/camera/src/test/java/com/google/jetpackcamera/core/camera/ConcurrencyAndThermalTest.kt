package com.google.jetpackcamera.core.camera

import android.app.Application
import android.content.Context
import android.os.PowerManager
import androidx.test.core.app.ApplicationProvider
import androidx.camera.core.ImageCapture
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.Shadows
import com.google.common.truth.Truth.assertThat
import com.google.jetpackcamera.core.common.testing.FakeFilePathGenerator
import com.google.jetpackcamera.settings.SettableConstraintsRepositoryImpl
import com.google.jetpackcamera.settings.model.DEFAULT_CAMERA_APP_SETTINGS
import io.mockk.mockkObject
import io.mockk.unmockkObject
import io.mockk.verify
import io.mockk.coVerify
import io.mockk.every
import io.mockk.slot
import io.mockk.mockk
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.launch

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
            constraintsRepository = SettableConstraintsRepositoryImpl(),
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
    fun testTakePicture_dispatchesRawFrame_onDefaultDispatcher() = runTest {
        mockkObject(FilmicEngine)
        every { FilmicEngine.dispatchRawFrame(any()) } returns Unit

        val app = ApplicationProvider.getApplicationContext<Application>()
        val testDispatcher = StandardTestDispatcher(testScheduler)

        val cameraSystem = CameraXCameraSystem(
            application = app,
            defaultDispatcher = testDispatcher,
            iODispatcher = testDispatcher,
            constraintsRepository = SettableConstraintsRepositoryImpl(),
            availabilityCheckers = emptyMap(),
            effectProviders = emptyMap(),
            imagePostProcessors = emptyMap(),
            filePathGenerator = FakeFilePathGenerator()
        )

        val imageCaptureMock = mockk<ImageCapture>()
        val imageProxyMock = mockk<androidx.camera.core.ImageProxy>()
        val hardwareBufferMock = mockk<android.hardware.HardwareBuffer>(relaxed = true)
        val imageMock = mockk<android.media.Image>()

        every { imageProxyMock.image } returns imageMock
        every { imageMock.hardwareBuffer } returns hardwareBufferMock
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

        // Set imageCaptureUseCase via reflection
        val field = CameraXCameraSystem::class.java.getDeclaredField("imageCaptureUseCase")
        field.isAccessible = true
        field.set(cameraSystem, imageCaptureMock)

        cameraSystem.takePicture {}
        
        advanceUntilIdle()

        verify { FilmicEngine.dispatchRawFrame(hardwareBufferMock) }
        verify { hardwareBufferMock.close() }

        unmockkObject(FilmicEngine)
    }
}