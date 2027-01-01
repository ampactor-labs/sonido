//! The pedalboard's two footswitches and the two lights over them.
//!
//! The board has three pedals and two footswitches. The left switch is the
//! dirt, the right one the space, and both pressed together are the motion
//! pedal in the middle. [`Feet`] turns what the two switches read into
//! stomps, [`Switched`] keeps which pedals the stomps have switched on, and
//! [`Lights`] says what the two LEDs show. All count in control ticks: the
//! firmware reads the panel a hundred times a second ([`TICK_MS`]).
//!
//! # Stomps
//!
//! A stomp acts when the foot comes off, and no timer decides anything:
//!
//! - One switch pressed and let go is a stomp on that switch, at the tick it
//!   is let go.
//! - If both switches are down together at any point of a press, that press
//!   is a stomp on both, [`Stomp::Both`], at the tick the second of them is
//!   let go. It makes no difference which went down first, how far apart, or
//!   which is let go first, and neither the dirt nor the space changes.
//!
//! A contact chatters as it closes and as it opens, so a switch's reading is
//! believed only once it has kept its state [`BOUNCE_TICKS`] (30 ms): after a
//! switch closes, an open reading within 30 ms is not a release, and after it
//! opens, a closed reading within 30 ms is not a press. Nothing waits on
//! that: a switch that has been down 30 ms is let go at the first tick it
//! reads open. Only a press shorter than 30 ms counts when its 30 ms are
//! up.
//!
//! A switch held as the pedal powers on is not a press, and letting it go is
//! not a stomp.
//!
//! # Lights
//!
//! The left light is the dirt and the right one the space: lit while its
//! pedal is on. While the motion pedal sounds, both lights blip together in
//! time with its speed knob: a lit light winks off and a dark light flashes
//! on, for a tenth of the blink's period and 30 to 60 ms. A light whose
//! pedal is on is therefore lit nine tenths of the time or more, and a light
//! whose pedal is off is dark nine tenths of the time or more, so which of
//! the dirt and the space are on reads at every speed. Still lights mean the
//! motion pedal is off.
//!
//! The blink keeps between one and three a second ([`blink_hz`]): a slower
//! sweep blinks at twice, four, eight or sixteen times its rate, so a glance
//! always catches a blink, and a faster one at half or a quarter of its
//! rate, so the blips stay short against the time between them. The blink
//! shows the sweep's rate, not where the sweep is.

/// One control tick, in milliseconds.
pub const TICK_MS: u32 = 10;

/// A footswitch has to have kept its state this many ticks before a reading
/// the other way is believed: contact chatter is shorter.
pub const BOUNCE_TICKS: u8 = 3;

/// The shortest a light winks, in ticks. The task that drives the LEDs
/// looks every 10 ms on a clock of its own, so a wink shows a tick shorter
/// or longer than it is.
pub const WINK_MIN_TICKS: u8 = 3;

/// The longest a light winks, in ticks.
pub const WINK_MAX_TICKS: u8 = 6;

/// The fewest and the most blinks a second.
pub const BLINK_HZ: (f32, f32) = (1.0, 3.0);

/// The slowest and fastest sweep [`blink_hz`] takes as it is, in hertz. The
/// board's own speeds run from 0.1 to 12 Hz.
const SWEEP_HZ: (f32, f32) = (0.01, 100.0);

/// What the footswitches were stomped for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stomp {
    /// The left footswitch alone: the dirt.
    Left,
    /// The right footswitch alone: the space.
    Right,
    /// Both together: the motion.
    Both,
}

/// One footswitch with its contact chatter taken out.
#[derive(Debug, Clone, Copy)]
struct Switch {
    /// It is down.
    down: bool,
    /// Ticks it has been in this state (saturating).
    ticks: u8,
    /// It has been seen up since power-on. Until then it is not a press.
    live: bool,
}

impl Switch {
    /// As the pedal powers on: taken for held, and ready to be read as up.
    const fn new() -> Self {
        Self {
            down: true,
            ticks: BOUNCE_TICKS,
            live: false,
        }
    }

    /// One reading. Returns whether the switch counts as pressed now.
    fn read(&mut self, reads_down: bool) -> bool {
        self.ticks = self.ticks.saturating_add(1);
        if reads_down != self.down && self.ticks >= BOUNCE_TICKS {
            self.down = reads_down;
            self.ticks = 0;
        }
        self.live |= !self.down;
        self.down && self.live
    }
}

