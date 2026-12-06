//! Music theory in exact numbers, for every Sonido instrument and for the game Treaty, which plays
//! in it.
//!
//! A note is where it stands from C, as four small whole numbers: the powers of 3, 5, 7 and 2 in its
//! ratio. Nothing is hertz until an instrument asks for it, so tuning is exact. The comma that
//! twelve fifths leave over seven octaves is 531441/524288 here, not a rounding error.
//!
//! Carried from Treaty's first game (`game/src/music/` in the treaty repository): the note first,
//! then keys, chords, changes, the wheel of fifths and the pulse, each table with a test that checks
//! every case.
#![cfg_attr(not(test), no_std)]

mod note;

pub use note::Note;
