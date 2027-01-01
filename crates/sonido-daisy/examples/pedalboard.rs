//! Pedalboard: three pedals in a row on the Hothouse (Daisy Seed).
//!
//! What you see is what you hear. The panel's three columns are three pedals,
//! in the order the guitar passes through them, and nothing is out of sight:
//! no pages, no saved sounds, no modes.
//!
//! | Column | Toggle up | Toggle middle | Toggle down | Lower knob | Top knob |
//! |--------|-----------|---------------|-------------|------------|----------|
//! | Left, dirt (T1, K4, K1) | Distortion | Bitcrusher | Auto-wah | Drive, crush or sensitivity | Tone, downsample or wah frequency |
//! | Middle, motion (T2, K5, K2) | Chorus | Phaser | Tremolo | Amount (fully left: off) | Speed |
//! | Right, space (T3, K6, K3) | Delay | Delay into plate | Harmonic habitat | Mix | Delay time, or how far the habitat's tail rings on the notes played |
//!
//! | Control | Does |
//! |---------|------|
//! | Left footswitch | Dirt on/off; LED 1 is lit while it is on |
//! | Right footswitch | Space on/off; LED 2 is lit while it is on. Turned off, the echoes and the reverb ring out |
//! | Both footswitches together | Motion on/off. While it sounds, both LEDs blink at its speed |
//! | Both footswitches held at power-on | The USB bootloader (DFU), for a firmware update |
//!
//! A stomp acts when the foot comes off, with no timer in it. One
//! footswitch pressed and let go switches its pedal as it is let go. If both
//! are down together at any point of a press, that press is the motion
//! pedal, which switches when both have been let go, and neither the dirt
//! nor the space changes. The motion pedal is also off whenever its lower
//! knob is fully left, whatever its switch says.
//!
//! The LEDs while the motion pedal sounds: a lit one winks off and a dark
//! one flashes on, both together, for 30 to 60 ms, one to three times a
//! second in time with the speed knob (the sweep's rate, doubled or halved
//! into that range). An LED whose pedal is on is lit nine tenths of the
//! time and one whose pedal is off is dark nine tenths of the time, so each
//! still shows its own pedal. Still LEDs mean the motion pedal is off.
//! `sonido_platform::board_feet` holds the stomp and blink rules, where
//! tests on a computer reach them.
//!
//! The pedal powers on with all three on. `sonido_platform::board` holds what
//! every knob sets and plays it, keeps every position at the loudness of the
//! dry guitar wherever its knobs are (`tests/board_levels.rs` measures it),
//! and keeps what is running inside the CPU rule through every flip. This
//! file is the hardware around it: the audio callback, the panel, the LEDs,
//! USB, and the task that resets a reverb stopped in mid-tail, which is too
//! slow a job for the audio callback.
//!
//! # Against `sonido_pedal`
//!
//! This firmware has no rig list, jam, A/B morph, routings or tap tempo, and
//! plays no rigs from the editor. It never reads or writes the QSPI flash, so
//! the jam, the bank rigs and the last-played rig that `sonido_pedal` saved
//! are still there when that firmware is flashed back.
//!
//! # USB
//!
//! The Seed's USB port answers `sonido_patch::link` like `sonido_pedal`, as
//! far as it applies: `sonido pedal status` reads the CPU load and
//! `sonido pedal update` starts the bootloader. Rig requests are refused.
//!
//! # Build & run
//!
//! ```bash
//! cd crates/sonido-daisy
//! # From RAM with a probe, logging load over RTT:
//! cargo run --release --example pedalboard --features alloc,platform
//! # Or flash for keeps through the Daisy bootloader:
//! cargo objcopy --example pedalboard --release --features alloc,platform -- -O binary pedalboard.bin
//! dfu-util -a 0 -s 0x90040000:leave -D pedalboard.bin
//! ```

#![no_std]
#![no_main]
#![allow(static_mut_refs)]

extern crate alloc;

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, Ordering};

use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32 as hal;
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::{bind_interrupts, peripherals, usb};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::{Channel, TrySendError};
use embassy_time::Timer;
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embedded_alloc::LlffHeap as Heap;
use panic_probe as _;
use static_cell::StaticCell;

