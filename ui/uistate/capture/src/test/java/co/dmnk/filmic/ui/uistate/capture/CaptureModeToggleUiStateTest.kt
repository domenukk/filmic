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
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class CaptureModeToggleUiStateTest {

    private object FakeRationale : DisableRationale {
        override val testTag = "fake_tag"
        override val reasonTextResId = 123
    }

    @Test
    fun unavailableState_supportsEquality() {
        val state1 = CaptureModeToggleUiState.Unavailable
        val state2 = CaptureModeToggleUiState.Unavailable

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
    }

    @Test
    fun availableState_createsSuccessfullyWithValidSelectedMode() {
        val imageState = SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY)
        val videoState = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)

        val state = CaptureModeToggleUiState.Available(
            selectedCaptureMode = CaptureMode.IMAGE_ONLY,
            imageOnlyUiState = imageState,
            videoOnlyUiState = videoState
        )

        assertEquals(CaptureMode.IMAGE_ONLY, state.selectedCaptureMode)
        assertEquals(imageState, state.imageOnlyUiState)
        assertEquals(videoState, state.videoOnlyUiState)
    }

    @Test
    fun availableState_throwsExceptionWhenSelectedModeIsInvalid() {
        val imageState = SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY)
        val videoState = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)

        assertThrows(IllegalStateException::class.java) {
            CaptureModeToggleUiState.Available(
                selectedCaptureMode = CaptureMode.STANDARD,
                imageOnlyUiState = imageState,
                videoOnlyUiState = videoState
            )
        }
    }

    @Test
    fun extensionFunctions_workCorrectlyOnAvailableState() {
        val imageState = SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY)
        val videoState = SingleSelectableUiState.Disabled(CaptureMode.VIDEO_ONLY, FakeRationale)

        val state: CaptureModeToggleUiState = CaptureModeToggleUiState.Available(
            selectedCaptureMode = CaptureMode.IMAGE_ONLY,
            imageOnlyUiState = imageState,
            videoOnlyUiState = videoState
        )

        state.run {
            assertTrue(isCaptureModeSelectable(CaptureMode.IMAGE_ONLY))
            assertFalse(isCaptureModeSelectable(CaptureMode.VIDEO_ONLY))
            assertFalse(isCaptureModeSelectable(CaptureMode.STANDARD))

            assertEquals(imageState, findSelectableStateFor(CaptureMode.IMAGE_ONLY))
            assertEquals(videoState, findSelectableStateFor(CaptureMode.VIDEO_ONLY))
        }
    }

    @Test
    fun extensionFunctions_workCorrectlyOnUnavailableState() {
        val state: CaptureModeToggleUiState = CaptureModeToggleUiState.Unavailable

        state.run {
            assertFalse(isCaptureModeSelectable(CaptureMode.IMAGE_ONLY))
            assertFalse(isCaptureModeSelectable(CaptureMode.VIDEO_ONLY))

            assertNull(findSelectableStateFor(CaptureMode.IMAGE_ONLY))
            assertNull(findSelectableStateFor(CaptureMode.VIDEO_ONLY))
        }
    }

    @Test
    fun availableState_supportsEqualityComparisons() {
        val imageState = SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY)
        val videoState = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)
        val disabledVideoState = SingleSelectableUiState.Disabled(
            CaptureMode.VIDEO_ONLY,
            FakeRationale
        )

        val state1 = CaptureModeToggleUiState.Available(
            CaptureMode.IMAGE_ONLY,
            imageState,
            videoState
        )
        val state2 = CaptureModeToggleUiState.Available(
            CaptureMode.IMAGE_ONLY,
            imageState,
            videoState
        )
        val state3 = CaptureModeToggleUiState.Available(
            CaptureMode.VIDEO_ONLY,
            imageState,
            videoState
        )
        val state4 = CaptureModeToggleUiState.Available(
            CaptureMode.IMAGE_ONLY,
            imageState,
            disabledVideoState
        )

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, state4)
        assertNotEquals(state1 as Any, CaptureModeToggleUiState.Unavailable as Any)
    }
}
