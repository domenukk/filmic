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
package co.dmnk.filmic.core.camera

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.BlackLevelPattern
import android.hardware.camera2.params.ColorSpaceTransform
import android.os.Build
import android.os.SystemClock
import android.provider.MediaStore
import android.util.Log
import android.util.Range
import androidx.annotation.OptIn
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
import androidx.camera.video.ExperimentalPersistentRecording
import androidx.camera.video.FileDescriptorOutputOptions
import androidx.camera.video.FileOutputOptions
import androidx.camera.video.MediaStoreOutputOptions
import androidx.camera.video.PendingRecording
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
import co.dmnk.filmic.core.camera.effects.SingleSurfaceForcingEffect
import co.dmnk.filmic.core.common.FilePathGenerator
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.Illuminant
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostState
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality.FHD
import co.dmnk.filmic.model.VideoQuality.HD
import co.dmnk.filmic.model.VideoQuality.SD
import co.dmnk.filmic.model.VideoQuality.UHD
import co.dmnk.filmic.settings.model.CameraConstraints
import java.io.File
import java.io.FileNotFoundException
import java.util.concurrent.Executor
import kotlin.coroutines.ContinuationInterceptor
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
    onImageCaptureCreated: ((ImageCapture?) -> Unit)? = null
) = coroutineScope {
    Log.d(TAG, "Starting new single camera session")
    val initialCameraSelector = transientSettings.filterNotNull().first()
        .primaryLensFacing.toCameraSelector()

    // only create video use case in standard or video_only
    val videoCaptureUseCase = when (sessionSettings.captureMode) {
        CaptureMode.STANDARD, CaptureMode.VIDEO_ONLY -> {
            try {
                createVideoUseCase(
                    cameraProvider.getCameraInfo(initialCameraSelector),
                    sessionSettings.aspectRatio,
                    sessionSettings.targetFrameRate,
                    sessionSettings.stabilizationMode,
                    sessionSettings.dynamicRange,
                    sessionSettings.videoQuality,
                    backgroundDispatcher
                )
            } catch (e: Exception) {
                println("JETSKI DEBUG: Exception in createVideoUseCase: ${e.message}")
                e.printStackTrace()
                null
            }
        }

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
                val forwardMatrix = camera2Info.getCameraCharacteristic(
                    CameraCharacteristics.SENSOR_FORWARD_MATRIX1
                ) as? ColorSpaceTransform
                if (forwardMatrix != null) {
                    val matrixArray = ColorTemperatureUtil.run {
                        forwardMatrix.toColumnMajorFloatArray16()
                    }
                    currentCameraState.update { old ->
                        old.copy(colorMatrix = matrixArray)
                    }
                }
                val blackLevelPattern = camera2Info.getCameraCharacteristic(
                    CameraCharacteristics.SENSOR_BLACK_LEVEL_PATTERN
                ) as? BlackLevelPattern
                if (blackLevelPattern != null) {
                    val whiteLevel = camera2Info.getCameraCharacteristic(
                        CameraCharacteristics.SENSOR_INFO_WHITE_LEVEL
                    ) as? Int ?: 1023
                    val blackOffset = blackLevelPattern.getOffsetForIndex(0, 0)
                    val normalized = blackOffset.toFloat() / whiteLevel.toFloat()
                    currentCameraState.update { old ->
                        old.copy(blackLevel = normalized)
                    }
                }
                val (_, results) = setupLowLightBoostEffect(
                    currentTransientSettings,
                    cameraConstraints,
                    cameraId,
                    this@sessionScope
                )
                val targets = if (sessionSettings.captureMode == CaptureMode.IMAGE_ONLY) {
                    CameraEffect.PREVIEW
                } else {
                    CameraEffect.PREVIEW or CameraEffect.VIDEO_CAPTURE
                }
                Log.d(TAG, "Image format in session: ${sessionSettings.imageFormat}")
                var cameraEffect: CameraEffect? =
                    if (sessionSettings.imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR ||
                        "robolectric" == Build.FINGERPRINT ||
                        Build.VERSION.SDK_INT < Build.VERSION_CODES.Q
                    ) {
                        Log.d(
                            TAG,
                            "Disabling CameraEffect for Ultra HDR, Robolectric, or API < 29 to prevent crash/hang"
                        )
                        null
                    } else {
                        SingleSurfaceForcingEffect(
                            this@sessionScope,
                            targets = targets,
                            cameraInfo = cameraInfo
                        )
                    }
                var captureResults = results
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
                    val imageCapture = getImageCapture()
                    onImageCaptureCreated?.invoke(imageCapture)
                    this@sessionScope.launch {
                        processImageCaptureControlEvents(imageCapture)
                    }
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
                        sessionSettings,
                        cameraEffect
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
    sessionSettings: PerpetualSessionSettings.SingleCamera?,
    cameraEffect: CameraEffect? = null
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
        handleCamera2Options(
            camera,
            cameraConstraints,
            prevTransientSettings,
            newTransientSettings,
            sessionSettings,
            camera2OptionsBuilder
        )

        if (prevTransientSettings.filmRecipe != newTransientSettings.filmRecipe) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                (cameraEffect as? SingleSurfaceForcingEffect)?.setFilmRecipe(
                    newTransientSettings.filmRecipe
                )
            }
            kotlinx.coroutines.withContext(backgroundDispatcher) {
                FilmicEngine.updateRecipe(
                    newTransientSettings.filmRecipe,
                    currentCameraState.value.colorMatrix,
                    currentCameraState.value.blackLevel
                )
            }
        }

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
                                "API 28- Fix: Could not determine volume path, " +
                                    "cannot set _DATA column"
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
                    // don't want to change state from paused to recording if status changes while
                    // paused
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
                        // update recording state to inactive with the final values of the
                        // recording.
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

