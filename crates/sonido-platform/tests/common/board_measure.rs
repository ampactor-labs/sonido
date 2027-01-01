//! Measuring the pedalboard: shared by `tests/board_levels.rs` and the
//! `board_trims` example, so the test holds exactly what the example fits.

use sonido_analysis::loudness::LufsMeter;
use sonido_analysis::signals::{palm_mutes, picked_notes, strummed_guitar};
use sonido_platform::board::{Board, DIRT, MOTION, MOTION_ON, Panel, SPACE, TRIM_POINTS};
use sonido_registry::EffectRegistry;

pub const SR: f32 = 48_000.0;
const BLOCK: usize = 32;
/// Seconds of each test guitar. It is played twice and the second pass is
/// measured, so echoes and tails are in their steady state.
pub const SECONDS: f32 = 4.0;

/// Linear amplitude of a level in dBFS.
pub fn amplitude(dbfs: f32) -> f32 {
    10f32.powf(dbfs / 20.0)
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// The three test guitars, peaking at `peak_dbfs`: a strummed chord (the
/// level contract's reference), a single-note line and palm mutes.
pub fn guitars(peak_dbfs: f32) -> [(&'static str, Vec<f32>); 3] {
    let peak = amplitude(peak_dbfs);
    [
        ("strum", strummed_guitar(SR, SECONDS, peak)),
        ("notes", picked_notes(SR, SECONDS, peak)),
        ("mutes", palm_mutes(SR, SECONDS, peak)),
    ]
}

/// Integrated loudness (ITU-R BS.1770-4, LUFS) of a mono signal.
pub fn loudness(x: &[f32]) -> f32 {
    let mut meter = LufsMeter::new(SR);
    meter.push_samples(x, x);
    meter.integrated()
}

/// One of the board's effects, for reading its parameter descriptors.
pub fn registry_effect(id: &str) -> Box<dyn sonido_core::EffectWithParams + Send> {
    EffectRegistry::new()
        .create(id, SR)
        .expect("registered effect")
}

pub fn board() -> Board {
    let registry = EffectRegistry::new();
    Board::new(SR, |id| registry.create(id, SR)).expect("every board effect")
}

/// A panel with one column playing: toggle `position`, knobs at `lower` and
/// `upper`; the other footswitch off and the motion knob fully left.
pub fn solo(column: usize, position: usize, lower: f32, upper: f32) -> Panel {
    let mut panel = Panel {
        toggles: [0; 3],
        upper: [0.5; 3],
        lower: [0.5, 0.0, 0.5],
        dirt_on: column == DIRT,
        motion_on: true,
        space_on: column == SPACE,
    };
    panel.toggles[column] = position as u8;
    panel.lower[column] = lower;
    panel.upper[column] = upper;
    panel
}

/// What came out of the board in its steady state.
pub struct Played {
    /// Mono mix of the second pass.
    pub out: Vec<f32>,
    /// Largest sample on either side, dBFS.
    pub peak_dbfs: f32,
}

/// Play `input` through the board at `panel` twice; keep the second pass.
pub fn play(panel: &Panel, input: &[f32]) -> Played {
    let mut board = board();
    board.set_panel(panel);
    let mut out = Vec::with_capacity(input.len());
    let mut peak = 0.0f32;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for pass in 0..2 {
        for chunk in input.chunks(BLOCK) {
            let n = chunk.len();
            l[..n].copy_from_slice(chunk);
            r[..n].copy_from_slice(chunk);
            board.process(&mut l[..n], &mut r[..n]);
            if pass == 1 {
                for (a, b) in l[..n].iter().zip(&r[..n]) {
                    assert!(a.is_finite() && b.is_finite(), "{panel:?}: not finite");
                    peak = peak.max(a.abs()).max(b.abs());
                    out.push(0.5 * (a + b));
                }
            }
        }
    }
    Played {
        out,
        peak_dbfs: db(peak),
    }
}

/// Loudness of the board at `panel` against the dry `input`, in dB.
pub fn gain_db(panel: &Panel, input: &[f32]) -> f32 {
    loudness(&play(panel, input).out) - loudness(input)
}

/// The knob position of trim point `i`. The motion pedal is off with its
/// lower knob fully left, so its first point is measured just past where it
/// turns on.
pub fn point(column: usize, lower: bool, i: usize) -> f32 {
    if column == MOTION && lower && i == 0 {
        MOTION_ON + 0.005
    } else {
        i as f32 / (TRIM_POINTS - 1) as f32
    }
}

/// A position's level against the dry guitar at one pair of knob positions:
/// the reference strum for dirt and motion; the mean over the three guitars
/// for space, where one repeating chord combs against its own echoes.
pub fn position_gain_db(
    guitars: &[(&'static str, Vec<f32>); 3],
    column: usize,
    position: usize,
    lower: f32,
    upper: f32,
) -> f32 {
    let panel = solo(column, position, lower, upper);
    if column == SPACE {
        guitars.iter().map(|(_, g)| gain_db(&panel, g)).sum::<f32>() / 3.0
    } else {
        gain_db(&panel, &guitars[0].1)
    }
}
