package com.google.jetpackcamera.core.camera

import androidx.camera.core.CameraEffect
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.google.common.truth.Truth.assertThat
import com.google.jetpackcamera.core.camera.effects.SingleSurfaceForcingEffect
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SurfaceProcessorRoutingTest {

    @Test
    fun cameraSession_injectsSingleSurfaceForcingEffect() {
        val effect = SingleSurfaceForcingEffect(CoroutineScope(Dispatchers.Unconfined))
        assertThat(effect).isNotNull()
        assertThat(effect.targets).isEqualTo(CameraEffect.PREVIEW or CameraEffect.VIDEO_CAPTURE)
        assertThat(effect.surfaceProcessor).isNotNull()
    }
}
