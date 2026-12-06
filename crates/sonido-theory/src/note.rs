//! A note, as four whole numbers.

/// A note: where it stands from C, as the powers of 3 (`fifths`), 5 (`thirds`), 7 (`sevenths`) and
/// 2 (`octaves`) in its ratio. As an interval it is the note it would be over C.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Note {
    /// The power of 3 in the ratio.
    pub fifths: i8,
    /// The power of 5 in the ratio.
    pub thirds: i8,
    /// The power of 7 in the ratio.
    pub sevenths: i8,
    /// The power of 2 in the ratio.
    pub octaves: i8,
}

impl Note {
    /// C itself; as an interval, the unison.
    pub const C: Note = Note {
        fifths: 0,
        thirds: 0,
        sevenths: 0,
        octaves: 0,
    };
    /// 2/1.
    pub const OCTAVE: Note = Note {
        octaves: 1,
        ..Note::C
    };
    /// 3/2.
    pub const FIFTH: Note = Note {
        fifths: 1,
        octaves: -1,
        ..Note::C
    };
    /// 4/3.
    pub const FOURTH: Note = Note {
        fifths: -1,
        octaves: 2,
        ..Note::C
    };
    /// 5/4.
    pub const MAJOR_THIRD: Note = Note {
        thirds: 1,
        octaves: -2,
        ..Note::C
    };
    /// 6/5.
    pub const MINOR_THIRD: Note = Note {
        fifths: 1,
        thirds: -1,
        octaves: 1,
        ..Note::C
    };
    /// 7/4.
    pub const LOW_SEVENTH: Note = Note {
        sevenths: 1,
        octaves: -2,
        ..Note::C
    };

    /// A ratio of two whole numbers as a note, or `None` unless its only prime factors are 2, 3, 5
    /// and 7 and every power fits in an `i8`.
    #[must_use]
    pub fn from_ratio(num: u32, den: u32) -> Option<Note> {
        if num == 0 || den == 0 {
            return None;
        }
        let (mut top, mut bottom) = (num, den);
        let mut count = [0i32; 4];
        for (i, p) in [2u32, 3, 5, 7].into_iter().enumerate() {
            while top % p == 0 {
                top /= p;
                count[i] += 1;
            }
            while bottom % p == 0 {
                bottom /= p;
                count[i] -= 1;
            }
        }
        if top != 1 || bottom != 1 {
            return None;
        }
        Some(Note {
            octaves: i8::try_from(count[0]).ok()?,
            fifths: i8::try_from(count[1]).ok()?,
            thirds: i8::try_from(count[2]).ok()?,
            sevenths: i8::try_from(count[3]).ok()?,
        })
    }

    /// The note `by` reaches from this one.
    #[must_use]
    pub fn up(self, by: Note) -> Note {
        Note {
            fifths: self.fifths + by.fifths,
            thirds: self.thirds + by.thirds,
            sevenths: self.sevenths + by.sevenths,
            octaves: self.octaves + by.octaves,
        }
    }

    /// The note `by` reaches below this one.
    #[must_use]
    pub fn down(self, by: Note) -> Note {
        Note {
            fifths: self.fifths - by.fifths,
            thirds: self.thirds - by.thirds,
            sevenths: self.sevenths - by.sevenths,
            octaves: self.octaves - by.octaves,
        }
    }

    /// The ratio, as a number.
    #[must_use]
    pub fn ratio(self) -> f64 {
        power(3.0, self.fifths)
            * power(5.0, self.thirds)
            * power(7.0, self.sevenths)
            * power(2.0, self.octaves)
    }

    /// Its size in cents: 1200 times the logarithm to base 2 of its ratio.
    #[must_use]
    pub fn cents(self) -> f64 {
        1200.0 * libm::log2(self.ratio())
    }

    /// Its pitch in hertz, given the hertz of C.
    #[must_use]
    pub fn hz(self, c_hz: f64) -> f64 {
        c_hz * self.ratio()
    }
}

/// `base` to a whole power, by multiplying, so that small powers are exact.
fn power(base: f64, exponent: i8) -> f64 {
    let mut out = 1.0;
    for _ in 0..exponent.unsigned_abs() {
        out *= base;
    }
    if exponent < 0 { 1.0 / out } else { out }
}

#[cfg(test)]
mod tests {
    use super::Note;

    #[test]
    fn named_intervals_are_their_ratios() {
        let cases = [
            (Note::OCTAVE, 2, 1),
            (Note::FIFTH, 3, 2),
            (Note::FOURTH, 4, 3),
            (Note::MAJOR_THIRD, 5, 4),
            (Note::MINOR_THIRD, 6, 5),
            (Note::LOW_SEVENTH, 7, 4),
        ];
        for (note, num, den) in cases {
            assert_eq!(Note::from_ratio(num, den), Some(note), "{num}/{den}");
            let want = f64::from(num) / f64::from(den);
            assert!((note.ratio() - want).abs() < 1e-15, "{num}/{den}");
        }
    }

    #[test]
    fn off_the_lattice_is_refused() {
        assert_eq!(Note::from_ratio(11, 8), None);
        assert_eq!(Note::from_ratio(13, 1), None);
        assert_eq!(Note::from_ratio(0, 1), None);
    }

    #[test]
    fn twelve_fifths_overshoot_seven_octaves_by_the_comma() {
        let mut note = Note::C;
        for _ in 0..12 {
            note = note.up(Note::FIFTH);
        }
        for _ in 0..7 {
            note = note.down(Note::OCTAVE);
        }
        assert_eq!(note, Note::from_ratio(531_441, 524_288).unwrap());
        assert!((note.cents() - 23.460_010).abs() < 1e-6, "{}", note.cents());
    }

    #[test]
    fn the_syntonic_comma_is_81_over_80() {
        let four_fifths = Note::C
            .up(Note::FIFTH)
            .up(Note::FIFTH)
            .up(Note::FIFTH)
            .up(Note::FIFTH);
        let comma = four_fifths
            .down(Note::OCTAVE)
            .down(Note::OCTAVE)
            .down(Note::MAJOR_THIRD);
        assert_eq!(Some(comma), Note::from_ratio(81, 80));
        assert!(
            (comma.cents() - 21.506_290).abs() < 1e-6,
            "{}",
            comma.cents()
        );
    }
}
