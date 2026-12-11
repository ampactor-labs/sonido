//! `MultiSynth` never asks for memory once it is built: notes struck and let go, every factory
//! patch loaded in turn, blocks rendered. A game or a plugin renders it on a real-time thread, where
//! an allocation can stall the sound. This file is its own test program, with an allocator that
//! counts what the test's own thread asks for.

// A global allocator is unsafe to implement; this one only counts and hands every call to the
// system's.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use sonido_synth::{FACTORY_PATCHES, MultiSynth};

struct Counting;

static ASKED: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

fn note() {
    if COUNTING.with(Cell::get) {
        ASKED.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

#[test]
fn multisynth_never_asks_for_memory_once_built() {
    let mut synth: Box<MultiSynth<4>> = Box::new(MultiSynth::new(48_000.0));
    let (mut left, mut right) = (vec![0.0f32; 128], vec![0.0f32; 128]);
    COUNTING.with(|c| c.set(true));
    for patch in FACTORY_PATCHES {
        synth.load_patch(*patch);
        for (k, note) in [48u8, 55, 60, 67, 72].into_iter().enumerate() {
            synth.note_on(note, 100);
            synth.process_block(&mut left, &mut right);
            if k % 2 == 1 {
                synth.note_off(note);
            }
        }
        synth.all_notes_off();
        for _ in 0..8 {
            synth.process_block(&mut left, &mut right);
        }
    }
    COUNTING.with(|c| c.set(false));
    assert_eq!(ASKED.load(Ordering::Relaxed), 0, "memory asked for");
}
