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
import co.dmnk.filmic.ui.uistate.capture.ElapsedTimeUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class ElapsedTimeUiStateAdapterTest {

    @Test
    fun from_startingRecording_returnsZero() {
        val cameraState = CameraState(videoRecordingState = VideoRecordingState.Starting())

        val uiState = ElapsedTimeUiState.from(cameraState)

        assertThat(uiState).isEqualTo(ElapsedTimeUiState.Enabled(0L))
    }

    @Test
    fun from_activeRecording_returnsElapsedTime() {
        val activeState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 10.0,
            elapsedTimeNanos = 123456789L
        )
        val cameraState = CameraState(videoRecordingState = activeState)

        val uiState = ElapsedTimeUiState.from(cameraState)

        assertThat(uiState).isEqualTo(ElapsedTimeUiState.Enabled(123456789L))
    }

    @Test
    fun from_inactiveRecording_returnsFinalElapsedTime() {
        val inactiveState = VideoRecordingState.Inactive(finalElapsedTimeNanos = 987654321L)
        val cameraState = CameraState(videoRecordingState = inactiveState)

        val uiState = ElapsedTimeUiState.from(cameraState)

        assertThat(uiState).isEqualTo(ElapsedTimeUiState.Enabled(987654321L))
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val activeState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 0.0,
            elapsedTimeNanos = 1000L
        )
        val cameraState = CameraState(videoRecordingState = activeState)

        val initialUiState = ElapsedTimeUiState.from(cameraState)
        val updatedUiState = initialUiState.updateFrom(cameraState)

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialActiveState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 0.0,
            elapsedTimeNanos = 1000L
        )
        val initialCameraState = CameraState(videoRecordingState = initialActiveState)

        val initialUiState = ElapsedTimeUiState.from(initialCameraState)

        val newActiveState = VideoRecordingState.Active.Recording(
            maxDurationMillis = 0L,
            audioAmplitude = 0.0,
            elapsedTimeNanos = 2000L
        )
        val newCameraState = CameraState(videoRecordingState = newActiveState)

        val updatedUiState = initialUiState.updateFrom(newCameraState)

        assertThat(updatedUiState).isEqualTo(ElapsedTimeUiState.Enabled(2000L))
        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
    }
}
