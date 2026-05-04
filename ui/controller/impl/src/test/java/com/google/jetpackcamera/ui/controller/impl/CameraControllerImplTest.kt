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
package com.google.jetpackcamera.ui.controller.impl

import com.google.jetpackcamera.core.camera.CameraSystem
import com.google.jetpackcamera.ui.uistate.capture.compound.CaptureUiState
import io.mockk.coEvery
import io.mockk.mockk
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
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
        testScheduler.advanceUntilIdle()

        assertNotNull("onFatalError should be called", caughtError)
        assertEquals("Caught error should match test exception", testException, caughtError)
    }
}
