// Per-output surfaces and per-seat devices for the layer-shell backend.
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use wayland_client::protocol::wl_keyboard;
use crate::desktop::Desktop;
use crate::cursor::ToolCursor;

struct OutputSurface {
    id: String,
    output: wl_output::WlOutput,
    surface: wl_surface::WlSurface,
    fractional: Option<WpFractionalScaleV1>,
}
impl Drop for OutputSurface {
    fn drop(&mut self) { if let Some(scale) = self.fractional.take() { scale.destroy(); } }
}
impl Drop for WlPlat {
    fn drop(&mut self) { if let Some(viewport) = self.viewport.borrow_mut().take() { viewport.destroy(); } }
}
#[derive(Clone)]
struct Contact { id: i32, output: String, x: i32, y: i32 }
struct TouchAction { contact: Contact, kind: TouchKind }
struct PointerFocus {
    output: String,
    serial: u32,
    position: (i32, i32),
    applied: Option<(ToolCursor, i32)>,
}

fn set_pointer_image(pointer: &ThemedPointer, shm: &Shm, serial: u32, tool: ToolCursor, scale: i32)
    -> Option<()>
{
    let image = tool.image(scale as f64)?;
    let size = image.bitmap.width() as i32;
    let mut pool = smithay_client_toolkit::shm::slot::SlotPool::new(image.bitmap.data().len(), shm).ok()?;
    let (buffer, pixels) = pool.create_buffer(size, size, size * 4, wl_shm::Format::Argb8888).ok()?;
    copy_rect(pixels, image.bitmap.data(), size, size, (0, 0, size, size));
    let surface = pointer.surface();
    if surface.version() >= 3 { surface.set_buffer_scale(scale); }
    buffer.attach_to(surface).ok()?;
    surface.damage(0, 0, size / scale, size / scale);
    surface.commit();
    pointer.pointer().set_cursor(serial, Some(surface), image.hot.0 as i32 / scale, image.hot.1 as i32 / scale);
    Some(())
}

struct SeatDevices {
    seat: wl_seat::WlSeat,
    pointer: Option<ThemedPointer>,
    pointer_focus: Option<PointerFocus>,
    touch: Option<wl_touch::WlTouch>,
    keyboard: Option<ZwpVirtualKeyboardV1>,
    text_keyboard: Option<wl_keyboard::WlKeyboard>,
    keyboard_output: Option<String>,
    mods: u32,
    virtual_pointers: HashMap<String, ZwlrVirtualPointerV1>,
    contacts: HashMap<i32, Contact>,
    actions: Vec<TouchAction>,
    shapes: HashMap<i32, f64>,
}
impl SeatDevices {
    fn new(seat: wl_seat::WlSeat) -> Self {
        Self { seat, pointer: None, pointer_focus: None, touch: None, keyboard: None, text_keyboard: None, keyboard_output: None, mods: 0,
            virtual_pointers: HashMap::new(), contacts: HashMap::new(), actions: Vec::new(), shapes: HashMap::new() }
    }
}
impl Drop for SeatDevices {
    fn drop(&mut self) {
        if let Some(touch) = self.touch.take() { if touch.version() >= 3 { touch.release(); } }
        if let Some(keyboard) = self.keyboard.take() { keyboard.destroy(); }
        if let Some(keyboard) = self.text_keyboard.take() { if keyboard.version() >= 3 { keyboard.release(); } }
        for (_, pointer) in self.virtual_pointers.drain() { pointer.destroy(); }
    }
}
struct PlasmaWindow {
    _proxy: OrgKdePlasmaWindow,
    title: String,
    app_id: String,
    resource_name: String,
    resource_class: String,
    state: u32,
}

fn plasma_window_is_active_wps(state: u32, app_id: &str, resource_name: &str,
                               resource_class: &str, title: &str) -> bool {
    if state & 0x1 == 0 {
        return false;
    }
    if resource_name.is_empty() && resource_class.is_empty() {
        crate::wps::presentation_window(app_id, title)
    } else {
        crate::wps::presentation_window(&format!("{resource_name}\0{resource_class}"), title)
    }
}

struct WlState {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    conn: Connection,
    compositor: CompositorState,
    layer_shell: LayerShell,
    vk_manager: Option<ZwpVirtualKeyboardManagerV1>,
    vp_manager: Option<ZwlrVirtualPointerManagerV1>,
    fs_manager: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    vk: Rc<RefCell<Option<ZwpVirtualKeyboardV1>>>,
    uinput: Rc<RefCell<Option<crate::uinput::KeyInjector>>>,
    surfaces: Vec<OutputSurface>,
    seats: Vec<SeatDevices>,
    next_touch: i32,
    desktop: Desktop,
    /// KWin does not send wl_touch.shape. Read raw evdev contact sizes in the
    /// background and match them by position; never used as an input source.
    /// Contacts are stored as normalized (u, v, major) in the raw device's
    /// reference frame, so output transform/layout can be applied per match.
    evdev_sizes: Option<Receiver<Vec<crate::touch_evdev::Contact>>>,
    evdev_contacts: HashMap<i32, (f64, f64, f64)>,
    evdev_reference: (f64, f64),
    evdev_sizes_tried: bool,
    plasma_manager: Option<OrgKdePlasmaWindowManagement>,
    plasma_windows: HashMap<u32, PlasmaWindow>,
    wps_foreground: Rc<Cell<Option<bool>>>,
    wps_fullscreen: Rc<Cell<bool>>,
    gpu_enabled: bool,
    backend_pref: crate::app::RenderBackend,
}

