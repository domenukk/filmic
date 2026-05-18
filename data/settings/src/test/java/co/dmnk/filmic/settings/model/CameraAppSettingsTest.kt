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
package co.dmnk.filmic.settings.model

import android.util.Range
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StabilizationMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CameraAppSettingsTest {

    @Test
    fun testDefaultCameraAppSettings() {
        val settings = DEFAULT_CAMERA_APP_SETTINGS
        assertEquals(CaptureMode.STANDARD, settings.captureMode)
        assertEquals(LensFacing.BACK, settings.cameraLensFacing)
        assertEquals(DarkMode.DARK, settings.darkMode)
        assertEquals(FlashMode.OFF, settings.flashMode)
        assertEquals(StabilizationMode.AUTO, settings.stabilizationMode)
        assertEquals(DynamicRange.SDR, settings.dynamicRange)
        assertTrue(settings.audioEnabled)
        assertTrue(settings.dynamicColor)
    }

    @Test
    fun testApplyExternalCaptureMode() {
        val initialSettings = DEFAULT_CAMERA_APP_SETTINGS

        val imageOnlySettings =
            initialSettings.applyExternalCaptureMode(ExternalCaptureMode.ImageCapture)
        assertEquals(CaptureMode.IMAGE_ONLY, imageOnlySettings.captureMode)

        val videoOnlySettings =
            initialSettings.applyExternalCaptureMode(ExternalCaptureMode.VideoCapture)
        assertEquals(CaptureMode.VIDEO_ONLY, videoOnlySettings.captureMode)

        val standardSettings =
            imageOnlySettings.applyExternalCaptureMode(ExternalCaptureMode.Standard)
        // Should not override because Standard maps to null
        assertEquals(CaptureMode.IMAGE_ONLY, standardSettings.captureMode)
    }

    @Test
    fun testForCurrentLens() {
        val backConstraints = CameraConstraints(
            supportedStabilizationModes = setOf(StabilizationMode.OFF),
            supportedFixedFrameRates = setOf(30),
            supportedDynamicRanges = setOf(DynamicRange.SDR),
            supportedImageFormatsMap = emptyMap(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = Range(1f, 5f),
            unsupportedStabilizationFpsMap = emptyMap(),
            supportedTestPatterns = emptySet()
        )
        val systemConstraints = CameraSystemConstraints(
            availableLenses = listOf(LensFacing.BACK),
            concurrentCamerasSupported = false,
            perLensConstraints = mapOf(LensFacing.BACK to backConstraints)
        )

        val settingsBack = CameraAppSettings(cameraLensFacing = LensFacing.BACK)
        assertEquals(backConstraints, systemConstraints.forCurrentLens(settingsBack))

        val settingsFront = CameraAppSettings(cameraLensFacing = LensFacing.FRONT)
        assertNull(systemConstraints.forCurrentLens(settingsFront))
    }
}
