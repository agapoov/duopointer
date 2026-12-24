mod gateway;
mod renderer;
mod router;
mod state;
mod wayland;

use gateway::{parse_hex_color, AgentGateway, GatewayCommand, DEFAULT_SOCKET_PATH};
use softbuffer::{Context, Surface};
use state::CompositorState;
use std::num::NonZeroU32;
use std::sync::Arc;
use wayland::ClientState;
use wayland_server::{Display, ListeningSocket};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

struct DuoPointerApp {
    display: Display<CompositorState>,
    listener: ListeningSocket,
    state: CompositorState,
    gateway: AgentGateway,
    window: Option<Arc<Window>>,
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
}

impl DuoPointerApp {
    fn pump_wayland_and_gateway(&mut self) {
        // Accept new Wayland clients
        while let Ok(Some(stream)) = self.listener.accept() {
            let _ = self
                .display
                .handle()
                .insert_client(stream, Arc::new(ClientState));
        }

        // Process AI Agent Gateway commands
        while let Ok(cmd) = self.gateway.rx.try_recv() {
            match cmd {
                GatewayCommand::CreateAgent {
                    id,
                    name,
                    color,
                    x,
                    y,
                } => {
                    let c = parse_hex_color(&color);
                    self.state.spawn_agent(id, name, c, x, y);
                }
                GatewayCommand::RemoveAgent { id } => {
                    self.state.remove_agent(id);
                }
                GatewayCommand::Move { id, x, y } => {
                    router::handle_cursor_motion(&mut self.state, id, x, y);
                }
                GatewayCommand::Button {
                    id,
                    button,
                    pressed,
                } => {
                    let is_left = button != "right";
                    router::handle_cursor_button(&mut self.state, id, is_left, pressed);
                }
                GatewayCommand::Scroll { id, dx, dy } => {
                    router::handle_cursor_scroll(&mut self.state, id, dx, dy);
                }
                GatewayCommand::Key {
                    id,
                    keycode,
                    pressed,
                } => {
                    router::handle_cursor_key(&mut self.state, id, keycode, pressed);
                }
                GatewayCommand::Screenshot { path } => {
                    self.state.pending_screenshot = Some(path);
                }
                GatewayCommand::Record { dir, enabled } => {
                    if enabled {
                        let _ = std::fs::create_dir_all(&dir);
                        self.state.record_dir = Some(dir);
                        self.state.record_frame_idx = 0;
                    } else {
                        self.state.record_dir = None;
                    }
                }
                GatewayCommand::ListState => {
                    eprintln!(
                        "[gateway] cursors={} windows={}",
                        self.state.cursors.len(),
                        self.state.windows.len()
                    );
                }
            }
        }

        // Dispatch Wayland client requests & flush events
        let _ = self.display.dispatch_clients(&mut self.state);
        let _ = self.display.flush_clients();
    }

    fn redraw(&mut self) {
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let w = self.state.width.max(1);
        let h = self.state.height.max(1);
        if let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) {
            let _ = surface.resize(nw, nh);
            if let Ok(mut buffer) = surface.buffer_mut() {
                renderer::render_frame(&mut buffer, w as usize, h as usize, &self.state);
                if let Some(path) = self.state.pending_screenshot.take() {
                    save_ppm(&path, &buffer, w as usize, h as usize);
                }
                if let Some(dir) = self.state.record_dir.clone() {
                    let idx = self.state.record_frame_idx;
                    self.state.record_frame_idx += 1;
                    let frame_path = format!("{}/frame_{:05}.ppm", dir, idx);
                    save_ppm(&frame_path, &buffer, w as usize, h as usize);
                }
                let _ = buffer.present();
            }
        }
    }
}

