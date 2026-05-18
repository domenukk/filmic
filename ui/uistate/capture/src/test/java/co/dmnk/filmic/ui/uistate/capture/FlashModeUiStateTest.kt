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
package co.dmnk.filmic.ui.uistate.capture

import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class FlashModeUiStateTest {

    private object FakeRationale : DisableRationale {
        override val testTag = "fake_tag"
        override val reasonTextResId = 123
    }

    @Test
    fun unavailableState_supportsEquality() {
        val state1 = FlashModeUiState.Unavailable
        val state2 = FlashModeUiState.Unavailable

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun availableState_createsSuccessfullyWhenSelectedModeIsSelectable() {
        val availableModes = listOf(
            SingleSelectableUiState.SelectableUi(FlashMode.OFF),
            SingleSelectableUiState.SelectableUi(FlashMode.ON)
        )

        val state = FlashModeUiState.Available(
            selectedFlashMode = FlashMode.OFF,
            availableFlashModes = availableModes,
            isLowLightBoostActive = false
        )

        assertEquals(FlashMode.OFF, state.selectedFlashMode)
        assertEquals(availableModes, state.availableFlashModes)
        assertEquals(false, state.isLowLightBoostActive)
    }

    @Test
    fun availableState_throwsExceptionWhenSelectedModeIsNotInAvailableModes() {
        val availableModes = listOf(
            SingleSelectableUiState.SelectableUi(FlashMode.ON)
        )

        assertThrows(IllegalStateException::class.java) {
            FlashModeUiState.Available(
                selectedFlashMode = FlashMode.OFF,
                availableFlashModes = availableModes,
                isLowLightBoostActive = false
            )
        }
    }

    @Test
    fun availableState_throwsExceptionWhenSelectedModeIsDisabled() {
        val availableModes = listOf(
            SingleSelectableUiState.Disabled(FlashMode.OFF, FakeRationale),
            SingleSelectableUiState.SelectableUi(FlashMode.ON)
        )

        assertThrows(IllegalStateException::class.java) {
            FlashModeUiState.Available(
                selectedFlashMode = FlashMode.OFF,
                availableFlashModes = availableModes,
                isLowLightBoostActive = false
            )
        }
    }

    @Test
    fun availableState_supportsEqualityComparisons() {
        val availableModes = listOf(
            SingleSelectableUiState.SelectableUi(FlashMode.OFF),
            SingleSelectableUiState.SelectableUi(FlashMode.ON)
        )

        val state1 = FlashModeUiState.Available(FlashMode.OFF, availableModes, false)
        val state2 = FlashModeUiState.Available(FlashMode.OFF, availableModes, false)
        val state3 = FlashModeUiState.Available(FlashMode.ON, availableModes, false)
        val state4 = FlashModeUiState.Available(FlashMode.OFF, availableModes, true)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
        assertNotEquals(state1 as Any, FlashModeUiState.Unavailable as Any)
    }
}
