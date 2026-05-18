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

import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class StreamConfigUiStateTest {

    private object FakeRationale : DisableRationale {
        override val testTag = "fake_tag"
        override val reasonTextResId = 123
    }

    @Test
    fun unavailableState_supportsEquality() {
        val state1 = StreamConfigUiState.Unavailable
        val state2 = StreamConfigUiState.Unavailable

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun availableState_createsSuccessfullyWhenSelectedConfigIsSelectable() {
        val availableConfigs = listOf(
            SingleSelectableUiState.SelectableUi(StreamConfig.SINGLE_STREAM),
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        )

        val state = StreamConfigUiState.Available(
            selectedStreamConfig = StreamConfig.SINGLE_STREAM,
            availableStreamConfigs = availableConfigs,
            isActive = true
        )

        assertEquals(StreamConfig.SINGLE_STREAM, state.selectedStreamConfig)
        assertEquals(availableConfigs, state.availableStreamConfigs)
        assertEquals(true, state.isActive)
    }

    @Test
    fun availableState_throwsExceptionWhenSelectedConfigIsNotInAvailableConfigs() {
        val availableConfigs = listOf(
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        )

        assertThrows(IllegalStateException::class.java) {
            StreamConfigUiState.Available(
                selectedStreamConfig = StreamConfig.SINGLE_STREAM,
                availableStreamConfigs = availableConfigs,
                isActive = true
            )
        }
    }

    @Test
    fun availableState_throwsExceptionWhenSelectedConfigIsDisabled() {
        val availableConfigs = listOf(
            SingleSelectableUiState.Disabled(StreamConfig.SINGLE_STREAM, FakeRationale),
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        )

        assertThrows(IllegalStateException::class.java) {
            StreamConfigUiState.Available(
                selectedStreamConfig = StreamConfig.SINGLE_STREAM,
                availableStreamConfigs = availableConfigs,
                isActive = true
            )
        }
    }

    @Test
    fun availableState_supportsEqualityComparisons() {
        val availableConfigs = listOf(
            SingleSelectableUiState.SelectableUi(StreamConfig.SINGLE_STREAM),
            SingleSelectableUiState.SelectableUi(StreamConfig.MULTI_STREAM)
        )

        val state1 = StreamConfigUiState.Available(
            StreamConfig.SINGLE_STREAM,
            availableConfigs,
            true
        )
        val state2 = StreamConfigUiState.Available(
            StreamConfig.SINGLE_STREAM,
            availableConfigs,
            true
        )
        val state3 = StreamConfigUiState.Available(
            StreamConfig.MULTI_STREAM,
            availableConfigs,
            true
        )
        val state4 = StreamConfigUiState.Available(
            StreamConfig.SINGLE_STREAM,
            availableConfigs,
            false
        )

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
        assertNotEquals(state1 as Any, StreamConfigUiState.Unavailable as Any)
    }
}
