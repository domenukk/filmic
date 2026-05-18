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
package co.dmnk.filmic.settings.testing

import androidx.datastore.core.CorruptionException
import co.dmnk.filmic.model.proto.DarkMode
import co.dmnk.filmic.model.proto.FlashMode
import co.dmnk.filmic.model.proto.LensFacing
import co.dmnk.filmic.settings.JcaSettings
import com.google.common.truth.Truth.assertThat
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FakeJcaSettingsSerializerTest {

    @Test
    fun testDefaultValue() {
        val serializer = FakeJcaSettingsSerializer()
        val defaultValue = serializer.defaultValue
        assertThat(defaultValue.darkModeStatus).isEqualTo(DarkMode.DARK_MODE_SYSTEM)
        assertThat(defaultValue.defaultLensFacing).isEqualTo(LensFacing.LENS_FACING_BACK)
        assertThat(defaultValue.flashModeStatus).isEqualTo(FlashMode.FLASH_MODE_OFF)
    }

    @Test
    fun testReadWrite() = runTest {
        val serializer = FakeJcaSettingsSerializer()
        val customSettings = JcaSettings.newBuilder()
            .setDarkModeStatus(DarkMode.DARK_MODE_LIGHT)
            .setDefaultLensFacing(LensFacing.LENS_FACING_FRONT)
            .setFlashModeStatus(FlashMode.FLASH_MODE_ON)
            .build()

        val outputStream = ByteArrayOutputStream()
        serializer.writeTo(customSettings, outputStream)

        val inputStream = ByteArrayInputStream(outputStream.toByteArray())
        val readSettings = serializer.readFrom(inputStream)

        assertThat(readSettings.darkModeStatus).isEqualTo(DarkMode.DARK_MODE_LIGHT)
        assertThat(readSettings.defaultLensFacing).isEqualTo(LensFacing.LENS_FACING_FRONT)
        assertThat(readSettings.flashModeStatus).isEqualTo(FlashMode.FLASH_MODE_ON)
    }

    @Test(expected = CorruptionException::class)
    fun testReadFromThrowsCorruptionException_whenFlagIsTrue() = runTest {
        val serializer = FakeJcaSettingsSerializer(failReadWithCorruptionException = true)
        val emptyStream = ByteArrayInputStream(byteArrayOf())
        serializer.readFrom(emptyStream)
    }

    @Test(expected = CorruptionException::class)
    fun testReadFromThrowsCorruptionException_whenInvalidBytes() = runTest {
        val serializer = FakeJcaSettingsSerializer()
        val corruptedBytes = byteArrayOf(0x12, 0x34, 0x56, 0x78)
        serializer.readFrom(ByteArrayInputStream(corruptedBytes))
    }
}
