use crate::state::{AgentCursor, CompositorState, TITLEBAR_HEIGHT};

const BG_COLOR: u32 = 0x0F172A;
const GRID_COLOR: u32 = 0x1E293B;
const TITLEBAR_ACTIVE: u32 = 0x1E3A5F;
const TITLEBAR_INACTIVE: u32 = 0x1E293B;
const BORDER_ACTIVE: u32 = 0x38BDF8;
const BORDER_INACTIVE: u32 = 0x475569;

pub fn render_frame(buf: &mut [u32], width: usize, height: usize, state: &CompositorState) {
    // 1. Desktop background with subtle dot grid
    for y in 0..height {
        let row = y * width;
        let is_grid_y = y % 28 == 0;
        for x in 0..width {
            buf[row + x] = if is_grid_y && x % 28 == 0 {
                GRID_COLOR
            } else {
                BG_COLOR
            };
        }
    }

    // 2. Render Wayland client windows
    for win in &state.windows {
        let wx = win.x;
        let wy = win.y;
        let ww = win.width.max(120);
        let wh = win.height.max(60);

        let tb_color = if win.activated {
            TITLEBAR_ACTIVE
        } else {
            TITLEBAR_INACTIVE
        };
        let border_color = if win.activated {
            BORDER_ACTIVE
        } else {
            BORDER_INACTIVE
        };

        // Titlebar
        fill_rect(buf, width, height, wx, wy - TITLEBAR_HEIGHT, ww, TITLEBAR_HEIGHT, tb_color);
        draw_text(
            buf,
            width,
            height,
            wx + 10,
            wy - TITLEBAR_HEIGHT + 9,
            &win.title,
            0xF1F5F9,
        );

        // Window body
        if !win.pixels.is_empty() && win.width > 0 && win.height > 0 {
            let bw = win.width as usize;
            let bh = win.height as usize;
            for py in 0..bh {
                let dy = wy + py as i32;
                if dy < 0 || dy >= height as i32 {
                    continue;
                }
                for px in 0..bw {
                    let dx = wx + px as i32;
                    if dx < 0 || dx >= width as i32 {
                        continue;
                    }
                    let src = win.pixels[py * bw + px];
                    buf[dy as usize * width + dx as usize] = src & 0x00FF_FFFF;
                }
            }
        } else {
            fill_rect(buf, width, height, wx, wy, ww, wh, 0x111827);
        }

        // Border
        draw_rect_outline(
            buf,
            width,
            height,
            wx - 1,
            wy - TITLEBAR_HEIGHT - 1,
            ww + 2,
            wh + TITLEBAR_HEIGHT + 2,
            border_color,
        );
    }

    // 3. Render HUD bar at bottom-left
    let hud = format!(
        "DUOPOINTER | CURSORS: {} | WINDOWS: {} | SEATS: {}",
        state.cursors.len(),
        state.windows.len(),
        state.seat_count
    );
    fill_rect(buf, width, height, 12, height as i32 - 30, 420, 22, 0x1E293B);
    draw_text(buf, width, height, 20, height as i32 - 24, &hud, 0x94A3B8);

    // 4. Render N cursors with smooth trails + colored pointer + agent badge
    let mut ids: Vec<u32> = state.cursors.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if let Some(cursor) = state.cursors.get(&id) {
            draw_cursor_with_trail(buf, width, height, cursor);
        }
    }
}

