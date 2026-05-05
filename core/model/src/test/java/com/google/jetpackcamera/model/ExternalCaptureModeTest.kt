package com.google.jetpackcamera.model

import com.google.jetpackcamera.model.ExternalCaptureMode.Companion.toCaptureMode
import org.junit.Assert.assertEquals
import org.junit.Test

class ExternalCaptureModeTest {

    @Test
    fun toCaptureMode_ImageCapture_ReturnsImageOnly() {
        assertEquals(CaptureMode.IMAGE_ONLY, ExternalCaptureMode.ImageCapture.toCaptureMode())
    }

    @Test
    fun toCaptureMode_MultipleImageCapture_ReturnsImageOnly() {
        assertEquals(CaptureMode.IMAGE_ONLY, ExternalCaptureMode.MultipleImageCapture.toCaptureMode())
    }

    @Test
    fun toCaptureMode_VideoCapture_ReturnsVideoOnly() {
        assertEquals(CaptureMode.VIDEO_ONLY, ExternalCaptureMode.VideoCapture.toCaptureMode())
    }

    @Test
    fun toCaptureMode_Standard_ReturnsNull() {
        assertEquals(null, ExternalCaptureMode.Standard.toCaptureMode())
    }

    @Test
    fun toCaptureMode_EditMedia_ReturnsNull() {
        assertEquals(null, ExternalCaptureMode.EditMedia.toCaptureMode())
    }
}
