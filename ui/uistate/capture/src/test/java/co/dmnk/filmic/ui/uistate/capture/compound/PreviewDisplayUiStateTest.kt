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
package co.dmnk.filmic.ui.uistate.capture.compound

import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class PreviewDisplayUiStateTest {

    @Test
    fun previewDisplayUiState_hasCorrectDefaults() {
        val state = PreviewDisplayUiState(aspectRatioUiState = AspectRatioUiState.Unavailable)
        assertEquals(0L, state.lastBlinkTimeStamp)
        assertEquals(AspectRatioUiState.Unavailable, state.aspectRatioUiState)
    }

    @Test
    fun previewDisplayUiState_equalityAndInequality() {
        val state1 = PreviewDisplayUiState(100L, AspectRatioUiState.Unavailable)
        val state2 = PreviewDisplayUiState(100L, AspectRatioUiState.Unavailable)
        val state3 = PreviewDisplayUiState(200L, AspectRatioUiState.Unavailable)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
    }
}
