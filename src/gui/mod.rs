// gui/mod.rs — ToubkalOS Desktop GUI Engine
//
// Performance fix: the original called `gpu.setup_framebuffer()` on every
// batch of pixels inside `draw_iter`, which meant the framebuffer was mapped /
// re-allocated on every single draw call.  The new approach uses a
// heap-allocated back-buffer (`Vec<u8>`) that we draw into directly with zero
// lock contention, then blit to the GPU once per frame.
//
// Mutex ordering: MENU_VISIBLE is never locked while WINDOWS is held.

use core::convert::Infallible;
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Text,
    mono_font::MonoTextStyle,
};
use alloc::vec::Vec;
use spin::{Mutex, Lazy};

// ── Frame buffer ──────────────────────────────────────────────────────────────

/// Screen resolution — kept in sync with the GPU at startup.
static SCREEN_W: Mutex<u32> = Mutex::new(1024);
static SCREEN_H: Mutex<u32> = Mutex::new(768);

/// The software back-buffer.  4 bytes per pixel (B G R A / XRGB8888).
/// Allocated lazily with the correct size after the GPU is interrogated.
static BACKBUF: Lazy<Mutex<Vec<u8>>> = Lazy::new(|| {
    let w = *SCREEN_W.lock();
    let h = *SCREEN_H.lock();
    Mutex::new(alloc::vec![0u8; (w * h * 4) as usize])
});

/// A `DrawTarget` that writes into the software back-buffer.
pub struct ToubkalDisplay;

impl OriginDimensions for ToubkalDisplay {
    fn size(&self) -> Size {
        Size::new(*SCREEN_W.lock(), *SCREEN_H.lock())
    }
}

impl DrawTarget for ToubkalDisplay {
    type Color = Rgb888;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let w = *SCREEN_W.lock() as i32;
        let h = *SCREEN_H.lock() as i32;
        let mut buf = BACKBUF.lock();

        for Pixel(coord, color) in pixels {
            let x = coord.x;
            let y = coord.y;
            if x >= 0 && x < w && y >= 0 && y < h {
                let idx = ((y * w + x) as usize) * 4;
                if idx + 3 < buf.len() {
                    buf[idx]     = color.b();
                    buf[idx + 1] = color.g();
                    buf[idx + 2] = color.r();
                    buf[idx + 3] = 255; // alpha
                }
            }
        }
        Ok(())
    }
}

/// Blit the back-buffer to the GPU framebuffer in a single operation.
fn present() {
    use crate::drivers::virtio_gpu::GPU;
    let src = BACKBUF.lock();
    let mut gpu_lock = GPU.lock();
    if let Some(ref mut gpu) = *gpu_lock {
        // Obtain the hardware framebuffer, copy our back-buffer, then flush.
        if let Ok(fb) = gpu.setup_framebuffer() {
            let len = fb.len().min(src.len());
            fb[..len].copy_from_slice(&src[..len]);
        }
        let _ = gpu.flush();
    }
}

// ── Icons and Windows ─────────────────────────────────────────────────────────

pub struct Icon {
    pub name: &'static str,
    pub x: i32,
    pub y: i32,
    pub color: Rgb888,
}

pub static ICONS: Lazy<Mutex<Vec<Icon>>> = Lazy::new(|| {
    Mutex::new(alloc::vec![
        Icon { name: "Hard Drive", x: 20, y:  80, color: Rgb888::CYAN  },
        Icon { name: "Network",    x: 20, y: 160, color: Rgb888::GREEN },
        Icon { name: "Settings",   x: 20, y: 240, color: Rgb888::new(200, 200, 200) },
    ])
});

pub struct Window {
    pub title: &'static str,
    pub x: i32,
    pub y: i32,
    pub width:  u32,
    pub height: u32,
    pub color: Rgb888,
}

pub static WINDOWS: Lazy<Mutex<Vec<Window>>> = Lazy::new(|| {
    Mutex::new(alloc::vec![
        Window { title: "File Explorer",   x: 100, y: 100, width: 400, height: 300, color: Rgb888::new(45, 45, 48)  },
        Window { title: "System Terminal", x: 550, y: 150, width: 350, height: 250, color: Rgb888::BLACK            },
    ])
});

pub static MENU_VISIBLE: Lazy<Mutex<bool>> = Lazy::new(|| Mutex::new(false));

// ── Render functions ──────────────────────────────────────────────────────────

fn draw_icon(d: &mut ToubkalDisplay, icon: &Icon) {
    Rectangle::new(Point::new(icon.x, icon.y), Size::new(40, 40))
        .into_styled(PrimitiveStyle::with_fill(icon.color))
        .draw(d).unwrap();
    let ts = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X10, Rgb888::WHITE);
    Text::new(icon.name, Point::new(icon.x - 10, icon.y + 55), ts).draw(d).unwrap();
}

