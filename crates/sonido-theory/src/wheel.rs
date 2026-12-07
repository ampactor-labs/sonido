//! The wheel of fifths: twelve cells round by fifths, on two rings.
//!
//! A cell is counted clockwise from C at the top, a fifth to a cell: C is 0, G 1, D 2, and so round
//! to F at 11. A note's cell is its place here ([`Note::cell`]), and so its colour. The outer ring
//! holds the twelve major chords. The inner ring holds the twelve minor chords, each under the
//! major chord whose notes it shares, its relative: A minor under C.
//!
//! Positions are whole numbers from 0 to 11. Every function here reads any whole number round the
//! wheel, so 12 is C again.

use crate::Note;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// The wheel's two rings.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Ring {
    /// The outer ring: the twelve major chords.
    #[default]
    Major,
    /// The inner ring: the twelve minor chords, each under its relative major.
    Minor,
}

/// The letters of the 24 cells, clockwise from the top: the outer ring, then the inner. Each is
/// spelled from its side of the wheel, sharps from G round to F♯ and flats from D♭ round to F, and
/// a minor cell from its relative major's side: D♯ minor under F♯, B♭ minor under D♭.
pub const NAMES: [[&str; 12]; 2] = [
    [
        "C", "G", "D", "A", "E", "B", "F#", "Db", "Ab", "Eb", "Bb", "F",
    ],
    [
        "Am", "Em", "Bm", "F#m", "C#m", "G#m", "D#m", "Bbm", "Fm", "Cm", "Gm", "Dm",
    ],
];

/// One of the wheel's 24 cells: a major chord on the outer ring, or a minor one on the inner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Cell {
    /// Which ring.
    pub ring: Ring,
    /// Where round it, clockwise from the top. A minor cell is counted by the major chord it lies
    /// under: A minor is at 0, under C.
    pub at: u8,
}

impl Cell {
    /// The major chord's cell at a place on the wheel.
    #[must_use]
    pub const fn major(at: u8) -> Cell {
        Cell {
            ring: Ring::Major,
            at: at % 12,
        }
    }

    /// The minor chord's cell under the major chord at a place on the wheel: `Cell::minor(0)` is A
    /// minor.
    #[must_use]
    pub const fn minor(under: u8) -> Cell {
        Cell {
            ring: Ring::Minor,
            at: under % 12,
        }
    }

    /// The cell of its chord's root. A minor chord's root is three cells clockwise of its
    /// relative major's: A is three fifths up from C.
    #[must_use]
    pub const fn root(self) -> u8 {
        match self.ring {
            Ring::Major => self.at % 12,
            Ring::Minor => turned(self.at, 3),
        }
    }

    /// The cell above or below this one: a major chord's relative minor, or a minor chord's
    /// relative major.
    #[must_use]
    pub const fn relative(self) -> Cell {
        Cell {
            ring: match self.ring {
                Ring::Major => Ring::Minor,
                Ring::Minor => Ring::Major,
            },
            at: self.at % 12,
        }
    }

    /// The cell `by` cells clockwise of this one, on the same ring: a fifth sharpward for each one,
    /// a fifth flatward for each one below nought.
    #[must_use]
    pub const fn turned(self, by: i32) -> Cell {
        Cell {
            ring: self.ring,
            at: turned(self.at, by),
        }
    }

    /// Its letters, as the wheel is drawn: "C", "F#", "Bbm".
    #[must_use]
    pub const fn name(self) -> &'static str {
        NAMES[self.ring as usize][(self.at % 12) as usize]
    }

    /// 0 to 23: the outer ring, then the inner.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.ring as u8 * 12 + self.at % 12
    }

    /// The cell of an index from 0 to 23, or `None` past 23.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Cell> {
        match index {
            0..12 => Some(Cell::major(index)),
            12..24 => Some(Cell::minor(index - 12)),
            _ => None,
        }
    }
}

/// How many cells clockwise from `from` round to `to`: 0 to 11.
#[must_use]
pub const fn clockwise(from: u8, to: u8) -> u8 {
    (to % 12 + 12 - from % 12) % 12
}

/// How many cells from `from` to `to`, the short way round: sharpward counts up and flatward down,
/// from -5 to 6. Straight across counts as six sharpward.
#[must_use]
pub const fn steps(from: u8, to: u8) -> i8 {
    let k = clockwise(from, to) as i8;
    if k > 6 { k - 12 } else { k }
}

/// How far apart two cells are, the short way round: 0 to 6.
#[must_use]
pub const fn apart(a: u8, b: u8) -> u8 {
    let k = clockwise(a, b);
    if k > 6 { 12 - k } else { k }
}

/// The cell `by` cells clockwise of `cell`.
#[must_use]
pub const fn turned(cell: u8, by: i32) -> u8 {
    ((cell % 12) as i32 + by.rem_euclid(12)).rem_euclid(12) as u8
}

