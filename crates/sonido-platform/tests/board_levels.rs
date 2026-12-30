//! Pedalboard levels, measured.
//!
//! The pedalboard's pedals have two knobs each and no level knob, so the
//! board holds the level itself (`sonido_platform::board`): in every toggle
//! position, wherever its two knobs are, a pedal plays at the loudness of the
//! dry guitar. Loudness is integrated LUFS (ITU-R BS.1770-4) against the test
//! guitar at the level contract's nominal −20 dBFS peaks, in the steady
//! state.
//!
//! The quick tests here check a few knob settings per position and the
//! loudest stack. The thorough ones are `#[ignore]`d because they take
//! minutes unoptimized; run them, and print the tables the pedalboard's
//! documentation quotes, with
//!
//! ```sh
//! cargo test -p sonido-platform --release --test board_levels -- --ignored --nocapture
//! ```

#[allow(dead_code)]
#[path = "common/board_measure.rs"]
mod measure;

use measure::{SR, amplitude, db, gain_db, guitars, loudness, play, point, solo};
use sonido_core::level::NOMINAL_PEAK_DBFS;
use sonido_platform::board::{COLUMNS, DIRT, EFFECTS, MOTION, Panel, SPACE};

/// How far from the dry guitar's loudness a position may sit, in dB.
const TOLERANCE_DB: f32 = 1.5;

/// Check every position at each pair of `settings` (lower knob, top knob);
/// returns the failures and the largest error seen per position.
fn check(settings: &[(f32, f32)]) -> (Vec<String>, Vec<(String, f32)>) {
    let guitars = guitars(NOMINAL_PEAK_DBFS);
    let mut failures = Vec::new();
    let mut worst = Vec::new();
    for (c, column) in COLUMNS.iter().enumerate() {
        for (p, position) in column.iter().enumerate() {
            let mut largest = 0.0f32;
            for &(lower, upper) in settings {
                // The motion pedal is off with its lower knob fully left.
                let lower = if lower == 0.0 {
                    point(c, true, 0)
                } else {
                    lower
                };
                let error = measure::position_gain_db(&guitars, c, p, lower, upper);
                if error.abs() > TOLERANCE_DB {
                    failures.push(format!(
                        "{}: {error:+.1} dB with the lower knob at {lower:.3} and the top knob at {upper:.3}",
                        position.name
                    ));
                }
                largest = largest.max(error.abs());
            }
            worst.push((position.name.to_string(), largest));
        }
    }
    (failures, worst)
}

