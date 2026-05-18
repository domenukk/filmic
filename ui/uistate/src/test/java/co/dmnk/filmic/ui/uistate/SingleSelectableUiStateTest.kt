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

import android.content.Context
import io.mockk.every
import io.mockk.mockk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class SingleSelectableUiStateTest {

    private object FakeRationale : DisableRationale {
        override val testTag = "fake_tag"
        override val reasonTextResId = 12345
    }

    private object AnotherFakeRationale : DisableRationale {
        override val testTag = "another_fake_tag"
        override val reasonTextResId = 67890
    }

    @Test
    fun selectableUi_preservesValueAndSupportsEquality() {
        val state1 = SingleSelectableUiState.SelectableUi("Option A")
        val state2 = SingleSelectableUiState.SelectableUi("Option A")
        val state3 = SingleSelectableUiState.SelectableUi("Option B")

        assertEquals("Option A", state1.value)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
    }

    @Test
    fun disabledUi_preservesValueAndRationaleAndSupportsEquality() {
        val state1 = SingleSelectableUiState.Disabled("Option A", FakeRationale)
        val state2 = SingleSelectableUiState.Disabled("Option A", FakeRationale)
        val state3 = SingleSelectableUiState.Disabled("Option A", AnotherFakeRationale)
        val state4 = SingleSelectableUiState.Disabled("Option B", FakeRationale)

        assertEquals("Option A", state1.value)
        assertEquals(FakeRationale, state1.disabledReason)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
    }

    @Test
    fun disableRationale_getDisplayMessage_returnsCorrectStringFromContext() {
        val mockContext = mockk<Context>()
        every { mockContext.getString(12345) } returns "Disabled Reason Message"

        val rationale: DisableRationale = FakeRationale
        val message = rationale.getDisplayMessage(mockContext)

        assertEquals("Disabled Reason Message", message)
    }
}