fn draw_cursor_with_trail(buf: &mut [u32], width: usize, height: usize, cursor: &AgentCursor) {
    // Draw fading motion trail
    let n = cursor.trail.len();
    if n >= 2 {
        for i in 1..n {
            let (x0, y0) = cursor.trail[i - 1];
            let (x1, y1) = cursor.trail[i];
            let alpha = (i as f32 / n as f32) * 0.75;
            draw_line_alpha(
                buf,
                width,
                height,
                x0 as i32,
                y0 as i32,
                x1 as i32,
                y1 as i32,
                cursor.color,
                alpha,
            );
        }
    }

    let cx = cursor.x as i32;
    let cy = cursor.y as i32;

    // Draw crisp arrow pointer (14px tall)
    for dy in 0..15 {
        let span = if dy < 11 { dy + 1 } else { 15 - dy };
        for dx in 0..span {
            let is_outline = dx == 0 || dx == span - 1 || dy == 14;
            let color = if is_outline { 0x000000 } else { cursor.color };
            put_pixel(buf, width, height, cx + dx, cy + dy, color);
        }
    }

    // Active click ring when button is held
    if cursor.left_down {
        draw_rect_outline(buf, width, height, cx - 4, cy - 4, 9, 9, 0xFFFFFF);
    }

    // Agent badge next to cursor (e.g. "AI 04")
    let badge_w = (cursor.name.len() as i32 * 6 + 10).max(28);
    let bx = cx + 14;
    let by = cy + 12;
    fill_rect(buf, width, height, bx, by, badge_w, 15, cursor.color);
    draw_rect_outline(buf, width, height, bx, by, badge_w, 15, 0x000000);
    let text_color = if luminance(cursor.color) > 150 {
        0x000000
    } else {
        0xFFFFFF
    };
    draw_text(buf, width, height, bx + 5, by + 4, &cursor.name, text_color);
}

fn luminance(color: u32) -> u32 {
    let r = (color >> 16) & 0xFF;
    let g = (color >> 8) & 0xFF;
    let b = color & 0xFF;
    (r * 299 + g * 587 + b * 114) / 1000
}

fn put_pixel(buf: &mut [u32], width: usize, height: usize, x: i32, y: i32, color: u32) {
    if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
        buf[y as usize * width + x as usize] = color;
    }
}

fn blend_pixel(buf: &mut [u32], width: usize, height: usize, x: i32, y: i32, color: u32, alpha: f32) {
    if x < 0 || y < 0 || (x as usize) >= width || (y as usize) >= height {
        return;
    }
    let idx = y as usize * width + x as usize;
    let dst = buf[idx];
    let sr = ((color >> 16) & 0xFF) as f32;
    let sg = ((color >> 8) & 0xFF) as f32;
    let sb = (color & 0xFF) as f32;
    let dr = ((dst >> 16) & 0xFF) as f32;
    let dg = ((dst >> 8) & 0xFF) as f32;
    let db = (dst & 0xFF) as f32;
    let r = (sr * alpha + dr * (1.0 - alpha)) as u32;
    let g = (sg * alpha + dg * (1.0 - alpha)) as u32;
    let b = (sb * alpha + db * (1.0 - alpha)) as u32;
    buf[idx] = (r << 16) | (g << 8) | b;
}

fn draw_line_alpha(
    buf: &mut [u32],
    width: usize,
    height: usize,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    color: u32,
    alpha: f32,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        blend_pixel(buf, width, height, x0, y0, color, alpha);
        blend_pixel(buf, width, height, x0 + 1, y0, color, alpha * 0.6);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn fill_rect(buf: &mut [u32], width: usize, height: usize, x: i32, y: i32, w: i32, h: i32, color: u32) {
    for dy in 0..h {
        let py = y + dy;
        if py < 0 || py >= height as i32 {
            continue;
        }
        for dx in 0..w {
            let px = x + dx;
            if px >= 0 && px < width as i32 {
                buf[py as usize * width + px as usize] = color;
            }
        }
    }
}

fn draw_rect_outline(
    buf: &mut [u32],
    width: usize,
    height: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: u32,
) {
    for dx in 0..w {
        put_pixel(buf, width, height, x + dx, y, color);
        put_pixel(buf, width, height, x + dx, y + h - 1, color);
    }
    for dy in 0..h {
        put_pixel(buf, width, height, x, y + dy, color);
        put_pixel(buf, width, height, x + w - 1, y + dy, color);
    }
}

/// Tiny 5x7 ASCII bitmap font for crisp zero-dependency badges and HUD text.
fn draw_text(buf: &mut [u32], width: usize, height: usize, x: i32, y: i32, text: &str, color: u32) {
    let mut cx = x;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    put_pixel(buf, width, height, cx + col, y + row as i32, color);
                }
            }
        }
        cx += 6;
    }
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        ':' => [0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x00],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        _ => [0x00; 7],
    }
}
