//! Harmonic Habitat kernel — a reverb whose tail rings on the notes being played.
//!
//! `HarmonicHabitatKernel` is a true-stereo reverb (an 8-line feedback delay
//! network) with up to eight tuned peaks on its tail. A bank of narrow filters
//! a semitone apart listens to the dry input and finds the notes that are
//! sounding, chords included; each of the strongest eight gets a peak, and the
//! tail comes up at exactly those pitches. With Harmonicity or Tracking at
//! zero the bank and the peaks are off and it is a plain reverb.
//!
//! # Finding the notes
//!
//! The dry input is averaged down to about 6 kHz and fed to 53 complex
//! one-pole resonators, C2 to E6, each a little under a semitone wide
//! ([`BAND_Q`]). Every 2.7 ms the bank is read:
//!
//! 1. A band louder than both neighbours, over the gate (−50 dBFS; −72 dBFS
//!    for a note that already has a peak) and within 18 dB of the loudest
//!    band of late, is a partial. Its frequency is placed between the band
//!    and its neighbours: the reciprocal of a one-pole band's power is a
//!    parabola around the partial, so its vertex is the partial. A guitar
//!    tuned flat is followed where it is, not where the bands are.
//! 2. A band that is only ringing down names no note: its power falls about
//!    as fast as the band's own decay, which is what a muted string leaves
//!    behind in the low bands.
//! 3. An overtone that would name a new note (3, 5, 6 or 7 times a lower
//!    partial, with no partial an octave or two below it) is ranked 12 dB
//!    down. An E major chord's tail is not lifted at D#, the third harmonic
//!    of its G#. A partial an octave over another is ranked 6 dB down, so the
//!    peaks go to the chord's notes before their octaves.
//! 4. The eight strongest by rank are the notes. One that already has a peak
//!    ranks 3 dB higher, so two notes of like strength do not trade places.
//!
//! # The peaks
//!
//! Each note takes a peak: a band of the wet signal ([`PEAK_Q`]: 0.7 of a
//! semitone wide) added back onto it, so that the tail is lifted there by
//! `MAX_LIFT_DB × Harmonicity × Tracking`, less for a partial within 12 dB of
//! the gate. A new note has to be seen for 11 ms before it takes a peak, and
//! the lift then rises over about 20 ms. A peak whose note has stopped
//! sounding fades with the Memory time and keeps its pitch, so the tail of a
//! chord goes on ringing at the chord; a note that was there for less than
//! 150 ms has earned only part of that time, so a wrong first guess is gone
//! quickly. A new note takes a free peak, or the faintest one whose note has
//! gone, which is faded out first: a peak jumps to another note only while it
//! lifts nothing. On its own note it follows the pitch, a quarter of the way
//! every 2.7 ms.
//!
//! Peaks left over, when fewer than eight notes sound, go to the Mode's
//! intervals above the lowest note, at half the lift: its fifth and octaves
//! in Open Fifth, the thirds in Major and Minor. They wait until the lowest
//! note has been there 150 ms. What they lift is whatever the tail holds
//! there: an overtone of the note, or a note played before.
//!
//! The peaks make the tail louder, so three quarters of the level they add,
//! in decibels, is taken back from the whole tail: at full lift the notes
//! played come up about 3 dB and the rest of the tail goes down about 7 dB.
//!
//! # Cost
//!
//! The bank runs on one sample in eight (at 48 kHz). A reading is spread over
//! four audio blocks: read the bands, pick the notes, hand out the peaks, set
//! the lifts. One of the delay lines' eight modulation oscillators is
//! computed each sample, in turn, and each line glides to its new delay over
//! the eight samples in between. A peak's coefficients come from two short
//! polynomials and one division, and only when the peak moves.
//!
//! # References
//!
//! - J. C. Brown, "Calculation of a constant Q spectral transform", JASA 89(1),
//!   1991: semitone-spaced analysis bands of constant Q.
//! - J.-M. Jot and A. Chaigne, "Digital delay networks for designing
//!   artificial reverberators", AES 90th Convention, 1991: the feedback delay
//!   network.
//! - R. Bristow-Johnson, "Cookbook formulae for audio EQ biquad filter
//!   coefficients": the band-pass filter (constant 0 dB peak gain).

use libm::{ceilf, cosf, expf, log10f, powf, roundf, sinf, sqrtf};
use sonido_core::fast_math::fast_sin_turns;
use sonido_core::kernel::{DspKernel, KernelParams, SmoothingStyle};
use sonido_core::kernel_params;
use sonido_core::level::Level;
use sonido_core::{
    InterpolatedDelay, Interpolation, OnePole, ParamDescriptor, ParamFlags, ParamId, ParamUnit,
    fast_db_to_linear, flush_denormal,
};

// ── Reverb constants ────────────────────────────────────────────────────────

const FDN_TUNINGS_44K: [usize; 8] = [1291, 1433, 1559, 1693, 1789, 1877, 1993, 2137];
const FDN_MOD_RATES: [f32; 8] = [0.23, 0.31, 0.37, 0.43, 0.53, 0.61, 0.71, 0.83];
const FDN_MOD_DEPTH_MS: f32 = 0.22;
const REFERENCE_RATE: f32 = 44_100.0;
const MAX_PREDELAY_MS: f32 = 100.0;
const HADAMARD_SCALE: f32 = 0.353_553_39;

// ── Note bank constants ─────────────────────────────────────────────────────

/// The lowest analysis band as a MIDI note: C2 (65.4 Hz), a guard under C#2.
const LOWEST_MIDI: i32 = 36;
/// Analysis bands, a semitone apart: C2 to E6 (1319 Hz). The two ends are
/// guards, so notes are found from C#2 to D#6.
const BANDS: usize = 53;
/// The bank runs near this rate, on the input averaged over whole samples.
const ANALYSIS_RATE: f32 = 6_000.0;
/// Quality of each band's resonator. At 25 a band is 0.7 of a semitone wide
/// and 10 dB down at the next semitone, with a time constant of 97 ms at E2
/// and 24 ms at E4.
pub const BAND_Q: f32 = 25.0;
/// Analysis samples between two readings of the bank (2.7 ms).
const LOOK_EVERY: u32 = 16;
/// How much of a new reading goes into a band's power: a 10 ms average, which
/// smooths the beating of two partials in one band.
const POWER_SMOOTH: f32 = 0.25;
/// A partial quieter than this (amplitude: −50 dBFS) is not taken for a new
/// note.
const GATE: f32 = 0.003;
/// A note that has a peak keeps it down to this (amplitude: −72 dBFS) as it
/// dies away ...
const HOLD_GATE: f32 = 0.000_25;
/// ... for this long under [`GATE`] at most, in seconds: hum that sits under
/// a note that has ended does not keep its peak.
const HOLD_S: f32 = 3.0;
/// Full lift is reached this far over the hold gate, in power (12 dB).
const KNEE: f32 = 16.0;
/// A partial this far under the loudest band of late (power: 18 dB) is not
/// followed.
const WINDOW: f32 = 0.015_85;
/// The loudest band of late falls by this much a second (power: 20 dB).
const TOP_FALL_PER_S: f32 = 0.01;
/// What an overtone that would name a new note loses in the ranking (power:
/// 12 dB).
const OVERTONE_PENALTY: f32 = 0.063_1;
/// What a partial an octave or two above another loses in the ranking
/// (power: 6 dB): with more partials than peaks, the notes come before their
/// octaves.
const OCTAVE_PENALTY: f32 = 0.25;
/// What a note that already has a peak gains in the ranking (power: 3 dB).
const HELD_BONUS: f32 = 2.0;
/// Two frequencies closer than this ratio (60 cents) are one note.
const SAME_NOTE: f32 = 1.035_3;
/// How near a ratio has to be to a whole number to count as that harmonic
/// (40 cents).
const RATIO_TOLERANCE: f32 = 0.023_4;
/// Partials considered at one reading, before the eight strongest are taken.
const MAX_PARTIALS: usize = 12;
/// Added to the bank's input so that its bands never decay into denormals.
const ANTI_DENORMAL: f32 = 1.0e-15;

// ── Peak constants ──────────────────────────────────────────────────────────

