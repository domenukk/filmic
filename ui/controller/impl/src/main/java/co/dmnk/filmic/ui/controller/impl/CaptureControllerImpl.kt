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

import android.content.ContentResolver
import android.util.Log
import androidx.tracing.traceAsync
import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.core.camera.OnVideoRecordEvent
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.model.CaptureEvent
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.ImageCaptureEvent
import co.dmnk.filmic.model.IntProgress
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.SaveMode
import co.dmnk.filmic.model.VideoCaptureEvent
import co.dmnk.filmic.ui.components.capture.IMAGE_CAPTURE_EXTERNAL_UNSUPPORTED_TAG
import co.dmnk.filmic.ui.components.capture.IMAGE_CAPTURE_FAILURE_TAG
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_EXTERNAL_UNSUPPORTED_TAG
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_FAILURE_TAG
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_SUCCESS_TAG
import co.dmnk.filmic.ui.controller.CaptureController
import co.dmnk.filmic.ui.controller.ImageWellController
import co.dmnk.filmic.ui.controller.SnackBarController
import co.dmnk.filmic.ui.controller.impl.Utils.nextSaveLocation
import co.dmnk.filmic.ui.controller.impl.Utils.postCurrentMediaToMediaRepository
import co.dmnk.filmic.ui.uistate.SnackbarData
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import kotlin.coroutines.CoroutineContext
import kotlinx.atomicfu.atomic
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch

private const val TAG = "CaptureButtonControllerImpl"

private const val IMAGE_CAPTURE_TRACE = "JCA Image Capture"

/**
 * Implementation of [CaptureController] that interacts with [CameraSystem] and [MediaRepository].
 *
 * @param trackedCaptureUiState State for tracking UI changes during capture.
 * @param cameraSystem The camera system to perform capture operations.
 * @param mediaRepository Repository for managing captured media.
 * @param saveMode Mode for saving captured media.
 * @param externalCaptureMode Mode for external capture requests.
 * @param externalCapturesCallback Callback for getting external capture information.
 * @property captureEvents Channel for sending capture-related events.
 * @param captureScreenController Controller for UI-related capture screen actions.
 * @param snackBarController Controller for showing snackbars.
 * @param coroutineContext The [CoroutineContext] for launching coroutines.
 */
