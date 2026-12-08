//! A key: a major key's tonic, and what it makes of the wheel.
//!
//! The tonic is held, and it never moves. Every chord of the wheel's 24 is tuned pure to its own
//! root, and its root is placed under the tonic so that the tonic stands exactly on one of the
//! chord's tones ([`TONIC_OVER_ROOT`]). A held note sits on some floor of the chord under it, as
//! Jaron Lopez teaches it, and the chords move under it like an elevator. Going flatward round the
//! wheel from home, the tonic is each chord's root, then its fifth, ninth, thirteenth, third,
//! seventh and raised eleventh. Going sharpward it is the eleventh, then the flat seventh, flat
//! third, flat thirteenth and flat ninth.
//!
//! The key's own seven chords ([`Degree`]) are the six chords of the wheel nearest home, three
//! major and their three relative minors, and the diminished chord on its seventh note.

use crate::Note;
use crate::chord::{Chord, Quality};
use crate::wheel::{Axis, Cell, Cells, Ring, clockwise, steps, turned};

/// The seven notes of a major key, pure, over its tonic: Ptolemy's intense diatonic, made of the
/// notes of three pure major triads, on the subdominant, the tonic and the dominant.
///
/// | degree | ratio | cents | step from the one before |
/// |---|---|---|---|
/// | 1 | 1/1 | 0 | |
/// | 2 | 9/8 | 203.910 | 9/8, a major tone |
/// | 3 | 5/4 | 386.314 | 10/9, a minor tone |
/// | 4 | 4/3 | 498.045 | 16/15, a half step |
/// | 5 | 3/2 | 701.955 | 9/8 |
/// | 6 | 5/3 | 884.359 | 10/9 |
/// | 7 | 15/8 | 1088.269 | 9/8 |
/// | 8 | 2/1 | 1200 | 16/15 |
pub const MAJOR_SCALE: [Note; 7] = [
    Note::C,
    Note::MAJOR_TONE,
    Note::MAJOR_THIRD,
    Note::FOURTH,
    Note::FIFTH,
    Note::of(5, 3),
    Note::of(15, 8),
];

/// What the tonic is over a chord's root standing so many cells clockwise of it: the interval from
/// that root up to the tonic. Each chord of the wheel is placed under the tonic by this.
///
/// | cells clockwise | root, in C | the tonic is its | ratio | cents |
/// |---|---|---|---|---|
/// | 0 | C | root | 1/1 | 0 |
/// | 1 | G | eleventh | 4/3 | 498.045 |
/// | 2 | D | flat seventh | 16/9 | 996.090 |
/// | 3 | A | flat third (the raised ninth, over a major chord) | 6/5 | 315.641 |
/// | 4 | E | flat thirteenth | 8/5 | 813.686 |
/// | 5 | B | flat ninth | 16/15 | 111.731 |
/// | 6 | G♭ | raised eleventh | 45/32 | 590.224 |
/// | 7 | D♭ | seventh | 15/8 | 1088.269 |
/// | 8 | A♭ | third | 5/4 | 386.314 |
/// | 9 | E♭ | thirteenth | 5/3 | 884.359 |
/// | 10 | B♭ | ninth | 9/8 | 203.910 |
/// | 11 | F | fifth | 3/2 | 701.955 |
pub const TONIC_OVER_ROOT: [Note; 12] = [
    Note::C,
    Note::FOURTH,
    Note::of(16, 9),
    Note::MINOR_THIRD,
    Note::of(8, 5),
    Note::DIATONIC_SEMITONE,
    Note::of(45, 32),
    Note::of(15, 8),
    Note::MAJOR_THIRD,
    Note::of(5, 3),
    Note::MAJOR_TONE,
    Note::FIFTH,
];

/// The one chord placed otherwise: the supertonic's minor chord, D minor in C. Its root is the
/// lower of the key's two seconds, the minor tone 10/9 (where the dominant's fifth is the major
/// tone 9/8), so that it shares two notes exactly with the subdominant's chord: in C, F at 4/3 and
/// A at 5/3. The tonic is then 9/5 over its root (1017.596 cents), not 16/9.
pub const TONIC_OVER_SUPERTONIC: Note = Note::of(9, 5);

