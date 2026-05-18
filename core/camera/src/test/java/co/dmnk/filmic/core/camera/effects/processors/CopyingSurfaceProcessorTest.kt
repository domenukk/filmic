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
package co.dmnk.filmic.core.camera.effects.processors

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.params.StreamConfigurationMap
import android.util.Size
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.core.impl.CameraInfoInternal
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkStatic
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class CopyingSurfaceProcessorTest {

    @Before
    fun setUp() {
        System.setProperty("skip_native_lib_load", "true")
        mockkStatic(Camera2CameraInfo::class)
    }

    @After
    fun tearDown() {
        unmockkStatic(Camera2CameraInfo::class)
    }

    @Test
    fun testVulkanSurfaceProcessor_initializesWithoutCameraInfo() {
        val processor = VulkanSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined), null)
        assertThat(processor).isNotNull()
        assertThat(processor.rawSurface).isNull()
    }

    @Test
    @Config(sdk = [30])
    fun testVulkanSurfaceProcessor_rawGated_whenNotSupported() {
        val cameraInfo = mockk<CameraInfoInternal>(relaxed = true)
        val camera2Info = mockk<Camera2CameraInfo>(relaxed = true)

        every { Camera2CameraInfo.from(cameraInfo) } returns camera2Info
        every {
            camera2Info.getCameraCharacteristic(
                CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES
            )
        } returns intArrayOf(
            CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE
        )

        val processor = VulkanSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined), cameraInfo)
        assertThat(processor.rawSurface).isNull()
    }

    @Test
    @Config(sdk = [30])
    fun testVulkanSurfaceProcessor_rawInitialized_whenSupported() {
        val cameraInfo = mockk<CameraInfoInternal>(relaxed = true)
        val camera2Info = mockk<Camera2CameraInfo>(relaxed = true)
        val streamMap = mockk<StreamConfigurationMap>(relaxed = true)

        every { Camera2CameraInfo.from(cameraInfo) } returns camera2Info
        every {
            camera2Info.getCameraCharacteristic(
                CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES
            )
        } returns intArrayOf(
            CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW
        )
        every {
            camera2Info.getCameraCharacteristic(
                CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP
            )
        } returns streamMap
        every { streamMap.getOutputSizes(ImageFormat.RAW_SENSOR) } returns arrayOf(Size(4000, 3000))

        val processor = VulkanSurfaceProcessor(CoroutineScope(Dispatchers.Unconfined), cameraInfo)
        assertThat(processor).isNotNull()
        // Note: In Robolectric environment ImageReader surface generation is fully supported,
        // so rawSurface is created successfully if RAW capabilities are present!
        assertThat(processor.rawSurface).isNotNull()
    }
}
