//! The arithmetic of Treaty's design, as tests.
//!
//! Treaty's direction is four documents in the treaty repository: `design/the-game.md`,
//! `the-depths.md`, `the-wormhole.md` and `the-pulse.md`. Each ends with a section, "The
//! arithmetic", of the numbers it rests on. Each test here is named for its document and the line
//! of that section it checks, so that a change to the design or to this crate that breaks the
//! other is caught. Carried from Gameguy's `game/src/music/direction.zig`; the words of the design
//! (the Garden, Hum, the lean and the lift) are kept in the tests' names so that each can be found
//! in its document.

use sonido_theory::change::between;
use sonido_theory::key::{TONIC_OVER_ROOT, TONIC_OVER_SUPERTONIC};
use sonido_theory::note::OCTAVE_CENTS;
use sonido_theory::pulse;
use sonido_theory::wheel::{apart, axis, cell_of, clockwise, semitone_of, turned};
use sonido_theory::{
    Axis, Cell, Cells, Chord, ChordTone, Degree, Inversion, Key, Motion, Note, Quality,
    REFERENCE_C_HZ, Role, Voicing,
};

/// The letters' cells, for reading the tests against the documents.
const C: u8 = 0;
const G: u8 = 1;
const D: u8 = 2;
const A: u8 = 3;
const E: u8 = 4;
const B: u8 = 5;
const FS: u8 = 6;
const DB: u8 = 7;
const AB: u8 = 8;
const EB: u8 = 9;
const BB: u8 = 10;
const F: u8 = 11;

const LYDIAN: [u8; 7] = [0, 2, 4, 6, 7, 9, 11];
const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MIXOLYDIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 10];
const DORIAN: [u8; 7] = [0, 2, 3, 5, 7, 9, 10];
const AEOLIAN: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];
const PHRYGIAN: [u8; 7] = [0, 1, 3, 5, 7, 8, 10];
const LOCRIAN: [u8; 7] = [0, 1, 3, 5, 6, 8, 10];

const IN_C: Key = Key::C;

fn set(cells: &[u8]) -> Cells {
    cells.iter().fold(Cells::NONE, |s, &c| s | Cells::of(c))
}

/// The seven notes of a key counted in half steps up from one of them: a mode.
fn mode(key: Key, from: u8) -> [u8; 7] {
    let mut steps = [0u8; 7];
    let mut n = 0;
    for half in 0..12u8 {
        let cell = cell_of((semitone_of(from) + half) % 12);
        if key.cells().has(cell) {
            steps[n] = half;
            n += 1;
        }
    }
    assert_eq!(n, 7);
    steps
}

fn land(at: u8) -> Cell {
    Cell::major(at)
}

fn cave(under: u8) -> Cell {
    Cell::minor(under)
}

/// A minor eleventh chord's six cells: from three cells flatward of its root to two sharpward.
fn minor_eleven(root: u8) -> Cells {
    (-3..=2).fold(Cells::NONE, |s, by| s | Cells::of(turned(root, by)))
}

fn close(got: f64, want: f64, within: f64) {
    assert!(
        (got - want).abs() <= within,
        "{got} is not {want} to {within}"
    );
}

mod the_game {
    use super::*;

    #[test]
    fn the_six_places_of_a_key_and_their_modes() {
        let qualities = [
            Quality::Major,
            Quality::Major,
            Quality::Major,
            Quality::Minor,
            Quality::Minor,
            Quality::Minor,
            Quality::Diminished,
        ];
        let roots = [F, C, G, D, A, E, B];
        let modes = [
            LYDIAN, IONIAN, MIXOLYDIAN, DORIAN, AEOLIAN, PHRYGIAN, LOCRIAN,
        ];
        for (i, degree) in Degree::IN_FIFTHS.into_iter().enumerate() {
            let chord = IN_C.chord(degree);
            assert_eq!(chord.quality, qualities[i]);
            assert_eq!(chord.root.cell(), roots[i]);
            assert_eq!(mode(IN_C, roots[i]), modes[i], "{degree:?}");
        }
    }

