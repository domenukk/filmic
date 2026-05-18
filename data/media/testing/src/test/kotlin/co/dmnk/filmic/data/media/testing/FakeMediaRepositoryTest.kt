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
package co.dmnk.filmic.data.media.testing

import androidx.core.net.toUri
import co.dmnk.filmic.data.media.Media
import co.dmnk.filmic.data.media.MediaDescriptor
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FakeMediaRepositoryTest {

    @Test
    fun initialCurrentMedia_isNone() = runTest {
        val repository = FakeMediaRepository()
        assertThat(repository.currentMedia.value).isEqualTo(MediaDescriptor.None)
    }

    @Test
    fun setCurrentMedia_updatesCurrentMedia() = runTest {
        val repository = FakeMediaRepository()
        val uri = "test://image".toUri()
        val imageDescriptor = MediaDescriptor.Content.Image(uri, null)

        repository.setCurrentMedia(imageDescriptor)

        assertThat(repository.currentMedia.value).isEqualTo(imageDescriptor)
    }

    @Test
    fun deleteMedia_whenCurrentMedia_resetsToNone() = runTest {
        val repository = FakeMediaRepository()
        val uri = "test://image".toUri()
        val imageDescriptor = MediaDescriptor.Content.Image(uri, null)

        repository.setCurrentMedia(imageDescriptor)
        assertThat(repository.currentMedia.value).isEqualTo(imageDescriptor)

        val deleted = repository.deleteMedia(imageDescriptor)

        assertThat(deleted).isTrue()
        assertThat(repository.currentMedia.value).isEqualTo(MediaDescriptor.None)
    }

    @Test
    fun deleteMedia_whenNotCurrentMedia_doesNotResetCurrentMedia() = runTest {
        val repository = FakeMediaRepository()
        val uri1 = "test://image1".toUri()
        val uri2 = "test://image2".toUri()
        val currentDescriptor = MediaDescriptor.Content.Image(uri1, null)
        val otherDescriptor = MediaDescriptor.Content.Image(uri2, null)

        repository.setCurrentMedia(currentDescriptor)

        val deleted = repository.deleteMedia(otherDescriptor)

        assertThat(deleted).isTrue()
        assertThat(repository.currentMedia.value).isEqualTo(currentDescriptor)
    }

    @Test
    fun deleteMedia_whenHandlerReturnsFalse_doesNotResetCurrentMedia() = runTest {
        val repository = FakeMediaRepository()
        repository.deleteMediaHandler = { false }
        val uri = "test://image".toUri()
        val imageDescriptor = MediaDescriptor.Content.Image(uri, null)

        repository.setCurrentMedia(imageDescriptor)

        val deleted = repository.deleteMedia(imageDescriptor)

        assertThat(deleted).isFalse()
        assertThat(repository.currentMedia.value).isEqualTo(imageDescriptor)
    }

    @Test
    fun getMediaDescriptor_returnsCorrectDescriptor() = runTest {
        val repository = FakeMediaRepository()
        val uri = "test://uri".toUri()

        val videoDescriptor = repository.getMediaDescriptor(uri, isVideo = true)
        assertThat(videoDescriptor).isInstanceOf(MediaDescriptor.Content.Video::class.java)
        assertThat((videoDescriptor as MediaDescriptor.Content.Video).uri).isEqualTo(uri)

        val imageDescriptor = repository.getMediaDescriptor(uri, isVideo = false)
        assertThat(imageDescriptor).isInstanceOf(MediaDescriptor.Content.Image::class.java)
        assertThat((imageDescriptor as MediaDescriptor.Content.Image).uri).isEqualTo(uri)
    }

    @Test
    fun load_usesLoadHandler() = runTest {
        val repository = FakeMediaRepository()
        val expectedMedia = Media.Error
        repository.loadHandler = { expectedMedia }

        val loaded = repository.load(MediaDescriptor.None)

        assertThat(loaded).isEqualTo(expectedMedia)
    }

    @Test
    fun saveToMediaStore_usesHandler() = runTest {
        val repository = FakeMediaRepository()
        val customUri = "saved://custom".toUri()
        repository.saveToMediaStoreHandler = { customUri }

        val uri = "test://image".toUri()
        val result = repository.saveToMediaStore(
            MediaDescriptor.Content.Image(uri, null),
            "test.jpg"
        )

        assertThat(result).isEqualTo(customUri)
    }

    @Test
    fun getLastCapturedMedia_returnsNone() = runTest {
        val repository = FakeMediaRepository()
        assertThat(repository.getLastCapturedMedia()).isEqualTo(MediaDescriptor.None)
    }
}
