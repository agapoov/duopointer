use std::collections::{HashMap, VecDeque};
use std::os::unix::io::OwnedFd;
use std::sync::Arc;
use wayland_protocols::xdg::shell::server::xdg_toplevel::XdgToplevel;
use wayland_server::backend::ClientId;
use wayland_server::protocol::wl_buffer::WlBuffer;
use wayland_server::protocol::wl_callback::WlCallback;
use wayland_server::protocol::wl_keyboard::WlKeyboard;
use wayland_server::protocol::wl_pointer::WlPointer;
use wayland_server::protocol::wl_seat::WlSeat;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::protocol::wl_touch::WlTouch;
use wayland_server::Resource;

pub const TITLEBAR_HEIGHT: i32 = 28;
pub const TRAIL_LEN: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppProfile {
    /// Default: 1 virtual wl_seat per window, dual-activated focus, auto wl_touch when 2+ cursors press inside same window.
    VirtualSeatHybrid,
    /// Patched toolkits (GTK4/Qt6): expose native multi-seat behavior.
    NativeMultiseat,
    /// Legacy fallback: merge all pointers into one.
    StrictSingle,
}

#[derive(Debug, Clone)]
pub struct AgentCursor {
    pub id: u32,
    pub name: String,
    pub color: u32, // 0x00RRGGBB
    pub x: f64,
    pub y: f64,
    pub left_down: bool,
    pub right_down: bool,
    pub trail: VecDeque<(f64, f64)>,
    /// Currently hovered window ID
    pub hovered_window: Option<u32>,
    /// Window currently grabbed via pointer or touch
    pub grabbed_window: Option<u32>,
    /// True if this cursor is currently emitting wl_touch instead of wl_pointer
    pub in_touch_mode: bool,
    /// If dragging a window by its titlebar: (window_id, offset_x, offset_y)
    pub dragging_titlebar: Option<(u32, f64, f64)>,
}

impl AgentCursor {
    pub fn new(id: u32, name: String, color: u32, x: f64, y: f64) -> Self {
        Self {
            id,
            name,
            color,
            x,
            y,
            left_down: false,
            right_down: false,
            trail: VecDeque::with_capacity(TRAIL_LEN),
            hovered_window: None,
            grabbed_window: None,
            in_touch_mode: false,
            dragging_titlebar: None,
        }
    }

    pub fn push_trail(&mut self, x: f64, y: f64) {
        if self.trail.len() >= TRAIL_LEN {
            self.trail.pop_front();
        }
        self.trail.push_back((x, y));
    }
}

pub struct ShmPoolData {
    pub fd: OwnedFd,
    pub _size: usize,
}

#[derive(Clone)]
pub struct BufferData {
    pub pool: Arc<ShmPoolData>,
    pub offset: usize,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub _format: u32,
}

pub struct ClientWindow {
    pub id: u32,
    pub client_id: ClientId,
    pub surface: WlSurface,
    pub toplevel: Option<XdgToplevel>,
    pub title: String,
    pub app_id: String,
    pub profile: AppProfile,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Copied XRGB8888/ARGB8888 pixels for fast blitting
    pub pixels: Vec<u32>,
    pub activated: bool,
    /// IDs of cursors currently hovering/focusing this window
    pub active_cursors: Vec<u32>,
}

pub struct ClientSeatState {
    pub seats: Vec<WlSeat>,
    pub pointers: Vec<WlPointer>,
    pub touches: Vec<WlTouch>,
    pub keyboards: Vec<WlKeyboard>,
}

impl Default for ClientSeatState {
    fn default() -> Self {
        Self {
            seats: Vec::new(),
            pointers: Vec::new(),
            touches: Vec::new(),
            keyboards: Vec::new(),
        }
    }
}

