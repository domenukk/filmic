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

import android.content.ContentResolver
import android.net.Uri
import com.google.jetpackcamera.core.camera.CameraSystem
import com.google.jetpackcamera.core.camera.FilmicEngine
import com.google.jetpackcamera.core.camera.OnVideoRecordEvent
import com.google.jetpackcamera.data.media.MediaRepository
import com.google.jetpackcamera.model.CaptureEvent
import com.google.jetpackcamera.model.ExternalCaptureMode
import com.google.jetpackcamera.model.ImageCaptureEvent
import com.google.jetpackcamera.model.SaveLocation
import com.google.jetpackcamera.model.SaveMode
import com.google.jetpackcamera.model.VideoCaptureEvent
import com.google.jetpackcamera.ui.controller.ImageWellController
import com.google.jetpackcamera.ui.uistate.capture.TrackedCaptureUiState
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import io.mockk.mockkObject
import io.mockk.unmockkAll
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CaptureControllerImplTest {
    private val testDispatcher = StandardTestDispatcher()
    private val testScope = TestScope(testDispatcher)

    @Test
    fun captureImage_invokesTakePictureWithoutUri_andReturnsEmptyUri() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val imageWellController: ImageWellController = mockk(relaxed = true)
        val captureEvents = Channel<CaptureEvent>(Channel.UNLIMITED)
        val contentResolver: ContentResolver = mockk(relaxed = true)

        coEvery { cameraSystem.takePicture(any()) } returns Unit

        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mediaRepository,
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = {
                Pair(
                    com.google.jetpackcamera.model.SaveLocation.Default,
                    null
                )
            },
            captureEvents = captureEvents,
            imageWellController = imageWellController,
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.captureImage(contentResolver)

        // Give coroutine time to run
        testScheduler.advanceUntilIdle()

        // Verify cameraSystem.takePicture(onCaptureStarted) was called
        coVerify { cameraSystem.takePicture(any()) }

        // Verify that SingleImageSaved event was emitted with Uri.EMPTY
        val event = captureEvents.tryReceive().getOrNull()
        assertTrue("Event should be SingleImageSaved", event is ImageCaptureEvent.SingleImageSaved)
        assertEquals(
            "URI should be EMPTY",
            Uri.EMPTY,
            (event as ImageCaptureEvent.SingleImageSaved).capturedUri
        )
    }

    @Test
    fun captureZslImage_invokesTakeZslPictureWithoutUri_andReturnsEmptyUri() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val imageWellController: ImageWellController = mockk(relaxed = true)
        val captureEvents = Channel<CaptureEvent>(Channel.UNLIMITED)
        val contentResolver: ContentResolver = mockk(relaxed = true)

        coEvery { cameraSystem.takeZslPicture(any()) } returns Unit

        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mediaRepository,
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = {
                Pair(
                    com.google.jetpackcamera.model.SaveLocation.Default,
                    null
                )
            },
            captureEvents = captureEvents,
            imageWellController = imageWellController,
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.captureZslImage(contentResolver)

        // Give coroutine time to run
        testScheduler.advanceUntilIdle()

        // Verify cameraSystem.takeZslPicture was called
        coVerify { cameraSystem.takeZslPicture(any()) }

        // Verify that SingleImageSaved event was emitted with Uri.EMPTY
        val event = captureEvents.tryReceive().getOrNull()
        assertTrue("Event should be SingleImageSaved", event is ImageCaptureEvent.SingleImageSaved)
        assertEquals(
            "URI should be EMPTY",
            Uri.EMPTY,
            (event as ImageCaptureEvent.SingleImageSaved).capturedUri
        )
    }

    @Test
    fun captureHiResBurst_invokesFilmicEngine_andReturnsEmptyUri() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val imageWellController: ImageWellController = mockk(relaxed = true)
        val captureEvents = Channel<CaptureEvent>(Channel.UNLIMITED)
        val contentResolver: ContentResolver = mockk(relaxed = true)

        mockkObject(FilmicEngine)
        coEvery { FilmicEngine.captureHiResBurst(any()) } returns ByteArray(10) { 0 }

        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mediaRepository,
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = {
                Pair(
                    com.google.jetpackcamera.model.SaveLocation.Default,
                    null
                )
            },
            captureEvents = captureEvents,
            imageWellController = imageWellController,
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.captureHiResBurst(5, contentResolver)

        // Give coroutine time to run
        testScheduler.advanceUntilIdle()

        // Verify FilmicEngine.captureHiResBurst was called
        coVerify { FilmicEngine.captureHiResBurst(5) }

        // Verify that SingleImageSaved event was emitted with Uri.EMPTY
        val event = captureEvents.tryReceive().getOrNull()
        assertTrue("Event should be SingleImageSaved", event is ImageCaptureEvent.SingleImageSaved)
        assertEquals(
            "URI should be EMPTY",
            Uri.EMPTY,
            (event as ImageCaptureEvent.SingleImageSaved).capturedUri
        )

        unmockkAll()
    }

    @Test
    fun startVideoRecording_emitsVideoSavedEvent() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val captureEvents = Channel<CaptureEvent>(Channel.UNLIMITED)

        // Mock cameraSystem.startVideoRecording to invoke the callback with OnVideoRecorded
        coEvery { cameraSystem.startVideoRecording(any(), any()) } answers {
            val callback = secondArg<(OnVideoRecordEvent) -> Unit>()
            callback(OnVideoRecordEvent.OnVideoRecorded(mockk(relaxed = true)))
        }

        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = captureEvents,
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.startVideoRecording()
        testScheduler.advanceUntilIdle()

        coVerify { cameraSystem.startVideoRecording(any(), any()) }

        val event = captureEvents.tryReceive().getOrNull()
        assertTrue("Event should be VideoSaved", event is VideoCaptureEvent.VideoSaved)
    }

    @Test
    fun stopVideoRecording_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = Channel(Channel.UNLIMITED),
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.stopVideoRecording()
        testScheduler.advanceUntilIdle()

        coVerify { cameraSystem.stopVideoRecording() }
    }

    @Test
    fun setLockedRecording_updatesUiState() = testScope.runTest {
        val stateFlow = MutableStateFlow(TrackedCaptureUiState())
        val controller = CaptureControllerImpl(
            trackedCaptureUiState = stateFlow,
            cameraSystem = mockk(relaxed = true),
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = Channel(Channel.UNLIMITED),
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.setLockedRecording(true)
        assertTrue(stateFlow.value.isRecordingLocked)

        controller.setLockedRecording(false)
        assertTrue(!stateFlow.value.isRecordingLocked)
    }

    @Test
    fun setPaused_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = Channel(Channel.UNLIMITED),
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.setPaused(true)
        testScheduler.advanceUntilIdle()
        coVerify { cameraSystem.pauseVideoRecording() }

        controller.setPaused(false)
        testScheduler.advanceUntilIdle()
        coVerify { cameraSystem.resumeVideoRecording() }
    }

    @Test
    fun setAudioEnabled_invokesCameraSystem() = testScope.runTest {
        val cameraSystem: CameraSystem = mockk(relaxed = true)
        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = cameraSystem,
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = Channel(Channel.UNLIMITED),
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        controller.setAudioEnabled(true)
        testScheduler.advanceUntilIdle()
        coVerify { cameraSystem.setAudioEnabled(true) }

        controller.setAudioEnabled(false)
        testScheduler.advanceUntilIdle()
        coVerify { cameraSystem.setAudioEnabled(false) }
    }

    @Test
    fun cancelScope_cancelsCoroutineScope() = testScope.runTest {
        val controller = CaptureControllerImpl(
            trackedCaptureUiState = MutableStateFlow(TrackedCaptureUiState()),
            cameraSystem = mockk(relaxed = true),
            mediaRepository = mockk(relaxed = true),
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) },
            captureEvents = Channel(Channel.UNLIMITED),
            imageWellController = mockk(relaxed = true),
            snackBarController = null,
            coroutineContext = testDispatcher
        )

        val job = controller.cancelScope()
        assertTrue(job.isCancelled)
    }
}