    #[test]
    fn hums_note_over_each_chord_of_the_day() {
        let want = [
            Note::of(3, 2),
            Note::of(1, 1),
            Note::of(4, 3),
            Note::of(9, 5),
            Note::of(6, 5),
            Note::of(8, 5),
            Note::of(16, 15),
        ];
        for (degree, want) in Degree::IN_FIFTHS.into_iter().zip(want) {
            assert_eq!(
                IN_C.chord(degree).over_root(IN_C.tonic()),
                want,
                "{degree:?}"
            );
        }
    }

    #[test]
    fn three_days_each() {
        assert_eq!(mode(Key::new(1), C), LYDIAN);
        assert_eq!(mode(Key::new(0), C), IONIAN);
        assert_eq!(mode(Key::new(-1), C), MIXOLYDIAN);
        assert_eq!(mode(Key::new(1), A), DORIAN);
        assert_eq!(mode(Key::new(0), A), AEOLIAN);
        assert_eq!(mode(Key::new(-1), A), PHRYGIAN);
    }

    #[test]
    fn shared_notes() {
        let want = [6, 5, 4, 3, 2, 2];
        for (fifths_apart, shared) in (1..=6).zip(want) {
            let other = Key::new(fifths_apart).cells();
            assert_eq!((IN_C.cells() & other).count(), shared);
        }
    }

    #[test]
    fn the_three_ways_down_from_c() {
        let home = IN_C.chord_on(land(C)).triad();
        let ways = [
            (cave(C), Note::of(10, 9), 182.404),
            (cave(G), Note::of(16, 15), 111.731),
            (cave(EB), Note::of(25, 24), 70.672),
        ];
        for (cell, by, cents) in ways {
            let change = between(&home, &IN_C.chord_on(cell).triad());
            assert_eq!(change.common_tones(), 2);
            let moved: Vec<_> = change
                .moves()
                .iter()
                .filter(|m| m.motion != Motion::Held)
                .collect();
            assert_eq!(moved.len(), 1, "{}", cell.name());
            assert_eq!(moved[0].by(), by);
            close(moved[0].by().cents(), cents, 0.001);
        }
        // and the cave with the land's own name is C minor, under E flat, a quarter turn round
        assert_eq!(cave(EB).root(), C);
        assert_eq!(apart(C, EB), 3);
    }

    #[test]
    fn borrowed_chords_under_c() {
        let flatward = [
            (BB, Note::of(9, 8), ChordTone::Ninth),
            (EB, Note::of(5, 3), ChordTone::Thirteenth),
            (AB, Note::of(5, 4), ChordTone::Third),
            (DB, Note::of(15, 8), ChordTone::Seventh),
        ];
        let sharpward = [
            (D, Note::of(16, 9), ChordTone::FlatSeventh),
            (A, Note::of(6, 5), ChordTone::FlatThird),
            (E, Note::of(8, 5), ChordTone::FlatThirteenth),
            (B, Note::of(16, 15), ChordTone::FlatNinth),
        ];
        for (at, over, tone) in flatward.into_iter().chain(sharpward) {
            let chord = IN_C.chord_on(land(at));
            assert_eq!(chord.quality, Quality::Major);
            assert_eq!(chord.over_root(IN_C.tonic()), over);
            assert_eq!(IN_C.chord_tone_on(land(at)), tone);
        }
    }

    #[test]
    fn the_restless_pair() {
        let g7 = IN_C.chord_on(land(G)).members(Voicing::FULL, 4);
        let db7 = IN_C.chord_on(land(DB)).members(Voicing::FULL, 4);
        assert_eq!(g7.cells(), set(&[G, B, D, F]));
        assert_eq!(db7.cells(), set(&[DB, F, AB, B]));
        assert_eq!(g7.cells() & db7.cells(), set(&[B, F]));
    }

