// arch/mod.rs — Architecture-specific abstractions
//
// Provides a single public API that higher-level kernel code can call without
// knowing anything about the underlying hardware:
//
//   * `monotonic_ms()` — milliseconds since boot, sourced from a hardware
//     performance counter.
//
// Each architecture submodule implements the concrete version.

#[cfg(target_arch = "aarch64")]
mod aarch64;
#[cfg(target_arch = "aarch64")]
pub use aarch64::{monotonic_ms, wait_for_interrupt, disable_irq, restore_irq, init_interrupts};

#[cfg(target_arch = "x86_64")]
mod x86_64;
#[cfg(target_arch = "x86_64")]
pub use x86_64::{monotonic_ms, wait_for_interrupt, disable_irq, restore_irq, init_interrupts};

// Fallback for any other architecture (e.g. unit-test builds on the host).
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn monotonic_ms() -> u64 { 0 }
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn wait_for_interrupt() {}
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn disable_irq() -> usize { 0 }
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn restore_irq(_state: usize) {}
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn init_interrupts() {}
