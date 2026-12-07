//! A chord: a root, a quality, and which of its notes sound.
//!
//! A chord is tuned pure to its own root. Its notes come in the order a voice opens them, which is
//! the order of the harmonics: the root, its fifth (3/2, from the third harmonic), its third (5/4,
//! from the fifth), its seventh (7/4, from the seventh) and its ninth (9/4, from the ninth). So a
//! major chord with all five is harmonics 4, 5, 6, 7 and 9 of a note two octaves under its root.
//!
//! | role | major | minor | diminished |
//! |---|---|---|---|
//! | root | 1/1 | 1/1 | 1/1 |
//! | fifth | 3/2, 701.955 cents | 3/2 | 64/45, 609.776 |
//! | third | 5/4, 386.314 | 6/5, 315.641 | 6/5 |
//! | seventh | 7/4, 968.826 | 9/5, 1017.596 | 16/9, 996.090 |
//! | ninth | 9/4, 1403.910 | 9/4 | 32/15, 1311.731 |

use crate::Note;
use crate::wheel::Cells;

/// The most notes a chord sounds: its root, fifth, third, seventh and ninth.
pub const MOST_NOTES: usize = 5;

// The intervals of the table above that have no name on `Note`, worked out once, when the program
// is built.
const DIMINISHED_FIFTH: Note = Note::of(64, 45);
const MINOR_SEVENTH: Note = Note::of(9, 5);
const HALF_DIMINISHED_SEVENTH: Note = Note::of(16, 9);
const NINTH: Note = Note::of(9, 4);
const MINOR_NINTH: Note = Note::of(32, 15);

/// A chord's quality.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Quality {
    /// A major third and a pure fifth: 4:5:6.
    #[default]
    Major,
    /// A minor third and a pure fifth: 10:12:15.
    Minor,
    /// A minor third and a diminished fifth, 45:54:64: the chord on a major key's seventh note,
    /// which cannot stand by itself. It sounds no more than its three.
    Diminished,
}

/// What a note is in a chord. They are listed in the order a voice opens them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// The note the chord stands on.
    Root,
    /// The fifth over it.
    Fifth,
    /// The third over it.
    Third,
    /// The seventh over it.
    Seventh,
    /// The ninth over it.
    Ninth,
}

impl Role {
    /// All five, in the order a voice opens them.
    pub const ALL: [Role; MOST_NOTES] = [
        Role::Root,
        Role::Fifth,
        Role::Third,
        Role::Seventh,
        Role::Ninth,
    ];
}

/// Which of a chord's notes a voice can sound: which of its harmonics it has found. The root is
/// always there; the seventh brings the ninth with it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Voicing {
    /// Whether the fifth sounds.
    pub fifth: bool,
    /// Whether the third sounds.
    pub third: bool,
    /// Whether the seventh and the ninth sound.
    pub seventh: bool,
}

impl Voicing {
    /// The root alone.
    pub const ROOT_ONLY: Voicing = Voicing {
        fifth: false,
        third: false,
        seventh: false,
    };
    /// The root and its fifth, with no third: neither major nor minor.
    pub const OPEN_FIFTH: Voicing = Voicing {
        fifth: true,
        third: false,
        seventh: false,
    };
    /// The root, the fifth and the third.
    pub const TRIAD: Voicing = Voicing {
        fifth: true,
        third: true,
        seventh: false,
    };
    /// All five.
    pub const FULL: Voicing = Voicing {
        fifth: true,
        third: true,
        seventh: true,
    };

    /// Whether this voicing can sound a role at all.
    #[must_use]
    pub const fn has(self, role: Role) -> bool {
        match role {
            Role::Root => true,
            Role::Fifth => self.fifth,
            Role::Third => self.third,
            Role::Seventh | Role::Ninth => self.seventh,
        }
    }
}

/// The notes of a chord that sound, each with what it is, in the order a voice opens them (so not
/// always from low to high: the fifth comes before the third).
#[derive(Clone, Copy, Debug)]
pub struct Members {
    notes: [Note; MOST_NOTES],
    roles: [Role; MOST_NOTES],
    len: u8,
}

