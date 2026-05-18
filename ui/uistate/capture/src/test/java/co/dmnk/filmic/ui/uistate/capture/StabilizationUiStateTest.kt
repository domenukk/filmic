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

import co.dmnk.filmic.model.StabilizationMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class StabilizationUiStateTest {

    @Test
    fun disabledState_supportsEquality() {
        val state1 = StabilizationUiState.Disabled
        val state2 = StabilizationUiState.Disabled

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun specificState_createsSuccessfullyWithNonAutoMode() {
        val state = StabilizationUiState.Specific(StabilizationMode.ON, active = false)

        assertEquals(StabilizationMode.ON, state.stabilizationMode)
        assertEquals(false, state.active)
    }

    @Test
    fun specificState_throwsExceptionWhenCreatedWithAutoMode() {
        assertThrows(IllegalArgumentException::class.java) {
            StabilizationUiState.Specific(StabilizationMode.AUTO, active = true)
        }
    }

    @Test
    fun autoState_createsSuccessfullyAndIsAlwaysActive() {
        val state = StabilizationUiState.Auto(StabilizationMode.AUTO)

        assertEquals(StabilizationMode.AUTO, state.stabilizationMode)
        assertTrue(state.active)
    }

    @Test
    fun stateComparisons_supportEqualityAndInequality() {
        val state1 = StabilizationUiState.Specific(StabilizationMode.ON, true)
        val state2 = StabilizationUiState.Specific(StabilizationMode.ON, true)
        val state3 = StabilizationUiState.Specific(StabilizationMode.HIGH_QUALITY, true)
        val state4 = StabilizationUiState.Specific(StabilizationMode.ON, false)
        val autoState = StabilizationUiState.Auto(StabilizationMode.AUTO)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
        assertNotEquals(state1 as Any, autoState as Any)
        assertNotEquals(state1 as Any, StabilizationUiState.Disabled as Any)
    }
}
