//! Restarting into the Daisy bootloader (USB DFU) for a firmware update.
//!
//! The Electrosmith bootloader (v6 and later) reads one word at the start of
//! the STM32H750's backup SRAM when it starts. [`INFINITE_TIMEOUT`] there
//! makes it wait in DFU until firmware is flashed, instead of starting the
//! application after its 2.5 s grace period. libDaisy's
//! `System::ResetToBootloader(DAISY_INFINITE_TIMEOUT)` writes the same word
//! (`BootInfo::Type::INF_TIMEOUT`).
//!
//! The word has to reach the SRAM before the reset. Under the Cortex-M7's
//! default memory map, backup SRAM is write-back cacheable, so with the D-cache
//! on, a plain store stays in the cache and the reset discards it: the
//! bootloader then sees no request and gives only the usual 2.5 s.
//! [`sdram::configure_mpu`](crate::sdram::configure_mpu) maps backup SRAM
//! non-cacheable, as libDaisy's `ConfigureMpu` does, and
//! [`enter_daisy_bootloader`] also cleans the word's cache line, so it holds
//! in firmware with any cache and MPU setup.

use core::ptr::{read_volatile, write_volatile};

/// Base of the STM32H750's 4 KB backup SRAM, where the Daisy bootloader
/// reads its boot word.
pub const BACKUP_SRAM_BASE: usize = 0x3880_0000;

/// The boot word that keeps the Daisy bootloader in DFU until firmware is
/// flashed (libDaisy `BootInfo::Type::INF_TIMEOUT`).
pub const INFINITE_TIMEOUT: u32 = 0xB007_4EFA;

/// RCC_AHB4ENR (RCC base `0x5802_4400` + `0xE0`), RM0433.
const RCC_AHB4ENR: *mut u32 = 0x5802_44E0 as *mut u32;
/// RCC_AHB4ENR.BKPRAMEN: backup SRAM clock.
const AHB4ENR_BKPRAMEN: u32 = 1 << 28;
/// PWR_CR1 (PWR base `0x5802_4800`), RM0433.
const PWR_CR1: *mut u32 = 0x5802_4800 as *mut u32;
/// PWR_CR1.DBP: write access to the backup domain, backup SRAM included.
const PWR_CR1_DBP: u32 = 1 << 8;

/// Restart into the Daisy bootloader and keep it in DFU until firmware is
/// flashed (`sonido pedal update`, or `dfu-util -a 0 -s 0x90040000:leave`).
///
/// Writes [`INFINITE_TIMEOUT`] to backup SRAM, cleans its D-cache line, and
/// resets. Interrupts are masked first, so nothing runs between the write and
/// the reset.
#[inline(never)]
pub fn enter_daisy_bootloader() -> ! {
    cortex_m::interrupt::disable();
    unsafe {
        write_volatile(RCC_AHB4ENR, read_volatile(RCC_AHB4ENR) | AHB4ENR_BKPRAMEN);
        write_volatile(PWR_CR1, read_volatile(PWR_CR1) | PWR_CR1_DBP);
        while read_volatile(PWR_CR1) & PWR_CR1_DBP == 0 {}
        write_volatile(BACKUP_SRAM_BASE as *mut u32, INFINITE_TIMEOUT);
        // Out of the D-cache, in case the MPU leaves backup SRAM cacheable.
        // Harmless with the D-cache off or the region non-cacheable.
        let mut cp = cortex_m::Peripherals::steal();
        cp.SCB.clean_dcache_by_address(BACKUP_SRAM_BASE, 4);
    }
    // `sys_reset` issues a DSB before the reset request.
    cortex_m::peripheral::SCB::sys_reset();
}
