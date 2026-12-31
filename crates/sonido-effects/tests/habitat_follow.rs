//! How the harmonic habitat's tail follows what a guitar plays.
//!
//! Every figure here comes from the effect's output: the same playing goes
//! through the habitat twice, fully wet, once with Harmonicity and Tracking
//! at 100 % and once with Harmonicity at 0 % (the plain reverb), and the two
//! tails are compared note by note. The guitar is the simulated one of
//! `sonido_analysis::signals`, clean, through the distortion and through the
//! chorus as the pedalboard sets them at noon.
//!
//! The quick tests run with `cargo test`. The tables that
//! `docs/EFFECTS_REFERENCE.md` quotes are printed by:
//!
//! ```sh
//! cargo test -p sonido-effects --release --test habitat_follow -- --ignored --nocapture
//! ```

use sonido_analysis::Fft;
use sonido_analysis::signals::{MUTE_S, NOTE_S, palm_mutes, picked_notes};
use sonido_registry::EffectRegistry;

const SR: f32 = 48_000.0;

fn midi_hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

fn hz_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn name(midi: i32) -> String {
    format!(
        "{}{}",
        NOTE_NAMES[midi.rem_euclid(12) as usize],
        midi / 12 - 1
    )
}

/// Add one strummed chord to `out` at `at` seconds: the strings 12 ms apart,
/// each a few cents off as on a real guitar, harmonics at 1/h up to 8 kHz
/// with a 2 ms attack and a decay that shortens with the harmonic.
fn strum(out: &mut [f32], at: f32, notes: &[i32]) {
    const CENTS: [f32; 6] = [3.0, -4.0, 2.0, -2.0, 5.0, -3.0];
    for (s, &note) in notes.iter().enumerate() {
        let f = midi_hz(note as f32 + CENTS[s % 6] / 100.0);
        let start = ((at + 0.012 * s as f32) * SR) as usize;
        for h in 1..=12 {
            let fh = f * h as f32;
            if fh > 8_000.0 {
                break;
            }
            let tau = 1.2 / (1.0 + 0.35 * (h as f32 - 1.0));
            for (i, v) in out.iter_mut().enumerate().skip(start) {
                let t = (i - start) as f32 / SR;
                *v += (t / 0.002).min(1.0) * (-t / tau).exp() / h as f32
                    * (std::f32::consts::TAU * fh * t).sin();
            }
        }
    }
}

fn normalize(signal: &mut [f32], peak_dbfs: f32) {
    let max = signal.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let k = 10f32.powf(peak_dbfs / 20.0) / max;
    for v in signal {
        *v *= k;
    }
}

/// A stretch of playing and the notes played in it.
struct Part {
    from: f32,
    to: f32,
    notes: Vec<i32>,
    /// Notes played shortly before, which the effect's memory is meant to
    /// keep ringing: they are not counted as strays.
    recent: Vec<i32>,
}

struct Playing {
    name: &'static str,
    signal: Vec<f32>,
    parts: Vec<Part>,
}

/// One chord, strummed once and left to ring for 2.5 seconds.
fn chord(name: &'static str, notes: &[i32]) -> Playing {
    let mut signal = vec![0.0; (2.5 * SR) as usize];
    strum(&mut signal, 0.0, notes);
    Playing {
        name,
        signal,
        parts: vec![Part {
            from: 0.0,
            to: 2.5,
            notes: notes.to_vec(),
            recent: Vec::new(),
        }],
    }
}

const E_MINOR: [i32; 6] = [40, 47, 52, 55, 59, 64];
const C_MAJOR: [i32; 5] = [48, 52, 55, 60, 64];
const G_MAJOR: [i32; 6] = [43, 47, 50, 55, 59, 67];
const D_MAJOR: [i32; 4] = [50, 57, 62, 66];

