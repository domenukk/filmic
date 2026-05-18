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

import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ImageOutputFormat
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class HdrUiStateTest {

    @Test
    fun unavailableState() {
        val state: HdrUiState = HdrUiState.Unavailable
        assertEquals(HdrUiState.Unavailable, state)
    }

    @Test
    fun availableState() {
        val state1 = HdrUiState.Available(ImageOutputFormat.JPEG_ULTRA_HDR, DynamicRange.HLG10)
        val state2 = HdrUiState.Available(ImageOutputFormat.JPEG_ULTRA_HDR, DynamicRange.HLG10)
        val state3 = HdrUiState.Available(ImageOutputFormat.JPEG, DynamicRange.SDR)

        assertEquals(ImageOutputFormat.JPEG_ULTRA_HDR, state1.selectedImageFormat)
        assertEquals(DynamicRange.HLG10, state1.selectedDynamicRange)
        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1 as Any, HdrUiState.Unavailable as Any)
    }
}
