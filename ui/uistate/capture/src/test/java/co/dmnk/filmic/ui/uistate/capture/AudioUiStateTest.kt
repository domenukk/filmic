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

class AudioUiStateTest {

    @Test
    fun disabledAndMuteStates_haveZeroAmplitudeAndSupportEquality() {
        assertEquals(0.0, AudioUiState.Disabled.amplitude, 0.0)
        assertEquals(0.0, AudioUiState.Enabled.Mute.amplitude, 0.0)

        assertEquals(AudioUiState.Disabled, AudioUiState.Disabled)
        assertEquals(AudioUiState.Enabled.Mute, AudioUiState.Enabled.Mute)
        assertNotEquals(AudioUiState.Disabled as Any, AudioUiState.Enabled.Mute as Any)
    }

    @Test
    fun onState_preservesAmplitudeAndSupportsEquality() {
        val state1 = AudioUiState.Enabled.On(0.75)
        val state2 = AudioUiState.Enabled.On(0.75)
        val state3 = AudioUiState.Enabled.On(0.25)

        assertEquals(0.75, state1.amplitude, 0.0)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, AudioUiState.Enabled.Mute as Any)
        assertNotEquals(state1 as Any, AudioUiState.Disabled as Any)
    }
}
