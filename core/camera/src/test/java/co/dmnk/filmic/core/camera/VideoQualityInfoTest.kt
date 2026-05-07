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
package com.google.jetpackcamera.core.camera

import com.google.jetpackcamera.model.VideoQuality
import org.junit.Assert.assertEquals
import org.junit.Test

class VideoQualityInfoTest {
    @Test
    fun verify_VideoQualityInfo_initialization() {
        val info = VideoQualityInfo(
            quality = VideoQuality.FHD,
            width = 1920,
            height = 1080
        )
        assertEquals(VideoQuality.FHD, info.quality)
        assertEquals(1920, info.width)
        assertEquals(1080, info.height)
    }

    @Test
    fun verify_VideoQualityInfo_defaults() {
        val info = VideoQualityInfo(VideoQuality.UNSPECIFIED, 0, 0)
        assertEquals(VideoQuality.UNSPECIFIED, info.quality)
        assertEquals(0, info.width)
        assertEquals(0, info.height)
    }
}
