// ============================================================
// Sidera - Wayland 后端（wlr-layer-shell，面向 niri/sway/hyprland 等独立合成器）
// 软件渲染 wl_shm；输入用 wl_pointer / wl_touch；点击穿透用 wl_surface 输入区域
// ============================================================
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use crate::instance::Instance as UnixListener;
use std::time::Duration;

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{
    CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemedPointer, ThemeSpec,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shm::raw::RawPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
};
use tiny_skia::Pixmap;
use wayland_client::globals::{registry_queue_init, BindError, GlobalList};
use wayland_client::protocol::{wl_buffer, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{self, WpFractionalScaleV1};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_client::protocol::wl_keyboard::{KeyState, KeymapFormat};
use wayland_client::{Connection, EventQueue, Proxy, QueueHandle};

use crate::backend::{Backend, IRect, Key};
use crate::gesture::TouchKind;
use crate::text::Fonts;

#[cfg(test)]
#[path = "wayland_tests.rs"]
mod tests;

// ---- 虚拟键盘协议绑定（从仓库 XML 生成）----
mod vk {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../protocols/virtual-keyboard-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("../protocols/virtual-keyboard-unstable-v1.xml");
}
use vk::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use vk::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

mod vp {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../protocols/wlr-virtual-pointer-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("../protocols/wlr-virtual-pointer-unstable-v1.xml");
}
use vp::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use vp::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;
wayland_client::delegate_noop!(WlState: ignore ZwlrVirtualPointerManagerV1);
wayland_client::delegate_noop!(WlState: ignore ZwlrVirtualPointerV1);

// KWin's window list lets the overlay know whether the active window is a
// WPS presentation, matching X11/GNOME foreground detection without X11.
mod pwm {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../protocols/plasma-window-management.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("../protocols/plasma-window-management.xml");
}
use pwm::org_kde_plasma_window_management::OrgKdePlasmaWindowManagement;
use pwm::org_kde_plasma_window::OrgKdePlasmaWindow;

/// 内嵌的 xkb keymap（构建期用 xkbcli 生成，避免运行时依赖 libxkbcommon）
const KEYMAP_XKB: &str = include_str!("keymap.xkb");

impl wayland_client::Dispatch<ZwpVirtualKeyboardManagerV1, ()> for WlState {
    fn event(
        _: &mut Self,
        _: &ZwpVirtualKeyboardManagerV1,
        _: <ZwpVirtualKeyboardManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl wayland_client::Dispatch<ZwpVirtualKeyboardV1, ()> for WlState {
    fn event(
        _: &mut Self,
        _: &ZwpVirtualKeyboardV1,
        _: <ZwpVirtualKeyboardV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl wayland_client::Dispatch<WpFractionalScaleManagerV1, ()> for WlState {
    fn event(
        _: &mut Self,
        _: &WpFractionalScaleManagerV1,
        _: <WpFractionalScaleManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl wayland_client::Dispatch<WpFractionalScaleV1, ()> for WlState {
    fn event(
        state: &mut Self,
        fractional: &WpFractionalScaleV1,
        event: <WpFractionalScaleV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let sf = (scale as f64) / 120.0;
            if let Some(id) = state.surfaces.iter().find(|s| s.fractional.as_ref() == Some(fractional)).map(|s| s.id.clone()) {
                state.apply_scale(&id, sf);
            }
        }
    }
}

impl wayland_client::Dispatch<WpViewporter, ()> for WlState {
    fn event(
        _: &mut Self,
        _: &WpViewporter,
        _: <WpViewporter as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl wayland_client::Dispatch<WpViewport, ()> for WlState {
    fn event(
        _: &mut Self,
        _: &WpViewport,
        _: <WpViewport as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

// ---------------- 平台对象（Backend 实现） ----------------
/// Each in-flight frame owns its storage, including across resize/scale changes.
/// A slot may only be written or replaced after wl_buffer.release.
struct ShmFrame {
    pool: RawPool,
    buffer: wl_buffer::WlBuffer,
    dims: (i32, i32),
    busy: bool,
}

impl Drop for ShmFrame {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

fn shm_layout(w: i32, h: i32) -> Option<(i32, usize)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let stride = w.checked_mul(4)?;
    // wl_shm_pool.size is signed 32-bit, even on 64-bit hosts.
    let len = stride.checked_mul(h)?;
    Some((stride, len as usize))
}

/// 把 back 的指定矩形转成 BGRA 写进 shm 池。只碰脏区，避免每帧整屏拷贝。
fn copy_rect(dst: &mut [u8], src: &[u8], width: i32, height: i32,
             rect: (i32, i32, i32, i32)) {
    let (x0, y0, x1, y1) = rect;
    let x0 = x0.clamp(0, width);
    let x1 = x1.clamp(x0, width);
    let y0 = y0.clamp(0, height);
    let y1 = y1.clamp(y0, height);
    if x1 <= x0 || y1 <= y0 { return; }
    let stride = width as usize;
    let row_bytes = stride.saturating_mul(4);
    if row_bytes == 0 || src.len() < row_bytes.saturating_mul(height as usize) { return; }
    // ARGB8888 on little-endian is B,G,R,A in memory. Swapping the two colour
    // bytes with one u32 operation is much friendlier to LLVM than building a
    // four-byte array per pixel.
    for y in y0..y1 {
        let row = y as usize * stride;
        let start = (row + x0 as usize) * 4;
        let end = (row + x1 as usize) * 4;
        let dst_row = &mut dst[start..end];
        let src_row = &src[start..end];
        for (d, s) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
            let v = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
            let v = (v & 0xFF00_FF00) | ((v & 0x0000_00FF) << 16) | ((v & 0x00FF_0000) >> 16);
            d.copy_from_slice(&v.to_le_bytes());
        }
    }
}

fn render_scale(requested: f64, viewport: bool, surface_version: u32) -> f64 {
    let scale = if requested.is_finite() { requested.clamp(1.0, 4.0) } else { 1.0 };
    if viewport {
        scale
    } else if surface_version >= 3 {
        scale.round()
    } else {
        1.0
    }
}

struct ShmFrames {
    shm: Shm,
    slots: [Option<ShmFrame>; 2],
    /// 每个槽"上次写入之后"累积的脏区（物理像素，x0,y0,x1,y1）。
    /// 空闲槽可能落后好几帧，只补这块就够，不必每帧整屏拷贝。
    pending: [Option<(i32, i32, i32, i32)>; 2],
}

impl ShmFrames {
    fn new(shm: &Shm) -> Self {
        Self { shm: Shm::from(shm.wl_shm().clone()), slots: [None, None], pending: [None, None] }
    }

    /// 记录一次上屏更新，两个槽都要补这块。
    fn mark(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for slot in self.pending.iter_mut() {
            *slot = Some(match *slot {
                None => (x, y, x + w, y + h),
                Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x + w), d.max(y + h)),
            });
        }
    }

    fn release(&mut self, buffer: &wl_buffer::WlBuffer) {
        for frame in self.slots.iter_mut().flatten() {
            if &frame.buffer == buffer {
                frame.busy = false;
            }
        }
    }

    fn write_frame(&mut self, back: &Pixmap, qh: &QueueHandle<WlState>)
        -> Result<Option<&wl_buffer::WlBuffer>, Box<dyn std::error::Error>>
    {
        let (w, h) = (back.width() as i32, back.height() as i32);
        let (stride, bytes) = shm_layout(w, h).ok_or("Wayland 画布尺寸过大")?;
        let Some(idx) = self.slots.iter().position(|b| b.as_ref().map_or(true, |b| !b.busy))
        else { return Ok(None) };
        if self.slots[idx].as_ref().map(|b| b.dims) != Some((w, h)) {
            let mut pool = RawPool::new(bytes, &self.shm)?;
            let buffer = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, (), qh);
            self.slots[idx] = Some(ShmFrame { pool, buffer, dims: (w, h), busy: false });
            // 新池的内容未知，必须整屏同步一次。
            self.pending[idx] = Some((0, 0, w, h));
        }
        // A free slot may be several frames old. Copy only the region that
        // changed since this slot was last written; the rest still matches.
        let rect = self.pending[idx].take();
        let frame = self.slots[idx].as_mut().unwrap();
        if let Some((x0, y0, x1, y1)) = rect {
            copy_rect(&mut frame.pool.mmap()[..], back.data(), w, h, (x0, y0, x1, y1));
        }
        frame.busy = true;
        Ok(Some(&frame.buffer))
    }
}

pub struct WlPlat {
    gpu: RefCell<Option<crate::gpu::Presenter>>,
    compositor: CompositorState,
    layer: LayerSurface,
    conn: Connection,
    qh: QueueHandle<WlState>,
    frames: RefCell<ShmFrames>,
    logical: Cell<(i32, i32)>,
    dims: Cell<(i32, i32)>, // 物理缓冲区尺寸
    scale: Cell<f64>,
    viewport: RefCell<Option<WpViewport>>,
    uinput: Rc<RefCell<Option<crate::uinput::KeyInjector>>>,
    back: RefCell<Pixmap>,
    vk: Rc<RefCell<Option<ZwpVirtualKeyboardV1>>>,
    pointer: RefCell<Option<ZwlrVirtualPointerV1>>,
    dirty: Cell<Option<(i32, i32, i32, i32)>>, // 脏区域包围盒（物理）x0,y0,x1,y1
    input_dirty: Cell<bool>,
    board_input: Cell<bool>,
    text_input: Cell<bool>,
    gpu_wanted: bool,
    backend_pref: crate::app::RenderBackend,
    gpu_tried: Cell<bool>,
    gpu_last_present: Cell<Option<std::time::Instant>>,
    board: RefCell<Option<crate::gpu::BoardUniforms>>,
    wps_foreground: Rc<Cell<Option<bool>>>,
    wps_fullscreen: Rc<Cell<bool>>,
}

impl WlPlat {
    fn update_keyboard_focus(&self) {
        self.layer.set_keyboard_interactivity(if self.board_input.get() || self.text_input.get() {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        });
        self.input_dirty.set(true);
    }

    /// 依据逻辑尺寸与 scale 重建物理缓冲区与 viewport 目标
    fn reconfigure(&self) {
        let (lw, lh) = self.logical.get();
        if lw <= 0 || lh <= 0 {
            return;
        }
        let sc = self.scale.get();
        let pw = ((lw as f64) * sc).round().max(1.0) as i32;
        let ph = ((lh as f64) * sc).round().max(1.0) as i32;
        if self.dims.get() == (pw, ph) {
            return;
        }
        if !crate::app::valid_geometry(lw, lh, sc) || shm_layout(pw, ph).is_none() {
            log::error!("[ERROR] Wayland 画布尺寸过大：{pw}×{ph}");
            return;
        }
        let Some(back) = Pixmap::new(pw as u32, ph as u32) else { return };
        *self.back.borrow_mut() = back;
        self.dims.set((pw, ph));
        self.apply_viewport();
        self.ensure_gpu(pw, ph);
        // Do not clear, resize or destroy in-flight storage here. The next flush
        // replaces a released slot and submits the fully repainted new canvas.
        self.dirty.set(Some((0, 0, pw, ph)));
    }

    /// The swapchain is allocated in physical pixels. Tell the compositor to
    /// map it onto the layer's logical size, otherwise fractional scaling makes
    /// the overlay 1.5x/2x too large while input stays in logical coordinates.
    fn apply_viewport(&self) {
        let (lw, lh) = self.logical.get();
        if lw <= 0 || lh <= 0 {
            return;
        }
        let surface = self.layer.wl_surface();
        if let Some(vp) = self.viewport.borrow().as_ref() {
            vp.set_destination(lw, lh);
            if surface.version() >= 3 {
                surface.set_buffer_scale(1);
            }
        } else if surface.version() >= 3 {
            surface.set_buffer_scale(self.scale.get().round() as i32);
        }
    }

    fn ensure_gpu(&self, width: i32, height: i32) {
        if !self.gpu_wanted || width <= 0 || height <= 0 { return; }
        if let Some(gpu) = self.gpu.borrow_mut().as_mut() {
            if !gpu.resize(width as u32, height as u32) {
                log::warn!("[GPU] Wayland presenter 尺寸重建失败，回退到 tiny-skia");
                self.gpu.borrow_mut().take();
            } else {
                self.apply_viewport();
            }
            return;
        }
        if self.gpu_tried.replace(true) { return; }
        let display = self.conn.display().id().as_ptr();
        let surface = self.layer.wl_surface().id().as_ptr();
        match crate::gpu::wayland_presenter(display.cast(), surface.cast(), width as u32, height as u32, self.backend_pref) {
            Ok(presenter) => {
                let (lw, lh) = self.logical.get();
                log::info!(
                    "[GPU] Wayland surface buffer={}x{} logical={}x{} scale={:.3} viewport={}",
                    width, height, lw, lh, self.scale.get(), self.viewport.borrow().is_some()
                );
                *self.gpu.borrow_mut() = Some(presenter);
                self.apply_viewport();
            }
            Err(reason) => {
                log::info!("[GPU] Wayland 回退到 tiny-skia：{reason}");
            }
        }
    }

    fn union_dirty(&self, x: i32, y: i32, w: i32, h: i32) {
        let (sw, sh) = self.dims.get();
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(sw);
        let y1 = (y + h).min(sh);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let r = match self.dirty.get() {
            None => (x0, y0, x1, y1),
            Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
        };
        self.dirty.set(Some(r));
    }
}

impl Backend for WlPlat {
    fn description(&self) -> &'static str { "原生 Wayland / layer-shell" }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn screen_size(&self) -> (i32, i32) {
        self.logical.get()
    }
    fn present(&self, pm: &Pixmap, x: i32, y: i32) {
        let (w, h) = self.dims.get();
        if w <= 0 || h <= 0 {
            return;
        }
        let sc = self.scale.get();
        let x = ((x as f64) * sc).round() as i32;
        let y = ((y as f64) * sc).round() as i32;
        if let Some(gpu) = self.gpu.borrow_mut().as_mut() {
            gpu.present(pm, x, y);
            return;
        }
        {
            let mut back = self.back.borrow_mut();
            if back.width() != w as u32 || back.height() != h as u32 {
                match Pixmap::new(w as u32, h as u32) {
                    Some(p) => *back = p,
                    None => return,
                }
            }
            let bw = back.width() as i32;
            let data = back.data_mut();
            let src = pm.data();
            let pw = pm.width() as i32;
            let ph = pm.height() as i32;
            // Clip once, then copy whole rows. The old per-pixel loop with two
            // bounds checks ran for every pixel of every presented region.
            let x0 = x.max(0);
            let y0 = y.max(0);
            let x1 = (x + pw).min(w);
            let y1 = (y + ph).min(h);
            if x1 > x0 && y1 > y0 {
                let len = (x1 - x0) as usize * 4;
                let src_x = (x0 - x) as usize;
                for dy in y0..y1 {
                    let sy = (dy - y) as usize;
                    let si = (sy * pw as usize + src_x) * 4;
                    let di = (dy as usize * bw as usize + x0 as usize) * 4;
                    data[di..di + len].copy_from_slice(&src[si..si + len]);
                }
            }
        }
        self.union_dirty(x, y, pm.width() as i32, pm.height() as i32);
        self.frames.borrow_mut().mark(x, y, pm.width() as i32, pm.height() as i32);
    }
    fn flush(&self) {
        if self.gpu_wanted && self.gpu.borrow().is_some() {
            let now = std::time::Instant::now();
            // The wgpu GL path on Wayland may enqueue swapchain frames faster
            // than the compositor consumes them (the input loop can run well
            // above 60 Hz). Cap presents to one per refresh; pending dirty
            // regions stay in the presenter and are shown on the next tick.
            let due = self.gpu_last_present.get().is_none_or(|last| {
                now.duration_since(last) >= std::time::Duration::from_millis(17)
            });
            if due {
                let mut presenter = self.gpu.borrow_mut().take().unwrap();
                presenter.set_board(self.board.borrow().clone());
                if presenter.flush() {
                    *self.gpu.borrow_mut() = Some(presenter);
                    self.gpu_last_present.set(Some(now));
                } else {
                    log::warn!("[GPU] Wayland surface 不可用，回退到 tiny-skia");
                    let (w, h) = self.dims.get();
                    self.dirty.set(Some((0, 0, w, h)));
                    self.frames.borrow_mut().mark(0, 0, w, h);
                }
            }
            if self.input_dirty.replace(false) {
                self.layer.commit();
            }
            self.dirty.set(None);
            return;
        }
        let Some((x0, y0, x1, y1)) = self.dirty.get() else {
            if self.input_dirty.replace(false) {
                self.layer.commit();
            }
            return;
        };
        let mut frames = self.frames.borrow_mut();
        let buffer = match frames.write_frame(&self.back.borrow(), &self.qh) {
            Ok(Some(buffer)) => buffer,
            Ok(None) => return, // Keep damage while waiting for release.
            Err(error) => {
                log::error!("[ERROR] 无法准备 Wayland 画面缓冲：{error}");
                return;
            }
        };
        let surface = self.layer.wl_surface();
        let (lw, lh) = self.logical.get();
        // Geometry and the matching new-size buffer must become visible in the
        // same commit, even if a resize arrived while both old frames were busy.
        if let Some(vp) = self.viewport.borrow().as_ref() {
            vp.set_destination(lw, lh);
            if surface.version() >= 3 {
                surface.set_buffer_scale(1);
            }
        } else if surface.version() >= 3 {
            surface.set_buffer_scale(self.scale.get() as i32);
        }
        if surface.version() >= 4 {
            surface.damage_buffer(x0, y0, x1 - x0, y1 - y0);
        } else {
            surface.damage(0, 0, lw, lh);
        }
        surface.attach(Some(buffer), 0, 0);
        self.layer.commit();
        self.dirty.set(None);
        self.input_dirty.set(false);
    }
    fn set_text_input(&self, on: bool) {
        if self.text_input.replace(on) != on { self.update_keyboard_focus(); }
    }
    fn set_whiteboard_input(&self, on: bool) {
        if self.board_input.replace(on) != on { self.update_keyboard_focus(); }
    }

    fn set_input_region(&self, rects: &[IRect], full: bool) {
        if full {
            self.layer.set_input_region(None);
        } else {
            match Region::new(&self.compositor) {
                Ok(region) => {
                    for r in rects {
                        region.add(r.x, r.y, r.w.max(1), r.h.max(1));
                    }
                    self.layer.set_input_region(Some(region.wl_region()));
                }
                Err(_) => {
                    self.layer.set_input_region(None);
                }
            }
        }
        // Commit with the matching frame at the end of this event batch. In
        // particular, avoid committing old-size content after a new configure.
        self.input_dirty.set(true);
    }
    fn fake_key(&self, key: Key) {
        let code = match key {
            Key::Up => 103u16,
            Key::Down => 108u16,
            Key::Escape => 1u16,
        };
        // Prefer the kernel uinput device: every compositor routes it exactly
        // like a real keyboard. niri's zwp_virtual_keyboard path has had
        // regressions where keys were silently dropped, so it is the fallback.
        if let Some(u) = self.uinput.borrow_mut().as_mut() {
            u.key(code);
            return;
        }
        if let Some(kb) = self.vk.borrow().clone() {
            let t = (crate::app::now_ms() & 0xffff_ffff) as u32;
            kb.key(t, code as u32, KeyState::Pressed);
            kb.key(t.wrapping_add(1), code as u32, KeyState::Released);
            let _ = self.conn.flush();
            return;
        }
        static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::warn!("[WARN] 无可用的按键注入（虚拟键盘/uinput 均不可用）");
        }
    }
    fn start_presentation(&self) -> bool {
        if let Some(u) = self.uinput.borrow_mut().as_mut() {
            u.start_presentation();
            return true;
        }
        if let Some(kb) = self.vk.borrow().clone() {
            let t = (crate::app::now_ms() & 0xffff_ffff) as u32;
            kb.key(t, 42, KeyState::Pressed);       // KEY_LEFTSHIFT
            kb.key(t + 1, 63, KeyState::Pressed);   // KEY_F5
            kb.key(t + 2, 63, KeyState::Released);
            kb.key(t + 3, 42, KeyState::Released);
            let _ = self.conn.flush();
            return true;
        }
        false
    }
    fn can_inject_keys_without_prompt(&self) -> bool {
        self.vk.borrow().is_some() || self.uinput.borrow().is_some()
    }
    fn screenshot(&self) -> Option<(Vec<u8>, u32, u32)> {
        None
    }
    fn is_presentation_fullscreen(&self) -> bool {
        self.wps_fullscreen.get()
    }
    fn presentation_foreground(&self) -> Option<bool> {
        self.wps_foreground.get()
    }
    fn has_compositor(&self) -> bool {
        true
    }
    fn set_board(&self, board: Option<crate::gpu::BoardUniforms>) {
        *self.board.borrow_mut() = board;
    }
    fn gpu_active(&self) -> bool {
        self.gpu.borrow().as_ref().is_some_and(|gpu| gpu.active())
    }
    fn available_backends(&self) -> u8 {
        crate::gpu::available_backends()
    }
    fn render_info(&self) -> String {
        match self.gpu.borrow().as_ref() {
            Some(gpu) => gpu.info().label(),
            None => "CPU（tiny-skia）".into(),
        }
    }
    fn on_configure(&self, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.logical.set((w, h));
        self.reconfigure();
    }
    fn set_scale(&self, s: f64) {
        self.scale.set(render_scale(s, self.viewport.borrow().is_some(),
                                    self.layer.wl_surface().version()));
        self.reconfigure();
    }
}

impl wayland_client::Dispatch<wl_buffer::WlBuffer, ()> for WlState {
    fn event(
        state: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for output in state.desktop.outputs.values() {
                let p = output.rt.backend.as_any().downcast_ref::<WlPlat>().unwrap();
                p.frames.borrow_mut().release(buffer);
            }
        }
    }
}

include!("wayland_session.rs");

/// Keep the negotiated connection for startup; fallback must happen before a surface exists.
pub struct PreparedWayland {
    conn: Connection,
    globals: GlobalList,
    event_queue: EventQueue<WlState>,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
}

#[derive(Debug)]
pub enum PrepareError {
    MissingLayerShell,
    Other(String),
}

impl std::fmt::Display for PrepareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingLayerShell => write!(f, "当前 Wayland 桌面缺少 Sidera 所需的覆盖层协议 zwlr_layer_shell_v1（layer-shell）。可使用 X11/XWayland 兼容模式，或支持该协议的桌面。"),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PrepareError {}

pub fn prepare() -> Result<PreparedWayland, PrepareError> {
    let conn = Connection::connect_to_env()
        .map_err(|e| PrepareError::Other(format!("无法连接 Wayland 桌面，请在图形会话中启动 Sidera：{e}")))?;
    let (globals, event_queue) = registry_queue_init::<WlState>(&conn)
        .map_err(|e| PrepareError::Other(format!("无法读取 Wayland 桌面提供的协议：{e}")))?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| PrepareError::Other(format!("Wayland 桌面缺少所需的 wl_compositor 支持：{e}")))?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|e| match e {
        BindError::NotPresent => PrepareError::MissingLayerShell,
        _ => PrepareError::Other(format!("无法绑定 Wayland 覆盖层协议 zwlr_layer_shell_v1：{e}")),
    })?;
    let shm = Shm::bind(&globals, &qh)
        .map_err(|e| PrepareError::Other(format!("Wayland 桌面缺少所需的 wl_shm 支持：{e}")))?;
    Ok(PreparedWayland { conn, globals, event_queue, compositor, layer_shell, shm })
}
