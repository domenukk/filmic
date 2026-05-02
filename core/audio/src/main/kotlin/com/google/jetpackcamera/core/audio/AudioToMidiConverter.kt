package com.google.jetpackcamera.core.audio

import uniffi.audio_to_midi.convertAudioToMidi
import uniffi.audio_to_midi.MidiNote

import javax.inject.Inject

open class AudioToMidiConverter @Inject constructor() {
    open fun convert(samples: FloatArray, sampleRate: Int): List<MidiNote> {
        return convertAudioToMidi(samples.toList(), sampleRate.toUInt())
    }
}
