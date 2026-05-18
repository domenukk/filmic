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

import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState
import co.dmnk.filmic.ui.uistate.capture.FlashModeUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.HdrUiState
import co.dmnk.filmic.ui.uistate.capture.compound.FocusedQuickSetting
import co.dmnk.filmic.ui.uistate.capture.compound.QuickSettingsUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class QuickSettingsUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings()
    private val defaultConstraints = CameraConstraints(
        supportedStabilizationModes = emptySet(),
        supportedFixedFrameRates = emptySet(),
        supportedDynamicRanges = emptySet(),
        supportedVideoQualitiesMap = emptyMap(),
        supportedImageFormatsMap = emptyMap(),
        supportedIlluminants = emptySet(),
        supportedFlashModes = emptySet(),
        supportedZoomRange = null,
        unsupportedStabilizationFpsMap = emptyMap(),
        supportedTestPatterns = emptySet()
    )
    private val systemConstraints = CameraSystemConstraints(
        perLensConstraints = mapOf(defaultAppSettings.cameraLensFacing to defaultConstraints)
    )
    private val aspectRatioUiState = AspectRatioUiState.Unavailable
    private val captureModeUiState = CaptureModeUiState.Available(
        CaptureMode.STANDARD,
        listOf(SingleSelectableUiState.SelectableUi(CaptureMode.STANDARD))
    )
    private val flashModeUiState = FlashModeUiState.Unavailable
    private val flipLensUiState = FlipLensUiState.Unavailable
    private val hdrUiState = HdrUiState.Unavailable

    @Test
    fun from_createsAvailableQuickSettingsUiState() {
        val uiState = QuickSettingsUiState.from(
            captureModeUiState = captureModeUiState,
            flashModeUiState = flashModeUiState,
            flipLensUiState = flipLensUiState,
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            aspectRatioUiState = aspectRatioUiState,
            hdrUiState = hdrUiState,
            quickSettingsIsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(uiState).isInstanceOf(QuickSettingsUiState.Available::class.java)
        val availableState = uiState as QuickSettingsUiState.Available
        assertThat(availableState.quickSettingsIsOpen).isTrue()
        assertThat(availableState.focusedQuickSetting).isEqualTo(FocusedQuickSetting.ASPECT_RATIO)
        assertThat(availableState.aspectRatioUiState).isEqualTo(aspectRatioUiState)
        assertThat(availableState.captureModeUiState).isEqualTo(captureModeUiState)
        assertThat(availableState.flashModeUiState).isEqualTo(flashModeUiState)
        assertThat(availableState.flipLensUiState).isEqualTo(flipLensUiState)
        assertThat(availableState.hdrUiState).isEqualTo(hdrUiState)
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val initialUiState = QuickSettingsUiState.from(
            captureModeUiState = captureModeUiState,
            flashModeUiState = flashModeUiState,
            flipLensUiState = flipLensUiState,
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            aspectRatioUiState = aspectRatioUiState,
            hdrUiState = hdrUiState,
            quickSettingsIsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        val updatedUiState = initialUiState.updateFrom(
            captureModeUiState = captureModeUiState,
            flashModeUiState = flashModeUiState,
            flipLensUiState = flipLensUiState,
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            aspectRatioUiState = aspectRatioUiState,
            hdrUiState = hdrUiState,
            quickSettingsIsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isSameInstanceAs(initialUiState)
    }

    @Test
    fun updateFrom_differentState_returnsNewInstance() {
        val initialUiState = QuickSettingsUiState.from(
            captureModeUiState = captureModeUiState,
            flashModeUiState = flashModeUiState,
            flipLensUiState = flipLensUiState,
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            aspectRatioUiState = aspectRatioUiState,
            hdrUiState = hdrUiState,
            quickSettingsIsOpen = false,
            focusedQuickSetting = FocusedQuickSetting.NONE,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        val updatedUiState = initialUiState.updateFrom(
            captureModeUiState = captureModeUiState,
            flashModeUiState = flashModeUiState,
            flipLensUiState = flipLensUiState,
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            aspectRatioUiState = aspectRatioUiState,
            hdrUiState = hdrUiState,
            quickSettingsIsOpen = true,
            focusedQuickSetting = FocusedQuickSetting.ASPECT_RATIO,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(updatedUiState).isNotSameInstanceAs(initialUiState)
        assertThat((updatedUiState as QuickSettingsUiState.Available).quickSettingsIsOpen).isTrue()
    }
}
