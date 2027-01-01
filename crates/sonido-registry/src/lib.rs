//! Effect registry and factory for sonido audio effects.
//!
//! This crate provides a centralized registry for discovering and instantiating
//! audio effects. It enables dynamic effect selection by name and provides
//! metadata for building user interfaces.
//!
//! # Features
//!
//! - **Effect Discovery**: List all available effects with metadata
//! - **Factory Pattern**: Create effects by name at runtime
//! - **Category System**: Effects organized by type (dynamics, distortion, etc.)
//! - **Parameter Info**: Access parameter descriptors for UI generation
//!
//! # Example
//!
//! ```rust
//! use sonido_registry::{EffectRegistry, EffectCategory};
//! use sonido_core::Effect;
//!
//! // Get the global registry
//! let registry = EffectRegistry::new();
//!
//! // List all effects
//! for effect in registry.all_effects() {
//!     println!("{}: {}", effect.name, effect.description);
//! }
//!
//! // Create an effect by name
//! if let Some(mut distortion) = registry.create("distortion", 48000.0) {
//!     let output = distortion.process(0.5);
//! }
//!
//! // Filter by category
//! for effect in registry.effects_in_category(EffectCategory::Modulation) {
//!     println!("Modulation effect: {}", effect.name);
//! }
//! ```
//!
//! # no_std Support
//!
//! This crate is `no_std` compatible. Disable the default `std` feature:
//!
//! ```toml
//! [dependencies]
//! sonido-registry = { version = "0.2", default-features = false }
//! ```

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec::Vec};

// ---------------------------------------------------------------------------
// Pedal firmware constants
// ---------------------------------------------------------------------------

/// The effects you can pick into the pedal's jam, in the order of the pick
/// knobs' zones (fully left is an empty slot, then these): dirt, color,
/// motion, space.
///
/// Any three of them run together within the pedal's CPU rule
/// (`sonido_platform::cycle_table`), so a pick is never refused. That is why
/// the jam's reverb is the plate: the hall (`reverb`) takes 62% of a block by
/// itself and was refused beside most pairs of effects. Rigs sent from the
/// editor can use any registered effect that fits the rule, the hall
/// included, and a saved jam keeps a hall it already holds; this is only the
/// jam's palette. Jams are stored by effect UID, so the order is free to
/// change.
pub const JAM_EFFECT_IDS: &[&str] = &[
    "distortion",
    "bitcrusher",
    "filter",
    "ringmod",
    "chorus",
    "phaser",
    "delay",
    "plate_reverb",
];

// ---------------------------------------------------------------------------
// Stable effect UIDs (canonical patch-format identity)
// ---------------------------------------------------------------------------

/// Stable, append-only `(string-id, UID)` table.
///
/// A UID is a permanent identity for an effect, unlike a *position* in
/// [`JAM_EFFECT_IDS`] or the registration order (positions proved fragile:
/// the old position-indexed pedal presets drifted). The
/// canonical `sonido-patch` wire format stores effect **UIDs**, so a patch
/// authored today still resolves after effects are added or reordered.
///
/// # Invariant
///
/// Append-only. Once assigned, a UID is never reused or changed; new effects
/// take the next free value. UID `0` is reserved to mean "no effect" and never
/// appears here. The `uid_table_is_total_and_unique` test enforces that every
/// registered effect has exactly one UID and that all UIDs are distinct.
pub const EFFECT_UIDS: &[(&str, u16)] = &[
    ("distortion", 1),
    ("compressor", 2),
    ("chorus", 3),
    ("flanger", 4),
    ("phaser", 5),
    ("delay", 6),
    ("filter", 7),
    ("vibrato", 8),
    ("tape", 9),
    ("preamp", 10),
    ("reverb", 11),
    ("tremolo", 12),
    ("gate", 13),
    ("wah", 14),
    ("eq", 15),
    ("limiter", 16),
    ("bitcrusher", 17),
    ("ringmod", 18),
    ("stage", 19),
    ("looper", 20),
    ("amp", 21),
    ("cabinet", 22),
    ("deesser", 23),
    ("drone", 24),
    ("glitch", 25),
    ("multiband_comp", 26),
    ("pitch_shift", 27),
    ("plate_reverb", 28),
    ("shelving_eq", 29),
    ("spring_reverb", 30),
    ("stereo_widener", 31),
    ("texture", 32),
    ("time_stretch", 33),
    ("transient_shaper", 34),
    ("tuner", 35),
    ("harmonic_habitat", 36),
];

