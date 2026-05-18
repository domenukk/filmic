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
package co.dmnk.filmic.ui.controller.impl

import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CameraControllerImplTest {
    private val testDispatcher = StandardTestDispatcher()
    private val testScope = TestScope(testDispatcher)

    @Test
    fun startCamera_runCameraThrowsException_callsOnFatalError() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val testException = RuntimeException("Test Exception")
        coEvery { cameraSystem.runCamera() } throws testException

        var caughtError: Throwable? = null
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = { caughtError = it }
        )

        controller.startCamera()

        // Give coroutine time to run
        advanceUntilIdle()

        assertNotNull("onFatalError should be called", caughtError)
        assertEquals("Caught error should match test exception", testException, caughtError)
    }

    @Test
    fun startCamera_successfulRun() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = {}
        )

        controller.startCamera()
        advanceUntilIdle()

        coVerify(exactly = 1) { cameraSystem.runCamera() }
    }

    @Test
    fun tapToFocus_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = {}
        )

        controller.tapToFocus(10f, 20f)
        advanceUntilIdle()

        coVerify(exactly = 1) { cameraSystem.tapToFocus(10f, 20f) }
    }

    @Test
    fun setDisplayRotation_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = {}
        )

        controller.setDisplayRotation(DeviceRotation.Rotated90)
        advanceUntilIdle()

        coVerify(exactly = 1) { cameraSystem.setDeviceRotation(DeviceRotation.Rotated90) }
    }

    @Test
    fun setManualFocus_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = {}
        )

        controller.setManualFocus(0.5f)
        advanceUntilIdle()

        coVerify(exactly = 1) { cameraSystem.setManualFocus(0.5f) }
    }

    @Test
    fun setFilmRecipe_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = cameraSystem,
            coroutineContext = testDispatcher,
            onFatalError = {}
        )
        val recipe = mockk<uniffi.filmic_engine.FilmRecipe>(relaxed = true)

        controller.setFilmRecipe(recipe)
        advanceUntilIdle()

        coVerify(exactly = 1) { cameraSystem.setFilmRecipe(recipe) }
    }

    @Test
    fun cancelScope_cancelsCoroutineScope() = testScope.runTest {
        val controller = CameraControllerImpl(
            initializationDeferred = CompletableDeferred(Unit),
            captureUiState = MutableStateFlow(CaptureUiState.NotReady),
            cameraSystem = mockk(relaxed = true),
            coroutineContext = testDispatcher,
            onFatalError = {}
        )

        val job = controller.cancelScope()
        assertTrue(job.isCancelled)
    }
}
