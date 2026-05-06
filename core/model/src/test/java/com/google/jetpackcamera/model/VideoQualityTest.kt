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
package com.google.jetpackcamera.model

import org.junit.Assert.assertEquals
import org.junit.Test

class VideoQualityTest {
    @Test
    fun verify_VideoQuality_values() {
        val values = VideoQuality.values()
        assertEquals(5, values.size)
        assertEquals(VideoQuality.UNSPECIFIED, VideoQuality.valueOf("UNSPECIFIED"))
        assertEquals(VideoQuality.SD, VideoQuality.valueOf("SD"))
        assertEquals(VideoQuality.HD, VideoQuality.valueOf("HD"))
        assertEquals(VideoQuality.FHD, VideoQuality.valueOf("FHD"))
        assertEquals(VideoQuality.UHD, VideoQuality.valueOf("UHD"))
    }
}
