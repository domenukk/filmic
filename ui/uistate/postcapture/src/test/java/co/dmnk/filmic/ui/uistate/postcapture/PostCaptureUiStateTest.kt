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
package co.dmnk.filmic.ui.uistate.postcapture

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class PostCaptureUiStateTest {

    @Test
    fun loadingState_isSingleton() {
        val state1 = PostCaptureUiState.Loading
        val state2 = PostCaptureUiState.Loading
        assertEquals(state1, state2)
    }

    @Test
    fun readyState_hasCorrectDefaults() {
        val state = PostCaptureUiState.Ready()
        assertEquals(MediaViewerUiState.Loading, state.viewerUiState)
        assertEquals(DeleteButtonUiState.Unavailable, state.deleteButtonUiState)
        assertEquals(ShareButtonUiState.Unavailable, state.shareButtonUiState)
    }

    @Test
    fun readyState_equalityAndInequality() {
        val state1 = PostCaptureUiState.Ready(
            viewerUiState = MediaViewerUiState.Error,
            deleteButtonUiState = DeleteButtonUiState.Ready,
            shareButtonUiState = ShareButtonUiState.Ready
        )

        val state2 = PostCaptureUiState.Ready(
            viewerUiState = MediaViewerUiState.Error,
            deleteButtonUiState = DeleteButtonUiState.Ready,
            shareButtonUiState = ShareButtonUiState.Ready
        )

        val state3 = PostCaptureUiState.Ready(
            viewerUiState = MediaViewerUiState.Loading,
            deleteButtonUiState = DeleteButtonUiState.Ready,
            shareButtonUiState = ShareButtonUiState.Ready
        )

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, PostCaptureUiState.Loading)
    }
}
