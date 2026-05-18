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

import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class CaptureModeUiStateTest {

    private object DummyRationale : DisableRationale {
        override val testTag: String = "dummy_tag"
        override val reasonTextResId: Int = 0
    }

    @Test
    fun validAvailableInitialization() {
        val selectableStandard = SingleSelectableUiState.SelectableUi(CaptureMode.STANDARD)
        val selectableVideo = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)

        val state = CaptureModeUiState.Available(
            selectedCaptureMode = CaptureMode.STANDARD,
            availableCaptureModes = listOf(selectableStandard, selectableVideo)
        )

        assertEquals(CaptureMode.STANDARD, state.selectedCaptureMode)
        assertEquals(2, state.availableCaptureModes.size)
    }

    @Test
    fun invalidAvailableInitialization_throwsException() {
        val selectableVideo = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)
        val disabledStandard = SingleSelectableUiState.Disabled(
            CaptureMode.STANDARD,
            DummyRationale
        )

        assertThrows(IllegalStateException::class.java) {
            CaptureModeUiState.Available(
                selectedCaptureMode = CaptureMode.STANDARD,
                availableCaptureModes = listOf(selectableVideo, disabledStandard)
            )
        }
    }

    @Test
    fun isCaptureModeSelectable_availableState() {
        val selectableStandard = SingleSelectableUiState.SelectableUi(CaptureMode.STANDARD)
        val disabledVideo = SingleSelectableUiState.Disabled(CaptureMode.VIDEO_ONLY, DummyRationale)

        val state = CaptureModeUiState.Available(
            selectedCaptureMode = CaptureMode.STANDARD,
            availableCaptureModes = listOf(selectableStandard, disabledVideo)
        )

        with(state) {
            assertTrue(isCaptureModeSelectable(CaptureMode.STANDARD))
            assertFalse(isCaptureModeSelectable(CaptureMode.VIDEO_ONLY))
            assertFalse(isCaptureModeSelectable(CaptureMode.IMAGE_ONLY))
        }
    }

    @Test
    fun isCaptureModeSelectable_unavailableState() {
        val state = CaptureModeUiState.Unavailable

        with(state) {
            assertFalse(isCaptureModeSelectable(CaptureMode.STANDARD))
        }
    }

    @Test
    fun findSelectableStateFor_availableState() {
        val selectableStandard = SingleSelectableUiState.SelectableUi(CaptureMode.STANDARD)
        val disabledVideo = SingleSelectableUiState.Disabled(CaptureMode.VIDEO_ONLY, DummyRationale)

        val state = CaptureModeUiState.Available(
            selectedCaptureMode = CaptureMode.STANDARD,
            availableCaptureModes = listOf(selectableStandard, disabledVideo)
        )

        with(state) {
            assertEquals(selectableStandard, findSelectableStateFor(CaptureMode.STANDARD))
            assertEquals(disabledVideo, findSelectableStateFor(CaptureMode.VIDEO_ONLY))
            assertNull(findSelectableStateFor(CaptureMode.IMAGE_ONLY))
        }
    }

    @Test
    fun findSelectableStateFor_unavailableState() {
        val state = CaptureModeUiState.Unavailable

        with(state) {
            assertNull(findSelectableStateFor(CaptureMode.STANDARD))
        }
    }
}
