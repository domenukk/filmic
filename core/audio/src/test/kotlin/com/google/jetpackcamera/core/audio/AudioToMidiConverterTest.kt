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