const EVDEV_MATCH_RADIUS: f64 = 40.0;

#[derive(Clone, Copy)]
struct OutputTouchMap {
    width: f64,
    height: f64,
    origin_x: f64,
    origin_y: f64,
    /// 0, 1, 2, 3 = 0°, 90°, 180°, 270° after the output transform.
    rotation: u8,
    /// Logical workspace bounds (x, y, width, height) when the compositor
    /// maps the touchscreen across the whole desktop instead of one output.
    workspace: Option<(f64, f64, f64, f64)>,
}

fn touch_rotation(transform: wl_output::Transform) -> u8 {
    use wl_output::Transform;
    match transform {
        Transform::_90 | Transform::Flipped90 => 1,
        Transform::_180 | Transform::Flipped180 => 2,
        Transform::_270 | Transform::Flipped270 => 3,
        Transform::Normal | Transform::Flipped => 0,
        _ => 0,
    }
}

fn rotate_touch(u: f64, v: f64, rotation: u8) -> (f64, f64) {
    match rotation {
        1 => (1.0 - v, u),
        2 => (1.0 - u, 1.0 - v),
        3 => (v, 1.0 - u),
        _ => (u, v),
    }
}

/// Match a Wayland contact against raw evdev contacts after applying the same
/// two mappings libinput/KWin may use: touchscreen assigned to one output
/// (including output rotation), or mapped across the whole logical workspace.
fn nearest_wayland_major(
    active: &HashMap<i32, (f64, f64, f64)>,
    x: i32,
    y: i32,
    map: OutputTouchMap,
) -> Option<f64> {
    let (x, y) = (x as f64, y as f64);
    let mut best: Option<(f64, f64)> = None;
    let mut consider = |px: f64, py: f64, major: f64| {
        let dx = px - x;
        let dy = py - y;
        let distance = dx * dx + dy * dy;
        if distance <= EVDEV_MATCH_RADIUS * EVDEV_MATCH_RADIUS
            && best.is_none_or(|(current, _)| distance < current)
        {
            best = Some((distance, major));
        }
    };
    for &(u, v, major_fraction) in active.values() {
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || major_fraction <= 0.0 {
            continue;
        }
        // Device assigned to this output. Raw X maps to logical height on
        // 90°/270° outputs, so the size axis must use the same dimension.
        let (nx, ny) = rotate_touch(u, v, map.rotation);
        let x_axis = if map.rotation % 2 == 1 { map.height } else { map.width };
        consider(nx * map.width, ny * map.height, major_fraction * x_axis);
        // Device mapped to the whole workspace: raw u/v span the bounding box.
        if let Some((wx, wy, ww, wh)) = map.workspace {
            consider(
                wx + u * ww - map.origin_x,
                wy + v * wh - map.origin_y,
                major_fraction * ww,
            );
        }
    }
    best.map(|(_, major)| major)
}
impl WlState {
    fn update_cursors(&mut self) {
        for seat in &mut self.seats {
            let (Some(pointer), Some(focus)) = (&seat.pointer, &mut seat.pointer_focus) else { continue };
            let Some(output) = self.desktop.outputs.get(&focus.output) else { continue };
            let tool = ToolCursor::at(&output.app, Some(focus.position));
            let scale = if pointer.surface().version() >= 3 { output.app.scale.ceil() as i32 } else { 1 };
            if focus.applied == Some((tool, scale)) { continue; }
            if set_pointer_image(pointer, &self.shm, focus.serial, tool, scale).is_none() {
                let _ = pointer.set_cursor(&self.conn, CursorIcon::Default);
            }
            focus.applied = Some((tool, scale));
        }
    }

