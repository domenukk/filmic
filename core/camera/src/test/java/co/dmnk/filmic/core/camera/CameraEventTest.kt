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

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class CameraEventTest {
    @Test
    fun verifyFocusMeteringEventProperties() {
        val event = CameraEvent.FocusMeteringEvent(10.5f, 20.5f)
        assertEquals(10.5f, event.x)
        assertEquals(20.5f, event.y)
    }

    @Test
    fun verifyFocusMeteringEventEquality() {
        val event1 = CameraEvent.FocusMeteringEvent(10.5f, 20.5f)
        val event2 = CameraEvent.FocusMeteringEvent(10.5f, 20.5f)
        val event3 = CameraEvent.FocusMeteringEvent(0f, 0f)

        assertEquals(event1, event2)
        assertEquals(event1.hashCode(), event2.hashCode())
        assertNotEquals(event1, event3)
    }
}
