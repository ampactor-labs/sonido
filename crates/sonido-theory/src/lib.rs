//! Music theory in exact numbers, for every Sonido instrument and for the game Treaty, which plays
//! in it.
//!
//! A note is where it stands from C, as four small whole numbers: the powers of 3, 5, 7 and 2 in
//! its ratio. Nothing is hertz until an instrument asks for it, so tuning is exact. The comma that
//! twelve fifths leave over seven octaves is 531441/524288 here, not a rounding error.
//!
//! - [`note`]: the note; its ratio, cents and hertz; its cell on the wheel; equal temperament's
//!   version of it; and the reference C, [`REFERENCE_C_HZ`].
//! - [`wheel`]: the wheel of fifths, its 24 cells of major and minor chords, its three axes, and
//!   sets of cells.
//! - [`chord`]: chords tuned pure to their roots, which of their notes sound, and what is lowest.
//! - [`key`]: a major key, its scale and its seven chords, and every chord of the wheel placed
//!   under its tonic.
//! - [`change`]: what moves when the chord changes, and the four ways home.
//! - [`pulse`]: a beat is a note slowed down, so tempo comes from pitch.
//!
//! It asks for no memory and keeps no state, so any of it may run on a sound thread.
//!
//! ```
//! use sonido_theory::{Degree, Key, Note, REFERENCE_C_HZ, Voicing};
//!
//! // C major's dominant, G, placed under C so that C is its eleventh.
//! let g = Key::C.chord(Degree::Dominant);
//! let triad = g.plain(Voicing::TRIAD);
//! // Its root, its fifth and its third, in the order a voice opens them.
//! assert_eq!(triad.notes(), [Note::of(3, 4), Note::of(9, 8), Note::of(15, 16)]);
//! // Hertz only at the end.
//! assert!((triad.notes()[0].hz(REFERENCE_C_HZ) - 196.2225).abs() < 1e-9);
//! // A step a fifth flatward round the wheel, as from G to C.
//! let c = Key::C.chord_on(Key::C.chord_cell(Degree::Dominant).unwrap().turned(-1));
//! assert_eq!(c.root, Note::C);
//! ```
//!
//! # Carried from Treaty's first game
//!
//! This is Gameguy's music module (`game/src/music/` in the treaty repository), with every
//! function, constant and table, and a test on each table that checks every case. Gameguy's
//! arithmetic of Treaty's design documents is kept as tests too, in `tests/direction.rs`. Its names
//! were the game's; here they are music's:
//!
//! - The Garden's C, 261.63 Hz, is the reference C: [`REFERENCE_C_HZ`].
//! - The note: `r` is [`Note::of`]; `frac` and `value` are [`Note::fraction`] and [`Note::ratio`];
//!   `plus`, `minus` and `under` are [`Note::up`], [`Note::down`] and [`Note::inverted`];
//!   `treatyCents` and `offTreaty` (the treaty is equal temperament) are [`Note::equal_cents`] and
//!   [`Note::off_equal`]; `sameColour`, `sameTuning` and `centsApart` are [`Note::same_cell`],
//!   [`Note::same_tuning`] and [`Note::cents_apart`]; `octave_cents` and `step_cents` are
//!   [`note::OCTAVE_CENTS`] and [`note::EQUAL_STEP_CENTS`].
//! - The wheel: the outer and inner rings (lands and caves) are [`Ring::Major`] and
//!   [`Ring::Minor`]; a cell's `other` is [`Cell::relative`]; `Colours` is [`Cells`]; the axes
//!   hold, lean and lift are [`Axis::Tonic`], [`Axis::Dominant`] and [`Axis::Subdominant`].
//! - The chord: the kinds major, minor and seam are [`Quality::Major`], [`Quality::Minor`] and
//!   [`Quality::Diminished`]; the voices closed, open fifths, warm and whole are
//!   [`Voicing::ROOT_ONLY`], [`Voicing::OPEN_FIFTH`], [`Voicing::TRIAD`] and [`Voicing::FULL`];
//!   `hears` is [`Chord::over_root`]; `sits`, and stands, slides, hangs and rides, are
//!   [`Chord::inversion`] and the four of [`Inversion`].
//! - The day is a [`Key`], and its home is [`Key::fifths`]. Its `land`, `note`, `degree`,
//!   `colours` and `degreeOf` are [`Key::tonic_cell`], [`Key::tonic`], [`Key::note`],
//!   [`Key::cells`] and [`Key::degree_of`]. Its `chordOn`, `ringChord`, `ringCell`, `ringOf`,
//!   `floorOn` and `axis` are [`Key::chord_on`], [`Key::chord`], [`Key::chord_cell`],
//!   [`Key::chord_degree`], [`Key::chord_tone_on`] and [`Key::axis`].
//! - The day's ring of seven, lift, home, lean, runs, remembers, aches and seam, is [`Degree`]:
//!   subdominant, tonic, dominant, supertonic, submediant, mediant and leading tone. The ring's
//!   `other` and `below` are [`Degree::relative`] and [`Degree::is_minor`].
//! - A place's face is [`Key::chord_degree`]: asleep is `None`, and floats, home, leans, runs,
//!   remembers and aches are the subdominant, tonic, dominant, supertonic, submediant and mediant.
//! - The floors, from one to the raised eleven, are [`ChordTone`].
//! - The tables `scale` and `hears`, and `hears_from_the_cave_that_runs`, are
//!   [`key::MAJOR_SCALE`], [`key::TONIC_OVER_ROOT`] and [`key::TONIC_OVER_SUPERTONIC`].
//! - The change: the fates stayed, rose and fell are [`Motion::Held`], [`Motion::Up`] and
//!   [`Motion::Down`]; `stayed` is [`Change::common_tones`]; the ways home, the full close, the
//!   amen, the turn and the long way, are [`Cadence::Authentic`], [`Cadence::Plagal`],
//!   [`Cadence::Deceptive`] and [`Cadence::Circle`], from [`change::cadence`].
//! - The pulse: `aMinute` and `beatSeconds` are [`pulse::per_minute`] and
//!   [`pulse::beat_seconds`].
#![cfg_attr(not(test), no_std)]

pub mod change;
pub mod chord;
pub mod key;
pub mod note;
pub mod pulse;
pub mod wheel;

pub use change::{Cadence, Change, Motion, Move};
pub use chord::{Chord, Inversion, Members, Quality, Role, Voicing};
pub use key::{ChordTone, Degree, Key};
pub use note::{Note, REFERENCE_C_HZ};
pub use wheel::{Axis, Cell, Cells, Ring};