    fn surface_id(&self, surface: &wl_surface::WlSurface) -> Option<String> {
        self.surfaces.iter().find(|s| &s.surface == surface).map(|s| s.id.clone())
    }
    fn apply_scale(&mut self, id: &str, scale: f64) {
        let Some(output) = self.desktop.outputs.get(id) else { return };
        let platform = output.rt.backend.as_any().downcast_ref::<WlPlat>().unwrap();
        platform.set_scale(scale);
        let (w,h) = platform.logical.get(); let actual = platform.scale.get();
        if w > 0 && h > 0 { self.desktop.configure(id,w,h,actual); }
    }
    fn create_output(&mut self, output: wl_output::WlOutput, qh: &QueueHandle<Self>) {
        if self.surfaces.len() >= 16 || self.surfaces.iter().any(|s| s.output == output) { return; }
        let info = self.output_state.info(&output);
        let mut id = info.as_ref().and_then(|i| i.name.clone()).unwrap_or_else(|| format!("wl-{}",output.id().protocol_id()));
        if self.desktop.outputs.contains_key(&id) { id = format!("{id}-{}",output.id().protocol_id()); }
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(qh,surface.clone(),Layer::Overlay,Some("sidera"),Some(&output));
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0,0);
        let viewport = self.viewporter.as_ref().map(|v|v.get_viewport(&surface,qh,()));
        let fractional = self.fs_manager.as_ref().filter(|_|viewport.is_some()).map(|m|m.get_fractional_scale(&surface,qh,()));
        let scale = render_scale(info.map_or(1.0, |i|i.scale_factor as f64),viewport.is_some(),surface.version());
        let platform = WlPlat { compositor: self.compositor.clone(), layer: layer.clone(),conn:self.conn.clone(),qh:qh.clone(),
            frames:RefCell::new(ShmFrames::new(&self.shm)),logical:Cell::new((0,0)),dims:Cell::new((0,0)),scale:Cell::new(scale),
            viewport:RefCell::new(viewport),uinput:self.uinput.clone(),back:RefCell::new(Pixmap::new(1,1).unwrap()),
            vk:self.vk.clone(),pointer:RefCell::new(None),dirty:Cell::new(None),input_dirty:Cell::new(false),
            board_input:Cell::new(false),text_input:Cell::new(false),
            gpu_wanted:self.gpu_enabled,backend_pref:self.backend_pref,gpu:RefCell::new(None),gpu_tried:Cell::new(false),
            gpu_last_present:Cell::new(None),board:RefCell::new(None),
            wps_foreground:self.wps_foreground.clone(),wps_fullscreen:self.wps_fullscreen.clone() };
        self.desktop.add(id.clone(),Box::new(platform));
        self.surfaces.push(OutputSurface {id,output,surface,fractional});
        // No input or pixels before the compositor acknowledges the layer size.
        layer.commit();
    }
    fn remove_output(&mut self, id: &str) {
        self.desktop.remove(id);
        self.surfaces.retain(|surface|surface.id != id);
        for seat in &mut self.seats {
            if seat.pointer_focus.as_ref().is_some_and(|focus| focus.output == id) { seat.pointer_focus = None; }
            seat.contacts.retain(|_,c| c.output != id);
            seat.actions.retain(|a| a.contact.output != id);
            seat.shapes.retain(|key,_| seat.contacts.values().any(|c| c.id == *key));
            if let Some(pointer) = seat.virtual_pointers.remove(id) { pointer.destroy(); }
        }
    }
    fn select_seat(&mut self, index: usize, qh: &QueueHandle<Self>) {
        let seat = &mut self.seats[index];
        *self.vk.borrow_mut() = seat.keyboard.clone();
        if let Some(manager) = self.vp_manager.as_ref() {
            for surface in &self.surfaces {
                let pointer = seat.virtual_pointers.entry(surface.id.clone()).or_insert_with(||
                    manager.create_virtual_pointer_with_output(Some(&seat.seat),Some(&surface.output),qh,()));
                if let Some(output) = self.desktop.outputs.get(&surface.id) {
                    let platform = output.rt.backend.as_any().downcast_ref::<WlPlat>().unwrap();
                    *platform.pointer.borrow_mut() = Some(pointer.clone());
                }
            }
        }
    }
    fn cancel_seat(&mut self, index: usize) {
        let seat = &mut self.seats[index];
        let outputs: std::collections::HashSet<_> = seat.contacts.values().map(|c| c.output.clone())
            .chain(seat.actions.iter().map(|a| a.contact.output.clone())).collect();
        seat.contacts.clear(); seat.actions.clear(); seat.shapes.clear();
        for id in outputs {
            self.desktop.cancel(&id);
            // A canvas gesture can combine contacts from several seats. Reset
            // its remaining routes too, so a cancelled gesture cannot reappear.
            for other in &mut self.seats {
                other.contacts.retain(|_,c| c.output != id);
                other.actions.retain(|a| a.contact.output != id);
                other.shapes.retain(|key,_|other.contacts.values().any(|c|c.id == *key));
            }
        }
    }
    fn refresh_wps_state(&self) {
        if self.plasma_manager.is_none() {
            self.wps_foreground.set(None);
            self.wps_fullscreen.set(false);
            return;
        }
        // org_kde_plasma_window_management.state: active = 0x1, fullscreen = 0x8.
        let active = self.plasma_windows.values().find(|window| window.state & 0x1 != 0);
        let (foreground, fullscreen) = match active {
            Some(window) => {
                let wps = plasma_window_is_active_wps(
                    window.state, &window.app_id, &window.resource_name,
                    &window.resource_class, &window.title,
                );
                (wps, wps && window.state & 0x8 != 0)
            }
            None => (false, false),
        };
        let previous = self.wps_foreground.get();
        if previous != Some(foreground) {
            log::info!("[WPS] Plasma 前台状态: {:?} -> {}", previous, foreground);
        }
        self.wps_foreground.set(Some(foreground));
        self.wps_fullscreen.set(fullscreen);
    }

    fn workspace_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        if self.surfaces.is_empty() {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for surface in &self.surfaces {
            let info = self.output_state.info(&surface.output)?;
            let (x, y) = info.logical_position?;
            let (w, h) = info.logical_size?;
            if w <= 0 || h <= 0 {
                return None;
            }
            x0 = x0.min(x as f64);
            y0 = y0.min(y as f64);
            x1 = x1.max((x + w) as f64);
            y1 = y1.max((y + h) as f64);
        }
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    fn output_touch_map(&self, id: &str) -> Option<OutputTouchMap> {
        let output = self.desktop.outputs.get(id)?;
        if output.app.screen_w <= 0 || output.app.screen_h <= 0 {
            return None;
        }
        let surface = self.surfaces.iter().find(|surface| surface.id == id)?;
        let info = self.output_state.info(&surface.output);
        let (origin_x, origin_y) = info.as_ref().and_then(|info| info.logical_position).unwrap_or((0, 0));
        let rotation = info.as_ref().map_or(0, |info| touch_rotation(info.transform));
        Some(OutputTouchMap {
            width: output.app.screen_w as f64,
            height: output.app.screen_h as f64,
            origin_x: origin_x as f64,
            origin_y: origin_y as f64,
            rotation,
            workspace: self.workspace_bounds(),
        })
    }
    fn ensure_evdev_touch_sizes(&mut self) {
        if self.evdev_sizes_tried {
            return;
        }
        // Mapping raw coordinates requires one reference dimension. Use the
        // first configured output only to normalize raw values; each match
        // later applies the target output's own size, rotation and position.
        let Some((w, h)) = self.desktop.outputs.values().find_map(|output| {
            let (w, h) = output.rt.backend.screen_size();
            (w > 1 && h > 1).then_some((w, h))
        }) else {
            return;
        };
        self.evdev_sizes_tried = true;
        self.evdev_reference = (w as f64, h as f64);
        self.evdev_sizes = crate::touch_evdev::spawn(w, h);
    }

    fn poll_evdev_touch_sizes(&mut self) {
        self.ensure_evdev_touch_sizes();
        let Some(receiver) = self.evdev_sizes.as_ref() else { return };
        let (rw, rh) = self.evdev_reference;
        while let Ok(frame) = receiver.try_recv() {
            for contact in frame {
                match contact.phase {
                    crate::touch_evdev::Phase::Begin | crate::touch_evdev::Phase::Update => {
                        self.evdev_contacts.insert(contact.id, (
                            f64::from(contact.x) / rw,
                            f64::from(contact.y) / rh,
                            contact.major / rw,
                        ));
                    }
                    crate::touch_evdev::Phase::End => {
                        self.evdev_contacts.remove(&contact.id);
                    }
                }
            }
        }
    }

    fn touch_frame(&mut self, index: usize) {
        self.poll_evdev_touch_sizes();
        let actions = std::mem::take(&mut self.seats[index].actions);
        let had_actions = !actions.is_empty();
        // Look ahead within the protocol frame before drawing the first contact.
        // Both contacts of a palm can arrive in the same frame, in either order.
        let mut contacts: HashMap<String, std::collections::HashSet<i32>> = self.desktop.outputs.iter().map(|(id,o)|
            (id.clone(),o.ip.touch_over_ui.iter().filter_map(|(id,ui)|if !ui {Some(*id)} else {None}).collect())).collect();
        let mut counts: HashMap<String,usize> = contacts.iter().map(|(id,c)|(id.clone(),c.len())).collect();
        for action in &actions {
            let c = &action.contact;
            let Some(output) = self.desktop.outputs.get(&c.output) else { continue };
            let active = contacts.entry(c.output.clone()).or_default();
            match action.kind {
                TouchKind::Begin if !crate::over_ui(&output.app,c.x,c.y) => { active.insert(c.id); }
                TouchKind::End => { active.remove(&c.id); }
                _ => (),
            }
            let count = counts.entry(c.output.clone()).or_default(); *count = (*count).max(active.len());
        }
        for (id,count) in counts { if let Some(output) = self.desktop.outputs.get_mut(&id) { output.app.touch_frame_contacts = count; } }
        for action in actions {
            let c = action.contact;
            let diameter = self.seats[index].shapes.get(&c.id).copied()
                .or_else(|| self.output_touch_map(&c.output).and_then(|map| {
                    nearest_wayland_major(&self.evdev_contacts, c.x, c.y, map)
                }))
                .unwrap_or(0.0);
            self.desktop.touch(&c.output,c.id,c.x,c.y,action.kind,diameter);
        }
        for output in self.desktop.outputs.values_mut() { output.app.touch_frame_contacts = 0; }
        {
            let seat = &mut self.seats[index];
            seat.shapes.retain(|id,_|seat.contacts.values().any(|c|c.id == *id));
        }
        if had_actions {
            // Touch frames arrive independently of the Desktop timer. Present
            // their dirty regions now, otherwise dots and strokes wait for the
            // 16 ms tick (and pile up on slow 4K software paths).
            self.desktop.flush_frames();
            let _ = self.conn.flush();
        }
    }
}

