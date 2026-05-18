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
package co.dmnk.filmic.ui.controller.impl

import android.net.Uri
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.IntProgress
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.SaveMode
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

class UtilsTest {
    @Test
    fun postCurrentMediaToMediaRepository_setsCurrentMedia() = runTest {
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)

        Utils.postCurrentMediaToMediaRepository(mediaRepository, mediaDescriptor)

        coVerify(exactly = 1) { mediaRepository.setCurrentMedia(mediaDescriptor) }
    }

    @Test
    fun nextSaveLocation_standardImmediate_returnsDefault() {
        val (location, progress) = Utils.nextSaveLocation(
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) }
        )
        assertEquals(SaveLocation.Default, location)
        assertEquals(null, progress)
    }

    @Test
    fun nextSaveLocation_externalCapture_callsCallback() {
        val expectedLocation = SaveLocation.Default
        val expectedProgress = IntProgress(1, 1..5)
        val (location, progress) = Utils.nextSaveLocation(
            saveMode = SaveMode.Immediate,
            externalCaptureMode = ExternalCaptureMode.ImageCapture,
            externalCapturesCallback = { Pair(expectedLocation, expectedProgress) }
        )
        assertEquals(expectedLocation, location)
        assertEquals(expectedProgress, progress)
    }

    @Test
    fun nextSaveLocation_cacheAndReview_returnsCache() {
        val uri: Uri = mockk(relaxed = true)
        val saveMode = SaveMode.CacheAndReview(cacheDir = uri)
        val (location, progress) = Utils.nextSaveLocation(
            saveMode = saveMode,
            externalCaptureMode = ExternalCaptureMode.Standard,
            externalCapturesCallback = { Pair(SaveLocation.Default, null) }
        )
        assertEquals(SaveLocation.Cache(uri), location)
        assertEquals(null, progress)
    }
}
