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

import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.StreamConfigUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class StreamConfigsUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(
        streamConfig = StreamConfig.SINGLE_STREAM,
        concurrentCameraMode = ConcurrentCameraMode.OFF,
        imageFormat = ImageOutputFormat.JPEG
    )

    @Test
    fun from_defaultSettings_returnsAvailableAndActive() {
        val result = StreamConfigUiState.from(defaultAppSettings)

        assertThat(result).isInstanceOf(StreamConfigUiState.Available::class.java)
        val availableState = result as StreamConfigUiState.Available
        assertThat(availableState.selectedStreamConfig).isEqualTo(StreamConfig.SINGLE_STREAM)
        assertThat(availableState.isActive).isTrue()
        assertThat(availableState.availableStreamConfigs).containsExactly(
            SingleSelectableUiState.SelectableUi(StreamConfig.SINGLE_STREAM),
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        ).inOrder()
    }

    @Test
    fun from_concurrentCameraDual_returnsAvailableAndInactive() {
        val appSettings = defaultAppSettings.copy(concurrentCameraMode = ConcurrentCameraMode.DUAL)
        val result = StreamConfigUiState.from(appSettings)

        assertThat(result).isInstanceOf(StreamConfigUiState.Available::class.java)
        val availableState = result as StreamConfigUiState.Available
        assertThat(availableState.isActive).isFalse()
    }

    @Test
    fun from_imageFormatUltraHdr_returnsAvailableAndInactive() {
        val appSettings = defaultAppSettings.copy(imageFormat = ImageOutputFormat.JPEG_ULTRA_HDR)
        val result = StreamConfigUiState.from(appSettings)

        assertThat(result).isInstanceOf(StreamConfigUiState.Available::class.java)
        val availableState = result as StreamConfigUiState.Available
        assertThat(availableState.isActive).isFalse()
    }
}
