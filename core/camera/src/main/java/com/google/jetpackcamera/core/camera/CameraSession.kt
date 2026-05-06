/*
 * Copyright (C) 2024 The Android Open Source Project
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
package com.google.jetpackcamera.core.camera

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Rect
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.os.Build
import android.os.SystemClock
import android.provider.MediaStore
import android.util.Log
import android.util.Range
import android.util.Rational
import android.util.Size
import androidx.annotation.OptIn
import androidx.camera.camera2.interop.Camera2CameraControl
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.Camera2Interop
import androidx.camera.camera2.interop.CaptureRequestOptions
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import androidx.camera.core.CameraEffect
import androidx.camera.core.CameraInfo
import androidx.camera.core.CameraState as CXCameraState
import androidx.camera.core.ImageCapture
import androidx.camera.core.Preview
import androidx.camera.core.TorchState
import androidx.camera.core.UseCaseGroup
import androidx.camera.core.ViewPort
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.video.ExperimentalPersistentRecording
import androidx.camera.video.FallbackStrategy
import androidx.camera.video.FileDescriptorOutputOptions
import androidx.camera.video.FileOutputOptions
import androidx.camera.video.MediaStoreOutputOptions
import androidx.camera.video.PendingRecording
import androidx.camera.video.QualitySelector
import androidx.camera.video.Recorder
import androidx.camera.video.Recording
import androidx.camera.video.VideoCapture
import androidx.camera.video.VideoRecordEvent
import androidx.camera.video.VideoRecordEvent.Finalize.ERROR_DURATION_LIMIT_REACHED
import androidx.camera.video.VideoRecordEvent.Finalize.ERROR_NONE
import androidx.core.content.ContextCompat
import androidx.core.content.ContextCompat.checkSelfPermission
import androidx.core.net.toFile
import androidx.lifecycle.asFlow
import com.google.jetpackcamera.core.camera.effects.SingleSurfaceForcingEffect
import com.google.jetpackcamera.core.common.FilePathGenerator
import com.google.jetpackcamera.model.AspectRatio
import com.google.jetpackcamera.model.CaptureMode
import com.google.jetpackcamera.model.DeviceRotation
import com.google.jetpackcamera.model.DynamicRange
import com.google.jetpackcamera.model.FlashMode
import com.google.jetpackcamera.model.Illuminant
import com.google.jetpackcamera.model.ImageOutputFormat
import com.google.jetpackcamera.model.LensFacing
import com.google.jetpackcamera.model.LowLightBoostState
import com.google.jetpackcamera.model.SaveLocation
import com.google.jetpackcamera.model.StabilizationMode
import com.google.jetpackcamera.model.StreamConfig
import com.google.jetpackcamera.model.TARGET_FPS_AUTO
import com.google.jetpackcamera.model.TestPattern
import com.google.jetpackcamera.model.VideoQuality
import com.google.jetpackcamera.model.VideoQuality.FHD
import com.google.jetpackcamera.model.VideoQuality.HD
import com.google.jetpackcamera.model.VideoQuality.SD
import com.google.jetpackcamera.model.VideoQuality.UHD
import com.google.jetpackcamera.settings.model.CameraConstraints
import java.io.File
import java.io.FileNotFoundException
import java.util.concurrent.Executor
import kotlin.coroutines.ContinuationInterceptor
import kotlin.math.abs
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.atomicfu.atomic
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.transform
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

private const val TAG = "CameraSession"
private val QUALITY_RANGE_MAP = mapOf(
    UHD to Range.create(2160, 4319),
    FHD to Range.create(1080, 1439),
    HD to Range.create(720, 1079),
    SD to Range.create(241, 719)
)

@ExperimentalCamera2Interop
internal suspend fun CameraSessionContext.runSingleCameraSession(
    sessionSettings: PerpetualSessionSettings.SingleCamera,
    cameraConstraints: CameraConstraints?,
    // TODO(tm): ImageCapture should go through an event channel like VideoCapture
    onImageCaptureCreated: (ImageCapture) -> Unit = {}
) = coroutineScope {
    Log.d(TAG, "Starting new single camera session")
    val initialCameraSelector = transientSettings.filterNotNull().first()
        .primaryLensFacing.toCameraSelector()

    // only create video use case in standard or video_only
    val videoCaptureUseCase = when (sessionSettings.captureMode) {
        CaptureMode.STANDARD, CaptureMode.VIDEO_ONLY ->
            createVideoUseCase(
                cameraProvider.getCameraInfo(initialCameraSelector),
                sessionSettings.aspectRatio,
                sessionSettings.targetFrameRate,
                sessionSettings.stabilizationMode,
                sessionSettings.dynamicRange,
                sessionSettings.videoQuality,
                backgroundDispatcher
            )

        else -> {
            null
        }
    }

    launch {
        processVideoControlEvents(
            videoCaptureUseCase,
            captureTypeSuffix = when (sessionSettings.streamConfig) {
                StreamConfig.MULTI_STREAM -> "MultiStream"
                StreamConfig.SINGLE_STREAM -> "SingleStream"
            }
        )
    }

    transientSettings
        .filterNotNull()
        .distinctUntilChanged { old, new ->
            (
                old.primaryLensFacing == new.primaryLensFacing &&
                    !(
                        (old.flashMode == FlashMode.LOW_LIGHT_BOOST) xor
                            (new.flashMode == FlashMode.LOW_LIGHT_BOOST)
                        )
                )
        }
        .collectLatest { currentTransientSettings ->
            coroutineScope sessionScope@{
                cameraProvider.unbindAll()
                val currentCameraSelector = currentTransientSettings.primaryLensFacing
                    .toCameraSelector()
                val cameraInfo = cameraProvider.getCameraInfo(currentCameraSelector)
                val camera2Info = Camera2CameraInfo.from(cameraInfo)
                val cameraId = camera2Info.cameraId

                val (effect, results) = setupLowLightBoostEffect(
                    currentTransientSettings,
                    cameraConstraints,
                    cameraId,
                    this@sessionScope
                )
                var cameraEffect = effect
                var captureResults = results
                if (cameraEffect == null &&
                    sessionSettings.streamConfig == StreamConfig.SINGLE_STREAM
                ) {
                    cameraEffect = SingleSurfaceForcingEffect(this@sessionScope)
                }
                val useCaseGroup = createUseCaseGroup(
                    this@runSingleCameraSession,
                    cameraInfo = cameraProvider.getCameraInfo(currentCameraSelector),
                    videoCaptureUseCase = videoCaptureUseCase,
                    initialTransientSettings = currentTransientSettings,
                    stabilizationMode = sessionSettings.stabilizationMode,
                    aspectRatio = sessionSettings.aspectRatio,
                    dynamicRange = sessionSettings.dynamicRange,
                    imageFormat = sessionSettings.imageFormat,
                    captureMode = sessionSettings.captureMode,
                    effect = cameraEffect,
                    captureResults = captureResults
                ).apply {
                    getImageCapture()?.let(onImageCaptureCreated)
                }

                cameraProvider.runWith(
                    currentCameraSelector,
                    useCaseGroup
                ) { camera ->
                    Log.d(TAG, "Camera session started")
                    launch {
                        processFocusMeteringEvents(
                            camera.cameraInfo,
                            camera.cameraControl
                        )
                    }

                    launch {
                        camera.cameraInfo.torchState.asFlow().collectLatest { torchState ->
                            currentCameraState.update { old ->
                                old.copy(isTorchEnabled = torchState == TorchState.ON)
                            }
                        }
                    }

                    if (videoCaptureUseCase != null) {
                        val videoQuality = getVideoQualityFromResolution(
                            videoCaptureUseCase.resolutionInfo?.resolution
                        )
                        if (videoQuality != sessionSettings.videoQuality) {
                            Log.e(
                                TAG,
                                "Failed to select video quality: $sessionSettings.videoQuality. " +
                                    "Fallback: $videoQuality"
                            )
                        }
                        launch {
                            currentCameraState.update { old ->
                                old.copy(
                                    videoQualityInfo = VideoQualityInfo(
                                        videoQuality,
                                        getWidthFromCropRect(
                                            videoCaptureUseCase.resolutionInfo?.cropRect
                                        ),
                                        getHeightFromCropRect(
                                            videoCaptureUseCase.resolutionInfo?.cropRect
                                        )
                                    )
                                )
                            }
                        }
                    }

                    // Update CameraState to reflect when camera is running
                    launch {
                        camera.cameraInfo.cameraState
                            .asFlow()
                            .filterNotNull()
                            .distinctUntilChanged()
                            .onCompletion {
                                currentCameraState.update { old ->
                                    old.copy(
                                        isCameraRunning = false
                                    )
                                }
                            }
                            .collectLatest { cameraState ->
                                currentCameraState.update { old ->
                                    old.copy(
                                        isCameraRunning =
                                        cameraState.type == CXCameraState.Type.OPEN
                                    )
                                }
                            }
                    }

                    // Update CameraState to mirror current ZoomState
                    launch {
                        camera.cameraInfo.zoomState
                            .asFlow()
                            .filterNotNull()
                            .distinctUntilChanged()
                            .onCompletion {
                                // reset current camera state when changing cameras.
                                currentCameraState.update { old ->
                                    old.copy(
                                        zoomRatios = emptyMap(),
                                        linearZoomScales = emptyMap()
                                    )
                                }
                            }
                            .collectLatest { zoomState ->
                                // TODO(b/405987189): remove checks after buggy zoomState is fixed
                                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
                                    if (zoomState.zoomRatio != 1.0f ||
                                        zoomState.zoomRatio == currentTransientSettings
                                            .zoomRatios[currentTransientSettings.primaryLensFacing]
                                    ) {
                                        currentCameraState.update { old ->
                                            old.copy(
                                                zoomRatios = old.zoomRatios
                                                    .toMutableMap()
                                                    .apply {
                                                        put(
                                                            camera.cameraInfo.appLensFacing,
                                                            zoomState.zoomRatio
                                                        )
                                                    }.toMap(),
                                                linearZoomScales = old.linearZoomScales
                                                    .toMutableMap()
                                                    .apply {
                                                        put(
                                                            camera.cameraInfo.appLensFacing,
                                                            zoomState.linearZoom
                                                        )
                                                    }.toMap()
                                            )
                                        }
                                    }
                                }
                            }
                    }

                    applyDeviceRotation(currentTransientSettings.deviceRotation, useCaseGroup)
                    processTransientSettingEvents(
                        camera,
                        cameraConstraints,
                        useCaseGroup,
                        currentTransientSettings,
                        transientSettings,
                        sessionSettings
                    )
                }
            }
        }
}

@OptIn(ExperimentalCamera2Interop::class)
internal suspend fun CameraSessionContext.processTransientSettingEvents(
    camera: Camera,
    cameraConstraints: CameraConstraints?,
    useCaseGroup: UseCaseGroup,
    initialTransientSettings: TransientSessionSettings,
    transientSettings: StateFlow<TransientSessionSettings?>,
    sessionSettings: PerpetualSessionSettings.SingleCamera?
) {
    // Immediately Apply camera zoom from current settings when opening a new camera
    camera.cameraControl.setZoomRatio(
        initialTransientSettings.zoomRatios[camera.cameraInfo.appLensFacing] ?: 1f
    )

    val camera2OptionsBuilder = CaptureRequestOptions.Builder()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        updateCamera2RequestOptions(
            this,
            camera,
            cameraConstraints,
            null,
            initialTransientSettings,
            sessionSettings,
            camera2OptionsBuilder
        )
    }

    var prevTransientSettings = initialTransientSettings
    val isFrontFacing = camera.cameraInfo.appLensFacing == LensFacing.FRONT
    var torchOn = false
    fun setTorch(newTorchOn: Boolean) {
        if (newTorchOn != torchOn) {
            camera.cameraControl.enableTorch(newTorchOn)
            torchOn = newTorchOn
        }
    }
    combine(
        transientSettings.filterNotNull(),
        currentCameraState.asStateFlow().transform { emit(it.videoRecordingState) }
    ) { newTransientSettings, videoRecordingState ->
        return@combine Pair(newTransientSettings, videoRecordingState)
    }.collect { transientPair ->
        val newTransientSettings = transientPair.first
        val videoRecordingState = transientPair.second

        handleTorchState(videoRecordingState, newTransientSettings, isFrontFacing, ::setTorch)
        handleFlashMode(prevTransientSettings, newTransientSettings, useCaseGroup, camera)
        handleDeviceRotation(prevTransientSettings, newTransientSettings, useCaseGroup)
        handleZoomRatio(prevTransientSettings, newTransientSettings, camera)
        handleCamera2Options(camera, cameraConstraints, prevTransientSettings, newTransientSettings, sessionSettings, camera2OptionsBuilder)

        prevTransientSettings = newTransientSettings
    }
}




private fun getPendingRecording(
    context: Context,
    videoCaptureUseCase: VideoCapture<Recorder>,
    maxDurationMillis: Long,
    filePathGenerator: FilePathGenerator,
    captureTypeSuffix: String,
    saveLocation: SaveLocation,
    onVideoRecord: (OnVideoRecordEvent) -> Unit
): PendingRecording? {
    Log.d(TAG, "getPendingRecording")
    return when (saveLocation) {
        is SaveLocation.Explicit ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                try {
                    context.applicationContext.contentResolver.openFileDescriptor(
                        saveLocation.locationUri,
                        "rw"
                    )?.let { pfd ->
                        videoCaptureUseCase.output.prepareRecording(
                            context,
                            FileDescriptorOutputOptions.Builder(pfd).build()
                        )
                    } ?: run {
                        onVideoRecord(
                            OnVideoRecordEvent.OnVideoRecordError(
                                FileNotFoundException(
                                    "Failed to open file descriptor " +
                                        "for URI: ${saveLocation.locationUri}"
                                )
                            )
                        )
                        null
                    }
                } catch (e: Exception) {
                    onVideoRecord(
                        OnVideoRecordEvent.OnVideoRecordError(e)
                    )
                    null
                }
            } else {
                if (saveLocation.locationUri.scheme == "file") {
                    saveLocation.locationUri.path?.let { path ->
                        val fileOutputOptions = FileOutputOptions.Builder(File(path)).build()
                        videoCaptureUseCase.output.prepareRecording(context, fileOutputOptions)
                    } ?: run {
                        onVideoRecord(
                            OnVideoRecordEvent.OnVideoRecordError(
                                RuntimeException("Uri path is null for file scheme.")
                            )
                        )
                        null
                    }
                } else {
                    onVideoRecord(
                        OnVideoRecordEvent.OnVideoRecordError(
                            RuntimeException("Uri scheme not supported.")
                        )
                    )
                    null
                }
            }

        is SaveLocation.Default -> {
            val outputFilename =
                filePathGenerator.generateVideoFilename(suffixText = captureTypeSuffix)
            val mediaUrl = MediaStore.Video.Media.EXTERNAL_CONTENT_URI
            val contentResolver = context.contentResolver

            val contentValues =
                ContentValues().apply {
                    put(MediaStore.Video.Media.DISPLAY_NAME, outputFilename)
                    put(MediaStore.Video.Media.MIME_TYPE, "video/mp4")

                    // API 28 fix -- Manually set output directory and final output filename
                    if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.P) {
                        val volumePath = filePathGenerator.absoluteVideoOutputPath
                        if (volumePath.isNotEmpty()) {
                            put(MediaStore.MediaColumns.DATA, "$volumePath/$outputFilename")
                            Log.d(
                                TAG,
                                "API 28- Video Fix: Setting _DATA to $volumePath/$outputFilename"
                            )
                        } else {
                            Log.d(
                                TAG,
                                "API 28- Fix: Could not determine volume path, cannot set _DATA column"
                            )
                        }
                    }

                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) { // Android 10+
                        put(
                            MediaStore.Video.Media.RELATIVE_PATH,
                            filePathGenerator.relativeVideoOutputPath
                        )
                    }
                }
            val mediaStoreOutput =
                MediaStoreOutputOptions.Builder(
                    contentResolver,
                    mediaUrl
                )
                    .setDurationLimitMillis(maxDurationMillis)
                    .setContentValues(contentValues)
                    .build()
            videoCaptureUseCase.output.prepareRecording(context, mediaStoreOutput)
        }

        is SaveLocation.Cache -> {
            try {
                // 1. Get the app's cache directory
                val cacheDir = saveLocation.cacheDir?.toFile()
                    ?: context.applicationContext.cacheDir

                // 2. Create a unique temporary file for the video
                val tempFile = File.createTempFile(
                    "JCA_VID_CAPTURE_TEMP_", // Prefix
                    ".mp4", // Suffix
                    cacheDir // Directory
                )

                // 3. Build FileOutputOptions with the File object
                val fileOutputOptions = FileOutputOptions.Builder(tempFile)
                    .setDurationLimitMillis(maxDurationMillis)
                    .build()

                // 4. Prepare the recording
                videoCaptureUseCase.output.prepareRecording(context, fileOutputOptions)
            } catch (e: Exception) {
                onVideoRecord(
                    OnVideoRecordEvent.OnVideoRecordError(e)
                )
                null
            }
        }
    }
}

@OptIn(ExperimentalPersistentRecording::class)
private suspend fun CameraSessionContext.startVideoRecordingInternal(
    isInitialAudioEnabled: Boolean,
    context: Context,
    pendingRecord: PendingRecording,
    maxDurationMillis: Long,
    initialRecordingSettings: InitialRecordingSettings,
    onVideoRecord: (OnVideoRecordEvent) -> Unit
): Recording {
    // set the camerastate to starting
    currentCameraState.update { old ->
        old.copy(videoRecordingState = VideoRecordingState.Starting(initialRecordingSettings))
    }

    // ok. there is a difference between MUTING and ENABLING audio
    // audio must be enabled in order to be muted
    // if the video recording isn't started with audio enabled, you will not be able to un-mute it
    // the toggle should only affect whether or not the audio is muted.
    // the permission will determine whether or not the audio is enabled.
    val isAudioGranted = checkSelfPermission(
        context,
        Manifest.permission.RECORD_AUDIO
    ) == PackageManager.PERMISSION_GRANTED

    pendingRecord.apply {
        if (isAudioGranted) {
            withAudioEnabled(isInitialAudioEnabled)
        }
    }
        .asPersistentRecording()

    val callbackExecutor: Executor =
        (
            currentCoroutineContext()[ContinuationInterceptor] as?
                CoroutineDispatcher
            )?.asExecutor() ?: ContextCompat.getMainExecutor(context)
    return pendingRecord.start(callbackExecutor) { onVideoRecordEvent ->
        Log.d(TAG, onVideoRecordEvent.toString())
        when (onVideoRecordEvent) {
            is VideoRecordEvent.Start -> {
                currentCameraState.update { old ->
                    old.copy(
                        videoRecordingState = VideoRecordingState.Active.Recording(
                            audioAmplitude = onVideoRecordEvent.recordingStats.audioStats
                                .audioAmplitude,
                            maxDurationMillis = maxDurationMillis,
                            elapsedTimeNanos = onVideoRecordEvent.recordingStats
                                .recordedDurationNanos
                        )
                    )
                }
            }

            is VideoRecordEvent.Pause -> {
                currentCameraState.update { old ->
                    old.copy(
                        videoRecordingState = VideoRecordingState.Active.Paused(
                            audioAmplitude = onVideoRecordEvent.recordingStats.audioStats
                                .audioAmplitude,
                            maxDurationMillis = maxDurationMillis,
                            elapsedTimeNanos = onVideoRecordEvent.recordingStats
                                .recordedDurationNanos
                        )
                    )
                }
            }

            is VideoRecordEvent.Resume -> {
                currentCameraState.update { old ->
                    old.copy(
                        videoRecordingState = VideoRecordingState.Active.Recording(
                            audioAmplitude = onVideoRecordEvent.recordingStats.audioStats
                                .audioAmplitude,
                            maxDurationMillis = maxDurationMillis,
                            elapsedTimeNanos = onVideoRecordEvent.recordingStats
                                .recordedDurationNanos
                        )
                    )
                }
            }

            is VideoRecordEvent.Status -> {
                currentCameraState.update { old ->
                    // don't want to change state from paused to recording if status changes while paused
                    if (old.videoRecordingState is VideoRecordingState.Active.Paused) {
                        old.copy(
                            videoRecordingState = VideoRecordingState.Active.Paused(
                                audioAmplitude = onVideoRecordEvent.recordingStats.audioStats
                                    .audioAmplitude,
                                maxDurationMillis = maxDurationMillis,
                                elapsedTimeNanos = onVideoRecordEvent.recordingStats
                                    .recordedDurationNanos
                            )
                        )
                    } else {
                        old.copy(
                            videoRecordingState = VideoRecordingState.Active.Recording(
                                audioAmplitude = onVideoRecordEvent.recordingStats.audioStats
                                    .audioAmplitude,
                                maxDurationMillis = maxDurationMillis,
                                elapsedTimeNanos = onVideoRecordEvent.recordingStats
                                    .recordedDurationNanos
                            )
                        )
                    }
                }
            }

            is VideoRecordEvent.Finalize -> {
                when (onVideoRecordEvent.error) {
                    ERROR_NONE -> {
                        // update recording state to inactive with the final values of the recording.
                        currentCameraState.update { old ->
                            old.copy(
                                videoRecordingState = VideoRecordingState.Inactive(
                                    finalElapsedTimeNanos = onVideoRecordEvent.recordingStats
                                        .recordedDurationNanos
                                )
                            )
                        }
                        onVideoRecord(
                            OnVideoRecordEvent.OnVideoRecorded(
                                onVideoRecordEvent.outputResults.outputUri
                            )
                        )
                    }

                    ERROR_DURATION_LIMIT_REACHED -> {
                        currentCameraState.update { old ->
                            old.copy(
                                videoRecordingState = VideoRecordingState.Inactive(
                                    finalElapsedTimeNanos = maxDurationMillis.milliseconds
                                        .inWholeNanoseconds
                                )
                            )
                        }

                        onVideoRecord(
                            OnVideoRecordEvent.OnVideoRecorded(
                                onVideoRecordEvent.outputResults.outputUri
                            )
                        )
                    }

                    else -> {
                        onVideoRecord(
                            OnVideoRecordEvent.OnVideoRecordError(
                                RuntimeException(
                                    "Recording finished with error: ${onVideoRecordEvent.error}",
                                    onVideoRecordEvent.cause
                                )
                            )
                        )
                        currentCameraState.update { old ->
                            old.copy(
                                videoRecordingState = VideoRecordingState.Inactive(
                                    finalElapsedTimeNanos = onVideoRecordEvent.recordingStats
                                        .recordedDurationNanos
                                )
                            )
                        }
                    }
                }
            }
        }
    }.apply {
        mute(!isInitialAudioEnabled)
    }
}

private suspend fun CameraSessionContext.runVideoRecording(
    videoCapture: VideoCapture<Recorder>,
    captureTypeSuffix: String,
    context: Context,
    maxDurationMillis: Long,
    transientSettings: StateFlow<TransientSessionSettings?>,
    saveLocation: SaveLocation,
    videoControlEvents: Channel<VideoCaptureControlEvent>,
    onVideoRecord: (OnVideoRecordEvent) -> Unit,
    filePathGenerator: FilePathGenerator
) = coroutineScope {
    var currentSettings = transientSettings.filterNotNull().first()

    getPendingRecording(
        context,
        videoCapture,
        maxDurationMillis,
        filePathGenerator,
        captureTypeSuffix,
        saveLocation,
        onVideoRecord
    )?.let {
        startVideoRecordingInternal(
            isInitialAudioEnabled = currentSettings.isAudioEnabled,
            context = context,
            pendingRecord = it,
            maxDurationMillis = maxDurationMillis,
            onVideoRecord = onVideoRecord,
            initialRecordingSettings = InitialRecordingSettings(
                isAudioEnabled = currentSettings.isAudioEnabled,
                lensFacing = currentSettings.primaryLensFacing,
                zoomRatios = currentSettings.zoomRatios
            )
        ).use { recording ->
            val recordingSettingsUpdater = launch {
                fun TransientSessionSettings.isFlashModeOn() = flashMode == FlashMode.ON

                transientSettings.filterNotNull()
                    .collectLatest { newTransientSettings ->
                        if (currentSettings.isAudioEnabled != newTransientSettings.isAudioEnabled) {
                            recording.mute(newTransientSettings.isAudioEnabled)
                        }
                        if (currentSettings.isFlashModeOn() !=
                            newTransientSettings.isFlashModeOn()
                        ) {
                            currentSettings = newTransientSettings
                        }
                    }
            }

            for (event in videoControlEvents) {
                when (event) {
                    is VideoCaptureControlEvent.StartRecordingEvent ->
                        throw IllegalStateException("A recording is already in progress")

                    VideoCaptureControlEvent.StopRecordingEvent -> {
                        recordingSettingsUpdater.cancel()
                        break
                    }

                    VideoCaptureControlEvent.PauseRecordingEvent -> recording.pause()
                    VideoCaptureControlEvent.ResumeRecordingEvent -> recording.resume()
                }
            }
        }
    }
}

internal suspend fun CameraSessionContext.processVideoControlEvents(
    videoCapture: VideoCapture<Recorder>?,
    captureTypeSuffix: String
) = coroutineScope {
    for (event in videoCaptureControlEvents) {
        when (event) {
            is VideoCaptureControlEvent.StartRecordingEvent -> {
                if (videoCapture == null) {
                    throw RuntimeException(
                        "Attempted video recording with null videoCapture"
                    )
                }
                runVideoRecording(
                    videoCapture,
                    captureTypeSuffix,
                    context,
                    event.maxVideoDuration,
                    transientSettings,
                    event.saveLocation,
                    videoCaptureControlEvents,
                    event.onVideoRecord,
                    filePathGenerator
                )
            }

            else -> {}
        }
    }
}

private fun CameraSessionContext.setupLowLightBoostEffect(
    currentTransientSettings: TransientSessionSettings,
    cameraConstraints: CameraConstraints?,
    cameraId: String,
    coroutineScope: kotlinx.coroutines.CoroutineScope
): Pair<CameraEffect?, MutableStateFlow<TotalCaptureResult?>?> {
    var cameraEffect: CameraEffect? = null
    var captureResults: MutableStateFlow<TotalCaptureResult?>? = null
    if (currentTransientSettings.flashMode == FlashMode.LOW_LIGHT_BOOST) {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R &&
            cameraConstraints?.supportedIlluminants?.contains(
                com.google.jetpackcamera.model.Illuminant.LOW_LIGHT_BOOST_CAMERA_EFFECT
            ) == true && lowLightBoostEffectProvider != null
        ) {
            captureResults = MutableStateFlow(null)
            cameraEffect = lowLightBoostEffectProvider.create(
                cameraId = cameraId,
                captureResults = captureResults,
                coroutineScope = coroutineScope,
                onSceneBrightnessChanged = { boostStrength ->
                    val strength = com.google.jetpackcamera.model.LowLightBoostState.Active(
                        strength = boostStrength
                    )
                    currentCameraState.update { old ->
                        if (old.lowLightBoostState != strength) {
                            old.copy(lowLightBoostState = strength)
                        } else {
                            old
                        }
                    }
                },
                onLowLightBoostError = { e ->
                    android.util.Log.w("CameraSession", "Emitting LLB Error", e)
                    currentCameraState.update { old ->
                        old.copy(
                            lowLightBoostState = com.google.jetpackcamera.model
                                .LowLightBoostState.Error(e)
                        )
                    }
                }
            )
        }
    }
    return Pair(cameraEffect, captureResults)
}

/**
 * Applies a CaptureCallback to the provided image capture builder
 */