fn send_keymap(kb: &ZwpVirtualKeyboardV1) -> bool {
    use std::io::Write;
    use std::os::fd::{AsFd, FromRawFd};
    let name = std::ffi::CString::new("sidera-keymap").unwrap();
    let fd = unsafe { libc::memfd_create(name.as_ptr(),libc::MFD_CLOEXEC) };
    if fd < 0 { return false; }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    if file.write_all(KEYMAP_XKB.as_bytes()).and_then(|_| file.write_all(&[0])).is_err() { return false; }
    kb.keymap(KeymapFormat::XkbV1,file.as_fd(),(KEYMAP_XKB.len()+1) as u32);
    true
}
impl CompositorHandler for WlState {
    fn scale_factor_changed(&mut self,_:&Connection,_:&QueueHandle<Self>,surface:&wl_surface::WlSurface,factor:i32) {
        if let Some(id) = self.surfaces.iter().find(|s| &s.surface == surface && s.fractional.is_none()).map(|s|s.id.clone()) {
            self.apply_scale(&id,factor.max(1) as f64);
        }
    }
    fn transform_changed(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:wl_output::Transform) {}
    fn frame(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:u32) {}
    fn surface_enter(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:&wl_output::WlOutput) {}
    fn surface_leave(&mut self,_:&Connection,_:&QueueHandle<Self>,_:&wl_surface::WlSurface,_:&wl_output::WlOutput) {}
}
impl OutputHandler for WlState {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self,_:&Connection,qh:&QueueHandle<Self>,output:wl_output::WlOutput) { self.create_output(output,qh); }
    fn update_output(&mut self,_:&Connection,qh:&QueueHandle<Self>,output:wl_output::WlOutput) {
        self.create_output(output,qh);
    }
    fn output_destroyed(&mut self,_:&Connection,_:&QueueHandle<Self>,output:wl_output::WlOutput) {
        if let Some(id) = self.surfaces.iter().find(|s|s.output == output).map(|s|s.id.clone()) { self.remove_output(&id); }
    }
}
impl LayerShellHandler for WlState {
    fn closed(&mut self,_:&Connection,_:&QueueHandle<Self>,layer:&LayerSurface) {
        if let Some(id) = self.surface_id(layer.wl_surface()) { self.remove_output(&id); }
    }
    fn configure(&mut self,_:&Connection,_:&QueueHandle<Self>,layer:&LayerSurface,configure:LayerSurfaceConfigure,_:u32) {
        let Some(id) = self.surface_id(layer.wl_surface()) else { return };
        let surface = self.surfaces.iter().find(|s|s.id == id).unwrap();
        let fallback = self.output_state.info(&surface.output).and_then(|i|i.logical_size).unwrap_or((1920,1080));
        let (w,h) = configure.new_size;
        let (w,h) = (if w == 0 { fallback.0 } else {w as i32}, if h == 0 {fallback.1} else {h as i32});
        let platform = self.desktop.outputs[&id].rt.backend.as_any().downcast_ref::<WlPlat>().unwrap();
        let scale = platform.scale.get();
        if !crate::app::valid_geometry(w,h,scale) { log::error!("忽略过大 Wayland 输出：{w}x{h}@{scale}"); return; }
        log::info!("[WAYLAND] output {id} configure={}x{} scale={:.3} output-logical={}x{} fallback={}x{}",
            configure.new_size.0, configure.new_size.1, scale, w, h, fallback.0, fallback.1);
        platform.on_configure(w,h);
        self.desktop.configure(&id,w,h,scale);
        self.ensure_evdev_touch_sizes();
    }
}
// Native Wayland text input follows the embedded US keymap (src/keymap.xkb).
// Non-US layouts are fully handled only by the GNOME extension's Unicode
// events; X11 uses the server keysym levels instead.
fn evdev_char(key: u32, upper: bool) -> Option<char> {
    let (lower, shifted) = match key {
        2 => ('1', '!'), 3 => ('2', '@'), 4 => ('3', '#'), 5 => ('4', '$'),
        6 => ('5', '%'), 7 => ('6', '^'), 8 => ('7', '&'), 9 => ('8', '*'),
        10 => ('9', '('), 11 => ('0', ')'), 12 => ('-', '_'), 13 => ('=', '+'),
        16 => ('q', 'Q'), 17 => ('w', 'W'), 18 => ('e', 'E'), 19 => ('r', 'R'),
        20 => ('t', 'T'), 21 => ('y', 'Y'), 22 => ('u', 'U'), 23 => ('i', 'I'),
        24 => ('o', 'O'), 25 => ('p', 'P'), 26 => ('[', '{'), 27 => (']', '}'),
        30 => ('a', 'A'), 31 => ('s', 'S'), 32 => ('d', 'D'), 33 => ('f', 'F'),
        34 => ('g', 'G'), 35 => ('h', 'H'), 36 => ('j', 'J'), 37 => ('k', 'K'),
        38 => ('l', 'L'), 39 => (';', ':'), 40 => ('\'', '"'), 41 => ('`', '~'),
        43 => ('\\', '|'), 44 => ('z', 'Z'), 45 => ('x', 'X'), 46 => ('c', 'C'),
        47 => ('v', 'V'), 48 => ('b', 'B'), 49 => ('n', 'N'), 50 => ('m', 'M'),
        51 => (',', '<'), 52 => ('.', '>'), 53 => ('/', '?'), 57 => (' ', ' '),
        71=>('7','7'),72=>('8','8'),73=>('9','9'),74=>('-','-'),75=>('4','4'),
        76=>('5','5'),77=>('6','6'),78=>('+','+'),79=>('1','1'),80=>('2','2'),
        81=>('3','3'),82=>('0','0'),83=>('.','.'),
        _ => return None,
    };
    Some(if upper { shifted } else { lower })
}

