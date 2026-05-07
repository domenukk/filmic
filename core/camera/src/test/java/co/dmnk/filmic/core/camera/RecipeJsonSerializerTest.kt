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
package com.google.jetpackcamera.core.camera

import com.google.jetpackcamera.settings.model.FilmPreset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class RecipeJsonSerializerTest {
    @Test
    fun serializeDeserialize_preservesValues() {
        val preset = FilmPreset(
            name = "Test Preset",
            filmStock = "Test Stock",
            temperature = 5500f,
            tint = 0.5f,
            grain = 1.0f,
            halationAmount = 1.5f,
            shadowLift = 0.0f,
            highlightRolloff = 0.0f,
            clarity = 0.0f,
            vignetteAmount = 0.0f,
            hdrIntensity = 0.0f,
            curvesMidpoint = 0.0f,
            lightLeakIntensity = 0.0f,
            saturation = 1.0f,
            contrast = 1.0f,
            description = ""
        )
        val json = RecipeJsonSerializer.toJson(preset)
        val deserialized = RecipeJsonSerializer.fromJson(json)

        assertNotNull(deserialized)
        assertEquals("Test Stock", deserialized.filmStock)
        assertEquals(5500f, deserialized.temperature)
        assertEquals("Test Preset", deserialized.name)
    }
}