pub struct CompositorState {
    pub width: u32,
    pub height: u32,
    pub seat_count: u32,
    pub initial_win_size: Option<(i32, i32)>,
    pub layout_mode: String,
    pub next_window_id: u32,
    pub next_serial: u32,
    pub start_time: std::time::Instant,
    pub cursors: HashMap<u32, AgentCursor>,
    pub windows: Vec<ClientWindow>,
    pub keyboard_focused_window: Option<u32>,
    pub client_seats: HashMap<ClientId, ClientSeatState>,
    pub pending_buffers: HashMap<(ClientId, u32), Option<WlBuffer>>,
    pub buffer_data: HashMap<(ClientId, u32), BufferData>,
    pub surface_to_window: HashMap<(ClientId, u32), u32>,
    /// Maps child subsurface (ClientId, surface_id) -> (parent_surface_id, offset_x, offset_y)
    pub subsurfaces: HashMap<(ClientId, u32), (u32, i32, i32)>,
    pub frame_callbacks: Vec<WlCallback>,
    pub debug_input: bool,
    pub pending_screenshot: Option<String>,
    pub record_dir: Option<String>,
    pub record_frame_idx: u32,
}

impl CompositorState {
    pub fn new(
        width: u32,
        height: u32,
        seat_count: u32,
        initial_win_size: Option<(i32, i32)>,
        layout_mode: String,
        debug_input: bool,
    ) -> Self {
        let mut cursors = HashMap::new();
        // Cursor 0: Human primary pointer
        cursors.insert(
            0,
            AgentCursor::new(0, "Human".to_string(), 0xFFFFFF, width as f64 / 2.0, height as f64 / 2.0),
        );
        Self {
            width,
            height,
            seat_count: seat_count.max(1),
            initial_win_size,
            layout_mode,
            next_window_id: 1,
            next_serial: 1,
            start_time: std::time::Instant::now(),
            cursors,
            windows: Vec::new(),
            keyboard_focused_window: None,
            client_seats: HashMap::new(),
            pending_buffers: HashMap::new(),
            buffer_data: HashMap::new(),
            surface_to_window: HashMap::new(),
            subsurfaces: HashMap::new(),
            frame_callbacks: Vec::new(),
            debug_input,
            pending_screenshot: None,
            record_dir: None,
            record_frame_idx: 0,
        }
    }

    pub fn next_serial(&mut self) -> u32 {
        let s = self.next_serial;
        self.next_serial = self.next_serial.wrapping_add(1);
        s
    }

    pub fn timestamp_ms(&self) -> u32 {
        self.start_time.elapsed().as_millis() as u32
    }

    pub fn spawn_agent(&mut self, id: u32, name: String, color: u32, x: f64, y: f64) {
        let clamped_x = x.clamp(0.0, self.width as f64 - 1.0);
        let clamped_y = y.clamp(0.0, self.height as f64 - 1.0);
        self.cursors.insert(id, AgentCursor::new(id, name, color, clamped_x, clamped_y));
    }

    pub fn remove_agent(&mut self, id: u32) {
        if id != 0 {
            self.cursors.remove(&id);
        }
    }

    pub fn window_at(&self, x: f64, y: f64) -> Option<(u32, bool)> {
        // Iterate topmost first (reverse order)
        for win in self.windows.iter().rev() {
            let wx = win.x as f64;
            let wy = win.y as f64;
            let ww = win.width.max(120) as f64;
            let wh = win.height.max(60) as f64;

            // Titlebar hit test
            if x >= wx && x <= wx + ww && y >= wy - TITLEBAR_HEIGHT as f64 && y < wy {
                return Some((win.id, true));
            }
            // Client area hit test
            if x >= wx && x <= wx + ww && y >= wy && y <= wy + wh {
                return Some((win.id, false));
            }
        }
        None
    }

    pub fn get_window_mut(&mut self, id: u32) -> Option<&mut ClientWindow> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    pub fn get_window(&self, id: u32) -> Option<&ClientWindow> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn surface_id(surface: &WlSurface) -> u32 {
        surface.id().protocol_id()
    }
}
