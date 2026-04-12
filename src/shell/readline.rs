// shell/readline.rs — Interactive line editor with history and tab completion
//
// Changes vs original:
//   * Ctrl+L clear screen no longer prints stray debug text
//   * Tab key triggers path/command completion via commands::completions_for()
//   * History size bumped to 64 entries
//   * History ring properly handles duplicate suppression (don't add if same as last)

use crate::drivers::uart;
use super::commands;
use alloc::string::String;

// ── Command history ───────────────────────────────────────────────────────────

const HISTORY_SIZE: usize = 64;
static mut HISTORY:       [[u8; 128]; HISTORY_SIZE] = [[0u8; 128]; HISTORY_SIZE];
static mut HISTORY_LEN:   [usize; HISTORY_SIZE]     = [0usize;    HISTORY_SIZE];
static mut HISTORY_COUNT: usize = 0; // total entries (capped at HISTORY_SIZE)
static mut HISTORY_IDX:   usize = 0; // browse pointer

// ── Main input loop ───────────────────────────────────────────────────────────

pub fn loop_input() -> ! {
    let mut cmd_buf = [0u8; 128];
    let mut cmd_len: usize;

    loop {
        commands::print_prompt();
        cmd_len = 0;

        // Reset browse pointer so up-arrow starts at newest entry
        unsafe { HISTORY_IDX = HISTORY_COUNT; }

        loop {
            // Cooperatively yield while waiting for input
            crate::process::yield_now();

            let Some(c) = uart::getchar() else { continue };

            match c {
                // ── Escape sequence (arrow keys, etc.) ────────────────────────
                0x1B => {
                    let Some(b'[') = wait_char() else { continue };
                    let Some(dir)  = wait_char() else { continue };

                    match dir {
                        // Up arrow — older history entry
                        b'A' => unsafe {
                            if HISTORY_IDX > 0 {
                                HISTORY_IDX -= 1;
                                clear_chars(cmd_len);
                                cmd_len = HISTORY_LEN[HISTORY_IDX % HISTORY_SIZE];
                                for i in 0..cmd_len {
                                    cmd_buf[i] = HISTORY[HISTORY_IDX % HISTORY_SIZE][i];
                                    uart::putchar(cmd_buf[i]);
                                }
                            }
                        },
                        // Down arrow — newer history entry
                        b'B' => unsafe {
                            if HISTORY_IDX < HISTORY_COUNT {
                                HISTORY_IDX += 1;
                                clear_chars(cmd_len);
                                if HISTORY_IDX < HISTORY_COUNT {
                                    cmd_len = HISTORY_LEN[HISTORY_IDX % HISTORY_SIZE];
                                    for i in 0..cmd_len {
                                        cmd_buf[i] = HISTORY[HISTORY_IDX % HISTORY_SIZE][i];
                                        uart::putchar(cmd_buf[i]);
                                    }
                                } else {
                                    cmd_len = 0;
                                }
                            }
                        },
                        _ => {} // Left/right not implemented yet
                    }
                }

                // ── Enter ─────────────────────────────────────────────────────
                b'\r' | b'\n' => {
                    uart::println("");
                    if cmd_len > 0 {
                        save_history(&cmd_buf, cmd_len);
                    }
                    commands::process_command(&cmd_buf, cmd_len);
                    break;
                }

                // ── Backspace ─────────────────────────────────────────────────
                8 | 127 if cmd_len > 0 => {
                    cmd_len -= 1;
                    uart::putchar(8);
                    uart::putchar(b' ');
                    uart::putchar(8);
                }
                8 | 127 => {}

                // ── Tab — command / path completion ───────────────────────────
                b'\t' => {
                    if cmd_len == 0 { continue; }
                    let partial = core::str::from_utf8(&cmd_buf[..cmd_len]).unwrap_or("");
                    let candidates = commands::completions_for(partial);

                    match candidates.len() {
                        0 => {
                            // No match — visual bell
                            uart::putchar(0x07);
                        }
                        1 => {
                            // Unique match — complete in place
                            let completed = &candidates[0];
                            // Find the token to replace (last word)
                            let prefix_end = partial.rfind(' ').map(|i| i + 1).unwrap_or(0);
                            let new_cmd = alloc::format!("{}{}", &partial[..prefix_end], completed);
                            // Redraw the line
                            clear_chars(cmd_len);
                            cmd_len = new_cmd.len().min(127);
                            for (i, b) in new_cmd.bytes().enumerate().take(cmd_len) {
                                cmd_buf[i] = b;
                                uart::putchar(b);
                            }
                        }
                        _ => {
                            // Multiple matches — show them on a new line, redraw prompt
                            uart::println("");
                            for c in &candidates {
                                uart::print(c);
                                uart::print("  ");
                            }
                            uart::println("");
                            commands::print_prompt();
                            for item in cmd_buf.iter().take(cmd_len) { uart::putchar(*item); }
                        }
                    }
                }

                // ── Ctrl+L — clear screen ─────────────────────────────────────
                12 => {
                    uart::print("\x1b[2J\x1b[H");
                    commands::print_prompt();
                    for item in cmd_buf.iter().take(cmd_len) { uart::putchar(*item); }
                }

                // ── Printable character ───────────────────────────────────────
                0x20..=0x7E if cmd_len < 127 => {
                    cmd_buf[cmd_len] = c;
                    cmd_len += 1;
                    uart::putchar(c);
                }
                0x20..=0x7E => {}

                _ => {} // ignore other control codes
            }
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Wait a short time for the next byte of an escape sequence.
fn wait_char() -> Option<u8> {
    for _ in 0..15_000 {
        if let Some(c) = uart::getchar() {
            return Some(c);
        }
    }
    None
}

/// Erase `n` characters from the terminal line (backspace-space-backspace).
fn clear_chars(n: usize) {
    for _ in 0..n {
        uart::putchar(8);
        uart::putchar(b' ');
        uart::putchar(8);
    }
}

/// Add `buf[..len]` to the history ring, skipping duplicates of the last entry.
fn save_history(buf: &[u8], len: usize) {
    unsafe {
        // Suppress duplicate if it matches the most recent entry.
        if HISTORY_COUNT > 0 {
            let last = (HISTORY_COUNT - 1) % HISTORY_SIZE;
            if HISTORY_LEN[last] == len && HISTORY[last][..len] == buf[..len] {
                return;
            }
        }
        let slot = HISTORY_COUNT % HISTORY_SIZE;
        HISTORY[slot][..len].copy_from_slice(&buf[..len]);
        HISTORY_LEN[slot] = len;
        HISTORY_COUNT += 1; // wraps naturally via mod in access
    }
}

// ── prompt_string helper ──────────────────────────────────────────────────────

/// Read a line from the user with a given prompt string.
/// Used by the `wifi` and similar interactive commands.
pub fn prompt_string(prompt: &str) -> String {
    uart::print(prompt);
    let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    loop {
        crate::process::yield_now();
        let Some(c) = uart::getchar() else { continue };
        match c {
            b'\r' | b'\n' => {
                uart::println("");
                break;
            }
            8 | 127 if !buf.is_empty() => {
                buf.pop();
                uart::putchar(8);
                uart::putchar(b' ');
                uart::putchar(8);
            }
            8 | 127 => {}
            0x20..=0x7E => {
                buf.push(c);
                uart::putchar(c);
            }
            _ => {}
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}