fn chords() -> Vec<Playing> {
    vec![
        chord("E open", &[40, 47, 52, 56, 59, 64]),
        chord("Em open", &E_MINOR),
        chord("A open", &[45, 52, 57, 61, 64]),
        chord("Am open", &[45, 52, 57, 60, 64]),
        chord("D open", &D_MAJOR),
        chord("Dm open", &[50, 57, 62, 65]),
        chord("G open", &G_MAJOR),
        chord("C open", &C_MAJOR),
        chord("F barre", &[41, 48, 53, 57, 60, 65]),
        chord("F#m barre", &[42, 49, 54, 57, 61, 66]),
        chord("Bm barre", &[47, 54, 59, 62, 66]),
        chord("Bb barre", &[46, 53, 58, 62, 65]),
    ]
}

/// Em, C, G, D, a chord every 1.2 seconds, twice round.
fn chord_changes() -> Playing {
    const EVERY: f32 = 1.2;
    let round: [&[i32]; 4] = [&E_MINOR, &C_MAJOR, &G_MAJOR, &D_MAJOR];
    let mut signal = vec![0.0; (8.0 * EVERY * SR) as usize];
    let mut parts = Vec::new();
    for k in 0..8 {
        // Each chord is cut where the next is strummed, as a fretting hand
        // does: only the reverb carries it on.
        let from = k as f32 * EVERY;
        let mut one = vec![0.0; (EVERY * SR) as usize];
        strum(&mut one, 0.0, round[k % 4]);
        let n = one.len();
        for (i, v) in one.iter_mut().enumerate() {
            *v *= (((n - i) as f32) / (0.01 * SR)).min(1.0);
        }
        let start = (from * SR) as usize;
        for (o, v) in signal[start..].iter_mut().zip(&one) {
            *o += v;
        }
        parts.push(Part {
            from,
            to: from + EVERY,
            notes: round[k % 4].to_vec(),
            recent: Vec::new(),
        });
    }
    Playing {
        name: "Em C G D",
        signal,
        parts,
    }
}

/// `picked_notes`: E minor pentatonic, E4 to E5, a note every 0.23 s.
fn line() -> Playing {
    const NOTES: [i32; 8] = [64, 67, 69, 71, 74, 76, 74, 71];
    let seconds = 16.0 * NOTE_S + 0.5;
    let signal = picked_notes(SR, seconds, 1.0);
    let parts = (0..16)
        .map(|k| Part {
            from: k as f32 * NOTE_S,
            to: (k + 1) as f32 * NOTE_S,
            notes: vec![NOTES[k % 8]],
            recent: NOTES.to_vec(),
        })
        .collect();
    Playing {
        name: "line E4-E5",
        signal,
        parts,
    }
}

/// `palm_mutes`: E2 and B2, a short hit every 0.27 s.
fn mutes() -> Playing {
    let seconds = 12.0 * MUTE_S + 0.5;
    Playing {
        name: "palm mutes E2+B2",
        signal: palm_mutes(SR, seconds, 1.0),
        parts: vec![Part {
            from: 0.0,
            to: 12.0 * MUTE_S,
            notes: vec![40, 47],
            recent: Vec::new(),
        }],
    }
}

fn held(name: &'static str, note: i32) -> Playing {
    let mut signal = vec![0.0; (3.0 * SR) as usize];
    strum(&mut signal, 0.0, &[note]);
    Playing {
        name,
        signal,
        parts: vec![Part {
            from: 0.0,
            to: 3.0,
            notes: vec![note],
            recent: Vec::new(),
        }],
    }
}

/// What the guitar goes through before the habitat.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    Nothing,
    /// The pedalboard's distortion with both knobs at noon.
    Distortion,
    /// The pedalboard's chorus with both knobs at noon.
    Chorus,
}

fn run(id: &str, params: &[(usize, f32)], input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut fx = EffectRegistry::new().create(id, SR).unwrap();
    for &(index, value) in params {
        fx.effect_set_param(index, value);
    }
    fx.reset();
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (l, r) in left.chunks_mut(32).zip(right.chunks_mut(32)) {
        fx.process_block_stereo_inplace(l, r);
    }
    (left, right)
}