use sonido_daisy::audio::{Interface, Running};
use sonido_daisy::bootloader::enter_daisy_bootloader;
use sonido_daisy::controls::HothouseBuffer;
use sonido_daisy::effect_slot::{CONTROL_POLL_EVERY, sanitize_stereo};
use sonido_daisy::hothouse::hothouse_control_task;
use sonido_daisy::{
    BLOCK_SIZE, ClockProfile, SAMPLE_RATE, f32_to_u24, heartbeat, led::UserLed, u24_to_f32,
    usb_task,
};
use sonido_patch::link::{self, ErrorCode, FrameDecoder, Info, Reply, Request, Status};
use sonido_patch::pedal::RigRef;
use sonido_platform::board::{Board, BoardEffect, COLUMNS, DIRT, EFFECTS, MOTION, Panel, SPACE};
use sonido_platform::board_feet::{Feet, Lights, Switched};
use sonido_registry::{EffectRegistry, effect_uid};

bind_interrupts!(struct Irqs {
    OTG_FS => usb::InterruptHandler<peripherals::USB_OTG_FS>;
});

const FIRMWARE: &str = concat!("sonido_pedalboard ", env!("SONIDO_FIRMWARE_VERSION"));

// ── Heap and shared state ───────────────────────────────────────────────────

#[global_allocator]
static HEAP: Heap = Heap::empty();

static CONTROLS: HothouseBuffer = HothouseBuffer::new();

// Which pedals are on, for the load report and the USB status. The audio
// callback keeps the switches themselves ([`Cb::switched`]).
/// The dirt pedal is on (left footswitch).
static DIRT_ON: AtomicBool = AtomicBool::new(true);
/// The space pedal is on (right footswitch).
static SPACE_ON: AtomicBool = AtomicBool::new(true);
/// The motion pedal sounds: switched on (both footswitches together) and
/// its lower knob up.
static MOTION_ON: AtomicBool = AtomicBool::new(false);
/// The toggle position each column plays, for the load report.
static TOGGLES: [AtomicU8; 3] = [AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0)];
/// Set by a USB bootloader request: restart into DFU once the reply is out.
static TO_BOOTLOADER: AtomicBool = AtomicBool::new(false);

// CPU load meter: the callback adds its own cycle count per block (DWT).
static LOAD_SUM: AtomicU32 = AtomicU32::new(0);
static LOAD_BLOCKS: AtomicU32 = AtomicU32::new(0);
static LOAD_PEAK: AtomicU32 = AtomicU32::new(0);
static LOAD_OVER: AtomicU32 = AtomicU32::new(0);
/// Last second's mean and peak, in tenths of a percent (for USB status).
static LAST_MEAN: AtomicU16 = AtomicU16::new(0);
static LAST_PEAK: AtomicU16 = AtomicU16::new(0);
const LOAD_BUDGET: u32 = 480_000_000 / 48_000 * BLOCK_SIZE as u32;

// Level meters for the load report, as f32 bits: the largest input and
// output sample since the last report.
static IN_PEAK: AtomicU32 = AtomicU32::new(0);
static OUT_PEAK: AtomicU32 = AtomicU32::new(0);

/// The board and the callback's own state. Only the audio callback touches
/// them once audio runs; every other task reads the atomics above.
static mut BOARD: Option<Board> = None;
static mut CB: Option<Cb> = None;

/// Effects the board stopped in mid-tail, on their way to [`cleaner_task`]
/// to be reset, and on their way back. Room for every effect, so a hand-over
/// never finds one full.
type Handover = Channel<CriticalSectionRawMutex, (usize, BoardEffect), { EFFECTS.len() }>;
static TO_CLEAN: Handover = Channel::new();
static CLEANED: Handover = Channel::new();

/// The audio task's executor: a spare interrupt (UART4 is unused on the
/// Hothouse) at a priority above thread mode, where every other task runs.
static AUDIO_EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
unsafe fn UART4() {
    unsafe { AUDIO_EXECUTOR.on_interrupt() }
}

/// Everything the audio callback keeps between blocks.
struct Cb {
    left: [f32; BLOCK_SIZE],
    right: [f32; BLOCK_SIZE],
    poll: u16,
    /// The footswitches, read into stomps.
    feet: Feet,
    /// Which pedals the stomps have switched on.
    switched: Switched,
    /// What the two LEDs show.
    lights: Lights,
}

// ── Main ────────────────────────────────────────────────────────────────────

static EP_OUT_BUF: StaticCell<[u8; 256]> = StaticCell::new();
static CONFIG_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static BOS_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static MSOS_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
static CDC_STATE: StaticCell<State> = StaticCell::new();

