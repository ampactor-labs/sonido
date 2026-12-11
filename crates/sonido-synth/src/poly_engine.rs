//! Unified polyphonic multi-engine synthesizer (`MultiSynth`) and curated
//! factory patch bank (`FACTORY_PATCHES`), fully `no_std` compatible.
//!
//! Combines five distinct synthesis engines behind one consistent real-time
//! performance interface (`note_on`, `note_off`, `set_timbre`, `set_motion`,
//! `set_attack_ms`, `set_release_ms`, `set_pitch_bend`):
//!
//! - [`EngineKind::Analog`] — PolyBLEP stereo unison subtractive (`PolyphonicSynth`)
//! - [`EngineKind::Fm4Op`] — Polyphonic 4-operator DX7 FM with per-voice mod-index ADSR
//! - [`EngineKind::Modal`] — Polyphonic struck & bowed physical bars/bells (`ModalBank`)
//! - [`EngineKind::Wavetable`] — Polyphonic stereo morphing wavetable + SVF
//! - [`EngineKind::Pluck`] — Polyphonic Karplus-Strong physical string (`PluckVoice`)

use crate::envelope::AdsrEnvelope;
use crate::fm::{Fm4Algorithm, Fm4Op};
use crate::modal::{Mallet, ModalBank, Mode, presets as modal_presets};
use crate::oscillator::OscillatorWaveform;
use crate::pluck::PluckVoice;
use crate::synth::PolyphonicSynth;
use crate::voice::{VoiceAllocationMode, cents_to_ratio, midi_to_freq};
use crate::wavetable::Wavetable;
use sonido_core::{Effect, LfoWaveform, StateVariableFilter, SvfOutput};

/// Synthesis engine family selected by a [`SynthPatch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// Dual-oscillator PolyBLEP subtractive with stereo unison.
    Analog,
    /// 4-operator DX7-style FM with dynamic modulation-index envelope.
    Fm4Op,
    /// Physical-modeling struck and bowed modal resonators.
    Modal,
    /// Stereo detuned morphing mip-mapped wavetable + SVF.
    Wavetable,
    /// Karplus-Strong plucked physical string.
    Pluck,
}

impl EngineKind {
    /// Short display label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Analog => "ANALOG",
            Self::Fm4Op => "FM-4OP",
            Self::Modal => "MODAL",
            Self::Wavetable => "WAVETABLE",
            Self::Pluck => "PLUCK",
        }
    }
}

/// Modal instrument model for [`EngineKind::Modal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalModel {
    /// Warm undercut vibraphone bars.
    Vibraphone,
    /// Bright glockenspiel / singing crystal bowl modes.
    CrystalBowl,
    /// Woody kalimba cantilever tines.
    Kalimba,
    /// Undercut rosewood marimba bars.
    Marimba,
}

/// Wavetable bank selected for [`EngineKind::Wavetable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavetableBank {
    /// Four-vowel formant choir (`A-E-I-O`).
    Vocal,
    /// Continuous pulse-width sweep (`10%..75%`).
    Pwm,
    /// Shimmering sine-to-metallic glass harmonics.
    Glass,
    /// Drawbar organ mixture.
    Organ,
}

/// Engine-specific voicing configuration embedded inside a [`SynthPatch`].
#[derive(Debug, Clone, Copy)]
pub enum PatchConfig {
    /// Subtractive PolyBLEP parameters.
    Analog {
        /// Oscillator 1 waveform.
        osc1: OscillatorWaveform,
        /// Oscillator 2 waveform.
        osc2: OscillatorWaveform,
        /// Osc 2 detune in cents.
        osc2_detune: f32,
        /// Osc 1/2 mix (`0.0..=1.0`).
        osc_mix: f32,
        /// Unison voice count (`1..=4`).
        unison: usize,
        /// Unison detune spread in cents.
        unison_spread: f32,
        /// Filter envelope amount in Hz.
        filter_env_hz: f32,
        /// Filter decay in ms.
        filter_decay_ms: f32,
        /// Filter output type.
        filter_type: SvfOutput,
    },
    /// 4-op FM parameters.
    Fm4Op {
        /// DX7 operator routing topology.
        algorithm: Fm4Algorithm,
        /// Frequency ratios for operators `[A, B, C, D]`.
        ratios: [f32; 4],
        /// Base modulation indices for operators `[A, B, C, D]`.
        indices: [f32; 4],
        /// Modulator envelope decay time in ms.
        mod_decay_ms: f32,
        /// Modulator envelope sustain (`0.0..=1.0`).
        mod_sustain: f32,
    },
    /// Modal resonator parameters.
    Modal {
        /// Resonator mode table.
        model: ModalModel,
        /// Whether Stick Y (`motion`) crossfades into continuous bowing.
        bowable: bool,
    },
    /// Morphing wavetable parameters.
    Wavetable {
        /// Factory wavetable bank.
        bank: WavetableBank,
        /// Stereo pair detune in cents.
        detune_cents: f32,
    },
    /// Karplus-Strong pluck parameters.
    Pluck {
        /// Pick position along the string (`0.08..=0.5`).
        pick_pos: f32,
    },
}