/// A cell as one of equal temperament's twelve half steps up from C: a fifth is seven half steps,
/// so the cell `k` is `7k` half steps, round twelve.
#[must_use]
pub const fn semitone_of(cell: u8) -> u8 {
    (cell % 12) * 7 % 12
}

/// A half step's cell: the inverse of [`semitone_of`]. Seven sevens are one more than four dozen,
/// so the same sum goes both ways.
#[must_use]
pub const fn cell_of(semitone: u8) -> u8 {
    (semitone % 12) * 7 % 12
}

/// The three axes of the wheel, counted in threes clockwise from home: Ernő Lendvai's axis system.
/// Every chord on an axis can stand in for every other on it. With C as home the tonic axis is C,
/// A, F♯ and E♭; the dominant G, E, D♭ and B♭; the subdominant D, B, A♭ and F.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Axis {
    /// Home and the cells a quarter, a half and three quarters round from it: it holds.
    Tonic,
    /// One cell on from those: it leans toward home.
    Dominant,
    /// Two cells on from those: it lifts away from home.
    Subdominant,
}

/// Which axis a cell is on, with `home` as the tonic.
#[must_use]
pub const fn axis(home: u8, at: u8) -> Axis {
    match clockwise(home, at) % 3 {
        0 => Axis::Tonic,
        1 => Axis::Dominant,
        _ => Axis::Subdominant,
    }
}

/// A set of the wheel's twelve cells, a bit to a cell: the colours of a chord or of a key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Cells(u16);

impl Cells {
    /// No cells.
    pub const NONE: Cells = Cells(0);
    /// All twelve.
    pub const ALL: Cells = Cells(0x0fff);

    /// The set of one cell.
    #[must_use]
    pub const fn of(cell: u8) -> Cells {
        Cells(1 << (cell % 12))
    }

    /// The cells of some notes.
    #[must_use]
    pub fn of_notes(notes: &[Note]) -> Cells {
        notes
            .iter()
            .fold(Cells::NONE, |set, note| set | Cells::of(note.cell()))
    }

    /// The set from its bits, bit `k` for cell `k`; bits past the twelfth are dropped.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Cells {
        Cells(bits & 0x0fff)
    }

    /// Its bits, bit `k` for cell `k`.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// How many cells are in it.
    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// Whether a cell is in it.
    #[must_use]
    pub const fn has(self, cell: u8) -> bool {
        self.0 & (1 << (cell % 12)) != 0
    }

    /// Whether it has no cells.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Its cells, clockwise from C.
    pub fn iter(self) -> impl Iterator<Item = u8> {
        (0..12).filter(move |&cell| self.has(cell))
    }
}

impl BitOr for Cells {
    type Output = Cells;
    fn bitor(self, other: Cells) -> Cells {
        Cells(self.0 | other.0)
    }
}

impl BitAnd for Cells {
    type Output = Cells;
    fn bitand(self, other: Cells) -> Cells {
        Cells(self.0 & other.0)
    }
}

impl Not for Cells {
    type Output = Cells;
    /// The other cells of the twelve.
    fn not(self) -> Cells {
        Cells(!self.0 & 0x0fff)
    }
}

impl BitOrAssign for Cells {
    fn bitor_assign(&mut self, other: Cells) {
        self.0 |= other.0;
    }
}

impl BitAndAssign for Cells {
    fn bitand_assign(&mut self, other: Cells) {
        self.0 &= other.0;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Axis, Cell, Cells, NAMES, Ring, apart, axis, cell_of, clockwise, semitone_of, steps, turned,
    };
    use crate::Note;

    /// A note's letters from its place on the line of fifths, F C G D A E B, worked out apart from
    /// the table: each seven fifths sharpward adds a sharp, and each seven flatward a flat.
    fn spelled(fifths_from_c: i32) -> String {
        let letters = ['F', 'C', 'G', 'D', 'A', 'E', 'B'];
        let letter = letters[(fifths_from_c + 1).rem_euclid(7) as usize];
        let accidentals = (fifths_from_c + 1).div_euclid(7);
        let mark = if accidentals < 0 { "b" } else { "#" };
        format!(
            "{letter}{}",
            mark.repeat(accidentals.unsigned_abs() as usize)
        )
    }

    #[test]
    fn round_the_wheel() {
        assert_eq!(clockwise(0, 1), 1);
        assert_eq!(clockwise(0, 11), 11);
        assert_eq!(clockwise(13, 0), 11);
        assert_eq!(steps(0, 11), -1);
        assert_eq!(steps(0, 6), 6);
        assert_eq!(steps(0, 7), -5);
        assert_eq!(apart(0, 6), 6);
        assert_eq!(apart(11, 0), 1);
        assert_eq!(turned(0, -1), 11);
        assert_eq!(turned(11, 3), 2);
        assert_eq!(turned(5, i32::MIN), turned(5, i32::MIN.rem_euclid(12)));
        assert_eq!(turned(5, i32::MAX), turned(5, i32::MAX.rem_euclid(12)));
        // every pair: the three ways of counting agree
        for a in 0..12u8 {
            for b in 0..12u8 {
                let k = clockwise(a, b);
                assert_eq!(turned(a, i32::from(k)), b);
                assert_eq!(turned(a, i32::from(steps(a, b))), b);
                assert_eq!(apart(a, b), apart(b, a));
                assert_eq!(apart(a, b), steps(a, b).unsigned_abs());
                assert!((-5..=6).contains(&steps(a, b)));
            }
        }
    }

