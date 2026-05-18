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

import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState
import co.dmnk.filmic.ui.uistate.capture.ConcurrentCameraUiState
import co.dmnk.filmic.ui.uistate.capture.StreamConfigUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class ConcurrentCameraUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(
        concurrentCameraMode = ConcurrentCameraMode.OFF,
        dynamicRange = DynamicRange.SDR,
        imageFormat = ImageOutputFormat.JPEG,
        flashMode = FlashMode.OFF
    )

    private val defaultSystemConstraints = CameraSystemConstraints(
        concurrentCamerasSupported = true
    )

    private val defaultCaptureModeUiState = CaptureModeUiState.Available(
        selectedCaptureMode = CaptureMode.STANDARD,
        availableCaptureModes = listOf(SingleSelectableUiState.SelectableUi(CaptureMode.STANDARD))
    )

    private val defaultStreamConfigUiState = StreamConfigUiState.Available(
        selectedStreamConfig = StreamConfig.MULTI_STREAM,
        availableStreamConfigs = listOf(
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        ),
        isActive = true
    )

    @Test
    fun from_allConditionsMet_returnsEnabled() {
        val result = ConcurrentCameraUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = defaultSystemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeUiState = defaultCaptureModeUiState,
            streamConfigUiState = defaultStreamConfigUiState
        )

        assertThat(result).isEqualTo(
            ConcurrentCameraUiState.Available(
                selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
                isEnabled = true
            )
        )
    }

    @Test
    fun from_concurrentCamerasNotSupported_returnsDisabled() {
        val result = ConcurrentCameraUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = defaultSystemConstraints.copy(concurrentCamerasSupported = false),
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeUiState = defaultCaptureModeUiState,
            streamConfigUiState = defaultStreamConfigUiState
        )

        assertThat(result).isEqualTo(
            ConcurrentCameraUiState.Available(
                selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
                isEnabled = false
            )
        )
    }

    @Test
    fun from_externalCaptureModeImage_returnsDisabled() {
        val result = ConcurrentCameraUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = defaultSystemConstraints,
            externalCaptureMode = ExternalCaptureMode.ImageCapture,
            captureModeUiState = defaultCaptureModeUiState,
            streamConfigUiState = defaultStreamConfigUiState
        )

        assertThat(result).isEqualTo(
            ConcurrentCameraUiState.Available(
                selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
                isEnabled = false
            )
        )
    }

    @Test
    fun from_captureModeImageOnly_returnsDisabled() {
        val captureModeUiState = CaptureModeUiState.Available(
            selectedCaptureMode = CaptureMode.IMAGE_ONLY,
            availableCaptureModes = listOf(
                SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY)
            )
        )
        val result = ConcurrentCameraUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = defaultSystemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeUiState = captureModeUiState,
            streamConfigUiState = defaultStreamConfigUiState
        )

        assertThat(result).isEqualTo(
            ConcurrentCameraUiState.Available(
                selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
                isEnabled = false
            )
        )
    }

    @Test
    fun from_streamConfigSingleStream_returnsDisabled() {
        val streamConfigUiState = StreamConfigUiState.Available(
            selectedStreamConfig = StreamConfig.SINGLE_STREAM,
            availableStreamConfigs = listOf(
                SingleSelectableUiState.SelectableUi(StreamConfig.SINGLE_STREAM)
            ),
            isActive = true
        )
        val result = ConcurrentCameraUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = defaultSystemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeUiState = defaultCaptureModeUiState,
            streamConfigUiState = streamConfigUiState
        )

        assertThat(result).isEqualTo(
            ConcurrentCameraUiState.Available(
                selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
                isEnabled = false
            )
        )
    }
}
