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

import android.util.Size
import co.dmnk.filmic.model.TestPattern
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class DebugUiStateTest {

    @Test
    fun disabledState() {
        val state: DebugUiState = DebugUiState.Disabled
        assertEquals(DebugUiState.Disabled, state)
    }

    @Test
    fun enabledClosedState() {
        val state = DebugUiState.Enabled.Closed(
            currentPhysicalCameraId = "0",
            currentLogicalCameraId = "0",
            currentPrimaryZoomRatio = 1.0f,
            debugHidingComponents = true
        )

        assertEquals("0", state.currentPhysicalCameraId)
        assertEquals("0", state.currentLogicalCameraId)
        assertEquals(1.0f, state.currentPrimaryZoomRatio)
        assertTrue(state.debugHidingComponents)
    }

    @Test
    fun enabledOpenState_defaultValues() {
        val state = DebugUiState.Enabled.Open(
            currentPrimaryZoomRatio = null
        )

        assertNull(state.currentPhysicalCameraId)
        assertNull(state.currentLogicalCameraId)
        assertNull(state.currentPrimaryZoomRatio)
        assertFalse(state.debugHidingComponents)
        assertEquals("", state.cameraPropertiesJSON)
        assertNull(state.videoResolution)
        assertEquals(TestPattern.Off, state.selectedTestPattern)
        assertEquals(setOf(TestPattern.Off), state.availableTestPatterns)
    }

    @Test
    fun enabledOpenState_customValues() {
        val resolution = Size(1920, 1080)
        val state = DebugUiState.Enabled.Open(
            currentPhysicalCameraId = "1",
            currentLogicalCameraId = "0",
            currentPrimaryZoomRatio = 2.0f,
            debugHidingComponents = false,
            cameraPropertiesJSON = "{}",
            videoResolution = resolution,
            selectedTestPattern = TestPattern.Off,
            availableTestPatterns = setOf(TestPattern.Off)
        )

        assertEquals("1", state.currentPhysicalCameraId)
        assertEquals(resolution, state.videoResolution)
        assertEquals("{}", state.cameraPropertiesJSON)
    }
}
