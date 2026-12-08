//! Karplus-Strong physical-modeling plucked string synthesis (`no_std`).
//!
//! Excites a fractional-length delay line with a pick-position comb-filtered
//! noise burst, then loops the string through a 1-pole low-pass damping filter.
//! Tuned for acoustic harp, nylon guitar, koto, and bright clavinet plucks.

use crate::voice::{cents_to_ratio, midi_to_freq};

/// Maximum string delay buffer length in samples (supports down to ~24 Hz @ 48 kHz).
pub const MAX_PLUCK_DELAY: usize = 2048;

/// Ring threshold below which a plucked string sleeps to save CPU.
const SILENT_ENV: f32 = 1e-4;

/// A single polyphonic-ready Karplus-Strong plucked string voice.
///
/// Zero heap allocation (`no_std`); each voice owns its fixed delay line.
#[derive(Debug, Clone)]
pub struct PluckVoice {
    buf: [f32; MAX_PLUCK_DELAY],
    write_pos: usize,
    sample_rate: f32,
    note: u8,
    velocity: u8,
    age: u64,
    base_freq: f32,
    pitch_bend_semitones: f32,
    brightness: f32,
    damping: f32,
    pick_pos: f32,
    lp_state: f32,
    env_est: f32,
    active: bool,
    released: bool,
    rng: u32,
}

impl PluckVoice {
    /// Create a new silent plucked-string voice at `sample_rate`.
    pub fn new(sample_rate: f32, seed: u32) -> Self {
        Self {
            buf: [0.0; MAX_PLUCK_DELAY],
            write_pos: 0,
            sample_rate: sample_rate.max(8000.0),
            note: 0,
            velocity: 0,
            age: 0,
            base_freq: 220.0,
            pitch_bend_semitones: 0.0,
            brightness: 0.65,
            damping: 0.72,
            pick_pos: 0.28,
            lp_state: 0.0,
            env_est: 0.0,
            active: false,
            released: false,
            rng: seed.max(1),
        }
    }

