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
package com.google.jetpackcamera.model

import org.junit.Assert.assertNotNull
import org.junit.Test

class MissingModelTests {
    @Test
    fun verifyAspectRatio() {
        assertNotNull(AspectRatio::class.java)
    }

    @Test
    fun verifyCaptureMode() {
        assertNotNull(CaptureMode::class.java)
    }

    @Test
    fun verifyDarkMode() {
        assertNotNull(DarkMode::class.java)
    }

    @Test
    fun verifyDeviceRotation() {
        assertNotNull(DeviceRotation::class.java)
    }

    @Test
    fun verifyExternalCaptureMode() {
        assertNotNull(ExternalCaptureMode::class.java)
    }

    @Test
    fun verifyIlluminant() {
        assertNotNull(Illuminant::class.java)
    }

    @Test
    fun verifyImageOutputFormat() {
        assertNotNull(ImageOutputFormat::class.java)
    }

    @Test
    fun verifyLensFacing() {
        assertNotNull(LensFacing::class.java)
    }

    @Test
    fun verifyLowLightBoostAvailability() {
        assertNotNull(LowLightBoostAvailability::class.java)
    }

    @Test
    fun verifyLowLightBoostPriority() {
        assertNotNull(LowLightBoostPriority::class.java)
    }

    @Test
    fun verifyStabilizationMode() {
        assertNotNull(StabilizationMode::class.java)
    }

    @Test
    fun verifyStreamConfig() {
        assertNotNull(StreamConfig::class.java)
    }

    @Test
    fun verifyVideoQuality() {
        assertNotNull(VideoQuality::class.java)
    }
}
