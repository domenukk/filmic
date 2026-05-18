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

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class ElapsedTimeUiStateTest {

    @Test
    fun unavailableState() {
        val state: ElapsedTimeUiState = ElapsedTimeUiState.Unavailable
        assertEquals(ElapsedTimeUiState.Unavailable, state)
    }

    @Test
    fun enabledState() {
        val state1 = ElapsedTimeUiState.Enabled(1000L)
        val state2 = ElapsedTimeUiState.Enabled(1000L)
        val state3 = ElapsedTimeUiState.Enabled(2000L)

        assertEquals(1000L, state1.elapsedTimeNanos)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, ElapsedTimeUiState.Unavailable as Any)
    }
}
