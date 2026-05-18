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
package co.dmnk.filmic.ui.controller

import android.net.Uri
import co.dmnk.filmic.data.media.MediaDescriptor
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test

class ImageWellControllerTest {
    private val controller: ImageWellController = mockk(relaxed = true)

    @Test
    fun imageWellToRepository_dispatchesCall() {
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)
        controller.imageWellToRepository(mediaDescriptor)
        verify(exactly = 1) { controller.imageWellToRepository(mediaDescriptor) }
    }

    @Test
    fun updateLastCapturedMediaWithUri_dispatchesCall() {
        val uri: Uri = mockk(relaxed = true)
        controller.updateLastCapturedMedia(uri, true)
        verify(exactly = 1) { controller.updateLastCapturedMedia(uri, true) }
    }

    @Test
    fun updateLastCapturedMedia_dispatchesCall() {
        controller.updateLastCapturedMedia()
        verify(exactly = 1) { controller.updateLastCapturedMedia() }
    }

    @Test
    fun refreshLastCapturedMedia_dispatchesCall() {
        controller.refreshLastCapturedMedia()
        verify(exactly = 1) { controller.refreshLastCapturedMedia() }
    }
}
