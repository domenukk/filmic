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
package co.dmnk.filmic.core.camera

import android.graphics.Rect
import android.util.Size
import co.dmnk.filmic.model.VideoQuality
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class UseCaseGroupBuilderTest {

    @Test
    fun testGetVideoQualityFromResolution() {
        assertEquals(VideoQuality.UHD, getVideoQualityFromResolution(Size(3840, 2160)))
        assertEquals(VideoQuality.FHD, getVideoQualityFromResolution(Size(1920, 1080)))
        assertEquals(VideoQuality.HD, getVideoQualityFromResolution(Size(1280, 720)))
        assertEquals(VideoQuality.SD, getVideoQualityFromResolution(Size(720, 480)))
        assertEquals(VideoQuality.UNSPECIFIED, getVideoQualityFromResolution(null))
        assertEquals(VideoQuality.UNSPECIFIED, getVideoQualityFromResolution(Size(100, 100)))
    }

    @Test
    fun testGetWidthFromCropRect() {
        val rect = Rect(10, 20, 30, 40) // left, top, right, bottom
        assertEquals(20, getWidthFromCropRect(rect))
        assertEquals(0, getWidthFromCropRect(null))
    }

    @Test
    fun testGetHeightFromCropRect() {
        val rect = Rect(10, 20, 30, 40) // left, top, right, bottom
        assertEquals(20, getHeightFromCropRect(rect))
        assertEquals(0, getHeightFromCropRect(null))
    }
}
