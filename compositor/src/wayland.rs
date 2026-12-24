use crate::state::{AppProfile, BufferData, ClientWindow, CompositorState, ShmPoolData};
use memmap2::Mmap;
use std::sync::Arc;
use wayland_protocols::xdg::shell::server::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{self, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::{self, WlCompositor},
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{self, WlDataDeviceManager},
    wl_data_source::{self, WlDataSource},
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_region::{self, WlRegion},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::{self, WlShmPool},
    wl_subcompositor::{self, WlSubcompositor},
    wl_subsurface::{self, WlSubsurface},
    wl_surface::{self, WlSurface},
    wl_touch::{self, WlTouch},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub struct ClientState;
impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

pub fn register_globals(dh: &DisplayHandle, seat_count: u32) {
    dh.create_global::<CompositorState, WlCompositor, _>(5, ());
    dh.create_global::<CompositorState, WlSubcompositor, _>(1, ());
    dh.create_global::<CompositorState, WlShm, _>(1, ());
    dh.create_global::<CompositorState, WlDataDeviceManager, _>(3, ());
    dh.create_global::<CompositorState, XdgWmBase, _>(3, ());
    for seat_idx in 0..seat_count.max(1) {
        dh.create_global::<CompositorState, WlSeat, u32>(7, seat_idx);
    }
    dh.create_global::<CompositorState, WlOutput, _>(3, ());
}

// --- wl_compositor ---
impl GlobalDispatch<WlCompositor, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<WlCompositor>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WlCompositor, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlCompositor,
        request: wl_compositor::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                data_init.init(id, ());
            }
            wl_compositor::Request::CreateRegion { id } => {
                data_init.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegion, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlRegion,
        _request: wl_region::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlCallback, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlCallback,
        _request: wl_callback::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

// --- wl_surface ---
impl Dispatch<WlSurface, ()> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        surface: &WlSurface,
        request: wl_surface::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let key = (client.id(), CompositorState::surface_id(surface));
        match request {
            wl_surface::Request::Attach { buffer, .. } => {
                state.pending_buffers.insert(key, buffer);
            }
            wl_surface::Request::Frame { callback } => {
                let cb = data_init.init(callback, ());
                state.frame_callbacks.push(cb);
            }
            wl_surface::Request::Commit => {
                let now = state.timestamp_ms();
                for cb in state.frame_callbacks.drain(..) {
                    cb.done(now);
                }
                if let Some(Some(buf)) = state.pending_buffers.remove(&key) {
                    let bkey = (client.id(), buf.id().protocol_id());
                    if let Some(bdata) = state.buffer_data.get(&bkey).cloned() {
                        // Resolve either a direct toplevel window OR a child wl_subsurface (e.g. Firefox WebRender)
                        let resolved = if let Some(&wid) = state.surface_to_window.get(&key) {
                            Some((wid, 0i32, 0i32, false))
                        } else if let Some(&(parent_sid, ox, oy)) = state.subsurfaces.get(&key) {
                            state
                                .surface_to_window
                                .get(&(client.id(), parent_sid))
                                .map(|&wid| (wid, ox, oy, true))
                        } else {
                            None
                        };

                        if let Some((wid, ox, oy, is_sub)) = resolved {
                            if let Ok(mmap) = unsafe { Mmap::map(&bdata.pool.fd) } {
                                let w = bdata.width.max(0) as usize;
                                let h = bdata.height.max(0) as usize;
                                let stride = bdata.stride.max(0) as usize;
                                if !is_sub {
                                    let mut pixels = vec![0u32; w * h];
                                    for y in 0..h {
                                        let row_off = bdata.offset + y * stride;
                                        for x in 0..w {
                                            let px_off = row_off + x * 4;
                                            if px_off + 4 <= mmap.len() {
                                                let b = mmap[px_off] as u32;
                                                let g = mmap[px_off + 1] as u32;
                                                let r = mmap[px_off + 2] as u32;
                                                pixels[y * w + x] = (r << 16) | (g << 8) | b;
                                            }
                                        }
                                    }
                                    if let Some(win) = state.get_window_mut(wid) {
                                        win.width = bdata.width;
                                        win.height = bdata.height;
                                        win.pixels = pixels;
                                    }
                                } else if let Some(win) = state.get_window_mut(wid) {
                                    let ww = win.width.max(1) as usize;
                                    let wh = win.height.max(1) as usize;
                                    if win.pixels.len() != ww * wh {
                                        win.pixels.resize(ww * wh, 0x111827);
                                    }
                                    for y in 0..h {
                                        let dy = oy + y as i32;
                                        if dy < 0 || dy >= wh as i32 {
                                            continue;
                                        }
                                        let row_off = bdata.offset + y * stride;
                                        for x in 0..w {
                                            let dx = ox + x as i32;
                                            if dx < 0 || dx >= ww as i32 {
                                                continue;
                                            }
                                            let px_off = row_off + x * 4;
                                            if px_off + 4 <= mmap.len() {
                                                let b = mmap[px_off] as u32;
                                                let g = mmap[px_off + 1] as u32;
                                                let r = mmap[px_off + 2] as u32;
                                                win.pixels[dy as usize * ww + dx as usize] =
                                                    (r << 16) | (g << 8) | b;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    buf.release();
                }
            }
            _ => {}
        }
    }
}

// --- wl_shm ---
impl GlobalDispatch<WlShm, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<WlShm>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let shm = data_init.init(resource, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlShm,
        request: wl_shm::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            let pool = Arc::new(ShmPoolData {
                fd,
                _size: size.max(0) as usize,
            });
            data_init.init(id, pool);
        }
    }
}

impl Dispatch<WlShmPool, Arc<ShmPoolData>> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        _resource: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Arc<ShmPoolData>,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            offset,
            width,
            height,
            stride,
            format,
        } = request
        {
            let buf = data_init.init(id, ());
            let fmt_raw: u32 = format.into();
            state.buffer_data.insert(
                (client.id(), buf.id().protocol_id()),
                BufferData {
                    pool: Arc::clone(pool),
                    offset: offset.max(0) as usize,
                    width,
                    height,
                    stride,
                    _format: fmt_raw,
                },
            );
        }
    }
}

impl Dispatch<WlBuffer, ()> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &WlBuffer,
        request: wl_buffer::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_buffer::Request::Destroy = request {
            state
                .buffer_data
                .remove(&(client.id(), resource.id().protocol_id()));
        }
    }
}

