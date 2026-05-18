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
package co.dmnk.filmic.ui.uistateadapter.capture.compound

import co.dmnk.filmic.core.camera.testing.FakeCameraSystem
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.settings.SettableConstraintsRepositoryImpl
import co.dmnk.filmic.settings.model.TYPICAL_SYSTEM_CONSTRAINTS
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.take
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class CaptureUiStateAdapterTest {

    @Test
    fun captureUiState_emitsReadyStateWithCorrectInitialValues() = runTest {
        val fakeCameraSystem = FakeCameraSystem()
        val repository = SettableConstraintsRepositoryImpl().apply {
            updateSystemConstraints(TYPICAL_SYSTEM_CONSTRAINTS)
        }
        val trackedStateFlow = MutableStateFlow(TrackedCaptureUiState())

        val flow = captureUiState(
            fakeCameraSystem,
            repository,
            trackedStateFlow,
            ExternalCaptureMode.Standard
        )

        val uiState = flow.first()

        assertThat(uiState).isInstanceOf(CaptureUiState.Ready::class.java)
        val readyState = uiState as CaptureUiState.Ready
        assertThat(readyState.externalCaptureMode).isEqualTo(ExternalCaptureMode.Standard)
        assertThat(readyState.quickSettingsUiState).isNotNull()
        assertThat(readyState.stabilizationUiState).isNotNull()
        assertThat(readyState.audioUiState).isNotNull()
        assertThat(readyState.elapsedTimeUiState).isNotNull()
        assertThat(readyState.captureButtonUiState).isNotNull()
        assertThat(readyState.zoomUiState).isNotNull()
        assertThat(readyState.zoomControlUiState).isNotNull()
        assertThat(readyState.captureModeToggleUiState).isNotNull()
        assertThat(readyState.imageWellUiState).isNotNull()
        assertThat(readyState.screenFlashUiState).isNotNull()
    }

    @Test
    fun captureUiState_retainsSubStateInstancesWhenUnrelatedInputsChange() = runTest {
        val fakeCameraSystem = FakeCameraSystem()
        val repository = SettableConstraintsRepositoryImpl().apply {
            updateSystemConstraints(TYPICAL_SYSTEM_CONSTRAINTS)
        }
        val trackedStateFlow = MutableStateFlow(TrackedCaptureUiState(isQuickSettingsOpen = false))

        val flow = captureUiState(
            fakeCameraSystem,
            repository,
            trackedStateFlow,
            ExternalCaptureMode.Standard
        )

        val results = mutableListOf<CaptureUiState>()
        val collectJob = backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            flow.take(2).toList(results)
        }

        // Wait for initial state
        testScheduler.advanceUntilIdle()
        assertThat(results).hasSize(1)
        val firstState = results[0] as CaptureUiState.Ready

        // Emit a new tracked state with an unrelated change (e.g., lastBlinkTimeStamp)
        trackedStateFlow.value = TrackedCaptureUiState(
            isQuickSettingsOpen = false,
            lastBlinkTimeStamp = 1000L
        )
        testScheduler.advanceUntilIdle()
        assertThat(results).hasSize(2)
        val secondState = results[1] as CaptureUiState.Ready

        // Verify that previewDisplayUiState updated due to lastBlinkTimeStamp
        assertThat(secondState.previewDisplayUiState.lastBlinkTimeStamp).isEqualTo(1000L)

        // Verify that unrelated sub-states were cached and reused exactly (isSameInstanceAs)
        assertThat(
            secondState.quickSettingsUiState
        ).isSameInstanceAs(firstState.quickSettingsUiState)
        assertThat(
            secondState.stabilizationUiState
        ).isSameInstanceAs(firstState.stabilizationUiState)
        assertThat(secondState.audioUiState).isSameInstanceAs(firstState.audioUiState)
        assertThat(secondState.elapsedTimeUiState).isSameInstanceAs(firstState.elapsedTimeUiState)
        assertThat(
            secondState.captureButtonUiState
        ).isSameInstanceAs(firstState.captureButtonUiState)
        assertThat(secondState.zoomUiState).isSameInstanceAs(firstState.zoomUiState)
        assertThat(secondState.zoomControlUiState).isSameInstanceAs(firstState.zoomControlUiState)
        assertThat(
            secondState.captureModeToggleUiState
        ).isSameInstanceAs(firstState.captureModeToggleUiState)
        assertThat(secondState.imageWellUiState).isSameInstanceAs(firstState.imageWellUiState)
        assertThat(secondState.screenFlashUiState).isSameInstanceAs(firstState.screenFlashUiState)

        collectJob.cancel()
    }
}
