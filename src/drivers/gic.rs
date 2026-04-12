// drivers/gic.rs — AArch64 GICv2 (Generic Interrupt Controller)
#![cfg(target_arch = "aarch64")]

use core::ptr::{read_volatile, write_volatile};

const GIC_DIST_BASE: usize = 0x08000000;
const GIC_CPU_BASE:  usize = 0x08010000;

const GICD_CTLR: usize = GIC_DIST_BASE;
const GICD_ISENABLER: usize = GIC_DIST_BASE + 0x100;
const GICD_ITARGETSR: usize = GIC_DIST_BASE + 0x800;

const GICC_CTLR: usize = GIC_CPU_BASE;
const GICC_PMR:  usize = GIC_CPU_BASE + 0x4;
const GICC_IAR:  usize = GIC_CPU_BASE + 0x0C;
const GICC_EOIR: usize = GIC_CPU_BASE + 0x10;

pub fn init() {
    unsafe {
        // 1. Disable Distributor
        write_volatile(GICD_CTLR as *mut u32, 0);

        // 2. Set Priority Mask (allow all interrupts)
        write_volatile(GICC_PMR as *mut u32, 0xFF);

        // 3. Enable CPU Interface
        write_volatile(GICC_CTLR as *mut u32, 1);

        // 4. Enable Distributor
        write_volatile(GICD_CTLR as *mut u32, 1);
    }
}

pub fn enable_interrupt(irq: u32) {
    let reg  = (irq / 32) as usize;
    let byte = irq % 32;

    unsafe {
        // Enable bit
        let val = read_volatile((GICD_ISENABLER + reg * 4) as *const u32);
        write_volatile((GICD_ISENABLER + reg * 4) as *mut u32, val | (1 << byte));

        // Route to CPU 0
        let target_reg = (irq / 4) as usize;
        let target_off = (irq % 4) as usize;
        let mut target_val = read_volatile((GICD_ITARGETSR + target_reg * 4) as *const u32);
        target_val &= !(0xFF << (target_off * 8));
        target_val |= 0x01 << (target_off * 8);
        write_volatile((GICD_ITARGETSR + target_reg * 4) as *mut u32, target_val);
    }
}

/// Acknowledges the pending interrupt and returns its ID.
pub fn acknowledge_interrupt() -> u32 {
    unsafe { read_volatile(GICC_IAR as *const u32) & 0x3FF }
}

/// Marks the interrupt as completed.
pub fn end_of_interrupt(irq: u32) {
    unsafe { write_volatile(GICC_EOIR as *mut u32, irq); }
}