#[embassy_executor::main]
async fn main(spawner: embassy_executor::Spawner) {
    let config = sonido_daisy::rcc_config(ClockProfile::Performance);
    let p = hal::init(config);

    sonido_daisy::enable_d2_sram();
    sonido_daisy::enable_fpu_ftz();

    // SDRAM heap — 64 MB on FMC bus, separate from D2 SRAM (DMA) bus.
    let mut cp = unsafe { cortex_m::Peripherals::steal() };
    let sdram_ptr = sonido_daisy::init_sdram!(p, &mut cp.MPU, &mut cp.SCB);
    #[allow(unsafe_code)]
    unsafe {
        HEAP.init(sdram_ptr as usize, sonido_daisy::sdram::SDRAM_SIZE);
    }
    sonido_daisy::sdram::enable_dcache();
    sonido_daisy::enable_cycle_counter(&mut cp.DCB, &mut cp.DWT);

    let led = UserLed::new(p.PC7);
    spawner.spawn(heartbeat(led)).unwrap();
    defmt::info!("{}: booting", FIRMWARE);

    let ctrl = sonido_daisy::hothouse_pins!(p);
    spawner
        .spawn(hothouse_control_task(ctrl, &CONTROLS))
        .unwrap();

    // Let the control task read the panel once before anything acts on it.
    Timer::after_millis(30).await;
    if CONTROLS.read_footswitch(0) && CONTROLS.read_footswitch(1) {
        defmt::info!("both footswitches held at power-on: bootloader");
        enter_daisy_bootloader();
    }

    // Every effect is built once, before the codec starts.
    let registry = EffectRegistry::new();
    let mut board = defmt::unwrap!(Board::new(SAMPLE_RATE, |id| registry.create(id, SAMPLE_RATE)));
    board.set_panel(&read_panel(Switched::ALL_ON));
    unsafe {
        BOARD = Some(board);
        CB = Some(Cb {
            left: [0.0; BLOCK_SIZE],
            right: [0.0; BLOCK_SIZE],
            poll: 0,
            // A footswitch held as the pedal starts is not a stomp.
            feet: Feet::new(),
            switched: Switched::ALL_ON,
            lights: Lights::new(),
        });
    }

    // ── USB serial (status and firmware updates) ──
    let driver = usb::Driver::new_fs(
        p.USB_OTG_FS,
        Irqs,
        p.PA12,
        p.PA11,
        EP_OUT_BUF.init([0u8; 256]),
        usb::Config::default(),
    );
    let mut usb_config = embassy_usb::Config::new(0x1209, 0x0001);
    usb_config.manufacturer = Some("Sonido");
    usb_config.product = Some("Sonido Pedal");
    usb_config.serial_number = Some("sonido-pedal");
    let mut builder = embassy_usb::Builder::new(
        driver,
        usb_config,
        CONFIG_DESC.init([0; 256]),
        BOS_DESC.init([0; 256]),
        MSOS_DESC.init([0; 256]),
        CONTROL_BUF.init([0; 64]),
    );
    let class = CdcAcmClass::new(&mut builder, CDC_STATE.init(State::new()), 64);
    spawner.spawn(usb_task(builder.build())).unwrap();
    spawner.spawn(link_task(class)).unwrap();

    // ── Audio ──
    let audio_peripherals = sonido_daisy::audio::AudioPeripherals {
        codec_pins: sonido_daisy::codec_pins!(p),
        sai1: p.SAI1,
        dma1_ch0: p.DMA1_CH0,
        dma1_ch1: p.DMA1_CH1,
    };
    let interface = audio_peripherals
        .prepare_interface(Default::default())
        .await;
    let interface = defmt::unwrap!(interface.start_interface().await);

    spawner.spawn(load_report_task()).unwrap();
    spawner.spawn(cleaner_task()).unwrap();

    interrupt::UART4.set_priority(Priority::P6);
    let audio = AUDIO_EXECUTOR.start(interrupt::UART4);
    audio.spawn(audio_task(interface)).unwrap();
}

/// The panel as it stands: toggles, knobs and what the footswitches have
/// switched on.
fn read_panel(switched: Switched) -> Panel {
    Panel {
        toggles: core::array::from_fn(|t| CONTROLS.read_toggle(t)),
        upper: core::array::from_fn(|k| CONTROLS.read_knob(k)),
        lower: core::array::from_fn(|k| CONTROLS.read_knob(3 + k)),
        dirt_on: switched.dirt,
        motion_on: switched.motion,
        space_on: switched.space,
    }
}

/// The audio loop. It runs on [`AUDIO_EXECUTOR`], above every other task.
#[embassy_executor::task]
async fn audio_task(mut interface: Interface<'static, Running>) {
    defmt::unwrap!(
        interface
            .start_callback(|input, output| {
                let t0 = cortex_m::peripheral::DWT::cycle_count();
                audio_block(input, output);
                let cycles = cortex_m::peripheral::DWT::cycle_count().wrapping_sub(t0);
                LOAD_SUM.fetch_add(cycles, Ordering::Relaxed);
                LOAD_BLOCKS.fetch_add(1, Ordering::Relaxed);
                LOAD_PEAK.fetch_max(cycles, Ordering::Relaxed);
                if cycles > LOAD_BUDGET {
                    LOAD_OVER.fetch_add(1, Ordering::Relaxed);
                }
            })
            .await
    );
}