    #[test]
    fn every_name_is_spelled_from_the_line_of_fifths() {
        for at in 0..12u8 {
            // a major cell's fifths from C, taken the short way, -5 to 6: F sharp, not G flat
            let fifths = i32::from(steps(0, at));
            assert_eq!(NAMES[0][at as usize], spelled(fifths), "major {at}");
            assert_eq!(Cell::major(at).name(), spelled(fifths));
            // its relative minor's root is three fifths further, spelled from the same side
            let minor = format!("{}m", spelled(fifths + 3));
            assert_eq!(NAMES[1][at as usize], minor, "minor {at}");
            assert_eq!(Cell::minor(at).name(), minor);
        }
    }

    #[test]
    fn every_cell_its_root_its_relative_and_its_index() {
        for index in 0..24u8 {
            let cell = Cell::from_index(index).unwrap();
            assert_eq!(cell.index(), index);
            assert_eq!(cell.relative().relative(), cell);
            assert_ne!(cell.relative().ring, cell.ring);
            assert_eq!(cell.relative().at, cell.at);
            match cell.ring {
                Ring::Major => assert_eq!(cell.root(), cell.at),
                // a minor root is a minor third under its relative major: three fifths up
                Ring::Minor => {
                    assert_eq!(cell.root(), turned(cell.at, 3));
                    let major_root = Note {
                        fifths: i8::try_from(cell.at).unwrap(),
                        ..Note::C
                    };
                    let minor_root = major_root.down(Note::MINOR_THIRD);
                    assert_eq!(minor_root.cell(), cell.root());
                }
            }
            assert_eq!(cell.turned(12), cell);
            assert_eq!(cell.turned(1).turned(-1), cell);
        }
        assert_eq!(Cell::from_index(24), None);
        assert_eq!(Cell::default(), Cell::major(0));
        assert_eq!(Cell::major(0).relative().name(), "Am");
        assert_eq!(Cell::major(1).relative().name(), "Em");
        assert_eq!(Cell::major(11).relative().name(), "Dm");
        assert_eq!(Cell::minor(0).root(), 3);
    }

    #[test]
    fn cells_and_half_steps() {
        // C, G, D: nought, seven and two half steps up
        assert_eq!(semitone_of(0), 0);
        assert_eq!(semitone_of(1), 7);
        assert_eq!(semitone_of(2), 2);
        for cell in 0..12u8 {
            assert_eq!(cell_of(semitone_of(cell)), cell);
            // a cell's half steps are those of the fifths that reach it
            let note = Note {
                fifths: i8::try_from(cell).unwrap(),
                ..Note::C
            };
            assert_eq!(semitone_of(cell), note.semitone());
        }
    }

    #[test]
    fn every_cell_on_its_axis() {
        // Lendvai's axes with C as home, by name
        let tonic = ["C", "A", "F#", "Eb"];
        let dominant = ["G", "E", "Db", "Bb"];
        let subdominant = ["D", "B", "Ab", "F"];
        for at in 0..12u8 {
            let name = Cell::major(at).name();
            let want = if tonic.contains(&name) {
                Axis::Tonic
            } else if dominant.contains(&name) {
                Axis::Dominant
            } else {
                assert!(subdominant.contains(&name), "{name}");
                Axis::Subdominant
            };
            assert_eq!(axis(0, at), want, "{name}");
            // and the same from every home, turned with it
            for home in 0..12u8 {
                assert_eq!(axis(home, turned(at, i32::from(home))), want);
            }
        }
    }

    #[test]
    fn sets_of_cells() {
        let c_major = Cells::of_notes(&[Note::C, Note::MAJOR_THIRD, Note::FIFTH]);
        assert_eq!(c_major, Cells::of(0) | Cells::of(4) | Cells::of(1));
        assert_eq!(c_major.count(), 3);
        assert!(c_major.has(4) && !c_major.has(3));
        assert_eq!(c_major.iter().collect::<Vec<_>>(), [0, 1, 4]);
        assert_eq!((!c_major).count(), 9);
        assert_eq!(!Cells::ALL, Cells::NONE);
        assert!((c_major & !c_major).is_empty());
        assert_eq!(Cells::from_bits(0xffff), Cells::ALL);
        assert_eq!(Cells::of(12), Cells::of(0));
        let mut set = Cells::NONE;
        set |= Cells::of(3);
        set &= Cells::of(3) | Cells::of(5);
        assert_eq!(set.bits(), 1 << 3);
    }
}
