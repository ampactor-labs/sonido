//! The pedalboard's footswitches and lights, from the switches to the LEDs.
//!
//! `sonido_platform::board_feet` holds the rules and tests each alone. This
//! runs them joined up the way the firmware's control tick joins them
//! (`crates/sonido-daisy/examples/pedalboard.rs`, `control_tick`): the two
//! switches are read into stomps, a stomp switches a pedal, the board
//! follows the panel and plays 10 ms of audio, and the lights show the
//! board.

use sonido_platform::board::{Board, DIRT, MOTION, Panel, SPACE};
use sonido_platform::board_feet::{Feet, Lights, Stomp, Switched, TICK_MS, blink_hz, wink_ticks};
use sonido_registry::EffectRegistry;

const SR: f32 = 48_000.0;
/// One control tick of audio.
const TICK: usize = (SR as usize) * (TICK_MS as usize) / 1000;

/// The pedal: its panel, and everything the firmware keeps behind it.
struct Rig {
    board: Board,
    feet: Feet,
    switched: Switched,
    lights: Lights,
    /// Toggles and knobs. The firmware reads them from the panel; the three
    /// switch states come from `switched`.
    panel: Panel,
}

impl Rig {
    /// Powered on with nothing held, every knob at noon.
    fn new() -> Self {
        let registry = EffectRegistry::new();
        let mut rig = Self {
            board: Board::new(SR, |id| registry.create(id, SR)).expect("every board effect"),
            feet: Feet::new(),
            switched: Switched::ALL_ON,
            lights: Lights::new(),
            panel: Panel::NOON,
        };
        rig.run(20, false, false);
        rig
    }

    /// One control tick, as the firmware runs it. Returns the two LEDs.
    fn tick(&mut self, left_down: bool, right_down: bool) -> [bool; 2] {
        if let Some(stomp) = self.feet.tick(left_down, right_down) {
            self.switched.stomp(stomp);
        }
        self.board.set_panel(&Panel {
            dirt_on: self.switched.dirt,
            motion_on: self.switched.motion,
            space_on: self.switched.space,
            ..self.panel
        });
        let (mut left, mut right) = ([0.0; TICK], [0.0; TICK]);
        self.board.process(&mut left, &mut right);
        self.board.clean();
        self.lights.tick(
            self.board.is_on(DIRT),
            self.board.is_on(SPACE),
            self.board.motion_rate_hz(),
        )
    }

    /// `ticks` control ticks with the switches held as given. Returns the
    /// LEDs at each tick.
    fn run(&mut self, ticks: usize, left_down: bool, right_down: bool) -> Vec<[bool; 2]> {
        (0..ticks)
            .map(|_| self.tick(left_down, right_down))
            .collect()
    }

    /// A stomp: `left` down from tick 0 for `left_ticks` and `right` down
    /// from tick `right_from` for `right_ticks` (0 ticks: not pressed), then
    /// both up long enough for the next stomp to count.
    fn press(&mut self, left_ticks: usize, right_from: usize, right_ticks: usize) {
        let end = left_ticks.max(right_from + right_ticks);
        for t in 0..end {
            self.tick(
                t < left_ticks,
                (right_from..right_from + right_ticks).contains(&t),
            );
        }
        self.run(10, false, false);
    }

    /// A stomp on the left switch alone, the right one alone, or both.
    fn stomp(&mut self, left: bool, right: bool) {
        self.press(if left { 10 } else { 0 }, 0, if right { 10 } else { 0 });
    }

    fn on(&self) -> (bool, bool, bool) {
        (
            self.board.is_on(DIRT),
            self.board.is_on(MOTION),
            self.board.is_on(SPACE),
        )
    }
}

/// The share of ticks each LED was lit.
fn lit(leds: &[[bool; 2]]) -> [f32; 2] {
    [0, 1].map(|led| leds.iter().filter(|l| l[led]).count() as f32 / leds.len() as f32)
}

#[test]
fn the_pedal_powers_on_with_all_three_pedals_on() {
    let rig = Rig::new();
    assert_eq!(rig.on(), (true, true, true));
}

#[test]
fn the_left_switch_is_the_dirt_and_the_right_one_the_space() {
    let mut rig = Rig::new();
    rig.stomp(true, false);
    assert_eq!(rig.on(), (false, true, true));
    rig.stomp(false, true);
    assert_eq!(rig.on(), (false, true, false));
    rig.stomp(true, false);
    rig.stomp(false, true);
    assert_eq!(rig.on(), (true, true, true));
}

