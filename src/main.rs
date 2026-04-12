// src/main.rs — ToubkalOS kernel entry point
//
// Boot sequence:
//   1. UART initialised (serial console is live)
//   2. Heap allocator initialised  
//   3. VFS path state reset
//   4. In-memory virtual filesystem seeded with default directories/files
//   5. Cooperative scheduler initialised, background task spawned
//   6. VirtIO devices probed (block, net, GPU, input)
//   7. FAT32 partition mounted at /hd
//   8. Boot banner printed
//   9. Interactive shell started (this becomes Task 0)
//
// The background task (Task 1) runs the network stack poll loop.

#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

use core::panic::PanicInfo;

mod arch;
mod drivers;
mod fs;
mod gui;
mod mm;
mod net;
mod process;
mod shell;

// Redundant handle_exception removed - now in arch::aarch64 / arch::x86_64


/// Kernel entry point — called from the boot stub (`boot.s` / `boot_x86_64.s`).
#[no_mangle]
pub extern "C" fn kernel_main() -> ! {
    // 1. Hardware console
    drivers::uart::init();

    // 2. Heap allocator
    mm::init();

    // 3-4. Filesystem
    fs::path::init();
    fs::vfs::init();

    // 5. Preemptive scheduler + background network task
    process::init();
    process::spawn(background_task);
    
    // 5b. Hardware interrupts (Preemption begins here)
    arch::init_interrupts();
    drivers::dmesg::log("kernel: Preemptive scheduling active (100 Hz)");

    // 6. VirtIO bus probe
    drivers::dmesg::log("kernel: Booting ToubkalOS v0.2 (multi-arch)");
    drivers::virtio::probe();

    // 7. Mount persistent storage
    match fs::fat::mount() {
        Ok(()) => {}
        Err(e) => drivers::dmesg::log(&alloc::format!("fs: mount skipped — {}", e)),
    }

    // 8. Boot banner
    let cyan   = drivers::uart::color::CYAN;
    let yellow = drivers::uart::color::YELLOW;
    let reset  = drivers::uart::color::RESET;

    drivers::uart::print(cyan);
    drivers::uart::println(r#"
  _______            _     _         _  ____   _____ 
 |__   __|___  _   _| |__ | | ____ _| |/ __ \ / ____|
    | | / _ \| | | | '_ \| |/ / _` | | |  | | (___  
    | || (_) | |_| | |_) |   < (_| | | |  | |\___ \ 
    |_| \___/ \__,_|_.__/|_|\_\__,_|_|\____/ |____/ 
    "#);

    drivers::uart::print(yellow);
    drivers::uart::println("    ================================================================");
    drivers::uart::println("      The Sovereign Operating System — open source, multi-arch      ");
    drivers::uart::println("      MIT / Apache-2.0 — https://github.com/halimbahae/toubkal_os    ");
    drivers::uart::println("    ================================================================");
    drivers::uart::print(reset);

    // 9. Auto-launch GUI if GPU is detected, otherwise fallback to shell
    let has_gpu = crate::drivers::virtio_gpu::GPU.lock().is_some();
    if has_gpu {
        drivers::uart::println("\n[INIT] VirtIO GPU detected. Entering graphical mode...");
        crate::gui::launch_desktop();
    } else {
        drivers::uart::println("\n[SHELL] Welcome to ToubkalOS. Type 'help' for commands.");
        shell::readline::loop_input();
    }

    loop {
        crate::arch::wait_for_interrupt();
    }
}

/// Background task: drives the smoltcp network stack.
///
/// This cooperatively yields back to the shell on every iteration so the
/// interactive prompt remains responsive.
fn background_task() {
    crate::net::init();

    loop {
        crate::net::poll(); // Smotlcp poll internally checks its own timers
        // Preemption will automatically context switch us when the timer fires!
        // We still yield if there's nothing to do to save power.
        crate::process::yield_now();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    drivers::uart::print(drivers::uart::color::RED);
    drivers::uart::println("\n[PANIC] Kernel panic — system halted!");
    // Print the panic message if it fits without allocation (best-effort).
    if let Some(location) = info.location() {
        drivers::uart::print("  Location: ");
        drivers::uart::print(location.file());
        drivers::uart::print(":");
        drivers::uart::print_dec(location.line() as u64);
        drivers::uart::println("");
    }
    drivers::uart::print(drivers::uart::color::RESET);
    loop {
        crate::arch::wait_for_interrupt();
    }
}
