//! `no_std` sample-accurate Arpeggiator & Euclidean Pattern Engine.
//!
//! Designed to run directly on an audio thread with zero heap allocation,
//! driving any polyphonic synth while keeping tempo locked to `TempoContext`.

/// Maximum simultaneous held/latched input notes.
pub const MAX_ARP_NOTES: usize = 16;

/// Maximum emitted events per single step (chord pulse can emit up to 8 notes).
pub const MAX_STEP_EVENTS: usize = 16;

/// Arpeggio playback pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArpPattern {
    /// Ascending pitch order.
    #[default]
    Up,
    /// Descending pitch order.
    Down,
    /// Bounce up and down without repeating turnarounds.
    UpDown,
    /// Deterministic pseudo-random note selection.
    Random,
    /// Pulse the full held chord rhythmically.
    ChordPulse,
    /// Bjorklund Euclidean rhythm (`hits` pulses evenly spaced across `steps`).
    Euclidean {
        /// Active pulse count (`1..=steps`).
        hits: u8,
        /// Pattern cycle length (`2..=16`).
        steps: u8,
    },
}

/// Rhythmic step subdivision relative to BPM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArpDivision {
    /// Quarter notes (1 step per beat).
    Quarter,
    /// Eighth notes (2 steps per beat).
    #[default]
    Eighth,
    /// Eighth-note triplets (3 steps per beat).
    EighthTriplet,
    /// Sixteenth notes (4 steps per beat).
    Sixteenth,
}

impl ArpDivision {
    /// Number of steps per quarter-note beat.
    pub const fn steps_per_beat(self) -> f32 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 2.0,
            Self::EighthTriplet => 3.0,
            Self::Sixteenth => 4.0,
        }
    }

    /// Short uppercase display label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
        }
    }
}

/// Event emitted by [`Arpeggiator::advance_block`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArpEvent {
    /// Trigger note `(midi_note, velocity)`.
    NoteOn(u8, u8),
    /// Release note `midi_note`.
    NoteOff(u8),
}

/// Bjorklund/Euclidean pulse predicate: evenly distributes `hits` pulses over `steps`.
///
/// Step `0` always triggers when `hits > 0`, matching standard drum/synth
/// Euclidean step sequencers (e.g., `E(3, 8) = [x . . x . . x .]`).
#[inline]
pub fn euclidean_hit(step: usize, hits: u8, steps: u8) -> bool {
    let s = usize::from(steps.max(1));
    let k = usize::from(hits).min(s);
    if k == 0 {
        return false;
    }
    if k >= s {
        return true;
    }
    let idx = step % s;
    ((idx * k) % s) < k
}

/// Sample-accurate, zero-allocation arpeggiator & Euclidean step engine.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct Arpeggiator {
    sample_rate: f32,
    enabled: bool,
    latch: bool,
    pattern: ArpPattern,
    division: ArpDivision,
    bpm: f32,
    octave_span: u8,
    gate: f32,
    swing: f32,

    /// Physically held notes (note, velocity).
    phys_notes: [(u8, u8); MAX_ARP_NOTES],
    phys_len: usize,
    /// Latched chord notes used when `latch == true`.
    latched_notes: [(u8, u8); MAX_ARP_NOTES],
    latched_len: usize,
    /// True after all physical keys have been released while latched (next press starts a fresh chord).
    latch_replace_armed: bool,

    /// Notes currently sounding from the last triggered step.
    sounding: [u8; MAX_ARP_NOTES],
    sounding_len: usize,

    step_index: usize,
    note_cursor: usize,
    sample_pos: f32,
    step_len_samples: f32,
    gate_off_sample: f32,
    gate_active: bool,
    rng: u32,
}

