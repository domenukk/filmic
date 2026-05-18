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
package co.dmnk.filmic.ui.uistateadapter

import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Test

class UtilsTest {
    @Test
    fun getSelectableListFromValues_filtersAndWrapsCorrectly() {
        val valueSet = setOf(2, 3)
        val filteringList = listOf(1, 2, 3, 4)

        val result = Utils.getSelectableListFromValues(valueSet, filteringList)

        val expected = listOf(
            SingleSelectableUiState.SelectableUi(2),
            SingleSelectableUiState.SelectableUi(3)
        )
        assertEquals(expected, result)
    }
}
