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
package co.dmnk.filmic.ui.controller

import android.content.ContentResolver
import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.SaveMode
import co.dmnk.filmic.ui.controller.impl.CaptureControllerImpl
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.verify
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class CaptureControllerTest {

    init {
        System.setProperty("skip_native_lib_load", "true")
    }

    @Before
    fun setUp() {
        mockkStatic(android.util.Log::class)
        every { android.util.Log.d(any(), any()) } answers {
            println("Log.d: ${args[0]}: ${args[1]}")
            0
        }
        every { android.util.Log.d(any(), any(), any()) } answers {
            println("Log.d: ${args[0]}: ${args[1]}")
            (args[2] as? Throwable)?.printStackTrace()
            0
        }
        every { android.util.Log.v(any(), any()) } answers {
            println("Log.v: ${args[0]}: ${args[1]}")
            0
        }
        every { android.util.Log.v(any(), any(), any()) } answers {
            println("Log.v: ${args[0]}: ${args[1]}")
            (args[2] as? Throwable)?.printStackTrace()
            0
        }
        every { android.util.Log.e(any(), any()) } answers {
            println("Log.e: ${args[0]}: ${args[1]}")
            0
        }
        every { android.util.Log.e(any(), any(), any()) } answers {
            println("Log.e: ${args[0]}: ${args[1]}")
            (args[2] as? Throwable)?.printStackTrace()
            0
        }
        every { android.util.Log.w(any(), any() as String) } answers {
            println("Log.w: ${args[0]}: ${args[1]}")
            0
        }
        every { android.util.Log.i(any(), any()) } returns 0
        every { android.util.Log.v(any(), any()) } returns 0

        mockkStatic(android.os.Trace::class)
        every { android.os.Trace.beginAsyncSection(any(), any()) } returns Unit
        every { android.os.Trace.endAsyncSection(any(), any()) } returns Unit
    }

    private val trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState())
    private val cameraSystem = mockk<CameraSystem>(relaxed = true)
    private val mediaRepository = mockk<MediaRepository>(relaxed = true)
    private val imageWellController = mockk<ImageWellController>(relaxed = true)
    private val snackBarController = mockk<SnackBarController>(relaxed = true)
    private val captureEvents =
        Channel<co.dmnk.filmic.model.CaptureEvent>(capacity = Channel.UNLIMITED)

    private fun kotlinx.coroutines.test.TestScope.createController(
        saveMode: SaveMode = SaveMode.Immediate,
        externalCaptureMode: ExternalCaptureMode = ExternalCaptureMode.Standard
    ) = CaptureControllerImpl(
        trackedCaptureUiState = trackedCaptureUiState,
        cameraSystem = cameraSystem,
        mediaRepository = mediaRepository,
        saveMode = saveMode,
        externalCaptureMode = externalCaptureMode,
        externalCapturesCallback = { SaveLocation.Default to null },
        captureEvents = captureEvents,
        imageWellController = imageWellController,
        snackBarController = snackBarController,
        coroutineContext = kotlinx.coroutines.test.UnconfinedTestDispatcher(testScheduler)
    )

    @Test
    fun captureImage_callsCameraSystem() = runTest {
        val controller = createController()
        val mockContentResolver = mockk<ContentResolver>()

        controller.captureImage(mockContentResolver)
        advanceUntilIdle()

        coVerify { cameraSystem.takePicture(eq(mockContentResolver), eq(SaveLocation.Default), any()) }
    }

    @Test
    fun captureZslImage_callsCameraSystem() = runTest {
        val controller = createController()
        val mockContentResolver = mockk<ContentResolver>()

        controller.captureZslImage(mockContentResolver)
        advanceUntilIdle()

        coVerify { cameraSystem.takeZslPicture(any()) }
    }

    @Test
    fun captureHiResBurst_callsFilmicEngine() = runTest {
        io.mockk.mockkObject(co.dmnk.filmic.core.camera.FilmicEngine)
        io.mockk.every {
            co.dmnk.filmic.core.camera.FilmicEngine.captureHiResBurst(any())
        } returns byteArrayOf(1, 2, 3)

        val controller = createController()
        val mockContentResolver = mockk<ContentResolver>()

        controller.captureHiResBurst(5, mockContentResolver)
        advanceUntilIdle()

        io.mockk.verify { co.dmnk.filmic.core.camera.FilmicEngine.captureHiResBurst(5) }
        io.mockk.unmockkObject(co.dmnk.filmic.core.camera.FilmicEngine)
    }

    @Test
    fun startVideoRecording_callsCameraSystem() = runTest {
        val controller = createController()

        controller.startVideoRecording()
        advanceUntilIdle()

        coVerify { cameraSystem.startVideoRecording(any(), any()) }
    }

    @Test
    fun stopVideoRecording_callsCameraSystem() = runTest {
        val controller = createController()

        controller.stopVideoRecording()
        advanceUntilIdle()

        coVerify { cameraSystem.stopVideoRecording() }
    }

    @Test
    fun setPaused_true_callsCameraSystem() = runTest {
        val controller = createController()

        controller.setPaused(true)
        advanceUntilIdle()

        coVerify { cameraSystem.pauseVideoRecording() }
    }

    @Test
    fun setPaused_false_callsCameraSystem() = runTest {
        val controller = createController()

        controller.setPaused(false)
        advanceUntilIdle()

        coVerify { cameraSystem.resumeVideoRecording() }
    }
}