/// Returns the stable UID for an effect string-id, or `None` if unknown.
pub fn effect_uid(id: &str) -> Option<u16> {
    EFFECT_UIDS
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, uid)| *uid)
}

/// Returns the effect string-id for a stable UID, or `None` if unknown.
pub fn effect_by_uid(uid: u16) -> Option<&'static str> {
    EFFECT_UIDS
        .iter()
        .find(|(_, u)| *u == uid)
        .map(|(name, _)| *name)
}

// Re-export EffectWithParams from core (moved there to unblock ProcessingGraph).
pub use sonido_core::EffectWithParams;
use sonido_core::{Adapter, ParamDescriptor};
use sonido_effects::kernels::{
    AmpKernel, BitcrusherKernel, CabinetKernel, ChorusKernel, CompressorKernel, DeesserKernel,
    DelayKernel, DistortionKernel, DroneKernel, EqKernel, FilterKernel, FlangerKernel, GateKernel,
    GlitchKernel, HarmonicHabitatKernel, LimiterKernel, LooperKernel, MultibandCompKernel,
    PhaserKernel, PitchShiftKernel, PlateReverbKernel, PreampKernel, ReverbKernel, RingModKernel,
    ShelvingEqKernel, SpringReverbKernel, StageKernel, StereoWidenerKernel, TapeKernel,
    TextureKernel, TimeStretchKernel, TransientShaperKernel, TremoloKernel, TunerKernel,
    VibratoKernel, WahKernel,
};

/// Category of audio effect for organization and filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectCategory {
    /// Dynamics processing (compressor, limiter, gate)
    Dynamics,
    /// Distortion and saturation effects
    Distortion,
    /// Modulation effects (chorus, flanger, phaser, vibrato)
    Modulation,
    /// Time-based effects (delay, reverb)
    TimeBased,
    /// Filter effects (lowpass, highpass, etc.)
    Filter,
    /// Utility effects (gain, preamp)
    Utility,
}

impl EffectCategory {
    /// Returns a human-readable name for the category.
    pub const fn name(&self) -> &'static str {
        match self {
            EffectCategory::Dynamics => "Dynamics",
            EffectCategory::Distortion => "Distortion",
            EffectCategory::Modulation => "Modulation",
            EffectCategory::TimeBased => "Time-Based",
            EffectCategory::Filter => "Filter",
            EffectCategory::Utility => "Utility",
        }
    }

    /// Returns a description of the category.
    pub const fn description(&self) -> &'static str {
        match self {
            EffectCategory::Dynamics => {
                "Compressors, limiters, gates, and other dynamics processors"
            }
            EffectCategory::Distortion => {
                "Distortion, overdrive, saturation, and waveshaping effects"
            }
            EffectCategory::Modulation => {
                "Chorus, flanger, phaser, vibrato, and other modulation effects"
            }
            EffectCategory::TimeBased => "Delay, reverb, and other time-based effects",
            EffectCategory::Filter => "Lowpass, highpass, bandpass, and other filter effects",
            EffectCategory::Utility => "Gain stages, preamps, and utility processors",
        }
    }
}

/// Describes an effect in the registry.
#[derive(Debug, Clone)]
pub struct EffectDescriptor {
    /// Unique identifier for the effect (lowercase, no spaces).
    pub id: &'static str,
    /// Human-readable name.
    pub name: &'static str,
    /// Short display name for compact UI (e.g. "DIST", "COMP").
    pub short_name: &'static str,
    /// Brief description of the effect.
    pub description: &'static str,
    /// Category for organization.
    pub category: EffectCategory,
    /// Number of parameters (auto-filled by `EffectRegistry::register()`).
    pub param_count: usize,
}