/// Complete, level-calibrated factory or user synth patch descriptor.
#[derive(Debug, Clone, Copy)]
pub struct SynthPatch {
    /// Short uppercase patch name.
    pub name: &'static str,
    /// Synthesis engine used by this patch.
    pub engine: EngineKind,
    /// Default Left-Stick X (`0.0..=1.0`: brightness/cutoff/morph/FM index).
    pub timbre: f32,
    /// Default Left-Stick Y (`0.0..=1.0`: resonance/detune/bow/ring/decay).
    pub motion: f32,
    /// Amplitude attack time in ms.
    pub attack_ms: f32,
    /// Amplitude decay time in ms.
    pub decay_ms: f32,
    /// Amplitude sustain level (`0.0..=1.0`).
    pub sustain: f32,
    /// Amplitude release time in ms.
    pub release_ms: f32,
    /// Level-matching output trim (calibrated to feed Sonido FX rigs cleanly).
    pub gain: f32,
    /// Engine-specific voicing details.
    pub config: PatchConfig,
}

/// Twelve hand-voiced factory patches spanning all five synthesis engines.
pub const FACTORY_PATCHES: &[SynthPatch] = &[
    SynthPatch {
        name: "JUNO WARM",
        engine: EngineKind::Analog,
        timbre: 0.56,
        motion: 0.28,
        attack_ms: 28.0,
        decay_ms: 420.0,
        sustain: 0.78,
        release_ms: 520.0,
        gain: 0.36,
        config: PatchConfig::Analog {
            osc1: OscillatorWaveform::Saw,
            osc2: OscillatorWaveform::Triangle,
            osc2_detune: 8.0,
            osc_mix: 0.42,
            unison: 2,
            unison_spread: 11.0,
            filter_env_hz: 1800.0,
            filter_decay_ms: 380.0,
            filter_type: SvfOutput::Lowpass,
        },
    },
    SynthPatch {
        name: "ACID SQUELCH",
        engine: EngineKind::Analog,
        timbre: 0.34,
        motion: 0.62,
        attack_ms: 2.0,
        decay_ms: 220.0,
        sustain: 0.35,
        release_ms: 140.0,
        gain: 0.38,
        config: PatchConfig::Analog {
            osc1: OscillatorWaveform::Saw,
            osc2: OscillatorWaveform::Pulse(0.28),
            osc2_detune: -1200.0,
            osc_mix: 0.25,
            unison: 1,
            unison_spread: 0.0,
            filter_env_hz: 4200.0,
            filter_decay_ms: 190.0,
            filter_type: SvfOutput::Lowpass,
        },
    },
    SynthPatch {
        name: "SUPERSAW",
        engine: EngineKind::Analog,
        timbre: 0.72,
        motion: 0.45,
        attack_ms: 14.0,
        decay_ms: 500.0,
        sustain: 0.85,
        release_ms: 450.0,
        gain: 0.34,
        config: PatchConfig::Analog {
            osc1: OscillatorWaveform::Saw,
            osc2: OscillatorWaveform::Saw,
            osc2_detune: 12.0,
            osc_mix: 0.50,
            unison: 4,
            unison_spread: 22.0,
            filter_env_hz: 2400.0,
            filter_decay_ms: 450.0,
            filter_type: SvfOutput::Lowpass,
        },
    },
    SynthPatch {
        name: "SUB VELVET",
        engine: EngineKind::Analog,
        timbre: 0.38,
        motion: 0.18,
        attack_ms: 8.0,
        decay_ms: 320.0,
        sustain: 0.82,
        release_ms: 280.0,
        gain: 0.42,
        config: PatchConfig::Analog {
            osc1: OscillatorWaveform::Triangle,
            osc2: OscillatorWaveform::Sine,
            osc2_detune: -1200.0,
            osc_mix: 0.48,
            unison: 1,
            unison_spread: 0.0,
            filter_env_hz: 650.0,
            filter_decay_ms: 260.0,
            filter_type: SvfOutput::Lowpass,
        },
    },
    SynthPatch {
        name: "DX GLASS EP",
        engine: EngineKind::Fm4Op,
        timbre: 0.52,
        motion: 0.30,
        attack_ms: 3.0,
        decay_ms: 950.0,
        sustain: 0.22,
        release_ms: 420.0,
        gain: 0.36,
        config: PatchConfig::Fm4Op {
            algorithm: Fm4Algorithm::Parallel2,
            ratios: [1.0, 1.0, 14.0, 2.0],
            indices: [1.0, 2.2, 0.95, 1.6],
            mod_decay_ms: 340.0,
            mod_sustain: 0.12,
        },
    },
    SynthPatch {
        name: "IRON BELL",
        engine: EngineKind::Fm4Op,
        timbre: 0.65,
        motion: 0.48,
        attack_ms: 1.5,
        decay_ms: 1600.0,
        sustain: 0.08,
        release_ms: 900.0,
        gain: 0.34,
        config: PatchConfig::Fm4Op {
            algorithm: Fm4Algorithm::DoubleStack,
            ratios: [1.0, 3.5, 2.0, 1.414],
            indices: [1.0, 3.2, 1.8, 2.4],
            mod_decay_ms: 780.0,
            mod_sustain: 0.10,
        },
    },
    SynthPatch {
        name: "FM PLUCK BASS",
        engine: EngineKind::Fm4Op,
        timbre: 0.58,
        motion: 0.25,
        attack_ms: 1.5,
        decay_ms: 320.0,
        sustain: 0.28,
        release_ms: 160.0,
        gain: 0.40,
        config: PatchConfig::Fm4Op {
            algorithm: Fm4Algorithm::Serial,
            ratios: [0.5, 1.0, 2.0, 3.0],
            indices: [1.0, 3.8, 1.4, 0.7],
            mod_decay_ms: 130.0,
            mod_sustain: 0.06,
        },
    },
    SynthPatch {
        name: "VIBRAPHONE",
        engine: EngineKind::Modal,
        timbre: 0.48,
        motion: 0.55,
        attack_ms: 2.0,
        decay_ms: 1000.0,
        sustain: 0.5,
        release_ms: 600.0,
        gain: 0.48,
        config: PatchConfig::Modal {
            model: ModalModel::Vibraphone,
            bowable: false,
        },
    },
    SynthPatch {
        name: "CRYSTAL BOWL",
        engine: EngineKind::Modal,
        timbre: 0.55,
        motion: 0.42,
        attack_ms: 12.0,
        decay_ms: 1800.0,
        sustain: 0.75,
        release_ms: 900.0,
        gain: 0.42,
        config: PatchConfig::Modal {
            model: ModalModel::CrystalBowl,
            bowable: true,
        },
    },
    SynthPatch {
        name: "KALIMBA",
        engine: EngineKind::Modal,
        timbre: 0.62,
        motion: 0.45,
        attack_ms: 1.0,
        decay_ms: 700.0,
        sustain: 0.3,
        release_ms: 380.0,
        gain: 0.52,
        config: PatchConfig::Modal {
            model: ModalModel::Kalimba,
            bowable: false,
        },
    },
    SynthPatch {
        name: "VOCAL MORPH",
        engine: EngineKind::Wavetable,
        timbre: 0.35,
        motion: 0.62,
        attack_ms: 85.0,
        decay_ms: 500.0,
        sustain: 0.85,
        release_ms: 650.0,
        gain: 0.38,
        config: PatchConfig::Wavetable {
            bank: WavetableBank::Vocal,
            detune_cents: 9.0,
        },
    },
    SynthPatch {
        name: "SILK HARP",
        engine: EngineKind::Pluck,
        timbre: 0.68,
        motion: 0.74,
        attack_ms: 1.0,
        decay_ms: 800.0,
        sustain: 0.5,
        release_ms: 320.0,
        gain: 0.55,
        config: PatchConfig::Pluck { pick_pos: 0.24 },
    },
];

