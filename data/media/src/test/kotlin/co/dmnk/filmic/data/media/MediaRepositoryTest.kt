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
package co.dmnk.filmic.data.media

import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import com.google.common.truth.Truth.assertThat
import java.io.File
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.TIRAMISU])
class MediaRepositoryTest {

    @Test
    fun verifyMediaDescriptorNone() {
        val none: MediaDescriptor = MediaDescriptor.None
        assertThat(none).isEqualTo(MediaDescriptor.None)
    }

    @Test
    fun verifyMediaDescriptorContentImage() {
        val uri = Uri.parse("content://media/external/images/1")
        val bitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)

        val image = MediaDescriptor.Content.Image(uri, bitmap)

        assertThat(image.uri).isEqualTo(uri)
        assertThat(image.thumbnail).isEqualTo(bitmap)
        assertThat(image.isCached).isFalse()
        assertThat(image).isInstanceOf(MediaDescriptor.Content::class.java)
        assertThat(image).isInstanceOf(MediaDescriptor::class.java)

        val cachedImage = MediaDescriptor.Content.Image(uri, null, isCached = true)
        assertThat(cachedImage.thumbnail).isNull()
        assertThat(cachedImage.isCached).isTrue()
    }

    @Test
    fun verifyMediaDescriptorContentVideo() {
        val uri = Uri.parse("content://media/external/video/1")
        val bitmap = Bitmap.createBitmap(200, 200, Bitmap.Config.ARGB_8888)

        val video = MediaDescriptor.Content.Video(uri, bitmap)

        assertThat(video.uri).isEqualTo(uri)
        assertThat(video.thumbnail).isEqualTo(bitmap)
        assertThat(video.isCached).isFalse()
        assertThat(video).isInstanceOf(MediaDescriptor.Content::class.java)
        assertThat(video).isInstanceOf(MediaDescriptor::class.java)

        val cachedVideo = MediaDescriptor.Content.Video(uri, null, isCached = true)
        assertThat(cachedVideo.thumbnail).isNull()
        assertThat(cachedVideo.isCached).isTrue()
    }

    @Test
    fun verifyMediaNoneAndError() {
        val none: Media = Media.None
        assertThat(none).isEqualTo(Media.None)

        val error: Media = Media.Error
        assertThat(error).isEqualTo(Media.Error)
    }

    @Test
    fun verifyMediaImage() {
        val bitmap = Bitmap.createBitmap(300, 300, Bitmap.Config.ARGB_8888)
        val image = Media.Image(bitmap)

        assertThat(image.bitmap).isEqualTo(bitmap)
        assertThat(image).isInstanceOf(Media::class.java)
    }

    @Test
    fun verifyMediaVideo() {
        val uri = Uri.parse("file:///sdcard/video.mp4")
        val file = File("/sdcard/video.mp4")
        val video = Media.Video(
            uri = uri,
            file = file,
            durationMillis = 5000L,
            width = 1920,
            height = 1080,
            codec = "video/mp4"
        )

        assertThat(video.uri).isEqualTo(uri)
        assertThat(video.file).isEqualTo(file)
        assertThat(video.durationMillis).isEqualTo(5000L)
        assertThat(video.width).isEqualTo(1920)
        assertThat(video.height).isEqualTo(1080)
        assertThat(video.codec).isEqualTo("video/mp4")
        assertThat(video).isInstanceOf(Media::class.java)
    }
}