    /// Update sample rate.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
    }

    /// Set pluck brightness (`0.0` mellow nylon .. `1.0` bright steel/koto).
    pub fn set_brightness(&mut self, brightness: f32) {
        self.brightness = brightness.clamp(0.0, 1.0);
    }

    /// Set string sustain/damping (`0.0` short woody mute .. `1.0` long harp ring).
    pub fn set_damping(&mut self, damping: f32) {
        self.damping = damping.clamp(0.0, 1.0);
    }

    /// Set pick position along string (`0.08..=0.5`, controls comb-filter harmonics).
    pub fn set_pick_position(&mut self, pos: f32) {
        self.pick_pos = pos.clamp(0.08, 0.5);
    }

    /// Set pitch bend in semitones.
    pub fn set_pitch_bend(&mut self, semitones: f32) {
        self.pitch_bend_semitones = semitones.clamp(-24.0, 24.0);
    }

    /// MIDI note currently assigned to this voice.
    pub fn note(&self) -> u8 {
        self.note
    }

    /// Voice age counter for voice stealing.
    pub fn age(&self) -> u64 {
        self.age
    }

    /// Set voice age counter.
    pub fn set_age(&mut self, age: u64) {
        self.age = age;
    }

    /// Whether the string is currently ringing.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Reset string to silence.
    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.lp_state = 0.0;
        self.env_est = 0.0;
        self.active = false;
        self.released = false;
    }

    /// Pluck the string at MIDI `note` and `velocity` (`1..=127`).
    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.note = note;
        self.velocity = velocity;
        self.base_freq = midi_to_freq(note);
        self.active = true;
        self.released = false;
        self.lp_state = 0.0;

        let period =
            (self.sample_rate / self.base_freq).clamp(4.0, (MAX_PLUCK_DELAY - 4) as f32) as usize;
        let vel = (f32::from(velocity) / 127.0).clamp(0.05, 1.0);
        let pick_delay =
            ((period as f32 * self.pick_pos) as usize).clamp(1, period.saturating_sub(1).max(1));

        // Fill one string period with DC-removed, brightness-filtered, pick-combed noise.
        self.buf.fill(0.0);
        let alpha = 0.12 + 0.85 * self.brightness;
        let mut filt = 0.0f32;
        let mut raw_burst = [0.0f32; MAX_PLUCK_DELAY];
        let mut sum = 0.0f32;
        for sample in raw_burst.iter_mut().take(period) {
            let n = self.next_noise();
            filt += alpha * (n - filt);
            *sample = filt;
            sum += filt;
        }
        let mean = sum / period as f32;
        for i in 0..period {
            let x = raw_burst[i] - mean;
            let delayed = if i >= pick_delay {
                raw_burst[i - pick_delay] - mean
            } else {
                0.0
            };
            // Comb subtraction mimics plucking at `pick_pos` along the string.
            let excited = (x - 0.55 * delayed) * vel;
            let idx = (self.write_pos + MAX_PLUCK_DELAY - i) % MAX_PLUCK_DELAY;
            self.buf[idx] = excited;
        }
        self.env_est = vel;
    }

    /// Dampen the string faster upon note release (natural palm/finger mute).
    pub fn note_off(&mut self) {
        self.released = true;
    }

    /// Generate the next audio sample.
    #[inline]
    pub fn process(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }

        let freq = if self.pitch_bend_semitones.abs() > 1e-4 {
            self.base_freq * cents_to_ratio(self.pitch_bend_semitones * 100.0)
        } else {
            self.base_freq
        };
        // Subtract ~0.5 sample group delay from the 1-pole loop filter for accurate tuning.
        let delay_samples =
            (self.sample_rate / freq.max(24.0) - 0.5).clamp(3.0, (MAX_PLUCK_DELAY - 3) as f32);

        let r_pos = self.write_pos as f32 - delay_samples + MAX_PLUCK_DELAY as f32;
        let idx0 = (r_pos as usize) % MAX_PLUCK_DELAY;
        let idx1 = (idx0 + 1) % MAX_PLUCK_DELAY;
        let frac = r_pos - libm::floorf(r_pos);
        let delayed = self.buf[idx0] * (1.0 - frac) + self.buf[idx1] * frac;

        // Loop low-pass filter: higher brightness keeps upper harmonics alive longer.
        let lp_mix = 0.18 + 0.72 * self.brightness;
        let filtered = self.lp_state + lp_mix * (delayed - self.lp_state);
        self.lp_state = filtered;

        // Frequency-compensated loop feedback so high notes don't die much faster than low notes.
        let t60 = if self.released {
            0.18 + 0.65 * self.damping
        } else {
            0.55 + 4.8 * self.damping * self.damping
        };
        let cycles_per_t60 = (t60 * freq).max(4.0);
        let feedback = libm::expf(-6.907_755 / cycles_per_t60).clamp(0.85, 0.9992);
        let out = filtered * feedback;

        self.write_pos = (self.write_pos + 1) % MAX_PLUCK_DELAY;
        self.buf[self.write_pos] = out;

        // Track envelope to sleep cleanly once silent.
        let a = libm::fabsf(out);
        self.env_est = if a > self.env_est {
            a
        } else {
            self.env_est * 0.9995
        };
        if self.env_est < SILENT_ENV {
            self.active = false;
            return 0.0;
        }
        out
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pluck_rings_and_decays_cleanly() {
        let mut v = PluckVoice::new(48_000.0, 42);
        v.set_brightness(0.7);
        v.set_damping(0.5);
        v.note_on(69, 110); // A4 = 440 Hz
        assert!(v.is_active());

        let mut early_energy = 0.0f32;
        for _ in 0..4800 {
            let s = v.process();
            assert!(s.is_finite());
            early_energy += s * s;
        }
        assert!(early_energy > 1.0, "pluck should ring strongly");

        v.note_off();
        for _ in 0..96_000 {
            let s = v.process();
            assert!(s.is_finite());
        }
        assert!(!v.is_active(), "pluck should sleep after release decay");
    }

    #[test]
    fn brighter_pluck_has_more_high_frequency_diff_energy() {
        let measure = |brightness: f32| {
            let mut v = PluckVoice::new(48_000.0, 7);
            v.set_brightness(brightness);
            v.set_damping(0.8);
            v.note_on(60, 100);
            let mut prev = 0.0f32;
            let mut diff_e = 0.0f32;
            let mut total_e = 0.0f32;
            for _ in 0..9600 {
                let s = v.process();
                diff_e += (s - prev) * (s - prev);
                total_e += s * s;
                prev = s;
            }
            diff_e / total_e.max(1e-6)
        };
        assert!(measure(0.95) > measure(0.1));
    }
}
