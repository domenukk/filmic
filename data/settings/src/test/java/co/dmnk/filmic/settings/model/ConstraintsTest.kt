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

import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.TARGET_FPS_15
import co.dmnk.filmic.model.TARGET_FPS_30
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ConstraintsTest {

    @Test
    fun testDefaultCameraSystemConstraints() {
        val defaultConstraints = CameraSystemConstraints()
        assertTrue(defaultConstraints.availableLenses.isEmpty())
        assertFalse(defaultConstraints.concurrentCamerasSupported)
        assertTrue(defaultConstraints.perLensConstraints.isEmpty())
    }

    @Test
    fun testTypicalSystemConstraints() {
        val constraints = TYPICAL_SYSTEM_CONSTRAINTS
        assertEquals(listOf(LensFacing.FRONT, LensFacing.BACK), constraints.availableLenses)
        assertFalse(constraints.concurrentCamerasSupported)

        val frontConstraints = constraints.perLensConstraints[LensFacing.FRONT]
        assertTrue(frontConstraints != null)
        assertEquals(
            setOf(TARGET_FPS_15, TARGET_FPS_30),
            frontConstraints?.supportedFixedFrameRates
        )
        assertEquals(setOf(StabilizationMode.OFF), frontConstraints?.supportedStabilizationModes)
    }

    @Test
    fun testGetSupportedMimeTypes() {
        val mimeTypes = TYPICAL_SYSTEM_CONSTRAINTS.getSupportedMimeTypes()
        assertTrue(mimeTypes.containsKey(LensFacing.FRONT))
        assertTrue(mimeTypes.containsKey(LensFacing.BACK))

        val frontMimeTypes = mimeTypes[LensFacing.FRONT] ?: emptySet()
        assertTrue(frontMimeTypes.contains("image/jpeg"))
        assertTrue(frontMimeTypes.contains("video/mp4"))
    }

    @Test
    fun testForDevice() {
        val fixedFrameRates = TYPICAL_SYSTEM_CONSTRAINTS.forDevice { it.supportedFixedFrameRates }
        assertEquals(setOf(TARGET_FPS_15, TARGET_FPS_30), fixedFrameRates)
    }

    @Test
    fun testUnsupportedFpsSet() {
        val customConstraints = CameraConstraints(
            supportedStabilizationModes = setOf(StabilizationMode.ON),
            supportedFixedFrameRates = setOf(30, 60),
            supportedDynamicRanges = setOf(DynamicRange.SDR),
            supportedImageFormatsMap = emptyMap(),
            supportedVideoQualitiesMap = emptyMap(),
            supportedIlluminants = emptySet(),
            supportedFlashModes = emptySet(),
            supportedZoomRange = null,
            unsupportedStabilizationFpsMap = mapOf(StabilizationMode.ON to setOf(60)),
            supportedTestPatterns = emptySet()
        )

        val unsupportedWithCustom = with(customConstraints) {
            StabilizationMode.ON.unsupportedFpsSet
        }
        assertEquals(setOf(60), unsupportedWithCustom)

        val unsupportedDefault = with(customConstraints) {
            StabilizationMode.OFF.unsupportedFpsSet
        }
        assertTrue(unsupportedDefault.isEmpty())
    }
}
