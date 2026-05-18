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

import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.ui.uistate.capture.compound.FocusedQuickSetting
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TrackedCaptureUiStateTest {

    @Test
    fun defaultValues_areCorrect() {
        val state = TrackedCaptureUiState()

        assertFalse(state.isQuickSettingsOpen)
        assertEquals(FocusedQuickSetting.NONE, state.focusedQuickSetting)
        assertFalse(state.isDebugOverlayOpen)
        assertFalse(state.isRecordingLocked)
        assertEquals(null, state.zoomAnimationTarget)
        assertFalse(state.debugHidingComponents)
        assertEquals(MediaDescriptor.None, state.recentCapturedMedia)
        assertEquals(0L, state.lastBlinkTimeStamp)
        assertEquals(ScreenFlashUiState(), state.screenFlashUiState)
        assertEquals(FilmRecipeUiState(), state.filmRecipeUiState)
        assertFalse(state.isCaptureInProgress)
    }

    @Test
    fun customValues_arePreservedAndSupportEquality() {
        val screenFlashState = ScreenFlashUiState(enabled = true)
        val filmRecipeState = FilmRecipeUiState(contrast = 1.5f)

        val state1 = TrackedCaptureUiState(
            isQuickSettingsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO,
            isDebugOverlayOpen = true,
            isRecordingLocked = true,
            zoomAnimationTarget = 2.0f,
            debugHidingComponents = true,
            recentCapturedMedia = MediaDescriptor.None,
            lastBlinkTimeStamp = 1000L,
            screenFlashUiState = screenFlashState,
            filmRecipeUiState = filmRecipeState,
            isCaptureInProgress = true
        )

        val state2 = state1.copy()

        val state3 = state1.copy(isRecordingLocked = false)

        assertTrue(state1.isQuickSettingsOpen)
        assertEquals(FocusedQuickSetting.ASPECT_RATIO, state1.focusedQuickSetting)
        assertTrue(state1.isDebugOverlayOpen)
        assertTrue(state1.isRecordingLocked)
        assertEquals(2.0f, state1.zoomAnimationTarget)
        assertTrue(state1.debugHidingComponents)
        assertEquals(1000L, state1.lastBlinkTimeStamp)
        assertEquals(screenFlashState, state1.screenFlashUiState)
        assertEquals(filmRecipeState, state1.filmRecipeUiState)
        assertTrue(state1.isCaptureInProgress)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
    }
}