// --- xdg_wm_base / xdg_surface / xdg_toplevel ---
impl GlobalDispatch<XdgWmBase, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<XdgWmBase>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<XdgWmBase, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &XdgWmBase,
        request: xdg_wm_base::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_wm_base::Request::CreatePositioner { id } => {
                data_init.init(id, ());
            }
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                data_init.init(id, surface);
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgPositioner, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &XdgPositioner,
        _request: xdg_positioner::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgPopup, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &XdgPopup,
        _request: xdg_popup::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, WlSurface> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        xdg_surface: &XdgSurface,
        request: xdg_surface::Request,
        surface: &WlSurface,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_surface::Request::GetPopup { id, .. } => {
                let popup = data_init.init(id, ());
                let serial = state.next_serial();
                popup.configure(0, 0, 200, 150);
                xdg_surface.configure(serial);
            }
            xdg_surface::Request::GetToplevel { id } => {
                let wid = state.next_window_id;
                state.next_window_id += 1;

                let toplevel = data_init.init(id, wid);
                // Place windows using --win-size override, --layout pentest (2 left + 1 right), or 50/50 split
                let (wx, wy, ww, wh) = if let Some((iw, ih)) = state.initial_win_size {
                    (24, 46, iw, ih)
                } else if state.layout_mode == "pentest" {
                    let half_w = (state.width / 2) as i32;
                    let half_h = (state.height as i32 - 48) / 2;
                    let full_h = state.height as i32 - 24;
                    match wid {
                        1 => (0, 24, half_w - 2, half_h),
                        2 => (0, 24 + half_h + 24, half_w - 2, full_h - half_h - 24),
                        3 => (half_w, 24, state.width as i32 - half_w, full_h),
                        _ => (60, 70, 580, 480),
                    }
                } else if wid == 1 {
                    (12, 36, 622, 646)
                } else if wid == 2 {
                    (646, 36, 622, 646)
                } else {
                    let offset = ((wid - 1) as i32 * 40) % 240;
                    (60 + offset, 70 + offset, 580, 480)
                };
                let win = ClientWindow {
                    id: wid,
                    client_id: client.id(),
                    surface: surface.clone(),
                    toplevel: Some(toplevel.clone()),
                    title: format!("Window {}", wid),
                    app_id: String::new(),
                    profile: AppProfile::VirtualSeatHybrid,
                    x: wx,
                    y: wy,
                    width: ww,
                    height: wh,
                    pixels: Vec::new(),
                    activated: true,
                    active_cursors: Vec::new(),
                };
                state
                    .surface_to_window
                    .insert((client.id(), CompositorState::surface_id(surface)), wid);
                state.windows.push(win);

                let serial = state.next_serial();
                let states = (xdg_toplevel::State::Activated as u32).to_ne_bytes().to_vec();
                toplevel.configure(ww, wh, states);
                xdg_surface.configure(serial);
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevel, u32> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &XdgToplevel,
        request: xdg_toplevel::Request,
        win_id: &u32,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let Some(win) = state.get_window_mut(*win_id) {
            match request {
                xdg_toplevel::Request::SetTitle { title } => {
                    win.title = title;
                }
                xdg_toplevel::Request::SetAppId { app_id } => {
                    win.profile = if app_id.contains("multiseat") || app_id.contains("gtk4-demo") {
                        AppProfile::NativeMultiseat
                    } else if app_id.contains("xwayland") || app_id.contains("legacy") {
                        AppProfile::StrictSingle
                    } else {
                        AppProfile::VirtualSeatHybrid
                    };
                    win.app_id = app_id;
                }
                _ => {}
            }
        }
    }
}