/// Peaks on the tail: the notes followed at once.
const PEAKS: usize = 8;
/// The lift of a followed note with Harmonicity and Tracking at 100 %.
pub const MAX_LIFT_DB: f32 = 12.0;
/// Quality of a peak: its band is 0.7 of a semitone wide. With 12 dB of lift
/// on a note, the tail a semitone away comes up 4 dB and two semitones away
/// 1.5 dB.
pub const PEAK_Q: f32 = 24.0;
/// Readings a new note has to be seen in before it takes a peak (11 ms).
const PERSIST_LOOKS: u8 = 4;
/// Time constant of a peak's lift coming up, seconds.
const ATTACK_S: f32 = 0.02;
/// Time constant of a peak fading to make room for a new note, seconds.
const STEAL_S: f32 = 0.008;
/// Readings a note has to be found in (150 ms) for its peak to stay the
/// whole Memory time once it stops. One found for less stays in proportion:
/// a wrong guess in the first instants of a strum is gone in a few tens of
/// milliseconds.
const EARN_LOOKS: u16 = 56;
/// A peak moves to a new note only once its lift is under 0.25 dB: this is
/// that lift as the gain on the peak's band.
const FREE_BELOW: f32 = 0.029_2;
/// A fading peak's gain is set to zero under this.
const SNAP_BELOW: f32 = 1.0e-4;
/// A peak follows its note's pitch once it is this far off (5 cents) ...
const GLIDE_BEYOND: f32 = 0.002_9;
/// ... by this share of the way at each reading.
const GLIDE: f32 = 0.25;
/// The tail's level before and after the peaks is averaged over this long,
/// seconds.
const LEVEL_S: f32 = 0.03;
/// What a spare peak on one of the Mode's intervals lifts, against a note's.
const COMPANION_SHARE: f32 = 0.5;
/// A spare peak keeps this ratio (a semitone and a half) from a note.
const COMPANION_CLEARANCE: f32 = 1.09;
/// No peak sits above this frequency (Hz).
const MAX_PEAK_HZ: f32 = 3_000.0;
/// Below this full lift (dB) the peaks are out of the path.
const OFF_BELOW_DB: f32 = 0.01;
const MODE_LABELS: &[&str] = &["Neutral", "Major", "Minor", "Open Fifth"];

#[inline]
fn scale_to_rate(samples: usize, target_rate: f32) -> usize {
    (roundf(samples as f32 * target_rate / REFERENCE_RATE) as usize).max(1)
}

#[inline]
fn damping_to_hz(damping: f32) -> f32 {
    180.0 * powf(100.0, 1.0 - damping)
}

#[inline]
fn butterfly_at(buf: &mut [f32; 8], i: usize, j: usize) {
    let sum = buf[i] + buf[j];
    let diff = buf[i] - buf[j];
    buf[i] = sum;
    buf[j] = diff;
}

#[inline]
fn hadamard8(buf: &mut [f32; 8]) {
    butterfly_at(buf, 0, 1);
    butterfly_at(buf, 2, 3);
    butterfly_at(buf, 4, 5);
    butterfly_at(buf, 6, 7);
    butterfly_at(buf, 0, 2);
    butterfly_at(buf, 1, 3);
    butterfly_at(buf, 4, 6);
    butterfly_at(buf, 5, 7);
    butterfly_at(buf, 0, 4);
    butterfly_at(buf, 1, 5);
    butterfly_at(buf, 2, 6);
    butterfly_at(buf, 3, 7);
    for x in buf.iter_mut() {
        *x *= HADAMARD_SCALE;
    }
}

#[inline]
fn decode_mode(mode: f32) -> usize {
    ((mode + 0.5) as usize).min(3)
}

/// The intervals above the lowest note that spare peaks go to, by Mode.
const MODE_RATIOS: [[f32; 5]; 4] = [
    // Neutral: fundamental-forward over ambiguous harmony.
    [1.5, 2.0, 2.25, 3.0, 4.0],
    // Major: 5/4, 3/2, 2, 5/2, 3.
    [1.25, 1.5, 2.0, 2.5, 3.0],
    // Minor: 6/5, 3/2, 2, 12/5, 3.
    [1.2, 1.5, 2.0, 2.4, 3.0],
    // Open Fifth: a power-chord stack.
    [1.5, 2.0, 3.0, 4.0, 6.0],
];

/// A delay line of `capacity` samples. Kept out of line: the kernel builds
/// ten of them.
#[inline(never)]
fn delay_line(capacity: usize, linear: bool) -> InterpolatedDelay {
    let mut line = InterpolatedDelay::new(capacity);
    if linear {
        line.set_interpolation(Interpolation::Linear);
    }
    line
}

/// Whether two frequencies are one note.
#[inline]
fn same_note(a: f32, b: f32) -> bool {
    a < b * SAME_NOTE && b < a * SAME_NOTE
}

// ═══════════════════════════════════════════════════════════════════════════
//  Parameters
// ═══════════════════════════════════════════════════════════════════════════

/// Parameter values for [`HarmonicHabitatKernel`].
#[derive(Debug, Clone, Copy)]
pub struct HarmonicHabitatParams {
    /// Room size as a percentage (0-100%).
    pub room_size_pct: f32,
    /// Decay amount as a percentage (0-100%).
    pub decay_pct: f32,
    /// High-frequency damping (0-100%).
    pub damping_pct: f32,
    /// Predelay in milliseconds.
    pub predelay_ms: f32,
    /// How far the tail is lifted at the notes being played: with Tracking,
    /// `MAX_LIFT_DB × harmonicity × tracking`. Zero is the plain reverb.
    pub harmonicity_pct: f32,
    /// Scales the lift with Harmonicity. Zero follows nothing.
    pub tracking_pct: f32,
    /// How long a peak stays on a note that has stopped sounding: its lift
    /// fades with a time constant of 35 ms at 0 % to 1.2 s at 100 %.
    pub memory_pct: f32,
    /// The intervals above the lowest note that spare peaks go to:
    /// 0=Neutral, 1=Major, 2=Minor, 3=Open Fifth.
    pub mode: f32,
    /// Stereo width percentage.
    pub width_pct: f32,
    /// Wet/dry mix percentage.
    pub mix_pct: f32,
    /// Output level in decibels.
    pub output_db: f32,
}

impl Default for HarmonicHabitatParams {
    fn default() -> Self {
        Self {
            room_size_pct: 55.0,
            decay_pct: 60.0,
            damping_pct: 45.0,
            predelay_ms: 18.0,
            harmonicity_pct: 45.0,
            tracking_pct: 60.0,
            memory_pct: 65.0,
            mode: 3.0,
            width_pct: 100.0,
            mix_pct: 50.0,
            output_db: 0.0,
        }
    }
}

impl HarmonicHabitatParams {
    /// Create parameters from normalized 0-1 hardware knob readings.
    #[allow(clippy::too_many_arguments)]
    pub fn from_knobs(
        room: f32,
        decay: f32,
        damping: f32,
        predelay: f32,
        harmonicity: f32,
        tracking: f32,
        memory: f32,
        mode: f32,
        width: f32,
        mix: f32,
        output: f32,
    ) -> Self {
        Self::from_normalized(&[
            room,
            decay,
            damping,
            predelay,
            harmonicity,
            tracking,
            memory,
            mode,
            width,
            mix,
            output,
        ])
    }
}

kernel_params! {
    HarmonicHabitatParams, this {
        [0] ParamDescriptor {
                name: "Room Size",
                short_name: "Room",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 55.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3600), "hab_room_size"),
            smoothing: SmoothingStyle::Slow,
            get: this.room_size_pct,
            set: |v| this.room_size_pct = v;

        [1] ParamDescriptor {
                name: "Decay",
                short_name: "Decay",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 60.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3601), "hab_decay"),
            smoothing: SmoothingStyle::Slow,
            get: this.decay_pct,
            set: |v| this.decay_pct = v;

        [2] ParamDescriptor {
                name: "Damping",
                short_name: "Damp",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 45.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3602), "hab_damping"),
            smoothing: SmoothingStyle::Slow,
            get: this.damping_pct,
            set: |v| this.damping_pct = v;

        [3] ParamDescriptor::custom("Pre-Delay", "PreDly", 0.0, 100.0, 18.0)
                .with_unit(ParamUnit::Milliseconds)
                .with_step(1.0)
                .with_id(ParamId(3603), "hab_predelay"),
            smoothing: SmoothingStyle::Interpolated,
            get: this.predelay_ms,
            set: |v| this.predelay_ms = v;

        [4] ParamDescriptor {
                name: "Harmonicity",
                short_name: "Harm",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 45.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3604), "hab_harmonicity"),
            smoothing: SmoothingStyle::Standard,
            get: this.harmonicity_pct,
            set: |v| this.harmonicity_pct = v;

        [5] ParamDescriptor {
                name: "Tracking",
                short_name: "Track",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 60.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3605), "hab_tracking"),
            smoothing: SmoothingStyle::Standard,
            get: this.tracking_pct,
            set: |v| this.tracking_pct = v;

        [6] ParamDescriptor {
                name: "Memory",
                short_name: "Memory",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 65.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3606), "hab_memory"),
            smoothing: SmoothingStyle::Slow,
            get: this.memory_pct,
            set: |v| this.memory_pct = v;

        [7] ParamDescriptor::custom("Mode", "Mode", 0.0, 3.0, 3.0)
                .with_unit(ParamUnit::None)
                .with_step(1.0)
                .with_id(ParamId(3607), "hab_mode")
                .with_flags(ParamFlags::AUTOMATABLE.union(ParamFlags::STEPPED))
                .with_step_labels(MODE_LABELS),
            smoothing: SmoothingStyle::None,
            get: this.mode,
            set: |v| this.mode = v;

        [8] ParamDescriptor {
                name: "Stereo Width",
                short_name: "Width",
                unit: ParamUnit::Percent,
                min: 0.0,
                max: 100.0,
                default: 100.0,
                step: 1.0,
                flags: ParamFlags::AUTOMATABLE,
                ..ParamDescriptor::mix()
            }
            .with_id(ParamId(3608), "hab_width"),
            smoothing: SmoothingStyle::Standard,
            get: this.width_pct,
            set: |v| this.width_pct = v;

        [9] ParamDescriptor::mix().with_id(ParamId(3609), "hab_mix"),
            smoothing: SmoothingStyle::Standard,
            get: this.mix_pct,
            set: |v| this.mix_pct = v;

        [10] sonido_core::gain::output_param_descriptor().with_id(ParamId(3610), "hab_output"),
            smoothing: SmoothingStyle::Fast,
            get: this.output_db,
            set: |v| this.output_db = v;
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  The note bank
// ═══════════════════════════════════════════════════════════════════════════

