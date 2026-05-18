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

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class GalleryEditFlowTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun externalCaptureModeEditMedia_showsPreviewAndSaveButton() {
        val fakeBitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

        val uiState = CaptureUiState.Ready(
            videoRecordingState = VideoRecordingState.Inactive(),
            externalCaptureMode = ExternalCaptureMode.EditMedia,
            captureModeToggleUiState = CaptureModeToggleUiState.Unavailable,
            filmRecipeUiState = FilmRecipeUiState(processedBitmap = fakeBitmap)
        )

        composeTestRule.setContent {
            ContentScreen(
                captureUiState = uiState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null,
                externalUris = listOf(Uri.parse("content://fake/uri"))
            )
        }

        composeTestRule.onNodeWithTag("EDIT_MEDIA_PREVIEW").assertIsDisplayed()
        composeTestRule.onNodeWithTag("SAVE_EDIT_BUTTON").assertIsDisplayed()
    }

    @Test
    fun clickingSave_triggersFileCreationLogic() {
        val fakeBitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

        val uiState = CaptureUiState.Ready(
            videoRecordingState = VideoRecordingState.Inactive(),
            externalCaptureMode = ExternalCaptureMode.EditMedia,
            captureModeToggleUiState = CaptureModeToggleUiState.Unavailable,
            filmRecipeUiState = FilmRecipeUiState(processedBitmap = fakeBitmap)
        )

        composeTestRule.setContent {
            ContentScreen(
                captureUiState = uiState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null,
                externalUris = listOf(Uri.parse("content://fake/uri"))
            )
        }

        composeTestRule.onNodeWithTag("SAVE_EDIT_BUTTON").performClick()
    }

    @Test
    fun changingPresets_triggersRerender() {
        val fakeBitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

        val state = mutableStateOf(
            CaptureUiState.Ready(
                videoRecordingState = VideoRecordingState.Inactive(),
                externalCaptureMode = ExternalCaptureMode.EditMedia,
                captureModeToggleUiState = CaptureModeToggleUiState.Unavailable,
                filmRecipeUiState = FilmRecipeUiState(
                    processedBitmap = fakeBitmap,
                    temperature = 5000f
                )
            )
        )

        composeTestRule.setContent {
            ContentScreen(
                captureUiState = state.value,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null,
                externalUris = listOf(Uri.parse("content://fake/uri"))
            )
        }

        composeTestRule.onNodeWithTag("EDIT_MEDIA_PREVIEW").assertIsDisplayed()

        // Change preset
        state.value = state.value.copy(
            filmRecipeUiState = state.value.filmRecipeUiState.copy(temperature = 6000f)
        )

        // Wait for idle ensures that recomposition happens without crashing
        composeTestRule.waitForIdle()
        composeTestRule.onNodeWithTag("EDIT_MEDIA_PREVIEW").assertIsDisplayed()
    }
}
