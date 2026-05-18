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
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class CaptureModeUiStateAdapterTest {

    private val defaultConstraints = CameraConstraints(
        supportedStabilizationModes = emptySet(),
        supportedFixedFrameRates = emptySet(),
        supportedDynamicRanges = setOf(DynamicRange.SDR, DynamicRange.HLG10),
        supportedVideoQualitiesMap = emptyMap(),
        supportedImageFormatsMap = emptyMap(),
        supportedIlluminants = emptySet(),
        supportedFlashModes = emptySet(),
        supportedZoomRange = null,
        unsupportedStabilizationFpsMap = emptyMap(),
        supportedTestPatterns = emptySet()
    )

    private val defaultAppSettings = CameraAppSettings()
    private val defaultSystemConstraints = CameraSystemConstraints(
        perLensConstraints = mapOf(defaultAppSettings.cameraLensFacing to defaultConstraints)
    )
    private val defaultCameraState = CameraState()

    @Test
    fun captureModeUiState_from_standardMode_returnsAvailableAllSelectable() {
        val uiState = CaptureModeUiState.from(
            defaultSystemConstraints,
            defaultAppSettings,
            ExternalCaptureMode.Standard
        )

        assertThat(uiState).isInstanceOf(CaptureModeUiState.Available::class.java)
        val availableState = uiState as CaptureModeUiState.Available
        assertThat(availableState.selectedCaptureMode).isEqualTo(CaptureMode.STANDARD)
        assertThat(availableState.availableCaptureModes).hasSize(3)
        assertThat(availableState.availableCaptureModes.map { it.value }).containsExactly(
            CaptureMode.STANDARD,
            CaptureMode.IMAGE_ONLY,
            CaptureMode.VIDEO_ONLY
        )
    }

    @Test
    fun captureModeUiState_updateFrom_sameState_returnsSameInstance() {
        val initialUiState = CaptureModeUiState.from(
            defaultSystemConstraints,
            defaultAppSettings,
            ExternalCaptureMode.Standard
        )

        val updatedUiState = initialUiState.updateFrom(
            defaultSystemConstraints,
            defaultAppSettings,
            ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun captureModeUiState_updateFrom_differentState_returnsNewInstance() {
        val initialUiState = CaptureModeUiState.from(
            defaultSystemConstraints,
            defaultAppSettings,
            ExternalCaptureMode.Standard
        )

        val newAppSettings = defaultAppSettings.copy(captureMode = CaptureMode.VIDEO_ONLY)
        val updatedUiState = initialUiState.updateFrom(
            defaultSystemConstraints,
            newAppSettings,
            ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
        assertThat((updatedUiState as CaptureModeUiState.Available).selectedCaptureMode)
            .isEqualTo(CaptureMode.VIDEO_ONLY)
    }

    @Test
    fun captureModeToggleUiState_from_standardMode_returnsUnavailable() {
        val appSettings = defaultAppSettings.copy(captureMode = CaptureMode.STANDARD)
        val uiState = CaptureModeToggleUiState.from(
            defaultSystemConstraints,
            appSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        assertThat(uiState).isEqualTo(CaptureModeToggleUiState.Unavailable)
    }

    @Test
    fun captureModeToggleUiState_from_recordingActive_returnsUnavailable() {
        val appSettings = defaultAppSettings.copy(captureMode = CaptureMode.IMAGE_ONLY)
        val cameraState = CameraState(
            videoRecordingState = VideoRecordingState.Active.Recording(0L, 0.0, 0L)
        )
        val uiState = CaptureModeToggleUiState.from(
            defaultSystemConstraints,
            appSettings,
            cameraState,
            ExternalCaptureMode.Standard
        )

        assertThat(uiState).isEqualTo(CaptureModeToggleUiState.Unavailable)
    }

    @Test
    fun captureModeToggleUiState_from_imageOnlyMode_returnsAvailable() {
        val appSettings = defaultAppSettings.copy(captureMode = CaptureMode.IMAGE_ONLY)
        val uiState = CaptureModeToggleUiState.from(
            defaultSystemConstraints,
            appSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        assertThat(uiState).isInstanceOf(CaptureModeToggleUiState.Available::class.java)
        val availableState = uiState as CaptureModeToggleUiState.Available
        assertThat(availableState.selectedCaptureMode).isEqualTo(CaptureMode.IMAGE_ONLY)
        assertThat(availableState.imageOnlyUiState)
            .isEqualTo(SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY))
        assertThat(availableState.videoOnlyUiState)
            .isEqualTo(SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY))
    }

    @Test
    fun captureModeToggleUiState_updateFrom_sameState_returnsSameInstance() {
        val appSettings = defaultAppSettings.copy(captureMode = CaptureMode.IMAGE_ONLY)
        val initialUiState = CaptureModeToggleUiState.from(
            defaultSystemConstraints,
            appSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        val updatedUiState = initialUiState.updateFrom(
            defaultSystemConstraints,
            appSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun captureModeToggleUiState_updateFrom_differentState_returnsNewInstance() {
        val appSettings = defaultAppSettings.copy(captureMode = CaptureMode.IMAGE_ONLY)
        val initialUiState = CaptureModeToggleUiState.from(
            defaultSystemConstraints,
            appSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        val newAppSettings = defaultAppSettings.copy(captureMode = CaptureMode.VIDEO_ONLY)
        val updatedUiState = initialUiState.updateFrom(
            defaultSystemConstraints,
            newAppSettings,
            defaultCameraState,
            ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
        assertThat((updatedUiState as CaptureModeToggleUiState.Available).selectedCaptureMode)
            .isEqualTo(CaptureMode.VIDEO_ONLY)
    }
}