fn draw_window(d: &mut ToubkalDisplay, win: &Window, is_active: bool) {
    // Drop shadow (subtle offset)
    Rectangle::new(Point::new(win.x + 4, win.y + 4), Size::new(win.width, win.height))
        .into_styled(PrimitiveStyle::with_fill(Rgb888::new(10, 10, 12)))
        .draw(d).unwrap();
    // Body
    Rectangle::new(Point::new(win.x, win.y), Size::new(win.width, win.height))
        .into_styled(PrimitiveStyle::with_fill(win.color))
        .draw(d).unwrap();
    // Title bar - use distinct color for focused window
    let title_color = if is_active { Rgb888::new(0, 102, 204) } else { Rgb888::new(60, 60, 65) };
    Rectangle::new(Point::new(win.x, win.y), Size::new(win.width, 26))
        .into_styled(PrimitiveStyle::with_fill(title_color))
        .draw(d).unwrap();
    // Title text
    let ts = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X12, Rgb888::WHITE);
    Text::new(win.title, Point::new(win.x + 10, win.y + 17), ts).draw(d).unwrap();
    // Close button
    embedded_graphics::primitives::Circle::new(
        Point::new(win.x + win.width as i32 - 20, win.y + 6), 12,
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb888::new(220, 40, 40)))
    .draw(d).unwrap();
    // Window content
    draw_window_content(d, win);
}

fn draw_window_content(d: &mut ToubkalDisplay, win: &Window) {
    let ts = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X10, Rgb888::WHITE);
    if win.title == "File Explorer" {
        Text::new("Contents of /hd:", Point::new(win.x + 10, win.y + 45), ts)
            .draw(d).unwrap();
        let files = crate::fs::vfs::list_children_to_vec("/hd");
        for (i, name) in files.iter().take(15).enumerate() {
            Text::new(
                &alloc::format!("- {}", name),
                Point::new(win.x + 20, win.y + 65 + (i as i32 * 12)),
                ts,
            ).draw(d).unwrap();
        }
    } else if win.title == "System Terminal" {
        let ts_green = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X10, Rgb888::GREEN);
        Text::new("toubkal@root:/$ _", Point::new(win.x + 10, win.y + 45), ts_green)
            .draw(d).unwrap();
    }
}

fn draw_cursor(d: &mut ToubkalDisplay, x: i32, y: i32) {
    embedded_graphics::primitives::Triangle::new(
        Point::new(x, y), Point::new(x + 10, y + 5), Point::new(x + 5, y + 10),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb888::WHITE))
    .draw(d).unwrap();
    embedded_graphics::primitives::Triangle::new(
        Point::new(x, y), Point::new(x + 10, y + 5), Point::new(x + 5, y + 10),
    )
    .into_styled(PrimitiveStyle::with_stroke(Rgb888::BLACK, 1))
    .draw(d).unwrap();
}

// ── Desktop loop ──────────────────────────────────────────────────────────────

