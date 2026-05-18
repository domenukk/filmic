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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CaptureButtonUiStateTest {

    @Test
    fun unavailableState() {
        val state = CaptureButtonUiState.Unavailable
        assertFalse(state.isEnabled)
    }

    @Test
    fun idleState() {
        val state1 = CaptureButtonUiState.Enabled.Idle(CaptureMode.IMAGE_ONLY, isEnabled = true)
        val state2 = CaptureButtonUiState.Enabled.Idle(CaptureMode.IMAGE_ONLY, isEnabled = true)
        val state3 = CaptureButtonUiState.Enabled.Idle(CaptureMode.VIDEO_ONLY, isEnabled = false)

        assertTrue(state1.isEnabled)
        assertEquals(CaptureMode.IMAGE_ONLY, state1.captureMode)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, CaptureButtonUiState.Unavailable as Any)
    }

    @Test
    fun recordingStates() {
        val pressed = CaptureButtonUiState.Enabled.Recording.PressedRecording
        val locked = CaptureButtonUiState.Enabled.Recording.LockedRecording

        assertTrue(pressed.isEnabled)
        assertTrue(locked.isEnabled)
        assertNotEquals(pressed as Any, locked as Any)
    }
}
