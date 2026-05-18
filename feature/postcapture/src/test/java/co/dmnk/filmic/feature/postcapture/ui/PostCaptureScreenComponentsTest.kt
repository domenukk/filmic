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
package co.dmnk.filmic.feature.postcapture.ui

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.media3.exoplayer.ExoPlayer
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.feature.postcapture.R
import co.dmnk.filmic.ui.uistate.postcapture.MediaViewerUiState
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PostCaptureScreenComponentsTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val dummyBitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

    @Test
    fun mediaViewer_showsImage_whenStateIsContentImage() {
        composeTestRule.setContent {
            MediaViewer(
                uiState = MediaViewerUiState.Content.Image(dummyBitmap),
                onLoadVideo = {}
            )
        }

        composeTestRule.onNodeWithTag(VIEWER_POST_CAPTURE_IMAGE).assertIsDisplayed()
    }

    @Test
    fun mediaViewer_showsLoadingText_whenStateIsVideoLoading() {
        composeTestRule.setContent {
            MediaViewer(
                uiState = MediaViewerUiState.Content.Video.Loading(dummyBitmap),
                onLoadVideo = {}
            )
        }

        val loadingText = context.getString(R.string.loading_video_text)
        composeTestRule.onNodeWithText(loadingText).assertIsDisplayed()
    }

    @Test
    fun mediaViewer_showsVideoPlayerAndCallsOnLoad_whenStateIsVideoReady() {
        var onLoadCalled = false
        val fakePlayer = ExoPlayer.Builder(context).build()

        composeTestRule.setContent {
            MediaViewer(
                uiState = MediaViewerUiState.Content.Video.Ready(fakePlayer, dummyBitmap),
                onLoadVideo = { onLoadCalled = true }
            )
        }

        composeTestRule.onNodeWithTag(VIEWER_POST_CAPTURE_VIDEO).assertIsDisplayed()
        assertTrue("onLoadVideo callback must be triggered", onLoadCalled)
    }

    @Test
    fun mediaViewer_showsNoMediaText_whenStateIsLoading() {
        composeTestRule.setContent {
            MediaViewer(
                uiState = MediaViewerUiState.Loading,
                onLoadVideo = {}
            )
        }

        val noMediaText = context.getString(R.string.no_media_available)
        composeTestRule.onNodeWithText(noMediaText).assertIsDisplayed()
    }

    @Test
    fun mediaViewer_showsErrorText_whenStateIsError() {
        composeTestRule.setContent {
            MediaViewer(
                uiState = MediaViewerUiState.Error,
                onLoadVideo = {}
            )
        }

        val errorText = context.getString(R.string.error_loading_media)
        composeTestRule.onNodeWithText(errorText).assertIsDisplayed()
    }

    @Test
    fun buttons_triggerCorrectCallbacksWhenClicked() {
        var exitClicked = false
        var shareClicked = false
        var saveClicked = false
        var deleteClicked = false
        var editClicked = false

        composeTestRule.setContent {
            androidx.compose.foundation.layout.Column {
                ExitPostCaptureButton(onExitPostCapture = { exitClicked = true })
                ShareCurrentMediaButton(onClick = { shareClicked = true })
                SaveCurrentMediaButton(onClick = { saveClicked = true })
                DeleteCurrentMediaButton(onClick = { deleteClicked = true })
                EditCurrentMediaButton(onClick = { editClicked = true })
            }
        }

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_EXIT).performClick()
        assertTrue("Exit button clicked", exitClicked)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SHARE).performClick()
        assertTrue("Share button clicked", shareClicked)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SAVE).performClick()
        assertTrue("Save button clicked", saveClicked)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_DELETE).performClick()
        assertTrue("Delete button clicked", deleteClicked)

        composeTestRule.onNodeWithTag("BUTTON_POST_CAPTURE_EDIT").performClick()
        assertTrue("Edit button clicked", editClicked)
    }
}
