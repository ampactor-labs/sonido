//! Hothouse 6-knob mapping: which physical knob controls which parameter
//! ([`knob_map`]), and how its travel sweeps that parameter for a guitar
//! ([`knob_to_param`]).
//!
//! Maps are keyed by effect registry ID (e.g., `"distortion"`, `"reverb"`).
//! Used by the pedal firmware and `EffectSlot` in sonido-daisy, the pedal
//! guide in sonido-rigs, and host-side test harnesses.

use crate::param_map::interpolate_scaled;
use sonido_core::{ParamDescriptor, ParamFlags};

/// Sentinel for unmapped knob positions.
pub const NULL_KNOB: u8 = 0xFF;

/// Returns the 6-knob-to-param-index mapping for a named effect.
///
/// Returns `None` if the effect has no hardware mapping.
///
/// The Hothouse's knobs are two rows: K1 K2 K3 on top, K4 K5 K6 below. One
/// rule on every page of the pedal, for muscle memory:
///
/// - **Top row, levels and extras.** K1 a secondary control (stages,
///   voices, ping-pong, pre-delay, …), K2 the wet/dry mix, and K3 (top right)
///   always a volume: the effect's output level here, the master volume on
///   the jam's setup page and in the factory rigs.
/// - **Bottom row, the sound.** K4 K5 K6 the three controls that shape the
///   effect most (drive · tone · shape, rate · depth · feedback, size · decay
///   · damping, …).
pub fn knob_map(effect_id: &str) -> Option<[u8; 6]> {
    const N: u8 = NULL_KNOB;
    match effect_id {
        //                    K1  K2  K3 | K4  K5  K6
        "distortion" => Some([5, 4, 2, 0, 1, 3]), // dynamics mix out | drive tone shape
        "bitcrusher" => Some([N, 3, 4, 0, 1, 2]), // — mix out | crush downsample jitter
        "filter" => Some([N, N, 2, 0, 1, 3]),     // — — out | cutoff resonance type
        "ringmod" => Some([N, 3, 4, 0, 1, 2]),    // — mix out | frequency depth waveform
        "chorus" => Some([3, 2, 8, 0, 1, 4]),     // voices mix out | rate depth feedback
        "phaser" => Some([2, 4, 9, 0, 1, 3]),     // stages mix out | rate depth feedback
        "delay" => Some([3, 2, 9, 0, 1, 4]),      // ping-pong mix out | time feedback tone
        "reverb" => Some([3, 4, 7, 0, 1, 2]),     // pre-delay mix out | size decay damping
        "plate_reverb" => Some([2, 6, 7, 5, 0, 1]), // pre-delay mix out | size decay damping
        "flanger" => Some([4, 3, 7, 0, 1, 2]),    // through-zero mix out | rate depth feedback
        "tremolo" => Some([3, N, 6, 0, 1, 2]),    // spread — out | rate depth waveform
        "vibrato" => Some([N, 1, 2, 0, N, N]),    // — mix out | depth — —
        "tape" => Some([4, 5, 9, 0, 1, 2]),       // wow flutter out | drive saturation rolloff
        "compressor" => Some([3, 10, 4, 0, 1, 2]), // release mix makeup | threshold ratio attack
        "wah" => Some([3, N, 4, 0, 1, 2]),        // mode — out | frequency resonance sensitivity
        "looper" => Some([3, 4, 5, 0, 1, 2]),     // reverse mix out | mode feedback half-speed
        _ => None,
    }
}

