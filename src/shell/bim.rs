// shell/bim.rs — Bahae's vi-inspired Modal text editor
//
// Changes vs original:
//   * Proper 2D cursor tracking (line index + column within line)
//   * Arrow key navigation (Up/Down/Left/Right)
//   * Line-aware display: prints content line by line with line numbers
//   * [modified] marker in status bar
//   * Ctrl+S saves, Ctrl+X exits (unchanged UX)

use crate::drivers::uart;
use crate::fs::vfs;
use alloc::string::String;
use alloc::vec::Vec;

/// Split `text` into a `Vec<String>` of lines (without trailing newlines).
fn to_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    // Ensure there is always at least one line.
    if lines.is_empty() {
        lines.push(String::new());
    }
    // If the text ends with '\n', the split produces a trailing empty element
    // — keep it so the cursor can sit on the next line.
    lines
}

/// Join lines back into a single string with '\n' separators.
fn from_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if i + 1 < lines.len() {
            out.push('\n');
        }
    }
    out
}

pub fn start_editor(filepath: &str) {
    // Switch to alternate screen buffer and clear.
    uart::print("\x1b[?1049h\x1b[2J\x1b[H");

    // Load existing content (if file exists) or start with one empty line.
    let initial = if let Some(content) = vfs::get_file_content(filepath) {
        match core::str::from_utf8(&content) {
            Ok(s) => String::from(s),
            Err(_) => {
                uart::print("\x1b[?1049l");
                uart::print(uart::color::RED);
                uart::println("bim: cannot edit binary file");
                uart::print(uart::color::RESET);
                return;
            }
        }
    } else {
        String::new()
    };

    let mut lines   = to_lines(&initial);
    let mut row     = 0usize;  // cursor row  (0-indexed into `lines`)
    let mut col     = 0usize;   // cursor col  (0-indexed into current line)
    let mut modified = false;
    let scroll_top  = 0usize;   // future: scrolling viewport

    draw_screen(filepath, &lines, row, col, scroll_top, modified);

    loop {
        let Some(c) = uart::getchar() else {
            crate::process::yield_now();
            continue;
        };

        match c {
            // Ctrl+S — save
            0x13 => {
                let text = from_lines(&lines);
                vfs::create_file(filepath, text.as_bytes().to_vec());
                modified = false;
                draw_screen(filepath, &lines, row, col, scroll_top, modified);
                draw_status("Saved.");
            }

            // Ctrl+X — exit
            0x18 => break,

            // Escape sequence — arrow keys
            0x1B => {
                let Some(b'[') = wait_char() else { continue };
                let Some(dir)  = wait_char() else { continue };
                match dir {
                    b'A' if row > 0 => { // Up
                        row -= 1;
                        col = col.min(lines[row].len());
                    }
                    b'A' => {}
                    b'B' if row + 1 < lines.len() => { // Down
                        row += 1;
                        col = col.min(lines[row].len());
                    }
                    b'B' => {}
                    b'C' => { // Right
                        if col < lines[row].len() {
                            col += 1;
                        } else if row + 1 < lines.len() {
                            row += 1;
                            col = 0;
                        }
                    }
                    b'D' => { // Left
                        if col > 0 {
                            col -= 1;
                        } else if row > 0 {
                            row -= 1;
                            col = lines[row].len();
                        }
                    }
                    _ => {}
                }
                draw_screen(filepath, &lines, row, col, scroll_top, modified);
            }

            // Enter — split line at cursor
            b'\r' | b'\n' => {
                let rest = lines[row].split_off(col);
                lines.insert(row + 1, rest);
                row += 1;
                col  = 0;
                modified = true;
                draw_screen(filepath, &lines, row, col, scroll_top, modified);
            }

            // Backspace / DEL — remove character before cursor
            8 | 127 => {
                if col > 0 {
                    // Remove the character just before the cursor.
                    let byte_idx = {
                        // char_indices for multi-byte safety (even though we only
                        // accept ASCII in the editor for now).
                        lines[row].char_indices()
                            .nth(col - 1)
                            .map(|(i, _)| i)
                            .unwrap_or(0)
                    };
                    lines[row].remove(byte_idx);
                    col -= 1;
                    modified = true;
                } else if row > 0 {
                    // Merge with previous line.
                    let cur = lines.remove(row);
                    row -= 1;
                    col = lines[row].len();
                    lines[row].push_str(&cur);
                    modified = true;
                }
                draw_screen(filepath, &lines, row, col, scroll_top, modified);
            }

            // Printable ASCII
            0x20..=0x7E => {
                lines[row].insert(col, c as char);
                col += 1;
                modified = true;
                draw_screen(filepath, &lines, row, col, scroll_top, modified);
            }

            _ => {} // ignore other control codes
        }
    }

    // Restore original screen buffer.
    uart::print("\x1b[?1049l");
}