fn save_ppm(path: &str, buf: &[u32], width: usize, height: usize) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::File::create(path) {
        let header = format!("P6\n{} {}\n255\n", width, height);
        let _ = f.write_all(header.as_bytes());
        let mut rgb = Vec::with_capacity(width * height * 3);
        for &px in buf.iter().take(width * height) {
            rgb.push(((px >> 16) & 0xFF) as u8);
            rgb.push(((px >> 8) & 0xFF) as u8);
            rgb.push((px & 0xFF) as u8);
        }
        let _ = f.write_all(&rgb);
    }
}

impl ApplicationHandler for DuoPointerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("DuoPointer — N-Seat Multi-Agent Wayland Compositor")
                .with_inner_size(LogicalSize::new(self.state.width, self.state.height))
                .with_resizable(false);
            let win = Arc::new(event_loop.create_window(attrs).expect("create winit window"));
            win.set_cursor_visible(false);
            let ctx = Context::new(Arc::clone(&win)).expect("create softbuffer context");
            let surf = Surface::new(&ctx, Arc::clone(&win)).expect("create softbuffer surface");
            self.window = Some(win);
            self.surface = Some(surf);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.state.width = size.width.max(1);
                self.state.height = size.height.max(1);
            }
            WindowEvent::CursorMoved { position, .. } => {
                router::handle_cursor_motion(&mut self.state, 0, position.x, position.y);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        router::handle_cursor_button(&mut self.state, 0, true, pressed);
                    }
                    MouseButton::Right => {
                        router::handle_cursor_button(&mut self.state, 0, false, pressed);
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x as f64 * 15.0, -y as f64 * 15.0),
                    MouseScrollDelta::PixelDelta(p) => (-p.x, -p.y),
                };
                router::handle_cursor_scroll(&mut self.state, 0, dx, dy);
            }
            WindowEvent::RedrawRequested => {
                self.pump_wayland_and_gateway();
                self.redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        self.pump_wayland_and_gateway();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let debug_input = args.iter().any(|a| a == "--debug-dual-input");
    let seat_count: u32 = args
        .windows(2)
        .find(|w| w[0] == "--seats")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(1)
        .max(1);
    let initial_win_size: Option<(i32, i32)> = args
        .windows(2)
        .find(|w| w[0] == "--win-size")
        .and_then(|w| {
            let mut parts = w[1].split('x');
            let ww = parts.next()?.parse().ok()?;
            let hh = parts.next()?.parse().ok()?;
            Some((ww, hh))
        });

    let output_size: (u32, u32) = args
        .windows(2)
        .find(|w| w[0] == "--output-size")
        .and_then(|w| {
            let mut parts = w[1].split('x');
            let ww = parts.next()?.parse().ok()?;
            let hh = parts.next()?.parse().ok()?;
            Some((ww, hh))
        })
        .unwrap_or((1280, 720));

    let layout_mode: String = args
        .windows(2)
        .find(|w| w[0] == "--layout")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| "split".to_string());

    let display: Display<CompositorState> = Display::new().expect("create wayland display");
    wayland::register_globals(&display.handle(), seat_count);

    let listener = ListeningSocket::bind_auto("duopointer", 0..32)
        .expect("bind wayland listening socket");
    let socket_name = listener
        .socket_name()
        .and_then(|s| s.to_str())
        .unwrap_or("duopointer-0")
        .to_string();

    let gateway = AgentGateway::start(DEFAULT_SOCKET_PATH).expect("start agent gateway");

    eprintln!("======================================================");
    eprintln!(" DuoPointer Compositor running! (seats={})", seat_count);
    eprintln!("   WAYLAND_DISPLAY={}", socket_name);
    eprintln!("   AGENT_GATEWAY={}", DEFAULT_SOCKET_PATH);
    eprintln!("======================================================");

    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = DuoPointerApp {
        display,
        listener,
        state: CompositorState::new(
            output_size.0,
            output_size.1,
            seat_count,
            initial_win_size,
            layout_mode,
            debug_input,
        ),
        gateway,
        window: None,
        surface: None,
    };

    event_loop.run_app(&mut app).expect("run event loop");
}
