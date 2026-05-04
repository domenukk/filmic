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
package com.google.jetpackcamera.core.audio

import com.google.common.truth.Truth.assertThat
import org.junit.Test

class AudioToMidiConverterTest {
    @Test
    fun testConvert() {
        val converter = AudioToMidiConverter()
        val samples = FloatArray(1024) { 0f } // Silence
        val result = converter.convert(samples, 44100)
        assertThat(result).isNotNull()
    }

    @Test
    fun testConvertSineWave() {
        val converter = AudioToMidiConverter()
        val sampleRate = 44100
        val frequency = 440.0 // A4
        val samples = FloatArray(2048) { i ->
            kotlin.math.sin(2 * kotlin.math.PI * frequency * i / sampleRate).toFloat()
        }
        val result = converter.convert(samples, sampleRate)
        assertThat(result).isNotEmpty()
        // A4 is MIDI note 69
        assertThat(result[0].note.toInt()).isEqualTo(69)
    }
}
