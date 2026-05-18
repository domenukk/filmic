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
package co.dmnk.filmic.ui.uistate.postcapture

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class DeleteButtonUiStateTest {

    @Test
    fun readyState_isSingleton() {
        val state1 = DeleteButtonUiState.Ready
        val state2 = DeleteButtonUiState.Ready
        assertEquals(state1, state2)
    }

    @Test
    fun unavailableState_isSingleton() {
        val state1 = DeleteButtonUiState.Unavailable
        val state2 = DeleteButtonUiState.Unavailable
        assertEquals(state1, state2)
    }

    @Test
    fun states_areDistinct() {
        assertNotEquals(DeleteButtonUiState.Ready, DeleteButtonUiState.Unavailable)
    }
}
