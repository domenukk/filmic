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
package co.dmnk.filmic.core.camera.service

import android.hardware.HardwareBuffer
import android.provider.MediaStore
import co.dmnk.filmic.core.camera.FilmicEngine
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockkObject
import io.mockk.unmockkAll
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLog

@RunWith(RobolectricTestRunner::class)
class RawProcessingServiceTest {

    companion object {
        init {
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Before
    fun setUp() {
        ShadowLog.stream = System.out
        mockkObject(FilmicEngine)
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun processRawMemoryBuffer_savesToMediaStore() {
        // Arrange
        val width = 100
        val height = 100
        val buffer = HardwareBuffer.create(
            width,
            height,
            HardwareBuffer.RGBA_8888,
            1,
            HardwareBuffer.USAGE_CPU_WRITE_OFTEN
        )
        val frame = RawFrame(buffer, width, height)

        val expectedJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x00.toByte()) // Mock JPEG
        every { FilmicEngine.processHardwareBuffer(any(), any(), any()) } returns expectedJpeg
        every { FilmicEngine.exportDng(any(), any(), any()) } returns byteArrayOf(1, 2, 3)

        val controller = Robolectric.buildService(RawProcessingService::class.java).create()
        val service = controller.get()

        // Act
        service.processRawMemoryBuffer(frame)

        // Assert
        val resolver = service.contentResolver
        val cursor = resolver.query(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            null,
            null,
            null,
            null
        )
        assertThat(cursor).isNotNull()
        assertThat(cursor?.count).isGreaterThan(0)
        cursor?.close()
        controller.destroy()
    }
}