fn board_close_key(key: u32, modifiers: u32) -> bool {
    // wl_keyboard uses evdev keycodes and XKB modifier masks.
    const ALT: u32 = 1 << 3;
    const LOCKS: u32 = (1 << 1) | (1 << 4);
    key == u32::from(evdev::KeyCode::KEY_F4.0) && modifiers & !LOCKS == ALT
}

pub(crate) fn text_key(key: u32, modifiers: u32) -> Option<crate::value_input::Key> {
    use crate::value_input::Key;
    Some(match key {
        1 => Key::Escape,
        28 | 96 => Key::Enter,
        14 => Key::Backspace,
        111 => Key::Delete,
        105 => Key::Left,
        106 => Key::Right,
        102 => Key::Home,
        107 => Key::End,
        30 if modifiers & 4 != 0 => Key::SelectAll,
        47 if modifiers & 4 != 0 => Key::Paste,
        _ if modifiers & 4 == 0 => {
            let mut ch = evdev_char(key, modifiers & 1 != 0)?;
            if modifiers & 2 != 0 && ch.is_ascii_alphabetic() {
                ch = if ch.is_ascii_uppercase() { ch.to_ascii_lowercase() } else { ch.to_ascii_uppercase() };
            }
            Key::Character(ch)
        }
        _ => return None,
    })
}

