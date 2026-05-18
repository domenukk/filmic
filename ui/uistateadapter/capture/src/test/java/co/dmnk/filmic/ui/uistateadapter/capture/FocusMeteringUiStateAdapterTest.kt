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
package co.dmnk.filmic.ui.uistateadapter.capture

import androidx.compose.ui.geometry.Offset
import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.FocusState
import co.dmnk.filmic.ui.uistate.capture.FocusMeteringUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class FocusMeteringUiStateAdapterTest {

    @Test
    fun from_unspecifiedFocusState_returnsUnspecified() {
        val cameraState = CameraState(focusState = FocusState.Unspecified)

        val result = FocusMeteringUiState.from(cameraState)

        assertThat(result).isEqualTo(FocusMeteringUiState.Unspecified)
    }

    @Test
    fun from_specifiedRunningFocusState_returnsSpecifiedRunning() {
        val cameraState = CameraState(
            focusState = FocusState.Specified(10f, 20f, FocusState.Status.RUNNING)
        )

        val result = FocusMeteringUiState.from(cameraState)

        assertThat(result).isEqualTo(
            FocusMeteringUiState.Specified(
                surfaceCoordinates = Offset(10f, 20f),
                status = FocusMeteringUiState.Status.RUNNING
            )
        )
    }

    @Test
    fun from_specifiedSuccessFocusState_returnsSpecifiedSuccess() {
        val cameraState = CameraState(
            focusState = FocusState.Specified(15f, 25f, FocusState.Status.SUCCESS)
        )

        val result = FocusMeteringUiState.from(cameraState)

        assertThat(result).isEqualTo(
            FocusMeteringUiState.Specified(
                surfaceCoordinates = Offset(15f, 25f),
                status = FocusMeteringUiState.Status.SUCCESS
            )
        )
    }

    @Test
    fun updateFrom_unspecifiedToUnspecified_returnsSameInstance() {
        val initialState = FocusMeteringUiState.Unspecified
        val cameraState = CameraState(focusState = FocusState.Unspecified)

        val result = initialState.updateFrom(cameraState)

        assertThat(result).isSameInstanceAs(initialState)
    }

    @Test
    fun updateFrom_unspecifiedToSpecified_returnsNewSpecifiedState() {
        val initialState = FocusMeteringUiState.Unspecified
        val cameraState = CameraState(
            focusState = FocusState.Specified(5f, 5f, FocusState.Status.SUCCESS)
        )

        val result = initialState.updateFrom(cameraState)

        assertThat(result).isEqualTo(
            FocusMeteringUiState.Specified(
                surfaceCoordinates = Offset(5f, 5f),
                status = FocusMeteringUiState.Status.SUCCESS
            )
        )
    }

    @Test
    fun updateFrom_specifiedToIdenticalSpecified_returnsSameInstance() {
        val initialState = FocusMeteringUiState.Specified(
            surfaceCoordinates = Offset(30f, 40f),
            status = FocusMeteringUiState.Status.RUNNING
        )
        val cameraState = CameraState(
            focusState = FocusState.Specified(30f, 40f, FocusState.Status.RUNNING)
        )

        val result = initialState.updateFrom(cameraState)

        assertThat(result).isSameInstanceAs(initialState)
    }

    @Test
    fun updateFrom_specifiedToDifferentSpecified_returnsNewSpecifiedState() {
        val initialState = FocusMeteringUiState.Specified(
            surfaceCoordinates = Offset(30f, 40f),
            status = FocusMeteringUiState.Status.RUNNING
        )
        val cameraState = CameraState(
            focusState = FocusState.Specified(30f, 40f, FocusState.Status.SUCCESS)
        )

        val result = initialState.updateFrom(cameraState)

        assertThat(result).isEqualTo(
            FocusMeteringUiState.Specified(
                surfaceCoordinates = Offset(30f, 40f),
                status = FocusMeteringUiState.Status.SUCCESS
            )
        )
    }
}
