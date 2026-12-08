//! The pulse: a beat is a note slowed down.
//!
//! A note is a steady tick, so many a second. Halve it eight times and it is 256 times slower: a
//! pulse. So the tempo comes from the pitch: a key's pulse is its tonic eight octaves down. With
//! the reference C at 261.63 Hz that is 261.63 / 256 = 1.022 beats a second, 61.32 a minute. A
//! chord's pulse stands to the key's exactly as its root stands to the tonic, so every tempo is a
//! ratio of 2, 3, 5 and 7 against one number: the dominant's pulse ticks three times to the
//! tonic's two.
//!
//! A pulse has registers, as a note does: twice as fast and half as fast are the same pulse in
//! another register, which players call double time and half time.

use crate::Note;

/// How many octaves lie between a note and its pulse.
pub const OCTAVES_DOWN: u32 = 8;

/// Two to that many: a tick sped up this many times is its note.
pub const SLOWED: f64 = 256.0;

/// The register a pulse is folded into when nothing chooses otherwise, in beats a minute: from 60,
/// up to but not including 120. It is one octave of tempo.
pub const BAND_LOW: f64 = 60.0;

/// The top of the register, which is not in it: twice [`BAND_LOW`].
pub const BAND_HIGH: f64 = 120.0;

/// A note's pulse in beats a minute, given the hertz of C, in the register it falls in: the note's
/// hertz, slowed eight octaves, sixty times.
#[must_use]
pub fn per_minute(note: Note, c_hz: f64) -> f64 {
    c_hz * note.ratio() / SLOWED * 60.0
}

/// The same pulse moved by octaves into the register from [`BAND_LOW`] up to [`BAND_HIGH`]. Halving
/// and doubling a number are exact. A pulse that is not a positive, finite number of beats is given
/// back as it was.
#[must_use]
pub fn folded(per_minute: f64) -> f64 {
    if !(per_minute > 0.0 && per_minute.is_finite()) {
        return per_minute;
    }
    let mut p = per_minute;
    while p >= BAND_HIGH {
        p *= 0.5;
    }
    while p < BAND_LOW {
        p *= 2.0;
    }
    p
}

/// A note's pulse in beats a minute, given the hertz of C, folded into the register.
#[must_use]
pub fn of(note: Note, c_hz: f64) -> f64 {
    folded(per_minute(note, c_hz))
}

/// How long one beat of a pulse lasts, in seconds.
#[must_use]
pub fn beat_seconds(per_minute: f64) -> f64 {
    60.0 / per_minute
}

/// How two notes' pulses stand, taken in the same register: `a`'s ticks `num` times while `b`'s
/// ticks `den` times, in lowest terms, with `num` at least `den` and under twice it. The fifth's
/// pulse is 3 against 2; the fourth's, and the fifth's below, 4 against 3. `None` if the two
/// notes' ratio is too far up the lattice for a `u64`.
#[must_use]
pub fn against(a: Note, b: Note) -> Option<(u64, u64)> {
    a.checked_down(b)?.checked_in_octave()?.fraction()
}

#[cfg(test)]
mod tests {
    use super::{BAND_HIGH, BAND_LOW, OCTAVES_DOWN, SLOWED, against, beat_seconds, folded, of};
    use crate::{Note, REFERENCE_C_HZ};

    #[test]
    fn a_tick_sped_up_256_times_is_its_note() {
        let per_second = super::per_minute(Note::C, REFERENCE_C_HZ) / 60.0;
        assert!((per_second * SLOWED - REFERENCE_C_HZ).abs() < 1e-12);
        assert_eq!(SLOWED, f64::from(1u32 << OCTAVES_DOWN));
        assert_eq!(BAND_HIGH, 2.0 * BAND_LOW);
        // in C, 61.32 a minute
        assert!((of(Note::C, REFERENCE_C_HZ) - 61.32).abs() < 0.005);
        assert!((beat_seconds(of(Note::C, REFERENCE_C_HZ)) - 0.9785).abs() < 0.00005);
    }

    #[test]
    fn folding_keeps_a_pulse_and_changes_only_its_register() {
        assert_eq!(folded(122.0), 61.0);
        assert_eq!(folded(30.5), 61.0);
        assert_eq!(folded(61.0), 61.0);
        assert!(folded(119.999) < BAND_HIGH);
        assert_eq!(folded(120.0), 60.0);
        assert!((BAND_LOW..BAND_HIGH).contains(&folded(1e300)));
        assert!((BAND_LOW..BAND_HIGH).contains(&folded(1e-300)));
        // and what is not a pulse is given back, rather than folded for ever
        assert_eq!(folded(0.0), 0.0);
        assert_eq!(folded(-5.0), -5.0);
        assert_eq!(folded(f64::INFINITY), f64::INFINITY);
        assert!(folded(f64::NAN).is_nan());
    }

    #[test]
    fn two_pulses_stand_as_their_notes_do() {
        assert_eq!(against(Note::FIFTH, Note::C), Some((3, 2)));
        assert_eq!(against(Note::FOURTH, Note::C), Some((4, 3)));
        // the fifth below home is the same pulse as the fourth above it
        assert_eq!(against(Note::of(2, 3), Note::C), Some((4, 3)));
        assert_eq!(against(Note::C, Note::FIFTH), Some((4, 3)));
        assert_eq!(against(Note::of(5, 1), Note::C), Some((5, 4)));
        assert_eq!(against(Note::C, Note::C), Some((1, 1)));
        // a ratio past a u64
        let far = Note {
            fifths: 60,
            ..Note::C
        };
        assert_eq!(against(far, Note::C), None);
    }
}
