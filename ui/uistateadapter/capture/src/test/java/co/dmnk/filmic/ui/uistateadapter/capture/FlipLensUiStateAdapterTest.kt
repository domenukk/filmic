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

import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class FlipLensUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(cameraLensFacing = LensFacing.BACK)
    private val defaultSystemConstraints = CameraSystemConstraints(
        availableLenses = listOf(LensFacing.FRONT, LensFacing.BACK)
    )

    @Test
    fun from_returnsAvailableWithConfiguredLenses() {
        val result = FlipLensUiState.from(defaultAppSettings, defaultSystemConstraints)

        assertThat(result).isInstanceOf(FlipLensUiState.Available::class.java)
        val availableState = result as FlipLensUiState.Available
        assertThat(availableState.selectedLensFacing).isEqualTo(LensFacing.BACK)
        assertThat(availableState.availableLensFacings).containsExactly(
            SingleSelectableUiState.SelectableUi(LensFacing.FRONT),
            SingleSelectableUiState.SelectableUi(LensFacing.BACK)
        ).inOrder()
    }

    @Test
    fun updateFrom_unavailableState_returnsAvailable() {
        val unavailableState = FlipLensUiState.Unavailable
        val result = unavailableState.updateFrom(defaultAppSettings, defaultSystemConstraints)

        assertThat(result).isInstanceOf(FlipLensUiState.Available::class.java)
        assertThat((result as FlipLensUiState.Available).selectedLensFacing)
            .isEqualTo(LensFacing.BACK)
    }

    @Test
    fun updateFrom_availableStateWithNewLens_returnsUpdatedAvailable() {
        val initialState = FlipLensUiState.from(defaultAppSettings, defaultSystemConstraints)
        val newAppSettings = defaultAppSettings.copy(cameraLensFacing = LensFacing.FRONT)

        val result = initialState.updateFrom(newAppSettings, defaultSystemConstraints)

        assertThat(result).isInstanceOf(FlipLensUiState.Available::class.java)
        assertThat((result as FlipLensUiState.Available).selectedLensFacing)
            .isEqualTo(LensFacing.FRONT)
    }

    @Test
    fun updateFrom_availableStateWithAvailableModesChanged_recreatesAvailable() {
        val initialState = FlipLensUiState.from(defaultAppSettings, defaultSystemConstraints)
        val newSystemConstraints =
            CameraSystemConstraints(availableLenses = listOf(LensFacing.BACK))

        val result = initialState.updateFrom(defaultAppSettings, newSystemConstraints)

        assertThat(result).isInstanceOf(FlipLensUiState.Available::class.java)
        val availableState = result as FlipLensUiState.Available
        assertThat(availableState.availableLensFacings).containsExactly(
            SingleSelectableUiState.SelectableUi(LensFacing.BACK)
        )
    }

    @Test
    fun updateFrom_sameSettings_returnsSameInstance() {
        val initialState = FlipLensUiState.from(defaultAppSettings, defaultSystemConstraints)

        val result = initialState.updateFrom(defaultAppSettings, defaultSystemConstraints)

        assertThat(result).isSameInstanceAs(initialState)
    }
}
