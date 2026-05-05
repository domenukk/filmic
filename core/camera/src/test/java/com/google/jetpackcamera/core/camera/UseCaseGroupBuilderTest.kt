package com.google.jetpackcamera.core.camera

import android.graphics.Rect
import android.util.Size
import androidx.camera.core.CameraInfo
import androidx.camera.core.UseCaseGroup
import com.google.jetpackcamera.model.AspectRatio
import com.google.jetpackcamera.model.DeviceRotation
import com.google.jetpackcamera.model.VideoQuality
import org.junit.Assert.assertEquals
import org.junit.Test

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
