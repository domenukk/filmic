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

import android.util.Range
import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.capture.ZoomControlUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ZoomControlUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings()
    private val defaultCameraState = CameraState(zoomRatios = mapOf(LensFacing.BACK to 1.0f))

    @Test
    fun from_singleValueZoomRange_returnsDisabled() {
        val singleRangeConstraints = CameraConstraints(
            supportedStabilizationModes = emptySet(),
            supportedFixedFrameRates = emptySet(),
            supportedDynamicRanges = emptySet(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedImageFormatsMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = Range(1.0f, 1.0f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = emptySet()
        )
        val systemConstraints = CameraSystemConstraints(
            perLensConstraints = mapOf(LensFacing.BACK to singleRangeConstraints)
        )

        val uiState = ZoomControlUiState.from(
            animateZoomState = null,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        assertThat(uiState).isEqualTo(ZoomControlUiState.Disabled)
    }

    @Test
    fun from_validZoomRange_returnsEnabledWithCalculatedZoomLevels() {
        val wideRangeConstraints = CameraConstraints(
            supportedStabilizationModes = emptySet(),
            supportedFixedFrameRates = emptySet(),
            supportedDynamicRanges = emptySet(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedImageFormatsMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = Range(0.5f, 10.0f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = emptySet()
        )
        val systemConstraints = CameraSystemConstraints(
            perLensConstraints = mapOf(LensFacing.BACK to wideRangeConstraints)
        )

        val uiState = ZoomControlUiState.from(
            animateZoomState = 3.0f,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        assertThat(uiState).isInstanceOf(ZoomControlUiState.Enabled::class.java)
        val enabledState = uiState as ZoomControlUiState.Enabled
        assertThat(enabledState.zoomLevels).containsExactly(0.5f, 1.0f, 2.0f, 5.0f).inOrder()
        assertThat(enabledState.animatingToValue).isEqualTo(3.0f)
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val wideRangeConstraints = CameraConstraints(
            supportedStabilizationModes = emptySet(),
            supportedFixedFrameRates = emptySet(),
            supportedDynamicRanges = emptySet(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedImageFormatsMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = Range(0.5f, 10.0f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = emptySet()
        )
        val systemConstraints = CameraSystemConstraints(
            perLensConstraints = mapOf(LensFacing.BACK to wideRangeConstraints)
        )

        val initialUiState = ZoomControlUiState.from(
            animateZoomState = null,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        val updatedUiState = initialUiState.updateFrom(
            animateZoomState = null,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val wideRangeConstraints = CameraConstraints(
            supportedStabilizationModes = emptySet(),
            supportedFixedFrameRates = emptySet(),
            supportedDynamicRanges = emptySet(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedImageFormatsMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = Range(0.5f, 10.0f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = emptySet()
        )
        val systemConstraints = CameraSystemConstraints(
            perLensConstraints = mapOf(LensFacing.BACK to wideRangeConstraints)
        )

        val initialUiState = ZoomControlUiState.from(
            animateZoomState = null,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        val updatedUiState = initialUiState.updateFrom(
            animateZoomState = 2.0f,
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = defaultCameraState
        )

        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
        assertThat((updatedUiState as ZoomControlUiState.Enabled).animatingToValue).isEqualTo(2.0f)
    }
}