/// Factory function type for creating effects.
type EffectFactory = fn(f32) -> Box<dyn EffectWithParams + Send>;

/// Internal entry in the registry.
struct RegistryEntry {
    descriptor: EffectDescriptor,
    factory: EffectFactory,
    /// Cached parameter descriptors, populated once during registration.
    /// Avoids allocating a temporary effect instance in [`EffectRegistry::param_index_by_name()`].
    param_descriptors: Vec<ParamDescriptor>,
}

/// Registry of all available audio effects.
///
/// The registry provides a centralized way to discover and instantiate
/// audio effects by name. All built-in effects are automatically registered.
pub struct EffectRegistry {
    entries: Vec<RegistryEntry>,
}

impl Default for EffectRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectRegistry {
    /// Create a new registry with all built-in effects registered.
    pub fn new() -> Self {
        let mut registry = Self {
            entries: Vec::with_capacity(36),
        };
        registry.register_builtin_effects();
        registry
    }

    /// Register all built-in effects.
    fn register_builtin_effects(&mut self) {
        // Distortion
        self.register(
            EffectDescriptor {
                id: "distortion",
                name: "Distortion",
                short_name: "DIST",
                description: "Anti-aliased waveshaping distortion with multiple algorithms",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(DistortionKernel::new(sr), sr)),
        );

        // Compressor
        self.register(
            EffectDescriptor {
                id: "compressor",
                name: "Compressor",
                short_name: "COMP",
                description: "Dynamics compressor with program-dependent release",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(CompressorKernel::new(sr), sr)),
        );

        // Chorus
        self.register(
            EffectDescriptor {
                id: "chorus",
                name: "Chorus",
                short_name: "CHOR",
                description: "Multi-voice modulated delay chorus with feedback and tempo sync",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(ChorusKernel::new(sr), sr)),
        );

        // Flanger
        self.register(
            EffectDescriptor {
                id: "flanger",
                name: "Flanger",
                short_name: "FLNG",
                description: "Classic flanger with through-zero mode, bipolar feedback, and tempo sync",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(FlangerKernel::new(sr), sr)),
        );

        // Phaser
        self.register(
            EffectDescriptor {
                id: "phaser",
                name: "Phaser",
                short_name: "PHAS",
                description: "Multi-stage allpass phaser with LFO and tempo sync",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(PhaserKernel::new(sr), sr)),
        );

        // Delay
        self.register(
            EffectDescriptor {
                id: "delay",
                name: "Delay",
                short_name: "DLY",
                description: "Feedback delay with filtering, diffusion, and tempo sync",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(DelayKernel::new(sr), sr)),
        );

        // LowPass Filter
        self.register(
            EffectDescriptor {
                id: "filter",
                name: "Filter",
                short_name: "FILT",
                description: "Multimode biquad filter (LPF/HPF/BPF/Notch)",
                category: EffectCategory::Filter,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(FilterKernel::new(sr), sr)),
        );

        // Vibrato
        self.register(
            EffectDescriptor {
                id: "vibrato",
                name: "Vibrato",
                short_name: "VIB",
                description: "6-unit tape wow/flutter simulation",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(VibratoKernel::new(sr), sr)),
        );

        // Tape Saturation
        self.register(
            EffectDescriptor {
                id: "tape",
                name: "Tape Saturation",
                short_name: "TAPE",
                description: "Full tape-machine model with wow/flutter, hysteresis, head bump, and self-erasure",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TapeKernel::new(sr), sr)),
        );

        // Clean Preamp
        self.register(
            EffectDescriptor {
                id: "preamp",
                name: "Clean Preamp",
                short_name: "PRE",
                description: "High-headroom gain stage",
                category: EffectCategory::Utility,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(PreampKernel::new(sr), sr)),
        );

