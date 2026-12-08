//! A change of chord: what stays, what leaves, and where it goes. And how a step between a key's
//! chords comes home.
//!
//! The rule of the change: what is in both chords stays where it is, and what leaves moves to the
//! nearest note of the new chord. When both chords sound as many notes, each old note goes to a
//! new one of its own, and of every way of pairing them the one that moves least in all is taken.
//! Nothing here asks for memory.

use crate::Note;
use crate::chord::{MOST_NOTES, Members};
use crate::key::Degree;
use crate::wheel::Cells;

/// What became of one note of the chord that was.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Motion {
    /// It is in the new chord too, and stayed: a common tone. It may have moved by a comma.
    Held,
    /// It rose to the new chord's nearest note.
    Up,
    /// It fell to the new chord's nearest note.
    Down,
}

/// One note's move from the old chord to the new.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Move {
    /// The note as it was.
    pub from: Note,
    /// The new chord's note it became, in the octave nearest where it was.
    pub to: Note,
    /// Whether it stayed, rose or fell.
    pub motion: Motion,
    /// How far it went in equal temperament's half steps, -5 to 6: up is above nought. A tritone
    /// counts as six up.
    pub half_steps: i8,
}

impl Move {
    /// The interval it moved by, upward or downward as it went: the unison, or a comma, for a note
    /// that stayed.
    #[must_use]
    pub fn by(self) -> Note {
        if self.motion == Motion::Down {
            self.from.down(self.to)
        } else {
            self.to.down(self.from)
        }
    }
}

/// A change from one chord's sounding notes to another's.
#[derive(Clone, Copy, Debug)]
pub struct Change {
    moves: [Move; MOST_NOTES],
    len: u8,
    /// The cells the two chords share.
    pub shared: Cells,
    /// The cells of the new chord that no note of the old one stayed on or moved to.
    pub arrived: Cells,
}

impl Change {
    /// Each old note's move, in the old chord's order.
    #[must_use]
    pub fn moves(&self) -> &[Move] {
        &self.moves[..usize::from(self.len)]
    }

    /// What became of the old chord's note of a cell, if it had one.
    #[must_use]
    pub fn of(&self, cell: u8) -> Option<Move> {
        self.moves()
            .iter()
            .copied()
            .find(|m| m.from.cell() == cell % 12)
    }

    /// How many notes the two chords share: their common tones.
    #[must_use]
    pub const fn common_tones(&self) -> u32 {
        self.shared.count()
    }
}

/// The change from one chord's sounding notes to another's.
#[must_use]
pub fn between(from: &Members, to: &Members) -> Change {
    let held = Move {
        from: Note::C,
        to: Note::C,
        motion: Motion::Held,
        half_steps: 0,
    };
    let mut change = Change {
        moves: [held; MOST_NOTES],
        len: from.len() as u8,
        shared: from.cells() & to.cells(),
        arrived: Cells::NONE,
    };
    let (old, new) = (from.notes(), to.notes());
    if !old.is_empty() && old.len() == new.len() {
        // every order of the new notes, in a fixed sequence, so that a tie always falls the same
        // way: to the first order found
        let n = old.len();
        let mut order = [0u8, 1, 2, 3, 4];
        let mut best = order;
        let mut best_cost = u32::MAX;
        loop {
            let cost: u32 = (0..n)
                .map(|i| u32::from(half_steps(old[i], new[usize::from(order[i])]).unsigned_abs()))
                .sum();
            if cost < best_cost {
                best_cost = cost;
                best = order;
            }
            if !next_order(&mut order[..n]) {
                break;
            }
        }
        for i in 0..n {
            change.moves[i] = move_of(old[i], new[usize::from(best[i])]);
        }
    } else {
        for (i, &note) in old.iter().enumerate() {
            // the nearest new note, the first of any that are as near; with none, it stays
            let nearest = new
                .iter()
                .copied()
                .min_by_key(|&to| half_steps(note, to).unsigned_abs());
            change.moves[i] = move_of(note, nearest.unwrap_or(note));
        }
    }
    let reached = change
        .moves()
        .iter()
        .fold(Cells::NONE, |set, m| set | Cells::of(m.to.cell()));
    change.arrived = to.cells() & !reached;
    change
}

/// How many half steps from one note up to the nearest note of another's cell: -5 to 6.
fn half_steps(from: Note, to: Note) -> i8 {
    let d = (i16::from(to.semitone()) - i16::from(from.semitone())).rem_euclid(12) as i8;
    if d > 6 { d - 12 } else { d }
}

fn move_of(from: Note, to: Note) -> Move {
    let steps = half_steps(from, to);
    Move {
        from,
        to: to.near(from),
        motion: match steps {
            0 => Motion::Held,
            1.. => Motion::Up,
            _ => Motion::Down,
        },
        half_steps: steps,
    }
}

/// The next order of a list in the dictionary's sequence, or false when the last has been given.
fn next_order(order: &mut [u8]) -> bool {
    if order.len() < 2 {
        return false;
    }
    let mut i = order.len() - 1;
    while i > 0 && order[i - 1] >= order[i] {
        i -= 1;
    }
    if i == 0 {
        return false;
    }
    let mut j = order.len() - 1;
    while order[j] <= order[i - 1] {
        j -= 1;
    }
    order.swap(i - 1, j);
    order[i..].reverse();
    true
}