@OptIn(ExperimentalCamera2Interop::class)
private fun Preview.Builder._unused_updateCameraStateWithCaptureResults(
    ctx: CameraSessionContext,
    targetCameraInfo: CameraInfo,
    captureResults: MutableStateFlow<TotalCaptureResult?>? = null
): Preview.Builder {
    val isFirstFrameTimestampUpdated = atomic(false)
    val targetCameraLogicalId = Camera2CameraInfo.from(targetCameraInfo).cameraId
    Camera2Interop.Extender(this).setSessionCaptureCallback(
        object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureCompleted(
                session: CameraCaptureSession,
                request: CaptureRequest,
                result: TotalCaptureResult
            ) {
                super.onCaptureCompleted(session, request, result)

                captureResults?.update { result }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM &&
                    result.get(CaptureResult.CONTROL_AE_MODE) ==
                    CameraMetadata.CONTROL_AE_MODE_ON_LOW_LIGHT_BOOST_BRIGHTNESS_PRIORITY
                ) {
                    val nativeBoostState = result.get(CaptureResult.CONTROL_LOW_LIGHT_BOOST_STATE)
                    val boostStrength = when (nativeBoostState) {
                        CameraMetadata.CONTROL_LOW_LIGHT_BOOST_STATE_ACTIVE ->
                            LowLightBoostState.Active(LowLightBoostState.MAXIMUM_STRENGTH)

                        else -> LowLightBoostState.Inactive
                    }
                    ctx.currentCameraState.update { old ->
                        if (old.lowLightBoostState != boostStrength) {
                            old.copy(lowLightBoostState = boostStrength)
                        } else {
                            old
                        }
                    }
                }
                val logicalCameraId = session.device.id

                // todo(b/405987189): remove completely after buggy zoomState is fixed
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                    logicalCameraId == targetCameraLogicalId
                ) {
                    // update camerastate with zoom ratio
                    val newZoomRatio = result.get(CaptureResult.CONTROL_ZOOM_RATIO)
                    ctx.currentCameraState.update { old ->
                        if (newZoomRatio != null &&
                            old.zoomRatios[targetCameraInfo.appLensFacing] != newZoomRatio
                        ) {
                            old.copy(
                                zoomRatios = old.zoomRatios
                                    .toMutableMap()
                                    .apply {
                                        put(targetCameraInfo.appLensFacing, newZoomRatio)
                                    }.toMap()
                            )
                        } else {
                            old
                        }
                    }
                }

                if (logicalCameraId != targetCameraLogicalId) return
                try {
                    val physicalCameraId = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        result.get(CaptureResult.LOGICAL_MULTI_CAMERA_ACTIVE_PHYSICAL_ID)
                    } else {
                        null
                    }
                    ctx.currentCameraState.update { old ->
                        if (old.debugInfo.logicalCameraId != logicalCameraId ||
                            old.debugInfo.physicalCameraId != physicalCameraId
                        ) {
                            old.copy(
                                debugInfo = DebugInfo(logicalCameraId, physicalCameraId)
                            )
                        } else {
                            old
                        }
                    }
                    if (!isFirstFrameTimestampUpdated.value) {
                        ctx.currentCameraState.update { old ->
                            old.copy(
                                sessionFirstFrameTimestamp = SystemClock.elapsedRealtimeNanos()
                            )
                        }
                        isFirstFrameTimestampUpdated.value = true
                    }
                    // Publish stabilization state
                    ctx._unused_publishStabilizationMode(result)
                } catch (_: Exception) {
                }
            }
        }
    )
    return this
}