impl wayland_client::Dispatch<wl_keyboard::WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        keyboard: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &wayland_client::QueueHandle<Self>,
    ) {
        let Some(index) = state.seats.iter().position(|seat| {
            seat.text_keyboard.as_ref().is_some_and(|item| item == keyboard)
        }) else { return };
        match event {
            wl_keyboard::Event::Enter { surface, .. } => {
                state.seats[index].keyboard_output = state.surface_id(&surface);
            }
            wl_keyboard::Event::Leave { .. } => {
                state.seats[index].keyboard_output = None;
                state.seats[index].mods = 0;
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, .. } => {
                state.seats[index].mods = mods_depressed | mods_latched | (mods_locked & 2);
            }
            wl_keyboard::Event::Key { key, state: wayland_client::WEnum::Value(KeyState::Pressed), .. } => {
                let Some(id) = state.seats[index].keyboard_output.clone() else { return };
                let mods = state.seats[index].mods;
                if board_close_key(key, mods) {
                    state.desktop.exit_whiteboard(&id);
                } else if let Some(command) = text_key(key, mods) {
                    state.desktop.value_key(&id, command);
                }
            }
            _ => {}
        }
    }
}

impl SeatHandler for WlState {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat_state }
    fn new_seat(&mut self,_:&Connection,_:&QueueHandle<Self>,seat:wl_seat::WlSeat) {
        if !self.seats.iter().any(|s|s.seat == seat) { self.seats.push(SeatDevices::new(seat)); }
    }
    fn new_capability(&mut self,_:&Connection,qh:&QueueHandle<Self>,seat:wl_seat::WlSeat,capability:Capability) {
        if !self.seats.iter().any(|s|s.seat == seat) { self.seats.push(SeatDevices::new(seat.clone())); }
        let index = self.seats.iter().position(|s|s.seat == seat).unwrap();
        let devices = &mut self.seats[index];
        if capability == Capability::Pointer && devices.pointer.is_none() {
            devices.pointer = self.seat_state.get_pointer_with_theme(qh,&seat,self.shm.wl_shm(),
                self.compositor.create_surface(qh),ThemeSpec::System).ok();
        }
        if capability == Capability::Touch && devices.touch.is_none() {
            // Own dispatch keeps shape/down/up together through wl_touch.frame.
            devices.touch = Some(seat.get_touch(qh,()));
        }
        if capability == Capability::Keyboard && devices.text_keyboard.is_none() {
            devices.text_keyboard = Some(seat.get_keyboard(qh, ()));
        }
        if devices.keyboard.is_none() {
            if let Some(manager) = self.vk_manager.as_ref() {
                let keyboard = manager.create_virtual_keyboard(&seat,qh,());
                if send_keymap(&keyboard) { devices.keyboard = Some(keyboard); } else { keyboard.destroy(); }
            }
        }
        self.select_seat(index,qh);
    }
    fn remove_capability(&mut self,_:&Connection,_:&QueueHandle<Self>,seat:wl_seat::WlSeat,capability:Capability) {
        let Some(index) = self.seats.iter().position(|s|s.seat == seat) else { return };
        if capability == Capability::Touch {
            self.cancel_seat(index);
            if let Some(touch) = self.seats[index].touch.take() { if touch.version() >= 3 { touch.release(); } }
        }
        if capability == Capability::Keyboard {
            self.seats[index].keyboard_output = None;
            self.seats[index].mods = 0;
            if let Some(keyboard) = self.seats[index].text_keyboard.take() {
                if keyboard.version() >= 3 { keyboard.release(); }
            }
        }
        if capability == Capability::Pointer {
            self.seats[index].pointer_focus = None;
            self.seats[index].pointer.take();
            for id in self.desktop.outputs.keys().cloned().collect::<Vec<_>>() { self.desktop.cancel(&id); }
        }
    }
    fn remove_seat(&mut self,_:&Connection,qh:&QueueHandle<Self>,seat:wl_seat::WlSeat) {
        let Some(index) = self.seats.iter().position(|s|s.seat == seat) else { return };
        self.cancel_seat(index);
        self.seats.remove(index);
        *self.vk.borrow_mut() = None;
        for output in self.desktop.outputs.values() {
            *output.rt.backend.as_any().downcast_ref::<WlPlat>().unwrap().pointer.borrow_mut() = None;
        }
        if !self.seats.is_empty() { self.select_seat(0,qh); }
    }
}
impl PointerHandler for WlState {
    fn pointer_frame(&mut self,conn:&Connection,qh:&QueueHandle<Self>,pointer:&wl_pointer::WlPointer,events:&[PointerEvent]) {
        let Some(index) = self.seats.iter().position(|s|s.pointer.as_ref().is_some_and(|p|p.pointer() == pointer)) else { return };
        self.select_seat(index,qh);
        for event in events {
            let Some(id) = self.surface_id(&event.surface) else { continue };
            let (x,y) = (event.position.0 as i32,event.position.1 as i32);
            match event.kind {
                PointerEventKind::Enter {serial} => {
                    self.seats[index].pointer_focus = Some(PointerFocus {
                        output: id.clone(), serial, position: (x, y), applied: None,
                    });
                    self.desktop.motion(&id,x,y);
                }
                PointerEventKind::Leave {..} => {
                    self.seats[index].pointer_focus = None;
                    self.desktop.leave(&id);
                }
                PointerEventKind::Motion {..} => {
                    if let Some(focus) = &mut self.seats[index].pointer_focus { focus.position = (x, y); }
                    self.desktop.motion(&id,x,y);
                }
                PointerEventKind::Axis {vertical,..} => {
                    let pages = if vertical.discrete != 0 { vertical.discrete as f64 }
                        else { vertical.absolute / crate::page_picker::ROW };
                    self.desktop.scroll(&id,x,y,pages);
                },
                PointerEventKind::Press {button,..} => if matches!(button,0x110|0x111) {
                    self.desktop.press(&id,x,y,if button == 0x110 {1} else {3});
                },
                PointerEventKind::Release {button,..} => if matches!(button,0x110|0x111) { self.desktop.release(&id,x,y,if button == 0x110 {1} else {3}); },
            }
        }
        // Present pointer drawing in the same dispatch turn instead of waiting
        // for the 16 ms housekeeping timer.
        self.desktop.flush_frames();
        self.update_cursors();
        let _ = conn.flush();
    }
}
impl wayland_client::Dispatch<wl_touch::WlTouch,()> for WlState {
    fn event(state:&mut Self,touch:&wl_touch::WlTouch,event:wl_touch::Event,_:&(),_:&Connection,qh:&QueueHandle<Self>) {
        let Some(index) = state.seats.iter().position(|s|s.touch.as_ref() == Some(touch)) else { return };
        let _ = qh;
        if state.seats[index].actions.len() >= 512 { state.cancel_seat(index); return; }
        match event {
            wl_touch::Event::Down {surface,id,x,y,..} => {
                let Some(output) = state.surface_id(&surface) else { return };
                if state.seats[index].contacts.len() >= 32 { state.cancel_seat(index); return; }
                state.next_touch = state.next_touch.wrapping_add(1);
                let contact = Contact {id:state.next_touch,output,x:x.round() as i32,y:y.round() as i32};
                state.seats[index].contacts.insert(id,contact.clone());
                state.seats[index].actions.push(TouchAction {contact,kind:TouchKind::Begin});
            }
            wl_touch::Event::Motion {id,x,y,..} => {
                let seat = &mut state.seats[index];
                if let Some(c) = seat.contacts.get_mut(&id) {
                    c.x=x.round() as i32; c.y=y.round() as i32;
                    seat.actions.push(TouchAction {contact:c.clone(),kind:TouchKind::Update});
                }
            }
            wl_touch::Event::Up {id,..} => {
                let seat = &mut state.seats[index];
                if let Some(contact) = seat.contacts.remove(&id) { seat.actions.push(TouchAction {contact,kind:TouchKind::End}); }
            }
            wl_touch::Event::Shape {id,major,minor} => {
                let seat = &mut state.seats[index];
                if let Some(c) = seat.contacts.get(&id) { seat.shapes.insert(c.id,major.max(minor).clamp(0.0,1024.0)); }
            }
            wl_touch::Event::Frame => state.touch_frame(index),
            wl_touch::Event::Cancel => state.cancel_seat(index),
            _ => (),
        }
    }
}
impl ShmHandler for WlState { fn shm_state(&mut self) -> &mut Shm { &mut self.shm } }
impl wayland_client::Dispatch<OrgKdePlasmaWindowManagement, ()> for WlState {
    fn event(state: &mut Self, manager: &OrgKdePlasmaWindowManagement,
             event: <OrgKdePlasmaWindowManagement as wayland_client::Proxy>::Event,
             _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let pwm::org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } = event {
            if state.plasma_windows.len() >= 128 { return; }
            let window = manager.get_window_by_uuid(uuid, qh, ());
            let key = window.id().protocol_id();
            state.plasma_windows.entry(key).or_insert_with(|| PlasmaWindow {
                _proxy: window, title: String::new(), app_id: String::new(),
                resource_name: String::new(), resource_class: String::new(), state: 0,
            });
            state.refresh_wps_state();
        }
    }
}
impl wayland_client::Dispatch<OrgKdePlasmaWindow, ()> for WlState {
    fn event(state: &mut Self, window: &OrgKdePlasmaWindow,
             event: <OrgKdePlasmaWindow as wayland_client::Proxy>::Event,
             _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use pwm::org_kde_plasma_window::Event;
        let key = window.id().protocol_id();
        match event {
            Event::TitleChanged { title } => {
                if let Some(item) = state.plasma_windows.get_mut(&key) { item.title = title; }
            }
            Event::AppIdChanged { app_id } => {
                if let Some(item) = state.plasma_windows.get_mut(&key) { item.app_id = app_id; }
            }
            Event::ResourceNameChanged { resource_name } => {
                if let Some(item) = state.plasma_windows.get_mut(&key) { item.resource_name = resource_name; }
            }
            Event::ResourceClassChanged { resource_class } => {
                if let Some(item) = state.plasma_windows.get_mut(&key) { item.resource_class = resource_class; }
            }
            Event::StateChanged { flags } => {
                if let Some(item) = state.plasma_windows.get_mut(&key) { item.state = flags; }
            }
            Event::Unmapped => { state.plasma_windows.remove(&key); }
            _ => {}
        }
        state.refresh_wps_state();
    }
}
delegate_compositor!(WlState);
delegate_output!(WlState);
delegate_shm!(WlState);
delegate_seat!(WlState);
delegate_pointer!(WlState);
delegate_layer!(WlState);
delegate_registry!(WlState);
impl ProvidesRegistryState for WlState {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    smithay_client_toolkit::registry_handlers![OutputState, SeatState];
}

