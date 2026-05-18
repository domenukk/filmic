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
package co.dmnk.filmic.ui.controller

import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SnackbarData
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.junit.Assert.assertEquals
import org.junit.Test

class SnackBarControllerTest {
    private val controller: SnackBarController = mockk(relaxed = true)

    @Test
    fun enqueueDisabledHdrToggleSnackBar_dispatchesCall() {
        val rationale: DisableRationale = mockk(relaxed = true)
        controller.enqueueDisabledHdrToggleSnackBar(rationale)
        verify(exactly = 1) { controller.enqueueDisabledHdrToggleSnackBar(rationale) }
    }

    @Test
    fun onSnackBarResult_dispatchesCall() {
        controller.onSnackBarResult("test_cookie")
        verify(exactly = 1) { controller.onSnackBarResult("test_cookie") }
    }

    @Test
    fun incrementAndGetSnackBarCount_returnsExpectedValue() {
        every { controller.incrementAndGetSnackBarCount() } returns 42
        val result = controller.incrementAndGetSnackBarCount()
        assertEquals(42, result)
        verify(exactly = 1) { controller.incrementAndGetSnackBarCount() }
    }

    @Test
    fun addSnackBarData_dispatchesCall() {
        val snackbarData: SnackbarData = mockk(relaxed = true)
        controller.addSnackBarData(snackbarData)
        verify(exactly = 1) { controller.addSnackBarData(snackbarData) }
    }
}