/// The guitar at `peak_dbfs`, through `before`.
fn guitar(playing: &Playing, peak_dbfs: f32, before: Before) -> Vec<f32> {
    let mut signal = playing.signal.clone();
    normalize(&mut signal, peak_dbfs);
    match before {
        Before::Nothing => signal,
        Before::Distortion => run("distortion", &[(0, 30.0), (1, 1.5)], &signal).0,
        Before::Chorus => run("chorus", &[(2, 50.0), (1, 60.0), (0, 0.8)], &signal).0,
    }
}

/// The habitat's tail alone (fully wet, left channel), as the pedalboard
/// sets it, with `harmonicity` percent of harmony.
fn tail(input: &[f32], harmonicity: f32) -> Vec<f32> {
    run(
        "harmonic_habitat",
        &[(1, 72.0), (4, harmonicity), (5, 100.0), (9, 100.0)],
        input,
    )
    .0
}

/// The energy of `x` at each semitone (index = MIDI note), 60 Hz to 5 kHz.
fn by_semitone(x: &[f32]) -> [f64; 128] {
    let size = x.len().next_power_of_two().max(1 << 15);
    let n = x.len() as f32;
    let windowed: Vec<f32> = x
        .iter()
        .enumerate()
        .map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n).cos()))
        .collect();
    let spectrum = Fft::new(size).forward(&windowed);
    let mut energy = [0.0f64; 128];
    for (k, bin) in spectrum.iter().enumerate() {
        let hz = k as f32 * SR / size as f32;
        if (60.0..5_000.0).contains(&hz) {
            energy[hz_midi(hz).round() as usize] += f64::from(bin.norm_sqr());
        }
    }
    energy
}

fn db(ratio: f64) -> f32 {
    (10.0 * ratio.max(1e-30).log10()) as f32
}

/// What the harmony did to the tail over one stretch of playing, against
/// the plain reverb.
struct Lift {
    /// The change at each played note's fundamental, dB.
    played: Vec<f32>,
    /// The change of what is on no note of the chord (nor of `recent`),
    /// among the notes within 25 dB of the plain tail's loudest, dB.
    rest: f32,
    /// The note outside the chord (and outside `recent`) that came up most,
    /// among those within 25 dB of the plain tail's loudest note, and its
    /// change in dB.
    stray: Option<(i32, f32)>,
    /// The whole tail's level, dB.
    level: f32,
}

fn lift(full: &[f32], plain: &[f32], part: &Part, skip: f32) -> Lift {
    let from = ((part.from + skip) * SR) as usize;
    let to = ((part.to * SR) as usize).min(full.len());
    let with = by_semitone(&full[from..to]);
    let without = by_semitone(&plain[from..to]);
    let among = |notes: &[i32], m: usize| notes.iter().any(|n| (n - m as i32) % 12 == 0);
    let loudest = without.iter().fold(0.0f64, |a, &b| a.max(b));
    let mut stray: Option<(i32, f32)> = None;
    let (mut rest_with, mut rest_without) = (0.0, 0.0);
    for m in 0..128 {
        if among(&part.notes, m) {
            continue;
        }
        if among(&part.recent, m) || without[m] < loudest * 0.003_16 {
            continue;
        }
        rest_with += with[m];
        rest_without += without[m];
        let change = db(with[m] / without[m]);
        if stray.is_none_or(|(_, most)| change > most) {
            stray = Some((m as i32, change));
        }
    }
    Lift {
        played: part
            .notes
            .iter()
            .map(|&n| db(with[n as usize] / without[n as usize]))
            .collect(),
        rest: if rest_without > 0.0 {
            db(rest_with / rest_without)
        } else {
            f32::NAN
        },
        stray,
        level: db(with.iter().sum::<f64>() / without.iter().sum::<f64>()),
    }
}