@androidx.annotation.RequiresApi(android.os.Build.VERSION_CODES.O)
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

    val pfd = when (saveLocation) {
        is SaveLocation.Explicit -> {
            context.contentResolver.openFileDescriptor(saveLocation.locationUri, "rw")
                ?: throw RuntimeException("Failed to open file descriptor")
        }
        else -> {
            throw UnsupportedOperationException(
                "Only SaveLocation.Explicit is supported for custom video encoder currently"
            )
        }
    }

    pfd.use {
        val width = 1920 // Default to 1080p for now, should get from settings
        val height = 1080
        val videoEncoder =
            VideoEncoder(it.fileDescriptor, width, height, currentSettings.isAudioEnabled)

        videoEncoder.start()
        val surface = videoEncoder.getSurface()

        android.util.Log.d("CameraSession", "Binding encoder surface for video recording")
        kotlinx.coroutines.withContext(backgroundDispatcher) {
            FilmicEngine.bindEncoderSurface(surface)
        }

        // Update camera state to recording
        val startNanos = System.nanoTime()
        currentCameraState.update { old ->
            old.copy(
                videoRecordingState = VideoRecordingState.Active.Recording(
                    audioAmplitude = 0.0.toDouble(),
                    maxDurationMillis = maxDurationMillis,
                    elapsedTimeNanos = 0L
                )
            )
        }

        while (true) {
            val event = kotlinx.coroutines.withTimeoutOrNull(250) {
                videoControlEvents.receive()
            }
            if (event != null) {
                when (event) {
                    is VideoCaptureControlEvent.StartRecordingEvent ->
                        throw IllegalStateException("A recording is already in progress")

                    VideoCaptureControlEvent.StopRecordingEvent -> {
                        break
                    }
                    VideoCaptureControlEvent.PauseRecordingEvent -> {
                        /* Handle pause if supported */
                    }
                    VideoCaptureControlEvent.ResumeRecordingEvent -> {
                        /* Handle resume if supported */
                    }
                }
            } else {
                val elapsed = System.nanoTime() - startNanos
                currentCameraState.update { old ->
                    if (old.videoRecordingState is VideoRecordingState.Active.Recording) {
                        old.copy(
                            videoRecordingState = old.videoRecordingState.copy(
                                elapsedTimeNanos = elapsed
                            )
                        )
                    } else {
                        old
                    }
                }
            }
        }

        android.util.Log.d("CameraSession", "Stopping video encoding")
        kotlinx.coroutines.withContext(backgroundDispatcher) {
            FilmicEngine.unbindEncoderSurface()
        }
        videoEncoder.stop()

        currentCameraState.update { old ->
            old.copy(videoRecordingState = VideoRecordingState.Inactive(finalElapsedTimeNanos = 0L))
        }

        onVideoRecord(OnVideoRecordEvent.OnVideoRecorded(saveLocation.locationUri))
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
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    try {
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
                    } catch (e: Exception) {
                        android.util.Log.e("CameraSession", "Error in runVideoRecording", e)
                        // Must consume events to prevent deadlock without indefinitely suspending
                        var next = videoCaptureControlEvents.tryReceive().getOrNull()
                        while (next != null) {
                            if (next is VideoCaptureControlEvent.StopRecordingEvent) break
                            next = videoCaptureControlEvents.tryReceive().getOrNull()
                        }
                    }
                } else {
                    event.onVideoRecord(
                        OnVideoRecordEvent.OnVideoRecordError(
                            UnsupportedOperationException(
                                "Custom video recording requires Android O (API 26) or higher"
                            )
                        )
                    )
                }
            }

            else -> {}
        }
    }
}

