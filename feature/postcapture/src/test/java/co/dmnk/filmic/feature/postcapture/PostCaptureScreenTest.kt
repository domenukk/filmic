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
package co.dmnk.filmic.feature.postcapture

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.feature.postcapture.ui.BUTTON_POST_CAPTURE_DELETE
import co.dmnk.filmic.feature.postcapture.ui.BUTTON_POST_CAPTURE_EXIT
import co.dmnk.filmic.feature.postcapture.ui.BUTTON_POST_CAPTURE_SAVE
import co.dmnk.filmic.feature.postcapture.ui.BUTTON_POST_CAPTURE_SHARE
import co.dmnk.filmic.feature.postcapture.ui.VIEWER_POST_CAPTURE_IMAGE
import co.dmnk.filmic.ui.uistate.postcapture.DeleteButtonUiState
import co.dmnk.filmic.ui.uistate.postcapture.MediaViewerUiState
import co.dmnk.filmic.ui.uistate.postcapture.PostCaptureUiState
import co.dmnk.filmic.ui.uistate.postcapture.ShareButtonUiState
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PostCaptureScreenTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val dummyBitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

    @Test
    fun postCaptureComponent_showsLoadingState_whenUiStateIsLoading() {
        composeTestRule.setContent {
            PostCaptureComponent(
                uiState = PostCaptureUiState.Loading,
                onNavigateBack = {},
                onSaveMedia = {},
                onShareCurrentMedia = {},
                onDeleteMedia = {},
                onLoadVideo = {},
                onEditMedia = {}
            )
        }

        val noMediaText = context.getString(R.string.no_media_available)
        composeTestRule.onNodeWithText(noMediaText).assertIsDisplayed()
    }

    @Test
    fun postCaptureComponent_showsAllButtonsAndMedia_whenUiStateIsReady() {
        var navigateBackCalled = false
        var saveMediaCalled = false
        var shareMediaCalled = false
        var deleteMediaCalled = false
        var editMediaCalled = false

        composeTestRule.setContent {
            PostCaptureComponent(
                uiState = PostCaptureUiState.Ready(
                    viewerUiState = MediaViewerUiState.Content.Image(dummyBitmap),
                    deleteButtonUiState = DeleteButtonUiState.Ready,
                    shareButtonUiState = ShareButtonUiState.Ready
                ),
                onNavigateBack = { navigateBackCalled = true },
                onSaveMedia = { saveMediaCalled = true },
                onShareCurrentMedia = { shareMediaCalled = true },
                onDeleteMedia = { callback ->
                    deleteMediaCalled = true
                    callback()
                },
                onLoadVideo = {},
                onEditMedia = { editMediaCalled = true }
            )
        }

        composeTestRule.onNodeWithTag(VIEWER_POST_CAPTURE_IMAGE).assertIsDisplayed()

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_EXIT).performClick()
        assertTrue("Exit button clicked", navigateBackCalled)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SAVE).performClick()
        assertTrue("Save button clicked", saveMediaCalled)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SHARE).performClick()
        assertTrue("Share button clicked", shareMediaCalled)

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_DELETE).performClick()
        assertTrue("Delete button clicked", deleteMediaCalled)

        composeTestRule.onNodeWithTag("BUTTON_POST_CAPTURE_EDIT").performClick()
        assertTrue("Edit button clicked", editMediaCalled)
    }

    @Test
    fun postCaptureComponent_hidesShareAndDeleteButtons_whenUnavailable() {
        composeTestRule.setContent {
            PostCaptureComponent(
                uiState = PostCaptureUiState.Ready(
                    viewerUiState = MediaViewerUiState.Content.Image(dummyBitmap),
                    deleteButtonUiState = DeleteButtonUiState.Unavailable,
                    shareButtonUiState = ShareButtonUiState.Unavailable
                ),
                onNavigateBack = {},
                onSaveMedia = {},
                onShareCurrentMedia = {},
                onDeleteMedia = {},
                onLoadVideo = {},
                onEditMedia = {}
            )
        }

        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SHARE).assertDoesNotExist()
        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_DELETE).assertDoesNotExist()
        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_SAVE).assertIsDisplayed()
        composeTestRule.onNodeWithTag(BUTTON_POST_CAPTURE_EXIT).assertIsDisplayed()
        composeTestRule.onNodeWithTag("BUTTON_POST_CAPTURE_EDIT").assertIsDisplayed()
    }
}
