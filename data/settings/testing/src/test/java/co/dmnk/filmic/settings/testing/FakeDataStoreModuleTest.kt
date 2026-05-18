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

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.model.proto.DarkMode
import co.dmnk.filmic.settings.JcaSettings
import com.google.common.truth.Truth.assertThat
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FakeDataStoreModuleTest {

    @Test
    fun testProvideDataStore_readWrite() = runTest {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val testFile = File(context.cacheDir, "test_datastore.pb")
        if (testFile.exists()) testFile.delete()

        val serializer = FakeJcaSettingsSerializer()
        val dataStore = FakeDataStoreModule.provideDataStore(
            scope = backgroundScope,
            serializer = serializer,
            file = testFile
        )

        val initialData = dataStore.data.first()
        assertThat(initialData).isNotNull()
        assertThat(initialData.darkModeStatus).isEqualTo(DarkMode.DARK_MODE_SYSTEM)

        dataStore.updateData { current ->
            current.toBuilder()
                .setDarkModeStatus(DarkMode.DARK_MODE_LIGHT)
                .build()
        }

        val updatedData = dataStore.data.first()
        assertThat(updatedData.darkModeStatus).isEqualTo(DarkMode.DARK_MODE_LIGHT)
    }

    @Test
    fun testProvideDataStore_corruptionHandler() = runTest {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val testFile = File(context.cacheDir, "corrupted_datastore.pb")
        testFile.writeBytes(byteArrayOf(0x12, 0x34, 0x56, 0x78))

        val serializer = FakeJcaSettingsSerializer()
        val dataStore = FakeDataStoreModule.provideDataStore(
            scope = backgroundScope,
            serializer = serializer,
            file = testFile
        )

        val recoveredData = dataStore.data.first()
        assertThat(recoveredData).isEqualTo(JcaSettings.getDefaultInstance())
    }
}