/// What a sample pushed into the bank set off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tick {
    /// Nothing: the sample only went into the running average.
    Wait,
    /// The bands took one analysis sample: this one of the [`LOOK_EVERY`]
    /// between two readings.
    Step(u32),
}

/// A partial found at one reading of the bank.
#[derive(Debug, Clone, Copy, Default)]
struct Partial {
    hz: f32,
    /// Amplitude squared.
    power: f32,
    /// What the strongest are picked by: the power, less the overtone and
    /// octave penalties, plus the bonus of a note that already has a peak.
    rank: f32,
    overtone: bool,
}

/// Semitone-spaced resonators on the input, and the notes they show.
struct NoteBank {
    /// Each band's pole, real and imaginary part.
    pole_re: [f32; BANDS],
    pole_im: [f32; BANDS],
    /// Turns a band's summed squared magnitude into a partial's power.
    norm: [f32; BANDS],
    hz: [f32; BANDS],
    re: [f32; BANDS],
    im: [f32; BANDS],
    /// Each band's power, averaged over about 10 ms.
    power: [f32; BANDS],
    /// Each band's power at the reading before.
    before: [f32; BANDS],
    /// A band whose power fell under this share of the reading before is
    /// ringing down: half of its own decay rate, in decibels.
    ringing_down: [f32; BANDS],
    /// Input samples summed toward the next analysis sample.
    acc: f32,
    count: u32,
    decimation: u32,
    inv_decimation: f32,
    steps: u32,
    /// The loudest band of late.
    top: f32,
    top_fall: f32,
    /// Analysis samples a second.
    rate: f32,
}

impl NoteBank {
    fn new(sample_rate: f32) -> Self {
        let mut bank = Self {
            pole_re: [0.0; BANDS],
            pole_im: [0.0; BANDS],
            norm: [0.0; BANDS],
            hz: [0.0; BANDS],
            re: [0.0; BANDS],
            im: [0.0; BANDS],
            power: [0.0; BANDS],
            before: [0.0; BANDS],
            ringing_down: [0.0; BANDS],
            acc: 0.0,
            count: 0,
            decimation: 1,
            inv_decimation: 1.0,
            steps: 0,
            top: 0.0,
            top_fall: 1.0,
            rate: sample_rate,
        };
        bank.set_sample_rate(sample_rate);
        bank
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.decimation = (roundf(sample_rate / ANALYSIS_RATE) as u32).max(1);
        self.inv_decimation = 1.0 / self.decimation as f32;
        self.rate = sample_rate / self.decimation as f32;
        self.top_fall = powf(TOP_FALL_PER_S, LOOK_EVERY as f32 / self.rate);
        for i in 0..BANDS {
            let hz = 440.0 * powf(2.0, (LOWEST_MIDI + i as i32 - 69) as f32 / 12.0);
            let omega = core::f32::consts::TAU * hz / self.rate;
            let radius = expf(-core::f32::consts::PI * (hz / BAND_Q) / self.rate);
            self.hz[i] = hz;
            self.pole_re[i] = radius * cosf(omega);
            self.pole_im[i] = radius * sinf(omega);
            // A partial of amplitude a rings its band to a / (2 (1 - radius)).
            let gain = 2.0 * (1.0 - radius);
            self.norm[i] = gain * gain;
            // Left alone, a band's power falls by radius^2 each analysis
            // sample.
            self.ringing_down[i] = powf(radius, LOOK_EVERY as f32);
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.re = [0.0; BANDS];
        self.im = [0.0; BANDS];
        self.power = [0.0; BANDS];
        self.before = [0.0; BANDS];
        self.acc = 0.0;
        self.count = 0;
        self.steps = 0;
        self.top = 0.0;
    }

    /// Feed one input sample.
    #[inline]
    fn push(&mut self, input: f32) -> Tick {
        self.acc += input;
        self.count += 1;
        if self.count < self.decimation {
            return Tick::Wait;
        }
        let x = self.acc * self.inv_decimation + ANTI_DENORMAL;
        self.acc = 0.0;
        self.count = 0;
        for i in 0..BANDS {
            let re = x + self.pole_re[i] * self.re[i] - self.pole_im[i] * self.im[i];
            let im = self.pole_re[i] * self.im[i] + self.pole_im[i] * self.re[i];
            self.re[i] = re;
            self.im[i] = im;
        }
        self.steps += 1;
        if self.steps == LOOK_EVERY {
            self.steps = 0;
        }
        Tick::Step(self.steps)
    }

    /// Read each band's power: the first step of a reading.
    fn refresh(&mut self) {
        let mut top = 0.0f32;
        for i in 0..BANDS {
            let now = self.norm[i] * (self.re[i] * self.re[i] + self.im[i] * self.im[i]);
            self.before[i] = self.power[i];
            let power = self.power[i] + (now - self.power[i]) * POWER_SMOOTH;
            self.power[i] = power;
            top = top.max(power);
        }
        self.top = top.max(self.top * self.top_fall);
    }

    /// What a partial has to be over to count: the hold gate, and the window
    /// under the loudest band of late.
    #[inline]
    fn floor(&self) -> f32 {
        (HOLD_GATE * HOLD_GATE).max(self.top * WINDOW)
    }

    /// The partials in the bands now, in rising pitch, written to `found`;
    /// returns how many.
    fn scan(&self, found: &mut [Partial; MAX_PARTIALS]) -> usize {
        let p = &self.power;
        let floor = self.floor();

        // Bands louder than both neighbours.
        let mut count = 0;
        for i in 1..BANDS - 1 {
            if !(p[i] > floor && p[i] > p[i - 1] && p[i] >= p[i + 1]) {
                continue;
            }
            // A band that falls as fast as it rings is ringing down after
            // its note has stopped. It names no note, and its pitch drifts
            // (lower bands ring longer).
            if p[i] < self.before[i] * self.ringing_down[i] {
                continue;
            }
            if count == MAX_PARTIALS {
                // Full: the weakest so far makes room, or this one is it.
                let mut weakest = 0;
                for k in 1..count {
                    if found[k].power < found[weakest].power {
                        weakest = k;
                    }
                }
                if found[weakest].power >= p[i] {
                    continue;
                }
                found.copy_within(weakest + 1..count, weakest);
                count -= 1;
            }
            // 1/power of a one-pole band is a parabola around the partial:
            // its vertex through this band and its neighbours is the partial.
            let scale = 1.0 / p[i];
            let below = p[i - 1] * scale;
            let above = p[i + 1] * scale;
            let curve = below + above - 2.0 * below * above;
            let offset = if curve > 1.0e-9 {
                (0.5 * (above - below) / curve).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            found[count] = Partial {
                // A semitone is a factor of e^0.0578.
                hz: self.hz[i] * (1.0 + 0.057_8 * offset),
                power: p[i],
                rank: p[i],
                overtone: false,
            };
            count += 1;
        }
        count
    }

    /// The notes among `found`, strongest first, written to `out`; returns
    /// how many. `held` are the pitches that already have a peak.
    fn rank(&self, found: &mut [Partial], held: &[f32], out: &mut [Partial; PEAKS]) -> usize {
        let floor = self.floor();
        let count = found.len();

        // Overtones that would name a new note rank lower. Lowest first, so
        // that the partials below one are already judged.
        let near = |ratio: f32| (ratio - 1.0).abs() < RATIO_TOLERANCE;
        let mut inv_hz = [0.0f32; MAX_PARTIALS];
        for k in 0..count {
            inv_hz[k] = 1.0 / found[k].hz;
            let mut odd = false;
            let mut octave = false;
            for j in 0..k {
                let ratio = found[k].hz * inv_hz[j];
                if near(ratio * (1.0 / 3.0))
                    || near(ratio * 0.2)
                    || near(ratio * (1.0 / 6.0))
                    || near(ratio * (1.0 / 7.0))
                {
                    odd = true;
                }
                if !found[j].overtone && (near(ratio * 0.5) || near(ratio * 0.25)) {
                    octave = true;
                }
            }
            if odd && !octave {
                found[k].overtone = true;
                found[k].rank *= OVERTONE_PENALTY;
                continue;
            }
            if octave {
                found[k].rank *= OCTAVE_PENALTY;
            }
            if held.iter().any(|&h| same_note(found[k].hz, h)) {
                found[k].rank *= HELD_BONUS;
            } else if found[k].power < GATE * GATE {
                // Under the gate only a note that has a peak counts.
                found[k].rank = 0.0;
            }
        }

        // The eight strongest by rank.
        let mut taken = 0;
        while taken < PEAKS {
            let mut best = usize::MAX;
            for k in 0..count {
                if found[k].rank > floor && (best == usize::MAX || found[k].rank > found[best].rank)
                {
                    best = k;
                }
            }
            if best == usize::MAX {
                break;
            }
            out[taken] = found[best];
            taken += 1;
            found[best].rank = 0.0;
        }
        taken
    }
}

// ═══════════════════════════════════════════════════════════════════════════
//  The peaks
// ═══════════════════════════════════════════════════════════════════════════

/// What a peak is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Nothing: it lifts nothing and can go anywhere.
    Free,
    /// On a note that was found in the input.
    Note,
    /// On one of the Mode's intervals above the lowest note.
    Companion,
}

/// One band of the tail, added back onto it.
#[derive(Debug, Clone, Copy)]
struct Peak {
    hz: f32,
    // Band-pass, unity gain at `hz`: y = b0 (x - x[-2]) - a1 y[-1] - a2 y[-2].
    b0: f32,
    a1: f32,
    a2: f32,
    /// The band's last two outputs, left and right.
    past_l: [f32; 2],
    past_r: [f32; 2],
    /// The band is added at this gain: the tail is lifted by `1 + gain`.
    gain: f32,
    /// What `gain` moves by each sample.
    step: f32,
    target: f32,
    /// The share of the way to `target` covered each analysis sample.
    rate: f32,
    /// How far over the gate its note is, 0 to 1.
    strength: f32,
    role: Role,
    /// Its note was found at the last reading.
    live: bool,
    /// Fading fast, to make room for a new note.
    leaving: bool,
    /// Readings in a row its note was under the gate.
    quiet_looks: u16,
    /// Readings its note was found in, since it came here.
    lived: u16,
}

impl Peak {
    const fn new() -> Self {
        Self {
            hz: 0.0,
            b0: 0.0,
            a1: 0.0,
            a2: 0.0,
            past_l: [0.0; 2],
            past_r: [0.0; 2],
            gain: 0.0,
            step: 0.0,
            target: 0.0,
            rate: 0.0,
            strength: 0.0,
            role: Role::Free,
            live: false,
            leaving: false,
            quiet_looks: 0,
            lived: 0,
        }
    }