    #[test]
    fn the_gaps() {
        // twelve fifths against seven octaves
        let pythagorean = Note {
            fifths: 12,
            octaves: -19,
            ..Note::C
        };
        close(pythagorean.cents(), 23.460, 0.001);
        // four fifths against a pure third, which is also the two Ds
        close(Note::of(81, 64).down(Note::of(5, 4)).cents(), 21.506, 0.001);
        close(Note::of(9, 8).down(Note::of(10, 9)).cents(), 21.506, 0.001);
        // three pure major thirds against an octave
        let thirds = Note {
            thirds: 3,
            ..Note::C
        };
        close(OCTAVE_CENTS - thirds.in_octave().cents(), 41.059, 0.001);
        // the fifth from D at 9/8 up to A at 5/3
        let narrow = Note::of(5, 3).down(Note::of(9, 8));
        assert_eq!(narrow, Note::of(40, 27));
        close(narrow.cents(), 680.449, 0.001);
        close(Note::FIFTH.cents(), 701.955, 0.001);
        // the wolf of quarter-comma meantone: eleven fifths each a quarter of a comma narrow, and
        // what is left of seven octaves for the twelfth
        let sweet_fifth = OCTAVE_CENTS * 5f64.powf(0.25).log2();
        let wolf = 7.0 * OCTAVE_CENTS - 11.0 * sweet_fifth;
        close(wolf, 737.637, 0.001);
        close(wolf - Note::FIFTH.cents(), 35.682, 0.001);
        close(Note::FIFTH.cents() - sweet_fifth, 5.377, 0.001);
    }

    #[test]
    fn the_first_knot() {
        // C and the A over it are the third and fifth harmonics of the F a twelfth below C
        let f = Note::of(1, 3);
        assert_eq!(f.up(Note::of(3, 1)), Note::of(1, 1));
        assert_eq!(f.up(Note::of(5, 1)), Note::of(5, 3));
        assert_eq!(f.cell(), F);
    }
}

mod the_depths {
    use super::*;

    #[test]
    fn the_two_thirds() {
        close(Note::of(5, 4).cents(), 386.314, 0.001);
        close(Note::of(81, 64).cents(), 407.820, 0.001);
        close(Note::of(81, 80).cents(), 21.506, 0.001);
        close(-Note::of(5, 4).off_equal(), 13.686, 0.001);
    }

    #[test]
    fn hums_overtones() {
        close(Note::of(3, 1).hz(REFERENCE_C_HZ), 784.9, 0.05);
        close(Note::of(5, 1).hz(REFERENCE_C_HZ), 1308.1, 0.06);
        close(Note::of(7, 1).hz(REFERENCE_C_HZ), 1831.4, 0.05);
        close(Note::of(9, 1).hz(REFERENCE_C_HZ), 2354.6, 0.1);
        // 4 to 5 to 6 to 7 is a root, its major third, its fifth and its low seventh
        let full = Chord::default().members(Voicing::FULL, 4);
        assert_eq!(full.note_of(E), Some(Note::of(5, 4)));
        assert_eq!(full.note_of(G), Some(Note::of(6, 4)));
        assert_eq!(full.note_of(BB), Some(Note::of(7, 4)));
    }

    #[test]
    fn the_cave_with_two_mouths() {
        let home = IN_C.chord(Degree::Tonic).triad();
        let lean = IN_C.chord(Degree::Dominant).triad();
        let aches = IN_C.chord(Degree::Mediant).triad();
        assert_eq!(aches.cells(), set(&[E, G, B]));
        assert_eq!(aches.cells() & home.cells(), set(&[E, G]));
        assert_eq!(aches.cells() & lean.cells(), set(&[G, B]));
        // from home C moves down to B; from the lean D moves up to E
        let from_home = between(&home, &aches);
        assert_eq!(from_home.of(C).unwrap().motion, Motion::Down);
        assert_eq!(from_home.of(C).unwrap().to.cell(), B);
        let from_lean = between(&lean, &aches);
        assert_eq!(from_lean.of(D).unwrap().motion, Motion::Up);
        assert_eq!(from_lean.of(D).unwrap().to.cell(), E);
        // with Hum's note it is home's own seventh chord, standing on its third
        assert_eq!(
            aches.cells() | Cells::of(IN_C.tonic().cell()),
            set(&[C, E, G, B])
        );
        let under = IN_C.chord(Degree::Mediant).root;
        assert_eq!(IN_C.chord(Degree::Tonic).inversion(under), Inversion::First);
        // its twin: the cave that remembers shares two with home and two with the lift
        let lift = IN_C.chord(Degree::Subdominant).triad();
        let remembers = IN_C.chord(Degree::Submediant).triad();
        assert_eq!((remembers.cells() & home.cells()).count(), 2);
        assert_eq!((remembers.cells() & lift.cells()).count(), 2);
    }

