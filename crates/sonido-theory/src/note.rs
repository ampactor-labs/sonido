//! A note, as four whole numbers.
//!
//! A note is where it stands from the reference C ([`REFERENCE_C_HZ`]). Its ratio is 3 to the power
//! `fifths`, times 5 to the `thirds`, times 7 to the `sevenths`, times 2 to the `octaves`. An
//! interval is the same four numbers: the note it would be over C. Nothing is hertz until an
//! instrument asks ([`Note::hz`]), so tuning is exact.
//!
//! # How exact
//!
//! - The powers are whole numbers, so adding and taking away intervals is exact. Arithmetic that
//!   would carry a power past what an `i8` holds panics, in every build, rather than wrap; the
//!   `checked_` forms give `None` instead.
//! - A note's size in octaves is worked out as `fifths × log2 3 + thirds × log2 5 + sevenths ×
//!   log2 7 + octaves`, each logarithm the nearest `f64` to the true one. Over every note the four
//!   `i8`s can hold, that sum errs by less than 3e-13 octaves.
//! - No note's odd part (its ratio with the twos left out) comes within 3.3e-8 octaves of a power
//!   of two, other than 1 itself. The nearest is 3^-14 × 5^116 × 7^115, found by searching all
//!   2^24 notes, and a test keeps that search. So the octave a note folds into is never in doubt,
//!   and [`Note::in_octave`] is exact for every note.
//! - No two notes stand a whole number of octaves and a half apart, and the nearest any two come
//!   to it is 4.2e-9 octaves (searched over every difference of two notes, on 2026-12-06). So
//!   [`Note::near`] never meets a tie, and is exact too.

/// The cents in an octave.
pub const OCTAVE_CENTS: f64 = 1200.0;

/// The cents in one step of equal temperament: twelve equal half steps to the octave, the tuning
/// that shares out among the fifths the comma that twelve pure fifths leave over seven octaves.
pub const EQUAL_STEP_CENTS: f64 = 100.0;

/// The hertz of the reference C: middle C as Treaty's first game tuned it, 261.63 Hz. That is
/// equal temperament's C4 (261.6256 Hz, when A4 is 440 Hz) to two places. Every note is a ratio
/// over this C until an instrument asks for hertz.
pub const REFERENCE_C_HZ: f64 = 261.63;

