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
package co.dmnk.filmic.ui.uistate.capture

import android.graphics.Bitmap
import android.net.Uri
import co.dmnk.filmic.data.media.MediaDescriptor
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ImageWellUiStateTest {

    @Test
    fun unavailableState() {
        val state: ImageWellUiState = ImageWellUiState.Unavailable
        assertEquals(ImageWellUiState.Unavailable, state)
    }

    @Test
    fun contentState_holdsMediaDescriptor() {
        val uri = Uri.parse("content://media/external/images/media/1")
        val bitmap = Bitmap.createBitmap(10, 10, Bitmap.Config.ARGB_8888)
        val mediaDescriptor = MediaDescriptor.Content.Image(uri, bitmap, false)

        val state = ImageWellUiState.Content(mediaDescriptor)

        assertEquals(mediaDescriptor, state.mediaDescriptor)
    }
}