private fun CameraSessionContext._unused_publishStabilizationMode(result: TotalCaptureResult) {
    val nativeVideoStabilizationMode = result.get(CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE)
    val stabilizationMode = when (nativeVideoStabilizationMode) {
        CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE_PREVIEW_STABILIZATION ->
            StabilizationMode.ON

        CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE_ON -> StabilizationMode.HIGH_QUALITY
        else -> {
            result.get(CaptureResult.LENS_OPTICAL_STABILIZATION_MODE)?.let {
                if (it == CaptureResult.LENS_OPTICAL_STABILIZATION_MODE_ON) {
                    StabilizationMode.OPTICAL
                } else {
                    StabilizationMode.OFF
                }
            } ?: StabilizationMode.OFF
        }
    }

    currentCameraState.update { old ->
        if (old.stabilizationMode != stabilizationMode) {
            old.copy(stabilizationMode = stabilizationMode)
        } else {
            old
        }
    }
}

private fun handleTorchState(
    videoRecordingState: VideoRecordingState,
    newTransientSettings: TransientSessionSettings,
    isFrontFacing: Boolean,
    setTorch: (Boolean) -> Unit
) {
    // todo(): handle torch on Auto FlashMode
    // enable torch only while recording is in progress
    if ((videoRecordingState !is VideoRecordingState.Inactive) &&
        newTransientSettings.flashMode == FlashMode.ON &&
        !isFrontFacing
    ) {
        setTorch(true)
    } else {
        setTorch(false)
    }
}

