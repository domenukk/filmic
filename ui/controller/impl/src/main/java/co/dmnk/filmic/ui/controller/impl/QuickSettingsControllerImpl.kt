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

import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.ui.controller.quicksettings.QuickSettingsController
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.FocusedQuickSetting
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch

/**
 * Implementation of [QuickSettingsController] that interacts with [CameraSystem] and updates
 * [trackedCaptureUiState].
 *
 * @param trackedCaptureUiState The state flow to update with quick settings information.
 * @param scope The coroutine scope for launching camera operations.
 * @param cameraSystem The camera system to control.
 * @param externalCaptureMode The current external capture mode.
 * @param coroutineContext The [CoroutineContext] for launching coroutines.
 */
class QuickSettingsControllerImpl(
    private val trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState>,
    private val cameraSystem: CameraSystem,
    private val externalCaptureMode: ExternalCaptureMode,
    coroutineContext: CoroutineContext
) : QuickSettingsController {
    private val job = Job(parent = coroutineContext[Job.Key])
    private val scope = CoroutineScope(coroutineContext + job)
    override fun toggleQuickSettings() {
        trackedCaptureUiState.update { old ->
            old.copy(isQuickSettingsOpen = !old.isQuickSettingsOpen)
        }
    }

    override fun setFocusedSetting(focusedQuickSetting: FocusedQuickSetting) {
        trackedCaptureUiState.update { old ->
            old.copy(focusedQuickSetting = focusedQuickSetting)
        }
    }

    override fun setLensFacing(lensFace: LensFacing) {
        scope.launch {
            // apply to cameraSystem
            cameraSystem.setLensFacing(lensFace)
        }
    }

    override fun setFlash(flashMode: FlashMode) {
        scope.launch {
            // apply to cameraSystem
            cameraSystem.setFlashMode(flashMode)
        }
    }

    override fun setAspectRatio(aspectRatio: AspectRatio) {
        scope.launch {
            cameraSystem.setAspectRatio(aspectRatio)
        }
    }

    override fun setDynamicRange(dynamicRange: DynamicRange) {
        if (externalCaptureMode != ExternalCaptureMode.ImageCapture &&
            externalCaptureMode != ExternalCaptureMode.MultipleImageCapture
        ) {
            scope.launch {
                cameraSystem.setDynamicRange(dynamicRange)
            }
        }
    }

    override fun setImageFormat(imageOutputFormat: ImageOutputFormat) {
        if (externalCaptureMode != ExternalCaptureMode.VideoCapture) {
            scope.launch {
                cameraSystem.setImageFormat(imageOutputFormat)
            }
        }
    }

    override fun setCaptureMode(captureMode: CaptureMode) {
        scope.launch {
            cameraSystem.setCaptureMode(captureMode)
        }
    }

    override fun setStreamConfig(streamConfig: StreamConfig) {
        scope.launch {
            cameraSystem.setStreamConfig(streamConfig)
        }
    }

    override fun setConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        scope.launch {
            cameraSystem.setConcurrentCameraMode(concurrentCameraMode)
        }
    }

    override fun setShowHistogram(showHistogram: Boolean) {
        scope.launch {
            cameraSystem.setShowHistogram(showHistogram)
        }
    }

    override fun setShowLevel(showLevel: Boolean) {
        scope.launch {
            cameraSystem.setShowLevel(showLevel)
        }
    }

    override fun setGridLines(showGridLines: Boolean) {
        trackedCaptureUiState.update { old ->
            old.copy(gridLinesEnabled = showGridLines)
        }
    }

    /**
     * Initiates the cancellation of this controller's scope and returns its Job.
     * To wait for cancellation to complete, call .join() on the returned Job.
     */
    fun cancelScope(): Job {
        scope.cancel()
        return scope.coroutineContext.job
    }
}
