//! Native Wayland client for verifying concurrent multi-window focus & simultaneous multi-pointer/touch dragging.
use memmap2::MmapMut;
use std::collections::HashMap;
use std::io::Write;
use std::os::fd::AsFd;
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    wl_touch,
};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const W: usize = 600;
const H: usize = 610;

struct Slider {
    y: usize,
    value: f64, // 0.0..1.0
    color: u32,
    active_id: Option<i32>,
}

struct DemoApp {
    title: String,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    surface: Option<wl_surface::WlSurface>,
    buffer: Option<wl_buffer::WlBuffer>,
    mmap: Option<MmapMut>,
    configured: bool,
    activated: bool,
    sliders: Vec<Slider>,
    active_touches: HashMap<i32, (f64, f64)>,
    pointer_pos: Option<(f64, f64)>,
    pointer_down: bool,
    dirty: bool,
}

impl DemoApp {
    fn new(title: String) -> Self {
        Self {
            title,
            compositor: None,
            shm: None,
            wm_base: None,
            surface: None,
            buffer: None,
            mmap: None,
            configured: false,
            activated: true,
            sliders: vec![
                Slider { y: 120, value: 0.35, color: 0x3B82F6, active_id: None },
                Slider { y: 240, value: 0.65, color: 0x10B981, active_id: None },
                Slider { y: 360, value: 0.50, color: 0xA855F7, active_id: None },
                Slider { y: 480, value: 0.25, color: 0xF59E0B, active_id: None },
            ],
            active_touches: HashMap::new(),
            pointer_pos: None,
            pointer_down: false,
            dirty: true,
        }
    }

    fn handle_press(&mut self, id: i32, x: f64, y: f64) {
        self.active_touches.insert(id, (x, y));
        for s in &mut self.sliders {
            if (y - s.y as f64).abs() <= 45.0 {
                s.active_id = Some(id);
                s.value = ((x - 40.0) / (W as f64 - 80.0)).clamp(0.0, 1.0);
                break;
            }
        }
        self.dirty = true;
    }

    fn handle_motion(&mut self, id: i32, x: f64, y: f64) {
        self.active_touches.insert(id, (x, y));
        for s in &mut self.sliders {
            if s.active_id == Some(id) {
                s.value = ((x - 40.0) / (W as f64 - 80.0)).clamp(0.0, 1.0);
            }
        }
        self.dirty = true;
    }

    fn handle_release(&mut self, id: i32) {
        self.active_touches.remove(&id);
        for s in &mut self.sliders {
            if s.active_id == Some(id) {
                s.active_id = None;
            }
        }
        self.dirty = true;
    }

    fn draw(&mut self) {
        let Some(mmap) = self.mmap.as_mut() else {
            return;
        };
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let Some(buffer) = self.buffer.as_ref() else {
            return;
        };

        let mut frame = vec![0x111827u32; W * H];

        // Header status bar (green when ACTIVATED, red when blurred)
        let header_col = if self.activated { 0x065F46 } else { 0x7F1D1D };
        fill_rect(&mut frame, 0, 0, W, 56, header_col);

        // Draw 4 interactive sliders
        for s in &self.sliders {
            let track_x = 40;
            let track_w = W - 80;
            let track_y = s.y - 16;
            fill_rect(&mut frame, track_x, track_y, track_w, 32, 0x1F2937);
            let fill_w = (s.value * track_w as f64) as usize;
            fill_rect(&mut frame, track_x, track_y, fill_w, 32, s.color);
            let knob_x = (track_x + fill_w).saturating_sub(10).min(W - 20);
            let knob_col = if s.active_id.is_some() { 0xFFFFFF } else { 0xCBD5E1 };
            fill_rect(&mut frame, knob_x, track_y - 6, 20, 44, knob_col);
        }

        // Draw live touch/pointer ripples
        for (&id, &(tx, ty)) in &self.active_touches {
            let cx = tx as i32;
            let cy = ty as i32;
            let col = match id % 4 {
                0 => 0x38BDF8,
                1 => 0xF87171,
                2 => 0x34D399,
                _ => 0xC084FC,
            };
            for dy in -12..=12 {
                for dx in -12..=12 {
                    let d2 = dx * dx + dy * dy;
                    if d2 >= 80 && d2 <= 144 {
                        let px = cx + dx;
                        let py = cy + dy;
                        if px >= 0 && py >= 0 && (px as usize) < W && (py as usize) < H {
                            frame[py as usize * W + px as usize] = col;
                        }
                    }
                }
            }
        }

        // Write ARGB8888 to shm mmap
        for (i, &px) in frame.iter().enumerate() {
            let off = i * 4;
            mmap[off] = (px & 0xFF) as u8;
            mmap[off + 1] = ((px >> 8) & 0xFF) as u8;
            mmap[off + 2] = ((px >> 16) & 0xFF) as u8;
            mmap[off + 3] = 0xFF;
        }

        surface.attach(Some(buffer), 0, 0);
        surface.damage(0, 0, W as i32, H as i32);
        surface.commit();
        self.dirty = false;
    }
}