/// One of a major key's seven chords, named for the degree of the scale it stands on. They are
/// kept in the order of fifths, from the subdominant to the leading tone, which is the order the
/// key's ring of chords goes round: each is a fifth over the one before, inside the key, and the
/// leading tone's is a diminished fifth under the subdominant's.
///
/// | degree | in C | fifths from the tonic | scale step | quality | relative | axis |
/// |---|---|---|---|---|---|---|
/// | subdominant, IV | F | -1 | 3 | major | supertonic | subdominant |
/// | tonic, I | C | 0 | 0 | major | submediant | tonic |
/// | dominant, V | G | 1 | 4 | major | mediant | dominant |
/// | supertonic, ii | D minor | 2 | 1 | minor | subdominant | subdominant |
/// | submediant, vi | A minor | 3 | 5 | minor | tonic | tonic |
/// | mediant, iii | E minor | 4 | 2 | minor | dominant | dominant |
/// | leading tone, vii° | B diminished | 5 | 6 | diminished | none | dominant |
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(i8)]
pub enum Degree {
    /// IV: a fifth under the tonic.
    Subdominant = -1,
    /// I: the tonic's own chord.
    Tonic = 0,
    /// V: a fifth over the tonic.
    Dominant = 1,
    /// ii: the relative minor of the subdominant.
    Supertonic = 2,
    /// vi: the relative minor of the tonic.
    Submediant = 3,
    /// iii: the relative minor of the dominant.
    Mediant = 4,
    /// vii°: the diminished chord on the seventh note.
    LeadingTone = 5,
}

impl Degree {
    /// All seven, in the order of fifths: IV, I, V, ii, vi, iii, vii°.
    pub const IN_FIFTHS: [Degree; 7] = [
        Degree::Subdominant,
        Degree::Tonic,
        Degree::Dominant,
        Degree::Supertonic,
        Degree::Submediant,
        Degree::Mediant,
        Degree::LeadingTone,
    ];

    /// All seven, in the order of the scale: I, ii, iii, IV, V, vi, vii°.
    pub const IN_SCALE: [Degree; 7] = [
        Degree::Tonic,
        Degree::Supertonic,
        Degree::Mediant,
        Degree::Subdominant,
        Degree::Dominant,
        Degree::Submediant,
        Degree::LeadingTone,
    ];

    /// How many fifths its root stands from the tonic, inside the key: -1 to 5.
    #[must_use]
    pub const fn fifths(self) -> i8 {
        self as i8
    }

    /// The degree whose root stands so many fifths from the tonic, inside the key, if one does.
    #[must_use]
    pub const fn from_fifths(fifths: i8) -> Option<Degree> {
        match fifths {
            -1..=5 => Some(Degree::IN_FIFTHS[(fifths + 1) as usize]),
            _ => None,
        }
    }

    /// Its step of the scale, 0 to 6: the tonic is 0, the dominant 4.
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Degree::Tonic => 0,
            Degree::Supertonic => 1,
            Degree::Mediant => 2,
            Degree::Subdominant => 3,
            Degree::Dominant => 4,
            Degree::Submediant => 5,
            Degree::LeadingTone => 6,
        }
    }

    /// The degree on a step of the scale, 0 to 6, if it is one.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Degree> {
        if index < 7 {
            Some(Degree::IN_SCALE[index as usize])
        } else {
            None
        }
    }

    /// A step round the key's ring of seven: up a fifth inside the key for each one, down a fifth
    /// for each one below nought. From the tonic, rising: the dominant, the supertonic, the
    /// submediant, the mediant, the leading tone, across the diminished fifth to the subdominant,
    /// and home.
    #[must_use]
    pub const fn step(self, by: i32) -> Degree {
        let place = (self as i32 + 1 + by.rem_euclid(7)).rem_euclid(7);
        Degree::IN_FIFTHS[place as usize]
    }

    /// The chord a minor third under a major chord, or a minor third over a minor one: its
    /// relative. The leading tone's chord has none.
    #[must_use]
    pub const fn relative(self) -> Option<Degree> {
        match self {
            Degree::Subdominant => Some(Degree::Supertonic),
            Degree::Tonic => Some(Degree::Submediant),
            Degree::Dominant => Some(Degree::Mediant),
            Degree::Supertonic => Some(Degree::Subdominant),
            Degree::Submediant => Some(Degree::Tonic),
            Degree::Mediant => Some(Degree::Dominant),
            Degree::LeadingTone => None,
        }
    }

    /// Its chord's quality.
    #[must_use]
    pub const fn quality(self) -> Quality {
        match self {
            Degree::Subdominant | Degree::Tonic | Degree::Dominant => Quality::Major,
            Degree::Supertonic | Degree::Submediant | Degree::Mediant => Quality::Minor,
            Degree::LeadingTone => Quality::Diminished,
        }
    }

    /// Whether it is one of the three minor chords.
    #[must_use]
    pub const fn is_minor(self) -> bool {
        matches!(self.quality(), Quality::Minor)
    }

    /// Whether it holds, leans or lifts: the axis it is on. A minor chord does the job of its
    /// relative major, and the leading tone's chord leans, being the dominant's seventh chord
    /// without its root.
    #[must_use]
    pub const fn axis(self) -> Axis {
        match self {
            Degree::Tonic | Degree::Submediant => Axis::Tonic,
            Degree::Dominant | Degree::Mediant | Degree::LeadingTone => Axis::Dominant,
            Degree::Subdominant | Degree::Supertonic => Axis::Subdominant,
        }
    }
}

