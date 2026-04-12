// arch/aarch64.rs — AArch64-specific hardware abstractions

use crate::process::Context;

/// Called from the assembly vector table in `exception.s`.
#[no_mangle]
pub extern "C" fn handle_exception(ctx: *mut Context) {
    let ctx = unsafe { &mut *ctx };
    crate::drivers::uart::print(crate::drivers::uart::color::RED);
    crate::drivers::uart::println("\n[EXCEPTION] Synchronous exception caught — system halted.");
    crate::drivers::uart::println(&alloc::format!("  PC: 0x{:016x}, SP: 0x{:016x}", ctx.elr, ctx.sp));
    crate::drivers::uart::print(crate::drivers::uart::color::RESET);
    loop {
        wait_for_interrupt();
    }
}

/// Called from the assembly vector table when an IRQ fires.
/// Returns the (potentially new) stack pointer for the next task.
#[no_mangle]
pub extern "C" fn handle_irq(ctx: *mut Context) -> *mut Context {
    let irq = crate::drivers::gic::acknowledge_interrupt();
    let mut current_ctx = ctx;

    if irq == 30 {
        // Physical Timer IRQ
        current_ctx = crate::process::timer_tick(current_ctx);
        
        // Reset timer for next tick (10ms)
        set_timer_interval(10);
    }

    crate::drivers::gic::end_of_interrupt(irq);
    current_ctx
}

pub fn init_interrupts() {
    crate::drivers::gic::init();
    crate::drivers::gic::enable_interrupt(30); // Enable Physical Timer
    set_timer_interval(10);
}

fn set_timer_interval(ms: u32) {
    let freq: u64;
    unsafe {
        core::arch::asm!("mrs {f}, cntfrq_el0", f = out(reg) freq);
        let ticks = (freq * ms as u64) / 1000;
        core::arch::asm!(
            "msr cntp_tval_el0, {t}",
            "msr cntp_ctl_el0, {c}",
            t = in(reg) ticks,
            c = in(reg) 1u64, // Enable=1, Imask=0
        );
    }
}

/// Returns milliseconds since boot using the AArch64 system counter.
///
/// # Registers
/// * `CNTPCT_EL0`  — Physical counter value (64-bit, free-running).
/// * `CNTFRQ_EL0`  — Counter frequency in Hz (set by firmware; typically
///   62_500_000 on QEMU virt, but we read it at runtime).
///
/// Formula: `ms = (CNTPCT_EL0 * 1000) / CNTFRQ_EL0`
///
/// Integer-only arithmetic is used to avoid pulling in a software float
/// library into the bare-metal kernel.
#[inline]
pub fn monotonic_ms() -> u64 {
    let count: u64;
    let freq: u64;
    unsafe {
        core::arch::asm!(
            "mrs {cnt}, cntpct_el0",
            "mrs {frq}, cntfrq_el0",
            cnt = out(reg) count,
            frq = out(reg) freq,
            options(nomem, nostack),
        );
    }
    if freq == 0 {
        return 0;
    }
    // Multiply first to preserve precision, capped against overflow by the
    // fact that CNTPCT saturates after ~9.4 years at 62.5 MHz.
    count.wrapping_mul(1000) / freq
}

#[inline(always)]
pub fn wait_for_interrupt() {
    unsafe { core::arch::asm!("wfi", options(nomem, nostack, preserves_flags)) }
}

/// Disables IRQs and returns the previous state (DAIF bits).
#[inline(always)]
pub fn disable_irq() -> usize {
    let state: usize;
    unsafe {
        core::arch::asm!(
            "mrs {tmp}, daif",
            "msr daifset, #2",
            tmp = out(reg) state,
            options(nomem, nostack, preserves_flags),
        );
    }
    state
}

/// Restores the IRQ state from a previous DAIF value.
#[inline(always)]
pub fn restore_irq(state: usize) {
    unsafe {
        core::arch::asm!(
            "msr daif, {tmp}",
            tmp = in(reg) state,
            options(nomem, nostack, preserves_flags),
        );
    }
}