fn fill_rect(frame: &mut [u32], x: usize, y: usize, w: usize, h: usize, color: u32) {
    for dy in 0..h {
        let py = y + dy;
        if py >= H {
            break;
        }
        for dx in 0..w {
            let px = x + dx;
            if px >= W {
                break;
            }
            frame[py * W + px] = color;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for DemoApp {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, version.min(5), qh, ()));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind(name, 1, qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base = Some(registry.bind(name, version.min(3), qh, ()));
                }
                "wl_seat" => {
                    let seat: wl_seat::WlSeat = registry.bind(name, version.min(7), qh, ());
                    let _ = seat.get_pointer(qh, ());
                    let _ = seat.get_touch(qh, ());
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_compositor::WlCompositor, _: wl_compositor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_surface::WlSurface, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_surface::WlSurface, _: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_shm::WlShm, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_shm::WlShm, _: wl_shm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_shm_pool::WlShmPool, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_shm_pool::WlShmPool, _: wl_shm_pool::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_buffer::WlBuffer, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_buffer::WlBuffer, _: wl_buffer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for DemoApp {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, event: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for DemoApp {
    fn event(state: &mut Self, xdg: &xdg_surface::XdgSurface, event: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg.ack_configure(serial);
            state.configured = true;
            state.dirty = true;
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for DemoApp {
    fn event(state: &mut Self, _: &xdg_toplevel::XdgToplevel, event: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_toplevel::Event::Configure { states, .. } = event {
            state.activated = states.chunks_exact(4).any(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) == 4);
            state.dirty = true;
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for DemoApp {
    fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_pointer::WlPointer, ()> for DemoApp {
    fn event(state: &mut Self, _: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { surface_x, surface_y, .. }
            | wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.pointer_pos = Some((surface_x, surface_y));
                if state.pointer_down {
                    state.handle_motion(-1, surface_x, surface_y);
                }
            }
            wl_pointer::Event::Button { state: btn_state, .. } => {
                let pressed = matches!(btn_state, wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed));
                state.pointer_down = pressed;
                if let Some((x, y)) = state.pointer_pos {
                    if pressed {
                        state.handle_press(-1, x, y);
                    } else {
                        state.handle_release(-1);
                    }
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_touch::WlTouch, ()> for DemoApp {
    fn event(state: &mut Self, _: &wl_touch::WlTouch, event: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_touch::Event::Down { id, x, y, .. } => state.handle_press(id, x, y),
            wl_touch::Event::Motion { id, x, y, .. } => state.handle_motion(id, x, y),
            wl_touch::Event::Up { id, .. } => state.handle_release(id),
            _ => {}
        }
    }
}

fn main() {
    let title = std::env::args().nth(1).unwrap_or_else(|| "DuoPointer Client".to_string());
    let conn = Connection::connect_to_env().expect("connect to WAYLAND_DISPLAY");
    let display = conn.display();
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();

    let mut app = DemoApp::new(title.clone());
    display.get_registry(&qh, ());
    queue.roundtrip(&mut app).expect("roundtrip 1");

    let compositor = app.compositor.clone().expect("wl_compositor");
    let shm = app.shm.clone().expect("wl_shm");
    let wm_base = app.wm_base.clone().expect("xdg_wm_base");

    let surface = compositor.create_surface(&qh, ());
    let xdg_surf = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surf.get_toplevel(&qh, ());
    toplevel.set_title(title);
    toplevel.set_app_id("duopointer-demo".to_string());
    surface.commit();

    // Allocate SHM buffer
    let size = W * H * 4;
    let mut tmp = tempfile::tempfile().expect("tempfile");
    tmp.write_all(&vec![0u8; size]).expect("zero shm");
    let mmap = unsafe { MmapMut::map_mut(&tmp).expect("mmap") };
    let pool = shm.create_pool(tmp.as_fd(), size as i32, &qh, ());
    let buffer = pool.create_buffer(0, W as i32, H as i32, (W * 4) as i32, wl_shm::Format::Argb8888, &qh, ());

    app.surface = Some(surface);
    app.buffer = Some(buffer);
    app.mmap = Some(mmap);

    loop {
        if app.configured && app.dirty {
            app.draw();
        }
        queue.blocking_dispatch(&mut app).expect("dispatch");
    }
}
