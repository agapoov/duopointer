use crate::state::{AppProfile, CompositorState};
use wayland_protocols::xdg::shell::server::xdg_toplevel;
use wayland_server::protocol::{wl_keyboard, wl_pointer};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

/// Core N-Pointer input router:
/// - Inter-window: per-client virtual wl_seat + simultaneous `activated` state across windows.
/// - Intra-window: in VirtualSeatHybrid mode, if 2+ cursors press inside the same window,
///   seamlessly route them as concurrent `wl_touch` streams (id = cursor_id).
pub fn handle_cursor_motion(state: &mut CompositorState, cursor_id: u32, x: f64, y: f64) {
    let clamped_x = x.clamp(0.0, state.width.saturating_sub(1) as f64);
    let clamped_y = y.clamp(0.0, state.height.saturating_sub(1) as f64);

    // Check if dragging a window titlebar
    let titlebar_drag = state
        .cursors
        .get(&cursor_id)
        .and_then(|c| c.dragging_titlebar);

    if let Some((win_id, ox, oy)) = titlebar_drag {
        if let Some(c) = state.cursors.get_mut(&cursor_id) {
            c.x = clamped_x;
            c.y = clamped_y;
            c.push_trail(clamped_x, clamped_y);
        }
        if let Some(win) = state.get_window_mut(win_id) {
            win.x = (clamped_x - ox) as i32;
            win.y = (clamped_y - oy) as i32;
        }
        return;
    }

    // Update cursor coordinates & trail
    let (prev_hovered, grabbed_window, in_touch_mode) = {
        let Some(c) = state.cursors.get_mut(&cursor_id) else {
            return;
        };
        c.x = clamped_x;
        c.y = clamped_y;
        c.push_trail(clamped_x, clamped_y);
        (c.hovered_window, c.grabbed_window, c.in_touch_mode)
    };

    // Determine target window (grabbed window takes precedence while button held)
    let hit = if let Some(gw) = grabbed_window {
        Some((gw, false))
    } else {
        state.window_at(clamped_x, clamped_y)
    };

    let target_win_id = hit.and_then(|(wid, is_titlebar)| if is_titlebar { None } else { Some(wid) });

    if let Some(c) = state.cursors.get_mut(&cursor_id) {
        c.hovered_window = target_win_id;
    }

    let time = state.timestamp_ms();

    // Handle pointer leave from previous window
    if prev_hovered != target_win_id {
        if let Some(old_wid) = prev_hovered {
            if !in_touch_mode {
                send_pointer_leave(state, old_wid, cursor_id);
            }
        }
        if let Some(new_wid) = target_win_id {
            if !in_touch_mode {
                let (sx, sy) = surface_local_coords(state, new_wid, clamped_x, clamped_y);
                send_pointer_enter(state, new_wid, cursor_id, sx, sy);
            }
        }
    }

    // Deliver motion to target window
    if let Some(wid) = target_win_id {
        let (sx, sy) = surface_local_coords(state, wid, clamped_x, clamped_y);
        if in_touch_mode {
            send_touch_motion(state, wid, cursor_id as i32, time, sx, sy);
        } else {
            send_pointer_motion(state, wid, time, sx, sy);
        }
    }
}

