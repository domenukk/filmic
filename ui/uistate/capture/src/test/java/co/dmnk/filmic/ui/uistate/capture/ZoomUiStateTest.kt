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

import android.util.Range
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ZoomUiStateTest {

    @Test
    fun unavailableState() {
        val state: ZoomUiState = ZoomUiState.Unavailable
        assertEquals(ZoomUiState.Unavailable, state)
    }

    @Test
    fun enabledState_defaultValues() {
        val zoomRange = Range(1.0f, 10.0f)
        val state = ZoomUiState.Enabled(primaryZoomRange = zoomRange)

        assertEquals(zoomRange, state.primaryZoomRange)
        assertNull(state.primaryZoomRatio)
        assertNull(state.primaryLinearZoom)
    }

    @Test
    fun enabledState_withValues() {
        val zoomRange = Range(1.0f, 10.0f)
        val state = ZoomUiState.Enabled(
            primaryZoomRange = zoomRange,
            primaryZoomRatio = 2.0f,
            primaryLinearZoom = 0.5f
        )

        assertEquals(zoomRange, state.primaryZoomRange)
        assertEquals(2.0f, state.primaryZoomRatio)
        assertEquals(0.5f, state.primaryLinearZoom)
    }
}
