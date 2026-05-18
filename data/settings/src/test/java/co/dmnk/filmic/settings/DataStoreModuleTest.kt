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
package co.dmnk.filmic.settings

import android.content.Context
import androidx.datastore.core.CorruptionException
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.model.proto.DarkMode
import co.dmnk.filmic.model.proto.FlashMode
import co.dmnk.filmic.model.proto.LensFacing
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class DataStoreModuleTest {

    @Test
    fun testSerializerDefaultValue() {
        val defaultValue = JcaSettingsSerializer.defaultValue
        assertEquals(DarkMode.DARK_MODE_DARK, defaultValue.darkModeStatus)
        assertEquals(LensFacing.LENS_FACING_BACK, defaultValue.defaultLensFacing)
        assertEquals(FlashMode.FLASH_MODE_OFF, defaultValue.flashModeStatus)
        assertEquals(true, defaultValue.audioEnabledStatus)
    }

    @Test
    fun testSerializerReadWrite() = runTest {
        val customSettings = JcaSettings.newBuilder()
            .setDarkModeStatus(DarkMode.DARK_MODE_LIGHT)
            .setDefaultLensFacing(LensFacing.LENS_FACING_FRONT)
            .setFlashModeStatus(FlashMode.FLASH_MODE_ON)
            .setAudioEnabledStatus(false)
            .build()

        val outputStream = ByteArrayOutputStream()
        JcaSettingsSerializer.writeTo(customSettings, outputStream)

        val inputStream = ByteArrayInputStream(outputStream.toByteArray())
        val readSettings = JcaSettingsSerializer.readFrom(inputStream)

        assertEquals(DarkMode.DARK_MODE_LIGHT, readSettings.darkModeStatus)
        assertEquals(LensFacing.LENS_FACING_FRONT, readSettings.defaultLensFacing)
        assertEquals(FlashMode.FLASH_MODE_ON, readSettings.flashModeStatus)
        assertEquals(false, readSettings.audioEnabledStatus)
    }

    @Test(expected = CorruptionException::class)
    fun testSerializerReadCorrupted() = runTest {
        val corruptedBytes = byteArrayOf(0x12, 0x34, 0x56, 0x78)
        JcaSettingsSerializer.readFrom(ByteArrayInputStream(corruptedBytes))
    }

    @Test
    fun testProvideDataStore() = runTest {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val dataStore = DataStoreModule.provideDataStore(context)
        assertNotNull(dataStore)

        val data = dataStore.data.first()
        assertNotNull(data)
        assertEquals(DarkMode.DARK_MODE_DARK, data.darkModeStatus)
    }
}
