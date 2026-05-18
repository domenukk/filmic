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
import android.util.Size
import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.DebugInfo
import co.dmnk.filmic.core.camera.VideoQualityInfo
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.capture.DebugUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class DebugUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(
        cameraLensFacing = LensFacing.BACK,
        debugSettings = DebugSettings(isDebugModeEnabled = true, testPattern = TestPattern.Off)
    )
    private val cameraConstraints = CameraConstraints(
        supportedStabilizationModes = emptySet(),
        supportedFixedFrameRates = emptySet(),
        supportedDynamicRanges = emptySet(),
        supportedVideoQualitiesMap = emptyMap(),
        supportedImageFormatsMap = emptyMap(),
        supportedIlluminants = emptySet(),
        supportedFlashModes = emptySet(),
        supportedZoomRange = Range(1.0f, 10.0f),
        unsupportedStabilizationFpsMap = emptyMap(),
        supportedTestPatterns = setOf(TestPattern.Off)
    )
    private val systemConstraints = CameraSystemConstraints(
        perLensConstraints = mapOf(LensFacing.BACK to cameraConstraints)
    )
    private val cameraState = CameraState(
        debugInfo = DebugInfo(logicalCameraId = "0", physicalCameraId = "0"),
        videoQualityInfo = VideoQualityInfo(VideoQuality.FHD, 1920, 1080),
        zoomRatios = mapOf(LensFacing.BACK to 1.5f)
    )

    @Test
    fun from_debugModeDisabled_returnsDisabled() {
        val disabledDebugSettings = DebugSettings(isDebugModeEnabled = false)
        val result = DebugUiState.from(
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings.copy(debugSettings = disabledDebugSettings),
            cameraState = cameraState,
            isDebugOverlayOpen = false,
            debugHidingComponents = false,
            debugSettings = disabledDebugSettings,
            cameraPropertiesJSON = "{}"
        )

        assertThat(result).isEqualTo(DebugUiState.Disabled)
    }

    @Test
    fun from_debugModeEnabledAndClosed_returnsClosedState() {
        val result = DebugUiState.from(
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = cameraState,
            isDebugOverlayOpen = false,
            debugHidingComponents = true,
            debugSettings = defaultAppSettings.debugSettings,
            cameraPropertiesJSON = "{}"
        )

        assertThat(result).isInstanceOf(DebugUiState.Enabled.Closed::class.java)
        val closedState = result as DebugUiState.Enabled.Closed
        assertThat(closedState.currentLogicalCameraId).isEqualTo("0")
        assertThat(closedState.currentPhysicalCameraId).isEqualTo("0")
        assertThat(closedState.currentPrimaryZoomRatio).isEqualTo(1.5f)
        assertThat(closedState.debugHidingComponents).isTrue()
    }

    @Test
    fun from_debugModeEnabledAndOpen_returnsOpenState() {
        val json = "{\"prop\": \"val\"}"
        val result = DebugUiState.from(
            systemConstraints = systemConstraints,
            cameraAppSettings = defaultAppSettings,
            cameraState = cameraState,
            isDebugOverlayOpen = true,
            debugHidingComponents = false,
            debugSettings = defaultAppSettings.debugSettings,
            cameraPropertiesJSON = json
        )

        assertThat(result).isInstanceOf(DebugUiState.Enabled.Open::class.java)
        val openState = result as DebugUiState.Enabled.Open
        assertThat(openState.currentLogicalCameraId).isEqualTo("0")
        assertThat(openState.currentPhysicalCameraId).isEqualTo("0")
        assertThat(openState.currentPrimaryZoomRatio).isEqualTo(1.5f)
        assertThat(openState.debugHidingComponents).isFalse()
        assertThat(openState.cameraPropertiesJSON).isEqualTo(json)
        assertThat(openState.videoResolution).isEqualTo(Size(1920, 1080))
        assertThat(openState.selectedTestPattern).isEqualTo(TestPattern.Off)
        assertThat(openState.availableTestPatterns).containsExactly(TestPattern.Off)
    }
}