/// A few settings per position: noon, two spots between the trim's measured
/// points, and both knobs fully right.
#[test]
fn every_position_plays_at_the_dry_guitars_level() {
    let (failures, _) = check(&[(0.5, 0.5), (0.125, 0.625), (0.875, 0.375), (1.0, 1.0)]);
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every position over a 9 × 9 grid of both knobs: the trim's 25 measured
/// points and everything halfway between them.
#[test]
#[ignore = "minutes unoptimized; run with --release"]
fn every_position_plays_at_the_dry_guitars_level_everywhere() {
    let steps: Vec<f32> = (0..=8).map(|i| i as f32 / 8.0).collect();
    let settings: Vec<(f32, f32)> = steps
        .iter()
        .flat_map(|&l| steps.iter().map(move |&u| (l, u)))
        .collect();
    let (failures, worst) = check(&settings);
    println!("Largest level error over the 9 x 9 grid:");
    for (name, error) in worst {
        println!("  {name:>18}: {error:.1} dB");
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The loudest stack with a hot guitar: palm mutes peaking at −8 dBFS (12 dB
/// over nominal: hot humbuckers played hard) through the phaser, which rings
/// the highest, with the dirt and the space on. The converter clips at
/// 0 dBFS.
#[test]
fn a_hot_guitar_through_a_full_board_does_not_clip() {
    let hot = guitars(-8.0);
    for dirt in 0..3 {
        let panel = Panel {
            toggles: [dirt, 1, 1],
            ..Panel::NOON
        };
        let played = play(&panel, &hot[2].1);
        assert!(
            played.peak_dbfs < -1.0,
            "{} into the phaser into the delay and plate peaks at {:+.1} dBFS",
            COLUMNS[DIRT][usize::from(dirt)].name,
            played.peak_dbfs
        );
    }
}

/// Every one of the 27 boards with each test guitar. At the nominal level
/// with every knob fully right there is 6 dB of headroom. A guitar 12 dB
/// hotter reaches the effects' own soft limiters (their knee is at
/// −0.9 dBFS) on the loudest boards, and never the converter's hard clip at
/// 0 dBFS.
#[test]
#[ignore = "minutes unoptimized; run with --release"]
fn no_board_clips() {
    for (peak_in, knobs, ceiling) in [
        (NOMINAL_PEAK_DBFS, 1.0f32, -6.0f32),
        (-8.0, 0.5, -0.5),
        (-8.0, 1.0, -0.5),
    ] {
        let guitars = guitars(peak_in);
        let mut loudest = (f32::MIN, String::new());
        for dirt in 0..3u8 {
            for motion in 0..3u8 {
                for space in 0..3u8 {
                    let panel = Panel {
                        toggles: [dirt, motion, space],
                        upper: [knobs; 3],
                        lower: [knobs; 3],
                        dirt_on: true,
                        space_on: true,
                    };
                    for (guitar, signal) in &guitars {
                        let peak = play(&panel, signal).peak_dbfs;
                        if peak > loudest.0 {
                            loudest = (
                                peak,
                                format!(
                                    "{} + {} + {}, {guitar}",
                                    COLUMNS[DIRT][usize::from(dirt)].name,
                                    COLUMNS[MOTION][usize::from(motion)].name,
                                    COLUMNS[SPACE][usize::from(space)].name
                                ),
                            );
                        }
                    }
                }
            }
        }
        println!(
            "Highest output peak of any board, {peak_in:+.0} dBFS in, every knob at {knobs}: {:+.1} dBFS ({})",
            loudest.0, loudest.1
        );
        assert!(
            loudest.0 < ceiling,
            "{} peaks at {:+.1} dBFS with {peak_in:+.0} dBFS in and every knob at {knobs}",
            loudest.1,
            loudest.0
        );
    }
}

/// White noise at `rms_dbfs`, a stand-in for the hiss ahead of the pedal.
fn hiss(rms_dbfs: f32) -> Vec<f32> {
    let mut state = 0x1234_5678u32;
    let amp = amplitude(rms_dbfs) * 3f32.sqrt();
    (0..(measure::SECONDS * SR) as usize)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            amp * (state as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect()
}

fn rms_db(x: &[f32]) -> f32 {
    db((x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt())
}

/// The seconds a plate's tail takes to fall 60 dB after the guitar stops,
/// from a straight line through its decay between −5 and −35 dB.
fn plate_rt60(length_knob: f32) -> f32 {
    let mut board = measure::board();
    board.set_panel(&Panel {
        lower: [0.5, 0.0, 1.0],
        ..solo(SPACE, 2, 1.0, length_knob)
    });
    let burst = hiss(-20.0);
    let mut energy = Vec::new();
    let window = (0.05 * SR) as usize;
    let mut feed = |board: &mut sonido_platform::board::Board, input: &[f32], keep: bool| {
        for chunk in input.chunks(window) {
            let mut sum = 0.0f32;
            for block in chunk.chunks(32) {
                let (mut l, mut r) = (block.to_vec(), block.to_vec());
                board.process(&mut l, &mut r);
                sum += l.iter().zip(&r).map(|(a, b)| a * a + b * b).sum::<f32>();
            }
            if keep {
                energy.push(10.0 * (sum / chunk.len() as f32).max(1e-20).log10());
            }
        }
    };
    feed(&mut board, &burst[..(1.0 * SR) as usize], false);
    feed(&mut board, &vec![0.0; (16.0 * SR) as usize], true);
    let start = energy[0];
    let at = |drop: f32| {
        energy
            .iter()
            .position(|e| *e < start - drop)
            .unwrap_or(energy.len()) as f32
            * 0.05
    };
    (at(35.0) - at(5.0)) * 2.0
}

/// Prints the numbers the pedalboard's documentation quotes. Nothing here
/// can fail; the tests above hold the limits.
#[test]
#[ignore = "prints the documentation's tables; run with --release --nocapture"]
fn report() {
    // ── What each knob does ──
    println!("\nWhat each knob sets (fully left / noon / fully right):");
    for column in &COLUMNS {
        for position in column {
            println!("  {}", position.name);
            for pedal in position.pedals {
                let effect = measure::registry_effect(EFFECTS[pedal.effect]);
                for (knob, sweeps) in [(position.lower, pedal.lower), (position.upper, pedal.upper)]
                {
                    for sweep in sweeps {
                        let desc = effect.effect_param_info(usize::from(sweep.param)).unwrap();
                        println!(
                            "    {knob:<12} {:>12} {:<14} {:>8.2} / {:>8.2} / {:>8.2}",
                            EFFECTS[pedal.effect],
                            desc.name,
                            sweep.at(0.0),
                            sweep.at(0.5),
                            sweep.at(1.0)
                        );
                    }
                }
            }
        }
    }

    // ── Level against pickups and playing ──
    println!("\nLevel against the dry guitar at noon / noon, dB (output peak, dBFS):");
    println!("  columns: strum, single notes, palm mutes; each at -32, -20 and -8 dBFS peaks");
    for (c, column) in COLUMNS.iter().enumerate() {
        for (p, position) in column.iter().enumerate() {
            let mut row = format!("  {:>18}", position.name);
            for g in 0..3 {
                for peak in [-32.0f32, NOMINAL_PEAK_DBFS, -8.0] {
                    let guitar = &guitars(peak)[g].1;
                    let played = play(&solo(c, p, 0.5, 0.5), guitar);
                    row.push_str(&format!(
                        " | {:+5.1} ({:+5.1})",
                        loudness(&played.out) - loudness(guitar),
                        played.peak_dbfs
                    ));
                }
            }
            println!("{row}");
        }
    }

    // ── The dirt across its lower knob, by pickup ──
    println!("\nDirt level against the dry strum along the lower knob (top knob at noon), dB:");
    for (p, position) in COLUMNS[DIRT].iter().enumerate() {
        for peak in [-32.0f32, NOMINAL_PEAK_DBFS, -8.0] {
            let guitar = &guitars(peak)[0].1;
            let row: Vec<String> = [0.0f32, 0.25, 0.5, 0.75, 1.0]
                .iter()
                .map(|&lower| format!("{:+5.1}", gain_db(&solo(DIRT, p, lower, 0.5), guitar)))
                .collect();
            println!(
                "  {:>12} at {peak:+.0} dBFS: {}",
                position.name,
                row.join(" ")
            );
        }
    }

    // ── How squared-off the distortion is ──
    println!(
        "\nDistortion, crest factor of the output (the dry strum's is {:.1} dB):",
        {
            let g = &guitars(NOMINAL_PEAK_DBFS)[0].1;
            NOMINAL_PEAK_DBFS - rms_db(g)
        }
    );
    for lower in [0.0f32, 0.5, 1.0] {
        let played = play(&solo(DIRT, 0, lower, 0.5), &guitars(NOMINAL_PEAK_DBFS)[0].1);
        println!(
            "  drive knob at {lower}: {:.1} dB",
            played.peak_dbfs - rms_db(&played.out)
        );
    }

    // ── Hiss ──
    println!("\nHiss: gain on white noise at -80 dBFS RMS with no guitar, dB:");
    let noise = hiss(-80.0);
    for (p, position) in COLUMNS[DIRT].iter().enumerate() {
        let row: Vec<String> = [0.0f32, 0.5, 1.0]
            .iter()
            .map(|&lower| {
                let out = play(&solo(DIRT, p, lower, 0.5), &noise).out;
                format!("{:+5.1}", rms_db(&out) - rms_db(&noise))
            })
            .collect();
        println!(
            "  {:>12}, lower knob left / noon / right: {}",
            position.name,
            row.join(" ")
        );
    }
    let stack = Panel {
        lower: [1.0, 0.5, 0.5],
        toggles: [0, 0, 1],
        ..Panel::NOON
    };
    let out = play(&stack, &noise).out;
    println!(
        "  full drive into chorus, delay and plate at noon: {:+.1}",
        rms_db(&out) - rms_db(&noise)
    );

    // ── The plate's length ──
    println!("\nPlate reverb, seconds to fall 60 dB (length knob left / noon / right):");
    println!(
        "  {:.1} / {:.1} / {:.1}",
        plate_rt60(0.0),
        plate_rt60(0.5),
        plate_rt60(1.0)
    );

    // ── The delay's repeats ──
    println!("\nDelay, echoes louder than 40 dB under the first (time knob left / noon / right):");
    let delay = &COLUMNS[SPACE][0].pedals[0];
    let echoes: Vec<String> = [0.0f32, 0.5, 1.0]
        .iter()
        .map(|&knob| {
            let feedback = delay.upper[1].at(knob) / 100.0;
            let n = if feedback > 0.0 {
                (-40.0 / db(feedback)).floor() as i32 + 1
            } else {
                1
            };
            format!("{:.0} ms x {n}", delay.upper[0].at(knob))
        })
        .collect();
    println!("  {}", echoes.join(" / "));
}