        // Reverb
        self.register(
            EffectDescriptor {
                id: "reverb",
                name: "Reverb",
                short_name: "VERB",
                description: "8-line Hadamard FDN reverb on Freeverb delay tunings",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(ReverbKernel::new(sr), sr)),
        );

        // Tremolo
        self.register(
            EffectDescriptor {
                id: "tremolo",
                name: "Tremolo",
                short_name: "TREM",
                description: "Amplitude modulation with multiple waveforms and tempo sync",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TremoloKernel::new(sr), sr)),
        );

        // Gate
        self.register(
            EffectDescriptor {
                id: "gate",
                name: "Noise Gate",
                short_name: "GATE",
                description: "Noise gate with threshold, hold, hysteresis, and sidechain HPF",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(GateKernel::new(sr), sr)),
        );

        // Wah
        self.register(
            EffectDescriptor {
                id: "wah",
                name: "Wah",
                short_name: "WAH",
                description: "Auto-wah and manual wah with envelope follower",
                category: EffectCategory::Filter,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(WahKernel::new(sr), sr)),
        );

        // Parametric EQ
        self.register(
            EffectDescriptor {
                id: "eq",
                name: "Parametric EQ",
                short_name: "PEQ",
                description: "3-band parametric equalizer with frequency, gain, and Q",
                category: EffectCategory::Filter,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(EqKernel::new(sr), sr)),
        );

        // Limiter
        self.register(
            EffectDescriptor {
                id: "limiter",
                name: "Limiter",
                short_name: "LIM",
                description: "Brickwall lookahead peak limiter with ceiling control",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(LimiterKernel::new(sr), sr)),
        );

        // Bitcrusher
        self.register(
            EffectDescriptor {
                id: "bitcrusher",
                name: "Bitcrusher",
                short_name: "CRSH",
                description: "Lo-fi bit depth and sample rate reduction with jitter",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(BitcrusherKernel::new(sr), sr)),
        );

        // Ring Modulator
        self.register(
            EffectDescriptor {
                id: "ringmod",
                name: "Ring Modulator",
                short_name: "RING",
                description: "Ring modulation with sine, triangle, and square carriers",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(RingModKernel::new(sr), sr)),
        );

        // Stage (signal conditioning / stereo utility)
        self.register(
            EffectDescriptor {
                id: "stage",
                name: "Stage",
                short_name: "STGE",
                description: "Signal conditioning: gain, phase, width, balance, bass mono, Haas delay",
                category: EffectCategory::Utility,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(StageKernel::new(sr), sr)),
        );

        // Looper
        self.register(
            EffectDescriptor {
                id: "looper",
                name: "Looper",
                short_name: "LOOP",
                description: "Stereo looper with record, play, and overdub",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(LooperKernel::new(sr), sr)),
        );

        // Amp
        self.register(
            EffectDescriptor {
                id: "amp",
                name: "Amp",
                short_name: "Amp",
                description: "Dual gain stage + interactive tone stack + sag amp simulator",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(AmpKernel::new(sr), sr)),
        );

        // Cabinet
        self.register(
            EffectDescriptor {
                id: "cabinet",
                name: "Cabinet",
                short_name: "Cab",
                description: "Cabinet IR simulator with direct convolution and 3 factory impulse responses",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(CabinetKernel::new(sr), sr)),
        );

        // De-esser
        self.register(
            EffectDescriptor {
                id: "deesser",
                name: "De-esser",
                short_name: "DeEs",
                description: "Wideband sibilance reduction via sidechain HPF",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(DeesserKernel::new(sr), sr)),
        );

        // Drone
        self.register(
            EffectDescriptor {
                id: "drone",
                name: "Drone",
                short_name: "Dron",
                description: "Sympathetic resonance generator with harmonically-related sustaining tones",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(DroneKernel::new(sr), sr)),
        );

        // Glitch
        self.register(
            EffectDescriptor {
                id: "glitch",
                name: "Glitch",
                short_name: "Gltc",
                description: "Buffer manipulation effect: stutter, tape-stop, reverse, shuffle",
                category: EffectCategory::Distortion,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(GlitchKernel::new(sr), sr)),
        );

        // Multiband Compressor
        self.register(
            EffectDescriptor {
                id: "multiband_comp",
                name: "Multiband Compressor",
                short_name: "MBCo",
                description: "Three-band dynamics with Linkwitz-Riley crossovers",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(MultibandCompKernel::new(sr), sr)),
        );

        // Pitch Shift
        self.register(
            EffectDescriptor {
                id: "pitch_shift",
                name: "Pitch Shift",
                short_name: "PtSh",
                description: "Granular pitch shifter with overlapping Hann-windowed grain crossfade",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(PitchShiftKernel::new(sr), sr)),
        );

        // Plate Reverb
        self.register(
            EffectDescriptor {
                id: "plate_reverb",
                name: "Plate Reverb",
                short_name: "PlRv",
                description: "Dattorro-inspired plate algorithm with input diffusion and modulated tank",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(PlateReverbKernel::new(sr), sr)),
        );

        // Shelving EQ
        self.register(
            EffectDescriptor {
                id: "shelving_eq",
                name: "Shelving EQ",
                short_name: "ShEQ",
                description: "Low shelf + high shelf with output gain",
                category: EffectCategory::Filter,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(ShelvingEqKernel::new(sr), sr)),
        );

        // Spring Reverb
        self.register(
            EffectDescriptor {
                id: "spring_reverb",
                name: "Spring Reverb",
                short_name: "SpRv",
                description: "Allpass dispersion chain modeling the boingy character of a spring reverb unit",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(SpringReverbKernel::new(sr), sr)),
        );

        // Stereo Widener
        self.register(
            EffectDescriptor {
                id: "stereo_widener",
                name: "Stereo Widener",
                short_name: "StWd",
                description: "M/S width control, Haas delay, and bass mono",
                category: EffectCategory::Utility,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(StereoWidenerKernel::new(sr), sr)),
        );

        // Texture
        self.register(
            EffectDescriptor {
                id: "texture",
                name: "Texture",
                short_name: "Txtr",
                description: "Granular ambient pad from input with random grain positions and Hann-window envelopes",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TextureKernel::new(sr), sr)),
        );

        // Time Stretch
        self.register(
            EffectDescriptor {
                id: "time_stretch",
                name: "Time Stretch",
                short_name: "TmSt",
                description: "Independent pitch and time control via granular synthesis",
                category: EffectCategory::Modulation,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TimeStretchKernel::new(sr), sr)),
        );

        // Transient Shaper
        self.register(
            EffectDescriptor {
                id: "transient_shaper",
                name: "Transient Shaper",
                short_name: "TrSh",
                description: "Independent attack/sustain envelope control",
                category: EffectCategory::Dynamics,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TransientShaperKernel::new(sr), sr)),
        );

        // Tuner
        self.register(
            EffectDescriptor {
                id: "tuner",
                name: "Tuner",
                short_name: "Tunr",
                description: "Chromatic tuner by YIN pitch detection, guitar and bass range (23 Hz up)",
                category: EffectCategory::Utility,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(TunerKernel::new(sr), sr)),
        );

        // Harmonic Habitat
        self.register(
            EffectDescriptor {
                id: "harmonic_habitat",
                name: "Harmonic Habitat",
                short_name: "HABT",
                description: "Pitch-aware modal reverb tank that retunes its tail around the player's harmonic center",
                category: EffectCategory::TimeBased,
                param_count: 0,
            },
            |sr| Box::new(Adapter::new(HarmonicHabitatKernel::new(sr), sr)),
        );
    }

    /// Register an effect with the registry.
    ///
    /// Creates a temporary instance at 48 kHz to cache parameter descriptors,
    /// so that [`param_index_by_name()`](Self::param_index_by_name) can scan
    /// names without allocating at query time.
    fn register(&mut self, descriptor: EffectDescriptor, factory: EffectFactory) {
        let temp = factory(48000.0);
        let mut descriptor = descriptor;
        descriptor.param_count = temp.effect_param_count();
        let param_descriptors = (0..temp.effect_param_count())
            .filter_map(|i| temp.effect_param_info(i))
            .collect();
        self.entries.push(RegistryEntry {
            descriptor,
            factory,
            param_descriptors,
        });
    }

    /// Returns descriptors for all registered effects.
    pub fn all_effects(&self) -> Vec<&EffectDescriptor> {
        self.entries.iter().map(|e| &e.descriptor).collect()
    }

    /// Returns descriptors for effects in a specific category.
    pub fn effects_in_category(&self, category: EffectCategory) -> Vec<&EffectDescriptor> {
        self.entries
            .iter()
            .filter(|e| e.descriptor.category == category)
            .map(|e| &e.descriptor)
            .collect()
    }

    /// Get a descriptor by effect ID.
    pub fn get(&self, id: &str) -> Option<&EffectDescriptor> {
        self.entries
            .iter()
            .find(|e| e.descriptor.id == id)
            .map(|e| &e.descriptor)
    }

    /// Look up an effect descriptor by ID.
    ///
    /// Alias for [`get()`](Self::get) — provides semantically explicit access
    /// to the full descriptor including `short_name` and other metadata.
    pub fn descriptor(&self, id: &str) -> Option<&EffectDescriptor> {
        self.get(id)
    }

    /// Create an effect instance by ID.
    ///
    /// Returns `None` if the effect ID is not found. The returned effect
    /// supports both audio processing (via `Effect`) and parameter access
    /// (via `EffectWithParams`).
    pub fn create(&self, id: &str, sample_rate: f32) -> Option<Box<dyn EffectWithParams + Send>> {
        self.entries
            .iter()
            .find(|e| e.descriptor.id == id)
            .map(|e| (e.factory)(sample_rate))
    }

    /// Find a parameter index by name for a given effect type.
    ///
    /// Matches the name, short name or string ID, ignoring case, spaces,
    /// dashes and underscores ([`ParamDescriptor::matches_key`]), so
    /// `"room_size"`, `"Room Size"` and `"Room"` all find the reverb's Room
    /// Size. Scans cached parameter descriptors — no allocation required.
    /// Returns `None` if the effect type or parameter name is not found.
    pub fn param_index_by_name(&self, effect_id: &str, param_name: &str) -> Option<usize> {
        let entry = self.entries.iter().find(|e| e.descriptor.id == effect_id)?;
        entry
            .param_descriptors
            .iter()
            .position(|desc| desc.matches_key(param_name))
    }

    /// Returns the number of registered effects.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns true if no effects are registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Default effect chain in signal-flow order (gain stage → dynamics → EQ → modulation → time → reverb).
    ///
    /// A suggested 15-effect pedalboard; the ordering reflects standard guitar
    /// pedalboard convention. No front end currently builds its starting chain
    /// from this list (only the registry tests call it).
    ///
    /// The other registered effects are left out, for example:
    /// - `limiter` — typically a mastering/bus effect, not a pedalboard staple
    /// - `bitcrusher` — niche lo-fi effect, not part of a standard signal chain
    /// - `ringmod` — experimental/sound-design effect
    /// - `stage` — stereo imaging utility, applied globally rather than per-chain
    pub fn default_chain_ids(&self) -> &'static [&'static str] {
        &[
            "preamp",     // Utility — gain stage
            "distortion", // Distortion
            "compressor", // Dynamics
            "gate",       // Dynamics
            "eq",         // Filter — tone shaping
            "wah",        // Filter — sweep
            "chorus",     // Modulation
            "flanger",    // Modulation
            "phaser",     // Modulation
            "tremolo",    // Modulation
            "delay",      // Time-based
            "filter",     // Filter — synth-style
            "vibrato",    // Modulation
            "tape",       // Distortion — saturation
            "reverb",     // Time-based — last
        ]
    }
}