    /// Put the band at `hz`. `omega_per_hz` is 2π over the sample rate.
    ///
    /// sin and cos come from their series: `omega` stays under 1.3, where
    /// the terms left out are under 3e-5, and the lowest notes need the
    /// accuracy (1 − cos is 6e-5 at E2).
    #[inline(never)]
    fn tune(&mut self, hz: f32, omega_per_hz: f32) {
        self.hz = hz;
        let omega = hz * omega_per_hz;
        let w2 = omega * omega;
        let sin = omega * (1.0 - w2 * (1.0 / 6.0 - w2 * (1.0 / 120.0 - w2 * (1.0 / 5_040.0))));
        let cos = 1.0 - w2 * (0.5 - w2 * (1.0 / 24.0 - w2 * (1.0 / 720.0 - w2 * (1.0 / 40_320.0))));
        let alpha = sin * (0.5 / PEAK_Q);
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = alpha * inv;
        self.a1 = -2.0 * cos * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    /// Move to a new pitch as a peak that lifts nothing yet.
    #[inline(never)]
    fn move_to(&mut self, hz: f32, omega_per_hz: f32, role: Role, strength: f32) {
        self.tune(hz, omega_per_hz);
        self.past_l = [0.0; 2];
        self.past_r = [0.0; 2];
        self.role = role;
        self.strength = strength;
        self.live = role == Role::Note;
        self.leaving = false;
        self.quiet_looks = 0;
        self.lived = 0;
    }

    /// Whether a new note may take it now.
    #[inline]
    fn is_free(&self) -> bool {
        !self.live && self.gain <= FREE_BELOW
    }

    /// The band's share of the tail, to add onto it. `diff_l` and `diff_r`
    /// are the tail less the tail two samples before, which all peaks share.
    #[inline]
    fn process(&mut self, diff_l: f32, diff_r: f32) -> (f32, f32) {
        self.gain += self.step;
        let left = self.b0 * diff_l - self.a1 * self.past_l[0] - self.a2 * self.past_l[1];
        self.past_l[1] = self.past_l[0];
        self.past_l[0] = left;
        let right = self.b0 * diff_r - self.a1 * self.past_r[0] - self.a2 * self.past_r[1];
        self.past_r[1] = self.past_r[0];
        self.past_r[0] = right;
        (left * self.gain, right * self.gain)
    }
}

/// Whether two pitches are far enough apart for a spare peak beside a note.
#[inline]
fn clear_of(a: f32, b: f32) -> bool {
    a > b * COMPANION_CLEARANCE || b > a * COMPANION_CLEARANCE
}

/// Whether a spare peak at `hz` is still on one of `ratios` above `lowest`
/// and clear of the notes.
#[inline(never)]
fn spare_fits(peaks: &[Peak], ratios: &[f32], hz: f32, lowest: f32) -> bool {
    ratios.iter().any(|&r| same_note(hz, lowest * r))
        && peaks
            .iter()
            .all(|p| !(p.role == Role::Note && p.live) || clear_of(p.hz, hz))
}

/// Put a free peak on `hz` as a spare one, unless a note or a spare peak is
/// there already. False when no peak is free.
#[inline(never)]
fn place_spare(peaks: &mut [Peak], hz: f32, omega_per_hz: f32, strength: f32) -> bool {
    let taken = peaks.iter().any(|p| {
        !clear_of(p.hz, hz)
            && ((p.role == Role::Note && p.live) || (p.role == Role::Companion && !p.leaving))
    });
    if taken {
        return true;
    }
    match peaks
        .iter_mut()
        .find(|p| p.is_free() && p.role != Role::Companion)
    {
        Some(peak) => {
            peak.move_to(hz, omega_per_hz, Role::Companion, strength);
            true
        }
        None => false,
    }
}

/// A new note waiting to be seen often enough to take a peak.
#[derive(Debug, Clone, Copy, Default)]
struct Waiting {
    hz: f32,
    strength: f32,
    /// Readings in a row it was found in; zero is an empty place.
    looks: u8,
    seen: bool,
}

/// A peak on the tail, as [`HarmonicHabitatKernel::peaks`] reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HabitatPeak {
    /// Where the peak sits, Hz. Zero for a peak that is not in use.
    pub hz: f32,
    /// How far it lifts the tail there now, dB.
    pub lift_db: f32,
    /// True for a spare peak on one of the Mode's intervals, false for a
    /// peak on a note found in the input.
    pub companion: bool,
}

// ═══════════════════════════════════════════════════════════════════════════
//  Kernel
// ═══════════════════════════════════════════════════════════════════════════

/// Pure DSP kernel of the reverb whose tail rings on the notes being played.
pub struct HarmonicHabitatKernel {
    fdn_delays: [InterpolatedDelay; 8],
    fdn_damping: [OnePole; 8],
    fdn_base_delays: [f32; 8],
    fdn_mod_depth: f32,
    fdn_phases: [f32; 8],
    /// Each oscillator's phase step over eight samples, in turns.
    fdn_phase_incs: [f32; 8],
    /// Each line's delay now, in samples, and what it moves by each sample.
    fdn_mod: [f32; 8],
    fdn_mod_step: [f32; 8],
    /// The line whose oscillator is read at the next sample.
    lfo_turn: usize,
    predelay_l: InterpolatedDelay,
    predelay_r: InterpolatedDelay,
    bank: NoteBank,
    peaks: [Peak; PEAKS],
    /// The number of peaks, always [`PEAKS`]. The steps of a reading count
    /// their loops by this field and not by the constant, so that they stay
    /// loops: unrolled eight-fold, and up to three deep, they took 8 KB of
    /// the pedal's flash for code that runs once in 128 samples.
    peak_count: usize,
    waiting: [Waiting; PEAKS],
    /// The partials of the reading in hand, and the notes among them.
    found: [Partial; MAX_PARTIALS],
    found_count: usize,
    notes: [Partial; PEAKS],
    note_count: usize,
    /// The tail's last two samples, left and right.
    tail_past: [[f32; 2]; 2],
    /// The bank and the peaks are running.
    following: bool,
    /// The gain of a peak at full strength: the lift, less one.
    full_gain: f32,
    cached_lift_db: f32,
    /// Shares of the way a peak's gain covers each analysis sample.
    attack: f32,
    steal: f32,
    release: f32,
    cached_memory: f32,
    /// Readings a note may stay under the gate and keep its peak.
    hold_looks: u16,
    /// The tail's energy before and after the peaks: summed since the last
    /// analysis sample, and averaged.
    sum_in: f32,
    sum_out: f32,
    level_in: f32,
    level_out: f32,
    level_coeff: f32,
    /// The gain that takes back most of the level the peaks add, and what it
    /// moves by each sample.
    makeup: f32,
    makeup_step: f32,
    omega_per_hz: f32,
    max_peak_hz: f32,
    sample_rate: f32,
    cached_room: f32,
    cached_decay: f32,
    cached_damp: f32,
    feedback: f32,
    compensation: f32,
    cached_output_db: f32,
    output_gain: f32,
}

impl HarmonicHabitatKernel {
    /// Create a new Harmonic Habitat kernel at `sample_rate`.
    #[inline(never)]
    pub fn new(sample_rate: f32) -> Self {
        let mod_depth = FDN_MOD_DEPTH_MS * 0.001 * sample_rate;
        let fdn_base_delays: [f32; 8] =
            core::array::from_fn(|i| scale_to_rate(FDN_TUNINGS_44K[i], sample_rate) as f32);
        let fdn_delays: [InterpolatedDelay; 8] = core::array::from_fn(|i| {
            delay_line((fdn_base_delays[i] + mod_depth) as usize + 4, true)
        });
        let damping = OnePole::new(sample_rate, damping_to_hz(0.45));
        let fdn_damping = core::array::from_fn(|_| damping.clone());
        let max_predelay = (ceilf(MAX_PREDELAY_MS * 0.001 * sample_rate) as usize).max(1);

        let mut kernel = Self {
            fdn_delays,
            fdn_damping,
            fdn_base_delays,
            fdn_mod_depth: mod_depth,
            fdn_phases: [0.0; 8],
            fdn_phase_incs: core::array::from_fn(|i| 8.0 * FDN_MOD_RATES[i] / sample_rate),
            fdn_mod: fdn_base_delays,
            fdn_mod_step: [0.0; 8],
            lfo_turn: 0,
            predelay_l: delay_line(max_predelay, false),
            predelay_r: delay_line(max_predelay, false),
            bank: NoteBank::new(sample_rate),
            peaks: [Peak::new(); PEAKS],
            peak_count: PEAKS,
            waiting: [Waiting::default(); PEAKS],
            found: [Partial::default(); MAX_PARTIALS],
            found_count: 0,
            notes: [Partial::default(); PEAKS],
            note_count: 0,
            tail_past: [[0.0; 2]; 2],
            following: false,
            full_gain: 0.0,
            cached_lift_db: -1.0,
            attack: 0.0,
            steal: 0.0,
            release: 0.0,
            cached_memory: -1.0,
            hold_looks: 0,
            sum_in: 0.0,
            sum_out: 0.0,
            level_in: 0.0,
            level_out: 0.0,
            level_coeff: 0.0,
            makeup: 1.0,
            makeup_step: 0.0,
            omega_per_hz: 0.0,
            max_peak_hz: MAX_PEAK_HZ,
            sample_rate,
            cached_room: -1.0,
            cached_decay: -1.0,
            cached_damp: -1.0,
            feedback: 0.0,
            compensation: 1.0,
            cached_output_db: 0.0,
            output_gain: 1.0,
        };
        kernel.set_follow_rates();
        kernel.update_derived(0.55, 0.60, 0.45);
        kernel
    }

