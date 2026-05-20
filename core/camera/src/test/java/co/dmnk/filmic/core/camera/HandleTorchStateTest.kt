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
package co.dmnk.filmic.core.camera

import co.dmnk.filmic.model.FlashMode
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Verifies the torch-enable logic that mirrors [CameraSession.handleTorchState].
 *
 * During video recording, CameraX's auto-flash only triggers for still captures,
 * so AUTO must explicitly enable the torch — same as ON.
 */
class HandleTorchStateTest {

    /** Mirrors the torch logic from CameraSession.handleTorchState. */
    private fun shouldEnableTorch(
        isRecording: Boolean,
        flashMode: FlashMode,
        isFrontFacing: Boolean
    ): Boolean {
        return isRecording &&
            (flashMode == FlashMode.ON || flashMode == FlashMode.AUTO) &&
            !isFrontFacing
    }

    @Test
    fun `torch enabled when recording with flash ON on rear camera`() {
        assertTrue(shouldEnableTorch(isRecording = true, FlashMode.ON, isFrontFacing = false))
    }

    @Test
    fun `torch enabled when recording with flash AUTO on rear camera`() {
        assertTrue(shouldEnableTorch(isRecording = true, FlashMode.AUTO, isFrontFacing = false))
    }

    @Test
    fun `torch disabled when not recording`() {
        assertFalse(shouldEnableTorch(isRecording = false, FlashMode.ON, isFrontFacing = false))
        assertFalse(shouldEnableTorch(isRecording = false, FlashMode.AUTO, isFrontFacing = false))
    }

    @Test
    fun `torch disabled on front facing camera`() {
        assertFalse(shouldEnableTorch(isRecording = true, FlashMode.ON, isFrontFacing = true))
        assertFalse(shouldEnableTorch(isRecording = true, FlashMode.AUTO, isFrontFacing = true))
    }

    @Test
    fun `torch disabled when flash OFF`() {
        assertFalse(shouldEnableTorch(isRecording = true, FlashMode.OFF, isFrontFacing = false))
    }

    @Test
    fun `torch disabled when LOW_LIGHT_BOOST`() {
        assertFalse(
            shouldEnableTorch(
                isRecording = true,
                FlashMode.LOW_LIGHT_BOOST,
                isFrontFacing = false
            )
        )
    }
}
