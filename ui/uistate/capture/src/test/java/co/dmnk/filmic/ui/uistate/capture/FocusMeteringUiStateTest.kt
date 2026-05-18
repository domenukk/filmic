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

import androidx.compose.ui.geometry.Offset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FocusMeteringUiStateTest {

    @Test
    fun unspecifiedState_supportsEquality() {
        val state1 = FocusMeteringUiState.Unspecified
        val state2 = FocusMeteringUiState.Unspecified

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun specifiedState_preservesCoordinatesAndStatusAndSupportsEquality() {
        val offset1 = Offset(100f, 200f)
        val offset2 = Offset(300f, 400f)

        val state1 = FocusMeteringUiState.Specified(offset1, FocusMeteringUiState.Status.RUNNING)
        val state2 = FocusMeteringUiState.Specified(offset1, FocusMeteringUiState.Status.RUNNING)
        val state3 = FocusMeteringUiState.Specified(offset2, FocusMeteringUiState.Status.RUNNING)
        val state4 = FocusMeteringUiState.Specified(offset1, FocusMeteringUiState.Status.SUCCESS)

        assertEquals(offset1, state1.surfaceCoordinates)
        assertEquals(FocusMeteringUiState.Status.RUNNING, state1.status)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())

        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
        assertNotEquals(state1 as Any, FocusMeteringUiState.Unspecified as Any)
    }

    @Test
    fun statusEnum_containsExpectedValues() {
        val statuses = FocusMeteringUiState.Status.entries
        assertEquals(4, statuses.size)
        assertTrue(statuses.contains(FocusMeteringUiState.Status.RUNNING))
        assertTrue(statuses.contains(FocusMeteringUiState.Status.SUCCESS))
        assertTrue(statuses.contains(FocusMeteringUiState.Status.FAILURE))
        assertTrue(statuses.contains(FocusMeteringUiState.Status.CANCELLED))
    }
}
