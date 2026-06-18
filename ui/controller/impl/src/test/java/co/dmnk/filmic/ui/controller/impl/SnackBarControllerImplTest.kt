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
package co.dmnk.filmic.ui.controller.impl

import co.dmnk.filmic.ui.uistate.DisableRationale
import co.dmnk.filmic.ui.uistate.SnackBarUiState
import co.dmnk.filmic.ui.uistate.SnackbarData
import io.mockk.every
import io.mockk.mockk
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SnackBarControllerImplTest {
    private val testDispatcher = StandardTestDispatcher()
    private val testScope = TestScope(testDispatcher)

    @Test
    fun enqueueDisabledHdrToggleSnackBar_addsToQueue() = testScope.runTest {
        val state = MutableStateFlow(SnackBarUiState.Enabled())
        val controller = SnackBarControllerImpl(state, testDispatcher)
        val rationale: DisableRationale = mockk(relaxed = true)
        every { rationale.reasonTextResId } returns 12345
        every { rationale.testTag } returns "tag_hdr"

        controller.enqueueDisabledHdrToggleSnackBar(rationale)
        advanceUntilIdle()

        val queue = state.value.snackBarQueue
        assertEquals(1, queue.size)
        val data = requireNotNull(queue.peek()) { "Expected snackbar queue to contain an item" }
        assertTrue(data.cookie.startsWith("DisabledHdrToggle-"))
        assertEquals(12345, data.stringResource)
        assertEquals("tag_hdr", data.testTag)
    }

    @Test
    fun addSnackBarData_addsToQueue() = testScope.runTest {
        val state = MutableStateFlow(SnackBarUiState.Enabled())
        val controller = SnackBarControllerImpl(state, testDispatcher)
        val snackbarData = SnackbarData(cookie = "test-cookie", stringResource = 999)

        controller.addSnackBarData(snackbarData)
        advanceUntilIdle()

        val queue = state.value.snackBarQueue
        assertEquals(1, queue.size)
        assertEquals(snackbarData, queue.peek())
    }

    @Test
    fun onSnackBarResult_removesMatchingCookie() = testScope.runTest {
        val state = MutableStateFlow(SnackBarUiState.Enabled())
        val controller = SnackBarControllerImpl(state, testDispatcher)
        val snackbarData = SnackbarData(cookie = "test-cookie", stringResource = 999)

        controller.addSnackBarData(snackbarData)
        advanceUntilIdle()
        assertEquals(1, state.value.snackBarQueue.size)

        controller.onSnackBarResult("test-cookie")
        advanceUntilIdle()
        assertTrue(state.value.snackBarQueue.isEmpty())
    }

    @Test
    fun onSnackBarResult_nonMatchingCookie_noOp() = testScope.runTest {
        val state = MutableStateFlow(SnackBarUiState.Enabled())
        val controller = SnackBarControllerImpl(state, testDispatcher)
        val snackbarData = SnackbarData(cookie = "test-cookie", stringResource = 999)

        controller.addSnackBarData(snackbarData)
        advanceUntilIdle()

        controller.onSnackBarResult("wrong-cookie")
        advanceUntilIdle()
        assertEquals(1, state.value.snackBarQueue.size)
    }
}