// ---------------------------------------------------------------------------
// Polyphonic FM-4Op voice
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct FmVoice {
    fm: Fm4Op,
    amp_env: AdsrEnvelope,
    mod_env: AdsrEnvelope,
    note: u8,
    velocity: u8,
    age: u64,
    active: bool,
    base_freq: f32,
    base_indices: [f32; 4],
    base_ratios: [f32; 4],
    last_pitch_bend: f32,
    ctrl_counter: u8,
}

impl FmVoice {
    fn new(sr: f32) -> Self {
        Self {
            fm: Fm4Op::new(sr),
            amp_env: AdsrEnvelope::new(sr),
            mod_env: AdsrEnvelope::new(sr),
            note: 0,
            velocity: 0,
            age: 0,
            active: false,
            base_freq: 220.0,
            base_indices: [1.0, 2.0, 1.5, 1.0],
            base_ratios: [1.0, 1.0, 2.0, 3.0],
            last_pitch_bend: 0.0,
            ctrl_counter: 0,
        }
    }

    fn set_sample_rate(&mut self, sr: f32) {
        self.fm.set_sample_rate(sr);
        self.amp_env.set_sample_rate(sr);
        self.mod_env.set_sample_rate(sr);
    }

    fn configure(
        &mut self,
        patch: &SynthPatch,
        algo: Fm4Algorithm,
        ratios: [f32; 4],
        indices: [f32; 4],
        mod_dec: f32,
        mod_sus: f32,
    ) {
        self.fm.set_algorithm(algo);
        self.base_ratios = ratios;
        self.base_indices = indices;
        for i in 0..4 {
            self.fm.ops[i].set_ratio(ratios[i]);
            self.fm.ops[i].set_mod_index(indices[i]);
        }
        self.amp_env.set_attack_ms(patch.attack_ms);
        self.amp_env.set_decay_ms(patch.decay_ms);
        self.amp_env.set_sustain(patch.sustain);
        self.amp_env.set_release_ms(patch.release_ms);
        self.mod_env.set_attack_ms(1.5);
        self.mod_env.set_decay_ms(mod_dec);
        self.mod_env.set_sustain(mod_sus);
        self.mod_env.set_release_ms(patch.release_ms.min(400.0));
    }

    fn note_on(&mut self, note: u8, velocity: u8) {
        self.note = note;
        self.velocity = velocity;
        self.base_freq = midi_to_freq(note);
        self.fm.reset();
        self.fm.set_base_frequency(self.base_freq);
        self.last_pitch_bend = 0.0;
        self.ctrl_counter = 0;
        self.amp_env.gate_on();
        self.mod_env.gate_on();
        self.active = true;
    }

    fn note_off(&mut self) {
        self.amp_env.gate_off();
        self.mod_env.gate_off();
    }

    fn reset(&mut self) {
        self.fm.reset();
        self.amp_env.reset();
        self.mod_env.reset();
        self.active = false;
    }

    #[inline]
    fn process(&mut self, timbre: f32, motion: f32, pitch_bend: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        let amp = self.amp_env.advance();
        if !self.amp_env.is_active() {
            self.active = false;
            return 0.0;
        }
        let mod_e = self.mod_env.advance();
        if self.ctrl_counter.is_multiple_of(16) {
            if (pitch_bend - self.last_pitch_bend).abs() > 1e-4 {
                let freq = if pitch_bend.abs() > 1e-4 {
                    self.base_freq * cents_to_ratio(pitch_bend * 100.0)
                } else {
                    self.base_freq
                };
                self.fm.set_base_frequency(freq);
                self.last_pitch_bend = pitch_bend;
            }
            let idx_scale = (0.15 + 2.4 * timbre) * (0.25 + 0.75 * mod_e);
            let detune = 1.0 + (motion - 0.3) * 0.04;
            for i in 1..4 {
                self.fm.ops[i].set_mod_index((self.base_indices[i] * idx_scale).min(18.0));
                if i == 2 {
                    self.fm.ops[i].set_ratio((self.base_ratios[i] * detune).clamp(0.25, 16.0));
                }
            }
        }
        self.ctrl_counter = self.ctrl_counter.wrapping_add(1);

        let vel = f32::from(self.velocity) / 127.0;
        self.fm.advance() * amp * vel
    }
}

