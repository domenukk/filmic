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
package co.dmnk.filmic.ui.uistate

import androidx.compose.material3.SnackbarDuration
import java.util.LinkedList
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SnackBarUiStateTest {

    @Test
    fun disabledState_isSingleton() {
        val state1 = SnackBarUiState.Disabled
        val state2 = SnackBarUiState.Disabled
        assertEquals(state1, state2)
    }

    @Test
    fun enabledState_hasCorrectDefaultsAndEquality() {
        val defaultState = SnackBarUiState.Enabled()
        assertTrue(defaultState.snackBarQueue.isEmpty())

        val data1 = SnackbarData(cookie = "id_1", stringResource = 123)
        val data2 = SnackbarData(
            cookie = "id_2",
            stringResource = 456,
            duration = SnackbarDuration.Long,
            actionLabelRes = 789,
            withDismissAction = true,
            testTag = "tag"
        )

        val queue1 = LinkedList(listOf(data1))
        val queue2 = LinkedList(listOf(data1))
        val queue3 = LinkedList(listOf(data2))

        val enabled1 = SnackBarUiState.Enabled(queue1)
        val enabled2 = SnackBarUiState.Enabled(queue2)
        val enabled3 = SnackBarUiState.Enabled(queue3)

        assertEquals(enabled1, enabled2)
        assertEquals(enabled1.hashCode(), enabled2.hashCode())
        assertNotEquals(enabled1, enabled3)
        assertNotEquals(enabled1, SnackBarUiState.Disabled)
    }

    @Test
    fun snackbarData_verifiesPropertiesAndEquality() {
        val data1 = SnackbarData("cookie1", 1)
        val data2 = SnackbarData("cookie1", 1)
        val data3 = SnackbarData("cookie2", 1, SnackbarDuration.Indefinite, null, false, "test")

        assertEquals("cookie1", data1.cookie)
        assertEquals(1, data1.stringResource)
        assertEquals(SnackbarDuration.Short, data1.duration)
        assertEquals(null, data1.actionLabelRes)
        assertEquals(false, data1.withDismissAction)
        assertEquals("", data1.testTag)

        assertEquals(data1, data2)
        assertEquals(data1.hashCode(), data2.hashCode())
        assertNotEquals(data1, data3)
    }
}