/// The two footswitches, read into stomps.
#[derive(Debug, Clone, Copy)]
pub struct Feet {
    switches: [Switch; 2],
    /// Per switch: it was pressed at the last tick.
    down: [bool; 2],
    /// Both switches have been down together in the press under way.
    both: bool,
}

impl Default for Feet {
    fn default() -> Self {
        Self::new()
    }
}

impl Feet {
    /// As the pedal powers on: a switch held now is not a press.
    pub const fn new() -> Self {
        Self {
            switches: [Switch::new(); 2],
            down: [false; 2],
            both: false,
        }
    }

    /// One control tick: whether each switch reads down now. Returns the
    /// stomp that takes effect at this tick, if any.
    pub fn tick(&mut self, left_down: bool, right_down: bool) -> Option<Stomp> {
        let was = self.down;
        self.down = [
            self.switches[0].read(left_down),
            self.switches[1].read(right_down),
        ];
        if self.down == [true, true] {
            self.both = true;
        }
        let let_go = [was[0] && !self.down[0], was[1] && !self.down[1]];
        if self.both {
            // A press with both in it ends when neither is down.
            if self.down == [false, false] {
                self.both = false;
                return Some(Stomp::Both);
            }
            None
        } else if let_go[0] {
            Some(Stomp::Left)
        } else if let_go[1] {
            Some(Stomp::Right)
        } else {
            None
        }
    }
}

/// Which of the three pedals the footswitches have switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switched {
    /// The dirt (left footswitch).
    pub dirt: bool,
    /// The motion (both footswitches together).
    pub motion: bool,
    /// The space (right footswitch).
    pub space: bool,
}

impl Switched {
    /// All three on, as the pedal powers on.
    pub const ALL_ON: Self = Self {
        dirt: true,
        motion: true,
        space: true,
    };

    /// A stomp turns its pedal on if it was off and off if it was on.
    pub fn stomp(&mut self, stomp: Stomp) {
        let pedal = match stomp {
            Stomp::Left => &mut self.dirt,
            Stomp::Right => &mut self.space,
            Stomp::Both => &mut self.motion,
        };
        *pedal = !*pedal;
    }
}

/// The rate the lights blink at for a sweep at `hz`: the sweep's own rate,
/// doubled until it is at least once a second, or halved until it is at
/// most three a second ([`BLINK_HZ`]).
pub fn blink_hz(hz: f32) -> f32 {
    // `max` then `min` rather than `clamp`: a NaN comes out as the slowest.
    let mut blink = hz.max(SWEEP_HZ.0).min(SWEEP_HZ.1);
    while blink < BLINK_HZ.0 {
        blink *= 2.0;
    }
    while blink > BLINK_HZ.1 {
        blink *= 0.5;
    }
    blink
}

/// How long a wink lasts in a blink at `blink_hz`, in ticks: a tenth of the
/// period, within [`WINK_MIN_TICKS`] and [`WINK_MAX_TICKS`].
pub fn wink_ticks(blink_hz: f32) -> u8 {
    let period_ticks = 1000.0 / (TICK_MS as f32 * blink_hz);
    ((period_ticks * 0.1) as u8).clamp(WINK_MIN_TICKS, WINK_MAX_TICKS)
}

/// What the two LEDs show.
#[derive(Debug, Clone, Copy)]
pub struct Lights {
    /// The motion pedal sounded at the last tick.
    blinking: bool,
    /// Where the blink is in its period, 0 to 1.
    phase: f32,
    /// Ticks the wink under way still lasts.
    wink: u8,
}

impl Default for Lights {
    fn default() -> Self {
        Self::new()
    }
}

impl Lights {
    /// Still lights.
    pub const fn new() -> Self {
        Self {
            blinking: false,
            phase: 0.0,
            wink: 0,
        }
    }

    /// One control tick. `dirt` and `space`: whether each pedal is on.
    /// `motion_hz`: the rate the motion pedal sweeps at while it sounds,
    /// `None` while it is off. Returns whether LED 1 and LED 2 are lit.
    ///
    /// A blink starts with its wink, so the lights answer at once when the
    /// motion pedal comes on.
    pub fn tick(&mut self, dirt: bool, space: bool, motion_hz: Option<f32>) -> [bool; 2] {
        let Some(hz) = motion_hz else {
            self.blinking = false;
            self.wink = 0;
            return [dirt, space];
        };
        let blink = blink_hz(hz);
        if self.blinking {
            self.phase += blink * (TICK_MS as f32 * 0.001);
        } else {
            self.blinking = true;
            self.phase = 1.0;
        }
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.wink = wink_ticks(blink);
        }
        let winking = self.wink > 0;
        self.wink = self.wink.saturating_sub(1);
        [dirt != winking, space != winking]
    }
}