// ---------------------------------------------------------------------------
// Polyphonic Struck + Bowed Modal Voice
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ModalVoice {
    bank: ModalBank<2>,
    mallet: Mallet,
    bow_env: AdsrEnvelope,
    note: u8,
    velocity: u8,
    age: u64,
    active: bool,
    held: bool,
    base_freq: f32,
    rng: u32,
    last_decay_scale: f32,
}

impl ModalVoice {
    fn new(sr: f32, seed: u32) -> Self {
        let mut bow_env = AdsrEnvelope::new(sr);
        bow_env.set_attack_ms(180.0);
        bow_env.set_decay_ms(200.0);
        bow_env.set_sustain(0.8);
        bow_env.set_release_ms(450.0);
        Self {
            bank: ModalBank::new(sr),
            mallet: Mallet::new(sr),
            bow_env,
            note: 0,
            velocity: 0,
            age: 0,
            active: false,
            held: false,
            base_freq: 220.0,
            rng: seed.max(1),
            last_decay_scale: 1.0,
        }
    }

    fn set_sample_rate(&mut self, sr: f32) {
        self.bank = ModalBank::new(sr);
        self.mallet = Mallet::new(sr);
        self.bow_env.set_sample_rate(sr);
    }

    fn modes_for(model: ModalModel) -> &'static [Mode] {
        match model {
            ModalModel::Vibraphone => modal_presets::VIBRAPHONE,
            ModalModel::CrystalBowl => modal_presets::GLOCKENSPIEL,
            ModalModel::Kalimba => modal_presets::KALIMBA,
            ModalModel::Marimba => modal_presets::MARIMBA,
        }
    }

    fn note_on(&mut self, note: u8, velocity: u8, model: ModalModel, timbre: f32, motion: f32) {
        self.note = note;
        self.velocity = velocity;
        self.base_freq = midi_to_freq(note);
        self.held = true;
        self.active = true;
        let decay_scale = 0.35 + 1.8 * motion;
        self.last_decay_scale = decay_scale;
        self.bank
            .set_modes_scaled(self.base_freq, Self::modes_for(model), 1.0, decay_scale);
        let vel = (f32::from(velocity) / 127.0).clamp(0.1, 1.0);
        self.mallet.strike(vel, timbre.clamp(0.05, 0.98));
        self.bow_env.gate_on();
    }

    fn note_off(&mut self) {
        self.held = false;
        self.bow_env.gate_off();
    }

    fn reset(&mut self) {
        self.bank.reset();
        self.bow_env.reset();
        self.active = false;
        self.held = false;
    }

    #[inline]
    fn process(&mut self, model: ModalModel, motion: f32, bowable: bool, pitch_bend: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if pitch_bend.abs() > 0.02 {
            let f = self.base_freq * cents_to_ratio(pitch_bend * 100.0);
            self.bank
                .set_modes_scaled(f, Self::modes_for(model), 1.0, self.last_decay_scale);
        }
        let mut exc = self.mallet.next_sample();
        let bow_e = self.bow_env.advance();
        if bowable && motion > 0.15 && bow_e > 1e-4 {
            // Soft noise bow excites all modes continuously like a glass singing bowl!
            let mut x = self.rng;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.rng = x;
            let n = (x as f32 / u32::MAX as f32) * 2.0 - 1.0;
            exc += n * (motion - 0.15) * bow_e * 0.022;
        }
        let y = self.bank.process(exc);
        if !self.mallet.is_active()
            && !self.held
            && !self.bow_env.is_active()
            && self.bank.is_silent()
        {
            self.active = false;
        }
        y
    }
}

// ---------------------------------------------------------------------------
// Polyphonic Stereo Morphing Wavetable Voice (borrows shared Wavetable)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct WtVoice {
    phase_l: f32,
    phase_r: f32,
    filter_l: StateVariableFilter,
    filter_r: StateVariableFilter,
    amp_env: AdsrEnvelope,
    note: u8,
    velocity: u8,
    age: u64,
    active: bool,
    base_freq: f32,
    sample_rate: f32,
    last_motion: f32,
    last_detune: f32,
    last_bend: f32,
    cached_f_l: f32,
    cached_f_r: f32,
}

impl WtVoice {
    fn new(sr: f32) -> Self {
        Self {
            phase_l: 0.0,
            phase_r: 0.37,
            filter_l: StateVariableFilter::new(sr),
            filter_r: StateVariableFilter::new(sr),
            amp_env: AdsrEnvelope::new(sr),
            note: 0,
            velocity: 0,
            age: 0,
            active: false,
            base_freq: 220.0,
            sample_rate: sr,
            last_motion: -1.0,
            last_detune: -1.0,
            last_bend: 99.0,
            cached_f_l: 220.0,
            cached_f_r: 220.0,
        }
    }

    fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr;
        self.filter_l.set_sample_rate(sr);
        self.filter_r.set_sample_rate(sr);
        self.amp_env.set_sample_rate(sr);
    }

    fn note_on(&mut self, note: u8, velocity: u8) {
        self.note = note;
        self.velocity = velocity;
        self.base_freq = midi_to_freq(note);
        self.phase_l = 0.0;
        self.phase_r = 0.25;
        self.last_motion = -1.0;
        self.last_bend = 99.0;
        self.amp_env.gate_on();
        self.active = true;
    }

    fn note_off(&mut self) {
        self.amp_env.gate_off();
    }

    fn reset(&mut self) {
        self.amp_env.reset();
        self.filter_l.reset();
        self.filter_r.reset();
        self.active = false;
    }

    #[inline]
    fn process_stereo(
        &mut self,
        table: &Wavetable,
        timbre: f32,
        motion: f32,
        detune_cents: f32,
        pitch_bend: f32,
    ) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let amp = self.amp_env.advance();
        if !self.amp_env.is_active() {
            self.active = false;
            return (0.0, 0.0);
        }
        if (pitch_bend - self.last_bend).abs() > 1e-4
            || (detune_cents - self.last_detune).abs() > 1e-3
        {
            let bend = if pitch_bend.abs() > 1e-4 {
                cents_to_ratio(pitch_bend * 100.0)
            } else {
                1.0
            };
            self.cached_f_l = self.base_freq * bend * cents_to_ratio(-detune_cents * 0.5);
            self.cached_f_r = self.base_freq * bend * cents_to_ratio(detune_cents * 0.5);
            self.last_bend = pitch_bend;
            self.last_detune = detune_cents;
        }
        let max_morph = (table.frame_count().saturating_sub(1)) as f32;
        let morph = timbre.clamp(0.0, 1.0) * max_morph;

        let sl = table.sample(morph, self.cached_f_l, self.sample_rate, self.phase_l);
        let sr_sample = table.sample(morph, self.cached_f_r, self.sample_rate, self.phase_r);

        self.phase_l += self.cached_f_l / self.sample_rate;
        if self.phase_l >= 1.0 {
            self.phase_l -= 1.0;
        }
        self.phase_r += self.cached_f_r / self.sample_rate;
        if self.phase_r >= 1.0 {
            self.phase_r -= 1.0;
        }

        if (motion - self.last_motion).abs() > 1e-4 {
            let cutoff = 180.0 * libm::powf(65.0, motion.clamp(0.0, 1.0));
            self.filter_l.set_cutoff(cutoff);
            self.filter_r.set_cutoff(cutoff);
            self.last_motion = motion;
        }
        let vel = f32::from(self.velocity) / 127.0;
        (
            self.filter_l.process(sl) * amp * vel,
            self.filter_r.process(sr_sample) * amp * vel,
        )
    }
}

// ---------------------------------------------------------------------------
// Unified Multi-Engine Polyphonic Synthesizer
// ---------------------------------------------------------------------------

/// Polyphonic 5-engine synthesizer (`Analog`, `Fm4Op`, `Modal`, `Wavetable`, `Pluck`)
/// sharing one real-time performance macro surface and 12 curated factory patches.
pub struct MultiSynth<const N: usize> {
    sample_rate: f32,
    engine: EngineKind,
    patch: SynthPatch,
    timbre: f32,
    motion: f32,
    attack_ms: f32,
    release_ms: f32,
    pitch_bend: f32,
    age_counter: u64,

    analog: PolyphonicSynth<N>,
    fm_voices: [FmVoice; N],
    modal_voices: [ModalVoice; N],
    wt_voices: [WtVoice; N],
    pluck_voices: [PluckVoice; N],

    // Active shared wavetable bank (allocated once, shared by all voices)
    wt_table: Wavetable,

    modal_model: ModalModel,
    modal_bowable: bool,
    wt_bank: WavetableBank,
    wt_detune: f32,
    /// Smoothed polyphonic headroom scalar so 1 note and 8-voice chords stay properly gain-staged.
    voice_norm: f32,
    /// Each voice slot's place in the stereo field, `(left, right)`, worked out once.
    pans: [(f32, f32); N],
}

impl<const N: usize> MultiSynth<N> {
    /// Create a new `N`-voice multi-engine synthesizer at `sample_rate`,
    /// initialized to [`FACTORY_PATCHES`]`[0]` (*Juno Warm*).
    pub fn new(sample_rate: f32) -> Self {
        let mut synth = Self {
            sample_rate,
            engine: EngineKind::Analog,
            patch: FACTORY_PATCHES[0],
            timbre: 0.5,
            motion: 0.3,
            attack_ms: 15.0,
            release_ms: 400.0,
            pitch_bend: 0.0,
            age_counter: 0,
            analog: PolyphonicSynth::new(sample_rate),
            fm_voices: core::array::from_fn(|_| FmVoice::new(sample_rate)),
            modal_voices: core::array::from_fn(|i| ModalVoice::new(sample_rate, 100 + i as u32)),
            wt_voices: core::array::from_fn(|_| WtVoice::new(sample_rate)),
            pluck_voices: core::array::from_fn(|i| PluckVoice::new(sample_rate, 500 + i as u32)),
            wt_table: Wavetable::vocal(),
            modal_model: ModalModel::Vibraphone,
            modal_bowable: false,
            wt_bank: WavetableBank::Vocal,
            wt_detune: 8.0,
            voice_norm: core::f32::consts::FRAC_1_SQRT_2,
            pans: core::array::from_fn(Self::voice_pan),
        };
        synth
            .analog
            .set_allocation_mode(VoiceAllocationMode::OldestNote);
        synth.analog.set_lfo2_rate(0.35);
        synth.analog.set_lfo2_waveform(LfoWaveform::Sine);
        synth.load_patch(FACTORY_PATCHES[0]);
        synth
    }