    #[test]
    fn the_axes() {
        for c in [C, A, FS, EB] {
            assert_eq!(axis(C, c), Axis::Tonic);
        }
        for c in [G, E, DB, BB] {
            assert_eq!(axis(C, c), Axis::Dominant);
        }
        for c in [F, D, B, AB] {
            assert_eq!(axis(C, c), Axis::Subdominant);
        }
        // a cave does the job of the land over it
        assert_eq!(IN_C.axis(cave(F)), Axis::Subdominant);
        assert_eq!(IN_C.axis(cave(C)), Axis::Tonic);
        assert_eq!(IN_C.axis(cave(G)), Axis::Dominant);
        // A is three cells clockwise, a quarter turn, and keys three cells apart share four notes
        assert_eq!(clockwise(C, A), 3);
        assert_eq!((IN_C.cells() & Key::new(3).cells()).count(), 4);
    }

    #[test]
    fn the_eight_places_under_the_four_winds() {
        let ring = [
            land(C),
            cave(C),
            land(A),
            cave(A),
            land(FS),
            cave(FS),
            land(EB),
            cave(EB),
            land(C),
        ];
        let names = ["C", "Am", "A", "F#m", "F#", "D#m", "Eb", "Cm", "C"];
        for (cell, name) in ring.into_iter().zip(names) {
            assert_eq!(cell.name(), name);
        }
        // each step moves one note
        for pair in ring.windows(2) {
            let one = IN_C.chord_on(pair[0]).triad().cells();
            let two = IN_C.chord_on(pair[1]).triad().cells();
            assert_eq!(
                (one & two).count(),
                2,
                "{} to {}",
                pair[0].name(),
                pair[1].name()
            );
        }
    }

    #[test]
    fn the_days_ring() {
        // in fifths: F, C, G, D, A, E, B, with six true fifths and one diminished
        let roots = [F, C, G, D, A, E, B];
        let mut bent = 0;
        for i in 0..7 {
            let here = semitone_of(roots[i]);
            let next = semitone_of(roots[(i + 1) % 7]);
            let up = (next + 12 - here) % 12;
            if up == 7 {
                continue;
            }
            assert_eq!(up, 6);
            bent += 1;
        }
        assert_eq!(bent, 1);
        // falling fifths from F: F, B, E, A, D, G, C, which is IV, vii, iii, vi, ii, V, I
        let want = [3, 6, 2, 5, 1, 4, 0];
        let mut at = Degree::Subdominant;
        for index in want {
            let root = IN_C.chord(at).root;
            assert_eq!(IN_C.degree_of(root.cell()).unwrap().index(), index);
            at = at.step(-1);
        }
        assert_eq!(at, Degree::Subdominant);
    }

    #[test]
    fn homes_chord_over_each_ground() {
        let home = IN_C.chord(Degree::Tonic);
        // over the leaning land's G it hangs; over the aching cave's E it slides
        let lean = IN_C.chord(Degree::Dominant).root;
        assert_eq!(home.inversion(lean), Inversion::Second);
        let aches = IN_C.chord(Degree::Mediant).root;
        assert_eq!(home.inversion(aches), Inversion::First);
        assert_eq!(home.inversion(IN_C.tonic()), Inversion::Root);
        // over the remembering cave's A it is A minor with a seventh
        let a_minor_seven = IN_C.chord(Degree::Submediant).members(Voicing::FULL, 4);
        assert_eq!(home.triad().cells() | Cells::of(A), a_minor_seven.cells());
    }