// ── Audio callback ──────────────────────────────────────────────────────────

fn audio_block(input: &[u32], output: &mut [u32]) {
    let cb = unsafe { CB.as_mut().unwrap() };
    let board = unsafe { BOARD.as_mut().unwrap() };

    let mut in_peak = 0.0f32;
    for i in 0..BLOCK_SIZE {
        let mono = (u24_to_f32(input[i * 2]) + u24_to_f32(input[i * 2 + 1])) * 0.5;
        cb.left[i] = mono;
        cb.right[i] = mono;
        in_peak = in_peak.max(mono.abs());
    }
    board.process(&mut cb.left, &mut cb.right);
    let mut out_peak = 0.0f32;
    for i in 0..BLOCK_SIZE {
        // The board limits its own output short of the converter's clip.
        let (l, r) = sanitize_stereo(cb.left[i], cb.right[i]);
        out_peak = out_peak.max(l.abs()).max(r.abs());
        output[i * 2] = f32_to_u24(l);
        output[i * 2 + 1] = f32_to_u24(r);
    }
    // Positive floats order like their bits.
    IN_PEAK.fetch_max(in_peak.to_bits(), Ordering::Relaxed);
    OUT_PEAK.fetch_max(out_peak.to_bits(), Ordering::Relaxed);

    cb.poll = cb.poll.wrapping_add(1);
    if cb.poll.is_multiple_of(CONTROL_POLL_EVERY) {
        control_tick(cb, board);
    }
}

/// The 100 Hz control tick: footswitches, then the panel, then the LEDs.
fn control_tick(cb: &mut Cb, board: &mut Board) {
    // Left is the dirt, right the space, both together the motion.
    let stomp = cb
        .feet
        .tick(CONTROLS.read_footswitch(0), CONTROLS.read_footswitch(1));
    if let Some(stomp) = stomp {
        cb.switched.stomp(stomp);
    }

    // Reverbs reset by the cleaner come back before the panel is followed,
    // so one that is wanted plays at this tick.
    while let Ok((index, effect)) = CLEANED.try_receive() {
        board.give_clean(index, effect);
    }
    board.set_panel(&read_panel(cb.switched));
    while let Some((index, effect)) = board.take_dirty() {
        // The channel holds every effect, so it is never full. If it ever
        // were, the effect goes back as it is: a stale tail, not a pedal
        // lost.
        if let Err(TrySendError::Full((index, effect))) = TO_CLEAN.try_send((index, effect)) {
            board.give_clean(index, effect);
        }
    }
    DIRT_ON.store(board.is_on(DIRT), Ordering::Relaxed);
    MOTION_ON.store(board.is_on(MOTION), Ordering::Relaxed);
    SPACE_ON.store(board.is_on(SPACE), Ordering::Relaxed);
    for (column, toggle) in TOGGLES.iter().enumerate() {
        toggle.store(board.position(column) as u8, Ordering::Relaxed);
    }

    // Each LED shows the pedal over its footswitch, and both blink while
    // the motion pedal sounds.
    let lit = cb.lights.tick(
        board.is_on(DIRT),
        board.is_on(SPACE),
        board.motion_rate_hz(),
    );
    for (led, lit) in lit.into_iter().enumerate() {
        CONTROLS.write_led(led, if lit { 1.0 } else { 0.0 });
    }
}

// ── Cleaner ─────────────────────────────────────────────────────────────────

/// Resets effects the board stopped in mid-tail. A reset zeroes a reverb's
/// delay lines, about 100 KB in SDRAM: milliseconds of work, which here, in
/// thread mode, the audio callback simply interrupts.
#[embassy_executor::task]
async fn cleaner_task() {
    loop {
        let (index, mut effect) = TO_CLEAN.receive().await;
        effect.reset();
        CLEANED.send((index, effect)).await;
    }
}

// ── USB link ────────────────────────────────────────────────────────────────

static DECODER: StaticCell<FrameDecoder> = StaticCell::new();
static TX: StaticCell<[u8; 256]> = StaticCell::new();

