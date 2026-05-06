/*
 * Copyright (C) 2023 The Android Open Source Project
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
package com.google.jetpackcamera.core.camera.testing

import android.annotation.SuppressLint
import android.content.ContentResolver
import androidx.camera.core.ImageCapture
import androidx.camera.core.SurfaceRequest
import com.google.jetpackcamera.core.camera.CameraState
import com.google.jetpackcamera.core.camera.CameraSystem
import com.google.jetpackcamera.core.camera.OnVideoRecordEvent
import com.google.jetpackcamera.model.AspectRatio
import com.google.jetpackcamera.model.CameraZoomRatio
import com.google.jetpackcamera.model.CaptureMode
import com.google.jetpackcamera.model.ConcurrentCameraMode
import com.google.jetpackcamera.model.DeviceRotation
import com.google.jetpackcamera.model.DynamicRange
import com.google.jetpackcamera.model.FlashMode
import com.google.jetpackcamera.model.ImageOutputFormat
import com.google.jetpackcamera.model.LensFacing
import com.google.jetpackcamera.model.LowLightBoostPriority
import com.google.jetpackcamera.model.SaveLocation
import com.google.jetpackcamera.model.StabilizationMode
import com.google.jetpackcamera.model.StreamConfig
import com.google.jetpackcamera.model.TestPattern
import com.google.jetpackcamera.model.VideoQuality
import com.google.jetpackcamera.settings.model.CameraAppSettings
import com.google.jetpackcamera.settings.model.CameraSystemConstraints
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.Channel.Factory.UNLIMITED
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.update
import uniffi.filmic_engine.FilmRecipe

class FakeCameraSystem(defaultCameraSettings: CameraAppSettings = CameraAppSettings()) :
    CameraSystem {
    private val availableLenses = listOf(LensFacing.FRONT, LensFacing.BACK)
    private var initialized = false
    private var useCasesBinded = false

    var previewStarted = false
    var numPicturesTaken = 0

    var recordingInProgress = false
    var isRecordingPaused = false

    var isLensFacingFront = false

    private var isScreenFlash = true
    private var screenFlashEvents = Channel<CameraSystem.ScreenFlashEvent>(capacity = UNLIMITED)
    private val zoomChanges = MutableStateFlow<CameraZoomRatio?>(null)
    private val currentSettings = MutableStateFlow<CameraAppSettings?>(defaultCameraSettings)

    override suspend fun initialize(
        cameraAppSettings: CameraAppSettings,
        cameraPropertiesJSONCallback: (result: String) -> Unit
    ) {
        initialized = true
    }

    override suspend fun runCamera() {
        val lensFacing = currentSettings.value?.cameraLensFacing

        if (!initialized) {
            throw IllegalStateException("CameraProvider not initialized")
        }
        if (lensFacing != null && !availableLenses.contains(lensFacing)) {
            throw IllegalStateException("Requested lens not available")
        }

        currentSettings
            .onCompletion {
                useCasesBinded = false
                previewStarted = false
                recordingInProgress = false
            }.collectLatest { settings ->
                val it = settings ?: return@collectLatest
                useCasesBinded = true
                previewStarted = true

                isLensFacingFront = it.cameraLensFacing == LensFacing.FRONT
                isScreenFlash =
                    isLensFacingFront &&
                    (it.flashMode == FlashMode.AUTO || it.flashMode == FlashMode.ON)
            }
    }

    override suspend fun takePicture(onCaptureStarted: (() -> Unit)) {
        if (!useCasesBinded) {
            throw IllegalStateException("Usecases not bound")
        }
        if (isScreenFlash) {
            screenFlashEvents.trySend(
                CameraSystem.ScreenFlashEvent(CameraSystem.ScreenFlashEvent.Type.APPLY_UI) { }
            )
            screenFlashEvents.trySend(
                CameraSystem.ScreenFlashEvent(CameraSystem.ScreenFlashEvent.Type.CLEAR_UI) { }
            )
        }
        numPicturesTaken += 1
    }

    override suspend fun takePicture(
        contentResolver: ContentResolver,
        saveLocation: SaveLocation,
        onCaptureStarted: () -> Unit
    ): ImageCapture.OutputFileResults {
        takePicture(onCaptureStarted)
        @SuppressLint("RestrictedApi")
        val result = ImageCapture.OutputFileResults(null)
        return result
    }

    fun emitScreenFlashEvent(event: CameraSystem.ScreenFlashEvent) {
        screenFlashEvents.trySend(event)
    }

    override suspend fun startVideoRecording(
        saveLocation: SaveLocation,
        onVideoRecord: (OnVideoRecordEvent) -> Unit
    ) {
        if (!useCasesBinded) {
            throw IllegalStateException("Usecases not bound")
        }
        recordingInProgress = true
    }

    override suspend fun pauseVideoRecording() {
        isRecordingPaused = true
    }

    override suspend fun resumeVideoRecording() {
        isRecordingPaused = false
    }

    override suspend fun stopVideoRecording() {
        recordingInProgress = false
    }

    private val _currentCameraState = MutableStateFlow(CameraState())
    override fun changeZoomRatio(newZoomState: CameraZoomRatio) {
        zoomChanges.update { newZoomState }
    }

    override fun setTestPattern(newTestPattern: TestPattern) {
        currentSettings.update {
            it?.copy(debugSettings = it.debugSettings.copy(testPattern = newTestPattern))
        }
    }

    override fun getCurrentCameraState(): StateFlow<CameraState> = _currentCameraState.asStateFlow()

    private val _systemConstraints = MutableStateFlow<CameraSystemConstraints?>(null)
    override fun getSystemConstraints(): StateFlow<CameraSystemConstraints?> =
        _systemConstraints.asStateFlow()

    private val _surfaceRequest = MutableStateFlow<SurfaceRequest?>(null)
    override fun getSurfaceRequest(): StateFlow<SurfaceRequest?> = _surfaceRequest.asStateFlow()

    private val _histogramData = MutableStateFlow<FloatArray?>(null)
    override fun getHistogramData(): StateFlow<FloatArray?> = _histogramData.asStateFlow()

    override fun getScreenFlashEvents() = screenFlashEvents
    override fun getCurrentSettings(): StateFlow<CameraAppSettings?> = currentSettings.asStateFlow()

    override fun setFlashMode(flashMode: FlashMode) {
        currentSettings.update { it?.copy(flashMode = flashMode) }
    }

    override fun isScreenFlashEnabled() = isScreenFlash

    fun isPreviewStarted() = previewStarted

    override suspend fun setAspectRatio(aspectRatio: AspectRatio) {
        currentSettings.update { it?.copy(aspectRatio = aspectRatio) }
    }

    override suspend fun setVideoQuality(videoQuality: VideoQuality) {
        currentSettings.update { it?.copy(videoQuality = videoQuality) }
    }

    override suspend fun setLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority) {
        currentSettings.update { it?.copy(lowLightBoostPriority = lowLightBoostPriority) }
    }

    override suspend fun setLensFacing(lensFacing: LensFacing) {
        currentSettings.update { it?.copy(cameraLensFacing = lensFacing) }
    }

    override suspend fun tapToFocus(x: Float, y: Float) {
        TODO("Not yet implemented")
    }

    override suspend fun setStreamConfig(streamConfig: StreamConfig) {
        currentSettings.update { it?.copy(streamConfig = streamConfig) }
    }

    override suspend fun setDynamicRange(dynamicRange: DynamicRange) {
        currentSettings.update { it?.copy(dynamicRange = dynamicRange) }
    }

    override fun setDeviceRotation(deviceRotation: DeviceRotation) {
        currentSettings.update { it?.copy(deviceRotation = deviceRotation) }
    }

    override suspend fun setConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        currentSettings.update { it?.copy(concurrentCameraMode = concurrentCameraMode) }
    }

    override suspend fun setImageFormat(imageFormat: ImageOutputFormat) {
        currentSettings.update { it?.copy(imageFormat = imageFormat) }
    }

    override suspend fun setAudioEnabled(isAudioEnabled: Boolean) {
        currentSettings.update { it?.copy(audioEnabled = isAudioEnabled) }
    }

    override suspend fun setStabilizationMode(stabilizationMode: StabilizationMode) {
        currentSettings.update { it?.copy(stabilizationMode = stabilizationMode) }
    }

    override suspend fun setTargetFrameRate(targetFrameRate: Int) {
        currentSettings.update { it?.copy(targetFrameRate = targetFrameRate) }
    }

    override suspend fun setMaxVideoDuration(durationInMillis: Long) {
        currentSettings.update { it?.copy(maxVideoDurationMillis = durationInMillis) }
    }

    override suspend fun setCaptureMode(captureMode: CaptureMode) {
        currentSettings.update { it?.copy(captureMode = captureMode) }
    }

    override fun setFilmRecipe(recipe: FilmRecipe) {
        // no-op for fake
    }

    override suspend fun takeZslPicture(onCaptureStarted: () -> Unit) {
        numPicturesTaken++
        onCaptureStarted()
    }

    override fun setShowHistogram(showHistogram: Boolean) {
        currentSettings.update { it?.copy(showHistogram = showHistogram) }
    }

    override fun setShowLevel(showLevel: Boolean) {
        currentSettings.update { it?.copy(showLevel = showLevel) }
    }

    override suspend fun setManualFocus(focusDistance: Float?) {
    }
}