private fun CameraSessionContext.handleFlashMode(
    prevTransientSettings: TransientSessionSettings,
    newTransientSettings: TransientSessionSettings,
    useCaseGroup: UseCaseGroup,
    camera: Camera
) {
    useCaseGroup.getImageCapture()?.let { imageCapture ->
        if (prevTransientSettings.flashMode != newTransientSettings.flashMode) {
            setFlashModeInternal(
                this,
                imageCapture = imageCapture,
                flashMode = newTransientSettings.flashMode,
                isFrontFacing = camera.cameraInfo.appLensFacing == LensFacing.FRONT
            )
        }
    }
}

private fun handleDeviceRotation(
    prevTransientSettings: TransientSessionSettings,
    newTransientSettings: TransientSessionSettings,
    useCaseGroup: UseCaseGroup
) {
    if (prevTransientSettings.deviceRotation != newTransientSettings.deviceRotation) {
        Log.d(
            TAG,
            "Updating device rotation from ${prevTransientSettings.deviceRotation} -> ${newTransientSettings.deviceRotation}"
        )
        applyDeviceRotation(newTransientSettings.deviceRotation, useCaseGroup)
    }
}

private fun handleZoomRatio(
    prevTransientSettings: TransientSessionSettings,
    newTransientSettings: TransientSessionSettings,
    camera: Camera
) {
    val primaryLensFacing = newTransientSettings.primaryLensFacing
    val prevZoom = prevTransientSettings.zoomRatios[primaryLensFacing]
    val newZoom = newTransientSettings.zoomRatios[primaryLensFacing]
    if (prevTransientSettings.primaryLensFacing == primaryLensFacing &&
        prevZoom != newZoom
    ) {
        camera.cameraControl.setZoomRatio(newZoom ?: 1f)
    }
}

private suspend fun CameraSessionContext.handleCamera2Options(
    camera: Camera,
    cameraConstraints: CameraConstraints?,
    prevTransientSettings: TransientSessionSettings,
    newTransientSettings: TransientSessionSettings,
    sessionSettings: PerpetualSessionSettings.SingleCamera?,
    camera2OptionsBuilder: CaptureRequestOptions.Builder
) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        updateCamera2RequestOptions(
            this,
            camera,
            cameraConstraints,
            prevTransientSettings,
            newTransientSettings,
            sessionSettings,
            camera2OptionsBuilder
        )
    }
}