internal suspend fun CameraSessionContext.processImageCaptureControlEvents(
    imageCapture: ImageCapture?
) = coroutineScope {
    for (event in imageCaptureEvents) {
        when (event) {
            is ImageCaptureControlEvent.TakePicture -> {
                if (imageCapture == null) {
                    event.response.completeExceptionally(
                        RuntimeException("Attempted to take picture with null imageCapture")
                    )
                } else {
                    try {
                        val imageProxy = imageCapture.takePicture(event.onCaptureStarted)
                        event.response.complete(imageProxy)
                    } catch (e: Exception) {
                        event.response.completeExceptionally(e)
                    }
                }
            }
            is ImageCaptureControlEvent.TakePictureToFile -> {
                if (imageCapture == null) {
                    event.response.completeExceptionally(
                        RuntimeException("Attempted to take picture with null imageCapture")
                    )
                } else {
                    try {
                        val results = imageCapture.takePicture(
                            event.outputFileOptions,
                            event.onCaptureStarted
                        )
                        event.response.complete(results)
                    } catch (e: Exception) {
                        event.response.completeExceptionally(e)
                    }
                }
            }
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
                co.dmnk.filmic.model.Illuminant.LOW_LIGHT_BOOST_CAMERA_EFFECT
            ) == true && lowLightBoostEffectProvider != null
        ) {
            captureResults = MutableStateFlow(null)
            cameraEffect = lowLightBoostEffectProvider.create(
                cameraId = cameraId,
                captureResults = captureResults,
                coroutineScope = coroutineScope,
                onSceneBrightnessChanged = { boostStrength ->
                    val strength = co.dmnk.filmic.model.LowLightBoostState.Active(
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
                            lowLightBoostState = co.dmnk.filmic.model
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
@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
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
                                debugInfo = old.debugInfo.copy(
                                    logicalCameraId = logicalCameraId,
                                    physicalCameraId = physicalCameraId,
                                    depthMapAvailable = true,
                                    dualDisparityAvailable = physicalCameraId != null
                                )
                            )
                        } else {
                            old
                        }
                    }
                    // Publish stabilization state
                    ctx._unused_publishStabilizationMode(result)
                } catch (e: Exception) {
                    if (!isFirstFrameTimestampUpdated.value) {
                        ctx.currentCameraState.update { old ->
                            old.copy(
                                sessionFirstFrameTimestamp = SystemClock.elapsedRealtimeNanos()
                            )
                        }
                        isFirstFrameTimestampUpdated.value = true
                    }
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
    // During video recording, AUTO flash behaves identically to ON since CameraX's
    // auto-flash only triggers for still captures. The torch must be explicitly enabled.
    val isRecording = videoRecordingState !is VideoRecordingState.Inactive
    val shouldEnableTorch = isRecording &&
        (
            newTransientSettings.flashMode == FlashMode.ON ||
                newTransientSettings.flashMode == FlashMode.AUTO
            ) &&
        !isFrontFacing
    setTorch(shouldEnableTorch)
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
            "Updating device rotation from ${prevTransientSettings.deviceRotation} -> " +
                "${newTransientSettings.deviceRotation}"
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

@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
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
