//! The pedalboard's two footswitches and the two lights over them.
//!
//! The board has three pedals and two footswitches. The left switch is the
//! dirt, the right one the space, and both stomped together are the motion
//! pedal in the middle. [`Feet`] turns what the two switches read into
//! stomps, [`Switched`] keeps which pedals the stomps have switched on, and
//! [`Lights`] says what the two LEDs show. All count in control ticks: the
//! firmware reads the panel a hundred times a second ([`TICK_MS`]).
//!
//! # Stomps
//!
//! A stomp on one switch could be the first half of a stomp on both, so it
//! waits [`STOMP_WINDOW_TICKS`] (50 ms) for the other switch. If the other
//! goes down in that time, the two are one [`Stomp::Both`], which acts at
//! once. If not, the single stomp acts when the window closes. A switch
//! that is already held down does not make a stomp on the other one a
//! stomp on both.
//!
//! A switch has to be up [`RELEASE_TICKS`] (30 ms) before its next press
//! counts, so a bouncing contact stomps once, and a switch held as the pedal
//! powers on is not a stomp.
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

/// How long a stomp on one footswitch waits for the other, in ticks.
pub const STOMP_WINDOW_TICKS: u8 = 5;

/// A footswitch has to be up this many ticks before its next press counts.
pub const RELEASE_TICKS: u8 = 3;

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

/// The two footswitches, read into stomps.
#[derive(Debug, Clone, Copy)]
pub struct Feet {
    /// Per switch: ticks it has been up (saturating).
    up: [u8; 2],
    /// A press that waits for the other switch: which one it was, and how
    /// many ticks it has waited.
    waiting: Option<(usize, u8)>,
}

impl Default for Feet {
    fn default() -> Self {
        Self::new()
    }
}

impl Feet {
    /// Both switches count as down, so one held at power-on is not a stomp.
    pub const fn new() -> Self {
        Self {
            up: [0; 2],
            waiting: None,
        }
    }

