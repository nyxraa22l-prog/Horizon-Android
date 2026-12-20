//! Microphone clean-up before the voice is encoded: a gentle high-pass filter for rumble and
//! hum, then RNNoise (the noise suppressor the Java Simple Voice Chat uses) on each 10 ms.

use crate::opus::FRAME;
use nnnoiseless::DenoiseState;

/// One RNNoise frame: 480 samples at 48 kHz.
const CHUNK: usize = DenoiseState::FRAME_SIZE;

pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    // High-pass filter (one pole, about 90 Hz at 48 kHz).
    prev_in: f32,
    prev_out: f32,
    scratch_in: Vec<f32>,
    scratch_out: Vec<f32>,
    first: bool,
}

impl Default for Denoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl Denoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            prev_in: 0.0,
            prev_out: 0.0,
            scratch_in: vec![0.0; CHUNK],
            scratch_out: vec![0.0; CHUNK],
            first: true,
        }
    }

    /// Cleans `frame` (samples in -1..=1, `FRAME` long) in place.
    pub fn process(&mut self, frame: &mut [f32]) {
        // The filter first: R = 1 - 2*pi*fc/fs.
        const R: f32 = 0.9882;
        for x in frame.iter_mut() {
            let y = *x - self.prev_in + R * self.prev_out;
            self.prev_in = *x;
            self.prev_out = y;
            *x = y;
        }
        if frame.len() != FRAME || FRAME % CHUNK != 0 {
            return;
        }
        for chunk in frame.chunks_exact_mut(CHUNK) {
            for (d, s) in self.scratch_in.iter_mut().zip(chunk.iter()) {
                *d = *s * 32768.0;
            }
            self.state.process_frame(&mut self.scratch_out[..], &self.scratch_in[..]);
            if self.first {
                // The very first output has fade-in artifacts: send silence for it.
                self.first = false;
                chunk.fill(0.0);
                continue;
            }
            for (d, s) in chunk.iter_mut().zip(self.scratch_out.iter()) {
                *d = (*s / 32768.0).clamp(-1.0, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_frame_length_and_range() {
        let mut d = Denoiser::new();
        for _ in 0..5 {
            let mut f: Vec<f32> = (0..FRAME).map(|i| ((i as f32) * 0.05).sin() * 0.3).collect();
            d.process(&mut f);
            assert_eq!(f.len(), FRAME);
            assert!(f.iter().all(|v| v.abs() <= 1.0));
        }
    }
}
