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

import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class AspectRatioUiStateTest {

    private object DummyRationale : DisableRationale {
        override val testTag: String = "dummy_tag"
        override val reasonTextResId: Int = 0
    }

    @Test
    fun unavailableState() {
        val state: AspectRatioUiState = AspectRatioUiState.Unavailable
        assertEquals(AspectRatioUiState.Unavailable, state)
    }

    @Test
    fun validAvailableInitialization() {
        val selectable34 = SingleSelectableUiState.SelectableUi(AspectRatio.THREE_FOUR)
        val selectable916 = SingleSelectableUiState.SelectableUi(AspectRatio.NINE_SIXTEEN)

        val state = AspectRatioUiState.Available(
            selectedAspectRatio = AspectRatio.THREE_FOUR,
            availableAspectRatios = listOf(selectable34, selectable916)
        )

        assertEquals(AspectRatio.THREE_FOUR, state.selectedAspectRatio)
        assertEquals(2, state.availableAspectRatios.size)
    }

    @Test
    fun invalidAvailableInitialization_throwsException() {
        val selectable916 = SingleSelectableUiState.SelectableUi(AspectRatio.NINE_SIXTEEN)
        val disabled34 = SingleSelectableUiState.Disabled(AspectRatio.THREE_FOUR, DummyRationale)

        assertThrows(IllegalStateException::class.java) {
            AspectRatioUiState.Available(
                selectedAspectRatio = AspectRatio.THREE_FOUR,
                availableAspectRatios = listOf(selectable916, disabled34)
            )
        }
    }
}
