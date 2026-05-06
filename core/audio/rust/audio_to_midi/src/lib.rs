use pitch_detection::detector::mcleod::McLeodDetector;
use pitch_detection::detector::PitchDetector;

#[allow(clippy::empty_line_after_doc_comments)]
mod uniffi_generated {
    use crate::{convert_audio_to_midi, MidiNote};
    uniffi::include_scaffolding!("audio_to_midi");
}
pub use uniffi_generated::*;

pub mod fir;

#[derive(Debug, Clone)]
pub struct MidiNote {
    pub note: u8,
    pub timestamp_ms: u64,
    pub velocity: u8,
}

pub fn convert_audio_to_midi(audio_samples: Vec<f32>, sample_rate: u32) -> Vec<MidiNote> {
    let size = 1024;
    let padding = 512;
    let power_threshold = 5.0;
    let clarity_threshold = 0.7;

    // Apply a simple low-pass FIR filter
    let half_kernel = vec![1.0 / 3.0, 1.0 / 3.0];
    let filtered_samples = fir::apply_linear_phase_fir(&audio_samples, &half_kernel);

    let mut detector = McLeodDetector::new(size, padding);
    let mut midi_notes = Vec::new();

    // Convert f32 to f64
    let signal: Vec<f64> = filtered_samples.iter().map(|&x| x as f64).collect();

    // Process in chunks
    for (i, chunk) in signal.chunks(size).enumerate() {
        if chunk.len() < size {
            break; // Skip incomplete last chunk for simplicity
        }
        if let Some(pitch) = detector.get_pitch(
            chunk,
            sample_rate as usize,
            power_threshold,
            clarity_threshold,
        ) {
            let frequency = pitch.frequency;
            let clarity = pitch.clarity;

            if clarity > clarity_threshold {
                // Convert frequency to MIDI note
                // n = 69 + 12 * log2(f / 440)
                let note = (69.0 + 12.0 * (frequency / 440.0).log2()).round() as u8;
                let timestamp_ms = (i * size * 1000 / sample_rate as usize) as u64;
                let velocity = (pitch.clarity * 127.0) as u8; // Use clarity as proxy for velocity for now

                midi_notes.push(MidiNote {
                    note,
                    timestamp_ms,
                    velocity,
                });
            }
        }
    }

    midi_notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convert_sine_wave() {
        let sample_rate = 44100;
        let frequency = 440.0;
        let size = 2048;
        let mut audio_samples = Vec::with_capacity(size);
        for i in 0..size {
            audio_samples.push(
                (2.0 * std::f64::consts::PI * frequency * i as f64 / sample_rate as f64).sin()
                    as f32,
            );
        }

        let result = convert_audio_to_midi(audio_samples, sample_rate);
        assert!(!result.is_empty());
        assert_eq!(result[0].note, 69);
    }
}
