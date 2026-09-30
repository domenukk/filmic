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
package co.dmnk.filmic.core.camera.testing

import android.annotation.SuppressLint
import android.content.ContentResolver
import android.net.Uri
import androidx.camera.core.ImageCapture
import androidx.camera.core.SurfaceRequest
import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.core.camera.OnVideoRecordEvent
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.CameraZoomRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.Channel.Factory.UNLIMITED
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.update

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
    private val currentSettings = MutableStateFlow(defaultCameraSettings)

    override suspend fun initialize(
        cameraAppSettings: CameraAppSettings,
        cameraPropertiesJSONCallback: (result: String) -> Unit
    ) {
        initialized = true
    }

    override suspend fun runCamera() {
        val lensFacing = currentSettings.value.cameraLensFacing

        if (!initialized) {
            throw IllegalStateException("CameraProvider not initialized")
        }
        if (!availableLenses.contains(lensFacing)) {
            throw IllegalStateException("Requested lens not available")
        }

        currentSettings
            .onCompletion {
                useCasesBinded = false
                previewStarted = false
                recordingInProgress = false
            }.collectLatest {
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

    @SuppressLint("RestrictedApi")
    override suspend fun takePicture(
        contentResolver: ContentResolver,
        saveLocation: SaveLocation,
        onCaptureStarted: () -> Unit
    ): ImageCapture.OutputFileResults {
        takePicture(onCaptureStarted)
        return ImageCapture.OutputFileResults(null)
    }

    override suspend fun takeZslPicture(timestampNs: Long, onCaptureStarted: () -> Unit): Uri {
        onCaptureStarted()
        numPicturesTaken += 1
        return Uri.EMPTY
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

    /**
     * Test-only method to manipulate the current camera state.
     * Use this to simulate changes in the camera's lifecycle or state (e.g., recording vs not recording)
     * during tests, triggering downstream observers.
     */
    fun setCurrentCameraState(cameraState: CameraState) {
        _currentCameraState.value = cameraState
    }
    override fun changeZoomRatio(newZoomState: CameraZoomRatio) {
        zoomChanges.update { newZoomState }
    }

    override fun setTestPattern(newTestPattern: TestPattern) {
        currentSettings.update { old ->
            old.copy(debugSettings = old.debugSettings.copy(testPattern = newTestPattern))
        }
    }

    override fun setShowHistogram(showHistogram: Boolean) {
        currentSettings.update { old ->
            old.copy(showHistogram = showHistogram)
        }
    }

    override fun setShowLevel(showLevel: Boolean) {
        currentSettings.update { old ->
            old.copy(showLevel = showLevel)
        }
    }

    override fun getCurrentCameraState(): StateFlow<CameraState> = _currentCameraState.asStateFlow()

    private val _systemConstraints = MutableStateFlow<CameraSystemConstraints?>(null)

    /**
     * Test-only method to manipulate the camera system constraints.
     * Use this to simulate different device capabilities (e.g., available lenses, flash support)
     * during tests, ensuring the UI adapts correctly.
     */
    fun setSystemConstraints(systemConstraints: CameraSystemConstraints?) {
        _systemConstraints.value = systemConstraints
    }
    override fun getSystemConstraints(): StateFlow<CameraSystemConstraints?> =
        _systemConstraints.asStateFlow()

    private val _surfaceRequest = MutableStateFlow<SurfaceRequest?>(null)
    override fun getSurfaceRequest(): StateFlow<SurfaceRequest?> = _surfaceRequest.asStateFlow()

    override fun getScreenFlashEvents() = screenFlashEvents
    override fun getCurrentSettings(): StateFlow<CameraAppSettings?> = currentSettings.asStateFlow()

    override fun setFlashMode(flashMode: FlashMode) {
        currentSettings.update { old ->
            old.copy(flashMode = flashMode)
        }
    }

    override fun isScreenFlashEnabled() = isScreenFlash

    fun isPreviewStarted() = previewStarted

    override suspend fun setAspectRatio(aspectRatio: AspectRatio) {
        currentSettings.update { old ->
            old.copy(aspectRatio = aspectRatio)
        }
    }

    override suspend fun setVideoQuality(videoQuality: VideoQuality) {
        currentSettings.update { old ->
            old.copy(videoQuality = videoQuality)
        }
    }

    override suspend fun setLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority) {
        currentSettings.update { old ->
            old.copy(lowLightBoostPriority = lowLightBoostPriority)
        }
    }

    override suspend fun setLensFacing(lensFacing: LensFacing) {
        currentSettings.update { old ->
            old.copy(cameraLensFacing = lensFacing)
        }
    }

    override suspend fun tapToFocus(x: Float, y: Float) {
        // No-op in fake camera system
    }

    override fun setManualFocus(focusDistance: Float?) {
        currentSettings.update { old ->
            old.copy(manualFocusDistance = focusDistance)
        }
    }

    override suspend fun setCameraEffect(cameraEffect: CameraEffectId) {
        currentSettings.update { old ->
            old.copy(selectedCameraEffect = cameraEffect)
        }
    }

    override suspend fun setDynamicRange(dynamicRange: DynamicRange) {
        currentSettings.update { old ->
            old.copy(dynamicRange = dynamicRange)
        }
    }

    override fun setDeviceRotation(deviceRotation: DeviceRotation) {
        currentSettings.update { old ->
            old.copy(deviceRotation = deviceRotation)
        }
    }

    /** The most recent recipe passed to [setFilmRecipe], for test assertions. */
    var lastFilmRecipe: uniffi.filmic_engine.FilmRecipe? = null
        private set

    override fun setFilmRecipe(recipe: uniffi.filmic_engine.FilmRecipe) {
        lastFilmRecipe = recipe
    }

    override suspend fun setConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        currentSettings.update { old ->
            old.copy(concurrentCameraMode = concurrentCameraMode)
        }
    }

    override suspend fun setStreamConfig(streamConfig: StreamConfig) {
        currentSettings.update { old ->
            old.copy(streamConfig = streamConfig)
        }
    }

    override suspend fun setImageFormat(imageFormat: ImageOutputFormat) {
        currentSettings.update { old ->
            old.copy(imageFormat = imageFormat)
        }
    }

    override suspend fun setAudioEnabled(isAudioEnabled: Boolean) {
        currentSettings.update { old ->
            old.copy(audioEnabled = isAudioEnabled)
        }
    }

    override suspend fun setStabilizationMode(stabilizationMode: StabilizationMode) {
        currentSettings.update { old ->
            old.copy(stabilizationMode = stabilizationMode)
        }
    }

    override suspend fun setTargetFrameRate(targetFrameRate: Int) {
        currentSettings.update { old ->
            old.copy(targetFrameRate = targetFrameRate)
        }
    }

    override suspend fun setMaxVideoDuration(durationInMillis: Long) {
        currentSettings.update { old ->
            old.copy(maxVideoDurationMillis = durationInMillis)
        }
    }

    override suspend fun setCaptureMode(captureMode: CaptureMode) {
        currentSettings.update { old ->
            old.copy(captureMode = captureMode)
        }
    }
}