/// A knob's own ends, `(fully left, fully right)`, where the parameter's
/// whole range is not what a guitar wants under the hand. `None`: the
/// descriptor's `(min, max)`.
///
/// This voices the hardware travel only; the descriptor keeps its range for
/// plugins, rigs and the CLI. The ends may run backwards (fully left above
/// fully right) so that turning a knob up always means more of the effect.
/// Each pair must hold the parameter's default (`sweeps_hold_their_defaults`).
fn knob_ends(effect_id: &str, param_idx: usize) -> Option<(f32, f32)> {
    match (effect_id, param_idx) {
        // Drive: below 10 dB a guitar never reaches the clipper, and the
        // knob was a clean boost for its first quarter.
        ("distortion", 0) => Some((10.0, 40.0)),
        // Bit depth, turned round: up crushes more. Above 12 bits nothing is
        // heard; below 5 a guitar at instrument level never crosses the first
        // quantization step, and the output is silence.
        ("bitcrusher", 0) => Some((12.0, 5.0)),
        // Downsample: past 32 (a 1.5 kHz sample rate) only noise is left.
        ("bitcrusher", 1) => Some((1.0, 32.0)),
        // Cutoff: below 150 Hz a resonant low-pass on guitar is silence, and
        // above 8 kHz a guitar has nothing left to filter.
        ("filter", 0) => Some((150.0, 8000.0)),
        // Resonance: from flat (Q 0.7) to a whistle; Q 20 only rang.
        ("filter", 1) => Some((0.7, 12.0)),
        // Rate: up to a rotary speaker's fast speed; 10 Hz was seasick.
        ("chorus", 0) => Some((0.1, 7.0)),
        // Time: below 30 ms echoes are a comb filter, not repeats.
        ("delay", 0) => Some((30.0, 2000.0)),
        // Tone of the repeats: from dub-dark to clear. Below 600 Hz they
        // vanished after one repeat; above 14 kHz nothing changes.
        ("delay", 4) => Some((600.0, 14_000.0)),
        // Damping: the ends were a tail with no top at all and one that
        // never darkens; both reverbs map damping the same way.
        ("reverb", 2) | ("plate_reverb", 1) => Some((10.0, 85.0)),
        _ => None,
    }
}

/// The parameter values at a knob's fully left, home and fully right
/// positions.
fn sweep(effect_id: &str, param_idx: usize, desc: &ParamDescriptor) -> (f32, f32, f32) {
    let (left, right) = knob_ends(effect_id, param_idx).unwrap_or((desc.min, desc.max));
    let (lo, hi) = if left <= right {
        (left, right)
    } else {
        (right, left)
    };
    (left, desc.default.clamp(lo, hi), right)
}

/// Where a knob selects its parameter's default, the effect's voiced sweet
/// spot: noon (0.5), or the end of the travel (0.0 or 1.0) when the default
/// is an end of the knob's sweep.
///
/// A freshly picked jam effect starts with every parameter at its default;
/// this is where each knob would have to point to agree with it.
pub fn knob_home(effect_id: &str, param_idx: usize, desc: &ParamDescriptor) -> f32 {
    let (left, home, right) = sweep(effect_id, param_idx, desc);
    if home == left {
        0.0
    } else if home == right {
        1.0
    } else {
        0.5
    }
}

