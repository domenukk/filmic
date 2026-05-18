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

import co.dmnk.filmic.model.LensFacing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class ZoomControlUiStateTest {

    @Test
    fun unavailableAndDisabledStates_supportEquality() {
        assertEquals(ZoomControlUiState.Unavailable, ZoomControlUiState.Unavailable)
        assertEquals(ZoomControlUiState.Disabled, ZoomControlUiState.Disabled)
        assertNotEquals(ZoomControlUiState.Unavailable as Any, ZoomControlUiState.Disabled as Any)
    }

    @Test
    fun enabledState_preservesValuesAndSupportsEquality() {
        val zoomLevels = listOf(0.5f, 1.0f, 2.0f)
        val state1 = ZoomControlUiState.Enabled(
            zoomLevels = zoomLevels,
            primaryLensFacing = LensFacing.BACK,
            initialZoomRatio = 1.0f,
            primaryZoomRatio = 1.5f,
            primarySettingZoomRatio = 1.5f,
            animatingToValue = null
        )

        val state2 = ZoomControlUiState.Enabled(
            zoomLevels = zoomLevels,
            primaryLensFacing = LensFacing.BACK,
            initialZoomRatio = 1.0f,
            primaryZoomRatio = 1.5f,
            primarySettingZoomRatio = 1.5f,
            animatingToValue = null
        )

        val state3 = ZoomControlUiState.Enabled(
            zoomLevels = zoomLevels,
            primaryLensFacing = LensFacing.FRONT,
            initialZoomRatio = 1.0f,
            primaryZoomRatio = 1.0f,
            primarySettingZoomRatio = null,
            animatingToValue = 2.0f
        )

        assertEquals(zoomLevels, state1.zoomLevels)
        assertEquals(LensFacing.BACK, state1.primaryLensFacing)
        assertEquals(1.0f, state1.initialZoomRatio)
        assertEquals(1.5f, state1.primaryZoomRatio)
        assertEquals(1.5f, state1.primarySettingZoomRatio)
        assertEquals(null, state1.animatingToValue)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, ZoomControlUiState.Unavailable as Any)
    }
}
