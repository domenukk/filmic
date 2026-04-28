package com.google.jetpackcamera.ui.controller.impl

import android.content.ContentResolver
import android.net.Uri
import com.google.jetpackcamera.core.camera.CameraSystem
import com.google.jetpackcamera.data.media.MediaRepository
import com.google.jetpackcamera.model.CaptureEvent
import com.google.jetpackcamera.model.ExternalCaptureMode
import com.google.jetpackcamera.model.ImageCaptureEvent
import com.google.jetpackcamera.model.SaveMode
import com.google.jetpackcamera.ui.controller.ImageWellController
import com.google.jetpackcamera.ui.uistate.capture.TrackedCaptureUiState
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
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
            externalCapturesCallback = { Pair(com.google.jetpackcamera.model.SaveLocation.Default, null) },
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
        assertEquals("URI should be EMPTY", Uri.EMPTY, (event as ImageCaptureEvent.SingleImageSaved).capturedUri)
    }
}
