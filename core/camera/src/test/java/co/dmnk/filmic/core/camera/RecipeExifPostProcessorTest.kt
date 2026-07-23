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

import android.content.Context
import android.net.Uri
import androidx.exifinterface.media.ExifInterface
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.SettingsRepository
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.DEFAULT_CAMERA_APP_SETTINGS
import co.dmnk.filmic.settings.model.FilmPreset
import java.io.File
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class RecipeExifPostProcessorTest {

    private lateinit var context: Context
    private lateinit var settingsRepository: SettingsRepository
    private lateinit var processor: RecipeExifPostProcessor

    @Before
    fun setup() {
        context = ApplicationProvider.getApplicationContext()
        val testPreset = FilmPreset(
            name = "Test Exif Preset",
            filmStock = "Test Stock",
            temperature = 5500f,
            tint = 0.5f,
            grain = 1.0f
        )
        val settings = DEFAULT_CAMERA_APP_SETTINGS.copy(currentFilmPreset = testPreset)

        settingsRepository = object : SettingsRepository {
            override val defaultCameraAppSettings: Flow<CameraAppSettings> = flowOf(settings)
            override suspend fun getCurrentDefaultCameraAppSettings() = settings
            override suspend fun updateDefaultLensFacing(lensFacing: LensFacing) {}
            override suspend fun updateDarkModeStatus(darkMode: DarkMode) {}
            override suspend fun updateDynamicColorStatus(isDynamicColorEnabled: Boolean) {}
            override suspend fun updateFlashModeStatus(flashMode: FlashMode) {}
            override suspend fun updateAspectRatio(aspectRatio: AspectRatio) {}
            override suspend fun updateStreamConfig(streamConfig: StreamConfig) {}
            override suspend fun updateLowLightBoostPriority(
                lowLightBoostPriority: LowLightBoostPriority
            ) {}
            override suspend fun updateStabilizationMode(stabilizationMode: StabilizationMode) {}
            override suspend fun updateDynamicRange(dynamicRange: DynamicRange) {}
            override suspend fun updateTargetFrameRate(targetFrameRate: Int) {}
            override suspend fun updateImageFormat(imageFormat: ImageOutputFormat) {}
            override suspend fun updateMaxVideoDuration(durationMillis: Long) {}
            override suspend fun updateVideoQuality(videoQuality: VideoQuality) {}
            override suspend fun updateAudioEnabled(isAudioEnabled: Boolean) {}
            override suspend fun updateConcurrentCameraMode(
                concurrentCameraMode: co.dmnk.filmic.model.ConcurrentCameraMode
            ) {}
            override suspend fun updateSelectedCameraEffect(
                selectedCameraEffect: co.dmnk.filmic.model.CameraEffectId
            ) {}
            override suspend fun saveFilmPreset(preset: FilmPreset) {}
            override suspend fun updateShowHistogram(showHistogram: Boolean) {}
            override suspend fun updateShowLevel(showLevel: Boolean) {}
            override suspend fun updateZebraStripesEnabled(zebraStripesEnabled: Boolean) {}
            override suspend fun updatePeakingSensitivity(peakingSensitivity: Float) {}
            override suspend fun updatePeakingColor(peakingColor: Int) {}
            override suspend fun updateGridLinesEnabled(gridLinesEnabled: Boolean) {}
            override suspend fun updateZslEnabled(zslEnabled: Boolean) {}
            override suspend fun updateHiResEnabled(hiResEnabled: Boolean) {}
            override suspend fun updateBurstCount(burstCount: Int) {}
        }
        processor = RecipeExifPostProcessor(context, settingsRepository)
    }

    @Test
    fun postProcessImage_injectsExif() = runTest {
        // Create a fake JPEG file so ExifInterface can parse it
        val testFile = File(context.cacheDir, "test.jpg")

        // Let's create a valid minimal JPEG
        val minimalJpeg = byteArrayOf(
            0xFF.toByte(), 0xD8.toByte(), // SOI
            0xFF.toByte(), 0xE0.toByte(), // APP0
            0x00.toByte(), 0x10.toByte(), // Length
            'J'.code.toByte(), 'F'.code.toByte(), 'I'.code.toByte(), 'F'.code.toByte(),
            0x00.toByte(), // Identifier
            0x01.toByte(), 0x01.toByte(), // Version
            0x00.toByte(), // Units
            0x00.toByte(), 0x01.toByte(), // X density
            0x00.toByte(), 0x01.toByte(), // Y density
            0x00.toByte(), 0x00.toByte(), // Thumbnail
            0xFF.toByte(), 0xD9.toByte() // EOI
        )
        testFile.writeBytes(minimalJpeg)
        val uri = Uri.fromFile(testFile)

        processor.postProcessImage(uri)

        // Verify the injected EXIF
        val exif = ExifInterface(testFile.absolutePath)
        val userComment = exif.getAttribute(ExifInterface.TAG_USER_COMMENT)
        assertNotNull(userComment)

        val deserialized = RecipeJsonSerializer.fromJson(
            requireNotNull(userComment) { "Expected EXIF user comment to be present after post-processing" }
        )
        assertNotNull(deserialized)
        assertEquals("Test Exif Preset", deserialized?.name)
        assertEquals("Test Stock", deserialized?.filmStock)
    }
}
