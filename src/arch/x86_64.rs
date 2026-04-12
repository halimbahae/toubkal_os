// arch/x86_64.rs — x86-64-specific hardware abstractions

use crate::process::Context;

mod idt;

/// Called from the assembly vector table in `exception.s`.
#[no_mangle]
pub extern "C" fn handle_exception(ctx: *mut Context) {
    let ctx = unsafe { &mut *ctx };
    crate::drivers::uart::print(crate::drivers::uart::color::RED);
    crate::drivers::uart::println("\n[EXCEPTION] x86_64 Exception caught — system halted.");
    crate::drivers::uart::println(&alloc::format!("  RIP: 0x{:016x}, RSP: 0x{:016x}", ctx.rip, ctx.rsp));
    crate::drivers::uart::print(crate::drivers::uart::color::RESET);
    loop {
        wait_for_interrupt();
    }
}

/// Called from the assembly vector table when an IRQ fires.
/// Returns the (potentially new) stack pointer for the next task.
#[no_mangle]
pub extern "C" fn handle_irq(ctx: *mut Context) -> *mut Context {
    let mut current_ctx = ctx;
    
    // For now, assuming IRQ 0 (Timer) is the only one enabled in PIC
    let ctx_ref = unsafe { &mut *current_ctx };
    current_ctx = crate::process::timer_tick(ctx_ref);

    // Send EOI to PIC
    unsafe {
        core::arch::asm!("out 0x20, al", in("al") 0x20u8);
    }
    
    current_ctx
}

pub fn init_interrupts() {
    idt::init();
    // Re-enable interrupts on the CPU
    unsafe { core::arch::asm!("sti", options(nomem, nostack, preserves_flags)); }
}

/// Approximate CPU frequency used for RDTSC → ms conversion.

/// Approximate CPU frequency used for RDTSC → ms conversion.
///
/// QEMU TCG emulates instructions at a virtual rate; the host's `cpuid`
/// leaf 0x15 / 0x16 would give the real frequency, but on QEMU it may
/// return 0.  We fall back to a generous constant (1 GHz fictitious) so the
/// numbers are at least monotonically increasing.  On real hardware the
/// kernel startup routine should calibrate this against the PIT or HPET.
const ASSUMED_KHZ: u64 = 1_000_000; // 1 GHz in kHz

/// Read the RDTSC (Time Stamp Counter) register.
#[inline]
fn rdtsc() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!(
            "rdtsc",
            out("eax") lo,
            out("edx") hi,
            options(nomem, nostack, preserves_flags),
        );
    }
    ((hi as u64) << 32) | (lo as u64)
}

/// Returns an approximate number of milliseconds since boot using RDTSC.
///
/// For accurate results you would calibrate `ASSUMED_KHZ` against the PIT
/// during early boot.  This implementation is sufficient for: dmesg
/// timestamps, smoltcp poll intervals, and HTTP timeouts.
#[inline]
pub fn monotonic_ms() -> u64 {
    rdtsc() / ASSUMED_KHZ
}

#[inline(always)]
pub fn wait_for_interrupt() {
    unsafe { core::arch::asm!("hlt", options(nomem, nostack, preserves_flags)) }
}

/// Disables IRQs and returns the previous state (EFLAGS value).
#[inline(always)]
pub fn disable_irq() -> usize {
    let state: usize;
    unsafe {
        core::arch::asm!(
            "pushfq",
            "pop {tmp}",
            "cli",
            tmp = out(reg) state,
            options(nomem, nostack),
        );
    }
    state
}

/// Restores the IRQ state from a previous EFLAGS value.
#[inline(always)]
pub fn restore_irq(state: usize) {
    unsafe {
        core::arch::asm!(
            "push {tmp}",
            "popfq",
            tmp = in(reg) state,
            options(nomem, nostack),
        );
    }
}