/// Milliseconds from the start of `part` until the played notes (their first
/// four harmonics) stand out from the rest of the tail by half of what they
/// do in the end, in decibels. Measured in 170 ms windows every 10 ms, so
/// it reads up to 85 ms early. `None` if they end up less than 1 dB out.
fn half_lift_ms(full: &[f32], plain: &[f32], part: &Part) -> Option<f32> {
    const FRAME: usize = 8_192;
    const HOP: usize = 480;
    let fft = Fft::new(FRAME);
    let mut on_note = vec![false; FRAME / 2 + 1];
    for &n in &part.notes {
        for h in 1..=4 {
            let bin = (midi_hz(n as f32) * h as f32 * FRAME as f32 / SR).round() as usize;
            for flag in &mut on_note[bin - 3..=bin + 3] {
                *flag = true;
            }
        }
    }
    // The energy on the played notes and on everything else, 60 Hz to 5 kHz.
    let split = |x: &[f32], centre: usize| -> (f64, f64) {
        let start = centre.saturating_sub(FRAME / 2);
        let frame: Vec<f32> = (0..FRAME)
            .map(|i| {
                x[start + i] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos())
            })
            .collect();
        let (mut on, mut off) = (1e-30, 1e-30);
        for (k, bin) in fft.forward(&frame).iter().enumerate() {
            let hz = k as f32 * SR / FRAME as f32;
            if (60.0..5_000.0).contains(&hz) {
                *(if on_note[k] { &mut on } else { &mut off }) += f64::from(bin.norm_sqr());
            }
        }
        (on, off)
    };
    let first = (part.from * SR) as usize + FRAME / 2;
    let last = ((part.to * SR) as usize).min(full.len()) - FRAME / 2;
    let out: Vec<f32> = (first..last)
        .step_by(HOP)
        .map(|c| {
            let ((on, off), (on_plain, off_plain)) = (split(full, c), split(plain, c));
            db(on / on_plain) - db(off / off_plain)
        })
        .collect();
    let late = &out[out.len() * 6 / 10..];
    let end = late.iter().sum::<f32>() / late.len() as f32;
    if end < 1.0 {
        return None;
    }
    out.iter()
        .position(|&l| l >= end / 2.0)
        .map(|i| (i * HOP + FRAME / 2) as f32 * 1_000.0 / SR)
}

fn mean(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len().max(1) as f32
}

/// One measured row of the tables.
struct Row {
    played: f32,
    low: f32,
    high: f32,
    rest: f32,
    stray: Option<(i32, f32)>,
    level: f32,
}

fn row(label: &str, full: &[f32], plain: &[f32], parts: &[Part], skip: f32) -> Row {
    let lifts: Vec<Lift> = parts.iter().map(|p| lift(full, plain, p, skip)).collect();
    let played: Vec<f32> = lifts.iter().flat_map(|l| l.played.clone()).collect();
    let row = Row {
        played: mean(&played),
        low: played.iter().fold(f32::MAX, |a, &b| a.min(b)),
        high: played.iter().fold(f32::MIN, |a, &b| a.max(b)),
        rest: {
            let rests: Vec<f32> = lifts
                .iter()
                .map(|l| l.rest)
                .filter(|r| r.is_finite())
                .collect();
            if rests.is_empty() {
                f32::NAN
            } else {
                mean(&rests)
            }
        },
        stray: lifts
            .iter()
            .filter_map(|l| l.stray)
            .max_by(|a, b| a.1.total_cmp(&b.1)),
        level: mean(&lifts.iter().map(|l| l.level).collect::<Vec<_>>()),
    };
    let soon: Vec<f32> = parts
        .iter()
        .filter_map(|p| half_lift_ms(full, plain, p))
        .collect();
    let soon = if soon.is_empty() {
        "    -".to_string()
    } else {
        format!("{:5.0}", mean(&soon))
    };
    let stray = row
        .stray
        .map_or("      -     ".to_string(), |(note, change)| {
            format!("{:>4} {change:+6.1}", name(note))
        });
    // No rest: nothing off the chord is within 25 dB of the loudest note.
    let rest = if row.rest.is_finite() {
        format!("{:+6.1}  {:5.1}", row.rest, row.played - row.rest)
    } else {
        "     -      -".to_string()
    };
    println!(
        "{label:<18} {:+6.1} {:+6.1} {:+6.1}  {rest}  {soon}   {stray}   {:+5.1}",
        row.played, row.low, row.high, row.level,
    );
    row
}

const HEADER: &str = "\
playing            played notes, dB       rest   notes   half    stray note     tail
                     mean    low   high   of it  -rest  way ms  most up, dB   level";

