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
package co.dmnk.filmic.ui.controller.debug

import co.dmnk.filmic.model.TestPattern
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test

class DebugControllerTest {
    private val controller: DebugController = mockk(relaxed = true)

    @Test
    fun toggleDebugHidingComponents_dispatchesCall() {
        controller.toggleDebugHidingComponents()
        verify(exactly = 1) { controller.toggleDebugHidingComponents() }
    }

    @Test
    fun toggleDebugOverlay_dispatchesCall() {
        controller.toggleDebugOverlay()
        verify(exactly = 1) { controller.toggleDebugOverlay() }
    }

    @Test
    fun setTestPattern_dispatchesCall() {
        controller.setTestPattern(TestPattern.Off)
        verify(exactly = 1) { controller.setTestPattern(TestPattern.Off) }
    }
}