impl Members {
    /// The notes.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes[..usize::from(self.len)]
    }

    /// What each note is, in the same order.
    #[must_use]
    pub fn roles(&self) -> &[Role] {
        &self.roles[..usize::from(self.len)]
    }

    /// How many notes sound.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether none do.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Each note with what it is.
    pub fn iter(&self) -> impl Iterator<Item = (Note, Role)> + '_ {
        self.notes()
            .iter()
            .copied()
            .zip(self.roles().iter().copied())
    }

    /// Their cells on the wheel.
    #[must_use]
    pub fn cells(&self) -> Cells {
        Cells::of_notes(self.notes())
    }

    /// What a cell is in this chord, if one of its notes is that cell.
    #[must_use]
    pub fn role_of(&self, cell: u8) -> Option<Role> {
        self.iter()
            .find(|(note, _)| note.cell() == cell % 12)
            .map(|(_, role)| role)
    }

    /// This chord's own note of a cell, if it has one.
    #[must_use]
    pub fn note_of(&self, cell: u8) -> Option<Note> {
        self.notes()
            .iter()
            .copied()
            .find(|note| note.cell() == cell % 12)
    }
}

impl PartialEq for Members {
    fn eq(&self, other: &Members) -> bool {
        self.notes() == other.notes() && self.roles() == other.roles()
    }
}

impl Eq for Members {}

/// A chord: its root, and its quality. Its other notes are pure over the root.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Chord {
    /// The note it stands on.
    pub root: Note,
    /// Major, minor or diminished.
    pub quality: Quality,
}

impl Chord {
    /// A chord on a root.
    #[must_use]
    pub const fn new(root: Note, quality: Quality) -> Chord {
        Chord { root, quality }
    }

    /// A role's interval over the root (the table in the module's notes). The diminished chord's
    /// seventh and ninth are the major key's own notes over its seventh note, which makes a
    /// half-diminished seventh and a minor ninth; it never sounds them by itself.
    #[must_use]
    pub const fn interval(self, role: Role) -> Note {
        match (self.quality, role) {
            (_, Role::Root) => Note::C,
            (Quality::Major | Quality::Minor, Role::Fifth) => Note::FIFTH,
            (Quality::Diminished, Role::Fifth) => DIMINISHED_FIFTH,
            (Quality::Major, Role::Third) => Note::MAJOR_THIRD,
            (Quality::Minor | Quality::Diminished, Role::Third) => Note::MINOR_THIRD,
            (Quality::Major, Role::Seventh) => Note::LOW_SEVENTH,
            (Quality::Minor, Role::Seventh) => MINOR_SEVENTH,
            (Quality::Diminished, Role::Seventh) => HALF_DIMINISHED_SEVENTH,
            (Quality::Major | Quality::Minor, Role::Ninth) => NINTH,
            (Quality::Diminished, Role::Ninth) => MINOR_NINTH,
        }
    }

    /// A role's note.
    #[must_use]
    pub const fn note(self, role: Role) -> Note {
        self.root.up(self.interval(role))
    }

    /// The notes that sound: at most `most` of them, in the order a voice opens them, and only
    /// those the voicing has. A diminished chord stops at its three.
    #[must_use]
    pub fn members(self, voicing: Voicing, most: usize) -> Members {
        let mut members = Members {
            notes: [Note::C; MOST_NOTES],
            roles: [Role::Root; MOST_NOTES],
            len: 0,
        };
        let top = if self.quality == Quality::Diminished {
            3
        } else {
            MOST_NOTES
        };
        for role in Role::ALL.into_iter().take(top) {
            if members.len() >= most {
                break;
            }
            if !voicing.has(role) {
                continue;
            }
            members.notes[members.len()] = self.note(role);
            members.roles[members.len()] = role;
            members.len += 1;
        }
        members
    }

    /// The chord with no more than three notes: a root and a fifth, and a third if the voicing has
    /// one.
    #[must_use]
    pub fn plain(self, voicing: Voicing) -> Members {
        self.members(voicing, 3)
    }