#[cfg(test)]
mod tests {
    use alloc::{format, vec::Vec};

    use super::*;

    /// Run the switches through `ticks` control ticks from power-on with
    /// nothing held. `down(tick)` says whether each switch reads down.
    /// Returns every stomp with its tick.
    fn stomps(ticks: usize, down: impl Fn(usize) -> (bool, bool)) -> Vec<(usize, Stomp)> {
        let mut feet = Feet::new();
        for _ in 0..10 {
            assert_eq!(feet.tick(false, false), None);
        }
        (0..ticks)
            .filter_map(|t| {
                let (left, right) = down(t);
                feet.tick(left, right).map(|stomp| (t, stomp))
            })
            .collect()
    }

    #[test]
    fn one_switch_acts_at_the_tick_it_is_let_go() {
        // Down from tick 10, first read up at tick 40.
        let got = stomps(100, |t| ((10..40).contains(&t), false));
        assert_eq!(got, [(40, Stomp::Left)]);
        let got = stomps(100, |t| (false, (10..40).contains(&t)));
        assert_eq!(got, [(40, Stomp::Right)]);
    }

    /// However long it is held, a switch does nothing until it is let go,
    /// and then acts once.
    #[test]
    fn a_long_hold_acts_once_when_let_go() {
        for held in [5, 50, 500, 3000] {
            let got = stomps(held + 50, |t| ((10..10 + held).contains(&t), false));
            assert_eq!(got, [(10 + held, Stomp::Left)], "held {held} ticks");
        }
    }