// ── Drawing helpers ───────────────────────────────────────────────────────────

const EDITOR_ROWS: usize = 22; // visible content rows (leaves room for header + status)

fn draw_screen(filepath: &str, lines: &[String], row: usize, col: usize, _scroll: usize, modified: bool) {
    // Hide cursor, go to top-left, clear screen.
    uart::print("\x1b[?25l\x1b[H\x1b[2J");

    // ── Title bar ──────────────────────────────────────────────────────────
    uart::print("\x1b[44;97;1m");
    uart::print(" bim: ");
    uart::print(filepath);
    if modified { uart::print(" [modified]"); }
    uart::print("                                        ");
    uart::println("\x1b[0m");

    // ── Content area ───────────────────────────────────────────────────────
    let start = 0; // TODO: scrolling viewport
    let end   = lines.len().min(start + EDITOR_ROWS);

    for (i, line) in lines[start..end].iter().enumerate() {
        let lineno = start + i + 1;
        // Line number gutter (dim grey)
        uart::print("\x1b[2m");
        uart::print_dec(lineno as u64);
        for _ in 0..(4usize.saturating_sub(digit_count(lineno))) {
            uart::putchar(b' ');
        }
        uart::print("│ \x1b[0m");
        uart::print(line);
        uart::print("\r\n");
    }

    // ── Status bar ─────────────────────────────────────────────────────────
    uart::print("\x1b[24;1H");
    uart::print("\x1b[47;30m");
    uart::print(" ^S Save  |  ^X Exit  |  \u{2190}\u{2191}\u{2192}\u{2193} Navigate  |  Ln ");
    uart::print_dec((row + 1) as u64);
    uart::print(", Col ");
    uart::print_dec((col + 1) as u64);
    uart::print("                    ");
    uart::print("\x1b[0m");

    // ── Position the hardware cursor ────────────────────────────────────────
    // Row 2 is the first content line (row 1 = title bar).
    // Gutter occupies 6 characters ("NNNN│ ").
    let term_row = row + 2; // +1 for 1-indexing, +1 for title bar
    let term_col = col + 7;       // 6 gutter chars + 1 for 1-indexing
    uart::print("\x1b[");
    uart::print_dec(term_row as u64);
    uart::putchar(b';');
    uart::print_dec(term_col as u64);
    uart::putchar(b'H');

    // Show cursor again.
    uart::print("\x1b[?25h");
}

fn draw_status(msg: &str) {
    uart::print("\x1b[24;50H\x1b[47;30;1m ");
    uart::print(msg);
    uart::print(" \x1b[0m");
}

/// Number of decimal digits in `n` (minimum 1).
fn digit_count(mut n: usize) -> usize {
    if n == 0 { return 1; }
    let mut d = 0;
    while n > 0 { d += 1; n /= 10; }
    d
}

/// Wait briefly for the next byte of an escape sequence.
fn wait_char() -> Option<u8> {
    for _ in 0..15_000 {
        if let Some(c) = uart::getchar() {
            return Some(c);
        }
    }
    None
}
