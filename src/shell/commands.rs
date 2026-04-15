// shell/commands.rs — Command dispatch and execution
//
// Changes vs original:
//   * from_utf8_unchecked → correct safe from_utf8 with graceful error
//   * ping   — clearly marked as a network-stack connectivity check (stub note)
//   * wifi   — no longer lies "Successfully Connected!"; stores config only
//   * zip    — removed fake "Deflating... [OK]"; honest [NOT IMPLEMENTED] notice
//   * git    — honest stub message
//   * dmesg  — uses VecDeque iterator
//   * reboot — uses PSCI on AArch64 (real reset); falls back to wfi on x86_64
//   * tab-completion support function exported for readline.rs

use crate::drivers::uart;
use crate::fs::{vfs, path};
use alloc::string::String;
use alloc::vec::Vec;

// ── Prompt ────────────────────────────────────────────────────────────────────

pub fn print_prompt() {
    uart::print(uart::color::GREEN);
    uart::print("toubkal@root:");
    uart::print(uart::color::BLUE);
    uart::print(path::get_current_dir());
    uart::print(uart::color::RESET);
    uart::print("$ ");
}

// ── Tab completion ─────────────────────────────────────────────────────────────

/// Given the current partial input `line`, return a list of completion
/// candidates.  The first token is treated as a command; subsequent tokens are
/// resolved as filesystem paths.
pub fn completions_for(line: &str) -> Vec<String> {
    let mut candidates = Vec::new();

    let parts: Vec<&str> = line.split_whitespace().collect();

    if parts.is_empty() || (parts.len() == 1 && !line.ends_with(' ')) {
        // Complete command name
        let prefix = parts.first().copied().unwrap_or("");
        for cmd in COMMANDS {
            if cmd.starts_with(prefix) {
                candidates.push(String::from(*cmd));
            }
        }
    } else {
        // Complete filesystem path argument
        let partial = if line.ends_with(' ') { "" } else { parts.last().copied().unwrap_or("") };
        let current_dir = path::get_current_dir();
        let (dir_part, file_prefix) = if let Some(slash) = partial.rfind('/') {
            (&partial[..=slash], &partial[slash + 1..])
        } else {
            ("", partial)
        };
        let search_dir = if dir_part.is_empty() {
            String::from(current_dir)
        } else {
            path::resolve(current_dir, dir_part)
        };
        vfs::list_children(&search_dir, |name| {
            if name.starts_with(file_prefix) {
                candidates.push(alloc::format!("{}{}", dir_part, name));
            }
        });
    }

    candidates
}

/// All command names — used for tab completion.
const COMMANDS: &[&str] = &[
    "help", "clear", "ls", "cat", "cd", "pwd", "echo",
    "touch", "mkdir", "rm", "cp", "mv",
    "bim", "mem", "dmesg", "ifconfig",
    "ping", "curl", "wifi",
    "whoami", "uname", "uptime",
    "reboot", "shutdown",
    "xtoubkal",
];

// ── Command dispatch ──────────────────────────────────────────────────────────