/// What a held note is over a chord's root, named as a player of chords names it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChordTone {
    /// The root itself.
    Root,
    /// A fourth over the root: the eleventh.
    Eleventh,
    /// A minor seventh over the root.
    FlatSeventh,
    /// A minor third over the root; over a major chord, players call it the raised ninth.
    FlatThird,
    /// A minor sixth over the root.
    FlatThirteenth,
    /// A half step over the root.
    FlatNinth,
    /// An augmented fourth over the root.
    SharpEleventh,
    /// A major seventh over the root.
    Seventh,
    /// A major third over the root.
    Third,
    /// A major sixth over the root.
    Thirteenth,
    /// A whole step over the root.
    Ninth,
    /// A fifth over the root.
    Fifth,
}

impl ChordTone {
    /// All twelve, by how many cells clockwise of the held note the root stands: the order of
    /// [`TONIC_OVER_ROOT`].
    pub const ALL: [ChordTone; 12] = [
        ChordTone::Root,
        ChordTone::Eleventh,
        ChordTone::FlatSeventh,
        ChordTone::FlatThird,
        ChordTone::FlatThirteenth,
        ChordTone::FlatNinth,
        ChordTone::SharpEleventh,
        ChordTone::Seventh,
        ChordTone::Third,
        ChordTone::Thirteenth,
        ChordTone::Ninth,
        ChordTone::Fifth,
    ];

    /// What the held note is over a root standing so many cells clockwise of it.
    #[must_use]
    pub const fn for_root(cells_clockwise: u8) -> ChordTone {
        ChordTone::ALL[(cells_clockwise % 12) as usize]
    }

    /// Its size over the root in equal temperament's half steps, inside an octave: 0 to 11.
    #[must_use]
    pub const fn semitones(self) -> u8 {
        match self {
            ChordTone::Root => 0,
            ChordTone::FlatNinth => 1,
            ChordTone::Ninth => 2,
            ChordTone::FlatThird => 3,
            ChordTone::Third => 4,
            ChordTone::Eleventh => 5,
            ChordTone::SharpEleventh => 6,
            ChordTone::Fifth => 7,
            ChordTone::FlatThirteenth => 8,
            ChordTone::Thirteenth => 9,
            ChordTone::FlatSeventh => 10,
            ChordTone::Seventh => 11,
        }
    }
}

/// A major key: its tonic, reached from C by pure fifths, and what that makes of everything else.
/// Its relative minor is in it too, as its submediant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Key {
    /// How many pure fifths its tonic stands from C: sharpward up, as many as the sharps in its
    /// signature, and flatward down, minus the flats. G is 1 and F is -1; F♯ is 6 and G♭ is -6,
    /// and those two are a comma apart.
    pub fifths: i8,
}

impl Key {
    /// C major.
    pub const C: Key = Key { fifths: 0 };