    /// The eight peaks on the tail: where each sits and how far it lifts.
    ///
    /// A peak that is not in use reads 0 Hz and 0 dB. For meters and tests:
    /// it takes a logarithm for each peak, so keep it out of the audio path.
    pub fn peaks(&self) -> [HabitatPeak; PEAKS] {
        core::array::from_fn(|i| {
            let peak = &self.peaks[i];
            if peak.role == Role::Free {
                HabitatPeak::default()
            } else {
                HabitatPeak {
                    hz: peak.hz,
                    lift_db: 20.0 * log10f(1.0 + peak.gain.max(0.0)),
                    companion: peak.role == Role::Companion,
                }
            }
        })
    }

    /// What depends on the sample rate in the note follower.
    fn set_follow_rates(&mut self) {
        let rate = self.bank.rate;
        self.attack = 1.0 - expf(-1.0 / (ATTACK_S * rate));
        self.steal = 1.0 - expf(-1.0 / (STEAL_S * rate));
        self.level_coeff = 1.0 - expf(-1.0 / (LEVEL_S * rate));
        self.hold_looks = (HOLD_S * rate / LOOK_EVERY as f32) as u16;
        self.cached_memory = -1.0;
        self.cached_lift_db = -1.0;
        self.omega_per_hz = core::f32::consts::TAU / self.sample_rate;
        self.max_peak_hz = MAX_PEAK_HZ.min(0.2 * self.sample_rate);
    }

    /// Stop the bank and the peaks, as after a reset.
    #[inline(never)]
    fn stop_following(&mut self) {
        self.following = false;
        self.bank.reset();
        self.peaks = [Peak::new(); PEAKS];
        self.waiting = [Waiting::default(); PEAKS];
        self.found_count = 0;
        self.note_count = 0;
        self.tail_past = [[0.0; 2]; 2];
        self.sum_in = 0.0;
        self.sum_out = 0.0;
        self.level_in = 0.0;
        self.level_out = 0.0;
        self.makeup = 1.0;
        self.makeup_step = 0.0;
    }

    #[inline]
    fn update_derived(&mut self, room: f32, decay: f32, damp: f32) {
        if (room - self.cached_room).abs() < 0.001
            && (decay - self.cached_decay).abs() < 0.001
            && (damp - self.cached_damp).abs() < 0.001
        {
            return;
        }

        self.cached_room = room;
        self.cached_decay = decay;
        self.cached_damp = damp;

        let scaled_room = 0.30 + room * 0.66;
        self.feedback = (scaled_room + decay * (0.985 - scaled_room)).clamp(0.0, 0.985);
        self.compensation = sqrtf((1.0 - self.feedback).max(0.012));
        let damping_hz = damping_to_hz(damp);
        for filter in &mut self.fdn_damping {
            filter.set_frequency(damping_hz);
        }
    }

    #[inline]
    fn apply_predelay(line: &mut InterpolatedDelay, input: f32, predelay: f32) -> f32 {
        if predelay > 0.5 {
            line.read_write(input, predelay)
        } else {
            line.write(input);
            input
        }
    }

    #[inline]
    fn process_fdn(&mut self, input: f32) -> (f32, f32) {
        // One line's oscillator is read each sample, in turn; the line then
        // glides to that delay over the eight samples until its next turn.
        let turn = self.lfo_turn;
        self.lfo_turn = (turn + 1) & 7;
        let mut phase = self.fdn_phases[turn] + self.fdn_phase_incs[turn];
        if phase >= 1.0 {
            phase -= 1.0;
        }
        self.fdn_phases[turn] = phase;
        let aim = self.fdn_base_delays[turn] + self.fdn_mod_depth * fast_sin_turns(phase);
        self.fdn_mod_step[turn] = (aim - self.fdn_mod[turn]) * 0.125;

        let mut raw = [0.0f32; 8];
        for i in 0..8 {
            self.fdn_mod[i] += self.fdn_mod_step[i];
            raw[i] = self.fdn_delays[i].read(self.fdn_mod[i]);
        }

        let mut mixed = raw;
        hadamard8(&mut mixed);

        for i in 0..8 {
            let damped = self.fdn_damping[i].process(mixed[i]);
            let injected = input * if i % 2 == 0 { 0.82 } else { -0.82 };
            self.fdn_delays[i].write(flush_denormal(injected + damped * self.feedback));
        }

        let wet_l = (raw[0] + raw[2] + raw[4] + raw[6]) * 0.25 * self.compensation;
        let wet_r = (raw[1] + raw[3] + raw[5] + raw[7]) * 0.25 * self.compensation;
        (wet_l, wet_r)
    }

