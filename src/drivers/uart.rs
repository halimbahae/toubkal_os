// drivers/uart.rs — Serial console driver
//
// AArch64: PL011 UART at MMIO 0x09000000 (QEMU virt machine)
// x86_64:  16550A-compatible UART at COM1 I/O port 0x3F8 (QEMU/PC)
//
// The public API (`init`, `putchar`, `getchar`, `print`, `println`, …) is
// identical for both architectures so the rest of the kernel is arch-agnostic.

// ── ANSI colour helpers (shared) ─────────────────────────────────────────────
#[allow(dead_code)]
pub mod color {
    pub const RESET:   &str = "\x1b[0m";
    pub const BOLD:    &str = "\x1b[1m";
    pub const DIM:     &str = "\x1b[2m";
    pub const GREEN:   &str = "\x1b[32m";
    pub const CYAN:    &str = "\x1b[36m";
    pub const YELLOW:  &str = "\x1b[33m";
    pub const RED:     &str = "\x1b[31m";
    pub const MAGENTA: &str = "\x1b[35m";
    pub const BLUE:    &str = "\x1b[34m";
    pub const WHITE:   &str = "\x1b[97m";
}

// ─────────────────────────────────────────────────────────────────────────────
// AArch64 — PL011 UART
// ─────────────────────────────────────────────────────────────────────────────
#[cfg(target_arch = "aarch64")]
mod pl011 {
    // Register addresses on the QEMU virt machine.
    const BASE: usize = 0x0900_0000;
    const DR:   usize = BASE; // Data Register
    const FR:   usize = BASE + 0x18; // Flag Register
    const IBRD: usize = BASE + 0x24; // Integer Baud-Rate Divisor
    const FBRD: usize = BASE + 0x28; // Fractional Baud-Rate Divisor
    const LCRH: usize = BASE + 0x2C; // Line Control Register H
    const CR:   usize = BASE + 0x30; // Control Register
    const IMSC: usize = BASE + 0x38; // Interrupt Mask Set/Clear

    // FR bit: RX FIFO Empty — clear when data is ready to read.
    const FR_RXFE: u32 = 1 << 4;

    #[inline(always)]
    unsafe fn rd(addr: usize) -> u32 {
        core::ptr::read_volatile(addr as *const u32)
    }
    #[inline(always)]
    unsafe fn wr(addr: usize, val: u32) {
        core::ptr::write_volatile(addr as *mut u32, val);
    }

    pub fn init() {
        unsafe {
            wr(CR,   0);      // disable UART
            wr(IMSC, 0);      // mask all interrupts
            wr(IBRD, 0);      // baud divisor — QEMU ignores it
            wr(FBRD, 0);
            wr(LCRH, 0x70);   // 8-bit, 1 stop, no parity, FIFOs on
            wr(CR,   0x0301); // UARTEN | TXE | RXE
        }
    }

    #[inline]
    pub fn putchar(c: u8) {
        unsafe { wr(DR, c as u32) }
    }

    #[inline]
    pub fn getchar() -> Option<u8> {
        unsafe {
            if (rd(FR) & FR_RXFE) == 0 {
                Some((rd(DR) & 0xFF) as u8)
            } else {
                None
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// x86_64 — 16550A COM1
// ─────────────────────────────────────────────────────────────────────────────
#[cfg(target_arch = "x86_64")]
mod com1 {
    // COM1 I/O port base (standard PC)
    const COM1: u16 = 0x3F8;

    #[inline]
    unsafe fn outb(port: u16, val: u8) {
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") val,
            options(nomem, nostack, preserves_flags),
        );
    }

    #[inline]
    unsafe fn inb(port: u16) -> u8 {
        let val: u8;
        core::arch::asm!(
            "in al, dx",
            in("dx") port,
            out("al") val,
            options(nomem, nostack, preserves_flags),
        );
        val
    }

    pub fn init() {
        unsafe {
            outb(COM1 + 1, 0x00); // Disable all interrupts
            outb(COM1 + 3, 0x80); // Enable DLAB (set baud rate divisor)
            outb(COM1, 0x03); // Baud rate divisor lo = 3 → 38400 baud
            outb(COM1 + 1, 0x00); //                     hi
            outb(COM1 + 3, 0x03); // 8 bits, no parity, 1 stop bit (DLAB clear)
            outb(COM1 + 2, 0xC7); // Enable FIFO, clear, 14-byte threshold
            outb(COM1 + 4, 0x0B); // IRQs enabled, RTS/DSR set
        }
    }

    /// Busy-wait until the transmit holding register is empty.
    #[inline]
    fn tx_ready() -> bool {
        unsafe { inb(COM1 + 5) & 0x20 != 0 }
    }

    #[inline]
    pub fn putchar(c: u8) {
        // Spin until the UART is ready (QEMU's emulated COM1 never stalls long).
        while !tx_ready() {}
        unsafe { outb(COM1, c); }
    }

    #[inline]
    pub fn getchar() -> Option<u8> {
        // Line Status Register bit 0: Data Ready
        unsafe {
            if inb(COM1 + 5) & 0x01 != 0 {
                Some(inb(COM1))
            } else {
                None
            }
        }
    }
}

// ── Public API — dispatch to the correct backend ──────────────────────────────

pub fn init() {
    #[cfg(target_arch = "aarch64")] pl011::init();
    #[cfg(target_arch = "x86_64")]  com1::init();
}

#[inline]
pub fn putchar(c: u8) {
    #[cfg(target_arch = "aarch64")] pl011::putchar(c);
    #[cfg(target_arch = "x86_64")]  com1::putchar(c);
}

#[inline]
pub fn getchar() -> Option<u8> {
    #[cfg(target_arch = "aarch64")] { pl011::getchar() }
    #[cfg(target_arch = "x86_64")]  { com1::getchar()  }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))] { None }
}

// ── Higher-level helpers ──────────────────────────────────────────────────────

pub fn print(s: &str) {
    for b in s.bytes() { putchar(b); }
}

pub fn println(s: &str) {
    print(s);
    putchar(b'\n');
}

/// Print a `u64` in decimal without any heap allocation.
pub fn print_dec(mut n: u64) {
    if n == 0 { putchar(b'0'); return; }
    let mut buf = [0u8; 20];
    let mut idx = 0usize;
    while n > 0 {
        buf[idx] = b'0' + (n % 10) as u8;
        n /= 10;
        idx += 1;
    }
    for i in (0..idx).rev() { putchar(buf[i]); }
}

/// Print a `u64` in hexadecimal (`0x…`) without heap allocation.
#[allow(dead_code)]
pub fn print_hex(n: u64) {
    const HEX: &[u8] = b"0123456789abcdef";
    print("0x");
    let mut started = false;
    for shift in (0..16).rev() {
        let nibble = ((n >> (shift * 4)) & 0xF) as usize;
        if nibble != 0 || started || shift == 0 {
            putchar(HEX[nibble]);
            started = true;
        }
    }
}