pub fn run(prepared:PreparedWayland,fonts:Fonts,icon:Option<Pixmap>,icon_big:Option<Pixmap>,single:Option<UnixListener>)
    -> Result<(),Box<dyn std::error::Error>>
{
    let PreparedWayland {conn,globals,event_queue,compositor,layer_shell,shm} = prepared;
    let qh = event_queue.handle();
    let registry_state = RegistryState::new(&globals);
    let vk_manager = registry_state.bind_one::<ZwpVirtualKeyboardManagerV1,WlState,()>(&qh,1..=1,()).ok();
    // Output mapping was added in v2. Never guess global coordinates on v1.
    let vp_manager = registry_state.bind_one::<ZwlrVirtualPointerManagerV1,WlState,()>(&qh,2..=2,()).ok();
    let fs_manager = registry_state.bind_one::<WpFractionalScaleManagerV1,WlState,()>(&qh,1..=1,()).ok();
    let viewporter = registry_state.bind_one::<WpViewporter,WlState,()>(&qh,1..=1,()).ok();
    let plasma_manager = registry_state.bind_one::<OrgKdePlasmaWindowManagement,WlState,()>(&qh,17..=23,()).ok();
    // The wgpu OpenGL presentation path on Wayland can build a multi-second
    // swapchain backlog under Plasma. Keep CPU tiny-skia as the safe default on
    // this backend; SIDERA_WAYLAND_GPU=1 enables the throttled presenter for
    // driver testing.
    let requested_gpu = crate::gpu::requested();
    let gpu_enabled = requested_gpu && std::env::var_os("SIDERA_WAYLAND_GPU").is_some();
    if requested_gpu && !gpu_enabled {
        log::info!("[GPU] Wayland 默认使用 CPU 上屏（SIDERA_WAYLAND_GPU=1 可启用实验性 GPU 路径）");
    }
    let mut state = WlState {registry_state,seat_state:SeatState::new(&globals,&qh),output_state:OutputState::new(&globals,&qh),
        shm,conn:conn.clone(),compositor,layer_shell,vk_manager,vp_manager,fs_manager,viewporter,
        vk:Rc::new(RefCell::new(None)),uinput:Rc::new(RefCell::new(crate::uinput::KeyInjector::new())),
        surfaces:Vec::new(),seats:Vec::new(),next_touch:0,desktop:Desktop::new(fonts,icon,icon_big,single),
        evdev_sizes:None,evdev_contacts:HashMap::new(),evdev_reference:(1.0,1.0),evdev_sizes_tried:false,
        plasma_manager,plasma_windows:HashMap::new(),
        wps_foreground:Rc::new(Cell::new(None)),wps_fullscreen:Rc::new(Cell::new(false)),
        gpu_enabled,backend_pref:crate::gpu::preferred_backend()};
    let mut event_loop: EventLoop<WlState> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    WaylandSource::new(conn.clone(),event_queue).insert(handle.clone())?;
    handle.insert_source(Timer::from_duration(Duration::from_millis(16)),|_,_,state:&mut WlState| {
        let frame_started = std::time::Instant::now();
        state.poll_evdev_touch_sizes();
        state.desktop.tick();
        state.update_cursors();
        let _ = state.conn.flush();
        let fast = state.desktop.needs_fast_frames() || state.desktop.settings_animating();
        let interval = Duration::from_millis(if fast { 4 } else { 16 });
        TimeoutAction::ToDuration(interval.saturating_sub(frame_started.elapsed()))
    })?;
    event_loop.run(None,&mut state, |_|{})?;
    Ok(())
}