/// The tables: every kind of playing, clean and through the dirt, at two
/// pickup strengths.
#[test]
#[ignore = "prints tables; run with --release --nocapture"]
fn how_the_tail_follows() {
    let setups = [
        ("clean, -20 dBFS peaks", -20.0, Before::Nothing),
        ("clean, -25 dBFS peaks", -25.0, Before::Nothing),
        (
            "through the distortion, -20 dBFS peaks",
            -20.0,
            Before::Distortion,
        ),
        (
            "through the distortion, -25 dBFS peaks",
            -25.0,
            Before::Distortion,
        ),
        ("through the chorus, -20 dBFS peaks", -20.0, Before::Chorus),
    ];
    for (title, peak, before) in setups {
        println!("\n== {title} ==\n{HEADER}");
        let mut all = Vec::new();
        for playing in chords() {
            let input = guitar(&playing, peak, before);
            let (full, plain) = (tail(&input, 100.0), tail(&input, 0.0));
            all.push(row(playing.name, &full, &plain, &playing.parts, 0.3));
        }
        let stray = all
            .iter()
            .filter_map(|r| r.stray)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(String::new(), |(note, change)| {
                format!("{:>4} {change:+6.1}", name(note))
            });
        let col = |f: fn(&Row) -> f32| {
            mean(
                &all.iter()
                    .map(f)
                    .filter(|v| v.is_finite())
                    .collect::<Vec<f32>>(),
            )
        };
        println!(
            "{:<18} {:+6.1} {:+6.1} {:+6.1}  {:+6.1}  {:5.1}          {stray}   {:+5.1}",
            "the 12 chords",
            col(|r| r.played),
            all.iter().fold(f32::MAX, |a, r| a.min(r.low)),
            all.iter().fold(f32::MIN, |a, r| a.max(r.high)),
            col(|r| r.rest),
            col(|r| r.played - r.rest),
            col(|r| r.level),
        );
        for mut playing in [
            chord_changes(),
            line(),
            mutes(),
            held("held A2", 45),
            held("held E4", 64),
        ] {
            let input = guitar(&playing, peak, before);
            let (full, plain) = (tail(&input, 100.0), tail(&input, 0.0));
            if playing.name.starts_with("line") {
                // The line as a whole: its six notes against everything else.
                let mut notes = playing.parts[0].recent.clone();
                notes.sort_unstable();
                notes.dedup();
                playing.parts = vec![Part {
                    from: 0.0,
                    to: 16.0 * NOTE_S,
                    notes,
                    recent: Vec::new(),
                }];
            }
            row(playing.name, &full, &plain, &playing.parts, 0.3);
        }
    }
}

/// Every note of a strummed chord comes up in the tail, major or minor, and
/// what else the tail holds goes down.
#[test]
fn a_strummed_chord_lifts_its_own_notes() {
    for playing in [
        chord("Em open", &E_MINOR),
        chord("E open", &[40, 47, 52, 56, 59, 64]),
    ] {
        let input = guitar(&playing, -20.0, Before::Nothing);
        let (full, plain) = (tail(&input, 100.0), tail(&input, 0.0));
        let lift = lift(&full, &plain, &playing.parts[0], 0.3);
        for (note, up) in playing.parts[0].notes.iter().zip(&lift.played) {
            assert!(
                up - lift.rest > 6.0,
                "{}: {} is {:.1} dB out of the rest",
                playing.name,
                name(*note),
                up - lift.rest
            );
        }
        let (note, change) = lift.stray.expect("an overtone off the chord");
        assert!(
            change < 0.0,
            "{}: {} up {change:.1} dB",
            playing.name,
            name(note)
        );
    }
}