    /// One step of a reading. A reading takes four, an analysis sample in
    /// four (one 32-sample block at 48 kHz) apart, so that no block carries
    /// more than one: read the bands, pick the notes, hand out the peaks,
    /// set where each lift is heading.
    #[inline]
    fn follow(&mut self, step: u32, params: &HarmonicHabitatParams, lift_db: f32) {
        match step {
            0 => self.read_bands(),
            4 => self.pick_notes(),
            8 => self.hand_out_peaks(),
            12 => {
                let memory = (params.memory_pct * 0.01).clamp(0.0, 1.0);
                self.set_lifts(lift_db, memory, decode_mode(params.mode));
            }
            _ => {}
        }
        self.ramp();
    }

    /// The first step: the bands' powers and the partials in them.
    #[inline(never)]
    fn read_bands(&mut self) {
        self.bank.refresh();
        self.found_count = self.bank.scan(&mut self.found);
    }

    /// The second step: the notes among the partials found.
    #[inline(never)]
    fn pick_notes(&mut self) {
        let mut held = [0.0f32; PEAKS];
        let mut held_count = 0;
        for peak in &self.peaks[..self.peak_count] {
            if peak.role == Role::Note && peak.live && !peak.leaving {
                held[held_count] = peak.hz;
                held_count += 1;
            }
        }
        self.note_count = self.bank.rank(
            &mut self.found[..self.found_count],
            &held[..held_count],
            &mut self.notes,
        );
    }

    /// The third step: each note keeps its peak or takes one.
    #[inline(never)]
    fn hand_out_peaks(&mut self) {
        let omega_per_hz = self.omega_per_hz;
        let hold_looks = self.hold_looks;
        let peaks = &mut self.peaks[..self.peak_count];
        let waiting = &mut self.waiting[..self.peak_count];

        // A note that has a peak keeps it; a new one waits to be seen again.
        // A peak that is fading to make room stays given up, even if its
        // note is found again: or two notes of like strength would take
        // turns at one peak.
        for peak in peaks.iter_mut() {
            peak.live = false;
        }
        for place in waiting.iter_mut() {
            place.seen = false;
        }
        let hold = HOLD_GATE * HOLD_GATE;
        let knee = 1.0 / (hold * (KNEE - 1.0));
        for note in &self.notes[..self.note_count] {
            let strength = ((note.power - hold) * knee).clamp(0.0, 1.0);
            if let Some(peak) = peaks
                .iter_mut()
                .find(|p| p.role != Role::Free && !p.live && same_note(p.hz, note.hz))
            {
                if peak.leaving {
                    continue;
                }
                if note.power >= GATE * GATE {
                    peak.quiet_looks = 0;
                } else if peak.role == Role::Note && peak.quiet_looks < hold_looks {
                    peak.quiet_looks += 1;
                } else {
                    // Under the gate too long, or never a note's peak: let go.
                    continue;
                }
                peak.role = Role::Note;
                peak.live = true;
                peak.lived = peak.lived.saturating_add(1);
                peak.strength = strength;
                let off = note.hz - peak.hz;
                if off.abs() > peak.hz * GLIDE_BEYOND {
                    peak.tune(peak.hz + off * GLIDE, omega_per_hz);
                }
                continue;
            }
            let place = waiting
                .iter()
                .position(|w| w.looks > 0 && same_note(w.hz, note.hz))
                .or_else(|| waiting.iter().position(|w| w.looks == 0));
            if let Some(place) = place {
                let place = &mut waiting[place];
                place.hz = note.hz;
                place.strength = strength;
                place.looks = place.looks.saturating_add(1);
                place.seen = true;
            }
        }

        // A note seen often enough takes a free peak. If there is none, the
        // faintest peak whose note has gone fades out for it, spare peaks
        // first.
        let mut in_need = 0;
        for place in waiting.iter_mut() {
            if !place.seen {
                place.looks = 0;
            }
            if place.looks < PERSIST_LOOKS {
                continue;
            }
            if let Some(peak) = peaks.iter_mut().find(|p| p.is_free()) {
                peak.move_to(place.hz, omega_per_hz, Role::Note, place.strength);
                place.looks = 0;
            } else {
                in_need += 1;
            }
        }
        let mut leaving = peaks.iter().filter(|p| p.leaving).count();
        while leaving < in_need {
            let mut pick: Option<usize> = None;
            for (i, peak) in peaks.iter().enumerate() {
                if peak.live || peak.leaving {
                    continue;
                }
                let better = pick.is_none_or(|best| {
                    let best = &peaks[best];
                    (peak.role == Role::Companion && best.role != Role::Companion)
                        || (peak.role == best.role && peak.gain < best.gain)
                });
                if better {
                    pick = Some(i);
                }
            }
            let Some(pick) = pick else {
                break;
            };
            peaks[pick].leaving = true;
            leaving += 1;
        }
    }

    /// The fourth step: the spare peaks, and where each lift is heading.
    #[inline(never)]
    fn set_lifts(&mut self, lift_db: f32, memory: f32, mode: usize) {
        if lift_db != self.cached_lift_db {
            self.cached_lift_db = lift_db;
            self.full_gain = if lift_db > OFF_BELOW_DB {
                fast_db_to_linear(lift_db) - 1.0
            } else {
                0.0
            };
        }
        if memory != self.cached_memory {
            self.cached_memory = memory;
            let tau = 0.035 + memory * 1.2;
            self.release = 1.0 - expf(-1.0 / (tau * self.bank.rate));
        }
        let (full_gain, omega_per_hz, max_peak_hz) =
            (self.full_gain, self.omega_per_hz, self.max_peak_hz);
        let (attack, steal, release) = (self.attack, self.steal, self.release);
        let peaks = &mut self.peaks[..self.peak_count];

        // Spare peaks sit on the Mode's intervals above the lowest note.
        let mut lowest = f32::MAX;
        let mut lowest_strength = 0.0;
        let mut lowest_lived = 0;
        for peak in peaks.iter() {
            if peak.role == Role::Note && peak.live && peak.hz < lowest {
                lowest = peak.hz;
                lowest_strength = peak.strength;
                lowest_lived = peak.lived;
            }
        }
        let ratios = &MODE_RATIOS[mode];
        for i in 0..peaks.len() {
            if peaks[i].role != Role::Companion {
                continue;
            }
            if lowest < f32::MAX && spare_fits(peaks, ratios, peaks[i].hz, lowest) {
                peaks[i].strength = lowest_strength;
            } else {
                peaks[i].leaving = true;
            }
        }
        // New ones wait until the lowest note has been there a while: the
        // first guess at a low note can be a semitone out.
        if lowest_lived >= EARN_LOOKS && full_gain > 0.0 {
            for &ratio in ratios {
                let hz = lowest * ratio;
                if hz <= max_peak_hz && !place_spare(peaks, hz, omega_per_hz, lowest_strength) {
                    break;
                }
            }
        }

        // Where each peak's lift is heading, and how fast.
        let mut silent = full_gain == 0.0;
        for peak in peaks.iter_mut() {
            (peak.target, peak.rate) = if peak.leaving {
                (0.0, steal)
            } else {
                match peak.role {
                    Role::Note if peak.live => (full_gain * peak.strength, attack),
                    Role::Note => {
                        let earned = (f32::from(peak.lived) / f32::from(EARN_LOOKS))
                            .clamp(1.0 / f32::from(EARN_LOOKS), 1.0);
                        (0.0, (release / earned).min(attack))
                    }
                    Role::Companion => (full_gain * COMPANION_SHARE * peak.strength, attack),
                    Role::Free => (0.0, steal),
                }
            };
            silent &= peak.gain == 0.0;
        }
        if silent {
            self.stop_following();
        }
    }

