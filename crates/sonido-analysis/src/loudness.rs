//! ITU-R BS.1770-4 LUFS loudness metering.
//!
//! Implements the full BS.1770-4 measurement chain:
//! 1. K-weighting filter (stage 1: high shelf +4 dB at 1500 Hz;
//!    stage 2: highpass at 38 Hz, both biquad TDF-II)
//! 2. Mean-square integration over 400 ms gated blocks
//! 3. Absolute gate at −70 LUFS and relative gate at −10 dB below ungated loudness
//! 4. Momentary (400 ms), short-term (3 s), and integrated (full program) loudness
//! 5. True peak via 4× oversampled peak detector
//!
//! ## Reference
//!
//! ITU-R BS.1770-4 (2015) — "Algorithms to measure audio programme loudness and
//! true-peak audio level."
//!
//! ## Example
//!
//! ```rust
//! use sonido_analysis::loudness::LufsMeter;
//!
//! let mut meter = LufsMeter::new(48000.0);
//! let left  = vec![0.0f32; 48000];
//! let right = vec![0.0f32; 48000];
//! meter.push_samples(&left, &right);
//! let integrated = meter.integrated();
//! assert!(integrated < -69.0); // silence → near absolute gate floor
//! ```

use std::collections::VecDeque;
use std::f64::consts::PI;

// ═══════════════════════════════════════════════════════════════════════════
//  Biquad TDF-II (f64 for coefficient accuracy)
// ═══════════════════════════════════════════════════════════════════════════

/// Second-order biquad filter in Transposed Direct Form II.
///
/// Uses f64 internally to avoid coefficient quantisation errors at low
/// sample rates. All audio samples are f32 at the public boundary.
#[derive(Debug, Clone)]
struct Biquad64 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    s1: f64,
    s2: f64,
}