/// After a chord change the tail rings on the new chord: its notes stand
/// out, and a note that only the old chord had does not.
#[test]
fn the_tail_moves_to_the_new_chord() {
    let playing = chord_changes();
    let input = guitar(&playing, -20.0, Before::Nothing);
    let (full, plain) = (tail(&input, 100.0), tail(&input, 0.0));
    // The second chord: C major after E minor. B is only in the old one.
    let part = &playing.parts[1];
    let lift = lift(&full, &plain, part, 0.3);
    let new_chord = mean(&lift.played);
    assert!(
        new_chord - lift.rest > 6.0,
        "C major is {:.1} dB out of the rest",
        new_chord - lift.rest
    );
    let from = ((part.from + 0.3) * SR) as usize;
    let to = (part.to * SR) as usize;
    let (with, without) = (by_semitone(&full[from..to]), by_semitone(&plain[from..to]));
    let old_b = db(with[59] / without[59]);
    assert!(
        old_b < new_chord - 4.0,
        "the old chord's B3 changed {old_b:+.1} dB, the new chord {new_chord:+.1} dB"
    );
}

/// What the effect's own peaks did over one piece of playing.
struct Peaks {
    /// Milliseconds from the start of each part until peaks on three of its
    /// notes (or on all, if it has fewer) lift 6 dB or more.
    soon_ms: Vec<f32>,
    /// Of the lift the peaks gave, summed over time in dB, the share on
    /// notes that are not in the chord being played, percent: on a note of
    /// the chord before, on one of the Mode's intervals, and on anything
    /// else.
    old_chord: f32,
    mode_interval: f32,
    stray: f32,
}

fn peaks(playing: &Playing, peak_dbfs: f32, before: Before) -> Peaks {
    use sonido_core::kernel::DspKernel;
    use sonido_effects::kernels::{HarmonicHabitatKernel, HarmonicHabitatParams};
    let input = guitar(playing, peak_dbfs, before);
    let mut kernel = HarmonicHabitatKernel::new(SR);
    let params = HarmonicHabitatParams {
        decay_pct: 72.0,
        harmonicity_pct: 100.0,
        tracking_pct: 100.0,
        mix_pct: 100.0,
        ..Default::default()
    };
    let among = |notes: &[i32], hz: f32| {
        let m = hz_midi(hz).round() as i32;
        notes.iter().any(|n| (n - m) % 12 == 0)
    };
    let mut soon_ms = vec![f32::NAN; playing.parts.len()];
    let (mut all, mut old_chord, mut mode_interval, mut stray) = (0.0, 0.0, 0.0, 0.0);
    for (i, &x) in input.iter().enumerate() {
        let _ = kernel.process_stereo(x, x, &params);
        if i % 8 != 0 {
            continue;
        }
        let t = i as f32 / SR;
        let Some(index) = playing.parts.iter().position(|p| t >= p.from && t < p.to) else {
            continue;
        };
        let part = &playing.parts[index];
        let before_it: &[i32] = if part.recent.is_empty() && index > 0 {
            &playing.parts[index - 1].notes
        } else {
            &part.recent
        };
        let now = kernel.peaks();
        let mut on_chord = Vec::new();
        for peak in now.iter().filter(|p| p.hz > 0.0) {
            all += peak.lift_db;
            if among(&part.notes, peak.hz) {
                let m = hz_midi(peak.hz).round() as i32 % 12;
                if peak.lift_db >= 6.0 && !peak.companion && !on_chord.contains(&m) {
                    on_chord.push(m);
                }
            } else if peak.companion {
                mode_interval += peak.lift_db;
            } else if among(before_it, peak.hz) {
                old_chord += peak.lift_db;
            } else {
                stray += peak.lift_db;
            }
        }
        let mut classes: Vec<i32> = part.notes.iter().map(|n| n % 12).collect();
        classes.sort_unstable();
        classes.dedup();
        if soon_ms[index].is_nan() && on_chord.len() >= classes.len().min(3) {
            soon_ms[index] = (t - part.from) * 1_000.0;
        }
    }
    let all = all.max(1e-9);
    Peaks {
        soon_ms,
        old_chord: 100.0 * old_chord / all,
        mode_interval: 100.0 * mode_interval / all,
        stray: 100.0 * stray / all,
    }
}