/// Normalized knob → native param value, voiced for the pedal.
///
/// The knob sweeps the parameter between its ends (`knob_ends`, else the
/// descriptor's range) along the descriptor's scale:
///
/// - **Noon is the default**, the effect's voiced sweet spot, level-matched
///   by `sonido_core::level`: the left half of the travel runs from the left
///   end to the default, the right half from the default to the right end.
/// - **A default at an end of the sweep uses the whole travel**: a mix voiced
///   fully wet, a feedback voiced off. (Holding such a knob to "noon is the
///   default" left half its travel doing nothing.) Its sweet spot is that end
///   ([`knob_home`]).
/// - **STEPPED** parameters round to whole steps; one whose default is an end
///   (a waveshape, a filter type) gets one equal zone per option.
///
/// # Parameters
///
/// - `effect_id`: Registry ID (e.g., `"distortion"`, `"delay"`).
/// - `param_idx`: Parameter index within the effect.
/// - `desc`: Parameter descriptor with scale, default, range and flags.
/// - `normalized`: ADC reading normalized to 0.0–1.0.
pub fn knob_to_param(
    effect_id: &str,
    param_idx: usize,
    desc: &ParamDescriptor,
    normalized: f32,
) -> f32 {
    let (left, home, right) = sweep(effect_id, param_idx, desc);
    let x = normalized.clamp(0.0, 1.0);
    let stepped = desc.flags.contains(ParamFlags::STEPPED);
    let value = if home == left || home == right {
        if stepped {
            // One equal zone per option, in order.
            let last = libm::fabsf(right - left);
            let zone = libm::floorf(x * (last + 1.0)).min(last);
            left + zone * if right >= left { 1.0 } else { -1.0 }
        } else {
            interpolate_scaled(left, right, x, desc.scale)
        }
    } else if x <= 0.5 {
        interpolate_scaled(left, home, x * 2.0, desc.scale)
    } else {
        interpolate_scaled(home, right, (x - 0.5) * 2.0, desc.scale)
    };
    if stepped { libm::roundf(value) } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonido_registry::{EFFECT_UIDS, EffectRegistry, JAM_EFFECT_IDS};

    /// Every knob of every mapped effect: (effect, knob 0–5, param, descriptor).
    fn each_knob(mut check: impl FnMut(&str, usize, usize, &ParamDescriptor)) {
        let registry = EffectRegistry::new();
        for (id, _) in EFFECT_UIDS {
            let Some(map) = knob_map(id) else { continue };
            let effect = registry.create(id, 48_000.0).unwrap();
            for (k, &idx) in map.iter().enumerate() {
                if idx != NULL_KNOB {
                    let idx = usize::from(idx);
                    let desc = effect
                        .effect_param_info(idx)
                        .unwrap_or_else(|| panic!("{id}: K{} maps a missing parameter", k + 1));
                    check(id, k, idx, &desc);
                }
            }
        }
    }

    #[test]
    fn all_pedal_effects_have_knob_map() {
        for id in JAM_EFFECT_IDS {
            assert!(knob_map(id).is_some(), "missing knob_map for {id}");
        }
    }

    /// K3 (top right) is always a level, and every effect's main control is
    /// on the bottom row.
    #[test]
    fn k3_is_the_level_and_the_sound_is_below() {
        let registry = EffectRegistry::new();
        for id in JAM_EFFECT_IDS {
            let map = knob_map(id).unwrap();
            let effect = registry.create(id, 48_000.0).unwrap();
            let k3 = effect.effect_param_info(usize::from(map[2])).unwrap();
            assert_eq!(k3.name, "Output", "{id}: K3 must be the output level");
            for k in 3..6 {
                assert_ne!(map[k], NULL_KNOB, "{id}: K{} must shape the sound", k + 1);
            }
        }
    }

    #[test]
    fn unknown_effect_returns_none() {
        assert!(knob_map("nonexistent").is_none());
    }

    /// A voiced sweep stays inside the descriptor's range and holds the
    /// default, so the sweet spot is always on the knob.
    #[test]
    fn sweeps_hold_their_defaults() {
        each_knob(|id, k, idx, desc| {
            let Some((left, right)) = knob_ends(id, idx) else {
                return;
            };
            let (lo, hi) = (left.min(right), left.max(right));
            assert!(
                desc.min <= lo && hi <= desc.max,
                "{id} K{}: {left}..{right} leaves {}..{}",
                k + 1,
                desc.min,
                desc.max
            );
            assert!(
                (lo..=hi).contains(&desc.default),
                "{id} K{}: {left}..{right} misses the default {}",
                k + 1,
                desc.default
            );
        });
    }

    /// The ends of the travel reach the sweep's ends, home selects the
    /// default, and the knob never turns back on itself.
    #[test]
    fn every_knob_sweeps_end_to_end_through_its_default() {
        each_knob(|id, k, idx, desc| {
            let (left, _, right) = sweep(id, idx, desc);
            let at = |x| knob_to_param(id, idx, desc, x);
            let tol = 1e-3 * (desc.max - desc.min).abs().max(1.0);
            let k = k + 1;
            assert!((at(0.0) - left).abs() <= tol, "{id} K{k}: left end");
            assert!((at(1.0) - right).abs() <= tol, "{id} K{k}: right end");
            let default = if desc.flags.contains(ParamFlags::STEPPED) {
                desc.default.round()
            } else {
                desc.default
            };
            let home = knob_home(id, idx, desc);
            assert!(
                (at(home) - default).abs() <= tol,
                "{id} K{k}: home {home} gives {}, default {default}",
                at(home)
            );
            let up = if right >= left { 1.0 } else { -1.0 };
            let mut prev = at(0.0);
            for step in 1..=200 {
                let v = at(step as f32 / 200.0);
                assert!((v - prev) * up >= -tol, "{id} K{k}: reverses at {step}/200");
                prev = v;
            }
        });
    }

    /// No knob idles: the longest stretch of travel that changes nothing is
    /// one option of a three-way selector (half the travel for a two-way
    /// switch), and none at all on a continuous control. (Noon-is-the-default
    /// alone left half of a knob dead when the default was an end of the
    /// range.)
    #[test]
    fn no_knob_has_a_dead_half() {
        each_knob(|id, k, idx, desc| {
            let allowed = if !desc.flags.contains(ParamFlags::STEPPED) {
                0.02
            } else if (desc.max - desc.min).abs() < 1.5 {
                0.51
            } else {
                0.34
            };
            let (mut flat, mut longest) = (0, 0);
            let mut prev = knob_to_param(id, idx, desc, 0.0);
            for step in 1..=400 {
                let v = knob_to_param(id, idx, desc, step as f32 / 400.0);
                flat = if v == prev { flat + 1 } else { 0 };
                longest = longest.max(flat);
                prev = v;
            }
            let longest = longest as f32 / 400.0;
            assert!(
                longest <= allowed,
                "{id} K{}: nothing happens for {longest} of the travel",
                k + 1
            );
        });
    }

    #[test]
    fn a_selector_gets_equal_zones() {
        // Waveshape, 0–3, default 0: four quarters.
        let registry = EffectRegistry::new();
        let fx = registry.create("distortion", 48_000.0).unwrap();
        let desc = fx.effect_param_info(3).unwrap();
        let at = |x| knob_to_param("distortion", 3, &desc, x);
        assert_eq!(
            [at(0.0), at(0.2), at(0.3), at(0.6), at(0.8), at(1.0)],
            [0.0, 0.0, 1.0, 2.0, 3.0, 3.0]
        );
    }

    #[test]
    fn bit_depth_crushes_more_as_it_turns_up() {
        let registry = EffectRegistry::new();
        let fx = registry.create("bitcrusher", 48_000.0).unwrap();
        let desc = fx.effect_param_info(0).unwrap();
        let at = |x| knob_to_param("bitcrusher", 0, &desc, x);
        assert_eq!([at(0.0), at(0.5), at(1.0)], [12.0, 8.0, 5.0]);
    }

    #[test]
    fn noon_is_the_default_inside_a_range() {
        let desc = ParamDescriptor::gain_db("Drive", "Drive", 0.0, 40.0, 8.0);
        let val = knob_to_param("nonexistent", 0, &desc, 0.5);
        assert!((val - 8.0).abs() < 0.1, "expected ~8, got {val}");
        assert_eq!(knob_home("nonexistent", 0, &desc), 0.5);
    }

    #[test]
    fn a_default_at_an_end_uses_the_whole_travel() {
        let desc = ParamDescriptor::custom("Mix", "Mix", 0.0, 100.0, 100.0);
        let at = |x| knob_to_param("nonexistent", 0, &desc, x);
        assert!((at(0.5) - 50.0).abs() < 0.01);
        assert!((at(1.0) - 100.0).abs() < 0.01);
        assert_eq!(knob_home("nonexistent", 0, &desc), 1.0);
    }
}