pub fn launch_desktop() {
    let mut d = ToubkalDisplay;

    // Sync screen dimensions from the GPU.
    {
        use crate::drivers::virtio_gpu::GPU;
        let mut gpu_lock = GPU.lock();
        if let Some(ref mut gpu) = *gpu_lock {
            if let Ok((w, h)) = gpu.resolution() {
                *SCREEN_W.lock() = w;
                *SCREEN_H.lock() = h;
                // Resize back-buffer if needed
                let needed = (w * h * 4) as usize;
                let mut buf = BACKBUF.lock();
                if buf.len() != needed {
                    buf.resize(needed, 0);
                }
            }
        }
    }

    let mut dragging: Option<usize> = None;
    let mut last_mouse = (512i32, 384i32);
    let mut click_processed = false;

    loop {
        let sw = *SCREEN_W.lock() as i32;
        let sh = *SCREEN_H.lock() as i32;

        // 1. Background - Vertical Gradient
        for y in 0..sh {
            let r = (10 + (y * 20 / sh)) as u8;
            let g = (80 - (y * 40 / sh)) as u8;
            let b = (160 - (y * 60 / sh)) as u8;
            Rectangle::new(Point::new(0, y), Size::new(sw as u32, 1))
                .into_styled(PrimitiveStyle::with_fill(Rgb888::new(r, g, b)))
                .draw(&mut d).unwrap();
        }

        // 2. Icons
        {
            let icons = ICONS.lock();
            for icon in icons.iter() { draw_icon(&mut d, icon); }
        }

        // 3. Windows (Draw in order: last window is on top)
        {
            let windows = WINDOWS.lock();
            let count = windows.len();
            for (i, win) in windows.iter().enumerate() { 
                draw_window(&mut d, win, i == count - 1); 
            }
        }

        // 4. Taskbar
        Rectangle::new(Point::new(0, sh - 40), Size::new(sw as u32, 40))
            .into_styled(PrimitiveStyle::with_fill(Rgb888::new(20, 20, 25)))
            .draw(&mut d).unwrap();

        // 5. Start button
        Rectangle::new(Point::new(10, sh - 35), Size::new(80, 28))
            .into_styled(PrimitiveStyle::with_fill(Rgb888::new(0, 102, 204)))
            .draw(&mut d).unwrap();
        let ts = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X12, Rgb888::WHITE);
        Text::new("START", Point::new(25, sh - 16), ts).draw(&mut d).unwrap();

        // 5a. System Clock
        let ms = crate::arch::monotonic_ms();
        let uptime_str = alloc::format!("Up {}s", ms / 1000);
        Text::new(&uptime_str, Point::new(sw - 100, sh - 15), ts).draw(&mut d).unwrap();

        // 6. Start menu (if visible) — check and release lock before touching Windows
        let menu_vis = *MENU_VISIBLE.lock();
        if menu_vis {
            let menu_h  = 120i32;
            let menu_y  = sh - 40 - menu_h;
            Rectangle::new(Point::new(10, menu_y), Size::new(150, menu_h as u32))
                .into_styled(PrimitiveStyle::with_fill(Rgb888::new(35, 35, 45)))
                .draw(&mut d).unwrap();
            Text::new("> Terminal", Point::new(20, menu_y + 25), ts).draw(&mut d).unwrap();
            Text::new("> Settings", Point::new(20, menu_y + 55), ts).draw(&mut d).unwrap();
            Text::new("> Reboot",   Point::new(20, menu_y + 85), ts).draw(&mut d).unwrap();
            Text::new("> SHUTDOWN", Point::new(20, menu_y + 110), ts).draw(&mut d).unwrap();
        }

        // 7. Mouse + interaction
        let (mx, my, clicked) = *crate::drivers::virtio_input::MOUSE_STATE.lock();
        crate::drivers::virtio_input::poll_mouse();

        if clicked {
            if !click_processed {
                // Test clicks in this order, releasing each lock before acquiring the next.
                let on_start = (10..=100).contains(&mx) && my >= sh - 40;
                if on_start {
                    // Toggle menu.
                    let mut ml = MENU_VISIBLE.lock();
                    *ml = !*ml;
                } else {
                    // Check window close buttons (lock freed before menu check).
                    let mut to_remove = None;
                    {
                        let windows = WINDOWS.lock();
                        for (i, win) in windows.iter().enumerate() {
                            let cx = win.x + win.width as i32 - 20;
                            let cy = win.y + 5;
                            if mx >= cx && mx <= cx + 15 && my >= cy && my <= cy + 15 {
                                to_remove = Some(i);
                                break;
                            }
                        }
                    }
                    if let Some(idx) = to_remove {
                        WINDOWS.lock().remove(idx);
                    }
                    // Close menu when clicking elsewhere.
                    *MENU_VISIBLE.lock() = false;
                }
                click_processed = true;
            }

            // 7.1 Focus/Raise window if clicked
            if dragging.is_none() {
                let mut to_raise = None;
                {
                    let windows = WINDOWS.lock();
                    for (i, win) in windows.iter().enumerate().rev() { // Check top-most first
                        if mx >= win.x && mx <= win.x + win.width as i32
                        && my >= win.y && my <= win.y + win.height as i32 {
                            to_raise = Some(i);
                            break;
                        }
                    }
                }
                if let Some(idx) = to_raise {
                    let mut windows = WINDOWS.lock();
                    let win = windows.remove(idx);
                    let new_idx = windows.len();
                    windows.push(win);
                    // Start dragging if clicked on title bar area
                    if my <= windows[new_idx].y + 26 {
                        dragging = Some(new_idx);
                    }
                }
            } else if let Some(idx) = dragging {
                let mut windows = WINDOWS.lock();
                if idx < windows.len() {
                    let rx = mx - last_mouse.0;
                    let ry = my - last_mouse.1;
                    windows[idx].x += rx;
                    windows[idx].y += ry;
                    
                    // Constrain to screen
                    if windows[idx].x < -((windows[idx].width as i32) - 20) { windows[idx].x = -((windows[idx].width as i32) - 20); }
                    if windows[idx].x > sw - 20 { windows[idx].x = sw - 20; }
                    if windows[idx].y < 0 { windows[idx].y = 0; }
                    if windows[idx].y > sh - 50 { windows[idx].y = sh - 50; }
                }
            }
        } else {
            dragging = None;
            click_processed = false;
        }
        last_mouse = (mx, my);

        // 8. Cursor
        draw_cursor(&mut d, mx, my);

        // 9. Blit back-buffer → GPU (single transfer per frame)
        present();

        // 10. Cooperate with scheduler
        for _ in 0..5_000 { unsafe { core::arch::asm!("nop") } }
        crate::process::yield_now();
    }
}
