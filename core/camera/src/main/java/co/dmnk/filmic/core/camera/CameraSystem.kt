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
package co.dmnk.filmic.core.camera

import android.content.ContentResolver
import androidx.camera.core.ImageCapture
import androidx.camera.core.SurfaceRequest
import co.dmnk.filmic.model.AspectRatio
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
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.flow.StateFlow
import uniffi.filmic_engine.FilmRecipe

/**
 * Data layer for camera.
 */
interface CameraSystem {
    /**
     * Initializes the camera.
     *
     * @return list of available lenses.
     */
    suspend fun initialize(
        cameraAppSettings: CameraAppSettings,
        cameraPropertiesJSONCallback: (result: String) -> Unit
    )

    /**
     * Starts the camera.
     *
     * This will start to configure the camera, but frames won't stream until a [SurfaceRequest]
     * from [getSurfaceRequest] has been fulfilled.
     *
     * The camera will run until the calling coroutine is cancelled.
     */
    suspend fun runCamera()

    suspend fun takePicture(onCaptureStarted: (() -> Unit) = {})

    /**
     * Takes a picture using the Zero Shutter Lag (ZSL) retroactive buffer.
     */
    suspend fun takeZslPicture(timestampNs: Long, onCaptureStarted: (() -> Unit) = {})

    /**
     * Takes a picture with the camera. If ignoreUri is set to true, the picture taken will be saved
     * at the default directory for pictures on device. Otherwise, it will be saved at the uri
     * location if the uri is not null. If it is null, an error will be thrown.
     */
    suspend fun takePicture(
        contentResolver: ContentResolver,
        saveLocation: SaveLocation,
        onCaptureStarted: (() -> Unit) = {}
    ): ImageCapture.OutputFileResults

    suspend fun startVideoRecording(
        saveLocation: SaveLocation,
        onVideoRecord: (OnVideoRecordEvent) -> Unit
    )

    suspend fun pauseVideoRecording()

    suspend fun resumeVideoRecording()

    suspend fun stopVideoRecording()

    fun changeZoomRatio(newZoomState: CameraZoomRatio)

    fun setTestPattern(newTestPattern: TestPattern)

    fun getSystemConstraints(): StateFlow<CameraSystemConstraints?>

    /**
     * Gets the [SurfaceRequest] required for the preview
     */
    fun getSurfaceRequest(): StateFlow<SurfaceRequest?>

    fun setShowHistogram(showHistogram: Boolean)

    fun setShowLevel(showLevel: Boolean)

    fun getHistogramData(): StateFlow<FloatArray?>

    fun getCurrentCameraState(): StateFlow<CameraState>

    fun getScreenFlashEvents(): ReceiveChannel<ScreenFlashEvent>

    fun getCurrentSettings(): StateFlow<CameraAppSettings?>

    fun setFlashMode(flashMode: FlashMode)

    fun isScreenFlashEnabled(): Boolean

    suspend fun setAspectRatio(aspectRatio: AspectRatio)

    suspend fun setVideoQuality(videoQuality: VideoQuality)

    suspend fun setLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority)

    suspend fun setLensFacing(lensFacing: LensFacing)

    suspend fun tapToFocus(x: Float, y: Float)

    suspend fun setManualFocus(focusDistance: Float?)

    suspend fun setStreamConfig(streamConfig: StreamConfig)

    suspend fun setDynamicRange(dynamicRange: DynamicRange)

    fun setDeviceRotation(deviceRotation: DeviceRotation)

    suspend fun setConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode)

    suspend fun setImageFormat(imageFormat: ImageOutputFormat)

    suspend fun setAudioEnabled(isAudioEnabled: Boolean)

    suspend fun setStabilizationMode(stabilizationMode: StabilizationMode)

    suspend fun setTargetFrameRate(targetFrameRate: Int)

    suspend fun setMaxVideoDuration(durationInMillis: Long)

    suspend fun setCaptureMode(captureMode: CaptureMode)

    fun setFilmRecipe(recipe: FilmRecipe)

    /**
     * Represents the events required for screen flash.
     */
    data class ScreenFlashEvent(val type: Type, val onComplete: () -> Unit) {
        enum class Type {
            APPLY_UI,
            CLEAR_UI
        }
    }

    companion object {
        /**
         * Applies an individual camera app setting with the given [settingExtractor] and
         * [settingApplicator] if the new setting differs from the old setting.
         */
        private suspend inline fun <R> CameraAppSettings.applyDiff(
            new: CameraAppSettings,
            settingExtractor: CameraAppSettings.() -> R,
            crossinline settingApplicator: suspend (R) -> Unit
        ) {
            val oldSetting = settingExtractor.invoke(this)
            val newSetting = settingExtractor.invoke(new)
            if (oldSetting != newSetting) {
                settingApplicator(newSetting)
            }
        }

        /**
         * Checks whether each actionable individual setting has changed and applies them to
         * [CameraSystem].
         */
        suspend fun CameraAppSettings.applyDiffs(
            new: CameraAppSettings,
            cameraSystem: CameraSystem
        ) {
            applyDiff(new, CameraAppSettings::cameraLensFacing, cameraSystem::setLensFacing)
            applyDiff(new, CameraAppSettings::flashMode, cameraSystem::setFlashMode)
            applyDiff(new, CameraAppSettings::streamConfig, cameraSystem::setStreamConfig)
            applyDiff(new, CameraAppSettings::aspectRatio, cameraSystem::setAspectRatio)
            applyDiff(new, CameraAppSettings::stabilizationMode, cameraSystem::setStabilizationMode)
            applyDiff(new, CameraAppSettings::targetFrameRate, cameraSystem::setTargetFrameRate)
            applyDiff(
                new,
                CameraAppSettings::maxVideoDurationMillis,
                cameraSystem::setMaxVideoDuration
            )
            applyDiff(new, CameraAppSettings::videoQuality, cameraSystem::setVideoQuality)
            applyDiff(new, CameraAppSettings::audioEnabled, cameraSystem::setAudioEnabled)
            applyDiff(
                new,
                CameraAppSettings::lowLightBoostPriority,
                cameraSystem::setLowLightBoostPriority
            )
            applyDiff(new, CameraAppSettings::showLevel, cameraSystem::setShowLevel)
            applyDiff(new, CameraAppSettings::showHistogram, cameraSystem::setShowHistogram)
        }
    }
}