pub fn handle_cursor_button(
    state: &mut CompositorState,
    cursor_id: u32,
    is_left: bool,
    pressed: bool,
) {
    let (cx, cy) = match state.cursors.get_mut(&cursor_id) {
        Some(c) => {
            if is_left {
                c.left_down = pressed;
            } else {
                c.right_down = pressed;
            }
            (c.x, c.y)
        }
        None => return,
    };

    if !pressed {
        // Release titlebar drag if active
        let was_titlebar = state
            .cursors
            .get_mut(&cursor_id)
            .and_then(|c| c.dragging_titlebar.take())
            .is_some();
        if was_titlebar {
            return;
        }

        let (grabbed, in_touch) = match state.cursors.get_mut(&cursor_id) {
            Some(c) => {
                let g = c.grabbed_window.take();
                let t = c.in_touch_mode;
                c.in_touch_mode = false;
                (g, t)
            }
            None => return,
        };

        let time = state.timestamp_ms();
        if let Some(wid) = grabbed {
            if in_touch {
                send_touch_up(state, wid, cursor_id as i32, time);
            } else {
                let btn = if is_left { BTN_LEFT } else { BTN_RIGHT };
                send_pointer_button(state, wid, time, btn, wl_pointer::ButtonState::Released);
            }
        }
        return;
    }

    // Pressed == true
    let Some((wid, is_titlebar)) = state.window_at(cx, cy) else {
        return;
    };

    if is_titlebar && is_left {
        if let Some(win) = state.get_window(wid) {
            let ox = cx - win.x as f64;
            let oy = cy - win.y as f64;
            if let Some(c) = state.cursors.get_mut(&cursor_id) {
                c.dragging_titlebar = Some((wid, ox, oy));
            }
        }
        return;
    }

    // Activate window WITHOUT deactivating other windows that have active cursors! (Dual/Multi-Focus)
    activate_window_concurrent(state, wid, cursor_id);
    set_keyboard_focus(state, wid);

    // Count how many OTHER cursors already hold a button inside this same window
    let other_active_in_win = state
        .cursors
        .values()
        .filter(|c| c.id != cursor_id && c.grabbed_window == Some(wid))
        .count();

    let profile = state
        .get_window(wid)
        .map(|w| w.profile)
        .unwrap_or(AppProfile::VirtualSeatHybrid);

    let use_touch = is_left
        && profile == AppProfile::VirtualSeatHybrid
        && (other_active_in_win > 0 || client_has_touch(state, wid));

    if let Some(c) = state.cursors.get_mut(&cursor_id) {
        c.grabbed_window = Some(wid);
        c.in_touch_mode = use_touch;
    }

    let time = state.timestamp_ms();
    let (sx, sy) = surface_local_coords(state, wid, cx, cy);

    if state.debug_input {
        eprintln!(
            "[router] cursor={} button={} pressed={} win={} mode={}",
            cursor_id,
            if is_left { "left" } else { "right" },
            pressed,
            wid,
            if use_touch { "wl_touch" } else { "wl_pointer" }
        );
    }

    if use_touch {
        send_touch_down(state, wid, cursor_id as i32, time, sx, sy);
    } else {
        let btn = if is_left { BTN_LEFT } else { BTN_RIGHT };
        send_pointer_button(state, wid, time, btn, wl_pointer::ButtonState::Pressed);
    }
}

fn surface_local_coords(state: &CompositorState, win_id: u32, x: f64, y: f64) -> (f64, f64) {
    if let Some(w) = state.get_window(win_id) {
        (x - w.x as f64, y - w.y as f64)
    } else {
        (x, y)
    }
}

fn client_has_touch(state: &CompositorState, win_id: u32) -> bool {
    let Some(w) = state.get_window(win_id) else {
        return false;
    };
    state
        .client_seats
        .get(&w.client_id)
        .map(|s| !s.touches.is_empty())
        .unwrap_or(false)
}

fn activate_window_concurrent(state: &mut CompositorState, win_id: u32, cursor_id: u32) {
    let serial = state.next_serial();
    if let Some(win) = state.get_window_mut(win_id) {
        if !win.active_cursors.contains(&cursor_id) {
            win.active_cursors.push(cursor_id);
        }
        if !win.activated {
            win.activated = true;
            if let Some(toplevel) = &win.toplevel {
                let states = (xdg_toplevel::State::Activated as u32).to_ne_bytes().to_vec();
                toplevel.configure(win.width, win.height, states);
            }
            let _ = serial;
        }
    }
}

fn send_pointer_enter(state: &mut CompositorState, win_id: u32, cursor_id: u32, sx: f64, sy: f64) {
    let serial = state.next_serial();
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    let cid = win.client_id.clone();
    let surface = win.surface.clone();
    if let Some(seats) = state.client_seats.get(&cid) {
        for ptr in &seats.pointers {
            ptr.enter(serial, &surface, sx, sy);
            ptr.frame();
        }
    }
    if state.debug_input {
        eprintln!("[router] cursor={} pointer_enter win={}", cursor_id, win_id);
    }
}

fn send_pointer_leave(state: &mut CompositorState, win_id: u32, cursor_id: u32) {
    let serial = state.next_serial();
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    let cid = win.client_id.clone();
    let surface = win.surface.clone();
    if let Some(seats) = state.client_seats.get(&cid) {
        for ptr in &seats.pointers {
            ptr.leave(serial, &surface);
            ptr.frame();
        }
    }
    if state.debug_input {
        eprintln!("[router] cursor={} pointer_leave win={}", cursor_id, win_id);
    }
}

fn send_pointer_motion(state: &CompositorState, win_id: u32, time: u32, sx: f64, sy: f64) {
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for ptr in &seats.pointers {
            ptr.motion(time, sx, sy);
            ptr.frame();
        }
    }
}

fn send_pointer_button(
    state: &mut CompositorState,
    win_id: u32,
    time: u32,
    button: u32,
    btn_state: wl_pointer::ButtonState,
) {
    let serial = state.next_serial();
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for ptr in &seats.pointers {
            ptr.button(serial, time, button, btn_state);
            ptr.frame();
        }
    }
}

fn send_touch_down(
    state: &mut CompositorState,
    win_id: u32,
    touch_id: i32,
    time: u32,
    sx: f64,
    sy: f64,
) {
    let serial = state.next_serial();
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    let surface = win.surface.clone();
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for touch in &seats.touches {
            touch.down(serial, time, &surface, touch_id, sx, sy);
            touch.frame();
        }
    }
}