    /// The key whose tonic stands so many pure fifths from C.
    #[must_use]
    pub const fn new(fifths: i8) -> Key {
        Key { fifths }
    }

    /// The tonic's cell on the wheel.
    #[must_use]
    pub const fn tonic_cell(self) -> u8 {
        self.fifths.rem_euclid(12) as u8
    }

    /// The tonic: the key's own note, reached from C by pure fifths, in the octave nearest C. It is
    /// the held note every chord of the wheel is placed under.
    #[must_use]
    pub fn tonic(self) -> Note {
        Note {
            fifths: self.fifths,
            ..Note::C
        }
        .near(Note::C)
    }

    /// One of the key's seven notes, at or over the tonic.
    #[must_use]
    pub fn note(self, degree: Degree) -> Note {
        self.tonic().up(MAJOR_SCALE[degree.index() as usize])
    }

    /// The seven cells of the key's notes.
    #[must_use]
    pub fn cells(self) -> Cells {
        let tonic = self.tonic();
        MAJOR_SCALE.iter().fold(Cells::NONE, |set, step| {
            set | Cells::of(tonic.up(*step).cell())
        })
    }

    /// Which of the key's notes a cell is, if it is one of them.
    #[must_use]
    pub fn degree_of(self, cell: u8) -> Option<Degree> {
        let tonic = self.tonic();
        let found = MAJOR_SCALE
            .iter()
            .position(|step| tonic.up(*step).cell() == cell % 12)?;
        Degree::from_index(found as u8)
    }

    /// The chord of any of the wheel's 24 cells, as this key tunes it: pure to its own root, with
    /// its root placed under the tonic by [`TONIC_OVER_ROOT`], or by [`TONIC_OVER_SUPERTONIC`] for
    /// the supertonic's minor chord.
    #[must_use]
    pub fn chord_on(self, cell: Cell) -> Chord {
        let tonic_cell = self.tonic_cell();
        let supertonic = cell.ring == Ring::Minor && steps(tonic_cell, cell.at) == -1;
        let over = if supertonic {
            TONIC_OVER_SUPERTONIC
        } else {
            TONIC_OVER_ROOT[clockwise(tonic_cell, cell.root()) as usize]
        };
        let quality = match cell.ring {
            Ring::Major => Quality::Major,
            Ring::Minor => Quality::Minor,
        };
        Chord::new(self.tonic().down(over), quality)
    }

    /// The wheel's cell of one of the key's chords. The leading tone's diminished chord has none.
    #[must_use]
    pub const fn chord_cell(self, degree: Degree) -> Option<Cell> {
        let tonic_cell = self.tonic_cell();
        let fifths = degree.fifths() as i32;
        match degree {
            Degree::Subdominant | Degree::Tonic | Degree::Dominant => {
                Some(Cell::major(turned(tonic_cell, fifths)))
            }
            Degree::Supertonic | Degree::Submediant | Degree::Mediant => {
                Some(Cell::minor(turned(tonic_cell, fifths - 3)))
            }
            Degree::LeadingTone => None,
        }
    }

    /// Which of the key's chords a cell of the wheel is, if it is one of the six nearest home.
    #[must_use]
    pub const fn chord_degree(self, cell: Cell) -> Option<Degree> {
        let from_home = steps(self.tonic_cell(), cell.at);
        if from_home < -1 || from_home > 1 {
            return None;
        }
        Degree::from_fifths(match cell.ring {
            Ring::Major => from_home,
            Ring::Minor => from_home + 3,
        })
    }

    /// One of the key's seven chords. The leading tone's is the diminished chord a half step under
    /// the tonic.
    #[must_use]
    pub fn chord(self, degree: Degree) -> Chord {
        match self.chord_cell(degree) {
            Some(cell) => self.chord_on(cell),
            None => Chord::new(self.tonic().down(TONIC_OVER_ROOT[5]), Quality::Diminished),
        }
    }

    /// What the tonic is over the chord of a cell, by name.
    #[must_use]
    pub const fn chord_tone_on(self, cell: Cell) -> ChordTone {
        ChordTone::for_root(clockwise(self.tonic_cell(), cell.root()))
    }

