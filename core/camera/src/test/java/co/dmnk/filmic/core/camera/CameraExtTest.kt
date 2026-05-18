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

import androidx.camera.core.CameraInfo
import androidx.camera.core.CameraSelector
import androidx.camera.core.DynamicRange as CXDynamicRange
import androidx.camera.core.ImageCapture
import androidx.camera.video.Quality
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.VideoQuality
import io.mockk.every
import io.mockk.mockk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class CameraExtTest {

    @Test
    fun verify_appLensFacing_mapping() {
        val frontInfo = mockk<CameraInfo> {
            every { lensFacing } returns CameraSelector.LENS_FACING_FRONT
        }
        assertEquals(LensFacing.FRONT, frontInfo.appLensFacing)

        val backInfo = mockk<CameraInfo> {
            every { lensFacing } returns CameraSelector.LENS_FACING_BACK
        }
        assertEquals(LensFacing.BACK, backInfo.appLensFacing)

        val invalidInfo = mockk<CameraInfo> {
            every { lensFacing } returns CameraSelector.LENS_FACING_UNKNOWN
        }
        assertThrows(IllegalArgumentException::class.java) {
            invalidInfo.appLensFacing
        }
    }

    @Test
    fun verify_dynamicRange_conversions() {
        assertEquals(DynamicRange.SDR, CXDynamicRange.SDR.toSupportedAppDynamicRange())
        assertEquals(DynamicRange.HLG10, CXDynamicRange.HLG_10_BIT.toSupportedAppDynamicRange())
        assertNull(CXDynamicRange.UNSPECIFIED.toSupportedAppDynamicRange())

        assertEquals(CXDynamicRange.SDR, DynamicRange.SDR.toCXDynamicRange())
        assertEquals(CXDynamicRange.HLG_10_BIT, DynamicRange.HLG10.toCXDynamicRange())
    }

    @Test
    fun verify_lensFacing_toCameraSelector() {
        assertEquals(CameraSelector.DEFAULT_FRONT_CAMERA, LensFacing.FRONT.toCameraSelector())
        assertEquals(CameraSelector.DEFAULT_BACK_CAMERA, LensFacing.BACK.toCameraSelector())
    }

    @Test
    fun verify_toAppImageFormat() {
        assertEquals(ImageOutputFormat.JPEG, ImageCapture.OUTPUT_FORMAT_JPEG.toAppImageFormat())
        assertEquals(
            ImageOutputFormat.JPEG_ULTRA_HDR,
            ImageCapture.OUTPUT_FORMAT_JPEG_ULTRA_HDR.toAppImageFormat()
        )
        assertNull((-1).toAppImageFormat())
    }

    @Test
    fun verify_videoQuality_conversions() {
        assertEquals(Quality.SD, VideoQuality.SD.toQuality())
        assertEquals(Quality.HD, VideoQuality.HD.toQuality())
        assertEquals(Quality.FHD, VideoQuality.FHD.toQuality())
        assertEquals(Quality.UHD, VideoQuality.UHD.toQuality())
        assertNull(VideoQuality.UNSPECIFIED.toQuality())

        assertEquals(VideoQuality.SD, Quality.SD.toVideoQuality())
        assertEquals(VideoQuality.HD, Quality.HD.toVideoQuality())
        assertEquals(VideoQuality.FHD, Quality.FHD.toVideoQuality())
        assertEquals(VideoQuality.UHD, Quality.UHD.toVideoQuality())
        assertEquals(VideoQuality.UNSPECIFIED, Quality.HIGHEST.toVideoQuality())
    }
}
