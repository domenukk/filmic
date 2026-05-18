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

import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.ui.uistate.capture.StabilizationUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class StabilizationUiStateAdapterTest {

    @Test
    fun from_actualModeAuto_throwsException() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.AUTO)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.AUTO)

        assertThrows(IllegalStateException::class.java) {
            StabilizationUiState.from(appSettings, cameraState)
        }
    }

    @Test
    fun from_expectedOff_returnsDisabled() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.OFF)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.OFF)

        val uiState = StabilizationUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(StabilizationUiState.Disabled)
    }

    @Test
    fun from_expectedAutoActualOff_returnsDisabled() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.AUTO)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.OFF)

        val uiState = StabilizationUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(StabilizationUiState.Disabled)
    }

    @Test
    fun from_expectedAutoActualOn_returnsAuto() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.AUTO)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.ON)

        val uiState = StabilizationUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(StabilizationUiState.Auto(StabilizationMode.ON))
    }

    @Test
    fun from_expectedSpecificActualMatching_returnsSpecificActive() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.OPTICAL)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.OPTICAL)

        val uiState = StabilizationUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(
            StabilizationUiState.Specific(
                stabilizationMode = StabilizationMode.OPTICAL,
                active = true
            )
        )
    }

    @Test
    fun from_expectedSpecificActualDifferent_returnsSpecificInactive() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.OPTICAL)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.OFF)

        val uiState = StabilizationUiState.from(appSettings, cameraState)

        assertThat(uiState).isEqualTo(
            StabilizationUiState.Specific(
                stabilizationMode = StabilizationMode.OPTICAL,
                active = false
            )
        )
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.ON)
        val cameraState = CameraState(stabilizationMode = StabilizationMode.ON)

        val initialUiState = StabilizationUiState.from(appSettings, cameraState)
        val updatedUiState = initialUiState.updateFrom(appSettings, cameraState)

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialAppSettings = CameraAppSettings(stabilizationMode = StabilizationMode.ON)
        val initialCameraState = CameraState(stabilizationMode = StabilizationMode.ON)

        val initialUiState = StabilizationUiState.from(initialAppSettings, initialCameraState)

        val newAppSettings = CameraAppSettings(stabilizationMode = StabilizationMode.OFF)
        val newCameraState = CameraState(stabilizationMode = StabilizationMode.OFF)

        val updatedUiState = initialUiState.updateFrom(newAppSettings, newCameraState)

        assertThat(updatedUiState).isEqualTo(StabilizationUiState.Disabled)
        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
    }
}
