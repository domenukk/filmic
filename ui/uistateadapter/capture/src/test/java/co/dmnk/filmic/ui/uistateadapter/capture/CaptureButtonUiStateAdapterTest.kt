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
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.capture.CaptureButtonUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class CaptureButtonUiStateAdapterTest {
    private val defaultCameraAppSettings = CameraAppSettings(captureMode = CaptureMode.STANDARD)
    private val defaultCameraState = CameraState(isCameraRunning = true)

    @Test
    fun from_cameraNotRunning_returnsIdleAndDisabled() {
        val cameraState = CameraState(isCameraRunning = false)
        val uiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        assertThat(uiState).isInstanceOf(CaptureButtonUiState.Enabled.Idle::class.java)
        assertThat(uiState.isEnabled).isFalse()
        assertThat((uiState as CaptureButtonUiState.Enabled.Idle).captureMode)
            .isEqualTo(CaptureMode.STANDARD)
    }

    @Test
    fun from_cameraRunning_recordingInactive_returnsIdleAndEnabled() {
        val cameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Inactive()
        )
        val uiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        assertThat(uiState).isInstanceOf(CaptureButtonUiState.Enabled.Idle::class.java)
        assertThat(uiState.isEnabled).isTrue()
        assertThat((uiState as CaptureButtonUiState.Enabled.Idle).captureMode)
            .isEqualTo(CaptureMode.STANDARD)
    }

    @Test
    fun from_cameraRunning_recordingPressed_returnsPressedRecording() {
        val cameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Active.Recording(0L, 0.0, 0L)
        )
        val uiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        assertThat(uiState)
            .isInstanceOf(CaptureButtonUiState.Enabled.Recording.PressedRecording::class.java)
        assertThat(uiState.isEnabled).isTrue()
    }

    @Test
    fun from_cameraRunning_recordingLocked_returnsLockedRecording() {
        val cameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Active.Recording(0L, 0.0, 0L)
        )
        val uiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = true
        )

        assertThat(uiState)
            .isInstanceOf(CaptureButtonUiState.Enabled.Recording.LockedRecording::class.java)
        assertThat(uiState.isEnabled).isTrue()
    }

    @Test
    fun from_cameraRunning_recordingStarting_returnsIdleAndEnabled() {
        val cameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Starting(null)
        )
        val uiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        assertThat(uiState).isInstanceOf(CaptureButtonUiState.Enabled.Idle::class.java)
        assertThat(uiState.isEnabled).isTrue()
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val cameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Inactive()
        )
        val initialUiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        val updatedUiState = initialUiState.updateFrom(
            defaultCameraAppSettings,
            cameraState,
            lockedState = false
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialCameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Inactive()
        )
        val initialUiState = CaptureButtonUiState.from(
            defaultCameraAppSettings,
            initialCameraState,
            lockedState = false
        )

        val newCameraState = defaultCameraState.copy(
            videoRecordingState = VideoRecordingState.Active.Recording(0L, 0.0, 0L)
        )
        val updatedUiState = initialUiState.updateFrom(
            defaultCameraAppSettings,
            newCameraState,
            lockedState = true
        )

        assertThat(updatedUiState)
            .isInstanceOf(CaptureButtonUiState.Enabled.Recording.LockedRecording::class.java)
        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
    }
}
