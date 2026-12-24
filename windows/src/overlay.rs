//! Pure Win32 transparent, permanently click-through multi-cursor HUD overlay.
//!
//! Uses `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`
//! + `UpdateLayeredWindow` with a 32-bit premultiplied ARGB DIB section.
//! Because `WS_EX_TRANSPARENT` is never removed and the window is 1px shorter than full display height,
//! it never steals focus, never blocks user mouse input, and never triggers Chromium occlusion on background videos.

#[cfg(windows)]
mod win32_hud {
    use crate::injector::AgentCursor;
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
        RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, HTTRANSPARENT, MSG,
        PM_REMOVE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    pub struct MultiCursorOverlay {
        hwnd: HWND,
        hdc_mem: HDC,
        hbmp: HBITMAP,
        pixels: *mut u8,
        origin_x: i32,
        origin_y: i32,
        width: i32,
        height: i32,
    }

    impl MultiCursorOverlay {
        pub fn new(origin_x: i32, origin_y: i32, width: i32, height: i32) -> Result<Self, String> {
            let safe_h = (height - 1).max(100);
            let safe_w = width.max(100);
            unsafe {
                let hinstance = GetModuleHandleW(std::ptr::null());
                let class_name: Vec<u16> = "DuoPointerWindowsHud\0".encode_utf16().collect();
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                };
                let _ = RegisterClassW(&wc);

                let ex_style = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE;
                let hwnd = CreateWindowExW(
                    ex_style,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    WS_POPUP,
                    origin_x,
                    origin_y,
                    safe_w,
                    safe_h,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    return Err("CreateWindowExW for DuoPointer HUD failed".to_string());
                }

                let hdc_screen = GetDC(std::ptr::null_mut());
                let hdc_mem = CreateCompatibleDC(hdc_screen);
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: safe_w,
                    biHeight: -safe_h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                let mut bits: *mut c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(
                    hdc_screen,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut bits,
                    std::ptr::null_mut(),
                    0,
                );
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                if hbmp.is_null() || bits.is_null() {
                    DeleteDC(hdc_mem);
                    DestroyWindow(hwnd);
                    return Err("CreateDIBSection for DuoPointer HUD failed".to_string());
                }
                SelectObject(hdc_mem, hbmp);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);