// --- wl_seat (Per-client virtualized seat OR N native seats via --seats N) ---
impl GlobalDispatch<WlSeat, u32> for CompositorState {
    fn bind(
        state: &mut Self,
        _dh: &DisplayHandle,
        client: &Client,
        resource: New<WlSeat>,
        seat_idx: &u32,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let seat = data_init.init(resource, *seat_idx);
        seat.capabilities(
            wl_seat::Capability::Pointer
                | wl_seat::Capability::Touch
                | wl_seat::Capability::Keyboard,
        );
        if seat.version() >= 2 {
            seat.name(format!("seat{}", seat_idx));
        }
        state
            .client_seats
            .entry(client.id())
            .or_default()
            .seats
            .push(seat);
    }
}

impl Dispatch<WlSeat, u32> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        _resource: &WlSeat,
        request: wl_seat::Request,
        _seat_idx: &u32,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetPointer { id } => {
                let ptr = data_init.init(id, ());
                state
                    .client_seats
                    .entry(client.id())
                    .or_default()
                    .pointers
                    .push(ptr);
            }
            wl_seat::Request::GetTouch { id } => {
                let touch = data_init.init(id, ());
                state
                    .client_seats
                    .entry(client.id())
                    .or_default()
                    .touches
                    .push(touch);
            }
            wl_seat::Request::GetKeyboard { id } => {
                let kbd = data_init.init(id, ());
                if kbd.version() >= 4 {
                    kbd.repeat_info(25, 400);
                }
                state
                    .client_seats
                    .entry(client.id())
                    .or_default()
                    .keyboards
                    .push(kbd);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlPointer,
        _request: wl_pointer::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlTouch, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlTouch,
        _request: wl_touch::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlKeyboard, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlKeyboard,
        _request: wl_keyboard::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

// --- wl_output ---
impl GlobalDispatch<WlOutput, ()> for CompositorState {
    fn bind(
        state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<WlOutput>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let output = data_init.init(resource, ());
        output.geometry(
            0,
            0,
            400,
            250,
            wl_output::Subpixel::Unknown,
            "DuoPointer".to_string(),
            "Virtual N-Seat Display".to_string(),
            wl_output::Transform::Normal,
        );
        output.mode(
            wl_output::Mode::Current | wl_output::Mode::Preferred,
            state.width as i32,
            state.height as i32,
            60_000,
        );
        if output.version() >= 2 {
            output.scale(1);
            output.done();
        }
    }
}

impl Dispatch<WlOutput, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlOutput,
        _request: wl_output::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

// --- wl_subcompositor / wl_subsurface ---
impl GlobalDispatch<WlSubcompositor, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<WlSubcompositor>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WlSubcompositor, ()> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        _resource: &WlSubcompositor,
        request: wl_subcompositor::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_subcompositor::Request::GetSubsurface {
            id,
            surface,
            parent,
        } = request
        {
            let sid = CompositorState::surface_id(&surface);
            let pid = CompositorState::surface_id(&parent);
            state.subsurfaces.insert((client.id(), sid), (pid, 0, 0));
            data_init.init(id, sid);
        }
    }
}

impl Dispatch<WlSubsurface, u32> for CompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        _resource: &WlSubsurface,
        request: wl_subsurface::Request,
        sid: &u32,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_subsurface::Request::SetPosition { x, y } = request {
            if let Some(entry) = state.subsurfaces.get_mut(&(client.id(), *sid)) {
                entry.1 = x;
                entry.2 = y;
            }
        }
    }
}

// --- wl_data_device_manager / wl_data_device / wl_data_source ---
impl GlobalDispatch<WlDataDeviceManager, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<WlDataDeviceManager>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WlDataDeviceManager, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                data_init.init(id, ());
            }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                data_init.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlDataDevice,
        _request: wl_data_device::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlDataSource, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlDataSource,
        _request: wl_data_source::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}