    /// Both down together at any point, in either order, overlapping by any
    /// amount, let go in either order: one stomp on both, at the tick the
    /// second is let go, and nothing for the dirt or the space. Not down
    /// together: a stomp each, each at its own release.
    #[test]
    fn both_down_together_are_the_motion_when_both_are_let_go() {
        let lengths = [4, 7, 20, 60];
        for left_at in (10..70).step_by(3) {
            for right_at in (10..70).step_by(3) {
                for left_held in lengths {
                    for right_held in lengths {
                        let (left_up, right_up) = (left_at + left_held, right_at + right_held);
                        let got = stomps(200, |t| {
                            (
                                (left_at..left_up).contains(&t),
                                (right_at..right_up).contains(&t),
                            )
                        });
                        let what =
                            format!("left {left_at}..{left_up}, right {right_at}..{right_up}");
                        if left_at < right_up && right_at < left_up {
                            assert_eq!(got, [(left_up.max(right_up), Stomp::Both)], "{what}");
                        } else if left_up <= right_at {
                            assert_eq!(
                                got,
                                [(left_up, Stomp::Left), (right_up, Stomp::Right)],
                                "{what}"
                            );
                        } else {
                            assert_eq!(
                                got,
                                [(right_up, Stomp::Right), (left_up, Stomp::Left)],
                                "{what}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// One held, the other stomped, the first let go later: they were down
    /// together, so it is the motion, when the last one comes up.
    #[test]
    fn one_held_and_then_the_other_is_a_stomp_on_both() {
        let got = stomps(300, |t| ((10..200).contains(&t), (60..80).contains(&t)));
        assert_eq!(got, [(200, Stomp::Both)]);
        let got = stomps(300, |t| ((60..80).contains(&t), (10..200).contains(&t)));
        assert_eq!(got, [(200, Stomp::Both)]);
    }

    /// One let go and pressed again while the other stays down is still the
    /// same press: one stomp on both at the end.
    #[test]
    fn a_press_with_both_in_it_is_one_stomp_however_the_feet_shift() {
        let got = stomps(300, |t| {
            (
                (10..40).contains(&t) || (60..90).contains(&t),
                (20..120).contains(&t),
            )
        });
        assert_eq!(got, [(120, Stomp::Both)]);
    }

    /// A contact that chatters as it closes and as it opens stomps once, at
    /// the first tick it reads open after the press.
    #[test]
    fn a_bouncing_contact_stomps_once() {
        // Closes at `from` with two ticks of chatter, opens at `from + 30`
        // with two ticks of chatter.
        let bouncy = |t: usize, from: usize| {
            let t = t as isize - from as isize;
            matches!(t, 0 | 2..=29 | 31)
        };
        let got = stomps(200, |t| (bouncy(t, 10), false));
        assert_eq!(got, [(40, Stomp::Left)]);
        let got = stomps(200, |t| (false, bouncy(t, 10)));
        assert_eq!(got, [(40, Stomp::Right)]);
        // Both bouncing, the right one 20 ms behind the left.
        let got = stomps(200, |t| (bouncy(t, 10), bouncy(t, 12)));
        assert_eq!(got, [(42, Stomp::Both)]);
        // Every pattern of chatter in the 20 ms after closing and after
        // opening: still one stomp, at the first open reading.
        for closing in 0..4u8 {
            for opening in 0..4u8 {
                let got = stomps(200, |t| {
                    let down = match t {
                        10 => true,
                        11 => closing & 1 != 0,
                        12 => closing & 2 != 0,
                        13..=39 => true,
                        40 => false,
                        41 => opening & 1 != 0,
                        42 => opening & 2 != 0,
                        _ => false,
                    };
                    (down, false)
                });
                assert_eq!(got, [(40, Stomp::Left)], "chatter {closing} {opening}");
            }
        }
    }

    /// A press shorter than the chatter time counts once, when the 30 ms
    /// since it began are up.
    #[test]
    fn a_tap_shorter_than_the_bounce_time_still_counts_once() {
        let bounce = usize::from(BOUNCE_TICKS);
        for held in 1..bounce {
            let got = stomps(100, |t| ((10..10 + held).contains(&t), false));
            assert_eq!(got, [(10 + bounce, Stomp::Left)], "held {held} ticks");
        }
        // At the chatter time and beyond, the release is the first open
        // reading, with nothing added.
        for held in bounce..10 {
            let got = stomps(100, |t| ((10..10 + held).contains(&t), false));
            assert_eq!(got, [(10 + held, Stomp::Left)], "held {held} ticks");
        }
    }

    #[test]
    fn stomps_on_one_switch_one_after_the_other_each_count() {
        let got = stomps(100, |t| (matches!(t, 10..=15 | 20..=25), false));
        assert_eq!(got, [(16, Stomp::Left), (26, Stomp::Left)]);
    }

    /// Both switches held as the pedal powers on start the bootloader: they
    /// are not a press, and letting them go is not a stomp. Once let go, the
    /// switches work.
    #[test]
    fn switches_held_at_power_on_are_not_a_stomp() {
        for (left, right) in [(true, true), (true, false), (false, true)] {
            let mut feet = Feet::new();
            for _ in 0..200 {
                assert_eq!(feet.tick(left, right), None);
            }
            for _ in 0..10 {
                assert_eq!(feet.tick(false, false), None, "letting go");
            }
            for _ in 0..10 {
                assert_eq!(feet.tick(true, true), None);
            }
            assert_eq!(feet.tick(false, false), Some(Stomp::Both));
        }
        // One held since power-on does not turn a stomp on the other into a
        // stomp on both: it was never pressed.
        let mut feet = Feet::new();
        let got: Vec<Stomp> = (0..100)
            .filter_map(|t| feet.tick(true, (20..40).contains(&t)))
            .collect();
        assert_eq!(got, [Stomp::Right]);
    }

    #[test]
    fn each_stomp_switches_its_own_pedal() {
        let mut switched = Switched::ALL_ON;
        switched.stomp(Stomp::Left);
        assert_eq!(
            (switched.dirt, switched.motion, switched.space),
            (false, true, true)
        );
        switched.stomp(Stomp::Both);
        assert_eq!(
            (switched.dirt, switched.motion, switched.space),
            (false, false, true)
        );
        switched.stomp(Stomp::Right);
        assert_eq!(
            (switched.dirt, switched.motion, switched.space),
            (false, false, false)
        );
        for stomp in [Stomp::Left, Stomp::Both, Stomp::Right] {
            switched.stomp(stomp);
        }
        assert_eq!(switched, Switched::ALL_ON);
    }

    // ── Lights ──────────────────────────────────────────────────────────────

    const STATES: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];
    /// The board's slowest, middle and fastest speeds: phaser, chorus and
    /// tremolo at each end and at noon.
    const SPEEDS: [f32; 9] = [0.1, 0.15, 0.45, 0.8, 1.5, 4.0, 5.0, 8.0, 12.0];

    #[test]
    fn with_the_motion_off_the_lights_are_still() {
        for (dirt, space) in STATES {
            let mut lights = Lights::new();
            for _ in 0..500 {
                assert_eq!(lights.tick(dirt, space, None), [dirt, space]);
            }
        }
    }

    /// With the motion on, both lights wink together: each shows its pedal
    /// except during the wink, which turns both over. The wink is short
    /// enough that a lit light is lit at least nine tenths of the time and a
    /// dark one at most a tenth, and comes one to three times a second.
    #[test]
    fn with_the_motion_on_both_lights_wink_together() {
        for (dirt, space) in STATES {
            for hz in SPEEDS {
                let mut lights = Lights::new();
                let blink = blink_hz(hz);
                let ticks = 3000;
                let mut winks = Vec::new();
                for _ in 0..ticks {
                    let [one, two] = lights.tick(dirt, space, Some(hz));
                    assert_eq!(one != dirt, two != space, "the two wink together");
                    winks.push(one != dirt);
                }
                let turned_over = winks.iter().filter(|&&w| w).count() as f32 / ticks as f32;
                assert!(
                    turned_over <= 0.101,
                    "{hz} Hz: winking {turned_over} of the time"
                );
                // Every wink lasts what `wink_ticks` says, and they come at
                // the blink's rate.
                let starts: Vec<usize> = (0..ticks)
                    .filter(|&t| winks[t] && (t == 0 || !winks[t - 1]))
                    .collect();
                for &start in &starts[..starts.len() - 1] {
                    let length = winks[start..].iter().take_while(|&&w| w).count();
                    assert_eq!(length, usize::from(wink_ticks(blink)), "{hz} Hz");
                }
                let expected = blink * ticks as f32 / 100.0;
                assert!(
                    (starts.len() as f32 - expected).abs() <= 1.5,
                    "{hz} Hz: {} winks in 30 s, expected {expected}",
                    starts.len()
                );
                let gaps = starts.windows(2).map(|w| w[1] - w[0]);
                let (shortest, longest) = (gaps.clone().min().unwrap(), gaps.max().unwrap());
                assert!(longest <= 101, "{hz} Hz: {longest} ticks between winks");
                assert!(shortest >= 33, "{hz} Hz: {shortest} ticks between winks");
            }
        }
    }

    #[test]
    fn the_lights_answer_at_once_when_the_motion_goes_on_or_off() {
        let mut lights = Lights::new();
        assert_eq!(lights.tick(true, false, None), [true, false]);
        // On: the first tick is already a wink.
        assert_eq!(lights.tick(true, false, Some(0.8)), [false, true]);
        // Off in mid-wink: still at the next tick.
        assert_eq!(lights.tick(true, false, None), [true, false]);
        assert_eq!(lights.tick(true, false, None), [true, false]);
        // And on again: a wink again.
        assert_eq!(lights.tick(true, false, Some(0.8)), [false, true]);
    }

    /// A slow sweep blinks at 2, 4, 8 or 16 times its rate and a fast one
    /// at a half or a quarter of it, so the blink is always one to three a
    /// second.
    #[test]
    fn the_blink_is_the_sweeps_rate_doubled_or_halved_into_one_to_three_a_second() {
        for (hz, blink) in [
            (0.1, 1.6),
            (0.15, 1.2),
            (0.45, 1.8),
            (0.8, 1.6),
            (1.0, 1.0),
            (1.5, 1.5),
            (3.0, 3.0),
            (4.0, 2.0),
            (5.0, 2.5),
            (8.0, 2.0),
            (12.0, 3.0),
        ] {
            assert!((blink_hz(hz) - blink).abs() < 1e-4, "{hz} Hz");
        }
        // Nothing a knob could send stops the lights or hangs the tick.
        for odd in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            let blink = blink_hz(odd);
            assert!((1.0..=3.0).contains(&blink), "{odd}: {blink}");
        }
    }

    #[test]
    fn a_wink_is_a_tenth_of_the_blink_within_30_and_60_ms() {
        for (blink, ticks) in [(1.0, 6), (1.2, 6), (1.6, 6), (2.0, 5), (2.5, 4), (3.0, 3)] {
            assert_eq!(wink_ticks(blink), ticks, "{blink} Hz");
        }
    }
}