/// How a step between a key's chords comes home, or toward it. In theory's words these are the
/// authentic, plagal and deceptive cadences and the circle progression.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cadence {
    /// From the dominant home, V to I: the full close. What leaned springs home.
    Authentic,
    /// From the subdominant home, IV to I: the amen. What rose settles.
    Plagal,
    /// From the dominant to the tonic's relative minor, V to vi: the turn. Things land on their
    /// other side.
    Deceptive,
    /// A fifth falling anywhere else round the key's ring, the leading tone's diminished fifth
    /// among them: one step of the circle progression, the long way home.
    Circle,
}

/// How a step from one of a key's chords to another comes home, if it does.
#[must_use]
pub fn cadence(from: Degree, to: Degree) -> Option<Cadence> {
    match (from, to) {
        _ if from == to => None,
        (Degree::Dominant, Degree::Tonic) => Some(Cadence::Authentic),
        (Degree::Subdominant, Degree::Tonic) => Some(Cadence::Plagal),
        (Degree::Dominant, Degree::Submediant) => Some(Cadence::Deceptive),
        _ if from.step(-1) == to => Some(Cadence::Circle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Cadence, Motion, between, cadence, next_order};
    use crate::Note;
    use crate::chord::{Chord, Quality, Voicing};
    use crate::key::Degree;
    use crate::wheel::Cells;

    #[test]
    fn home_to_its_relative_minor_one_note_moves_g_up_to_a() {
        let home = Chord::default().triad();
        let relative = Chord::new(Note::of(5, 6), Quality::Minor).triad();
        let change = between(&home, &relative);
        assert_eq!(change.common_tones(), 2);
        assert_eq!(change.of(0).unwrap().motion, Motion::Held);
        assert_eq!(change.of(4).unwrap().motion, Motion::Held);
        let g = change.of(1).unwrap();
        assert_eq!(g.motion, Motion::Up);
        assert_eq!(g.half_steps, 2);
        assert_eq!(g.by(), Note::of(10, 9));
        assert_eq!(change.arrived, Cells::NONE);
    }

    #[test]
    fn subdominant_to_dominant_nothing_stays_and_everything_moves_the_same_way() {
        let lift = Chord::new(Note::of(2, 3), Quality::Major).triad();
        let lean = Chord::new(Note::of(3, 4), Quality::Major).triad();
        let change = between(&lift, &lean);
        assert_eq!(change.common_tones(), 0);
        for m in change.moves() {
            assert_eq!(m.motion, Motion::Up);
            assert_eq!(m.half_steps, 2);
        }
    }

    #[test]
    fn home_to_subdominant_one_stays_and_each_other_goes_to_a_note_of_its_own() {
        let home = Chord::default().triad();
        let lift = Chord::new(Note::of(2, 3), Quality::Major).triad();
        let change = between(&home, &lift);
        assert_eq!(change.common_tones(), 1);
        assert_eq!(change.of(4).unwrap().half_steps, 1);
        assert_eq!(change.of(1).unwrap().half_steps, 2);
        assert_eq!(change.arrived, Cells::NONE);
    }

    #[test]
    fn an_open_fifth_gaining_its_third_the_third_arrives() {
        let bare = Chord::default().plain(Voicing::OPEN_FIFTH);
        let warm = Chord::default().plain(Voicing::TRIAD);
        let change = between(&bare, &warm);
        assert_eq!(change.common_tones(), 2);
        assert_eq!(change.arrived, Cells::of(4));
        // and to nothing at all, every note stays where it is
        let silent = Chord::default().members(Voicing::FULL, 0);
        let gone = between(&warm, &silent);
        assert_eq!(gone.moves().len(), 3);
        assert!(
            gone.moves()
                .iter()
                .all(|m| m.motion == Motion::Held && m.to == m.from)
        );
        assert_eq!(between(&silent, &warm).arrived, warm.cells());
    }

    #[test]
    fn every_order_of_five_in_turn() {
        let mut order = [0u8, 1, 2, 3, 4];
        let mut seen = vec![order];
        while next_order(&mut order) {
            assert!(
                seen.last().unwrap() < &order,
                "in the dictionary's sequence"
            );
            seen.push(order);
        }
        assert_eq!(seen.len(), 120);
        assert_eq!(order, [4, 3, 2, 1, 0]);
        assert!(!next_order(&mut [7]));
    }

    #[test]
    fn every_step_round_the_key_and_how_it_comes_home() {
        // the falling fifths round the ring: C to F, F across to B, B to E, E to A, A to D, D to
        // G; and G to C, the authentic cadence
        let circle = [
            (Degree::Tonic, Degree::Subdominant),
            (Degree::Subdominant, Degree::LeadingTone),
            (Degree::LeadingTone, Degree::Mediant),
            (Degree::Mediant, Degree::Submediant),
            (Degree::Submediant, Degree::Supertonic),
            (Degree::Supertonic, Degree::Dominant),
        ];
        let mut counted = [0; 5];
        for from in Degree::IN_FIFTHS {
            for to in Degree::IN_FIFTHS {
                let want = match (from, to) {
                    (Degree::Dominant, Degree::Tonic) => Some(Cadence::Authentic),
                    (Degree::Subdominant, Degree::Tonic) => Some(Cadence::Plagal),
                    (Degree::Dominant, Degree::Submediant) => Some(Cadence::Deceptive),
                    pair if circle.contains(&pair) => Some(Cadence::Circle),
                    _ => None,
                };
                assert_eq!(cadence(from, to), want, "{from:?} to {to:?}");
                counted[match want {
                    Some(Cadence::Authentic) => 0,
                    Some(Cadence::Plagal) => 1,
                    Some(Cadence::Deceptive) => 2,
                    Some(Cadence::Circle) => 3,
                    None => 4,
                }] += 1;
            }
        }
        assert_eq!(counted, [1, 1, 1, 6, 40]);
    }
}