    /// Step each peak's lift toward where it is heading: every analysis
    /// sample.
    #[inline(never)]
    fn ramp(&mut self) {
        let per_sample = self.bank.inv_decimation;

        // Take back three quarters, in decibels, of the level the peaks add:
        // the harmony changes what the tail is made of more than how loud
        // it is. Three quarters in decibels is the power ratio to the 3/8:
        // the cube of three square roots (one instruction each on the pedal).
        self.level_in += (self.sum_in - self.level_in) * self.level_coeff;
        self.level_out += (self.sum_out - self.level_out) * self.level_coeff;
        self.sum_in = 1.0e-18;
        self.sum_out = 1.0e-18;
        let ratio = (self.level_in + 1.0e-12) / (self.level_out + 1.0e-12);
        let eighth = sqrtf(sqrtf(sqrtf(ratio)));
        let aim = (eighth * eighth * eighth).clamp(0.1, 1.0);
        self.makeup_step = (aim - self.makeup) * per_sample;

        for peak in &mut self.peaks[..self.peak_count] {
            if peak.target == 0.0 && peak.gain < SNAP_BELOW {
                peak.gain = 0.0;
                peak.step = 0.0;
                if !peak.live {
                    peak.role = Role::Free;
                    peak.leaving = false;
                }
            } else {
                peak.step = (peak.target - peak.gain) * peak.rate * per_sample;
            }
        }
    }
}

impl DspKernel for HarmonicHabitatKernel {
    type Params = HarmonicHabitatParams;
    const LEVEL: Level = crate::calibration::HARMONIC_HABITAT;

    fn process_stereo(
        &mut self,
        left: f32,
        right: f32,
        params: &HarmonicHabitatParams,
    ) -> (f32, f32) {
        let room = params.room_size_pct * 0.01;
        let decay = params.decay_pct * 0.01;
        let damp = params.damping_pct * 0.01;
        let predelay_samples = (params.predelay_ms * 0.001 * self.sample_rate)
            .clamp(0.0, MAX_PREDELAY_MS * 0.001 * self.sample_rate);
        let lift_db = MAX_LIFT_DB
            * (params.harmonicity_pct * 0.01).clamp(0.0, 1.0)
            * (params.tracking_pct * 0.01).clamp(0.0, 1.0);
        let width = params.width_pct * 0.01;
        let mix = params.mix_pct * 0.01;
        if params.output_db != self.cached_output_db {
            self.cached_output_db = params.output_db;
            self.output_gain = fast_db_to_linear(params.output_db);
        }

        self.update_derived(room, decay, damp);

        let pre_l = Self::apply_predelay(&mut self.predelay_l, left, predelay_samples);
        let pre_r = Self::apply_predelay(&mut self.predelay_r, right, predelay_samples);
        let mono = (pre_l + pre_r) * 0.5;

        if lift_db > OFF_BELOW_DB {
            self.following = true;
        }
        if self.following
            && let Tick::Step(step) = self.bank.push(mono)
        {
            self.follow(step, params, lift_db);
        }

        let (mut wet_l, mut wet_r) = self.process_fdn(mono);
        if self.following {
            let (mut add_l, mut add_r) = (0.0, 0.0);
            let diff_l = wet_l - self.tail_past[0][1] + ANTI_DENORMAL;
            let diff_r = wet_r - self.tail_past[1][1] + ANTI_DENORMAL;
            self.tail_past = [[wet_l, self.tail_past[0][0]], [wet_r, self.tail_past[1][0]]];
            for peak in &mut self.peaks {
                if peak.role != Role::Free {
                    let (l, r) = peak.process(diff_l, diff_r);
                    add_l += l;
                    add_r += r;
                }
            }
            self.sum_in += wet_l * wet_l + wet_r * wet_r;
            wet_l += add_l;
            wet_r += add_r;
            self.sum_out += wet_l * wet_l + wet_r * wet_r;
            self.makeup += self.makeup_step;
            wet_l *= self.makeup;
            wet_r *= self.makeup;
        }

        let mid = (wet_l + wet_r) * 0.5;
        let side = (wet_l - wet_r) * 0.5;
        let final_l = mid + side * width;
        let final_r = mid - side * width;

        let (out_l, out_r) = Self::blend_stereo(left, right, final_l, final_r, mix);
        (
            sonido_core::math::soft_limit(out_l * self.output_gain, 3.0),
            sonido_core::math::soft_limit(out_r * self.output_gain, 3.0),
        )
    }

    fn reset(&mut self) {
        for delay in &mut self.fdn_delays {
            delay.clear();
        }
        for filter in &mut self.fdn_damping {
            filter.reset();
        }
        self.fdn_phases = [0.0; 8];
        self.fdn_mod = self.fdn_base_delays;
        self.fdn_mod_step = [0.0; 8];
        self.lfo_turn = 0;
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.stop_following();
        self.cached_room = -1.0;
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        // Every delay line's length and every coefficient of the note bank
        // depends on the rate: build the kernel again.
        *self = Self::new(sample_rate);
    }

    fn is_true_stereo(&self) -> bool {
        true
    }

    fn latency_samples(&self) -> usize {
        0
    }

    fn tail_samples(&self) -> usize {
        ((1.0 + self.cached_decay * 5.0) * self.sample_rate) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonido_core::kernel::Adapter;
    use sonido_core::{Effect, ParameterInfo};

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, i: usize, sr: f32) -> f32 {
        libm::sinf(core::f32::consts::TAU * freq * i as f32 / sr)
    }

    /// Full lift, quick memory, fully wet.
    fn full() -> HarmonicHabitatParams {
        HarmonicHabitatParams {
            harmonicity_pct: 100.0,
            tracking_pct: 100.0,
            memory_pct: 0.0,
            mix_pct: 100.0,
            ..Default::default()
        }
    }

    /// Run `seconds` of sines at `freqs` (0.1 each) through `kernel`.
    fn play(
        kernel: &mut HarmonicHabitatKernel,
        params: &HarmonicHabitatParams,
        freqs: &[f32],
        seconds: f32,
    ) {
        for i in 0..(seconds * SR) as usize {
            let x: f32 = freqs.iter().map(|&f| 0.1 * sine(f, i, SR)).sum();
            let _ = kernel.process_stereo(x, x, params);
        }
    }

    /// The lift of the peak within 20 cents of `hz`, if there is one.
    fn lift_at(kernel: &HarmonicHabitatKernel, hz: f32) -> Option<f32> {
        kernel
            .peaks()
            .iter()
            .find(|p| p.hz > 0.0 && (p.hz / hz - 1.0).abs() < 0.011_6 && !p.companion)
            .map(|p| p.lift_db)
    }

    #[test]
    fn silence_in_silence_out() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        let params = HarmonicHabitatParams::default();
        let (l, r) = kernel.process_stereo(0.0, 0.0, &params);
        assert!(l.abs() < 1e-6);
        assert!(r.abs() < 1e-6);
    }

    #[test]
    fn no_nan_or_inf_with_hot_input() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        let params = HarmonicHabitatParams {
            room_size_pct: 90.0,
            decay_pct: 95.0,
            damping_pct: 10.0,
            harmonicity_pct: 100.0,
            tracking_pct: 100.0,
            mix_pct: 100.0,
            ..Default::default()
        };

