/*
 * Copyright (C) 2025 The Android Open Source Project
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
package co.dmnk.filmic.ui.uistateadapter.capture

import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.capture.AudioUiState

/**
 * Creates an [AudioUiState] from the given camera application settings.
 *
 * @param cameraAppSettings The current settings of the camera application.
 * @param cameraState The current state of the camera, used to get the audio amplitude.
 * @return [AudioUiState.Enabled.On] if audio is enabled, containing the current amplitude,
 * or [AudioUiState.Enabled.Mute] if audio is disabled.
 */
fun AudioUiState.Companion.from(
    cameraAppSettings: CameraAppSettings,
    cameraState: CameraState
): AudioUiState = if (cameraAppSettings.audioEnabled) {
    val videoRecordingState = cameraState.videoRecordingState
    if (videoRecordingState is VideoRecordingState.Active) {
        AudioUiState.Enabled.On(videoRecordingState.audioAmplitude)
    } else {
        AudioUiState.Enabled.On(0.0)
    }
} else {
    AudioUiState.Enabled.Mute
}

fun AudioUiState.updateFrom(
    cameraAppSettings: CameraAppSettings,
    cameraState: CameraState
): AudioUiState {
    val newState = AudioUiState.from(cameraAppSettings, cameraState)
    return if (this == newState) this else newState
}