/// A single stomp does nothing while the switch is down, however long, and
/// acts at the tick it is let go.
#[test]
fn a_single_stomp_acts_when_the_switch_is_let_go() {
    for held in [5, 30, 300] {
        let mut rig = Rig::new();
        for t in 0..held {
            rig.tick(true, false);
            assert_eq!(rig.on(), (true, true, true), "held, tick {t}");
        }
        rig.tick(false, false);
        assert_eq!(rig.on(), (false, true, true), "let go after {held} ticks");
    }
}

/// Both switches down together at any point switch the motion pedal and
/// leave the dirt and the space as they were: whichever foot lands first,
/// however far apart, and whichever comes up first.
#[test]
fn both_switches_down_together_are_the_motion_and_nothing_else() {
    for (left_ticks, right_from, right_ticks) in [
        (10, 0, 10),   // together
        (10, 3, 10),   // the right one late, and up late
        (30, 10, 5),   // the right one inside the left one's press
        (12, 10, 40),  // a short overlap, then the right one held on
        (200, 150, 5), // a foot resting on the left, then a tap on the right
    ] {
        for mirrored in [false, true] {
            let mut rig = Rig::new();
            let end = left_ticks.max(right_from + right_ticks);
            for t in 0..end {
                let first = t < left_ticks;
                let second = (right_from..right_from + right_ticks).contains(&t);
                let (left, right) = if mirrored {
                    (second, first)
                } else {
                    (first, second)
                };
                rig.tick(left, right);
                assert_eq!(rig.on(), (true, true, true), "nothing until both are up");
            }
            rig.tick(false, false);
            assert_eq!(
                rig.on(),
                (true, false, true),
                "the motion, at the tick both are up"
            );
            rig.run(10, false, false);
            rig.stomp(true, true);
            assert_eq!(rig.on(), (true, true, true), "and on again");
        }
    }
    // Never down together: a stomp each.
    let mut rig = Rig::new();
    rig.press(10, 10, 10);
    assert_eq!(rig.on(), (false, true, false));
}

/// The motion pedal's knob is still its own off: fully left it is off
/// whatever the switch says, and the switch is remembered under it.
#[test]
fn the_motion_knob_fully_left_is_off_under_either_switch_state() {
    let mut rig = Rig::new();
    rig.panel.lower[MOTION] = 0.0;
    rig.run(5, false, false);
    assert_eq!(rig.on(), (true, false, true));
    rig.stomp(true, true);
    rig.panel.lower[MOTION] = 0.5;
    rig.run(5, false, false);
    assert_eq!(rig.on(), (true, false, true), "switched off under the knob");
    rig.stomp(true, true);
    assert_eq!(rig.on(), (true, true, true));
}

/// The four states of the dirt and the space, with the motion off: each
/// light shows its pedal and neither moves.
#[test]
fn with_the_motion_off_each_light_shows_its_pedal() {
    for (dirt, space) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut rig = Rig::new();
        rig.stomp(true, true);
        if !dirt {
            rig.stomp(true, false);
        }
        if !space {
            rig.stomp(false, true);
        }
        assert_eq!(rig.on(), (dirt, false, space));
        let leds = rig.run(300, false, false);
        assert!(leds.iter().all(|&l| l == [dirt, space]), "{dirt} {space}");
    }
}

/// The same four states with the motion on, at the slowest, a middle and the
/// fastest speed of each motion pedal: both lights wink together in time
/// with the speed knob, one to three times a second; a lit light stays lit
/// at least nine tenths of the time and a dark one at most a tenth.
#[test]
fn with_the_motion_on_both_lights_wink_and_still_show_their_pedals() {
    for (dirt, space) in [(true, true), (false, true), (true, false), (false, false)] {
        for position in 0..3u8 {
            for knob in [0.0, 0.5, 1.0] {
                let mut rig = Rig::new();
                rig.panel.toggles[MOTION] = position;
                rig.panel.upper[MOTION] = knob;
                if !dirt {
                    rig.stomp(true, false);
                }
                if !space {
                    rig.stomp(false, true);
                }
                rig.run(20, false, false);
                assert_eq!(rig.on(), (dirt, true, space));
                let hz = rig.board.motion_rate_hz().expect("the motion is on");
                let blink = blink_hz(hz);
                let leds = rig.run(1000, false, false);
                let what = format!("dirt {dirt}, space {space}, pedal {position}, {hz} Hz");

                let winks: Vec<bool> = leds.iter().map(|l| l[0] != dirt).collect();
                assert!(
                    leds.iter().zip(&winks).all(|(l, &w)| (l[1] != space) == w),
                    "{what}: the two wink together"
                );
                for (led, on) in lit(&leds).into_iter().zip([dirt, space]) {
                    if on {
                        assert!(led >= 0.899, "{what}: a lit light lit {led} of the time");
                    } else {
                        assert!(led <= 0.101, "{what}: a dark light lit {led} of the time");
                    }
                }
                let starts: Vec<usize> = (1..winks.len())
                    .filter(|&t| winks[t] && !winks[t - 1])
                    .collect();
                let expected = blink * 10.0;
                assert!(
                    (starts.len() as f32 - expected).abs() <= 1.5,
                    "{what}: {} winks in 10 s, expected {expected}",
                    starts.len()
                );
                let gaps = starts.windows(2).map(|w| w[1] - w[0]);
                let (shortest, longest) = (gaps.clone().min().unwrap(), gaps.max().unwrap());
                assert!(longest <= 101, "{what}: {longest} ticks between winks");
                assert!(shortest >= 33, "{what}: {shortest} ticks between winks");
                let length = winks[starts[0]..].iter().take_while(|&&w| w).count();
                assert_eq!(length, usize::from(wink_ticks(blink)), "{what}");
            }
        }
    }
}