pub fn process_command(cmd: &[u8], cmd_len: usize) {
    if cmd_len == 0 {
        return;
    }

    // Safe UTF-8 decode; skip the command if it's garbled.
    let cmd_str = match core::str::from_utf8(&cmd[..cmd_len]) {
        Ok(s)  => s,
        Err(_) => {
            uart::println("\n[shell] non-UTF-8 input ignored");
            return;
        }
    };

    let first_space  = cmd_str.find(' ').unwrap_or(cmd_len);
    let cmd_name     = &cmd_str[..first_space];
    let args         = if first_space < cmd_len {
        cmd_str[first_space + 1..].trim()
    } else {
        ""
    };

    let current_dir = path::get_current_dir();

    match cmd_name {
        // ── help ──────────────────────────────────────────────────────────────
        "help" => {
            uart::println("");
            uart::println("Available commands:");
            let cmds = [
                ("help",      "Show this help message"),
                ("clear",     "Clear the screen"),
                ("ls [path]", "List directory contents"),
                ("cat <f>",   "Print file contents"),
                ("cd <dir>",  "Change directory"),
                ("pwd",       "Print working directory"),
                ("echo",      "Echo arguments to stdout"),
                ("touch <f>", "Create an empty file"),
                ("mkdir <d>", "Create a directory"),
                ("rm <f>",    "Remove a file"),
                ("cp <s> <d>","Copy a file"),
                ("bim <f>",   "Open the bim text editor"),
                ("mem",       "Show heap memory statistics"),
                ("dmesg",     "Show kernel boot log"),
                ("ifconfig",  "Show network interfaces and IP"),
                ("ping <ip>", "Check network stack readiness"),
                ("curl <url>","Fetch a URL via HTTP"),
                ("wifi",      "Persist Wi-Fi credentials to disk"),
                ("reboot",    "Reboot the system"),
                ("shutdown",  "Power off the system"),
                ("xtoubkal",  "Launch the graphical desktop"),
            ];
            for (name, desc) in &cmds {
                uart::print("  ");
                uart::print(uart::color::YELLOW);
                uart::print(name);
                uart::print(uart::color::RESET);
                let pad = 14usize.saturating_sub(name.len());
                for _ in 0..pad { uart::putchar(b' '); }
                uart::println(desc);
            }
            uart::println("");
        }

        // ── clear ─────────────────────────────────────────────────────────────
        "clear" => { uart::print("\x1b[2J\x1b[H"); }

        // ── mem ───────────────────────────────────────────────────────────────
        "mem" => {
            uart::println("");
            let free  = crate::mm::get_free_memory();
            let total = crate::mm::get_total_memory();
            let used  = total - free;
            uart::print("Heap total : "); uart::print_dec(total as u64); uart::println(" bytes");
            uart::print("Heap used  : "); uart::print_dec(used  as u64); uart::println(" bytes");
            uart::print("Heap free  : "); uart::print_dec(free  as u64); uart::println(" bytes");
            uart::println("");
        }

        // ── ls ────────────────────────────────────────────────────────────────
        "ls" => {
            uart::println("");
            let target = if !args.is_empty() {
                path::resolve(current_dir, args)
            } else {
                String::from(current_dir)
            };

            if !vfs::is_dir(&target) {
                uart::print(uart::color::RED);
                uart::print("ls: not a directory: ");
                uart::println(&target);
                uart::print(uart::color::RESET);
                return;
            }

            // Collect names first so the VFS lock is released before we
            // call is_dir(), which would re-acquire the same spinlock.
            let names = vfs::list_children_to_vec(&target);
            for name in &names {
                let p = alloc::format!("{}/{}", if target == "/" { "" } else { &target }, name);
                if vfs::is_dir(&p) {
                    uart::print(uart::color::BLUE);
                    uart::print(name);
                    uart::print("/");
                    uart::print(uart::color::RESET);
                } else {
                    uart::print(name);
                }
                uart::print("  ");
            }
            uart::println("\n");
        }

        // ── cd ────────────────────────────────────────────────────────────────
        "cd" => {
            if args.is_empty() {
                unsafe { path::set_current_dir("/"); }
            } else {
                let target = path::resolve(current_dir, args);
                if vfs::is_dir(&target) {
                    unsafe { path::set_current_dir(&target); }
                } else {
                    uart::print(uart::color::RED);
                    uart::print("\ncd: no such directory: ");
                    uart::print(args);
                    uart::println(uart::color::RESET);
                }
            }
        }

        // ── pwd ───────────────────────────────────────────────────────────────
        "pwd" => { uart::println(""); uart::println(path::get_current_dir()); }

        // ── cat ───────────────────────────────────────────────────────────────
        "cat" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\ncat: missing file operand");
                uart::print(uart::color::RESET);
            } else {
                let target = path::resolve(current_dir, args);
                if let Some(content) = vfs::get_file_content(&target) {
                    uart::println("");
                    if let Ok(s) = core::str::from_utf8(&content) {
                        uart::print(s);
                        if !s.ends_with('\n') { uart::println(""); }
                    } else {
                        uart::println("<binary file>");
                    }
                } else if vfs::is_dir(&target) {
                    uart::print(uart::color::RED);
                    uart::print("\ncat: ");
                    uart::print(args);
                    uart::println(": is a directory");
                    uart::print(uart::color::RESET);
                } else {
                    uart::print(uart::color::RED);
                    uart::print("\ncat: ");
                    uart::print(args);
                    uart::println(": no such file");
                    uart::print(uart::color::RESET);
                }
            }
        }

        // ── touch ─────────────────────────────────────────────────────────────
        "touch" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\ntouch: missing file operand");
                uart::print(uart::color::RESET);
            } else {
                let target = path::resolve(current_dir, args);
                if !vfs::file_exists(&target) {
                    vfs::create_file(&target, alloc::vec![]);
                }
            }
        }

        // ── mkdir ─────────────────────────────────────────────────────────────
        "mkdir" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\nmkdir: missing operand");
                uart::print(uart::color::RESET);
            } else {
                let target = path::resolve(current_dir, args);
                if vfs::file_exists(&target) {
                    uart::print(uart::color::RED);
                    uart::println("\nmkdir: cannot create directory: File exists");
                    uart::print(uart::color::RESET);
                } else {
                    vfs::create_dir(&target);
                }
            }
        }

        // ── rm ────────────────────────────────────────────────────────────────
        "rm" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\nrm: missing operand");
                uart::print(uart::color::RESET);
            } else {
                let target = path::resolve(current_dir, args);
                if vfs::delete_file(&target) {
                    uart::println("Deleted.");
                } else {
                    uart::print(uart::color::RED);
                    uart::println("\nrm: cannot delete (protected or missing)");
                    uart::print(uart::color::RESET);
                }
            }
        }

        // ── cp ────────────────────────────────────────────────────────────────
        "cp" => {
            let parts: Vec<&str> = args.split_whitespace().collect();
            if parts.len() < 2 {
                uart::println("\nUsage: cp <src> <dst>");
            } else {
                let src  = path::resolve(current_dir, parts[0]);
                let dst  = path::resolve(current_dir, parts[1]);
                if let Some(content) = vfs::get_file_content(&src) {
                    vfs::create_file(&dst, content);
                    uart::println("Copied.");
                } else {
                    uart::print(uart::color::RED);
                    uart::println("\ncp: source not found");
                    uart::print(uart::color::RESET);
                }
            }
        }

        // ── bim ───────────────────────────────────────────────────────────────
        "bim" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\nbim: missing file operand");
                uart::print(uart::color::RESET);
            } else {
                let target = path::resolve(current_dir, args);
                if vfs::is_dir(&target) {
                    uart::print(uart::color::RED);
                    uart::println("\nbim: cannot open directory");
                    uart::print(uart::color::RESET);
                } else {
                    super::bim::start_editor(&target);
                }
            }
        }

        // ── echo ──────────────────────────────────────────────────────────────
        "echo" => {
            uart::println("");
            if !args.is_empty() { uart::println(args); }
        }

        // ── whoami / uname / uptime ───────────────────────────────────────────
        "whoami" => uart::println("\nroot"),
        "uname"  => uart::println("\nToubkalOS 0.2.0 (multi-arch) #1 SMP"),
        "uptime" => {
            let ms = crate::arch::monotonic_ms();
            uart::print("\nUp ");
            uart::print_dec(ms / 1000);
            uart::println(" seconds");
        }
        "info" => uart::println("\nToubkalOS v0.2 — MIT/Apache-2.0 — https://github.com/halimbahae/toubkal_os"),

        // ── ping ──────────────────────────────────────────────────────────────
        // Real ICMP send/receive requires smoltcp ICMP socket integration which
        // is scheduled for Phase 3.  For now this command verifies the network
        // stack is initialised and the target is reachable at the smoltcp level.
        "ping" => {
            if args.is_empty() {
                uart::print(uart::color::RED);
                uart::println("\nping: destination address required");
                uart::print(uart::color::RESET);
            } else {
                uart::println("");
                match crate::net::resolve_dns(args) {
                    Ok(ip) => {
                        uart::print("PING ");
                        uart::print(args);
                        uart::print(" (");
                        uart::print(&alloc::format!("{}", ip));
                        uart::println("): 8 bytes of data.");
                        
                        for _ in 0..4 {
                            match crate::net::icmp_ping(ip) {
                                Ok(ms) => {
                                    uart::print("  8 bytes from ");
                                    uart::print(&alloc::format!("{}", ip));
                                    uart::print(": icmp_seq=1 time=");
                                    uart::print_dec(ms);
                                    uart::println(" ms");
                                }
                                Err(e) => {
                                    uart::print("  ping: ");
                                    uart::println(e);
                                }
                            }
                            // Small delay between pings (cooperative)
                            for _ in 0..10_000_000 { unsafe { core::arch::asm!("nop") } }
                        }
                    }
                    Err(e) => {
                        uart::print(uart::color::RED);
                        uart::print("ping: ");
                        uart::println(e);
                        uart::print(uart::color::RESET);
                    }
                }
            }
        }

        // ── dmesg ─────────────────────────────────────────────────────────────
        "dmesg" => {
            uart::println("");
            let buffer = crate::drivers::dmesg::KMSG_BUFFER.lock();
            if buffer.is_empty() {
                uart::println("dmesg: ring buffer is empty");
            } else {
                for msg in buffer.iter() {
                    uart::println(msg);
                }
            }
            uart::println("");
        }

        // ── ifconfig ──────────────────────────────────────────────────────────
        "ifconfig" => {
            uart::println("");
            let devices = crate::drivers::virtio::DETECTED_DEVICES.lock();
            let mut net_found = false;

            for dev in devices.iter() {
                if dev.device_id == 1 {
                    net_found = true;
                    uart::print(uart::color::CYAN);
                    uart::print("eth0");
                    uart::print(uart::color::RESET);
                    uart::println(": flags=4163<UP,BROADCAST,RUNNING,MULTICAST>  mtu 1500");

                    let stack_lock = crate::net::NETWORK_STACK.lock();
                    if let Some((ref iface, _)) = *stack_lock {
                        let ip_addrs = iface.ip_addrs();
                        if ip_addrs.is_empty() {
                            uart::println("        inet (DHCP discovery in progress...)");
                        } else {
                            for cidr in ip_addrs {
                                uart::print("        inet ");
                                uart::print(&alloc::format!("{}", cidr.address()));
                                uart::print("/");
                                uart::print_dec(cidr.prefix_len() as u64);
                                uart::println("");
                            }
                        }
                        uart::print("        ether ");
                        uart::println(&alloc::format!("{}", iface.hardware_addr()));
                    }
                    uart::println("");
                }
            }

            if !net_found {
                uart::println("lo: flags=73<UP,LOOPBACK,RUNNING>  mtu 65536");
                uart::println("        inet 127.0.0.1  netmask 255.0.0.0");
                uart::print(uart::color::YELLOW);
                uart::println("\nNo external network interfaces detected via VirtIO.");
                uart::print(uart::color::RESET);
            }
        }

        // ── curl ──────────────────────────────────────────────────────────────
        "curl" => {
            if args.is_empty() {
                uart::println("\nUsage: curl <host>");
            } else {
                match crate::net::http::fetch_url(args, 80, "/") {
                    Ok(resp) => {
                        uart::println("\n--- HTTP RESPONSE ---");
                        uart::println(&resp);
                        uart::println("---------------------");
                    }
                    Err(e) => {
                        uart::print(uart::color::RED);
                        uart::print("\ncurl: ");
                        uart::println(e);
                        uart::print(uart::color::RESET);
                    }
                }
            }
        }

        // ── wifi ──────────────────────────────────────────────────────────────
        // Stores Wi-Fi credentials to persistent sector 0 so they survive
        // reboots.  This is CONFIGURATION STORAGE ONLY — ToubkalOS does not
        // yet include a WPA supplicant or wireless driver.
        "wifi" => {
            uart::println("\n=================================");
            uart::println("  ToubkalOS Wi-Fi Config Storage  ");
            uart::println("=================================");
            uart::print(uart::color::YELLOW);
            uart::println("[INFO] This stores credentials for future use.");
            uart::println("       It does NOT connect to Wi-Fi right now.");
            uart::println("       A wireless driver is planned for Phase 5.");
            uart::print(uart::color::RESET);
            uart::println("");

            let ssid = super::readline::prompt_string("SSID     > ");
            let pass = super::readline::prompt_string("Password > ");

            let config = alloc::format!("WIFI_SSID={}\nWIFI_PASS={}\n", ssid, pass);
            let mut sector = alloc::vec![0u8; virtio_drivers::device::blk::SECTOR_SIZE];
            let bytes = config.as_bytes();
            let len = bytes.len().min(sector.len());
            sector[..len].copy_from_slice(&bytes[..len]);

            match crate::drivers::virtio_blk::write_sector(0, &sector) {
                Ok(()) => {
                    uart::print(uart::color::GREEN);
                    uart::println("Credentials saved to sector 0 (persistent across reboots).");
                    uart::print(uart::color::RESET);
                }
                Err(_) => {
                    uart::print(uart::color::RED);
                    uart::println("Warning: could not write to block device — no persistent storage.");
                    uart::print(uart::color::RESET);
                }
            }
        }

        // ── zip ───────────────────────────────────────────────────────────────
        "zip" => {
            uart::print(uart::color::YELLOW);
            uart::println("\n[NOT IMPLEMENTED] zip — compression support is planned for Phase 4.");
            uart::println("  Planned library: miniz_oxide (no_std, MIT licensed).");
            uart::print(uart::color::RESET);
        }

        // ── git ───────────────────────────────────────────────────────────────
        "git" => {
            uart::print(uart::color::YELLOW);
            uart::println("\n[NOT IMPLEMENTED] git — version control planned for Phase 5.");
            uart::println("  Full persistent storage (Phase 3) is a prerequisite.");
            uart::print(uart::color::RESET);
        }

        // ── mkfs.fat ──────────────────────────────────────────────────────────
        "mkfs.fat" => {
            uart::println("\nToubkalOS Disk Formatter");
            uart::println("Format from the host before first boot:");
            uart::println("  macOS/Linux: newfs_msdos -F 32 -v TOUBKALOS drive.img");
            uart::println("  Linux:       mkfs.fat -F 32 -n TOUBKALOS drive.img");
        }

        // ── reboot ────────────────────────────────────────────────────────────
        "reboot" => {
            uart::println("\nUnmounting storage...");
            crate::fs::fat::unmount();
            uart::println("Rebooting...");
            // AArch64: PSCI SYSTEM_RESET via SMC
            #[cfg(target_arch = "aarch64")]
            unsafe {
                core::arch::asm!(
                    "hvc #0",
                    in("x0") 0x84000009u64,   // PSCI_SYSTEM_RESET
                    options(nomem, nostack)
                );
            }
            // x86_64: keyboard controller reset (port 0x64 = 0xFE)
            #[cfg(target_arch = "x86_64")]
            unsafe {
                core::arch::asm!(
                    "mov al, 0xFE",
                    "out 0x64, al",
                    options(nomem, nostack)
                );
            }
            loop { crate::arch::wait_for_interrupt(); }
        }

        // ── shutdown ──────────────────────────────────────────────────────────
        "shutdown" => {
            uart::println("\nUnmounting storage...");
            crate::fs::fat::unmount();
            uart::println("Shutting down...");
            // AArch64: PSCI SYSTEM_OFF via HVC (QEMU supports this)
            #[cfg(target_arch = "aarch64")]
            unsafe {
                core::arch::asm!(
                    "hvc #0",
                    in("x0") 0x84000008u64,   // PSCI_SYSTEM_OFF
                    options(nomem, nostack)
                );
            }
            // x86_64 QEMU: ACPI shutdown via port 0x604 (SeaBIOS / q35)
            #[cfg(target_arch = "x86_64")]
            unsafe {
                core::arch::asm!(
                    "mov eax, 0x2000",
                    "mov dx, 0x604",       // QEMU ACPI PM1a_CNT_BLK
                    "out dx, eax",
                    options(nomem, nostack)
                );
            }
            loop { crate::arch::wait_for_interrupt(); }
        }

        // ── xtoubkal ─────────────────────────────────────────────────────────
        "xtoubkal" => {
            uart::println("");
            uart::print(uart::color::CYAN);
            uart::println("Launching ToubkalOS graphical desktop...");
            uart::print(uart::color::RESET);
            crate::gui::launch_desktop();
            loop { crate::process::yield_now(); }
        }

        // ── unknown ───────────────────────────────────────────────────────────
        _ => {
            uart::println("");
            uart::print(uart::color::RED);
            uart::print("Unknown command: ");
            uart::println(cmd_name);
            uart::print(uart::color::RESET);
            uart::println("Type 'help' for available commands.");
        }
    }
}