// EffectWithParams trait + blanket impl are in sonido-core::effect_with_params.
// Re-exported above via `pub use sonido_core::EffectWithParams;`.

#[cfg(test)]
mod tests {
    // The test harness links std whatever the crate's features are.
    extern crate std;

    use super::*;
    use std::{format, string::String};

    #[test]
    fn test_registry_creation() {
        let registry = EffectRegistry::new();
        assert_eq!(registry.len(), 36);
    }

    #[test]
    fn test_all_effects() {
        let registry = EffectRegistry::new();
        let effects = registry.all_effects();
        assert_eq!(effects.len(), 36);
    }

    /// Every parameter's `ParamId` is unique across all effects: it is a
    /// parameter's identity to hosts (automation, saved state).
    #[test]
    fn param_ids_are_unique_across_effects() {
        let registry = EffectRegistry::new();
        let mut seen: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
        for (id, _) in EFFECT_UIDS {
            let effect = registry.create(id, 48_000.0).unwrap();
            for i in 0..effect.effect_param_count() {
                let pid = effect.effect_param_info(i).unwrap().id.0;
                if let Some(other) = seen.insert(pid, format!("{id}[{i}]")) {
                    panic!("ParamId({pid}) is both {other} and {id}[{i}]");
                }
            }
        }
    }

