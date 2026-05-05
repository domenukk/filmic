package com.google.jetpackcamera.core.camera.effects

import androidx.camera.core.DynamicRange
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ShaderCopyTest {
    @Test
    fun shaderCopy_initializes() {
        val shaderCopy = ShaderCopy(DynamicRange.SDR)
        assertNotNull(shaderCopy)
    }
}