class CaptureControllerImpl(
    private val trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState>,
    private val cameraSystem: CameraSystem,
    private val mediaRepository: MediaRepository,
    private val saveMode: SaveMode,
    private val externalCaptureMode: ExternalCaptureMode,
    private val externalCapturesCallback: () -> Pair<SaveLocation, IntProgress?>,
    override val captureEvents: Channel<CaptureEvent>,
    private val imageWellController: ImageWellController,
    private val snackBarController: SnackBarController?,
    coroutineContext: CoroutineContext
) : CaptureController {

    private val traceCookie = atomic(0)
    private val videoCaptureStartedCount = atomic(0)
    private val captureInProgressCount = atomic(0)
    private var recordingJob: Job? = null
    private val job = Job(parent = coroutineContext[Job])
    private val scope = CoroutineScope(coroutineContext + job)

    override val isCapturing: Boolean
        get() = captureInProgressCount.value > 0

    override fun captureImage(contentResolver: ContentResolver) {
        if (externalCaptureMode == ExternalCaptureMode.VideoCapture) {
            snackBarController?.addSnackBarData(
                SnackbarData(
                    cookie = "Image-ExternalVideoCaptureMode",
                    stringResource = R.string.toast_image_capture_external_unsupported,
                    withDismissAction = true,
                    testTag = IMAGE_CAPTURE_EXTERNAL_UNSUPPORTED_TAG
                )
            )
            return
        }
        Log.d(TAG, "captureImage")
        captureInProgressCount.incrementAndGet()
        scope.launch {
            trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = true) }
            val (saveLocation, progress) = nextSaveLocation(
                saveMode,
                externalCaptureMode,
                externalCapturesCallback
            )
            captureImageInternal(
                saveLocation = saveLocation,
                doTakePicture = {
                    val results = cameraSystem.takePicture(contentResolver, saveLocation) {
                        trackedCaptureUiState.update { old ->
                            old.copy(lastBlinkTimeStamp = System.currentTimeMillis())
                        }
                    }
                    results.savedUri ?: android.net.Uri.EMPTY
                },
                onSuccess = { savedUri ->
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageSaved(savedUri, progress)
                    } else {
                        if (saveLocation is SaveLocation.Cache) {
                            ImageCaptureEvent.SingleImageCached(savedUri)
                        } else {
                            ImageCaptureEvent.SingleImageSaved(savedUri)
                        }
                    }
                    if (saveLocation !is SaveLocation.Cache) {
                        imageWellController.updateLastCapturedMedia(savedUri, isVideo = false)
                    } else {
                        savedUri?.let {
                            scope.launch {
                                postCurrentMediaToMediaRepository(
                                    mediaRepository,
                                    MediaDescriptor.Content.Image(it, null, true)
                                )
                            }
                        }
                    }
                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                },
                onFailure = { exception ->
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageCaptureError(exception, progress)
                    } else {
                        ImageCaptureEvent.SingleImageCaptureError(exception)
                    }

                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                }
            )
        }
    }

    override fun captureZslImage(contentResolver: ContentResolver, timestampNs: Long) {
        Log.d(TAG, "captureZslImage")
        captureInProgressCount.incrementAndGet()
        scope.launch {
            trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = true) }
            val (saveLocation, progress) = nextSaveLocation(
                saveMode,
                externalCaptureMode,
                externalCapturesCallback
            )
            captureImageInternal(
                saveLocation = saveLocation,
                doTakePicture = {
                    cameraSystem.takeZslPicture(timestampNs) {
                        trackedCaptureUiState.update { old ->
                            old.copy(lastBlinkTimeStamp = System.currentTimeMillis())
                        }
                    }
                },
                onSuccess = {
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageSaved(android.net.Uri.EMPTY, progress)
                    } else {
                        if (saveLocation is SaveLocation.Cache) {
                            ImageCaptureEvent.SingleImageCached(android.net.Uri.EMPTY)
                        } else {
                            ImageCaptureEvent.SingleImageSaved(android.net.Uri.EMPTY)
                        }
                    }
                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                },
                onFailure = { exception ->
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageCaptureError(exception, progress)
                    } else {
                        ImageCaptureEvent.SingleImageCaptureError(exception)
                    }
                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                }
            )
        }
    }

    override fun captureHiResBurst(count: Int, contentResolver: ContentResolver) {
        Log.d(TAG, "captureHiResBurst: $count frames")
        captureInProgressCount.incrementAndGet()
        scope.launch {
            trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = true) }
            val (saveLocation, progress) = nextSaveLocation(
                saveMode,
                externalCaptureMode,
                externalCapturesCallback
            )
            captureImageInternal(
                saveLocation = saveLocation,
                doTakePicture = {
                    // Visual feedback
                    trackedCaptureUiState.update { old ->
                        old.copy(lastBlinkTimeStamp = System.currentTimeMillis())
                    }
                    val jpegData = co.dmnk.filmic.core.camera.FilmicEngine
                        .captureHiResBurst(count)
                    if (jpegData != null && jpegData.isNotEmpty()) {
                        saveJpegBytes(jpegData, saveLocation, contentResolver)
                    } else {
                        throw Exception("Hi-Res Burst failed: no frames")
                    }
                },
                onSuccess = {
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageSaved(android.net.Uri.EMPTY, progress)
                    } else {
                        if (saveLocation is SaveLocation.Cache) {
                            ImageCaptureEvent.SingleImageCached(android.net.Uri.EMPTY)
                        } else {
                            ImageCaptureEvent.SingleImageSaved(android.net.Uri.EMPTY)
                        }
                    }
                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                },
                onFailure = { exception ->
                    val event = if (progress != null) {
                        ImageCaptureEvent.SequentialImageCaptureError(exception, progress)
                    } else {
                        ImageCaptureEvent.SingleImageCaptureError(exception)
                    }
                    captureEvents.trySend(event)
                    captureInProgressCount.decrementAndGet()
                    trackedCaptureUiState.update { old -> old.copy(isCaptureInProgress = false) }
                }
            )
        }
    }

    override fun startVideoRecording() {
        if (externalCaptureMode == ExternalCaptureMode.ImageCapture) {
            Log.d(TAG, "externalVideoRecording")
            snackBarController?.addSnackBarData(
                SnackbarData(
                    cookie = "Video-ExternalImageCaptureMode",
                    stringResource = R.string.toast_video_capture_external_unsupported,
                    withDismissAction = true,
                    testTag = VIDEO_CAPTURE_EXTERNAL_UNSUPPORTED_TAG
                )
            )
            return
        }
        Log.d(TAG, "startVideoRecording")
        recordingJob = scope.launch {
            val cookie = "Video-${videoCaptureStartedCount.incrementAndGet()}"
            val (saveLocation, _) = nextSaveLocation(
                saveMode,
                externalCaptureMode,
                externalCapturesCallback
            )
            try {
                cameraSystem.startVideoRecording(saveLocation) {
                    var snackbarToShow: SnackbarData?
                    when (it) {
                        is OnVideoRecordEvent.OnVideoRecorded -> {
                            Log.d(TAG, "cameraSystem.startRecording OnVideoRecorded")
                            val event = if (saveLocation is SaveLocation.Cache) {
                                VideoCaptureEvent.VideoCached(it.savedUri)
                            } else {
                                VideoCaptureEvent.VideoSaved(it.savedUri)
                            }

                            if (saveLocation !is SaveLocation.Cache) {
                                imageWellController.updateLastCapturedMedia(
                                    it.savedUri,
                                    isVideo = true
                                )
                            } else {
                                scope.launch {
                                    postCurrentMediaToMediaRepository(
                                        mediaRepository,
                                        MediaDescriptor.Content.Video(it.savedUri, null, true)
                                    )
                                }
                            }

                            captureEvents.trySend(event)
                            // don't display snackbar for successful capture
                            snackbarToShow = if (saveLocation is SaveLocation.Cache) {
                                null
                            } else {
                                SnackbarData(
                                    cookie = cookie,
                                    stringResource = R.string.toast_video_capture_success,
                                    withDismissAction = true,
                                    testTag = VIDEO_CAPTURE_SUCCESS_TAG
                                )
                            }
                        }

                        is OnVideoRecordEvent.OnVideoRecordError -> {
                            Log.d(TAG, "cameraSystem.startRecording OnVideoRecordError")
                            captureEvents.trySend(VideoCaptureEvent.VideoCaptureError(it.error))
                            snackbarToShow = SnackbarData(
                                cookie = cookie,
                                stringResource = R.string.toast_video_capture_failure,
                                withDismissAction = true,
                                testTag = VIDEO_CAPTURE_FAILURE_TAG
                            )
                        }
                    }

                    snackbarToShow?.let { data ->
                        snackBarController?.addSnackBarData(data)
                    }
                }
                Log.d(TAG, "cameraSystem.startRecording success")
            } catch (exception: IllegalStateException) {
                Log.d(TAG, "cameraSystem.startVideoRecording error", exception)
            }
        }
    }

    override fun stopVideoRecording() {
        Log.d(TAG, "stopVideoRecording")
        scope.launch {
            trackedCaptureUiState.update { old ->
                old.copy(isRecordingLocked = false)
            }
            cameraSystem.stopVideoRecording()
            recordingJob?.cancel()
        }
    }

    private suspend fun <T> captureImageInternal(
        saveLocation: SaveLocation,
        doTakePicture: suspend () -> T,
        onSuccess: (T) -> Unit = {},
        onFailure: (exception: Exception) -> Unit = {}
    ) {
        val cookieInt = snackBarController?.incrementAndGetSnackBarCount()
            ?: traceCookie.incrementAndGet()
        val cookie = "Image-$cookieInt"
        val snackBarData = try {
            traceAsync(IMAGE_CAPTURE_TRACE, cookieInt) {
                doTakePicture()
            }.also { result ->
                onSuccess(result)
            }
            Log.d(TAG, "cameraSystem.takePicture success")
            // No snackbar for successful capture — the shutter flash animation
            // provides sufficient visual feedback without obstructing the UI
            null
        } catch (exception: Exception) {
            onFailure(exception)
            Log.d(TAG, "cameraSystem.takePicture error", exception)
            SnackbarData(
                cookie = cookie,
                stringResource = R.string.toast_capture_failure,
                withDismissAction = true,
                testTag = IMAGE_CAPTURE_FAILURE_TAG
            )
        }
        snackBarData?.let {
            snackBarController?.addSnackBarData(
                it
            )
        }
    }

    override fun setLockedRecording(isLocked: Boolean) {
        trackedCaptureUiState.update { old ->
            old.copy(isRecordingLocked = isLocked)
        }
    }

    override fun setPaused(shouldBePaused: Boolean) {
        scope.launch {
            if (shouldBePaused) {
                cameraSystem.pauseVideoRecording()
            } else {
                cameraSystem.resumeVideoRecording()
            }
        }
    }

    override fun setAudioEnabled(shouldEnableAudio: Boolean) {
        scope.launch {
            cameraSystem.setAudioEnabled(shouldEnableAudio)
        }

        Log.d(
            TAG,
            "Toggle Audio: $shouldEnableAudio"
        )
    }

    /**
     * Initiates the cancellation of this controller's scope and returns its Job.
     * To wait for cancellation to complete, call .join() on the returned Job.
     */
    private fun saveJpegBytes(
        jpegData: ByteArray,
        saveLocation: SaveLocation,
        contentResolver: ContentResolver
    ): android.net.Uri {
        return try {
            when (saveLocation) {
                is SaveLocation.Explicit -> {
                    contentResolver.openOutputStream(
                        saveLocation.locationUri
                    )?.use { outputStream ->
                        outputStream.write(jpegData)
                    }
                    saveLocation.locationUri
                }
                is SaveLocation.Cache -> {
                    val cacheDirUri = saveLocation.cacheDir
                    val uri = if (cacheDirUri != null) {
                        if (cacheDirUri.scheme == "file") {
                            val file = java.io.File(
                                cacheDirUri.path,
                                "JCA-burst-${System.currentTimeMillis()}.jpg"
                            )
                            android.net.Uri.fromFile(file)
                        } else {
                            cacheDirUri.buildUpon().appendPath(
                                "JCA-burst-${System.currentTimeMillis()}.jpg"
                            ).build()
                        }
                    } else {
                        val file = java.io.File.createTempFile(
                            "JCA-burst-${System.currentTimeMillis()}",
                            ".jpg"
                        )
                        android.net.Uri.fromFile(file)
                    }
                    contentResolver.openOutputStream(uri)?.use { outputStream ->
                        outputStream.write(jpegData)
                    }
                    uri
                }
                is SaveLocation.Default -> {
                    val filename = "JCA-burst-${System.currentTimeMillis()}.jpg"
                    val contentValues = android.content.ContentValues().apply {
                        put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, filename)
                        put(android.provider.MediaStore.MediaColumns.MIME_TYPE, "image/jpeg")
                        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
                            put(
                                android.provider.MediaStore.MediaColumns.RELATIVE_PATH,
                                "DCIM/Camera"
                            )
                            put(android.provider.MediaStore.MediaColumns.IS_PENDING, 1)
                        }
                    }
                    val collection = android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                    val uri = contentResolver.insert(collection, contentValues)
                    if (uri != null) {
                        contentResolver.openOutputStream(uri)?.use { outputStream ->
                            outputStream.write(jpegData)
                        }
                        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
                            contentValues.clear()
                            contentValues.put(
                                android.provider.MediaStore.MediaColumns.IS_PENDING,
                                0
                            )
                            contentResolver.update(uri, contentValues, null, null)
                        }
                        uri
                    } else {
                        android.net.Uri.EMPTY
                    }
                }
            }
        } catch (e: Exception) {
            Log.e(TAG, "Failed to save burst JPEG bytes", e)
            android.net.Uri.EMPTY
        }
    }

    fun cancelScope(): Job {
        scope.cancel()
        return scope.coroutineContext.job
    }
}