impl Arpeggiator {
    /// Create a new arpeggiator at `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let mut arp = Self {
            sample_rate: sample_rate.max(8000.0),
            enabled: false,
            latch: false,
            pattern: ArpPattern::Up,
            division: ArpDivision::Eighth,
            bpm: 120.0,
            octave_span: 2,
            gate: 0.65,
            swing: 0.0,
            phys_notes: [(0, 0); MAX_ARP_NOTES],
            phys_len: 0,
            latched_notes: [(0, 0); MAX_ARP_NOTES],
            latched_len: 0,
            latch_replace_armed: false,
            sounding: [0; MAX_ARP_NOTES],
            sounding_len: 0,
            step_index: 0,
            note_cursor: 0,
            sample_pos: 0.0,
            step_len_samples: 12_000.0,
            gate_off_sample: 7_800.0,
            gate_active: false,
            rng: 0x1340_CAFE,
        };
        arp.recalc_timing();
        arp
    }

    /// Update sample rate.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.recalc_timing();
    }

    /// Enable or disable the arpeggiator.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if enabled {
                self.step_index = 0;
                self.note_cursor = 0;
                // Trigger immediately on the next block if notes are present.
                self.sample_pos = self.step_len_samples;
            }
        }
    }

    /// Whether the arpeggiator is enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Enable or disable chord latch/hold.
    pub fn set_latch(&mut self, latch: bool) {
        if self.latch == latch {
            return;
        }
        self.latch = latch;
        if latch {
            self.latched_notes = self.phys_notes;
            self.latched_len = self.phys_len;
            self.latch_replace_armed = self.phys_len == 0;
        } else {
            self.latched_len = 0;
            self.latch_replace_armed = false;
        }
    }

    /// Whether chord latch is enabled.
    pub fn is_latched(&self) -> bool {
        self.latch
    }

    /// Set playback pattern.
    pub fn set_pattern(&mut self, pattern: ArpPattern) {
        self.pattern = pattern;
    }

    /// Current playback pattern.
    pub fn pattern(&self) -> ArpPattern {
        self.pattern
    }

    /// Set rhythmic division.
    pub fn set_division(&mut self, division: ArpDivision) {
        self.division = division;
        self.recalc_timing();
    }

    /// Current division.
    pub fn division(&self) -> ArpDivision {
        self.division
    }

    /// Set tempo in BPM (`40.0..=240.0`).
    pub fn set_bpm(&mut self, bpm: f32) {
        self.bpm = bpm.clamp(40.0, 240.0);
        self.recalc_timing();
    }

    /// Current BPM.
    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    /// Set octave span (`1..=3`).
    pub fn set_octave_span(&mut self, span: u8) {
        self.octave_span = span.clamp(1, 3);
    }

    /// Current octave span.
    pub fn octave_span(&self) -> u8 {
        self.octave_span
    }

    /// Set note gate fraction (`0.1..=0.95`).
    pub fn set_gate(&mut self, gate: f32) {
        self.gate = gate.clamp(0.1, 0.95);
        self.recalc_timing();
    }

    /// Current gate fraction.
    pub fn gate(&self) -> f32 {
        self.gate
    }

    /// Set swing amount (`0.0..=0.5`, shifts odd steps later).
    pub fn set_swing(&mut self, swing: f32) {
        self.swing = swing.clamp(0.0, 0.5);
    }

    /// Current swing amount.
    pub fn swing(&self) -> f32 {
        self.swing
    }

    /// Current step index (useful for visual step rings).
    pub fn current_step(&self) -> usize {
        self.step_index
    }

    /// Register a physical key press.
    pub fn key_down(&mut self, note: u8, velocity: u8) {
        if self.latch && self.latch_replace_armed {
            self.latched_len = 0;
            self.latch_replace_armed = false;
        }
        Self::insert_sorted(&mut self.phys_notes, &mut self.phys_len, note, velocity);
        if self.latch {
            Self::insert_sorted(
                &mut self.latched_notes,
                &mut self.latched_len,
                note,
                velocity,
            );
        }
        if self.active_pool().len() == 1 && self.enabled {
            self.step_index = 0;
            self.note_cursor = 0;
            self.sample_pos = self.step_len_samples;
        }
    }

    /// Register a physical key release.
    pub fn key_up(&mut self, note: u8) {
        Self::remove_note(&mut self.phys_notes, &mut self.phys_len, note);
        if self.latch && self.phys_len == 0 {
            self.latch_replace_armed = true;
        }
    }

    /// Clear all held and latched notes and flush sounding note-offs into `out`.
    pub fn clear_all(&mut self, out: &mut [ArpEvent]) -> usize {
        self.phys_len = 0;
        self.latched_len = 0;
        self.latch_replace_armed = false;
        self.flush_sounding(out)
    }

    /// Release any currently sounding arp notes (e.g., when turning arp off).
    pub fn flush_sounding(&mut self, out: &mut [ArpEvent]) -> usize {
        let mut n = 0;
        for i in 0..self.sounding_len {
            if n < out.len() {
                out[n] = ArpEvent::NoteOff(self.sounding[i]);
                n += 1;
            }
        }
        self.sounding_len = 0;
        self.gate_active = false;
        n
    }

    /// Advance the arpeggiator by `frames` audio samples, writing emitted events
    /// into `out` and returning the event count.
    pub fn advance_block(&mut self, frames: usize, out: &mut [ArpEvent]) -> usize {
        let mut written = 0;
        if !self.enabled {
            if self.sounding_len > 0 {
                return self.flush_sounding(out);
            }
            return 0;
        }

        if self.active_pool().is_empty() {
            if self.sounding_len > 0 {
                return self.flush_sounding(out);
            }
            return 0;
        }

        let prev_pos = self.sample_pos;
        self.sample_pos += frames as f32;

        // Release gate if we crossed gate_off_sample inside this block.
        if self.gate_active
            && prev_pos < self.gate_off_sample
            && self.sample_pos >= self.gate_off_sample
        {
            written += self.flush_sounding(&mut out[written..]);
        }

        // Trigger next step if we crossed the current step boundary.
        let swung_len = self.current_step_len();
        if self.sample_pos >= swung_len {
            self.sample_pos -= swung_len;
            if self.sample_pos >= swung_len {
                self.sample_pos = 0.0;
            }
            if self.sounding_len > 0 {
                written += self.flush_sounding(&mut out[written..]);
            }
            written += self.trigger_step(&mut out[written..]);
            self.step_index = self.step_index.wrapping_add(1);
            self.gate_off_sample = self.current_step_len() * self.gate;
        }

        written
    }

    fn active_pool(&self) -> &[(u8, u8)] {
        if self.latch && self.latched_len > 0 {
            &self.latched_notes[..self.latched_len]
        } else {
            &self.phys_notes[..self.phys_len]
        }
    }

    fn recalc_timing(&mut self) {
        let steps_per_sec = (self.bpm / 60.0) * self.division.steps_per_beat();
        self.step_len_samples = (self.sample_rate / steps_per_sec).max(256.0);
        self.gate_off_sample = self.step_len_samples * self.gate;
    }

    fn current_step_len(&self) -> f32 {
        let delta = self.step_len_samples * self.swing * 0.5;
        if self.step_index.is_multiple_of(2) {
            self.step_len_samples + delta
        } else {
            (self.step_len_samples - delta).max(256.0)
        }
    }

    fn trigger_step(&mut self, out: &mut [ArpEvent]) -> usize {
        // Build expanded octave pool on the stack (max 16 * 3 = 48).
        let mut expanded = [(0u8, 0u8); MAX_ARP_NOTES * 3];
        let mut exp_len = 0usize;
        let pool_len = self.active_pool().len();
        if pool_len == 0 {
            return 0;
        }
        for oct in 0..usize::from(self.octave_span) {
            for i in 0..pool_len {
                let (n, v) = self.active_pool()[i];
                let shifted = u16::from(n) + (oct as u16) * 12;
                if shifted <= 120 && exp_len < expanded.len() {
                    expanded[exp_len] = (shifted as u8, v);
                    exp_len += 1;
                }
            }
        }
        if exp_len == 0 {
            return 0;
        }

        let mut written = 0;
        self.sounding_len = 0;

        match self.pattern {
            ArpPattern::ChordPulse => {
                for &(n, v) in &expanded[..pool_len] {
                    if written < out.len() && self.sounding_len < MAX_ARP_NOTES {
                        out[written] = ArpEvent::NoteOn(n, v);
                        written += 1;
                        self.sounding[self.sounding_len] = n;
                        self.sounding_len += 1;
                    }
                }
                self.gate_active = self.sounding_len > 0;
            }
            ArpPattern::Euclidean { hits, steps } => {
                if !euclidean_hit(self.step_index, hits, steps) {
                    self.gate_active = false;
                    return 0;
                }
                let (n, v) = expanded[self.note_cursor % exp_len];
                self.note_cursor = self.note_cursor.wrapping_add(1);
                if written < out.len() {
                    out[written] = ArpEvent::NoteOn(n, v);
                    written += 1;
                    self.sounding[0] = n;
                    self.sounding_len = 1;
                    self.gate_active = true;
                }
            }
            ArpPattern::Up | ArpPattern::Down | ArpPattern::UpDown | ArpPattern::Random => {
                let idx = match self.pattern {
                    ArpPattern::Up => self.note_cursor % exp_len,
                    ArpPattern::Down => (exp_len - 1) - (self.note_cursor % exp_len),
                    ArpPattern::UpDown => {
                        if exp_len <= 1 {
                            0
                        } else {
                            let cycle = (exp_len - 1) * 2;
                            let pos = self.note_cursor % cycle;
                            if pos < exp_len { pos } else { cycle - pos }
                        }
                    }
                    ArpPattern::Random => self.next_rand_usize() % exp_len,
                    _ => 0,
                };
                self.note_cursor = self.note_cursor.wrapping_add(1);
                let (n, v) = expanded[idx];
                if written < out.len() {
                    out[written] = ArpEvent::NoteOn(n, v);
                    written += 1;
                    self.sounding[0] = n;
                    self.sounding_len = 1;
                    self.gate_active = true;
                }
            }
        }
        written
    }

    fn insert_sorted(buf: &mut [(u8, u8); MAX_ARP_NOTES], len: &mut usize, note: u8, vel: u8) {
        for slot in buf.iter_mut().take(*len) {
            if slot.0 == note {
                slot.1 = vel;
                return;
            }
        }
        if *len >= MAX_ARP_NOTES {
            return;
        }
        buf[*len] = (note, vel);
        *len += 1;
        // Insertion sort keeps notes ascending by pitch.
        let mut i = *len - 1;
        while i > 0 && buf[i - 1].0 > buf[i].0 {
            buf.swap(i - 1, i);
            i -= 1;
        }
    }

    fn remove_note(buf: &mut [(u8, u8); MAX_ARP_NOTES], len: &mut usize, note: u8) {
        if let Some(pos) = buf[..*len].iter().position(|&(n, _)| n == note) {
            for i in pos..(*len - 1) {
                buf[i] = buf[i + 1];
            }
            *len -= 1;
        }
    }

    fn next_rand_usize(&mut self) -> usize {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euclidean_rhythms_match_bjorklund_spacing() {
        let e38: [bool; 8] = core::array::from_fn(|i| euclidean_hit(i, 3, 8));
        assert_eq!(e38.iter().filter(|&&b| b).count(), 3);
        assert!(e38[0]);

        let e58: [bool; 8] = core::array::from_fn(|i| euclidean_hit(i, 5, 8));
        assert_eq!(e58.iter().filter(|&&b| b).count(), 5);
        assert!(e58[0]);

        let e716: [bool; 16] = core::array::from_fn(|i| euclidean_hit(i, 7, 16));
        assert_eq!(e716.iter().filter(|&&b| b).count(), 7);
    }

    #[test]
    fn arp_up_and_latch_replace() {
        let mut arp = Arpeggiator::new(48_000.0);
        arp.set_bpm(120.0);
        arp.set_division(ArpDivision::Eighth); // 0.25s = 12,000 samples
        arp.set_octave_span(1);
        arp.set_pattern(ArpPattern::Up);
        arp.set_enabled(true);
        arp.set_latch(true);

        arp.key_down(60, 100);
        arp.key_down(64, 100);
        arp.key_down(67, 100);
        arp.key_up(60);
        arp.key_up(64);
        arp.key_up(67);

        let mut events = [ArpEvent::NoteOff(0); 16];
        let mut notes = [0u8; 4];
        let mut seen = 0;
        for _ in 0..400 {
            let n = arp.advance_block(128, &mut events);
            for ev in &events[..n] {
                if let ArpEvent::NoteOn(note, _) = *ev
                    && seen < notes.len()
                {
                    notes[seen] = note;
                    seen += 1;
                }
            }
            if seen == 4 {
                break;
            }
        }
        assert_eq!(notes, [60, 64, 67, 60]);

        // Pressing a fresh chord while latched replaces the old chord cleanly.
        arp.key_down(62, 100);
        let mut saw_d = false;
        for _ in 0..150 {
            let n = arp.advance_block(128, &mut events);
            for ev in &events[..n] {
                if matches!(*ev, ArpEvent::NoteOn(62, _)) {
                    saw_d = true;
                }
            }
        }
        assert!(saw_d);
    }
}