impl Biquad64 {
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.s1;
        self.s1 = self.b1 * x - self.a1 * y + self.s2;
        self.s2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    /// High-shelf filter: +`gain_db` above `corner_hz`.
    ///
    /// BS.1770 stage 1: +4 dB shelf at 1500 Hz.
    fn high_shelf(sample_rate: f64, corner_hz: f64, gain_db: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * corner_hz / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / 2.0 * (a + 1.0 / a).sqrt();

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + 2.0 * a.sqrt() * alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - 2.0 * a.sqrt() * alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + 2.0 * a.sqrt() * alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - 2.0 * a.sqrt() * alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            s1: 0.0,
            s2: 0.0,
        }
    }

    /// Second-order highpass (Butterworth Q = 0.5).
    ///
    /// BS.1770 stage 2: highpass at 38 Hz.
    fn highpass(sample_rate: f64, cutoff_hz: f64) -> Self {
        let w0 = 2.0 * PI * cutoff_hz / sample_rate;
        let cos_w0 = w0.cos();
        let q = 0.5_f64;
        let alpha = w0.sin() / (2.0 * q);

        let b0 = (1.0 + cos_w0) / 2.0;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            s1: 0.0,
            s2: 0.0,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  K-weighting filter chain for one channel
// ═══════════════════════════════════════════════════════════════════════════

/// K-weighting filter: stage-1 high shelf → stage-2 highpass.
#[derive(Debug, Clone)]
struct KWeightFilter {
    shelf: Biquad64,
    hp: Biquad64,
}

impl KWeightFilter {
    fn new(sample_rate: f64) -> Self {
        Self {
            shelf: Biquad64::high_shelf(sample_rate, 1500.0, 4.0),
            hp: Biquad64::highpass(sample_rate, 38.0),
        }
    }

    fn process(&mut self, x: f32) -> f64 {
        let y = self.shelf.process(x as f64);
        self.hp.process(y)
    }

    fn reset(&mut self) {
        self.shelf.reset();
        self.hp.reset();
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  True-peak oversampled detector (4× polyphase interpolating FIR)
// ═══════════════════════════════════════════════════════════════════════════

/// Half-width of the 4× Kaiser-windowed sinc interpolation kernel (`2 * TP_HALF = 24` taps/phase).
const TP_HALF: usize = 12;
/// Full tap count per polyphase branch (96-tap prototype across 4 phases).
const TP_TAPS: usize = TP_HALF * 2;

/// Phase +1/4 taps of a 4× Kaiser-windowed (β = 6.0) sinc interpolator,
/// normalised to unity DC gain. Phase +3/4 is the exact reverse of this table.
///
/// Frequency response (48 kHz base / 192 kHz oversampled):
/// - Passband (0–20 kHz) ripple: < ±0.01 dB
/// - Stopband (≥ 28 kHz) attenuation: ≥ 63 dB (BS.1770-4 Annex 2 asks ≥ 50 dB)
#[allow(clippy::excessive_precision)]
const TP_PHASE1: [f32; TP_TAPS] = [
    -0.0007218776,
    0.0017581374,
    -0.0035112612,
    0.0062584830,
    -0.0103527133,
    0.0162766418,
    -0.0247751865,
    0.0371955970,
    -0.0564782177,
    0.0908101198,
    -0.1748245158,
    0.8994688495,
    0.2969842524,
    -0.1213393689,
    0.0707828414,
    -0.0456732318,
    0.0303689755,
    -0.0201405101,
    0.0130480025,
    -0.0081110901,
    0.0047407337,
    -0.0025291872,
    0.0011654843,
    -0.0004009580,
];

/// First half of the symmetric +2/4 (half-sample) phase taps (`h[23 - j] == h[j]`),
/// normalised to unity DC gain.
#[allow(clippy::excessive_precision)]
const TP_PHASE2_HALF: [f32; TP_HALF] = [
    -0.0007745157,
    0.0020386502,
    -0.0042312239,
    0.0077234268,
    -0.0129829320,
    0.0206350431,
    -0.0316121944,
    0.0475307380,
    -0.0717455141,
    0.1129663488,
    -0.2033595118,
    0.6338116848,
];

/// True-peak detector with 4× polyphase FIR interpolation (ITU-R BS.1770-4 Annex 2).
///
/// Evaluates the exact input sample (phase 0) and three bandlimited fractional
/// phases (+1/4, +2/4, +3/4) via a 96-tap (24 taps/phase) Kaiser-windowed sinc
/// polyphase filter so inter-sample peaks between discrete samples are detected
/// accurately across the full 0–20 kHz audio band.
#[derive(Debug, Clone)]
struct TruePeakDetector {
    buf: [f32; TP_TAPS],
    peak: f32,
}

impl TruePeakDetector {
    fn new() -> Self {
        Self {
            buf: [0.0; TP_TAPS],
            peak: 0.0,
        }
    }

    #[inline]
    fn push(&mut self, x: f32) {
        // Phase 0: exact sample peak (zero latency on impulses and trailing edges).
        let mut peak = self.peak.max(x.abs());

        self.buf.copy_within(1.., 0);
        self.buf[TP_TAPS - 1] = x;

        // Evaluate phases +1/4, +2/4, and +3/4 in a single symmetric pass.
        // Because phase +3/4 is the reverse of phase +1/4 and phase +2/4 is
        // symmetric, all three phases fold into TP_HALF (12) iterations.
        let mut y1 = 0.0_f32;
        let mut y2 = 0.0_f32;
        let mut y3 = 0.0_f32;
        for j in 0..TP_HALF {
            let a = self.buf[j];
            let b = self.buf[TP_TAPS - 1 - j];
            let c1 = TP_PHASE1[j];
            let c3 = TP_PHASE1[TP_TAPS - 1 - j];
            y1 += a * c1 + b * c3;
            y3 += b * c1 + a * c3;
            y2 += (a + b) * TP_PHASE2_HALF[j];
        }

        peak = peak.max(y1.abs()).max(y2.abs()).max(y3.abs());
        self.peak = peak;
    }

    fn peak_linear(&self) -> f32 {
        self.peak
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.peak = 0.0;
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  Gated block integrator
// ═══════════════════════════════════════════════════════════════════════════

/// Convert mean-square to LUFS: `LUFS = -0.691 + 10 * log10(mean_square)`.
///
/// Returns `f32::NEG_INFINITY` for silence (mean_square ≤ 0).
fn mean_sq_to_lufs(mean_sq: f64) -> f32 {
    if mean_sq <= 0.0 {
        return f32::NEG_INFINITY;
    }
    (-0.691 + 10.0 * mean_sq.log10()) as f32
}

// ═══════════════════════════════════════════════════════════════════════════
//  LufsMeter
// ═══════════════════════════════════════════════════════════════════════════

/// ITU-R BS.1770-4 LUFS loudness meter.
///
/// Call [`push_samples`](LufsMeter::push_samples) to feed audio, then poll
/// [`momentary`](LufsMeter::momentary), [`short_term`](LufsMeter::short_term),
/// or [`integrated`](LufsMeter::integrated) for results.
///
/// # Block sizes
///
/// - **400 ms** block (100 ms hop, 75% overlap per ITU-R BS.1770-4): used for
///   momentary loudness and integrated gating
/// - **3 s** window (30 × 100 ms sub-blocks): short-term loudness
/// - **Full program**: integrated loudness with absolute + relative gating
///
/// # Invariants
///
/// - Both channels must have the same length in every `push_samples` call.
/// - Supports stereo only (L + R). Mono callers may pass the same slice twice.
#[derive(Debug, Clone)]
pub struct LufsMeter {
    sample_rate: f64,
    /// K-weighting filter for left channel.
    kw_l: KWeightFilter,
    /// K-weighting filter for right channel.
    kw_r: KWeightFilter,
    /// True-peak detectors per channel.
    tp_l: TruePeakDetector,
    tp_r: TruePeakDetector,
    /// Sum of K-weighted `L² + R²` in the current 100 ms sub-block.
    hop_sum: f64,
    /// Number of samples accumulated in the current 100 ms sub-block.
    hop_count: usize,
    /// Sub-block hop size in samples (100 ms = 25% of a 400 ms gating block).
    hop_size: usize,
    /// Rolling window of the most recent 100 ms sub-block mean-square values.
    ///
    /// Up to 30 sub-blocks (3.0 s) for short-term loudness; the last 4
    /// sub-blocks (400 ms) form each momentary and integrated gating block.
    hop_history: VecDeque<f64>,
    /// All 75%-overlapping 400 ms block mean-square values for integrated measurement.
    integrated_blocks: Vec<f64>,
}

/// Number of 100 ms hops in a 400 ms gating / momentary block (75% overlap).
const BLOCK_HOPS: usize = 4;

/// Number of 100 ms hops in a 3.0 s short-term window.
const SHORT_TERM_HOPS: usize = 30;

impl LufsMeter {
    /// Create a new meter for the given sample rate (Hz).
    ///
    /// # Arguments
    ///
    /// - `sample_rate`: Sample rate in Hz. Typical values: 44100, 48000, 96000.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate as f64;
        let hop_size = (sr * 0.1).round().max(1.0) as usize; // 100 ms
        Self {
            sample_rate: sr,
            kw_l: KWeightFilter::new(sr),
            kw_r: KWeightFilter::new(sr),
            tp_l: TruePeakDetector::new(),
            tp_r: TruePeakDetector::new(),
            hop_sum: 0.0,
            hop_count: 0,
            hop_size,
            hop_history: VecDeque::with_capacity(SHORT_TERM_HOPS),
            integrated_blocks: Vec::new(),
        }
    }

    /// Feed stereo audio samples into the meter.
    ///
    /// # Arguments
    ///
    /// - `left`: Left channel samples.
    /// - `right`: Right channel samples. Must have the same length as `left`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `left.len() != right.len()`.
    pub fn push_samples(&mut self, left: &[f32], right: &[f32]) {
        debug_assert_eq!(left.len(), right.len());

        for (&l, &r) in left.iter().zip(right.iter()) {
            // K-weight
            let kl = self.kw_l.process(l);
            let kr = self.kw_r.process(r);
            // True peak
            self.tp_l.push(l);
            self.tp_r.push(r);
            // Accumulate mean-square sum: L² + R² (stereo sum as per BS.1770 eq. 2)
            self.hop_sum += kl * kl + kr * kr;
            self.hop_count += 1;

            if self.hop_count >= self.hop_size {
                self.flush_hop();
            }
        }
    }

    /// Finalise the current 100 ms sub-block and, once 400 ms has elapsed,
    /// record a new 75%-overlapping 400 ms block.
    fn flush_hop(&mut self) {
        if self.hop_count == 0 {
            return;
        }
        let hop_ms = self.hop_sum / self.hop_count as f64;
        self.hop_sum = 0.0;
        self.hop_count = 0;

        if self.hop_history.len() >= SHORT_TERM_HOPS {
            self.hop_history.pop_front();
        }
        self.hop_history.push_back(hop_ms);

        if self.hop_history.len() >= BLOCK_HOPS {
            let block_ms: f64 =
                self.hop_history.iter().rev().take(BLOCK_HOPS).sum::<f64>() / BLOCK_HOPS as f64;
            self.integrated_blocks.push(block_ms);
        }
    }

    /// Momentary loudness (LUFS) — latest 400 ms block (updated every 100 ms).
    ///
    /// Returns `f32::NEG_INFINITY` if no complete 400 ms block has been measured.
    pub fn momentary(&self) -> f32 {
        match self.integrated_blocks.last().copied() {
            Some(ms) => mean_sq_to_lufs(ms),
            None => f32::NEG_INFINITY,
        }
    }

    /// Short-term loudness (LUFS) — last 3 s (up to 30 × 100 ms sub-blocks).
    ///
    /// Returns `f32::NEG_INFINITY` if no complete 400 ms block has been measured.
    pub fn short_term(&self) -> f32 {
        if self.hop_history.len() < BLOCK_HOPS {
            return f32::NEG_INFINITY;
        }
        let mean_sq: f64 = self.hop_history.iter().sum::<f64>() / self.hop_history.len() as f64;
        mean_sq_to_lufs(mean_sq)
    }

    /// Integrated loudness (LUFS) — full program with gating.
    ///
    /// Applies the two-stage BS.1770 gating:
    /// 1. **Absolute gate**: exclude blocks below −70 LUFS.
    /// 2. **Relative gate**: exclude blocks more than 10 dB below the ungated
    ///    mean of all absolutely-gated blocks.
    ///
    /// Returns `f32::NEG_INFINITY` if fewer than 1 block has been measured.
    pub fn integrated(&self) -> f32 {
        if self.integrated_blocks.is_empty() {
            return f32::NEG_INFINITY;
        }

        // Absolute gate: -70 LUFS ↔ mean_sq threshold
        // -70 LUFS = -0.691 + 10*log10(ms) → ms = 10^((-70+0.691)/10)
        let abs_gate_ms: f64 = 10.0_f64.powf((-70.0 + 0.691) / 10.0);

        let abs_gated: Vec<f64> = self
            .integrated_blocks
            .iter()
            .copied()
            .filter(|&ms| ms > abs_gate_ms)
            .collect();

        if abs_gated.is_empty() {
            return f32::NEG_INFINITY;
        }

        // Ungated mean for relative gate threshold
        let ungated_mean: f64 = abs_gated.iter().sum::<f64>() / abs_gated.len() as f64;
        // Relative gate: -10 dB below ungated mean
        let rel_gate_ms = ungated_mean * 10.0_f64.powf(-10.0 / 10.0);

        let rel_gated: Vec<f64> = abs_gated
            .iter()
            .copied()
            .filter(|&ms| ms > rel_gate_ms)
            .collect();

        if rel_gated.is_empty() {
            return mean_sq_to_lufs(ungated_mean);
        }

        let final_mean: f64 = rel_gated.iter().sum::<f64>() / rel_gated.len() as f64;
        mean_sq_to_lufs(final_mean)
    }

    /// True peak level in dBTP — maximum across both channels.
    ///
    /// Returns the highest instantaneous peak detected since creation or
    /// last [`reset`](LufsMeter::reset), in dB relative to full scale.
    pub fn true_peak_dbtp(&self) -> f32 {
        let peak = self.tp_l.peak_linear().max(self.tp_r.peak_linear());
        if peak > 1e-10 {
            20.0 * peak.log10()
        } else {
            -200.0
        }
    }

    /// Reset all measurement state and filter history.
    pub fn reset(&mut self) {
        self.kw_l.reset();
        self.kw_r.reset();
        self.tp_l.reset();
        self.tp_r.reset();
        self.hop_sum = 0.0;
        self.hop_count = 0;
        self.hop_history.clear();
        self.integrated_blocks.clear();
    }

    /// Sample rate this meter was created with, in Hz.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  Tests
// ═══════════════════════════════════════════════════════════════════════════

/// Loudness change an effect makes to `input` (mono, fed to both sides), in
/// dB of integrated LUFS: positive means the effect plays louder.
///
/// The shared measurement behind Sonido's level contract
/// (`sonido_core::level`): the `calibrate` tool and the `level_contract` test
/// both use it, with the reference guitar from [`crate::signals`].
pub fn effect_gain_db(
    effect: &mut dyn sonido_core::Effect,
    input: &[f32],
    sample_rate: f32,
) -> f32 {
    let mut output_l = Vec::with_capacity(input.len());
    let mut output_r = Vec::with_capacity(input.len());
    for chunk in input.chunks(32) {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        effect.process_block_stereo_inplace(&mut l, &mut r);
        output_l.extend_from_slice(&l);
        output_r.extend_from_slice(&r);
    }
    let mut dry = LufsMeter::new(sample_rate);
    dry.push_samples(input, input);
    let mut wet = LufsMeter::new(sample_rate);
    wet.push_samples(&output_l, &output_r);
    wet.integrated() - dry.integrated()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn sine(freq: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * PI * freq * i as f32 / sr).sin())
            .collect()
    }

    #[test]
    fn silence_below_absolute_gate() {
        let mut meter = LufsMeter::new(48000.0);
        let silence = vec![0.0f32; 48000 * 2]; // 2 s
        meter.push_samples(&silence, &silence);
        assert!(
            meter.integrated() < -69.0 || meter.integrated().is_infinite(),
            "silence should be at/below absolute gate floor, got {}",
            meter.integrated()
        );
    }

    #[test]
    fn momentary_not_inf_after_one_block() {
        let sr = 48000.0f32;
        let block = sine(1000.0, sr, (sr * 0.4) as usize + 1);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&block, &block);
        assert!(
            meter.momentary().is_finite(),
            "momentary should be finite after one full block"
        );
    }

    #[test]
    fn short_term_finite_after_block() {
        let sr = 48000.0f32;
        let sig = sine(440.0, sr, (sr * 0.5) as usize);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        assert!(
            meter.short_term().is_finite(),
            "short-term should be finite after >400 ms of audio"
        );
    }

    #[test]
    fn mono_louder_than_silence() {
        let sr = 48000.0f32;
        let sig = sine(1000.0, sr, (sr * 3.0) as usize);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        let lufs = meter.integrated();
        assert!(
            lufs > -70.0,
            "1 kHz sine should be louder than absolute gate, got {}",
            lufs
        );
    }

    #[test]
    fn true_peak_unit_sine() {
        let sr = 48000.0f32;
        let sig = sine(1000.0, sr, (sr * 1.0) as usize);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        let tp = meter.true_peak_dbtp();
        // Unit sine → true peak near 0 dBTP (within ±3 dB allowing for interpolation)
        assert!(
            tp > -3.0 && tp < 3.0,
            "true peak of unit sine should be near 0 dBTP, got {}",
            tp
        );
    }

    #[test]
    fn reset_clears_state() {
        let sr = 48000.0f32;
        let sig = sine(440.0, sr, (sr * 2.0) as usize);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        meter.reset();
        assert!(meter.momentary().is_infinite());
        assert!(meter.integrated().is_infinite());
    }

    #[test]
    fn integrated_uses_overlapping_100ms_hop_blocks() {
        // BS.1770-4 forms a 400 ms gating block every 100 ms (75% overlap).
        // Over 1.0 s at 48 kHz there are 7 complete blocks:
        // [0..0.4], [0.1..0.5], ..., [0.6..1.0].
        let sr = 48000.0f32;
        let sig = sine(1000.0, sr, sr as usize);
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        assert_eq!(meter.integrated_blocks.len(), 7);

        // On pulsed/decaying material, 75%-overlapping blocks catch peaks
        // regardless of 100 ms alignment, whereas end-to-end 400 ms blocks
        // depend strongly on phase relative to the 400 ms boundary.
        // Place a 200 ms burst at t = 0.3 s..0.5 s (straddling the 0.4 s
        // boundary) inside a 2.0 s window vs at t = 0.4 s..0.6 s.
        let make_burst = |start_ms: usize| {
            let n = (sr * 2.0) as usize;
            let start = (sr * start_ms as f32 / 1000.0) as usize;
            let len = (sr * 0.2) as usize;
            let mut buf = vec![0.0f32; n];
            for i in 0..len {
                let env = (1.0 - i as f32 / len as f32).powi(2);
                buf[start + i] = env * (2.0 * PI * 1000.0 * i as f32 / sr).sin() * 0.5;
            }
            buf
        };

        let a = make_burst(300);
        let b = make_burst(400);
        let mut ma = LufsMeter::new(sr);
        let mut mb = LufsMeter::new(sr);
        ma.push_samples(&a, &a);
        mb.push_samples(&b, &b);

        let diff = (ma.integrated() - mb.integrated()).abs();
        assert!(
            diff < 0.05,
            "100 ms shift should not skew integrated LUFS: {} vs {} (diff {:.3} dB)",
            ma.integrated(),
            mb.integrated(),
            diff
        );
    }

    #[test]
    fn steady_1khz_calibration() {
        // Stereo 1 kHz sine with amplitude 10^(-23/20) on both channels
        // (EBU Tech 3341 test 1): integrated loudness is -23.0 LUFS (±0.2 LU).
        let sr = 48000.0f32;
        let amp = 10.0_f32.powf(-23.0 / 20.0);
        let sig: Vec<f32> = sine(1000.0, sr, (sr * 3.0) as usize)
            .into_iter()
            .map(|s| s * amp)
            .collect();
        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        let lufs = meter.integrated();
        assert!(
            (lufs - (-23.0)).abs() < 0.2,
            "expected -23.0 LUFS ±0.2, got {lufs:.3}"
        );
    }

    #[test]
    fn true_peak_detects_intersample_peak() {
        // A full-scale fs/4 (12 kHz at 48 kHz) sine sampled at π/4 + k·π/2
        // only ever hits ±1/√2 (-3.01 dBFS) at the sample instants, while the
        // continuous waveform reaches ±1.0 (0.00 dBTP) halfway between samples.
        // Linear interpolation cannot exceed the sample peak (-3.01 dBFS);
        // a 4× interpolating filter recovers 0.00 dBTP.
        let sr = 48000.0f32;
        let n = 4800;
        let fade = 400;
        let sig: Vec<f32> = (0..n)
            .map(|i| {
                let mut w = 1.0_f32;
                if i < fade {
                    w = 0.5 - 0.5 * (PI * i as f32 / fade as f32).cos();
                } else if i >= n - fade {
                    w = 0.5 - 0.5 * (PI * (n - 1 - i) as f32 / fade as f32).cos();
                }
                w * (2.0 * PI * 12000.0 * i as f32 / sr + PI / 4.0).sin()
            })
            .collect();

        let sample_peak = sig.iter().fold(0.0_f32, |m, &x| m.max(x.abs()));
        let sample_peak_db = 20.0 * sample_peak.log10();
        assert!(
            sample_peak_db < -2.9,
            "sample peak should be ≈ -3.01 dBFS, got {sample_peak_db:.3}"
        );

        let mut meter = LufsMeter::new(sr);
        meter.push_samples(&sig, &sig);
        let tp = meter.true_peak_dbtp();
        assert!(
            tp.abs() < 0.05,
            "4× interpolating true peak of unit fs/4 sine should be ≈ 0.00 dBTP, got {tp:.3}"
        );

        // Scaled by √2 so samples hit ±1.0 (0.0 dBFS): true peak is +3.01 dBTP.
        let hot: Vec<f32> = sig.iter().map(|&x| x * core::f32::consts::SQRT_2).collect();
        meter.reset();
        meter.push_samples(&hot, &hot);
        let tp_hot = meter.true_peak_dbtp();
        assert!(
            (tp_hot - 3.0103).abs() < 0.05,
            "expected ≈ +3.01 dBTP on +3 dB ISP signal, got {tp_hot:.3}"
        );
    }

    #[test]
    fn true_peak_unit_impulse_and_reset() {
        let mut meter = LufsMeter::new(48000.0);
        let mut imp = vec![0.0_f32; 64];
        imp[32] = 1.0;
        meter.push_samples(&imp, &imp);
        let tp = meter.true_peak_dbtp();
        assert!(
            tp.abs() < 0.01,
            "unit impulse true peak should be 0.00 dBTP, got {tp:.4}"
        );

        // After reset, prior history in the FIR buffer must not leak into silence.
        meter.reset();
        let silence = vec![0.0_f32; 64];
        meter.push_samples(&silence, &silence);
        assert!(
            meter.true_peak_dbtp() <= -199.0,
            "reset should clear true-peak FIR state, got {}",
            meter.true_peak_dbtp()
        );
    }
}