    #[test]
    fn uid_table_is_total_and_unique() {
        let registry = EffectRegistry::new();

        // Every registered effect has exactly one UID, and it round-trips.
        for desc in registry.all_effects() {
            let uid = effect_uid(desc.id)
                .unwrap_or_else(|| panic!("'{}' missing from EFFECT_UIDS", desc.id));
            assert_eq!(
                effect_by_uid(uid),
                Some(desc.id),
                "UID {uid} does not round-trip back to '{}'",
                desc.id
            );
        }

        // No stray UID entries beyond the registered set, and UID 0 is reserved.
        assert_eq!(EFFECT_UIDS.len(), registry.all_effects().len());
        assert!(
            EFFECT_UIDS.iter().all(|(_, uid)| *uid != 0),
            "UID 0 is reserved"
        );

        // All UIDs are distinct.
        let mut uids: Vec<u16> = EFFECT_UIDS.iter().map(|(_, u)| *u).collect();
        uids.sort_unstable();
        let unique = uids.len();
        uids.dedup();
        assert_eq!(uids.len(), unique, "duplicate UID in EFFECT_UIDS");

        // Every jam effect resolves to a UID (the jam is stored by UID).
        for id in JAM_EFFECT_IDS {
            assert!(effect_uid(id).is_some(), "jam effect '{id}' has no UID");
        }
    }