    /// Update sample rate for all internal engines.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.analog.set_sample_rate(sample_rate);
        for v in &mut self.fm_voices {
            v.set_sample_rate(sample_rate);
        }
        for v in &mut self.modal_voices {
            v.set_sample_rate(sample_rate);
        }
        for v in &mut self.wt_voices {
            v.set_sample_rate(sample_rate);
        }
        for v in &mut self.pluck_voices {
            v.set_sample_rate(sample_rate);
        }
    }

    /// Load a [`SynthPatch`], silencing the previous engine cleanly if switching engines.
    pub fn load_patch(&mut self, patch: SynthPatch) {
        if patch.engine != self.engine {
            self.all_notes_off();
            self.reset_all_engines();
        }
        self.patch = patch;
        self.engine = patch.engine;
        self.timbre = patch.timbre;
        self.motion = patch.motion;
        self.attack_ms = patch.attack_ms;
        self.release_ms = patch.release_ms;

        match patch.config {
            PatchConfig::Analog {
                osc1,
                osc2,
                osc2_detune,
                osc_mix,
                unison,
                unison_spread,
                filter_env_hz,
                filter_decay_ms,
                filter_type,
            } => {
                self.analog.set_osc1_waveform(osc1);
                self.analog.set_osc2_waveform(osc2);
                self.analog.set_osc2_detune(osc2_detune);
                self.analog.set_osc_mix(osc_mix);
                self.analog.set_unison_count(unison);
                self.analog.set_unison_spread(unison_spread);
                self.analog.set_stereo_width(0.85);
                self.analog.set_filter_type(filter_type);
                self.analog.set_filter_env_amount(filter_env_hz);
                self.analog.set_filter_attack(patch.attack_ms.min(25.0));
                self.analog.set_filter_decay(filter_decay_ms);
                self.analog.set_filter_sustain(0.2);
                self.analog.set_filter_release(patch.release_ms);
                self.analog.set_amp_attack(patch.attack_ms);
                self.analog.set_amp_decay(patch.decay_ms);
                self.analog.set_amp_sustain(patch.sustain);
                self.analog.set_amp_release(patch.release_ms);
                self.apply_analog_macros();
            }
            PatchConfig::Fm4Op {
                algorithm,
                ratios,
                indices,
                mod_decay_ms,
                mod_sustain,
            } => {
                for v in &mut self.fm_voices {
                    v.configure(
                        &patch,
                        algorithm,
                        ratios,
                        indices,
                        mod_decay_ms,
                        mod_sustain,
                    );
                }
            }
            PatchConfig::Modal { model, bowable } => {
                self.modal_model = model;
                self.modal_bowable = bowable;
            }
            PatchConfig::Wavetable { bank, detune_cents } => {
                if bank != self.wt_bank {
                    self.wt_table = match bank {
                        WavetableBank::Vocal => Wavetable::vocal(),
                        WavetableBank::Pwm => Wavetable::pwm(),
                        WavetableBank::Glass => Wavetable::glass(),
                        WavetableBank::Organ => Wavetable::organ(),
                    };
                    self.wt_bank = bank;
                }
                self.wt_detune = detune_cents;
                for v in &mut self.wt_voices {
                    v.amp_env.set_attack_ms(patch.attack_ms);
                    v.amp_env.set_decay_ms(patch.decay_ms);
                    v.amp_env.set_sustain(patch.sustain);
                    v.amp_env.set_release_ms(patch.release_ms);
                    v.filter_l.set_resonance(1.4);
                    v.filter_r.set_resonance(1.4);
                }
            }
            PatchConfig::Pluck { pick_pos } => {
                for v in &mut self.pluck_voices {
                    v.set_pick_position(pick_pos);
                    v.set_brightness(self.timbre);
                    v.set_damping(self.motion);
                }
            }
        }
    }

    /// Current loaded patch.
    pub fn patch(&self) -> SynthPatch {
        self.patch
    }

    /// Current active engine family.
    pub fn engine(&self) -> EngineKind {
        self.engine
    }

    /// Set primary timbre macro (`0.0..=1.0`, Left Stick X).
    pub fn set_timbre(&mut self, value: f32) {
        self.timbre = value.clamp(0.0, 1.0);
        match self.engine {
            EngineKind::Analog => self.apply_analog_macros(),
            EngineKind::Pluck => {
                for v in &mut self.pluck_voices {
                    v.set_brightness(self.timbre);
                }
            }
            _ => {}
        }
    }

    /// Set secondary motion/character macro (`0.0..=1.0`, Left Stick Y).
    pub fn set_motion(&mut self, value: f32) {
        self.motion = value.clamp(0.0, 1.0);
        match self.engine {
            EngineKind::Analog => self.apply_analog_macros(),
            EngineKind::Pluck => {
                for v in &mut self.pluck_voices {
                    v.set_damping(self.motion);
                }
            }
            _ => {}
        }
    }

    /// Set amplitude attack time in ms (`1.0..=2000.0`).
    pub fn set_attack_ms(&mut self, ms: f32) {
        self.attack_ms = ms.clamp(1.0, 2000.0);
        self.analog.set_amp_attack(self.attack_ms);
        for v in &mut self.fm_voices {
            v.amp_env.set_attack_ms(self.attack_ms);
        }
        for v in &mut self.wt_voices {
            v.amp_env.set_attack_ms(self.attack_ms);
        }
    }

    /// Set amplitude release time in ms (`15.0..=4000.0`).
    pub fn set_release_ms(&mut self, ms: f32) {
        self.release_ms = ms.clamp(15.0, 4000.0);
        self.analog.set_amp_release(self.release_ms);
        for v in &mut self.fm_voices {
            v.amp_env.set_release_ms(self.release_ms);
        }
        for v in &mut self.wt_voices {
            v.amp_env.set_release_ms(self.release_ms);
        }
    }

    /// Set global pitch bend in semitones.
    pub fn set_pitch_bend(&mut self, semitones: f32) {
        self.pitch_bend = semitones.clamp(-24.0, 24.0);
        self.analog.set_pitch_bend(self.pitch_bend);
        for v in &mut self.pluck_voices {
            v.set_pitch_bend(self.pitch_bend);
        }
    }

    /// Trigger a MIDI note (`0..=127`, velocity `1..=127`).
    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.age_counter = self.age_counter.wrapping_add(1);
        let age = self.age_counter;
        match self.engine {
            EngineKind::Analog => self.analog.note_on(note, velocity),
            EngineKind::Fm4Op => {
                let idx =
                    Self::pick_slot(&self.fm_voices, |v| v.active, |v| v.note, |v| v.age, note);
                self.fm_voices[idx].age = age;
                self.fm_voices[idx].note_on(note, velocity);
            }
            EngineKind::Modal => {
                let idx = Self::pick_slot(
                    &self.modal_voices,
                    |v| v.active,
                    |v| v.note,
                    |v| v.age,
                    note,
                );
                self.modal_voices[idx].age = age;
                self.modal_voices[idx].note_on(
                    note,
                    velocity,
                    self.modal_model,
                    self.timbre,
                    self.motion,
                );
            }
            EngineKind::Wavetable => {
                let idx =
                    Self::pick_slot(&self.wt_voices, |v| v.active, |v| v.note, |v| v.age, note);
                self.wt_voices[idx].age = age;
                self.wt_voices[idx].note_on(note, velocity);
            }
            EngineKind::Pluck => {
                let idx = Self::pick_slot(
                    &self.pluck_voices,
                    |v| v.is_active(),
                    |v| v.note(),
                    |v| v.age(),
                    note,
                );
                self.pluck_voices[idx].set_age(age);
                self.pluck_voices[idx].set_brightness(self.timbre);
                self.pluck_voices[idx].set_damping(self.motion);
                self.pluck_voices[idx].note_on(note, velocity);
            }
        }
    }

    /// Release a MIDI note.
    pub fn note_off(&mut self, note: u8) {
        match self.engine {
            EngineKind::Analog => self.analog.note_off(note),
            EngineKind::Fm4Op => {
                for v in &mut self.fm_voices {
                    if v.active && v.note == note {
                        v.note_off();
                    }
                }
            }
            EngineKind::Modal => {
                for v in &mut self.modal_voices {
                    if v.active && v.note == note {
                        v.note_off();
                    }
                }
            }
            EngineKind::Wavetable => {
                for v in &mut self.wt_voices {
                    if v.active && v.note == note {
                        v.note_off();
                    }
                }
            }
            EngineKind::Pluck => {
                for v in &mut self.pluck_voices {
                    if v.is_active() && v.note() == note {
                        v.note_off();
                    }
                }
            }
        }
    }

    /// Release all currently playing notes gracefully.
    pub fn all_notes_off(&mut self) {
        self.analog.all_notes_off();
        for v in &mut self.fm_voices {
            v.note_off();
        }
        for v in &mut self.modal_voices {
            v.note_off();
        }
        for v in &mut self.wt_voices {
            v.note_off();
        }
        for v in &mut self.pluck_voices {
            v.note_off();
        }
    }

    /// Count of currently active voices.
    pub fn active_voice_count(&self) -> usize {
        match self.engine {
            EngineKind::Analog => self.analog.active_voice_count(),
            EngineKind::Fm4Op => self.fm_voices.iter().filter(|v| v.active).count(),
            EngineKind::Modal => self.modal_voices.iter().filter(|v| v.active).count(),
            EngineKind::Wavetable => self.wt_voices.iter().filter(|v| v.active).count(),
            EngineKind::Pluck => self.pluck_voices.iter().filter(|v| v.is_active()).count(),
        }
    }

    /// Render one stereo sample `(left, right)`.
    ///
    /// The voices still sounding are counted as they are rendered (a voice only ever falls silent
    /// inside its own render), so the headroom below needs no second pass over them.
    #[inline]
    pub fn process_stereo(&mut self) -> (f32, f32) {
        let (mut l, mut r) = (0.0f32, 0.0f32);
        let active = match self.engine {
            EngineKind::Analog => {
                let (al, ar) = self.analog.process_stereo();
                l = al;
                r = ar;
                self.analog.active_voice_count()
            }
            EngineKind::Fm4Op => {
                let mut active = 0;
                for (v, &(pl, pr)) in self.fm_voices.iter_mut().zip(&self.pans) {
                    if v.active {
                        let s = v.process(self.timbre, self.motion, self.pitch_bend);
                        l += s * pl;
                        r += s * pr;
                        active += usize::from(v.active);
                    }
                }
                active
            }
            EngineKind::Modal => {
                let mut active = 0;
                for (v, &(pl, pr)) in self.modal_voices.iter_mut().zip(&self.pans) {
                    if v.active {
                        let s = v.process(
                            self.modal_model,
                            self.motion,
                            self.modal_bowable,
                            self.pitch_bend,
                        );
                        l += s * pl;
                        r += s * pr;
                        active += usize::from(v.active);
                    }
                }
                active
            }
            EngineKind::Wavetable => {
                let mut active = 0;
                for v in &mut self.wt_voices {
                    if v.active {
                        let (vl, vr) = v.process_stereo(
                            &self.wt_table,
                            self.timbre,
                            self.motion,
                            self.wt_detune,
                            self.pitch_bend,
                        );
                        l += vl;
                        r += vr;
                        active += usize::from(v.active);
                    }
                }
                active
            }
            EngineKind::Pluck => {
                let mut active = 0;
                for (v, &(pl, pr)) in self.pluck_voices.iter_mut().zip(&self.pans) {
                    if v.is_active() {
                        let s = v.process();
                        l += s * pl;
                        r += s * pr;
                        active += usize::from(v.is_active());
                    }
                }
                active
            }
        };
        // Smooth dynamic polyphony gain staging (table lookup, zero per-sample sqrt):
        // keeps single notes punchy while preventing stacked 6–8 voice chords from
        // overloading downstream FX rigs.
        const INV_SQRT: [f32; 9] = [
            0.707_106_77,
            0.707_106_77,
            0.707_106_77,
            0.577_350_26,
            0.5,
            0.447_213_6,
            0.408_248_3,
            0.377_964_47,
            0.353_553_38,
        ];
        debug_assert_eq!(active, self.active_voice_count());
        let target_norm = if active < INV_SQRT.len() {
            INV_SQRT[active]
        } else {
            1.0 / libm::sqrtf(active as f32)
        };
        self.voice_norm += (target_norm - self.voice_norm) * 0.002;
        let g = self.patch.gain * self.voice_norm * 0.92;
        (l * g, r * g)
    }

    /// Render a block: `left` and `right` filled, the shorter of the two setting its length, sample
    /// for sample the same as [`process_stereo`](Self::process_stereo) called once for each.
    /// Nothing in it asks for memory.
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.process_stereo();
        }
    }

    fn apply_analog_macros(&mut self) {
        // Exponential filter cutoff 120 Hz .. 14,000 Hz
        let cutoff = 120.0 * libm::powf(116.0, self.timbre);
        self.analog.set_filter_cutoff(cutoff);
        let reso = 0.7 + 7.5 * self.motion * self.motion;
        self.analog.set_filter_resonance(reso);
        self.analog.set_lfo2_to_filter(self.motion * 220.0);
    }

    fn reset_all_engines(&mut self) {
        self.analog.reset();
        for v in &mut self.fm_voices {
            v.reset();
        }
        for v in &mut self.modal_voices {
            v.reset();
        }
        for v in &mut self.wt_voices {
            v.reset();
        }
        for v in &mut self.pluck_voices {
            v.reset();
        }
    }

    #[inline]
    fn voice_pan(idx: usize) -> (f32, f32) {
        // Gentle alternating stereo spread across voice slots (~±35%).
        let pan =
            if idx.is_multiple_of(2) { -0.35 } else { 0.35 } * (0.5 + 0.5 * ((idx / 2) % 2) as f32);
        let angle = (pan + 1.0) * core::f32::consts::FRAC_PI_4;
        let (s, c) = libm::sincosf(angle);
        (c, s)
    }

    fn pick_slot<V>(
        voices: &[V; N],
        is_active: impl Fn(&V) -> bool,
        get_note: impl Fn(&V) -> u8,
        get_age: impl Fn(&V) -> u64,
        note: u8,
    ) -> usize {
        // 1. Retrigger same note if already active
        if let Some(i) = voices
            .iter()
            .position(|v| is_active(v) && get_note(v) == note)
        {
            return i;
        }
        // 2. First idle voice
        if let Some(i) = voices.iter().position(|v| !is_active(v)) {
            return i;
        }
        // 3. Steal oldest voice
        voices
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| get_age(v))
            .map_or(0, |(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_the_same_as_its_samples_rendered_one_at_a_time() {
        for patch in FACTORY_PATCHES {
            let mut one: MultiSynth<4> = MultiSynth::new(48_000.0);
            let mut block: MultiSynth<4> = MultiSynth::new(48_000.0);
            for s in [&mut one, &mut block] {
                s.load_patch(*patch);
                s.note_on(48, 100);
                s.note_on(55, 90);
                s.note_on(60, 80);
            }
            // blocks of uneven length, a note let go and another struck between them
            let (mut left, mut right) = ([0.0f32; 128], [0.0f32; 128]);
            for (k, len) in [128, 77, 128, 1, 64, 128].into_iter().enumerate() {
                if k == 2 {
                    for s in [&mut one, &mut block] {
                        s.note_off(55);
                        s.note_on(67, 110);
                    }
                }
                block.process_block(&mut left[..len], &mut right[..len]);
                for i in 0..len {
                    let (l, r) = one.process_stereo();
                    assert_eq!(
                        (l.to_bits(), r.to_bits()),
                        (left[i].to_bits(), right[i].to_bits()),
                        "patch {}, block {k}, sample {i}",
                        patch.name
                    );
                }
            }
        }
    }

    #[test]
    fn all_twelve_factory_patches_render_clean_stereo_audio() {
        let mut synth: MultiSynth<8> = MultiSynth::new(48_000.0);
        assert_eq!(FACTORY_PATCHES.len(), 12);

        for patch in FACTORY_PATCHES {
            synth.load_patch(*patch);
            synth.note_on(60, 100);
            synth.note_on(64, 100);
            synth.note_on(67, 100);
            assert!(
                synth.active_voice_count() >= 1,
                "patch {} had no active voices",
                patch.name
            );

            let mut peak = 0.0f32;
            for i in 0..4800 {
                if i == 2400 {
                    synth.set_timbre(0.8);
                    synth.set_motion(0.6);
                }
                let (l, r) = synth.process_stereo();
                assert!(l.is_finite() && r.is_finite(), "NaN in {}", patch.name);
                peak = peak.max(libm::fabsf(l)).max(libm::fabsf(r));
            }
            assert!(
                peak > 0.01 && peak < 4.0,
                "patch {} unexpected peak {peak}",
                patch.name
            );
            synth.all_notes_off();
        }
    }
}
