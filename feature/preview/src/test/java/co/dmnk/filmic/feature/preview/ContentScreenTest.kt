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
package co.dmnk.filmic.feature.preview

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.ui.components.capture.CAPTURE_MODE_TOGGLE_BUTTON
import co.dmnk.filmic.ui.components.capture.FLIP_CAMERA_BUTTON
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class ContentScreenTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun contentScreen_displaysFlipCameraButton_whenAvailable() {
        val readyState = CaptureUiState.Ready(
            flipLensUiState = FlipLensUiState.Available(
                selectedLensFacing = LensFacing.FRONT,
                availableLensFacings = listOf(
                    SingleSelectableUiState.SelectableUi(LensFacing.FRONT),
                    SingleSelectableUiState.SelectableUi(LensFacing.BACK)
                )
            )
        )
        composeTestRule.setContent {
            ContentScreen(
                captureUiState = readyState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null
            )
        }
        composeTestRule
            .onNodeWithTag(FLIP_CAMERA_BUTTON, useUnmergedTree = true)
            .assertIsDisplayed()
    }

    @Test
    fun contentScreen_displaysCaptureModeToggleButton_whenAvailable() {
        val readyState = CaptureUiState.Ready(
            captureModeToggleUiState = CaptureModeToggleUiState.Available(
                selectedCaptureMode = CaptureMode.IMAGE_ONLY,
                imageOnlyUiState = SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY),
                videoOnlyUiState = SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY)
            )
        )
        composeTestRule.setContent {
            ContentScreen(
                captureUiState = readyState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null
            )
        }
        composeTestRule
            .onNodeWithTag(CAPTURE_MODE_TOGGLE_BUTTON, useUnmergedTree = true)
            .assertIsDisplayed()
    }
}
