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
package co.dmnk.filmic.ui.uistate.capture.compound

import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState
import co.dmnk.filmic.ui.uistate.capture.ConcurrentCameraUiState
import co.dmnk.filmic.ui.uistate.capture.FlashModeUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.HdrUiState
import co.dmnk.filmic.ui.uistate.capture.StreamConfigUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class QuickSettingsUiStateTest {

    @Test
    fun unavailableState_isSingleton() {
        val state1 = QuickSettingsUiState.Unavailable
        val state2 = QuickSettingsUiState.Unavailable
        assertEquals(state1, state2)
    }

    @Test
    fun availableState_verifiesPropertiesAndEquality() {
        val available1 = QuickSettingsUiState.Available(
            aspectRatioUiState = AspectRatioUiState.Unavailable,
            captureModeUiState = CaptureModeUiState.Unavailable,
            concurrentCameraUiState = ConcurrentCameraUiState.Unavailable,
            flashModeUiState = FlashModeUiState.Unavailable,
            flipLensUiState = FlipLensUiState.Unavailable,
            hdrUiState = HdrUiState.Unavailable,
            streamConfigUiState = StreamConfigUiState.Unavailable
        )

        val available2 = QuickSettingsUiState.Available(
            aspectRatioUiState = AspectRatioUiState.Unavailable,
            captureModeUiState = CaptureModeUiState.Unavailable,
            concurrentCameraUiState = ConcurrentCameraUiState.Unavailable,
            flashModeUiState = FlashModeUiState.Unavailable,
            flipLensUiState = FlipLensUiState.Unavailable,
            hdrUiState = HdrUiState.Unavailable,
            streamConfigUiState = StreamConfigUiState.Unavailable
        )

        val available3 = QuickSettingsUiState.Available(
            aspectRatioUiState = AspectRatioUiState.Unavailable,
            captureModeUiState = CaptureModeUiState.Unavailable,
            concurrentCameraUiState = ConcurrentCameraUiState.Unavailable,
            flashModeUiState = FlashModeUiState.Unavailable,
            flipLensUiState = FlipLensUiState.Unavailable,
            hdrUiState = HdrUiState.Unavailable,
            streamConfigUiState = StreamConfigUiState.Unavailable,
            showHistogram = true,
            quickSettingsIsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO
        )

        assertFalse(available1.showHistogram)
        assertFalse(available1.showLevel)
        assertFalse(available1.quickSettingsIsOpen)
        assertEquals(FocusedQuickSetting.NONE, available1.focusedQuickSetting)

        assertEquals(available1, available2)
        assertEquals(available1.hashCode(), available2.hashCode())
        assertNotEquals(available1, available3)
        assertNotEquals(available1, QuickSettingsUiState.Unavailable)
    }

    @Test
    fun focusedQuickSetting_enumCorrectness() {
        val values = FocusedQuickSetting.entries
        assertEquals(3, values.size)
        assertTrue(values.contains(FocusedQuickSetting.NONE))
        assertTrue(values.contains(FocusedQuickSetting.ASPECT_RATIO))
        assertTrue(values.contains(FocusedQuickSetting.CAPTURE_MODE))
    }
}