    /// The axis a cell is on in this key. A minor cell does the job of the major cell over it.
    #[must_use]
    pub const fn axis(self, cell: Cell) -> Axis {
        crate::wheel::axis(self.tonic_cell(), cell.at)
    }
}

#[cfg(test)]
mod tests {
    use super::{ChordTone, Degree, Key, MAJOR_SCALE, TONIC_OVER_ROOT, TONIC_OVER_SUPERTONIC};
    use crate::Note;
    use crate::chord::{Quality, Voicing};
    use crate::wheel::{Axis, Cell, Ring, clockwise, semitone_of, turned};

    #[test]
    fn the_major_scale_is_three_pure_triads() {
        // 4:5:6 on the subdominant (2/3), the tonic and the dominant (3/2), folded and sorted
        let mut notes: Vec<Note> = [Note::of(2, 3), Note::C, Note::of(3, 2)]
            .into_iter()
            .flat_map(|root| {
                [Note::C, Note::MAJOR_THIRD, Note::FIFTH].map(|i| root.up(i).in_octave())
            })
            .collect();
        notes.sort_by(|a, b| a.cents().total_cmp(&b.cents()));
        notes.dedup();
        assert_eq!(notes, MAJOR_SCALE);
        // its steps: a major tone, a minor tone, a half step, then the same again with a major
        // tone between
        let steps = [
            Note::MAJOR_TONE,
            Note::MINOR_TONE,
            Note::DIATONIC_SEMITONE,
            Note::MAJOR_TONE,
            Note::MINOR_TONE,
            Note::MAJOR_TONE,
            Note::DIATONIC_SEMITONE,
        ];
        for (i, step) in steps.into_iter().enumerate() {
            let next = MAJOR_SCALE.get(i + 1).copied().unwrap_or(Note::OCTAVE);
            assert_eq!(next.down(MAJOR_SCALE[i]), step, "step {i}");
        }
        let cents = [0.0, 203.910, 386.314, 498.045, 701.955, 884.359, 1088.269];
        for (note, want) in MAJOR_SCALE.into_iter().zip(cents) {
            assert!((note.cents() - want).abs() < 0.0005, "{note:?}");
        }
    }

    #[test]
    fn every_degree() {
        for (i, degree) in Degree::IN_FIFTHS.into_iter().enumerate() {
            let fifths = i8::try_from(i).unwrap() - 1;
            assert_eq!(degree.fifths(), fifths);
            assert_eq!(Degree::from_fifths(fifths), Some(degree));
            // a fifth is four steps of the scale
            assert_eq!(
                i32::from(degree.index()),
                (4 * i32::from(fifths)).rem_euclid(7)
            );
            assert_eq!(Degree::from_index(degree.index()), Some(degree));
            assert_eq!(Degree::IN_SCALE[usize::from(degree.index())], degree);
            // a degree's scale note is its fifths from the tonic, on the wheel
            let key = Key::C;
            assert_eq!(
                key.note(degree).cell(),
                turned(key.tonic_cell(), i32::from(fifths))
            );
            assert_eq!(key.degree_of(key.note(degree).cell()), Some(degree));
            // its chord has its quality, and stands on its own note
            let chord = key.chord(degree);
            assert_eq!(chord.quality, degree.quality());
            assert!(chord.root.same_cell(key.note(degree)));
            assert_eq!(degree.is_minor(), degree.quality() == Quality::Minor);
            // a relative is a minor third away, and shares two notes
            if let Some(relative) = degree.relative() {
                assert_eq!(relative.relative(), Some(degree));
                assert_ne!(relative.is_minor(), degree.is_minor());
                let (major, minor) = if degree.is_minor() {
                    (relative, degree)
                } else {
                    (degree, relative)
                };
                assert_eq!(minor.fifths(), major.fifths() + 3);
                let shared = key.chord(major).triad().cells() & key.chord(minor).triad().cells();
                assert_eq!(shared.count(), 2);
                assert_eq!(major.axis(), minor.axis());
            } else {
                assert_eq!(degree, Degree::LeadingTone);
            }
            // its axis is its cell's on the wheel
            if let Some(cell) = key.chord_cell(degree) {
                assert_eq!(key.axis(cell), degree.axis(), "{degree:?}");
                assert_eq!(key.chord_degree(cell), Some(degree));
            }
        }
        assert_eq!(Degree::from_fifths(6), None);
        assert_eq!(Degree::from_fifths(-2), None);
        assert_eq!(Degree::from_index(7), None);
        assert_eq!(Degree::LeadingTone.axis(), Axis::Dominant);
    }

