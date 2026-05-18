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

import co.dmnk.filmic.model.ConcurrentCameraMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Test

class ConcurrentCameraUiStateTest {

    @Test
    fun unavailableState_supportsEquality() {
        val state1 = ConcurrentCameraUiState.Unavailable
        val state2 = ConcurrentCameraUiState.Unavailable

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun availableState_preservesValuesAndSupportsEquality() {
        val state1 = ConcurrentCameraUiState.Available(
            selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
            isEnabled = false
        )
        val state2 = ConcurrentCameraUiState.Available(
            selectedConcurrentCameraMode = ConcurrentCameraMode.OFF,
            isEnabled = false
        )
        val state3 = ConcurrentCameraUiState.Available(
            selectedConcurrentCameraMode = ConcurrentCameraMode.DUAL,
            isEnabled = true
        )

        assertEquals(ConcurrentCameraMode.OFF, state1.selectedConcurrentCameraMode)
        assertFalse(state1.isEnabled)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())

        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, ConcurrentCameraUiState.Unavailable as Any)
    }
}
