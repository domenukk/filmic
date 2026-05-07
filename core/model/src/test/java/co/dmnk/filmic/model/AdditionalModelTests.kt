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
package com.google.jetpackcamera.model

import org.junit.Assert.assertEquals
import org.junit.Test

class FlashModeTest {
    @Test
    fun verify_FlashMode_values() {
        val values = FlashMode.values()
        assertEquals(4, values.size)
        assertEquals(FlashMode.OFF, FlashMode.valueOf("OFF"))
        assertEquals(FlashMode.ON, FlashMode.valueOf("ON"))
        assertEquals(FlashMode.AUTO, FlashMode.valueOf("AUTO"))
        assertEquals(FlashMode.LOW_LIGHT_BOOST, FlashMode.valueOf("LOW_LIGHT_BOOST"))
    }
}

class DynamicRangeTest {
    @Test
    fun verify_DynamicRange_values() {
        val values = DynamicRange.values()
        assertEquals(2, values.size)
        assertEquals(DynamicRange.SDR, DynamicRange.valueOf("SDR"))
        assertEquals(DynamicRange.HLG10, DynamicRange.valueOf("HLG10"))
    }
}

class ConcurrentCameraModeTest {
    @Test
    fun verify_ConcurrentCameraMode_values() {
        val values = ConcurrentCameraMode.values()
        assertEquals(2, values.size)
        assertEquals(ConcurrentCameraMode.OFF, ConcurrentCameraMode.valueOf("OFF"))
        assertEquals(ConcurrentCameraMode.DUAL, ConcurrentCameraMode.valueOf("DUAL"))
    }
}