/// The logarithms to base 2 of 3, 5 and 7, each the nearest `f64` to the true value.
const LOG2_3: f64 = 1.584_962_500_721_156;
const LOG2_5: f64 = 2.321_928_094_887_362;
const LOG2_7: f64 = 2.807_354_922_057_604;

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
    /// 2/1, 1200 cents.
    pub const OCTAVE: Note = Note::of(2, 1);
    /// 3/2, 701.955 cents: the pure fifth.
    pub const FIFTH: Note = Note::of(3, 2);
    /// 4/3, 498.045 cents: the pure fourth, a fifth turned over.
    pub const FOURTH: Note = Note::of(4, 3);
    /// 5/4, 386.314 cents: the pure major third, 13.686 cents under equal temperament's.
    pub const MAJOR_THIRD: Note = Note::of(5, 4);
    /// 6/5, 315.641 cents: the pure minor third, 15.641 cents over equal temperament's.
    pub const MINOR_THIRD: Note = Note::of(6, 5);
    /// 7/4, 968.826 cents: the low seventh, from the seventh harmonic, 31.174 cents under equal
    /// temperament's minor seventh.
    pub const LOW_SEVENTH: Note = Note::of(7, 4);
    /// 9/8, 203.910 cents: the major whole tone, two fifths less an octave.
    pub const MAJOR_TONE: Note = Note::of(9, 8);
    /// 10/9, 182.404 cents: the minor whole tone, a major third less a major tone.
    pub const MINOR_TONE: Note = Note::of(10, 9);
    /// 16/15, 111.731 cents: the diatonic half step, a fourth less a major third.
    pub const DIATONIC_SEMITONE: Note = Note::of(16, 15);
    /// 25/24, 70.672 cents: the chromatic half step, a major third less a minor third. It is what
    /// makes a major chord minor.
    pub const CHROMATIC_SEMITONE: Note = Note::of(25, 24);
    /// 81/80, 21.506 cents: four fifths less two octaves (81/64) against the pure major third; also
    /// the major tone against the minor.
    pub const SYNTONIC_COMMA: Note = Note::of(81, 80);
    /// 531441/524288 (3^12 / 2^19), 23.460 cents: twelve fifths against seven octaves.
    pub const PYTHAGOREAN_COMMA: Note = Note::of(531_441, 524_288);

    /// A ratio of two whole numbers as a note, or `None` unless its only prime factors are 2, 3, 5
    /// and 7. (Every power a `u32` can hold fits an `i8`.)
    #[must_use]
    pub const fn from_ratio(num: u32, den: u32) -> Option<Note> {
        if num == 0 || den == 0 {
            return None;
        }
        let primes = [2u32, 3, 5, 7];
        let mut count = [0i32; 4];
        let (mut top, mut bottom) = (num, den);
        let mut i = 0;
        while i < 4 {
            let p = primes[i];
            while top % p == 0 {
                top /= p;
                count[i] += 1;
            }
            while bottom % p == 0 {
                bottom /= p;
                count[i] -= 1;
            }
            i += 1;
        }
        if top != 1 || bottom != 1 {
            return None;
        }
        // A u32 is under 2^32, so no power passes 31 and each cast is exact.
        Some(Note {
            octaves: count[0] as i8,
            fifths: count[1] as i8,
            thirds: count[2] as i8,
            sevenths: count[3] as i8,
        })
    }

    /// The note of a ratio known ahead, such as `Note::of(3, 2)`. In a `const`, the program will
    /// not build if the ratio is off the lattice.
    ///
    /// # Panics
    ///
    /// If the ratio has a prime factor other than 2, 3, 5 and 7, or a zero. Use
    /// [`Note::from_ratio`] for a ratio not known ahead.
    #[must_use]
    pub const fn of(num: u32, den: u32) -> Note {
        match Note::from_ratio(num, den) {
            Some(note) => note,
            None => panic!("not a ratio of 2, 3, 5 and 7"),
        }
    }

    /// The note `by` reaches from this one, or `None` if a power would leave the range of an `i8`.
    #[must_use]
    pub const fn checked_up(self, by: Note) -> Option<Note> {
        let (Some(fifths), Some(thirds), Some(sevenths), Some(octaves)) = (
            self.fifths.checked_add(by.fifths),
            self.thirds.checked_add(by.thirds),
            self.sevenths.checked_add(by.sevenths),
            self.octaves.checked_add(by.octaves),
        ) else {
            return None;
        };
        Some(Note {
            fifths,
            thirds,
            sevenths,
            octaves,
        })
    }

    /// The note `by` reaches below this one, or `None` if a power would leave the range of an
    /// `i8`.
    #[must_use]
    pub const fn checked_down(self, by: Note) -> Option<Note> {
        let (Some(fifths), Some(thirds), Some(sevenths), Some(octaves)) = (
            self.fifths.checked_sub(by.fifths),
            self.thirds.checked_sub(by.thirds),
            self.sevenths.checked_sub(by.sevenths),
            self.octaves.checked_sub(by.octaves),
        ) else {
            return None;
        };
        Some(Note {
            fifths,
            thirds,
            sevenths,
            octaves,
        })
    }

    /// The note `by` reaches from this one.
    ///
    /// # Panics
    ///
    /// If a power would leave the range of an `i8`.
    #[must_use]
    pub const fn up(self, by: Note) -> Note {
        match self.checked_up(by) {
            Some(note) => note,
            None => panic!("a power of the note left the range of an i8"),
        }
    }

    /// The note `by` reaches below this one. Read the other way, `a.down(b)` is the interval from
    /// `b` up to `a`.
    ///
    /// # Panics
    ///
    /// If a power would leave the range of an `i8`.
    #[must_use]
    pub const fn down(self, by: Note) -> Note {
        match self.checked_down(by) {
            Some(note) => note,
            None => panic!("a power of the note left the range of an i8"),
        }
    }

    /// The ratio as two whole numbers in lowest terms, or `None` if either is past a `u64`.
    #[must_use]
    pub fn fraction(self) -> Option<(u64, u64)> {
        let (mut num, mut den) = (1u64, 1u64);
        for (base, power) in [
            (2u64, self.octaves),
            (3, self.fifths),
            (5, self.thirds),
            (7, self.sevenths),
        ] {
            let side = if power < 0 { &mut den } else { &mut num };
            for _ in 0..power.unsigned_abs() {
                *side = side.checked_mul(base)?;
            }
        }
        Some((num, den))
    }

    /// The ratio, as a number. It is rounded once, to the nearest there is, whenever the whole
    /// numbers above and below the line are each under 2^53 (leaving out the twos): so for every
    /// note of ordinary music.
    #[must_use]
    #[inline]
    pub fn ratio(self) -> f64 {
        let (mut num, mut den) = (1.0f64, 1.0f64);
        for (base, power) in [(3.0, self.fifths), (5.0, self.thirds), (7.0, self.sevenths)] {
            let side = if power < 0 { &mut den } else { &mut num };
            for _ in 0..power.unsigned_abs() {
                *side *= base;
            }
        }
        // A power of two scales without rounding, and 2^-128 to 2^127 are all normal numbers.
        num / den * power_of_two(self.octaves)
    }

    /// Its size in cents: 1200 times the logarithm to base 2 of its ratio.
    #[must_use]
    pub fn cents(self) -> f64 {
        OCTAVE_CENTS * self.octaves_up()
    }

    /// Its pitch in hertz, given the hertz of C (usually [`REFERENCE_C_HZ`]).
    #[must_use]
    #[inline]
    pub fn hz(self, c_hz: f64) -> f64 {
        c_hz * self.ratio()
    }

    /// Its place on the wheel of fifths, and so its colour: which of the twelve cells it is,
    /// counted clockwise from C, 0 to 11. A fifth is one cell, a pure major third four, a low
    /// seventh ten. An octave away is the same cell, and so is a comma away.
    #[must_use]
    pub const fn cell(self) -> u8 {
        let k = self.fifths as i32 + 4 * self.thirds as i32 + 10 * self.sevenths as i32;
        k.rem_euclid(12) as u8
    }

    /// Which of equal temperament's twelve half steps it is, counted up from C, 0 to 11. A fifth is
    /// 7, a pure major third 4, a low seventh 10. It is always seven times [`Note::cell`], round
    /// twelve.
    #[must_use]
    pub const fn semitone(self) -> u8 {
        let k = 7 * self.fifths as i32 + 4 * self.thirds as i32 + 10 * self.sevenths as i32;
        k.rem_euclid(12) as u8
    }

    /// The same cell and tuning, moved by octaves until its ratio is at least 1 and under 2.
    ///
    /// # Panics
    ///
    /// If its octave count would leave an `i8`, which happens only for a note whose odd part is
    /// more than 127 octaves from C. [`Note::checked_in_octave`] gives `None` instead.
    #[must_use]
    pub fn in_octave(self) -> Note {
        self.checked_in_octave()
            .expect("the note is too far from C for its octave count to fit an i8")
    }

    /// The same cell and tuning, moved by octaves until its ratio is at least 1 and under 2, or
    /// `None` if its octave count would leave an `i8`.
    #[must_use]
    pub fn checked_in_octave(self) -> Option<Note> {
        // Exact for every note: see the module's notes on how exact.
        let below = libm::floor(self.odd_octaves());
        // Every note's odd part is within 860 octaves of C, so this cast is exact.
        let octaves = i8::try_from(-(below as i32)).ok()?;
        Some(Note { octaves, ..self })
    }

    /// The same cell and tuning, in the octave that puts it nearest `centre`.
    ///
    /// # Panics
    ///
    /// If its octave count would leave an `i8`.
    #[must_use]
    pub fn near(self, centre: Note) -> Note {
        let apart = centre.octaves_up() - self.octaves_up();
        // Within 2,000 octaves, so the cast is exact.
        let shift = libm::round(apart) as i32;
        let octaves = i8::try_from(i32::from(self.octaves) + shift)
            .expect("the note is too far from the centre for its octave count to fit an i8");
        Note { octaves, ..self }
    }

    /// The same interval turned upside down: what is left of an octave. The fifth turns into the
    /// fourth, and the major third (5/4) into the minor sixth (8/5). The unison stays the unison.
    #[must_use]
    pub fn inverted(self) -> Note {
        Note::OCTAVE.down(self).in_octave()
    }

    /// Equal temperament's version of this note, in cents above C: its own step of the twelve
    /// ([`Note::semitone`]), in the octave nearest where the note truly is. The fifth's is 700.
    #[must_use]
    pub fn equal_cents(self) -> f64 {
        let base = EQUAL_STEP_CENTS * f64::from(self.semitone());
        let octaves_up = libm::round((self.cents() - base) / OCTAVE_CENTS);
        base + OCTAVE_CENTS * octaves_up
    }

    /// How far the note truly is above equal temperament's version of it, in cents: 1.955 for the
    /// pure fifth, -13.686 for the pure major third.
    #[must_use]
    pub fn off_equal(self) -> f64 {
        self.cents() - self.equal_cents()
    }

    /// Whether two notes are the same place on the wheel, whatever the octave and the tuning: 9/8
    /// and 10/9 are both D.
    #[must_use]
    pub const fn same_cell(self, other: Note) -> bool {
        self.cell() == other.cell()
    }

    /// Whether two notes have the same tuning, whatever the octave: 9/8 and 9/4 do, and 9/8 and
    /// 10/9 do not.
    #[must_use]
    pub const fn same_tuning(self, other: Note) -> bool {
        self.fifths == other.fifths
            && self.thirds == other.thirds
            && self.sevenths == other.sevenths
    }

    /// The cents between two notes, with whole octaves taken out: 0 to 600.
    #[must_use]
    pub fn cents_apart(self, other: Note) -> f64 {
        let d = libm::fabs(self.cents() - other.cents());
        let within = d - OCTAVE_CENTS * libm::floor(d / OCTAVE_CENTS);
        within.min(OCTAVE_CENTS - within)
    }

    /// The size of the odd part of the ratio, in octaves: the logarithm to base 2 of the ratio
    /// with the twos left out.
    fn odd_octaves(self) -> f64 {
        f64::from(self.fifths) * LOG2_3
            + f64::from(self.thirds) * LOG2_5
            + f64::from(self.sevenths) * LOG2_7
    }

    /// The size of the note in octaves above C.
    fn octaves_up(self) -> f64 {
        self.odd_octaves() + f64::from(self.octaves)
    }
}

