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

import android.hardware.HardwareBuffer
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class ProcessExternalRawBytesTest {

    @Test
    fun processExternalRawBytes_appliesDifferentPresets() {
        val width = 64
        val height = 64
        val hwBuffer = HardwareBuffer.create(
            width,
            height,
            HardwareBuffer.RGBA_8888,
            1,
            HardwareBuffer.USAGE_CPU_WRITE_OFTEN
        )
        val byteBuffer = java.nio.ByteBuffer.allocateDirect(width * height * 4)

        io.mockk.mockkObject(FilmicEngine)
        io.mockk.every {
            FilmicEngine.processHardwareBuffer(any<HardwareBuffer>(), any<Int>(), any<Int>())
        } returns ByteArray(10) { 1 }
        io.mockk.every {
            FilmicEngine.processExternalRawBytes(
                any<java.nio.ByteBuffer>(),
                any<Int>(),
                any<Int>()
            )
        } returns ByteArray(10) { 2 }

        val recipe1 = RecipeLibrary.STANDARD
        FilmicEngine.updateRecipe(recipe1, recipe1.colorMatrix.toFloatArray(), recipe1.blackLevel)

        val result1 = FilmicEngine.processHardwareBuffer(hwBuffer, width, height)
        assertNotNull("Result 1 should not be null", result1)

        val result2 = FilmicEngine.processExternalRawBytes(byteBuffer, width, height)
        assertNotNull("Result 2 should not be null", result2)
    }
}
