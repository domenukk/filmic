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

import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class FlipLensUiStateTest {

    private object DummyRationale : DisableRationale {
        override val testTag: String = "dummy_tag"
        override val reasonTextResId: Int = 0
    }

    @Test
    fun unavailableState() {
        val state: FlipLensUiState = FlipLensUiState.Unavailable
        assertEquals(FlipLensUiState.Unavailable, state)
    }

    @Test
    fun validAvailableInitialization() {
        val selectableBack = SingleSelectableUiState.SelectableUi(LensFacing.BACK)
        val selectableFront = SingleSelectableUiState.SelectableUi(LensFacing.FRONT)

        val state = FlipLensUiState.Available(
            selectedLensFacing = LensFacing.BACK,
            availableLensFacings = listOf(selectableBack, selectableFront)
        )

        assertEquals(LensFacing.BACK, state.selectedLensFacing)
        assertEquals(2, state.availableLensFacings.size)
    }

    @Test
    fun invalidAvailableInitialization_throwsException() {
        val selectableFront = SingleSelectableUiState.SelectableUi(LensFacing.FRONT)
        val disabledBack = SingleSelectableUiState.Disabled(LensFacing.BACK, DummyRationale)

        assertThrows(IllegalStateException::class.java) {
            FlipLensUiState.Available(
                selectedLensFacing = LensFacing.BACK,
                availableLensFacings = listOf(selectableFront, disabledBack)
            )
        }
    }
}