fn send_touch_motion(
    state: &CompositorState,
    win_id: u32,
    touch_id: i32,
    time: u32,
    sx: f64,
    sy: f64,
) {
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for touch in &seats.touches {
            touch.motion(time, touch_id, sx, sy);
            touch.frame();
        }
    }
}

pub fn handle_cursor_scroll(state: &mut CompositorState, cursor_id: u32, dx: f64, dy: f64) {
    let Some((cx, cy)) = state.cursors.get(&cursor_id).map(|c| (c.x, c.y)) else {
        return;
    };
    let Some((wid, false)) = state.window_at(cx, cy) else {
        return;
    };
    let time = state.timestamp_ms();
    let Some(win) = state.get_window(wid) else {
        return;
    };
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for ptr in &seats.pointers {
            if dy.abs() > 0.001 {
                ptr.axis(time, wl_pointer::Axis::VerticalScroll, dy);
            }
            if dx.abs() > 0.001 {
                ptr.axis(time, wl_pointer::Axis::HorizontalScroll, dx);
            }
            ptr.frame();
        }
    }
}

pub fn handle_cursor_key(state: &mut CompositorState, cursor_id: u32, keycode: u32, pressed: bool) {
    // Route key to cursor's hovered window if any, otherwise to keyboard_focused_window
    let target_wid = state
        .cursors
        .get(&cursor_id)
        .and_then(|c| c.hovered_window)
        .or(state.keyboard_focused_window);

    let Some(wid) = target_wid else {
        return;
    };
    let serial = state.next_serial();
    let time = state.timestamp_ms();
    let kstate = if pressed {
        wl_keyboard::KeyState::Pressed
    } else {
        wl_keyboard::KeyState::Released
    };
    if let Some(win) = state.get_window(wid) {
        if let Some(seats) = state.client_seats.get(&win.client_id) {
            for kbd in &seats.keyboards {
                kbd.key(serial, time, keycode, kstate);
            }
        }
    }
}

fn set_keyboard_focus(state: &mut CompositorState, new_wid: u32) {
    if state.keyboard_focused_window == Some(new_wid) {
        return;
    }
    let old_wid = state.keyboard_focused_window;
    state.keyboard_focused_window = Some(new_wid);

    if let Some(ow) = old_wid {
        let serial = state.next_serial();
        if let Some(win) = state.get_window(ow) {
            let surf = win.surface.clone();
            if let Some(seats) = state.client_seats.get(&win.client_id) {
                for kbd in &seats.keyboards {
                    kbd.leave(serial, &surf);
                }
            }
        }
    }

    let serial = state.next_serial();
    if let Some(win) = state.get_window(new_wid) {
        let surf = win.surface.clone();
        if let Some(seats) = state.client_seats.get(&win.client_id) {
            for kbd in &seats.keyboards {
                kbd.enter(serial, &surf, Vec::new());
            }
        }
    }
}

fn send_touch_up(state: &mut CompositorState, win_id: u32, touch_id: i32, time: u32) {
    let serial = state.next_serial();
    let Some(win) = state.get_window(win_id) else {
        return;
    };
    if let Some(seats) = state.client_seats.get(&win.client_id) {
        for touch in &seats.touches {
            touch.up(serial, time, touch_id);
            touch.frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n_agents_move_and_keep_independent_trails() {
        let mut state = CompositorState::new(1280, 720, 1, None, "split".to_string(), false);
        state.spawn_agent(1, "AI 01".to_string(), 0x3b82f6, 100.0, 100.0);
        state.spawn_agent(2, "AI 02".to_string(), 0xef4444, 400.0, 300.0);

        handle_cursor_motion(&mut state, 1, 150.0, 160.0);
        handle_cursor_motion(&mut state, 2, 450.0, 320.0);

        let c1 = state.cursors.get(&1).unwrap();
        let c2 = state.cursors.get(&2).unwrap();
        assert_eq!((c1.x, c1.y), (150.0, 160.0));
        assert_eq!((c2.x, c2.y), (450.0, 320.0));
        assert_eq!(c1.trail.len(), 1);
        assert_eq!(c2.trail.len(), 1);
    }

    #[test]
    fn cursors_clamp_within_output_bounds() {
        let mut state = CompositorState::new(800, 600, 2, None, "split".to_string(), false);
        assert_eq!(state.seat_count, 2);
        state.spawn_agent(7, "AI 07".to_string(), 0x10b981, 0.0, 0.0);
        handle_cursor_motion(&mut state, 7, 9999.0, -50.0);
        let c = state.cursors.get(&7).unwrap();
        assert_eq!((c.x, c.y), (799.0, 0.0));
    }
}
