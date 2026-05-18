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
import androidx.datastore.core.DataStore
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.model.FilmPreset
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SettingsRepositoryTest {

    private lateinit var dataStore: DataStore<JcaSettings>
    private lateinit var repository: SettingsRepository

    @Before
    fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        dataStore = DataStoreModule.provideDataStore(context)
        repository = LocalSettingsRepository(dataStore, CaptureMode.STANDARD)
    }

    @Test
    fun testInitialDefaultCameraAppSettings() = runTest {
        val initialSettings = repository.getCurrentDefaultCameraAppSettings()
        assertEquals(CaptureMode.STANDARD, initialSettings.captureMode)
        assertEquals(LensFacing.BACK, initialSettings.cameraLensFacing)
        assertEquals(DarkMode.DARK, initialSettings.darkMode)
        assertEquals(FlashMode.OFF, initialSettings.flashMode)
        assertEquals(AspectRatio.NINE_SIXTEEN, initialSettings.aspectRatio)
        assertEquals(StabilizationMode.AUTO, initialSettings.stabilizationMode)
        assertEquals(StreamConfig.MULTI_STREAM, initialSettings.streamConfig)
        assertEquals(
            LowLightBoostPriority.PRIORITIZE_AE_MODE,
            initialSettings.lowLightBoostPriority
        )
        assertEquals(DynamicRange.SDR, initialSettings.dynamicRange)
        assertEquals(ImageOutputFormat.JPEG, initialSettings.imageFormat)
        assertEquals(VideoQuality.UNSPECIFIED, initialSettings.videoQuality)
        assertTrue(initialSettings.audioEnabled)
        assertFalse(initialSettings.showHistogram)
        assertFalse(initialSettings.showLevel)
        assertFalse(initialSettings.zebraStripesEnabled)
        assertFalse(initialSettings.gridLinesEnabled)
        assertFalse(initialSettings.zslEnabled)
        assertFalse(initialSettings.hiResEnabled)
        assertEquals(1, initialSettings.burstCount)
    }

    @Test
    fun testUpdateSettings() = runTest {
        repository.updateDefaultLensFacing(LensFacing.FRONT)
        repository.updateDarkModeStatus(DarkMode.LIGHT)
        repository.updateFlashModeStatus(FlashMode.ON)
        repository.updateAspectRatio(AspectRatio.THREE_FOUR)
        repository.updateStreamConfig(StreamConfig.SINGLE_STREAM)
        repository.updateStabilizationMode(StabilizationMode.OFF)
        repository.updateAudioEnabled(false)
        repository.updateShowHistogram(true)
        repository.updateZebraStripesEnabled(true)
        repository.updateBurstCount(5)

        val updatedSettings = repository.defaultCameraAppSettings.first()

        assertEquals(LensFacing.FRONT, updatedSettings.cameraLensFacing)
        assertEquals(DarkMode.LIGHT, updatedSettings.darkMode)
        assertEquals(FlashMode.ON, updatedSettings.flashMode)
        assertEquals(AspectRatio.THREE_FOUR, updatedSettings.aspectRatio)
        assertEquals(StreamConfig.SINGLE_STREAM, updatedSettings.streamConfig)
        assertEquals(StabilizationMode.OFF, updatedSettings.stabilizationMode)
        assertFalse(updatedSettings.audioEnabled)
        assertTrue(updatedSettings.showHistogram)
        assertTrue(updatedSettings.zebraStripesEnabled)
        assertEquals(5, updatedSettings.burstCount)
    }

    @Test
    fun testSaveFilmPreset() = runTest {
        val newPreset = FilmPreset(
            name = "Noir",
            contrast = 1.5f,
            saturation = 0.0f
        )
        repository.saveFilmPreset(newPreset)

        val settings = repository.defaultCameraAppSettings.first()
        assertTrue(
            settings.filmPresets.any {
                it.name == "Noir" && it.contrast == 1.5f && it.saturation == 0.0f
            }
        )
    }
}