    /// All three notes of the triad, whatever the voicing.
    #[must_use]
    pub fn triad(self) -> Members {
        self.members(Voicing::TRIAD, 3)
    }

    /// What `held` is over this chord's root: the interval from the root up to it, inside an
    /// octave. A held note over a chord sits on one of the chord's tones, or between them.
    #[must_use]
    pub fn over_root(self, held: Note) -> Note {
        held.down(self.root).in_octave()
    }

    /// What the chord does over its lowest note: whether it stands on its root, or is turned so
    /// that its third or fifth is lowest, or rides over a note not its own.
    #[must_use]
    pub fn inversion(self, lowest: Note) -> Inversion {
        match self.triad().role_of(lowest.cell()) {
            Some(Role::Root) => Inversion::Root,
            Some(Role::Third) => Inversion::First,
            Some(Role::Fifth) => Inversion::Second,
            Some(Role::Seventh | Role::Ninth) | None => Inversion::Over,
        }
    }
}

/// What is lowest decides what a chord does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Inversion {
    /// Root position: on its root it stands.
    Root,
    /// First inversion, its third lowest: it slides.
    First,
    /// Second inversion, its fifth lowest, the six-four: it hangs.
    Second,
    /// Over a note that is not one of its three, as C over D: it rides.
    Over,
}

#[cfg(test)]
mod tests {
    use super::{Chord, Inversion, MOST_NOTES, Quality, Role, Voicing};
    use crate::Note;
    use crate::wheel::Cells;

    #[test]
    fn a_chord_opens_in_the_order_of_the_harmonics() {
        let c = Chord::default();
        // open fifths before the third is found
        let bare = c.plain(Voicing::OPEN_FIFTH);
        assert_eq!(bare.len(), 2);
        assert_eq!(bare.notes()[1], Note::of(3, 2));
        // the third once it is
        let triad = c.plain(Voicing::TRIAD);
        assert_eq!(triad.len(), 3);
        assert_eq!(triad.roles()[2], Role::Third);
        assert_eq!(triad.notes()[2], Note::of(5, 4));
        // all of it: 1, 3/2, 5/4, 7/4, 9/4, which are harmonics 4, 6, 5, 7 and 9 over 4
        let full = c.members(Voicing::FULL, 5);
        let harmonics = [4u32, 6, 5, 7, 9];
        assert_eq!(full.len(), 5);
        for (note, harmonic) in full.notes().iter().zip(harmonics) {
            assert_eq!(*note, Note::of(harmonic, 4));
        }
        // the root alone is one note
        assert_eq!(c.plain(Voicing::ROOT_ONLY).len(), 1);
        // and it opens a note at a time
        assert_eq!(c.members(Voicing::FULL, 2).len(), 2);
        assert!(c.members(Voicing::FULL, 0).is_empty());
    }

    #[test]
    fn every_interval_of_every_quality() {
        let rows = [
            (Quality::Major, [(1, 1), (3, 2), (5, 4), (7, 4), (9, 4)]),
            (Quality::Minor, [(1, 1), (3, 2), (6, 5), (9, 5), (9, 4)]),
            (
                Quality::Diminished,
                [(1, 1), (64, 45), (6, 5), (16, 9), (32, 15)],
            ),
        ];
        for (quality, ratios) in rows {
            let chord = Chord::new(Note::of(2, 3), quality);
            for (role, (num, den)) in Role::ALL.into_iter().zip(ratios) {
                assert_eq!(
                    chord.interval(role),
                    Note::of(num, den),
                    "{quality:?} {role:?}"
                );
                assert_eq!(chord.note(role), Note::of(2, 3).up(Note::of(num, den)));
            }
        }
        // the triads in whole numbers: 4:5:6, 10:12:15 and 45:54:64
        let in_whole = |quality, scale: u32, want: [u32; 3]| {
            let chord = Chord::new(Note::C, quality);
            for (role, w) in [Role::Root, Role::Third, Role::Fifth].into_iter().zip(want) {
                assert_eq!(
                    chord.interval(role),
                    Note::of(w, scale),
                    "{quality:?} {role:?}"
                );
            }
        };
        in_whole(Quality::Major, 4, [4, 5, 6]);
        in_whole(Quality::Minor, 10, [10, 12, 15]);
        in_whole(Quality::Diminished, 45, [45, 54, 64]);
        // the minor chord's seventh is a pure fifth over its third, and the diminished chord's
        // fifth is a Pythagorean minor third (32/27, 294.135 cents) over its third
        let minor = Chord::new(Note::C, Quality::Minor);
        assert_eq!(
            minor
                .interval(Role::Seventh)
                .down(minor.interval(Role::Third)),
            Note::FIFTH
        );
        let dim = Chord::new(Note::C, Quality::Diminished);
        assert_eq!(
            dim.interval(Role::Fifth).down(dim.interval(Role::Third)),
            Note::of(32, 27)
        );
        // and in the key of C, on B (15/16 under C), the diminished seventh and ninth are the
        // key's own A (5/3) and C
        let b = Chord::new(Note::of(15, 16), Quality::Diminished);
        assert!(b.note(Role::Seventh).same_tuning(Note::of(5, 3)));
        assert!(b.note(Role::Ninth).same_tuning(Note::C));
    }