/// 2 to a whole power from -128 to 127, exactly: the power is written straight into the exponent.
fn power_of_two(power: i8) -> f64 {
    // 1023 is the exponent's bias, so the field runs 895 to 1150: every one a normal number.
    let field = (1023 + i64::from(power)) as u64;
    f64::from_bits(field << 52)
}

#[cfg(test)]
mod tests {
    use super::{LOG2_3, LOG2_5, LOG2_7, Note, OCTAVE_CENTS, REFERENCE_C_HZ};

    #[test]
    fn named_intervals_are_their_ratios() {
        let cases = [
            (Note::C, 1, 1, 0.0),
            (Note::OCTAVE, 2, 1, 1200.0),
            (Note::FIFTH, 3, 2, 701.955),
            (Note::FOURTH, 4, 3, 498.045),
            (Note::MAJOR_THIRD, 5, 4, 386.314),
            (Note::MINOR_THIRD, 6, 5, 315.641),
            (Note::LOW_SEVENTH, 7, 4, 968.826),
            (Note::MAJOR_TONE, 9, 8, 203.910),
            (Note::MINOR_TONE, 10, 9, 182.404),
            (Note::DIATONIC_SEMITONE, 16, 15, 111.731),
            (Note::CHROMATIC_SEMITONE, 25, 24, 70.672),
            (Note::SYNTONIC_COMMA, 81, 80, 21.506),
            (Note::PYTHAGOREAN_COMMA, 531_441, 524_288, 23.460),
        ];
        for (note, num, den, cents) in cases {
            assert_eq!(Note::from_ratio(num, den), Some(note), "{num}/{den}");
            assert_eq!(note.fraction(), Some((u64::from(num), u64::from(den))));
            let want = f64::from(num) / f64::from(den);
            assert_eq!(note.ratio(), want, "{num}/{den}");
            assert!((note.cents() - cents).abs() < 0.0005, "{num}/{den}");
        }
        // and they are made of one another as their names say
        assert_eq!(Note::FIFTH.up(Note::FOURTH), Note::OCTAVE);
        assert_eq!(Note::MAJOR_THIRD.up(Note::MINOR_THIRD), Note::FIFTH);
        assert_eq!(Note::MAJOR_TONE.up(Note::MINOR_TONE), Note::MAJOR_THIRD);
        assert_eq!(
            Note::FOURTH.down(Note::MAJOR_THIRD),
            Note::DIATONIC_SEMITONE
        );
        assert_eq!(
            Note::MAJOR_THIRD.down(Note::MINOR_THIRD),
            Note::CHROMATIC_SEMITONE
        );
        assert_eq!(
            Note::MAJOR_TONE.down(Note::MINOR_TONE),
            Note::SYNTONIC_COMMA
        );
    }