/// A stomp on both is seen the tick the feet come off: the lights go still
/// as the motion goes off, and wink as it comes back.
#[test]
fn the_lights_answer_a_stomp_on_both_at_once() {
    let mut rig = Rig::new();
    rig.run(10, true, true);
    assert_eq!(rig.on(), (true, true, true));
    // Off.
    let leds = rig.tick(false, false);
    assert_eq!(rig.on(), (true, false, true));
    assert_eq!(leds, [true, true]);
    assert!(rig.run(60, false, false).iter().all(|&l| l == [true, true]));
    // On again.
    rig.run(10, true, true);
    let leds = rig.tick(false, false);
    assert_eq!(rig.on(), (true, true, true));
    assert_eq!(leds, [false, false], "a wink at once");
}

/// Switches held as the pedal powers on (the bootloader's chord) are not a
/// stomp when they are let go.
#[test]
fn switches_held_at_power_on_change_nothing() {
    let registry = EffectRegistry::new();
    let mut rig = Rig {
        board: Board::new(SR, |id| registry.create(id, SR)).expect("every board effect"),
        feet: Feet::new(),
        switched: Switched::ALL_ON,
        lights: Lights::new(),
        panel: Panel::NOON,
    };
    rig.run(100, true, true);
    rig.run(20, false, false);
    assert_eq!(rig.on(), (true, true, true));
    rig.stomp(true, false);
    assert_eq!(rig.on(), (false, true, true), "and the switches work");
}

/// The table the documentation quotes: at each motion pedal's slowest and
/// fastest speed, how often the lights blink and how much of the time a
/// light is lit when its pedal is on and when it is off.
///
/// ```sh
/// cargo test -p sonido-platform --test board_feet -- --ignored --nocapture
/// ```
#[test]
#[ignore = "prints a table"]
fn how_the_lights_blink() {
    println!("pedal     speed knob   sweep    blink    wink   lit, pedal on   lit, pedal off");
    for (position, name) in ["chorus", "phaser", "tremolo"].into_iter().enumerate() {
        for (knob, end) in [(0.0, "left"), (1.0, "right")] {
            let mut rig = Rig::new();
            rig.panel.toggles[MOTION] = position as u8;
            rig.panel.upper[MOTION] = knob;
            // Dirt on, space off: LED 1 is a lit light, LED 2 a dark one.
            rig.stomp(false, true);
            rig.run(20, false, false);
            let hz = rig.board.motion_rate_hz().expect("the motion is on");
            let blink = blink_hz(hz);
            // A whole number of blinks, so the shares are exact.
            let ticks = (100.0 / blink * 60.0).round() as usize;
            let [on, off] = lit(&rig.run(ticks, false, false));
            println!(
                "{name:<9} {end:<10} {hz:>5.2} Hz  {blink:>4.2} Hz  {:>3} ms  {:>10.1} %  {:>13.1} %",
                u32::from(wink_ticks(blink)) * TICK_MS,
                100.0 * on,
                100.0 * off,
            );
        }
    }
}

#[test]
fn a_stomp_enum_names_every_switch() {
    // The firmware reads footswitch 1 as left and footswitch 2 as right.
    let mut feet = Feet::new();
    for _ in 0..10 {
        feet.tick(false, false);
    }
    for _ in 0..10 {
        assert_eq!(feet.tick(true, false), None);
    }
    assert_eq!(feet.tick(false, false), Some(Stomp::Left));
    for _ in 0..10 {
        assert_eq!(feet.tick(false, true), None);
    }
    assert_eq!(feet.tick(false, false), Some(Stomp::Right));
}
