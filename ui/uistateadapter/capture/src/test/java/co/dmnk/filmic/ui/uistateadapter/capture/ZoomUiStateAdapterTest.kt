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
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.capture.ZoomUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ZoomUiStateAdapterTest {

    private val defaultZoomRange = Range(0.5f, 10.0f)
    private val defaultConstraints = CameraConstraints(
        supportedStabilizationModes = emptySet(),
        supportedFixedFrameRates = emptySet(),
        supportedDynamicRanges = emptySet(),
        supportedVideoQualitiesMap = emptyMap(),
        supportedImageFormatsMap = emptyMap(),
        supportedIlluminants = emptySet(),
        supportedFlashModes = emptySet(),
        supportedZoomRange = defaultZoomRange,
        unsupportedStabilizationFpsMap = emptyMap(),
        supportedTestPatterns = emptySet()
    )

    private val systemConstraints = CameraSystemConstraints(
        perLensConstraints = mapOf(LensFacing.BACK to defaultConstraints)
    )

    @Test
    fun from_withValidConstraintsAndState_returnsEnabledZoomUiState() {
        val cameraState = CameraState(
            zoomRatios = mapOf(LensFacing.BACK to 2.5f),
            linearZoomScales = mapOf(LensFacing.BACK to 0.25f)
        )

        val uiState = ZoomUiState.from(systemConstraints, LensFacing.BACK, cameraState)

        assertThat(uiState).isInstanceOf(ZoomUiState.Enabled::class.java)
        val enabledState = uiState as ZoomUiState.Enabled
        assertThat(enabledState.primaryZoomRange).isEqualTo(defaultZoomRange)
        assertThat(enabledState.primaryZoomRatio).isEqualTo(2.5f)
        assertThat(enabledState.primaryLinearZoom).isEqualTo(0.25f)
    }

    @Test
    fun from_missingConstraints_returnsDefaultRange() {
        val cameraState = CameraState()

        val uiState = ZoomUiState.from(
            CameraSystemConstraints(perLensConstraints = emptyMap()),
            LensFacing.FRONT,
            cameraState
        )

        assertThat(uiState).isInstanceOf(ZoomUiState.Enabled::class.java)
        val enabledState = uiState as ZoomUiState.Enabled
        assertThat(enabledState.primaryZoomRange).isEqualTo(Range(1f, 1f))
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val cameraState = CameraState(
            zoomRatios = mapOf(LensFacing.BACK to 2.5f),
            linearZoomScales = mapOf(LensFacing.BACK to 0.25f)
        )

        val initialUiState = ZoomUiState.from(systemConstraints, LensFacing.BACK, cameraState)
        val updatedUiState = initialUiState.updateFrom(
            systemConstraints,
            LensFacing.BACK,
            cameraState
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialCameraState = CameraState(
            zoomRatios = mapOf(LensFacing.BACK to 1.0f),
            linearZoomScales = mapOf(LensFacing.BACK to 0.0f)
        )

        val initialUiState = ZoomUiState.from(
            systemConstraints,
            LensFacing.BACK,
            initialCameraState
        )

        val newCameraState = CameraState(
            zoomRatios = mapOf(LensFacing.BACK to 5.0f),
            linearZoomScales = mapOf(LensFacing.BACK to 0.5f)
        )

        val updatedUiState = initialUiState.updateFrom(
            systemConstraints,
            LensFacing.BACK,
            newCameraState
        )

        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
        val enabledState = updatedUiState as ZoomUiState.Enabled
        assertThat(enabledState.primaryZoomRatio).isEqualTo(5.0f)
        assertThat(enabledState.primaryLinearZoom).isEqualTo(0.5f)
    }
}