    #[test]
    fn the_ring_of_seven_on_one_finger() {
        // rising a fifth from the tonic: the dominant, the three minor chords, the leading tone,
        // the subdominant, home
        let up = [
            Degree::Dominant,
            Degree::Supertonic,
            Degree::Submediant,
            Degree::Mediant,
            Degree::LeadingTone,
            Degree::Subdominant,
            Degree::Tonic,
        ];
        let mut at = Degree::Tonic;
        for want in up {
            at = at.step(1);
            assert_eq!(at, want);
        }
        // falling a fifth from the tonic: the subdominant, across to the leading tone, and down
        // through the minor chords
        let down = [
            Degree::Subdominant,
            Degree::LeadingTone,
            Degree::Mediant,
            Degree::Submediant,
            Degree::Supertonic,
            Degree::Dominant,
            Degree::Tonic,
        ];
        for want in down {
            at = at.step(-1);
            assert_eq!(at, want);
        }
        // any step, from anywhere, is steps of one
        for degree in Degree::IN_FIFTHS {
            for by in -20i32..=20 {
                let mut one_at_a_time = degree;
                for _ in 0..by.unsigned_abs() {
                    one_at_a_time = one_at_a_time.step(by.signum());
                }
                assert_eq!(degree.step(by), one_at_a_time);
            }
            assert_eq!(degree.step(i32::MIN), degree.step(i32::MIN.rem_euclid(7)));
        }
        // a chord and its relative
        assert_eq!(Degree::Tonic.relative(), Some(Degree::Submediant));
        assert_eq!(Degree::Supertonic.relative(), Some(Degree::Subdominant));
        assert_eq!(Degree::LeadingTone.relative(), None);
    }

    #[test]
    fn every_chord_tone_and_every_root_under_the_tonic() {
        for k in 0..12u8 {
            let over = TONIC_OVER_ROOT[usize::from(k)];
            let tone = ChordTone::for_root(k);
            // a root k cells clockwise of the tonic leaves the tonic k cells flatward of it
            let tonic_from_root = turned(0, -i32::from(k));
            assert_eq!(over.cell(), tonic_from_root, "{k}");
            assert_eq!(tone.semitones(), semitone_of(tonic_from_root), "{k}");
            assert_eq!(over.semitone(), tone.semitones(), "{k}");
            // inside the octave
            assert!(over.ratio() >= 1.0 && over.ratio() < 2.0, "{k}");
            assert_eq!(over, over.in_octave());
            // and within 32 cents of equal temperament's
            assert!(over.off_equal().abs() < 32.0, "{k}");
        }
        assert_eq!(ChordTone::for_root(12), ChordTone::Root);
        // the one placed otherwise is the same chord tone, a comma higher
        assert!(TONIC_OVER_SUPERTONIC.same_cell(TONIC_OVER_ROOT[2]));
        assert_eq!(
            TONIC_OVER_SUPERTONIC.down(TONIC_OVER_ROOT[2]),
            Note::SYNTONIC_COMMA
        );
    }

    #[test]
    fn the_six_chords_of_a_key_in_c_and_its_leading_tone() {
        let key = Key::C;
        let want = [
            (Degree::Subdominant, Note::of(4, 3), Quality::Major),
            (Degree::Tonic, Note::C, Quality::Major),
            (Degree::Dominant, Note::of(3, 2), Quality::Major),
            (Degree::Supertonic, Note::of(10, 9), Quality::Minor),
            (Degree::Submediant, Note::of(5, 3), Quality::Minor),
            (Degree::Mediant, Note::of(5, 4), Quality::Minor),
            (Degree::LeadingTone, Note::of(15, 8), Quality::Diminished),
        ];
        for (degree, root, quality) in want {
            let chord = key.chord(degree);
            assert!(chord.root.same_tuning(root), "{degree:?}");
            assert_eq!(chord.quality, quality);
            // every root is at or under the tonic, within an octave of it
            assert!(chord.root.ratio() <= 1.0 && chord.root.ratio() > 0.5);
        }
        // every note of the six is one of the key's own, to the comma, but for the supertonic's
        // root, which is the minor tone 10/9 where the scale's is 9/8
        for (degree, _, _) in &want[..6] {
            for note in key.chord(*degree).triad().notes() {
                let own = key.note(key.degree_of(note.cell()).unwrap());
                if *degree == Degree::Supertonic && note.cell() == 2 {
                    assert!(note.same_tuning(Note::of(10, 9)));
                } else {
                    assert!(note.same_tuning(own), "{degree:?} {note:?}");
                }
            }
        }
    }

