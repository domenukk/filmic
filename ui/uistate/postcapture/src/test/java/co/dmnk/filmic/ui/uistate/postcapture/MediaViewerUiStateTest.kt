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

import android.graphics.Bitmap
import androidx.media3.common.Player
import io.mockk.mockk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class MediaViewerUiStateTest {

    @Test
    fun singletons_areDistinctAndEqualThemselves() {
        val loading1 = MediaViewerUiState.Loading
        val loading2 = MediaViewerUiState.Loading
        val error1 = MediaViewerUiState.Error
        val error2 = MediaViewerUiState.Error

        assertEquals(loading1, loading2)
        assertEquals(error1, error2)
        assertNotEquals(loading1, error1)
    }

    @Test
    fun videoLoadingState_equalityAndInequality() {
        val bitmap1 = mockk<Bitmap>()
        val bitmap2 = mockk<Bitmap>()

        val state1 = MediaViewerUiState.Content.Video.Loading(bitmap1)
        val state2 = MediaViewerUiState.Content.Video.Loading(bitmap1)
        val state3 = MediaViewerUiState.Content.Video.Loading(bitmap2)
        val stateNull = MediaViewerUiState.Content.Video.Loading(null)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, stateNull)
    }

    @Test
    fun videoReadyState_equalityAndInequality() {
        val bitmap = mockk<Bitmap>()
        val player1 = mockk<Player>()
        val player2 = mockk<Player>()

        val state1 = MediaViewerUiState.Content.Video.Ready(player1, bitmap)
        val state2 = MediaViewerUiState.Content.Video.Ready(player1, bitmap)
        val state3 = MediaViewerUiState.Content.Video.Ready(player2, bitmap)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertEquals(player1, state1.player)
        assertEquals(bitmap, state1.thumbnail)
    }

    @Test
    fun imageState_equalityAndInequality() {
        val bitmap1 = mockk<Bitmap>()
        val bitmap2 = mockk<Bitmap>()

        val state1 = MediaViewerUiState.Content.Image(bitmap1)
        val state2 = MediaViewerUiState.Content.Image(bitmap1)
        val state3 = MediaViewerUiState.Content.Image(bitmap2)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertEquals(bitmap1, state1.imageBitmap)
    }
}