        for i in 0..12_000 {
            let x = sine(110.0, i, SR) * 1.2;
            let (l, r) = kernel.process_stereo(x, x * 0.7, &params);
            assert!(l.is_finite(), "left non-finite at {i}: {l}");
            assert!(r.is_finite(), "right non-finite at {i}: {r}");
            assert!(l.abs() <= 3.01, "left exceeded limiter at {i}: {l}");
            assert!(r.abs() <= 3.01, "right exceeded limiter at {i}: {r}");
        }
    }

    #[test]
    fn params_descriptor_count() {
        assert_eq!(HarmonicHabitatParams::COUNT, 11);
        for i in 0..HarmonicHabitatParams::COUNT {
            assert!(HarmonicHabitatParams::descriptor(i).is_some());
        }
        assert!(HarmonicHabitatParams::descriptor(HarmonicHabitatParams::COUNT).is_none());
    }

    #[test]
    fn mode_has_labels() {
        let desc = HarmonicHabitatParams::descriptor(7).unwrap();
        assert!(desc.flags.contains(ParamFlags::STEPPED));
        assert_eq!(desc.step_labels, Some(MODE_LABELS));
    }

    #[test]
    fn adapter_wraps_as_effect() {
        let mut adapter = Adapter::new(HarmonicHabitatKernel::new(SR), SR);
        adapter.reset();
        let output = adapter.process(0.3);
        assert!(output.is_finite());
        assert_eq!(adapter.param_count(), HarmonicHabitatParams::COUNT);
    }

    #[test]
    fn a_held_note_gets_a_peak() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        play(&mut kernel, &full(), &[330.0], 0.5);
        let lift = lift_at(&kernel, 330.0).expect("no peak within 20 cents of 330 Hz");
        assert!(
            (lift - MAX_LIFT_DB).abs() < 0.3,
            "lift at 330 Hz: {lift:.1} dB"
        );
        // One sine is one note: nothing else is lifted.
        for peak in kernel.peaks() {
            assert!(
                peak.companion || peak.lift_db < 0.3 || (peak.hz / 330.0 - 1.0).abs() < 0.012,
                "a second note at {:.0} Hz, {:.1} dB",
                peak.hz,
                peak.lift_db
            );
        }
    }

    #[test]
    fn every_note_of_a_chord_gets_a_peak() {
        // A minor, A2 to E4, and no other note.
        let chord = [110.0, 164.81, 220.0, 261.63, 329.63];
        let mut kernel = HarmonicHabitatKernel::new(SR);
        play(&mut kernel, &full(), &chord, 0.6);
        for hz in chord {
            let lift = lift_at(&kernel, hz).unwrap_or(0.0);
            assert!(lift > MAX_LIFT_DB - 1.0, "{hz} Hz lifted {lift:.1} dB");
        }
        // The major third is not in it.
        assert!(lift_at(&kernel, 277.18).is_none());
    }

    #[test]
    fn the_peaks_follow_a_chord_change() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        let params = full();
        // E minor to C major: G3 stays, the others move.
        play(&mut kernel, &params, &[164.81, 196.0, 246.94], 0.5);
        assert!(lift_at(&kernel, 246.94).unwrap_or(0.0) > 10.0);
        play(&mut kernel, &params, &[130.81, 196.0, 261.63], 0.25);
        for hz in [130.81, 196.0, 261.63] {
            let lift = lift_at(&kernel, hz).unwrap_or(0.0);
            assert!(lift > 10.0, "{hz} Hz lifted {lift:.1} dB after the change");
        }
        // With no memory the old chord's B has let go within a quarter second.
        assert!(lift_at(&kernel, 246.94).unwrap_or(0.0) < 0.5);
    }

    #[test]
    fn memory_keeps_a_peak_on_a_note_that_stopped() {
        let hold = |memory_pct: f32| {
            let mut kernel = HarmonicHabitatKernel::new(SR);
            let params = HarmonicHabitatParams {
                memory_pct,
                ..full()
            };
            play(&mut kernel, &params, &[220.0], 0.5);
            play(&mut kernel, &params, &[], 0.5);
            lift_at(&kernel, 220.0).unwrap_or(0.0)
        };
        assert!(hold(0.0) < 0.1, "no memory: {:.2} dB", hold(0.0));
        assert!(hold(100.0) > 6.0, "full memory: {:.2} dB", hold(100.0));
    }

    #[test]
    fn a_guitar_tuned_flat_is_followed_where_it_is() {
        // 40 cents under A3.
        let hz = 220.0 * libm::powf(2.0, -40.0 / 1_200.0);
        let mut kernel = HarmonicHabitatKernel::new(SR);
        play(&mut kernel, &full(), &[hz], 0.5);
        let peak = kernel
            .peaks()
            .into_iter()
            .max_by(|a, b| a.lift_db.total_cmp(&b.lift_db))
            .unwrap();
        let cents = 1_200.0 * libm::log2f(peak.hz / hz);
        assert!(cents.abs() < 6.0, "peak {cents:+.1} cents from the note");
        assert!(peak.lift_db > MAX_LIFT_DB - 0.5);
    }

    #[test]
    fn a_peak_jumps_only_while_it_lifts_nothing() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        let params = HarmonicHabitatParams {
            memory_pct: 100.0,
            ..full()
        };
        let chords: [&[f32]; 4] = [
            &[82.41, 123.47, 164.81, 207.65, 246.94, 329.63],
            &[110.0, 164.81, 220.0, 261.63, 329.63],
            &[146.83, 220.0, 293.66, 369.99],
            &[98.0, 123.47, 146.83, 196.0, 246.94, 392.0],
        ];
        let mut before = kernel.peaks();
        for i in 0..(4.0 * SR) as usize {
            let chord = chords[(i / (SR as usize / 2)) % 4];
            let x: f32 = chord.iter().map(|&f| 0.08 * sine(f, i, SR)).sum();
            let _ = kernel.process_stereo(x, x, &params);
            if i % 8 == 7 {
                let now = kernel.peaks();
                for (was, is) in before.iter().zip(&now) {
                    let moved = was.hz > 0.0 && is.hz > 0.0 && !same_note(was.hz, is.hz);
                    assert!(
                        !moved || was.lift_db <= 0.26,
                        "a peak jumped from {:.0} to {:.0} Hz at {:.2} dB",
                        was.hz,
                        is.hz,
                        was.lift_db
                    );
                }
                before = now;
            }
        }
    }

    /// With Harmonicity or Tracking at zero nothing is followed: the effect
    /// is its plain reverb, whatever the other one is set to.
    #[test]
    fn harmonicity_or_tracking_at_zero_is_the_plain_reverb() {
        let run = |harmonicity_pct: f32, tracking_pct: f32| {
            let mut kernel = HarmonicHabitatKernel::new(SR);
            let params = HarmonicHabitatParams {
                harmonicity_pct,
                tracking_pct,
                mix_pct: 100.0,
                ..Default::default()
            };
            let out = (0..24_000)
                .map(|i| {
                    let x = sine(196.0, i, SR) * 0.3;
                    kernel.process_stereo(x, x, &params).0
                })
                .collect::<Vec<f32>>();
            let followed = kernel.peaks().iter().any(|p| p.hz > 0.0);
            assert_eq!(followed, harmonicity_pct * tracking_pct > 0.0);
            out
        };
        let plain = run(0.0, 0.0);
        assert_eq!(plain, run(0.0, 100.0));
        assert_eq!(plain, run(100.0, 0.0));
        assert_ne!(plain, run(100.0, 100.0));
    }

    /// Turning the lift down to zero lets every peak go, and the bank stops.
    #[test]
    fn turning_the_lift_off_lets_go() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        play(&mut kernel, &full(), &[220.0, 277.18], 0.4);
        assert!(kernel.following);
        let off = HarmonicHabitatParams {
            harmonicity_pct: 0.0,
            ..full()
        };
        play(&mut kernel, &off, &[220.0, 277.18], 0.3);
        assert!(!kernel.following);
        assert!(kernel.peaks().iter().all(|p| p.hz == 0.0));
    }

    /// A spare peak takes the Mode's interval above a lone note, at half the
    /// lift, and keeps clear of the notes that are played.
    #[test]
    fn spare_peaks_sit_on_the_modes_intervals() {
        let companions = |mode: f32, freqs: &[f32]| {
            let mut kernel = HarmonicHabitatKernel::new(SR);
            let params = HarmonicHabitatParams { mode, ..full() };
            play(&mut kernel, &params, freqs, 0.5);
            let mut found: Vec<(f32, f32)> = kernel
                .peaks()
                .iter()
                .filter(|p| p.companion)
                .map(|p| (p.hz / freqs[0], p.lift_db))
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            found
        };
        // Minor: 6/5, 3/2, 2, 12/5 and 3 above A2.
        let minor = companions(2.0, &[110.0]);
        assert_eq!(minor.len(), 5);
        for ((ratio, lift), want) in minor.iter().zip([1.2, 1.5, 2.0, 2.4, 3.0]) {
            assert!((ratio / want - 1.0).abs() < 0.01, "ratio {ratio:.3}");
            // Half of the gain that makes 12 dB is 8 dB.
            assert!((lift - 8.0).abs() < 0.4, "companion lift {lift:.1} dB");
        }
        // A played major third (C#3) keeps the minor third's peak away.
        let over_major = companions(2.0, &[110.0, 138.59]);
        assert!(
            over_major
                .iter()
                .all(|(ratio, _)| (ratio / 1.2 - 1.0).abs() > 0.02)
        );
    }

    #[test]
    fn reset_clears_tail() {
        let mut kernel = HarmonicHabitatKernel::new(SR);
        let params = full();
        play(&mut kernel, &params, &[220.0], 0.3);
        assert!(kernel.peaks().iter().any(|p| p.hz > 0.0));
        kernel.reset();
        assert!(kernel.peaks().iter().all(|p| p.hz == 0.0));

        for i in 0..128 {
            let (l, r) = kernel.process_stereo(0.0, 0.0, &params);
            assert!(l.abs() < 1e-6, "left tail after reset at {i}: {l}");
            assert!(r.abs() < 1e-6, "right tail after reset at {i}: {r}");
        }
    }
}