    #[test]
    fn test_get_effect() {
        let registry = EffectRegistry::new();

        let distortion = registry.get("distortion");
        assert!(distortion.is_some());
        assert_eq!(distortion.unwrap().name, "Distortion");

        let nonexistent = registry.get("nonexistent");
        assert!(nonexistent.is_none());
    }

    #[test]
    fn test_create_effect() {
        let registry = EffectRegistry::new();

        let effect = registry.create("distortion", 48000.0);
        assert!(effect.is_some());

        let mut effect = effect.unwrap();
        let output = effect.process(0.5);
        assert!(output.is_finite());
    }

    #[test]
    fn test_effects_by_category() {
        let registry = EffectRegistry::new();

        let modulation = registry.effects_in_category(EffectCategory::Modulation);
        assert_eq!(modulation.len(), 9); // Chorus, Flanger, Phaser, Vibrato, Tremolo, RingMod, PitchShift, Texture, TimeStretch

        let dynamics = registry.effects_in_category(EffectCategory::Dynamics);
        assert_eq!(dynamics.len(), 6); // Compressor, Gate, Limiter, Deesser, MultibandComp, TransientShaper

        let distortion = registry.effects_in_category(EffectCategory::Distortion);
        assert_eq!(distortion.len(), 6); // Distortion, Tape, Bitcrusher, Amp, Cabinet, Glitch

        let time_based = registry.effects_in_category(EffectCategory::TimeBased);
        assert_eq!(time_based.len(), 7); // Delay, Reverb, Looper, Drone, PlateReverb, SpringReverb, HarmonicHabitat

        let filter = registry.effects_in_category(EffectCategory::Filter);
        assert_eq!(filter.len(), 4); // Filter, Wah, ParametricEQ, ShelvingEQ

        let utility = registry.effects_in_category(EffectCategory::Utility);
        assert_eq!(utility.len(), 4); // Preamp, Stage, StereoWidener, Tuner
    }