#[embassy_executor::task]
async fn link_task(mut class: CdcAcmClass<'static, usb::Driver<'static, peripherals::USB_OTG_FS>>) {
    let decoder = DECODER.init(FrameDecoder::new());
    let tx = TX.init([0u8; 256]);
    loop {
        class.wait_connection().await;
        defmt::info!("USB link connected");
        loop {
            let mut packet = [0u8; 64];
            let Ok(n) = class.read_packet(&mut packet).await else {
                break;
            };
            let mut got = None;
            decoder.feed(&packet[..n], |f| got = Some(f.kind));
            let Some(kind) = got else {
                continue;
            };
            let (reply, reply_arg, payload) = handle(kind);
            let Some(total) = link::encode_frame(reply as u8, reply_arg, &payload, tx) else {
                continue;
            };
            let mut ok = true;
            for chunk in tx[..total].chunks(64) {
                if class.write_packet(chunk).await.is_err() {
                    ok = false;
                    break;
                }
            }
            if ok && total % 64 == 0 {
                ok = class.write_packet(&[]).await.is_ok();
            }
            if !ok {
                break;
            }
            if TO_BOOTLOADER.load(Ordering::Acquire) {
                // Let the reply reach the host before the port goes away.
                Timer::after_millis(50).await;
                enter_daisy_bootloader();
            }
        }
        defmt::info!("USB link disconnected");
    }
}

/// Answer one request: (reply kind, argument, payload). This firmware has no
/// rigs, so it says who it is, reports its load and starts the bootloader;
/// every rig request is refused.
fn handle(kind: u8) -> (Reply, u8, Vec<u8>) {
    match Request::from_byte(kind) {
        Some(Request::Hello) => {
            let info = Info {
                protocol: link::PROTOCOL_VERSION,
                slot_count: 0,
                factory_count: 0,
                active: RigRef::Jam,
                effects: EFFECTS.iter().filter_map(|id| effect_uid(id)).collect(),
                firmware: FIRMWARE.into(),
            };
            (Reply::Info, 0, info.encode())
        }
        Some(Request::Status) => {
            let status = Status {
                active: RigRef::Jam,
                bypassed: !(DIRT_ON.load(Ordering::Relaxed)
                    || SPACE_ON.load(Ordering::Relaxed)
                    || MOTION_ON.load(Ordering::Relaxed)),
                morph: 0,
                load_mean: LAST_MEAN.load(Ordering::Relaxed),
                load_peak: LAST_PEAK.load(Ordering::Relaxed),
            };
            (Reply::Status, 0, status.encode().to_vec())
        }
        Some(Request::Bootloader) => {
            TO_BOOTLOADER.store(true, Ordering::Release);
            (Reply::Ok, 0, Vec::new())
        }
        _ => (Reply::Error, ErrorCode::Unsupported as u8, Vec::new()),
    }
}

// ── Load report ─────────────────────────────────────────────────────────────

#[embassy_executor::task]
async fn load_report_task() {
    loop {
        Timer::after_secs(1).await;
        let sum = LOAD_SUM.swap(0, Ordering::Relaxed);
        let blocks = LOAD_BLOCKS.swap(0, Ordering::Relaxed);
        let peak = LOAD_PEAK.swap(0, Ordering::Relaxed);
        let over = LOAD_OVER.swap(0, Ordering::Relaxed);
        if blocks == 0 {
            continue;
        }
        let pct_x10 = |c: u32| (u64::from(c) * 1000 / u64::from(LOAD_BUDGET)) as u16;
        let (mean, peak) = (pct_x10(sum / blocks), pct_x10(peak));
        LAST_MEAN.store(mean, Ordering::Relaxed);
        LAST_PEAK.store(peak, Ordering::Relaxed);
        // Peak levels over the last second, in tenths of a dB (dBFS).
        let db = |bits: u32| (200.0 * libm::log10f(f32::from_bits(bits).max(1e-6))) as i32;
        let name = |column: usize| {
            COLUMNS[column][usize::from(TOGGLES[column].load(Ordering::Relaxed))].name
        };
        defmt::info!(
            "load mean={}.{}% peak={}.{}% over_budget={}/{}  in peak={}dB out peak={}dB (tenths)  {}={} {}={} {}={}",
            mean / 10,
            mean % 10,
            peak / 10,
            peak % 10,
            over,
            blocks,
            db(IN_PEAK.swap(0, Ordering::Relaxed)),
            db(OUT_PEAK.swap(0, Ordering::Relaxed)),
            name(DIRT),
            DIRT_ON.load(Ordering::Relaxed),
            name(MOTION),
            MOTION_ON.load(Ordering::Relaxed),
            name(SPACE),
            SPACE_ON.load(Ordering::Relaxed)
        );
    }
}