                let hud = Self {
                    hwnd,
                    hdc_mem,
                    hbmp,
                    pixels: bits as *mut u8,
                    origin_x,
                    origin_y,
                    width: safe_w,
                    height: safe_h,
                };
                hud.render(&BTreeMap::new());
                Ok(hud)
            }
        }

        pub fn pump_messages(&self) {
            unsafe {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        pub fn render(&self, agents: &BTreeMap<u32, AgentCursor>) {
            let total_bytes = (self.width as usize) * (self.height as usize) * 4;
            let buf = unsafe { std::slice::from_raw_parts_mut(self.pixels, total_bytes) };
            buf.fill(0);

            for agent in agents.values() {
                let (r, g, b) = agent.rgb;
                // Fading motion trail dots
                let n = agent.trail.len();
                for (i, &(tx, ty)) in agent.trail.iter().enumerate() {
                    let lx = (tx.round() as i32) - self.origin_x;
                    let ly = (ty.round() as i32) - self.origin_y;
                    let frac = (i + 1) as f32 / (n.max(1) as f32);
                    let alpha = (frac * 150.0) as u8;
                    let radius = 2 + (frac * 3.0) as i32;
                    draw_filled_circle(buf, self.width, self.height, lx, ly, radius, r, g, b, alpha);
                }

                let lx = (agent.x.round() as i32) - self.origin_x;
                let ly = (agent.y.round() as i32) - self.origin_y;

                // Active press ring
                if agent.pressed {
                    draw_ring(buf, self.width, self.height, lx, ly, 15, 2, r, g, b, 235);
                    draw_filled_circle(buf, self.width, self.height, lx, ly, 12, r, g, b, 55);
                }

                // Crisp arrow pointer (white outline + agent color fill)
                draw_pointer_arrow(buf, self.width, self.height, lx, ly, r, g, b);

                // Compact agent color badge pill next to pointer
                draw_badge_pill(buf, self.width, self.height, lx + 16, ly + 18, agent.id, r, g, b);
            }

            unsafe {
                let hdc_screen = GetDC(std::ptr::null_mut());
                let dst = POINT {
                    x: self.origin_x,
                    y: self.origin_y,
                };
                let size = SIZE {
                    cx: self.width,
                    cy: self.height,
                };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    hdc_screen,
                    &dst,
                    &size,
                    self.hdc_mem,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
            }
        }
    }

    impl Drop for MultiCursorOverlay {
        fn drop(&mut self) {
            unsafe {
                if !self.hbmp.is_null() {
                    DeleteObject(self.hbmp);
                }
                if !self.hdc_mem.is_null() {
                    DeleteDC(self.hdc_mem);
                }
                if !self.hwnd.is_null() {
                    DestroyWindow(self.hwnd);
                }
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCHITTEST {
            return HTTRANSPARENT as LRESULT;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    #[inline]
    fn blend_px(buf: &mut [u8], w: i32, h: i32, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 || x >= w || y >= h || a == 0 {
            return;
        }
        let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
        let sa = a as u32;
        let inv = 255 - sa;
        // Premultiplied BGRA
        let pb = (b as u32 * sa) / 255;
        let pg = (g as u32 * sa) / 255;
        let pr = (r as u32 * sa) / 255;

        let db = buf[idx] as u32;
        let dg = buf[idx + 1] as u32;
        let dr = buf[idx + 2] as u32;
        let da = buf[idx + 3] as u32;

        buf[idx] = (pb + (db * inv) / 255).min(255) as u8;
        buf[idx + 1] = (pg + (dg * inv) / 255).min(255) as u8;
        buf[idx + 2] = (pr + (dr * inv) / 255).min(255) as u8;
        buf[idx + 3] = (sa + (da * inv) / 255).min(255) as u8;
    }

    fn draw_filled_circle(
        buf: &mut [u8],
        w: i32,
        h: i32,
        cx: i32,
        cy: i32,
        radius: i32,
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    ) {
        let r2 = radius * radius;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= r2 {
                    blend_px(buf, w, h, cx + dx, cy + dy, r, g, b, a);
                }
            }
        }
    }

    fn draw_ring(
        buf: &mut [u8],
        w: i32,
        h: i32,
        cx: i32,
        cy: i32,
        radius: i32,
        thickness: i32,
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    ) {
        let outer2 = radius * radius;
        let inner = (radius - thickness).max(0);
        let inner2 = inner * inner;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let d2 = dx * dx + dy * dy;
                if d2 <= outer2 && d2 >= inner2 {
                    blend_px(buf, w, h, cx + dx, cy + dy, r, g, b, a);
                }
            }
        }
    }

    /// Draws a sharp 20px triangular cursor arrow with a dark/white high-contrast border.
    fn draw_pointer_arrow(buf: &mut [u8], w: i32, h: i32, ox: i32, oy: i32, r: u8, g: u8, b: u8) {
        for row in 0..20 {
            let max_col = if row < 14 {
                row
            } else {
                (14 - (row - 14) * 2).max(2)
            };
            for col in 0..=max_col {
                let is_edge = col == 0 || col == max_col || row == 0 || row == 19;
                if is_edge {
                    blend_px(buf, w, h, ox + col, oy + row, 255, 255, 255, 250);
                } else {
                    blend_px(buf, w, h, ox + col, oy + row, r, g, b, 245);
                }
            }
        }
    }

    /// Draws a compact dark pill badge with a glowing agent-colored dot and 5x7 bitmap agent ID.
    fn draw_badge_pill(buf: &mut [u8], w: i32, h: i32, ox: i32, oy: i32, id: u32, r: u8, g: u8, b: u8) {
        let label = format!("AI {:02}", id);
        let pill_w = 14 + (label.len() as i32) * 6 + 6;
        let pill_h = 16;
        for dy in 0..pill_h {
            for dx in 0..pill_w {
                let corner = (dx == 0 || dx == pill_w - 1) && (dy == 0 || dy == pill_h - 1);
                if corner {
                    continue;
                }
                let border = dx == 0 || dx == pill_w - 1 || dy == 0 || dy == pill_h - 1;
                if border {
                    blend_px(buf, w, h, ox + dx, oy + dy, r, g, b, 200);
                } else {
                    blend_px(buf, w, h, ox + dx, oy + dy, 12, 16, 24, 232);
                }
            }
        }
        // Colored status dot inside pill
        draw_filled_circle(buf, w, h, ox + 7, oy + 8, 3, r, g, b, 255);
        // Tiny 5x7 text
        let mut cursor_x = ox + 14;
        for ch in label.chars() {
            draw_glyph_5x7(buf, w, h, cursor_x, oy + 5, ch, 240, 248, 255, 255);
            cursor_x += 6;
        }
    }

    fn draw_glyph_5x7(buf: &mut [u8], w: i32, h: i32, ox: i32, oy: i32, ch: char, r: u8, g: u8, b: u8, a: u8) {
        let rows: [u8; 7] = match ch {
            'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111],
            '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
            '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
            '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
            '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
            '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
            '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
            '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
            '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
            '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
            _ => [0; 7],
        };
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    blend_px(buf, w, h, ox + rx, oy + ry as i32, r, g, b, a);
                }
            }
        }
    }
}

#[cfg(windows)]
pub use win32_hud::MultiCursorOverlay;