    #[test]
    fn off_the_lattice_is_refused() {
        assert_eq!(Note::from_ratio(11, 8), None);
        assert_eq!(Note::from_ratio(13, 1), None);
        assert_eq!(Note::from_ratio(13, 8), None);
        assert_eq!(Note::from_ratio(0, 1), None);
        assert_eq!(Note::from_ratio(1, 0), None);
        // the most a u32 can hold of a prime still fits
        assert_eq!(Note::from_ratio(1, 1 << 31).map(|n| n.octaves), Some(-31));
        assert_eq!(
            Note::from_ratio(3_486_784_401, 1).map(|n| n.fifths),
            Some(20)
        );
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
        assert_eq!(note, Note::PYTHAGOREAN_COMMA);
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

    #[test]
    fn a_ratio_is_a_note_and_back() {
        let n = |fifths, thirds, sevenths, octaves| Note {
            fifths,
            thirds,
            sevenths,
            octaves,
        };
        let rows = [
            (3, 2, n(1, 0, 0, -1)),
            (4, 3, n(-1, 0, 0, 2)),
            (5, 4, n(0, 1, 0, -2)),
            (81, 64, n(4, 0, 0, -6)),
            (5, 3, n(-1, 1, 0, 0)),
            (9, 8, n(2, 0, 0, -3)),
            (10, 9, n(-2, 1, 0, 1)),
            (7, 4, n(0, 0, 1, -2)),
        ];
        for (num, den, note) in rows {
            assert_eq!(Note::of(num, den), note, "{num}/{den}");
            assert_eq!(note.fraction(), Some((u64::from(num), u64::from(den))));
        }
        // past a u64 there is no fraction, but there is still a ratio
        let far = n(41, 0, 0, 0);
        assert_eq!(far.fraction(), None);
        assert!((far.ratio() / 3f64.powi(41) - 1.0).abs() < 1e-15);
    }

    #[test]
    fn the_ratio_is_the_nearest_there_is() {
        // Over every note whose two sides are under 2^53, the ratio is the exact fraction rounded
        // once: the same number as dividing the two whole numbers.
        let mut checked = 0;
        for fifths in -12i8..=12 {
            for thirds in -6i8..=6 {
                for sevenths in -4i8..=4 {
                    for octaves in [-20i8, -3, 0, 1, 7] {
                        let note = Note {
                            fifths,
                            thirds,
                            sevenths,
                            octaves,
                        };
                        let Some((num, den)) = note.fraction() else {
                            continue;
                        };
                        if num >= 1 << 53 || den >= 1 << 53 {
                            continue;
                        }
                        assert_eq!(note.ratio(), num as f64 / den as f64, "{note:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 10_000, "{checked}");
    }

    #[test]
    fn a_notes_cell_is_its_place_on_the_wheel() {
        assert_eq!(Note::C.cell(), 0);
        assert_eq!(Note::of(3, 2).cell(), 1);
        assert_eq!(Note::of(4, 3).cell(), 11);
        assert_eq!(Note::of(5, 4).cell(), 4);
        assert_eq!(Note::of(5, 3).cell(), 3);
        // the low seventh is the cell of B flat
        assert_eq!(Note::of(7, 4).cell(), 10);
        // an octave away is the same cell
        assert!(Note::of(3, 2).same_cell(Note::of(3, 1)));
        // twelve fifths visit the twelve cells in order, and the half steps seven at a time
        for k in 0..12i8 {
            let note = Note {
                fifths: k,
                ..Note::C
            };
            assert_eq!(note.cell(), k as u8);
            assert_eq!(note.semitone(), (7 * k as u8) % 12);
        }
        // a cell is seven of equal temperament's half steps, for every note in a wide box
        for fifths in -30i8..=30 {
            for thirds in -10i8..=10 {
                for sevenths in -5i8..=5 {
                    let note = Note {
                        fifths,
                        thirds,
                        sevenths,
                        octaves: 3,
                    };
                    assert_eq!(note.semitone(), note.cell() * 7 % 12, "{note:?}");
                }
            }
        }
    }

    #[test]
    fn the_two_ds_are_one_cell_and_a_comma_apart() {
        let major = Note::MAJOR_TONE;
        let minor = Note::MINOR_TONE;
        assert!(major.same_cell(minor));
        assert!(!major.same_tuning(minor));
        assert!(major.same_tuning(Note::of(9, 4)));
        assert!((major.cents() - minor.cents() - 21.506).abs() < 0.001);
        assert_eq!(major.down(minor), Note::of(81, 80));
    }

    #[test]
    fn intervals_add_turn_over_and_fold() {
        assert_eq!(Note::of(3, 2).up(Note::of(5, 4)), Note::of(15, 8));
        assert_eq!(Note::of(3, 2).down(Note::of(5, 4)), Note::of(6, 5));
        assert_eq!(Note::FIFTH.inverted(), Note::of(4, 3));
        assert_eq!(Note::MAJOR_THIRD.inverted(), Note::of(8, 5));
        assert_eq!(Note::MINOR_THIRD.inverted(), Note::of(5, 3));
        assert_eq!(Note::LOW_SEVENTH.inverted(), Note::of(8, 7));
        assert_eq!(Note::C.inverted(), Note::C);
        assert_eq!(Note::of(3, 1).in_octave(), Note::of(3, 2));
        assert_eq!(Note::of(3, 8).in_octave(), Note::of(3, 2));
        assert_eq!(Note::OCTAVE.in_octave(), Note::C);
        assert_eq!(Note::of(1, 1024).in_octave(), Note::C);
        // G nearest C is the one below it, and F the one above
        assert_eq!(Note::of(3, 2).near(Note::C), Note::of(3, 4));
        assert_eq!(Note::of(2, 3).near(Note::C), Note::of(4, 3));
        assert_eq!(Note::of(5, 4).near(Note::of(4, 1)), Note::of(5, 1));
    }

    #[test]
    fn folding_into_the_octave_is_exact() {
        // Against whole numbers: p over q, the twos left out, lies in [2^m, 2^(m+1)) exactly when
        // q·2^m <= p < q·2^(m+1). Every note in this box has p and q under 2^125, and its octave
        // count fits an i8.
        let mut checked = 0;
        for fifths in -30i8..=30 {
            for thirds in -20i8..=20 {
                for sevenths in -11i8..=11 {
                    let note = Note {
                        fifths,
                        thirds,
                        sevenths,
                        octaves: 0,
                    };
                    let (mut p, mut q) = (1u128, 1u128);
                    for (base, power) in [(3u128, fifths), (5, thirds), (7, sevenths)] {
                        let side = if power < 0 { &mut q } else { &mut p };
                        for _ in 0..power.unsigned_abs() {
                            *side *= base;
                        }
                    }
                    let bits_p = i32::try_from(128 - p.leading_zeros()).unwrap();
                    let bits_q = i32::try_from(128 - q.leading_zeros()).unwrap();
                    let m = bits_p - bits_q;
                    // the floor of log2(p/q) is m or m - 1, and neither shift passes 128 bits
                    let at_least = if m >= 0 { p >= q << m } else { p << -m >= q };
                    let floor = if at_least { m } else { m - 1 };
                    let folded = note.in_octave();
                    assert_eq!(i32::from(folded.octaves), -floor, "{note:?}");
                    assert!(folded.ratio() >= 1.0 && folded.ratio() < 2.0, "{note:?}");
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 61 * 41 * 23);
    }

    #[test]
    fn no_note_lies_near_a_power_of_two() {
        // The search behind the module's claim. Over every note the four i8s can hold, the odd
        // part's size in octaves is never within 3.3e-8 of a whole number, other than at C. The
        // sum it is worked out by errs by less than 3e-13, so its floor is always the true one.
        let mut nearest = 1.0f64;
        for fifths in i8::MIN..=i8::MAX {
            for thirds in i8::MIN..=i8::MAX {
                let part = f64::from(fifths) * LOG2_3 + f64::from(thirds) * LOG2_5;
                for sevenths in i8::MIN..=i8::MAX {
                    if fifths == 0 && thirds == 0 && sevenths == 0 {
                        continue;
                    }
                    let x = part + f64::from(sevenths) * LOG2_7;
                    nearest = nearest.min((x - x.round()).abs());
                }
            }
        }
        assert!(nearest > 3.3e-8 && nearest < 3.4e-8, "{nearest:e}");
    }

    #[test]
    fn the_logarithms_agree_with_libm() {
        for (p, log) in [(3.0f64, LOG2_3), (5.0, LOG2_5), (7.0, LOG2_7)] {
            assert!((log - libm::log2(p)).abs() <= 2.0 * f64::EPSILON, "{p}");
            assert!((libm::exp2(log) - p).abs() < 1e-14, "{p}");
        }
        assert_eq!(Note::C.cents(), 0.0);
        assert_eq!(Note::OCTAVE.cents(), 1200.0);
        assert_eq!(Note::of(1, 8).cents(), -3600.0);
        // the cents agree with the logarithm of the fraction
        for (num, den) in [
            (3u32, 2u32),
            (16, 15),
            (45, 32),
            (7, 6),
            (135, 128),
            (40, 27),
        ] {
            let note = Note::of(num, den);
            let want = OCTAVE_CENTS * (f64::from(num) / f64::from(den)).log2();
            assert!((note.cents() - want).abs() < 1e-9, "{num}/{den}");
        }
    }

    #[test]
    fn hertz_are_worked_out_only_at_the_end() {
        assert!((Note::of(3, 2).hz(REFERENCE_C_HZ) - 392.445).abs() < 1e-9);
        assert_eq!(Note::C.hz(REFERENCE_C_HZ), 261.63);
        assert!((Note::of(1, 2).hz(REFERENCE_C_HZ) - 130.815).abs() < 1e-12);
    }

    #[test]
    fn equal_temperaments_notes() {
        // its fifth is 700: 1.955 narrow of pure
        assert!((Note::FIFTH.equal_cents() - 700.0).abs() < 1e-9);
        assert!((Note::FIFTH.off_equal() - 1.955).abs() < 0.001);
        // its third is 400: 13.686 wide of the pure one
        assert!((Note::MAJOR_THIRD.off_equal() + 13.686).abs() < 0.001);
        // the low seventh is 31.174 under its 1000
        assert!((Note::LOW_SEVENTH.off_equal() + 31.174).abs() < 0.001);
        // and it keeps the octave the note is in
        assert!((Note::of(3, 1).equal_cents() - 1900.0).abs() < 1e-9);
        assert!((Note::of(3, 4).equal_cents() + 500.0).abs() < 1e-9);
        // twelve fifths up, (3/2)^12, is C seven octaves up in equal temperament, a comma under
        // where it truly is
        let twelve = Note {
            fifths: 12,
            octaves: -12,
            ..Note::C
        };
        assert!((twelve.equal_cents() - 8400.0).abs() < 1e-9);
        assert!((twelve.off_equal() - 23.460).abs() < 0.001);
    }

    #[test]
    fn cents_apart_with_octaves_taken_out() {
        assert!((Note::C.cents_apart(Note::of(3, 2)) - 498.045).abs() < 0.001);
        assert!((Note::of(9, 8).cents_apart(Note::of(20, 9)) - 21.506).abs() < 0.001);
        assert!((Note::of(45, 32).cents_apart(Note::C) - 590.224).abs() < 0.001);
        assert_eq!(Note::of(5, 4).cents_apart(Note::of(5, 1)), 0.0);
    }

    #[test]
    fn a_power_leaving_an_i8_is_caught() {
        let top = Note {
            fifths: i8::MAX,
            ..Note::C
        };
        assert_eq!(top.checked_up(Note::FIFTH), None);
        assert_eq!(Note::C.checked_down(top).map(|n| n.fifths), Some(-127));
        let far = Note {
            thirds: 60,
            ..Note::C
        };
        assert_eq!(far.checked_in_octave(), None);
    }

    #[test]
    #[should_panic(expected = "left the range of an i8")]
    fn up_does_not_wrap() {
        let top = Note {
            fifths: i8::MAX,
            ..Note::C
        };
        let _ = top.up(Note::FIFTH);
    }
}
