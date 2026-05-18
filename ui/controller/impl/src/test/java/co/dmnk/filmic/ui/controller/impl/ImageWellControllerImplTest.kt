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
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

class ImageWellControllerImplTest {
    private val testDispatcher = StandardTestDispatcher()
    private val testScope = TestScope(testDispatcher)

    @Test
    fun imageWellToRepository_postsToRepository() = testScope.runTest {
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)
        var callbackCalledWith: MediaDescriptor? = null

        val controller = ImageWellControllerImpl(
            mediaRepository = mediaRepository,
            updateLastCapturedMediaCallback = { callbackCalledWith = it },
            coroutineContext = testDispatcher
        )

        controller.imageWellToRepository(mediaDescriptor)
        advanceUntilIdle()

        coVerify(exactly = 1) { mediaRepository.setCurrentMedia(mediaDescriptor) }
    }

    @Test
    fun updateLastCapturedMediaWithUri_fetchesAndCallsCallback() = testScope.runTest {
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)
        val uri: Uri = mockk(relaxed = true)
        coEvery { mediaRepository.getMediaDescriptor(uri, true) } returns mediaDescriptor

        var callbackCalledWith: MediaDescriptor? = null

        val controller = ImageWellControllerImpl(
            mediaRepository = mediaRepository,
            updateLastCapturedMediaCallback = { callbackCalledWith = it },
            coroutineContext = testDispatcher
        )

        controller.updateLastCapturedMedia(uri, true)
        advanceUntilIdle()

        assertEquals(mediaDescriptor, callbackCalledWith)
    }

    @Test
    fun refreshLastCapturedMedia_fetchesAndCallsCallback() = testScope.runTest {
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)
        coEvery { mediaRepository.getLastCapturedMedia() } returns mediaDescriptor

        var callbackCalledWith: MediaDescriptor? = null

        val controller = ImageWellControllerImpl(
            mediaRepository = mediaRepository,
            updateLastCapturedMediaCallback = { callbackCalledWith = it },
            coroutineContext = testDispatcher
        )

        controller.refreshLastCapturedMedia()
        advanceUntilIdle()

        assertEquals(mediaDescriptor, callbackCalledWith)
    }

    @Test
    fun updateLastCapturedMedia_delegatesToRefresh() = testScope.runTest {
        val mediaRepository: MediaRepository = mockk(relaxed = true)
        val mediaDescriptor: MediaDescriptor = mockk(relaxed = true)
        coEvery { mediaRepository.getLastCapturedMedia() } returns mediaDescriptor

        var callbackCalledWith: MediaDescriptor? = null

        val controller = ImageWellControllerImpl(
            mediaRepository = mediaRepository,
            updateLastCapturedMediaCallback = { callbackCalledWith = it },
            coroutineContext = testDispatcher
        )

        controller.updateLastCapturedMedia()
        advanceUntilIdle()

        assertEquals(mediaDescriptor, callbackCalledWith)
    }
}