    /// One control tick: whether each switch reads down now. Returns the
    /// stomp that takes effect at this tick, if any.
    pub fn tick(&mut self, left_down: bool, right_down: bool) -> Option<Stomp> {
        let mut pressed = [false; 2];
        for (i, down) in [left_down, right_down].into_iter().enumerate() {
            if down {
                pressed[i] = self.up[i] >= RELEASE_TICKS;
                self.up[i] = 0;
            } else {
                self.up[i] = self.up[i].saturating_add(1);
            }
        }
        let alone = |switch: usize| {
            if switch == 0 {
                Stomp::Left
            } else {
                Stomp::Right
            }
        };
        let Some((first, waited)) = self.waiting else {
            return match pressed {
                [true, true] => Some(Stomp::Both),
                [true, false] | [false, true] => {
                    self.waiting = Some((usize::from(pressed[1]), 0));
                    None
                }
                [false, false] => None,
            };
        };
        if pressed[1 - first] {
            self.waiting = None;
            Some(Stomp::Both)
        } else if pressed[first] {
            // The same switch again before the window closed: the first
            // stomp stands and the second one waits in its place.
            self.waiting = Some((first, 0));
            Some(alone(first))
        } else if waited + 1 >= STOMP_WINDOW_TICKS {
            self.waiting = None;
            Some(alone(first))
        } else {
            self.waiting = Some((first, waited + 1));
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
    use alloc::vec::Vec;

    use super::*;

    /// Run the switches through `ticks` control ticks. `down(tick)` says
    /// whether each switch reads down. Returns every stomp with its tick.
    fn stomps(ticks: usize, down: impl Fn(usize) -> (bool, bool)) -> Vec<(usize, Stomp)> {
        let mut feet = Feet::new();
        // Up long enough for the first press to count.
        for _ in 0..RELEASE_TICKS {
            assert_eq!(feet.tick(false, false), None);
        }
        (0..ticks)
            .filter_map(|t| {
                let (left, right) = down(t);
                feet.tick(left, right).map(|stomp| (t, stomp))
            })
            .collect()
    }

    const WINDOW: usize = STOMP_WINDOW_TICKS as usize;

    #[test]
    fn left_alone_is_the_dirt_after_the_window() {
        let got = stomps(100, |t| ((10..40).contains(&t), false));
        assert_eq!(got, [(10 + WINDOW, Stomp::Left)]);
    }

    #[test]
    fn right_alone_is_the_space_after_the_window() {
        let got = stomps(100, |t| (false, (10..40).contains(&t)));
        assert_eq!(got, [(10 + WINDOW, Stomp::Right)]);
    }

    #[test]
    fn a_tap_shorter_than_the_window_still_counts() {
        let got = stomps(100, |t| (t == 10, false));
        assert_eq!(got, [(10 + WINDOW, Stomp::Left)]);
    }

    /// Whichever switch lands first, and however far inside the window the
    /// other follows, it is one stomp on both, at the tick the second lands.
    #[test]
    fn both_inside_the_window_are_the_motion() {
        for gap in 0..=WINDOW {
            let left_first = stomps(100, |t| {
                ((10..40).contains(&t), (10 + gap..40).contains(&t))
            });
            assert_eq!(left_first, [(10 + gap, Stomp::Both)], "gap {gap}");
            let right_first = stomps(100, |t| {
                ((10 + gap..40).contains(&t), (10..40).contains(&t))
            });
            assert_eq!(right_first, [(10 + gap, Stomp::Both)], "gap {gap}");
        }
    }

    #[test]
    fn one_tick_past_the_window_they_are_two_stomps() {
        let gap = WINDOW + 1;
        let got = stomps(100, |t| {
            ((10..40).contains(&t), (10 + gap..40).contains(&t))
        });
        assert_eq!(
            got,
            [
                (10 + WINDOW, Stomp::Left),
                (10 + gap + WINDOW, Stomp::Right)
            ]
        );
    }

    /// A foot resting on one switch does not turn a stomp on the other into
    /// a stomp on both.
    #[test]
    fn one_held_and_then_the_other_are_two_stomps() {
        let got = stomps(200, |t| ((10..150).contains(&t), (60..80).contains(&t)));
        assert_eq!(
            got,
            [(10 + WINDOW, Stomp::Left), (60 + WINDOW, Stomp::Right)]
        );
        let got = stomps(200, |t| ((60..80).contains(&t), (10..150).contains(&t)));
        assert_eq!(
            got,
            [(10 + WINDOW, Stomp::Right), (60 + WINDOW, Stomp::Left)]
        );
    }

    /// A contact that chatters as it closes and as it opens stomps once.
    #[test]
    fn a_bouncing_contact_stomps_once() {
        // Down, up, down, up, then held; and the same on the way up.
        let bouncy = |t: usize, from: usize| {
            let t = t as isize - from as isize;
            matches!(t, 0 | 2 | 4..=30 | 32 | 34)
        };
        let got = stomps(200, |t| (bouncy(t, 10), false));
        assert_eq!(got, [(10 + WINDOW, Stomp::Left)]);
        // Both switches bouncing, the right one 20 ms behind the left.
        let got = stomps(200, |t| (bouncy(t, 10), bouncy(t, 12)));
        assert_eq!(got, [(12, Stomp::Both)]);
    }

    #[test]
    fn stomps_on_one_switch_a_tenth_of_a_second_apart_both_count() {
        let got = stomps(100, |t| (matches!(t, 10..=12 | 20..=22), false));
        assert_eq!(
            got,
            [(10 + WINDOW, Stomp::Left), (20 + WINDOW, Stomp::Left)]
        );
    }

    /// Both switches held as the pedal powers on start the bootloader, not
    /// a stomp; and once let go, the switches work.
    #[test]
    fn switches_held_at_power_on_are_not_a_stomp() {
        let mut feet = Feet::new();
        for _ in 0..200 {
            assert_eq!(feet.tick(true, true), None);
        }
        for _ in 0..RELEASE_TICKS {
            assert_eq!(feet.tick(false, false), None);
        }
        assert_eq!(feet.tick(true, true), Some(Stomp::Both));
    }

    /// Every pair of stomps, each switch pressed once, in any order and at
    /// any distance: one stomp on both inside the window, otherwise one
    /// stomp each, and never anything else.
    #[test]
    fn two_presses_are_one_stomp_on_both_or_one_each() {
        for left_at in 10..40 {
            for right_at in 10..40 {
                for held in [1, 3, 30] {
                    let got = stomps(120, |t| {
                        (
                            (left_at..left_at + held).contains(&t),
                            (right_at..right_at + held).contains(&t),
                        )
                    });
                    let kinds: Vec<Stomp> = got.iter().map(|&(_, stomp)| stomp).collect();
                    if left_at.abs_diff(right_at) <= WINDOW {
                        assert_eq!(kinds, [Stomp::Both], "{left_at} {right_at} {held}");
                    } else if left_at < right_at {
                        assert_eq!(kinds, [Stomp::Left, Stomp::Right]);
                    } else {
                        assert_eq!(kinds, [Stomp::Right, Stomp::Left]);
                    }
                }
            }
        }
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
