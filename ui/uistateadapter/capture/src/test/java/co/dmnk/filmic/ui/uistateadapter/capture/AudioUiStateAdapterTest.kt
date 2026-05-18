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
package co.dmnk.filmic.ui.uistateadapter.capture

import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.capture.AudioUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class AudioUiStateAdapterTest {

    @Test
    fun from_audioDisabled_returnsMute() {
        val appSettings = CameraAppSettings(audioEnabled = false)
        val cameraState = CameraState()

        val uiState = AudioUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(AudioUiState.Enabled.Mute)
    }

    @Test
    fun from_audioEnabledAndRecordingInactive_returnsOnWithZeroAmplitude() {
        val appSettings = CameraAppSettings(audioEnabled = true)
        val cameraState = CameraState(videoRecordingState = VideoRecordingState.Inactive())

        val uiState = AudioUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(AudioUiState.Enabled.On(0.0))
    }

    @Test
    fun from_audioEnabledAndRecordingActive_returnsOnWithAmplitude() {
        val appSettings = CameraAppSettings(audioEnabled = true)
        val recordingState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 42.5,
            elapsedTimeNanos = 1000L
        )
        val cameraState = CameraState(videoRecordingState = recordingState)

        val uiState = AudioUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(AudioUiState.Enabled.On(42.5))
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val appSettings = CameraAppSettings(audioEnabled = true)
        val cameraState = CameraState(videoRecordingState = VideoRecordingState.Inactive())

        val initialUiState = AudioUiState.from(appSettings, cameraState)
        val updatedUiState = initialUiState.updateFrom(appSettings, cameraState)

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val appSettings = CameraAppSettings(audioEnabled = true)
        val initialCameraState = CameraState(videoRecordingState = VideoRecordingState.Inactive())

        val initialUiState = AudioUiState.from(appSettings, initialCameraState)

        val newRecordingState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 85.0,
            elapsedTimeNanos = 1000L
        )
        val newCameraState = CameraState(videoRecordingState = newRecordingState)

        val updatedUiState = initialUiState.updateFrom(appSettings, newCameraState)

        assertThat(updatedUiState).isEqualTo(AudioUiState.Enabled.On(85.0))
        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
    }
}
