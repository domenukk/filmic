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

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class AspectRatioUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(aspectRatio = AspectRatio.NINE_SIXTEEN)

    @Test
    fun from_returnsAvailableWithConfiguredAspectRatios() {
        val result = AspectRatioUiState.from(defaultAppSettings)

        assertThat(result).isInstanceOf(AspectRatioUiState.Available::class.java)
        val availableState = result as AspectRatioUiState.Available
        assertThat(availableState.selectedAspectRatio).isEqualTo(AspectRatio.NINE_SIXTEEN)
        assertThat(availableState.availableAspectRatios).containsExactly(
            SingleSelectableUiState.SelectableUi(AspectRatio.NINE_SIXTEEN),
            SingleSelectableUiState.SelectableUi(AspectRatio.THREE_FOUR),
            SingleSelectableUiState.SelectableUi(AspectRatio.ONE_ONE)
        ).inOrder()
    }

    @Test
    fun updateFrom_unavailableState_returnsAvailable() {
        val unavailableState = AspectRatioUiState.Unavailable
        val result = unavailableState.updateFrom(defaultAppSettings)

        assertThat(result).isInstanceOf(AspectRatioUiState.Available::class.java)
        assertThat((result as AspectRatioUiState.Available).selectedAspectRatio)
            .isEqualTo(AspectRatio.NINE_SIXTEEN)
    }

    @Test
    fun updateFrom_availableStateWithNewRatio_returnsUpdatedAvailable() {
        val initialState = AspectRatioUiState.from(defaultAppSettings)
        val newAppSettings = defaultAppSettings.copy(aspectRatio = AspectRatio.THREE_FOUR)

        val result = initialState.updateFrom(newAppSettings)

        assertThat(result).isInstanceOf(AspectRatioUiState.Available::class.java)
        assertThat((result as AspectRatioUiState.Available).selectedAspectRatio)
            .isEqualTo(AspectRatio.THREE_FOUR)
    }

    @Test
    fun updateFrom_availableStateWithSameRatio_returnsSameInstance() {
        val initialState = AspectRatioUiState.from(defaultAppSettings)

        val result = initialState.updateFrom(defaultAppSettings)

        assertThat(result).isSameInstanceAs(initialState)
    }
}