/// When the peaks come up and where they sit, from the effect's own state.
#[test]
#[ignore = "prints tables; run with --release --nocapture"]
fn where_the_peaks_sit() {
    let setups = [
        ("clean, -20 dBFS peaks", -20.0, Before::Nothing),
        ("clean, -25 dBFS peaks", -25.0, Before::Nothing),
        (
            "through the distortion, -25 dBFS peaks",
            -25.0,
            Before::Distortion,
        ),
        ("through the chorus, -25 dBFS peaks", -25.0, Before::Chorus),
    ];
    for (title, peak, before) in setups {
        println!(
            "\n== {title} ==\nplaying            three notes up 6 dB, ms    lift not on the chord, %\n                     mean  slowest             old chord  Mode  stray"
        );
        let print = |label: &str, found: &[Peaks]| {
            let soon: Vec<f32> = found.iter().flat_map(|p| p.soon_ms.clone()).collect();
            let never = soon.iter().filter(|s| s.is_nan()).count();
            let reached: Vec<f32> = soon.iter().copied().filter(|s| s.is_finite()).collect();
            let col = |f: fn(&Peaks) -> f32| mean(&found.iter().map(f).collect::<Vec<f32>>());
            println!(
                "{label:<18} {:6.0} {:8.0} {:>10}   {:9.1} {:5.1} {:6.1}",
                mean(&reached),
                reached.iter().fold(0.0f32, |a, &b| a.max(b)),
                if never > 0 {
                    format!("({never} never)")
                } else {
                    String::new()
                },
                col(|p| p.old_chord),
                col(|p| p.mode_interval),
                col(|p| p.stray),
            );
        };
        let twelve: Vec<Peaks> = chords().iter().map(|c| peaks(c, peak, before)).collect();
        print("the 12 chords", &twelve);
        for playing in [
            chord_changes(),
            line(),
            mutes(),
            held("held A2", 45),
            held("held E4", 64),
        ] {
            print(playing.name, &[peaks(&playing, peak, before)]);
        }
    }
}

/// Mains hum alone, as a single-coil pickup picks it up with nobody playing:
/// 60 Hz and its harmonics, clean and through the distortion. Prints what
/// the peaks do with it.
#[test]
#[ignore = "prints a table; run with --release --nocapture"]
fn hum_alone() {
    use sonido_core::kernel::DspKernel;
    use sonido_effects::kernels::{HarmonicHabitatKernel, HarmonicHabitatParams};
    println!(
        "hum peak, dBFS   before the habitat      loudest partial after it, dBFS   highest lift, dB"
    );
    for level in [-80.0f32, -70.0, -60.0, -50.0] {
        for (label, chain) in [
            ("nothing", None),
            ("distortion at noon", Some(30.0)),
            ("distortion, full drive", Some(40.0)),
        ] {
            let mut hum: Vec<f32> = (0..(6.0 * SR) as usize)
                .map(|i| {
                    let t = i as f32 / SR;
                    (1..=8)
                        .map(|h| (std::f32::consts::TAU * 60.0 * h as f32 * t).sin() / h as f32)
                        .sum()
                })
                .collect();
            normalize(&mut hum, level);
            let input = match chain {
                None => hum,
                Some(drive) => run("distortion", &[(0, drive), (1, 1.5)], &hum).0,
            };
            let loudest = by_semitone(&input[(4.0 * SR) as usize..])
                .iter()
                .fold(0.0f64, |a, &b| a.max(b));
            // The energy of a Hann-windowed sine of amplitude 1 over this stretch.
            let n = (2.0 * SR) as f64;
            let unit = (n / 4.0).powi(2) * 1.5;
            let mut kernel = HarmonicHabitatKernel::new(SR);
            let params = HarmonicHabitatParams {
                decay_pct: 72.0,
                harmonicity_pct: 100.0,
                tracking_pct: 100.0,
                ..Default::default()
            };
            let mut highest = 0.0f32;
            for (i, &x) in input.iter().enumerate() {
                let _ = kernel.process_stereo(x, x, &params);
                if i % 480 == 0 && i as f32 > 3.0 * SR {
                    for peak in kernel.peaks() {
                        highest = highest.max(peak.lift_db);
                    }
                }
            }
            println!(
                "{level:8.0}         {label:<22} {:8.1}                        {highest:6.1}",
                db(loudest / unit)
            );
        }
    }
}
