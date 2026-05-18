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
package co.dmnk.filmic.ui.uistateadapter.capture

import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class ScreenFlashUiStateAdapterTest {

    @Test
    fun from_returnsTrackedScreenFlashUiState() {
        val screenFlashUiState = ScreenFlashUiState(enabled = true)
        val trackedState = TrackedCaptureUiState(screenFlashUiState = screenFlashUiState)

        val uiState = ScreenFlashUiState.from(trackedState)

        assertThat(uiState).isEqualTo(screenFlashUiState)
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val screenFlashUiState = ScreenFlashUiState(enabled = true)
        val trackedState = TrackedCaptureUiState(screenFlashUiState = screenFlashUiState)

        val initialUiState = ScreenFlashUiState.from(trackedState)
        val updatedUiState = initialUiState.updateFrom(trackedState)

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialScreenFlashState = ScreenFlashUiState(enabled = false)
        val initialTrackedState =
            TrackedCaptureUiState(screenFlashUiState = initialScreenFlashState)

        val initialUiState = ScreenFlashUiState.from(initialTrackedState)

        val newScreenFlashState = ScreenFlashUiState(enabled = true)
        val newTrackedState = TrackedCaptureUiState(screenFlashUiState = newScreenFlashState)

        val updatedUiState = initialUiState.updateFrom(newTrackedState)

        assertThat(updatedUiState).isEqualTo(newScreenFlashState)
        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
    }
}