    #[test]
    fn a_key_in_g_its_tonic_its_cells_its_six() {
        let key = Key::new(1);
        assert_eq!(key.tonic(), Note::of(3, 4));
        // one sharp: F is out and F sharp is in
        assert_eq!(key.degree_of(11), None);
        assert_eq!(key.degree_of(6), Some(Degree::LeadingTone));
        assert_eq!(key.cells().count(), 7);
        assert_eq!(key.chord_cell(Degree::Subdominant).unwrap().at, 0);
        assert_eq!(key.chord_degree(Cell::minor(0)), Some(Degree::Supertonic));
        assert_eq!(key.chord_degree(Cell::major(11)), None);
        assert_eq!(key.chord_cell(Degree::LeadingTone), None);
    }

    #[test]
    fn one_cell_in_three_keys() {
        let c = Cell::major(0);
        let a_minor = c.relative();
        assert_eq!(Key::new(1).chord_degree(c), Some(Degree::Subdominant));
        assert_eq!(Key::new(0).chord_degree(c), Some(Degree::Tonic));
        assert_eq!(Key::new(-1).chord_degree(c), Some(Degree::Dominant));
        assert_eq!(Key::new(1).chord_degree(a_minor), Some(Degree::Supertonic));
        assert_eq!(Key::new(0).chord_degree(a_minor), Some(Degree::Submediant));
        assert_eq!(Key::new(-1).chord_degree(a_minor), Some(Degree::Mediant));
        // in the other nine keys it is none of the six
        let outside = (-5..=6)
            .filter(|&k| Key::new(k).chord_degree(c).is_none())
            .count();
        assert_eq!(outside, 9);
    }

    #[test]
    fn the_keys_six_fifths_each_way_are_a_comma_apart() {
        let sharp = Key::new(6).tonic();
        let flat = Key::new(-6).tonic();
        assert!(sharp.same_cell(flat));
        assert!((sharp.cents_apart(flat) - 23.460).abs() < 0.001);
    }

    #[test]
    fn every_chord_of_the_wheel_in_every_key() {
        for fifths in -6i8..=6 {
            let key = Key::new(fifths);
            let tonic = key.tonic();
            assert_eq!(tonic.cell(), key.tonic_cell());
            assert!(tonic.cents().abs() <= 600.0, "{fifths}");
            for index in 0..24u8 {
                let cell = Cell::from_index(index).unwrap();
                let chord = key.chord_on(cell);
                assert_eq!(chord.root.cell(), cell.root(), "{fifths} {}", cell.name());
                let quality = if cell.ring == Ring::Major {
                    Quality::Major
                } else {
                    Quality::Minor
                };
                assert_eq!(chord.quality, quality);
                // the tonic stands exactly on its chord tone, and the root within an octave under
                let k = clockwise(key.tonic_cell(), cell.root());
                let supertonic = key.chord_degree(cell) == Some(Degree::Supertonic);
                let want = if supertonic {
                    TONIC_OVER_SUPERTONIC
                } else {
                    TONIC_OVER_ROOT[usize::from(k)]
                };
                assert_eq!(chord.over_root(tonic), want);
                assert_eq!(key.chord_tone_on(cell), ChordTone::for_root(k));
                let under = tonic.down(chord.root).ratio();
                assert!((1.0..2.0).contains(&under), "{fifths} {}", cell.name());
                // and the chord's triad is pure over its root
                let triad = chord.plain(Voicing::TRIAD);
                assert_eq!(triad.notes()[1].down(chord.root), Note::FIFTH);
            }
        }
    }
}