    #[test]
    fn shared_notes_inside_a_key() {
        let six = &Degree::IN_FIFTHS[..6];
        for &one in six {
            for &other in six {
                if one == other {
                    continue;
                }
                let a = IN_C.chord(one);
                let b = IN_C.chord(other);
                let shared = (a.triad().cells() & b.triad().cells()).count();
                let d_a = i32::from(IN_C.degree_of(a.root.cell()).unwrap().index());
                let d_b = i32::from(IN_C.degree_of(b.root.cell()).unwrap().index());
                let want = match (d_b - d_a).rem_euclid(7) {
                    2 | 5 => 2, // a third apart
                    3 | 4 => 1, // a fifth apart
                    _ => 0,     // a step apart
                };
                assert_eq!(shared, want, "{one:?} and {other:?}");
            }
        }
    }

    #[test]
    fn the_ring_of_thirds() {
        let ring = [
            Degree::Tonic,
            Degree::Submediant,
            Degree::Subdominant,
            Degree::Supertonic,
            Degree::LeadingTone,
            Degree::Dominant,
            Degree::Mediant,
            Degree::Tonic,
        ];
        for pair in ring.windows(2) {
            let one = IN_C.chord(pair[0]).triad().cells();
            let two = IN_C.chord(pair[1]).triad().cells();
            assert_eq!((one & two).count(), 2, "{:?} to {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn the_restless_pair_resolves_two_ways() {
        let g7 = IN_C.chord_on(land(G)).members(Voicing::FULL, 4);
        // home: B rises to C and F falls to E
        let home = between(&g7, &IN_C.chord_on(land(C)).triad());
        assert_eq!(home.of(B).unwrap().motion, Motion::Up);
        assert_eq!(home.of(B).unwrap().to.cell(), C);
        assert_eq!(home.of(F).unwrap().motion, Motion::Down);
        assert_eq!(home.of(F).unwrap().to.cell(), E);
        // across the lake: B falls to B flat and F rises to G flat
        let across = between(&g7, &IN_C.chord_on(land(FS)).triad());
        assert_eq!(across.of(B).unwrap().motion, Motion::Down);
        assert_eq!(across.of(B).unwrap().to.cell(), BB);
        assert_eq!(across.of(F).unwrap().motion, Motion::Up);
        assert_eq!(across.of(F).unwrap().to.cell(), FS);
    }

    #[test]
    fn loops_that_miss() {
        let twelve_fifths = Note {
            fifths: 12,
            ..Note::C
        };
        close(twelve_fifths.in_octave().cents(), 23.460, 0.001);
        // four pure minor thirds overshoot an octave, so four descents arrive that much low
        let m3 = Note::MINOR_THIRD;
        let four = m3.up(m3).up(m3).up(m3);
        close(four.cents() - OCTAVE_CENTS, 62.565, 0.001);
        let m = Note::MAJOR_THIRD;
        let three = m.up(m).up(m);
        close(OCTAVE_CENTS - three.cents(), 41.059, 0.001);
    }
}

mod the_wormhole {
    use super::*;

    #[test]
    fn his_six_places_and_the_wheel() {
        let cells = [5, 2, 3, 4, 1, 6];
        for (half_steps, want) in (1..=6).zip(cells) {
            assert_eq!(apart(C, cell_of(half_steps)), want);
        }
    }

    #[test]
    fn minor_eleven_chords() {
        assert_eq!(minor_eleven(C), set(&[C, EB, G, BB, D, F]));
        // two of them n cells apart share six less n
        for n in 1..=6u32 {
            let other = minor_eleven(turned(C, -(n as i32)));
            assert_eq!((minor_eleven(C) & other).count(), 6 - n);
        }
        // his four examples
        assert_eq!(minor_eleven(C) & minor_eleven(BB), set(&[C, EB, F, BB]));
        assert_eq!(minor_eleven(C) & minor_eleven(EB), set(&[EB, F, BB]));
        assert_eq!(minor_eleven(C) & minor_eleven(AB), set(&[EB, BB]));
        assert_eq!(minor_eleven(C) & minor_eleven(DB), set(&[EB]));
    }

    #[test]
    fn hums_c_over_each_root() {
        let flatward = [
            ChordTone::Root,
            ChordTone::Fifth,
            ChordTone::Ninth,
            ChordTone::Thirteenth,
            ChordTone::Third,
            ChordTone::Seventh,
            ChordTone::SharpEleventh,
        ];
        for (n, tone) in (0..).zip(flatward) {
            assert_eq!(IN_C.chord_tone_on(land(turned(C, -n))), tone);
        }
        let sharpward = [
            ChordTone::Eleventh,
            ChordTone::FlatSeventh,
            ChordTone::FlatThird,
            ChordTone::FlatThirteenth,
            ChordTone::FlatNinth,
        ];
        for (n, tone) in (1..).zip(sharpward) {
            assert_eq!(IN_C.chord_tone_on(land(turned(C, n))), tone);
        }
        // each chord is tuned so that his note sits exactly on that floor
        assert_eq!(
            IN_C.chord_on(land(FS)).over_root(IN_C.tonic()),
            Note::of(45, 32)
        );
        assert_eq!(
            IN_C.chord_on(land(G)).over_root(IN_C.tonic()),
            Note::of(4, 3)
        );
        // the table it comes from, and the one placed otherwise
        assert_eq!(TONIC_OVER_ROOT[6], Note::of(45, 32));
        assert_eq!(
            IN_C.chord(Degree::Supertonic).over_root(IN_C.tonic()),
            TONIC_OVER_SUPERTONIC
        );
    }

    #[test]
    fn the_twins() {
        let g7 = IN_C.chord_on(land(G)).members(Voicing::FULL, 4);
        let db7 = IN_C.chord_on(land(DB)).members(Voicing::FULL, 4);
        assert_eq!(g7.role_of(B), Some(Role::Third));
        assert_eq!(g7.role_of(F), Some(Role::Seventh));
        assert_eq!(db7.role_of(F), Some(Role::Third));
        assert_eq!(db7.role_of(B), Some(Role::Seventh));
    }

    #[test]
    fn the_six_safe_notes() {
        // G's natural minor without its sixth note, E flat
        let g_minor = Key::new(-2).cells();
        assert_eq!(g_minor, set(&[G, A, BB, C, D, EB, F]));
        assert_eq!(minor_eleven(G), g_minor & !Cells::of(EB));
    }

    #[test]
    fn the_third_under_home() {
        let chord = IN_C.chord(Degree::Submediant);
        assert_eq!(chord.root, Note::of(5, 6));
        assert_eq!(chord.note(Role::Fifth), Note::of(5, 4));
        // the ground plays the root and the fifth; Hum's own note is the third between them
        assert_eq!(chord.plain(Voicing::OPEN_FIFTH).len(), 2);
        assert_eq!(chord.over_root(IN_C.tonic()), Note::of(6, 5));
        assert_eq!(chord.note(Role::Third), IN_C.tonic());
    }
}

mod the_pulse {
    use super::*;

    #[test]
    fn the_gardens_note_eight_octaves_down() {
        let home = pulse::of(Note::C, REFERENCE_C_HZ);
        close(home, 61.32, 0.005);
        close(home / 60.0, 1.02199, 0.00001);
        close(pulse::beat_seconds(home), 0.9785, 0.00005);
    }

    #[test]
    fn the_six_chords_of_a_day_in_c() {
        let rows = [
            (land(C), 61.32, (1, 1)),
            (land(G), 91.98, (3, 2)),
            (land(F), 81.76, (4, 3)),
            (cave(G), 76.65, (5, 4)),
            (cave(C), 102.20, (5, 3)),
            (cave(F), 68.13, (10, 9)),
        ];
        for (cell, per_minute, stands) in rows {
            let root = IN_C.chord_on(cell).root;
            close(pulse::of(root, REFERENCE_C_HZ), per_minute, 0.005);
            assert_eq!(pulse::against(root, IN_C.tonic()), Some(stands));
        }
    }

    #[test]
    fn the_lands() {
        let sharpward = [61.32, 91.98, 68.98, 103.48, 77.61, 116.41, 87.31];
        for (k, per_minute) in (0..).zip(sharpward) {
            let note = Note {
                fifths: k,
                ..Note::C
            };
            close(pulse::of(note, REFERENCE_C_HZ), per_minute, 0.006);
        }
        let flatward = [81.76, 109.01, 72.68, 96.90, 64.60, 86.13];
        for (k, per_minute) in (1..).zip(flatward) {
            let note = Note {
                fifths: -k,
                ..Note::C
            };
            close(pulse::of(note, REFERENCE_C_HZ), per_minute, 0.006);
        }
        // neighbours are three against two
        let next = Note {
            fifths: 1,
            ..Note::C
        };
        assert_eq!(pulse::against(next, Note::C), Some((3, 2)));
    }

    #[test]
    fn the_gap() {
        let seam = |fifths| pulse::of(Note { fifths, ..Note::C }, REFERENCE_C_HZ);
        let comma = Note {
            fifths: 12,
            octaves: -19,
            ..Note::C
        }
        .ratio();
        close(comma, 531_441.0 / 524_288.0, 1e-12);
        close(seam(6) / seam(-6), comma, 1e-9);
        close(comma, 1.013643, 0.000_000_5);
        let beat_ms = 1000.0 * pulse::beat_seconds(pulse::of(Note::C, REFERENCE_C_HZ));
        close(beat_ms, 978.5, 0.05);
        close(beat_ms * (comma - 1.0), 13.35, 0.005);
        close(1.0 / (comma - 1.0), 73.3, 0.05);
    }

    #[test]
    fn the_same_e_two_ways() {
        close(pulse::of(Note::of(81, 64), REFERENCE_C_HZ), 77.61, 0.005);
        close(pulse::of(Note::of(5, 4), REFERENCE_C_HZ), 76.65, 0.005);
        close(Note::of(81, 64).down(Note::of(5, 4)).cents(), 21.506, 0.001);
    }

    #[test]
    fn hums_body() {
        let beat = pulse::beat_seconds(pulse::of(Note::C, REFERENCE_C_HZ));
        close(beat * 2.0 / 3.0, 0.6523, 0.00005);
        // one tick of the lean's pulse is the same length
        let lean = pulse::beat_seconds(pulse::of(Note::FIFTH, REFERENCE_C_HZ));
        close(lean, beat * 2.0 / 3.0, 1e-9);
        // the lift's jump, three halves as long, is one whole beat
        close((beat * 2.0 / 3.0) * 3.0 / 2.0, beat, 1e-12);
        close(2.0 * pulse::of(Note::C, REFERENCE_C_HZ), 122.64, 0.005);
        close(3.0 * pulse::of(Note::C, REFERENCE_C_HZ), 183.96, 0.005);
    }

    #[test]
    fn a_shut_pipe() {
        // it sounds only odd harmonics, 1, 3 and 5 times its lowest: a root, a fifth over the
        // octave, and a pure third over two octaves
        close(Note::of(3, 1).cents(), OCTAVE_CENTS + 701.955, 0.001);
        close(Note::of(5, 1).cents(), 2.0 * OCTAVE_CENTS + 386.314, 0.001);
        assert_eq!(Note::of(3, 1).cell(), G);
        assert_eq!(Note::of(5, 1).cell(), E);
    }

    #[test]
    fn the_other_anchor() {
        close(72.0 / 60.0 * pulse::SLOWED, 307.2, 1e-9);
        assert_eq!(Note::of(90, 72), Note::of(5, 4));
    }
}