    #[test]
    fn test_category_names() {
        assert_eq!(EffectCategory::Dynamics.name(), "Dynamics");
        assert_eq!(EffectCategory::Modulation.name(), "Modulation");
    }

    #[test]
    fn test_effect_descriptor() {
        let registry = EffectRegistry::new();

        let reverb = registry.get("reverb").unwrap();
        assert_eq!(reverb.id, "reverb");
        assert_eq!(reverb.name, "Reverb");
        assert_eq!(reverb.short_name, "VERB");
        assert_eq!(reverb.category, EffectCategory::TimeBased);
        assert_eq!(reverb.param_count, 8);
    }

    #[test]
    fn test_descriptor_lookup() {
        let registry = EffectRegistry::new();
        let dist = registry.descriptor("distortion").unwrap();
        assert_eq!(dist.short_name, "DIST");
        let comp = registry.descriptor("compressor").unwrap();
        assert_eq!(comp.short_name, "COMP");
        assert!(registry.descriptor("nonexistent").is_none());
    }

    #[test]
    fn test_all_effects_have_short_names() {
        let registry = EffectRegistry::new();
        for desc in registry.all_effects() {
            assert!(
                !desc.short_name.is_empty(),
                "Effect {} has empty short_name",
                desc.id
            );
        }
    }

    #[test]
    fn test_all_effects_can_be_created() {
        let registry = EffectRegistry::new();

        for descriptor in registry.all_effects() {
            let effect = registry.create(descriptor.id, 48000.0);
            assert!(
                effect.is_some(),
                "Failed to create effect: {}",
                descriptor.id
            );

            let mut effect = effect.unwrap();
            let output = effect.process(0.5);
            assert!(
                output.is_finite(),
                "Effect {} produced non-finite output",
                descriptor.id
            );
        }
    }

    #[test]
    fn param_count_matches_implementation() {
        let registry = EffectRegistry::new();
        for descriptor in registry.all_effects() {
            let effect = registry.create(descriptor.id, 48000.0).unwrap();
            assert_eq!(
                descriptor.param_count,
                effect.effect_param_count(),
                "EffectDescriptor.param_count ({}) != ParameterInfo::param_count() ({}) for '{}'",
                descriptor.param_count,
                effect.effect_param_count(),
                descriptor.id,
            );
        }
    }

    /// Roundtrip test: create every registered effect, process an impulse followed
    /// by 1023 silence samples, verify all outputs are finite. Catches registration
    /// mismatches, uninitialized state, and NaN/inf propagation.
    #[test]
    fn all_registered_effects_process_finite_output() {
        let registry = EffectRegistry::new();
        for descriptor in registry.all_effects() {
            let id = descriptor.id;
            let mut effect = registry
                .create(id, 48000.0)
                .unwrap_or_else(|| panic!("Failed to create {id}"));

            // Impulse
            let out = effect.process(1.0);
            assert!(out.is_finite(), "{id}: non-finite output on impulse");

            // Silence tail — exposes feedback blowup and denormal issues
            for i in 0..1023 {
                let out = effect.process(0.0);
                assert!(
                    out.is_finite(),
                    "{id}: non-finite output on silence sample {i}"
                );
            }

            // Also verify stereo path
            let (l, r) = effect.process_stereo(1.0, 1.0);
            assert!(l.is_finite(), "{id}: non-finite left on stereo impulse");
            assert!(r.is_finite(), "{id}: non-finite right on stereo impulse");

            for i in 0..1023 {
                let (l, r) = effect.process_stereo(0.0, 0.0);
                assert!(
                    l.is_finite() && r.is_finite(),
                    "{id}: non-finite stereo output on silence sample {i}"
                );
            }
        }
    }
}
