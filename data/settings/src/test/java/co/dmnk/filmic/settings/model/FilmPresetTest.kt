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

import org.junit.Assert.assertEquals
import org.junit.Test

class FilmPresetTest {

    @Test
    fun testDefaultFilmPreset() {
        val defaultPreset = FilmPreset()
        assertEquals("Default Pro", defaultPreset.name)
        assertEquals(5500.0f, defaultPreset.temperature)
        assertEquals(0.0f, defaultPreset.tint)
        assertEquals(1.0f, defaultPreset.saturation)
        assertEquals(1.0f, defaultPreset.contrast)
        assertEquals("Standard", defaultPreset.filmStock)
        assertEquals("", defaultPreset.description)
    }

    @Test
    fun testCustomFilmPreset() {
        val customPreset = FilmPreset(
            name = "Cinema Vintage",
            temperature = 4800.0f,
            tint = 10.0f,
            shadowLift = 0.2f,
            highlightRolloff = 0.1f,
            saturation = 0.8f,
            contrast = 1.2f,
            clarity = 0.3f,
            grain = 0.4f,
            filmStock = "Cinema Warm",
            description = "Warm cinematic look"
        )
        assertEquals("Cinema Vintage", customPreset.name)
        assertEquals(4800.0f, customPreset.temperature)
        assertEquals(10.0f, customPreset.tint)
        assertEquals(0.2f, customPreset.shadowLift)
        assertEquals(0.8f, customPreset.saturation)
        assertEquals(1.2f, customPreset.contrast)
        assertEquals("Cinema Warm", customPreset.filmStock)
        assertEquals("Warm cinematic look", customPreset.description)
    }
}