    #[test]
    fn every_voicing_and_every_role() {
        let rows = [
            (Voicing::ROOT_ONLY, [true, false, false, false, false]),
            (Voicing::OPEN_FIFTH, [true, true, false, false, false]),
            (Voicing::TRIAD, [true, true, true, false, false]),
            (Voicing::FULL, [true, true, true, true, true]),
        ];
        for (voicing, has) in rows {
            for (role, want) in Role::ALL.into_iter().zip(has) {
                assert_eq!(voicing.has(role), want, "{voicing:?} {role:?}");
            }
            // and the members are exactly the roles it has, in order
            let members = Chord::default().members(voicing, MOST_NOTES);
            let want: Vec<Role> = Role::ALL.into_iter().filter(|r| voicing.has(*r)).collect();
            assert_eq!(members.roles(), want.as_slice());
        }
    }

    #[test]
    fn major_minor_and_diminished() {
        let a_minor = Chord::new(Note::of(5, 6), Quality::Minor);
        assert_eq!(a_minor.note(Role::Third), Note::of(1, 1));
        assert_eq!(a_minor.note(Role::Fifth), Note::of(5, 4));
        // the diminished chord on B: B, D and the F a diminished fifth over it
        let b = Chord::new(Note::of(15, 16), Quality::Diminished);
        assert_eq!(b.note(Role::Third), Note::of(9, 8));
        assert_eq!(b.note(Role::Fifth), Note::of(4, 3));
        assert_eq!(b.members(Voicing::FULL, 5).len(), 3);
    }

    #[test]
    fn what_a_cell_is_in_a_chord() {
        let g = Chord::new(Note::of(3, 4), Quality::Major).triad();
        assert_eq!(g.role_of(1), Some(Role::Root));
        assert_eq!(g.role_of(5), Some(Role::Third));
        assert_eq!(g.role_of(2), Some(Role::Fifth));
        assert_eq!(g.role_of(0), None);
        // its own D is the major tone's, 9/8
        assert!(g.note_of(2).unwrap().same_tuning(Note::of(9, 8)));
        assert_eq!(g.cells(), Cells::of(1) | Cells::of(5) | Cells::of(2));
        assert_eq!(g, Chord::new(Note::of(3, 4), Quality::Major).triad());
        assert_ne!(g, Chord::new(Note::of(3, 2), Quality::Major).triad());
    }

    #[test]
    fn on_its_root_it_stands_on_its_third_it_slides_on_its_fifth_it_hangs() {
        let c = Chord::default();
        assert_eq!(c.inversion(Note::C), Inversion::Root);
        assert_eq!(c.inversion(Note::of(5, 8)), Inversion::First);
        assert_eq!(c.inversion(Note::of(3, 4)), Inversion::Second);
        assert_eq!(c.inversion(Note::of(2, 3)), Inversion::Over);
        assert_eq!(c.inversion(Note::of(9, 16)), Inversion::Over);
    }
}
