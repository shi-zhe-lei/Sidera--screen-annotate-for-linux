//! Sidera core: platform-neutral state, drawing, UI and event routing.
//!
//! Linux and Windows binaries share this crate. Platform modules that still
//! depend on X11/Wayland/Unix are compiled only on `cfg(unix)`.
// Copyright (C) 2026 Carl_Jin   GNU GPL v3

pub mod app;
pub mod classroom_timer;
pub mod settings_state;
pub mod settings_panel;
pub mod value_input;
pub mod backend;
pub mod bridge_http;
pub mod bridge_ws;
pub mod clear_history;
pub mod conic;
pub mod clipboard;
pub mod cursor;
pub mod diag_log;
pub mod gesture;
pub mod gpu;
pub mod launch;
pub mod page_cache;
pub mod page_picker;
pub mod paint;
pub mod persistence;
pub mod process_block;
pub mod selection;
pub mod splash_paint;
pub mod text;
pub mod toolbar;
pub mod ui;
pub mod ui_icons;
pub mod ui_theme;
pub mod wps;

#[cfg(unix)] pub mod desktop;
#[cfg(unix)] pub mod gnome;
#[cfg(unix)] pub mod instance;
#[cfg(unix)] pub mod keyboard_evdev;
#[cfg(unix)] pub mod portal;
#[cfg(unix)] mod settings_window;
#[cfg(unix)] mod settings_wayland;
#[cfg(unix)] pub mod startup;
#[cfg(unix)] pub mod system_theme;
#[cfg(unix)] pub mod touch_evdev;
#[cfg(unix)] pub mod tray;
#[cfg(unix)] pub mod uinput;
#[cfg(unix)] pub mod wayland;
#[cfg(unix)] pub mod x11;

#[cfg(test)] pub mod navigation_tests;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::app::{now_ms, App};
use crate::backend::{Backend, IRect, Key};
use crate::gesture::TouchKind;
use crate::text::Fonts;
use crate::ui::{Btn, PopupHit, R, SetHit};
use crate::wps::{WpsBridge, WpsEvent};

static INPUT_GROUP_STATE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

#[cfg(unix)]
fn current_user() -> String {
    if let Ok(u) = std::env::var("USER") {
        if !u.is_empty() {
            return u;
        }
    }
    let uid = unsafe { libc::getuid() };
    if let Ok(p) = std::fs::read_to_string("/etc/passwd") {
        for line in p.lines() {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() >= 3 && f[2].parse::<u32>() == Ok(uid) {
                return f[0].to_string();
            }
        }
    }
    String::from("$USER")
}

/// 后台用 pkexec 把当前用户加入 input 组（弹系统授权框输入密码）
#[cfg(unix)]
fn start_input_group_auth(app: &mut App) {
    use std::sync::atomic::Ordering;
    app.input_group_state = 1;
    INPUT_GROUP_STATE.store(1, Ordering::Relaxed);
    let user = current_user();
    std::thread::spawn(move || {
        let res = std::process::Command::new("pkexec")
            .args(["usermod", "-aG", "input", &user])
            .status();
        let state = match res {
            Ok(s) if s.success() => {
                log::info!("[INFO] 已将 {} 加入 input 组，注销重登后生效", user);
                2
            }
            Ok(s) => {
                log::warn!("[WARN] pkexec usermod 失败，退出码 {:?}", s.code());
                3
            }
            Err(e) => {
                log::warn!(
                    "[WARN] 无法运行 pkexec: {}（可手动执行: sudo usermod -aG input {}）",
                    e,
                    user
                );
                3
            }
        };
        INPUT_GROUP_STATE.store(state, Ordering::Relaxed);
    });
}
#[cfg(windows)]
fn start_input_group_auth(app: &mut App) {
    // Windows touch input does not use the Linux `input` group.
    app.input_group_state = 3;
}

pub use conic::Parameter as WbSlider;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WbHandle { Move, Rotate }

fn union_rect(a: Option<R>, b: Option<R>) -> Option<R> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            let x2 = (a.x + a.w).max(b.x + b.w);
            let y2 = (a.y + a.h).max(b.y + b.h);
            Some(R { x, y, w: x2 - x, h: y2 - y })
        }
    }
}

fn expand_rect(r: R, n: i32) -> R {
    R { x: r.x - n, y: r.y - n, w: r.w + n * 2, h: r.h + n * 2 }
}

fn marquee_points(start: (f32, f32), end: (f32, f32)) -> Vec<(f32, f32)> {
    vec![
        (start.0, start.1),
        (end.0, start.1),
        (end.0, end.1),
        (start.0, end.1),
    ]
}

fn lasso_rect(points: &[(f32, f32)]) -> Option<R> {
    let &(first_x, first_y) = points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first_x, first_y, first_x, first_y);
    for &(x, y) in &points[1..] {
        x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
    }
    Some(expand_rect(R {
        x: x0.floor() as i32, y: y0.floor() as i32,
        w: (x1.ceil() - x0.floor()) as i32, h: (y1.ceil() - y0.floor()) as i32,
    }, 4))
}

fn floating_rect(app: &App) -> Option<R> {
    let sel = app.floating.as_ref()?;
    let sc = app.scale.max(0.001);
    let x = (sel.x as f64 / sc).floor() as i32;
    let y = (sel.y as f64 / sc).floor() as i32;
    let w = (sel.pixmap.width() as f64 / sc).ceil() as i32;
    let h = (sel.pixmap.height() as f64 / sc).ceil() as i32;
    Some(expand_rect(R { x, y, w, h }, 6))
}

pub struct Ip {
    pub dragging: bool,
    pub drag_start_y: i32,
    pub drag_mouse_y0: i32,
    pub moved: bool,
    pub collapse_press: bool,
    // 触摸：正在按下的触点 id，以及每个触点是否起始于 UI（点按钮而非画线）
    pub touch_ids: HashSet<i32>,
    pub touch_over_ui: HashMap<i32, bool>,
    // 正在拖动的设置滑条
    pub slider: Option<ui::SliderId>,
    pub wb_slider: Option<WbSlider>,
    // Keep the original geometry until the initiating pointer is released.
    wb_before: Option<(i32, u8, app::CoordGuide)>,
    /// Last full redraw caused by a whiteboard slider drag (60 fps cap).
    pub wb_redraw_at: i64,
    pub wb_handle: Option<WbHandle>,
    pub wb_last: (i32, i32),
    pub wb_lasso: bool,
    pub wb_sel_start: Option<(f32, f32)>,
    /// Displayed selection/floating dirty bounds, for partial redraws.
    pub wb_lasso_rect: Option<R>,
    pub wb_sel_rect: Option<R>,
    // Physical offset from the pointer to the selection's top-left corner.
    pub wb_sel_drag: Option<(i32, i32)>,
    pub wb_start_angle: f32,
    pub wb_start_rotation: f32,
    pub picker_drag: Option<settings_state::PickerHit>,
    // Start y, initial row/page, and whether motion cancelled the pending tap.
    pub panel_scroll: Option<(i32, usize, bool)>,
    // 每个触点的接触尺寸（直径，逻辑像素）：X11 由 raw touch 填，Wayland 由 wl_touch.shape 填
    pub touch_shape: HashMap<i32, f64>,
    // 画笔中断：当前笔画是否刚经过 UI 区域（用于从侧栏出来时断开续画）
    pub stroke_skipped: bool,
    // 最近一次触摸事件时间（用于兜底清理漏掉的 TouchEnd）
    pub last_touch_ms: i64,
    // evdev 触摸是否启用；是否完全忽略 X 合成鼠标；最近触摸位置；被忽略(穿透)的触点
    pub evdev_touch: bool,
    pub ignore_core_pointer: bool,
    pub last_touch_pos: (i32, i32),
    pub ignored_touch: HashSet<i32>,
    pub pending_ui: Option<ui::Control>,
    // A swipe can scroll a single-column rail that is taller than its display.
    sidebar_swipe_start: Option<(i32, i32)>,
    pub ui_touch: Option<i32>,
    pub rejected_touch: HashSet<i32>,
}

impl Default for Ip {
    fn default() -> Self {
        Ip {
            dragging: false,
            drag_start_y: 0,
            drag_mouse_y0: 0,
            moved: false,
            collapse_press: false,
            touch_ids: HashSet::new(),
            touch_over_ui: HashMap::new(),
            slider: None,
            wb_slider: None,
            wb_before: None,
            wb_redraw_at: 0,
            wb_handle: None,
            wb_last: (0, 0),
            wb_lasso: false,
            wb_sel_start: None,
            wb_lasso_rect: None,
            wb_sel_rect: None,
            wb_sel_drag: None,
            wb_start_angle: 0.0,
            wb_start_rotation: 0.0,
            picker_drag: None,
            panel_scroll: None,
            touch_shape: HashMap::new(),
            stroke_skipped: false,
            last_touch_ms: 0,
            evdev_touch: false,
            ignore_core_pointer: false,
            last_touch_pos: (0, 0),
            ignored_touch: HashSet::new(),
            pending_ui: None,
            sidebar_swipe_start: None,
            ui_touch: None,
            rejected_touch: HashSet::new(),
        }
    }
}

pub struct Rt {
    pub backend: Box<dyn Backend>,
    pub fonts: Fonts,
    pub icon: Option<Pixmap>,
    pub icon_big: Option<Pixmap>,
    // 重绘合并：事件处理期间只累积脏区，一帧结束时统一渲染一次，避免事件积压
    pub batching: std::cell::Cell<bool>,
    pub dirty: std::cell::RefCell<Vec<R>>,
}

impl Rt {
    /// 真正渲染并上屏一个区域
    fn render(&self, app: &App, r: R) {
        let x = r.x.max(0);
        let y = r.y.max(0);
        let x2 = (r.x + r.w).min(app.screen_w);
        let y2 = (r.y + r.h).min(app.screen_h);
        if x2 <= x || y2 <= y {
            return;
        }
        let icon = if app.launch.active() { self.icon_big.as_ref() } else { self.icon.as_ref() };
        let gpu_board = app.whiteboard && self.backend.gpu_active();
        app.gpu_board.set(gpu_board);
        app.render_backends.set(self.backend.available_backends());
        self.backend.set_board(if gpu_board {
            crate::gpu::BoardUniforms::from_app(app)
        } else {
            None
        });
        if self.backend.gpu_active() {
            // Conservative compositor path: tiny-skia produces one region
            // containing ink + UI (+ board annotations), then it is uploaded
            // once. The split ink/UI textures are kept for later testing but
            // must not take over until their partial uploads are proven on
            // every X11/Wayland driver we support.
            if let Some(pm) = ui::render_region(app, &self.fonts, icon, x, y, x2 - x, y2 - y) {
                self.backend.present(&pm, x, y);
            }
        } else if let Some(pm) = ui::render_region(app, &self.fonts, icon, x, y, x2 - x, y2 - y) {
            self.backend.present(&pm, x, y);
        }
    }
    /// 请求重绘一个区域：批处理模式下只登记脏区，否则立即渲染
    pub fn redraw(&self, app: &App, r: R) {
        #[cfg(unix)]
        if let Some(window) = &app.settings_ui.window {
            let full = r.x == 0 && r.y == 0 && r.w >= app.screen_w && r.h >= app.screen_h;
            if !full {
                // Partial settings repaints also refresh the sidebar preview
                // strips drawn on the overlay.
                self.redraw_settings_window(app, window, true);
            } else {
                // The overlay is blank behind a native settings window, so a
                // full redraw only needs it for the Appearance preview.
                if app.previewing_sidebars() {
                    self.redraw_overlay(app, r);
                }
                self.redraw_settings_window(app, window, false);
            }
            return;
        }
        #[cfg(windows)]
        if app.settings_ui.window_size().is_some() {
            let full = r.x == 0 && r.y == 0 && r.w >= app.screen_w && r.h >= app.screen_h;
            if full && app.previewing_sidebars() {
                self.redraw_overlay(app, r);
            }
            app.settings_ui.native_dirty.set(true);
            return;
        }
        self.redraw_overlay(app, r);
    }
    #[cfg(unix)]
    fn redraw_settings_window(&self, app: &App, window: &settings_window::Window, sidebar_preview_dirty: bool) {
        window.invalidate();
        if sidebar_preview_dirty {
            for right in [false, true] {
                self.redraw_overlay(app, ui::sidebar_preview_strip(app, right));
            }
        }
        if !self.batching.get() {
            window.paint(self, app);
        }
    }
    fn redraw_preferences(&self, app: &App, sidebar_preview_dirty: bool) {
        #[cfg(unix)]
        if let Some(window) = &app.settings_ui.window {
            self.redraw_settings_window(app, window, sidebar_preview_dirty);
            return;
        }
        #[cfg(windows)]
        if app.settings_ui.window_size().is_some() {
            app.settings_ui.native_dirty.set(true);
            return;
        }
        let _ = sidebar_preview_dirty;
        self.redraw_full(app);
    }
    fn redraw_control(&self, app: &App, control: ui::Control) {
        if let Some(r) = ui::control_rect(app, control) {
            let bounds = match control {
                ui::Control::Sidebar(..) | ui::Control::Popup(_) | ui::Control::PageCount(_) | ui::Control::Whiteboard(_)
                | ui::Control::PagePicker(ui::PagePickerHit::Cancel | ui::PagePickerHit::Jump | ui::PagePickerHit::Thumb)
                    => r.with_paint_margin(),
                _ => r,
            };
            self.redraw(app, bounds);
        }
    }
    fn redraw_press(&self, app: &App, control: ui::Control) {
        if let Some((_, right)) = control.tool_segment() {
            self.redraw(app, ui::tool_track_rect(app, right).with_paint_margin());
        } else {
            self.redraw_control(app, control);
        }
    }
    fn redraw_overlay(&self, app: &App, r: R) {
        if self.batching.get() {
            let x = r.x.max(0);
            let y = r.y.max(0);
            let x2 = (r.x + r.w).min(app.screen_w);
            let y2 = (r.y + r.h).min(app.screen_h);
            if x2 > x && y2 > y {
                self.dirty.borrow_mut().push(R {
                    x,
                    y,
                    w: x2 - x,
                    h: y2 - y,
                });
            }
        } else {
            self.render(app, r);
        }
    }
    /// Clear the overlay presentation surface (used when a native settings
    /// window takes over; sidebar previews are kept when the Appearance tab is
    /// visible).
    pub fn clear_overlay(&self, app: &App) {
        if self.backend.gpu_active() {
            if let Some(pm) = ui::render_region(app, &self.fonts, self.icon.as_ref(),
                0, 0, app.screen_w, app.screen_h) {
                self.backend.present(&pm, 0, 0);
            }
            return;
        }
        if let Some(pm) = ui::render_region(app, &self.fonts, self.icon.as_ref(),
            0, 0, app.screen_w, app.screen_h) {
            self.backend.present(&pm, 0, 0);
        }
    }
    pub fn redraw_full(&self, app: &App) {
        self.redraw(
            app,
            R {
                x: 0,
                y: 0,
                w: app.screen_w,
                h: app.screen_h,
            },
        );
    }
    /// 开启批处理（清空上一帧残留）
    pub fn begin_batch(&self) {
        self.dirty.borrow_mut().clear();
        self.batching.set(true);
    }
    /// Dirty rects queued since `begin_batch` (diagnostics only).
    pub fn dirty_len(&self) -> usize { self.dirty.borrow().len() }

    /// 合并相交脏区；左右工具栏分别刷新，避免动画重绘整屏宽度。
    pub fn flush_dirty(&self, app: &App) {
        // Hotkeys, touch and popup changes can change the cursor under a stationary mouse.
        self.backend.set_tool_cursor(cursor::ToolCursor::at(app, app.mouse_position));
        #[cfg(unix)]
        if let Some(window) = &app.settings_ui.window {
            window.paint(self, app);
        }
        let rects: Vec<R> = std::mem::take(&mut *self.dirty.borrow_mut());
        for r in merge_redraw_regions(rects) { self.render(app, r); }
    }
    /// 结束批处理并渲染
    pub fn end_batch(&self, app: &App) {
        self.batching.set(false);
        self.flush_dirty(app);
    }
    pub fn screen_size(&self) -> (i32, i32) {
        self.backend.screen_size()
    }
    pub fn fake_key(&self, key: Key) {
        self.backend.fake_key(key);
    }
    pub fn has_compositor(&self) -> bool {
        self.backend.has_compositor()
    }
    pub fn shape_available(&self) -> bool {
        self.backend.shape_available()
    }
    pub fn is_fullscreen(&self) -> bool {
        self.backend.is_presentation_fullscreen()
    }
    pub fn wps_foreground(&self) -> Option<bool> {
        self.backend.presentation_foreground()
    }
    pub fn set_input_region(&self, rects: &[IRect], full: bool) {
        self.backend.set_input_region(rects, full);
    }

    fn set_text_input(&self, app: &App, active: bool) {
        // Managed windows already receive keys through normal desktop focus.
        if app.settings_ui.window_size().is_none() {
            self.backend.set_text_input(active);
        }
    }
}

fn merge_redraw_regions(rects: Vec<R>) -> Vec<R> {
    let mut regions: Vec<R> = Vec::new();
    for mut r in rects {
        let mut i = 0;
        while i < regions.len() {
            let other = regions[i];
            if r.x <= other.x + other.w && other.x <= r.x + r.w
                && r.y <= other.y + other.h && other.y <= r.y + r.h {
                r = gesture::union(Some(r), regions.swap_remove(i));
                i = 0;
            } else { i += 1; }
        }
        regions.push(r);
        // Bound fragmented drawing damage without penalizing the two sidebars.
        if regions.len() > 32 {
            let all = regions.drain(..).reduce(|a, b| gesture::union(Some(a), b)).unwrap();
            regions.push(all);
        }
    }
    regions
}

fn rect_of(app: &App, r: R, pad: i32) -> Option<IRect> {
    // Clip both ends instead of moving an offscreen rectangle onto the desktop.
    if r.w <= 0 || r.h <= 0 { return None; }
    let x = (r.x - pad).clamp(0, app.screen_w);
    let y = (r.y - pad).clamp(0, app.screen_h);
    let right = (r.x + r.w + pad).clamp(0, app.screen_w);
    let bottom = (r.y + r.h + pad).clamp(0, app.screen_h);
    (right > x && bottom > y).then(|| IRect::new(x, y, right - x, bottom - y))
}

fn whiteboard_input(app: &App) -> bool {
    app.whiteboard && !app.avoid_active && !app.launch.active() && app.settings_ui.window_size().is_none()
}

pub fn apply_input_shape(rt: &Rt, app: &App) {
    rt.backend.set_whiteboard_input(whiteboard_input(app));
    if app.settings_ui.window_size().is_some() {
        rt.set_input_region(&[], false);
        return;
    }
    if app.avoid_active {
        rt.set_input_region(&[], false);
        return;
    }
    if app.launch.active() {
        let mut rects = Vec::new();
        if app.launch.panel_alpha() > 0.0 { rects.extend(rect_of(app, ui::launch_rect(app), 0)); }
        if app.launch.reveal() > 0.0 {
            // Reserve the two short-lived reveal strips, without remapping an
            // XWayland input window on every animation frame. Actions wait.
            for right in [false, true] { rects.extend(rect_of(app, ui::sidebar_rect(app, right), 4)); }
        }
        rt.set_input_region(&rects, false);
        return;
    }
    if app.settings_ui.modal() || app.confirm_quit || app.show_diag || app.show_input_group_prompt {
        rt.set_input_region(&[], true);
        return;
    }
    if app.process_block_open {
        rt.set_input_region(&[], true);
        return;
    }
    if app.settings_open {
        let rects: Vec<_> = rect_of(app, ui::settings_rect(app), 0).into_iter().collect();
        rt.set_input_region(&rects, false);
        return;
    }
    if app.whiteboard {
        rt.set_input_region(&[], true);
        return;
    }
    if dismiss_capture(app) {
        rt.set_input_region(&[], true);
        return;
    }
    if app.mode == 0 {
        let mut rects = Vec::new();
        for right in [false, true] {
            rects.extend(rect_of(app, ui::sidebar_input_rect(app, right), 4));
            if let Some(timer_panel) = ui::timer_panel_region(app, right) {
                rects.extend(rect_of(app, timer_panel, 0));
            }
        }
        if app.pen_popup_visible {
            rects.extend(rect_of(app, ui::pen_popup_rect(app), 4));
        }
        if app.eraser_popup_visible {
            rects.extend(rect_of(app, ui::eraser_popup_rect(app), 4));
        }
        if app.page_picker.is_some() { rects.extend(rect_of(app, ui::page_picker_rect(app), 4)); }
        rt.set_input_region(&rects, false);
    } else {
        rt.set_input_region(&[], true);
    }
}

pub fn close_all_popups(rt: &Rt, app: &mut App) {
    // Capture the old bounds before hiding the panels. A stroke only redraws
    // its own small area; forgetting these bounds leaves a torn popup behind.
    let timer_panels = [ui::timer_panel_region(app, false), ui::timer_panel_region(app, true)];
    let timer_was_open = app.classroom_timer.open;
    let regions = [
        app.pen_popup_visible.then(|| ui::pen_popup_rect(app).with_paint_margin()),
        app.eraser_popup_visible.then(|| ui::eraser_popup_rect(app).with_paint_margin()),
        app.page_picker.as_ref().map(|_| ui::page_picker_rect(app)),
    ];
    app.pen_popup_visible = false;
    app.eraser_popup_visible = false;
    app.classroom_timer.open = false;
    if app.page_picker.take().is_some() {
        if app.settings_ui.editor.as_ref().is_some_and(|e|e.target==value_input::Target::Page) {
            app.settings_ui.editor=None;
            rt.backend.set_text_input(app.process_input_active);
        }
        for right in [false, true] { rt.redraw(app, ui::sidebar_page_rect(app, right)); }
    }
    app.open_anim = 0;
    let timer_changed = timer_was_open || timer_panels.iter().any(Option::is_some);
    if timer_changed {
        for right in [false, true] {
            if app.classroom_timer_enabled {
                rt.redraw_control(app, ui::Control::Sidebar(Btn::ClassroomTimer, right));
            }
            if let Some(r) = timer_panels[usize::from(right)] {
                rt.redraw(app, r.with_paint_margin());
            }
        }
    }
    if regions.iter().any(Option::is_some) || timer_changed {
        apply_input_shape(rt, app);
        for r in regions.into_iter().flatten() { rt.redraw(app, r); }
    }
}

fn over_timer(app: &App, x: i32, y: i32) -> bool {
    [false, true].into_iter()
        .filter_map(|right| ui::timer_panel_region(app, right))
        .any(|r| r.contains(x, y))
}

fn apply_timer_action(rt: &Rt, app: &mut App, action: classroom_timer::Action) {
    if !app.classroom_timer_enabled { return; }
    let old_panels = [ui::timer_panel_region(app, false), ui::timer_panel_region(app, true)];
    let old_display = ui::timer_display_region(app);
    let was_open = app.classroom_timer.open;
    classroom_timer::play_sound(app.classroom_timer.apply(action, Instant::now()));
    let new_panels = [ui::timer_panel_region(app, false), ui::timer_panel_region(app, true)];
    if old_panels != new_panels { apply_input_shape(rt, app); }
    if was_open != app.classroom_timer.open {
        for right in [false, true] {
            rt.redraw_control(app, ui::Control::Sidebar(Btn::ClassroomTimer, right));
        }
    }
    for (old, new) in old_panels.into_iter().zip(new_panels) {
        if let Some(r) = union_rect(old, new) { rt.redraw(app, r.with_paint_margin()); }
    }
    if let Some(r) = union_rect(old_display, ui::timer_display_region(app)) {
        rt.redraw(app, r.with_paint_margin());
    }
}

fn toggle_timer_panel(rt: &Rt, app: &mut App, right: bool) {
    if !app.classroom_timer_enabled { return; }
    let open = !(app.classroom_timer.open && app.timer_panel_right == right);
    close_all_popups(rt, app);
    if open {
        app.classroom_timer.open = true;
        app.timer_panel_right = right;
    }
    for side in [false, true] {
        rt.redraw_control(app, ui::Control::Sidebar(Btn::ClassroomTimer, side));
        if let Some(r) = ui::timer_panel_region(app, side) {
            rt.redraw(app, r.with_paint_margin());
        }
    }
    apply_input_shape(rt, app);
}

fn over_sidebar(app: &App, x: i32, y: i32) -> bool {
    [false, true].into_iter().any(|right| ui::sidebar_input_rect(app, right).contains(x, y)
        && !ui::sidebar_hidden_by_stroke(app, right))
}

/// 悬停和起笔时，只有可见的侧栏接收操作。
pub fn over_ui(app: &App, x: i32, y: i32) -> bool {
    over_sidebar(app, x, y) || over_fixed_ui(app, x, y)
}

/// 从画布开始的批注可以穿过侧栏，弹窗和白板底栏仍会阻断笔画。
fn over_fixed_ui(app: &App, x: i32, y: i32) -> bool {
    if app.show_input_group_prompt { return true; }
    if app.settings_ui.modal() || app.process_block_open { return true; }
    if app.confirm_quit || app.show_diag { return true; }
    if over_timer(app, x, y) { return true; }
    if app.page_picker.is_some() && ui::page_picker_rect(app).contains(x, y) { return true; }
    if app.pen_popup_visible && ui::pen_popup_rect(app).contains(x, y) {
        return true;
    }
    if app.eraser_popup_visible && ui::eraser_popup_rect(app).contains(x, y) {
        return true;
    }
    if app.settings_open && ui::settings_rect(app).contains(x, y) {
        return true;
    }
    if app.process_block_open && ui::process_block_rect(app).contains(x, y) {
        return true;
    }
    if app.whiteboard && ui::whiteboard_ui_contains(app, x, y) {
        return true;
    }
    false
}

/// The stroke's own dirty rectangle usually covers only a few pixels of
/// the rail. Repaint the whole affected side once per visibility change.
fn update_stroke_contacts(rt: &Rt, app: &mut App, update: impl FnOnce(&mut App)) {
    let before = [false, true].map(|right| ui::sidebar_hidden_by_stroke(app, right));
    update(app);
    for (right, hidden) in [false, true].into_iter().zip(before) {
        if hidden != ui::sidebar_hidden_by_stroke(app, right) {
            let r = ui::sidebar_input_rect(app, right);
            rt.redraw_overlay(app, if app.toolbar_ripple.active() {
                ui::Ripple::bounds(r)
            } else { r.with_paint_margin() });
        }
    }
}

/// 光标模式下有弹窗/菜单打开时，需要整屏接收一次点击来关闭它。
pub fn dismiss_capture(app: &App) -> bool {
    app.mode == 0
        && (app.pen_popup_visible
            || app.eraser_popup_visible
            || app.page_picker.is_some()
            || (app.classroom_timer_enabled && app.classroom_timer.open))
}

/// 该逻辑坐标是否属于覆盖层“可交互”区域（与 apply_input_shape 一致）。
/// evdev 是全局读取，需要用它模拟输入区域，实现光标模式下的点击穿透。
pub fn point_input_ok(app: &App, x: i32, y: i32) -> bool {
    if app.settings_ui.window_size().is_some() {
        return false;
    }
    if app.settings_ui.modal() || app.confirm_quit || app.show_diag || app.show_input_group_prompt || app.whiteboard {
        return true;
    }
    if app.process_block_open {
        return true;
    }
    if app.settings_open {
        return ui::settings_rect(app).contains(x, y);
    }
    if app.mode != 0 {
        return true;
    }
    dismiss_capture(app) || over_ui(app, x, y)
}

pub fn switch_to_cursor(rt: &Rt, app: &mut App) {
    if app.launch.active() || !app.cursor_available() { return; }
    close_all_popups(rt, app);
    if app.floating.is_some() { crate::selection::commit(app); }
    app.set_tool_mode(0);
    if app.is_drawing {
        paint::commit_stroke(app);
    }
    app.is_drawing = false;
    app.reset_palm_gesture();
    app.select_mode = false;
    app.lasso.clear();
    if app.whiteboard {
        if let Some(coord) = app.coord.as_mut() {
            coord.editing = true;
            app.coord_page = app.current_slide;
            app.coord_pages.insert(app.current_slide, *coord);
        }
    }
    if app.can_restore_cleared() {
        app.drawing_tools.set_layout_at(toolbar::DrawerLayout::RestoreOnly, Instant::now());
        app.drawing_tools.settle();
    } else { app.request_drawing_tools_collapse(); }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
    log::info!("[INFO] 光标模式");
}

pub fn switch_to_draw(rt: &Rt, app: &mut App, mode: i32) {
    if app.launch.active() { return; }
    close_all_popups(rt, app);
    if app.floating.is_some() { crate::selection::commit(app); }
    if app.whiteboard {
        if let Some(coord) = app.coord.as_mut() { coord.editing = false; }
        app.select_mode = false;
        app.lasso.clear();
        app.conic_menu = None;
    }
    app.set_tool_mode(mode);
    if app.collapsed {
        expand_sidebars(rt, app);
    }
    if app.is_drawing {
        paint::commit_stroke(app);
    }
    app.is_drawing = false;
    app.reset_palm_gesture();
    apply_input_shape(rt, app);
    rt.redraw_full(app);
    log::info!(
        "[INFO] 绘画模式: {}",
        if mode == 1 { "画笔" } else { "橡皮擦" }
    );
}

pub fn collapse_sidebars(rt: &Rt, app: &mut App) {
    if app.whiteboard || app.collapsed {
        return;
    }
    close_all_popups(rt, app);
    app.drawing_tools.set_expanded(false);
    app.set_sidebar_collapsed(true);
    if app.mode != 0 {
        switch_to_cursor(rt, app);
    }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
    log::info!("[INFO] 侧边栏已收缩");
}

pub fn expand_sidebars(rt: &Rt, app: &mut App) {
    if app.avoid_active || !app.collapsed {
        return;
    }
    app.set_sidebar_collapsed(false);
    // 收缩侧栏会强制收起画笔组；重新展开时必须按实际笔迹恢复它，
    // 否则画布有笔迹时工具组仍停留在收起状态。
    if !app.whiteboard {
        app.drawing_tools.request_page_update();
        resolve_drawing_tools_auto_update(rt, app);
    }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
    log::info!("[INFO] 侧边栏已展开");
}

fn tick_sidebar_countdown(rt: &Rt, app: &mut App, now: Instant) {
    let Some(remaining) = app.sidebar_countdown_at(now) else { return };
    let changed = std::mem::replace(&mut app.sidebar_countdown, remaining) != remaining;
    if app.avoid_active { return; }
    if remaining == 0 {
        expand_sidebars(rt, app);
    } else if changed && !ui::sidebar_animating(app) && !app.launch.active()
        && !app.previewing_sidebars() && app.settings_ui.window_size().is_none() {
        for right in [false, true] { rt.redraw_overlay(app, ui::sidebar_tab_face(app, right).with_paint_margin()); }
    }
}

pub fn toggle_collapse(rt: &Rt, app: &mut App) {
    if app.avoid_active || app.whiteboard { return; }
    if app.collapsed {
        expand_sidebars(rt, app);
    } else {
        collapse_sidebars(rt, app);
    }
}

#[derive(Debug, PartialEq)]
enum NavigationRoute { Wps, DirectKeys, Unavailable }

fn navigation_route(linked_show: bool, bridge_ready: bool, direct_keys: bool) -> NavigationRoute {
    if linked_show {
        if bridge_ready { NavigationRoute::Wps } else { NavigationRoute::Unavailable }
    } else if direct_keys {
        NavigationRoute::DirectKeys
    } else {
        NavigationRoute::Unavailable
    }
}

// 未接入放映时恢复模拟键盘；已接入的放映只走 API，失败也不重复发键。
// 后端必须提供免弹窗输入：XWayland 使用 uinput，不能退回 XTEST/Portal。
fn external_navigation(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>, cmd: &str, key: Key) -> bool {
    let connected = app.wps_debug && wps.is_some_and(|w| w.connected());
    if app.wps_connected != connected {
        close_all_popups(rt, app);
        app.wps_connected = connected;
        apply_input_shape(rt, app);
        rt.redraw_full(app);
    }
    if connected && rt.wps_foreground() == Some(false) {
        app.wps_navigation_ready = false;
        rt.redraw_full(app);
        return false;
    }
    match navigation_route(app.wps_debug && wps.is_some_and(|w| w.showing()),
                           wps.is_some_and(|w| w.ready()),
                           rt.backend.can_inject_keys_without_prompt()) {
        NavigationRoute::Wps => {
            app.wps_navigation_ready = wps.is_some_and(|w| {
                // Exit belongs to the window that reports the show; a duplicate
                // or read-only window must not consume it first.
                if cmd == "EXIT" { w.enqueue_exit() } else { w.enqueue(cmd) }
            });
        }
        NavigationRoute::DirectKeys => {
            app.wps_navigation_ready = true;
            rt.fake_key(key);
            return true;
        }
        NavigationRoute::Unavailable => {
            app.wps_navigation_ready = false;
            crate::wps::wps_log(&format!("[PAGE] {} 未执行：联动未就绪或当前后端需要输入授权", cmd));
        }
    }
    rt.redraw_full(app);
    false
}

pub fn go_prev(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    if app.whiteboard {
        app.switch_page((app.current_slide - 1).max(1));
        rt.redraw_full(app);
        return;
    }
    if !external_navigation(rt, app, wps, "PREV", Key::Up) {
        return;
    }
    app.switch_page((app.current_slide - 1).max(1));
    rt.redraw_full(app);
}

fn open_page_picker(rt: &Rt, app: &mut App, right: bool) {
    let Some((page, total, source)) = app.page_picker_context() else { return };
    if matches!(source, page_picker::Source::Wps(_)) && rt.wps_foreground() == Some(false) {
        return;
    }
    close_all_popups(rt, app);
    app.popup_on_right = right;
    app.page_picker = Some(page_picker::PagePicker::new(page, total, source));
    app.thumb_target = None;
    app.thumb_target_at = 0;
    app.open_anim = now_ms();
    apply_input_shape(rt, app);
    rt.redraw(app, ui::page_picker_rect(app));
    rt.redraw(app, ui::sidebar_page_rect(app, right));
}

fn commit_page_picker(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    let Some(picker) = &app.page_picker else { return };
    let (page, total, source) = (picker.selected(), picker.total, picker.source);
    let context = app.page_picker_context();
    close_all_popups(rt, app);
    let Some((current, live_total, live_source)) = context else { return };
    if total != live_total || source != live_source || page == current { return; }
    match source {
        page_picker::Source::Whiteboard => {
            app.switch_page(page);
            rt.redraw_full(app);
        }
        page_picker::Source::Wps(epoch) => {
            // A single absolute command; real WPS state moves the ink cache.
            // Never approximate a jump with repeated next/previous keystrokes.
            if rt.wps_foreground() != Some(false) {
                if let Some(bridge) = wps { bridge.enqueue_jump(page, epoch); }
            }
        }
    }
}

pub fn on_scroll(rt: &Rt, app: &mut App, ip: &Ip, x: i32, y: i32, pages: f64) {
    if pages.is_finite() && pages != 0.0 { wake_toolbar_at(rt, app, x, y); }
    if app.show_input_group_prompt || app.settings_ui.modal() || app.confirm_quit || ip.pending_ui.is_some()
        || ip.slider.is_some() || ip.dragging || ip.panel_scroll.is_some() || ip.picker_drag.is_some() { return; }
    if app.show_diag {
        if pages.is_finite() && pages != 0.0 && ui::diag_rect(app).contains(x,y) {
            handle_settings_hit(rt, app, SetHit::InspectorPage(if pages>0.0 {1} else {-1}));
        }
        return;
    }
    if app.process_block_open {
        if pages.is_finite() && pages != 0.0 && ui::process_block_rect(app).contains(x, y) {
            let step = if pages > 0.0 { 1 } else { -1 };
            let rows = ui::process_rows(app).len();
            let visible = ui::process_visible_rows(app);
            let max = rows.saturating_sub(visible);
            let target = (app.process_scroll as i64 + step as i64).clamp(0, max as i64) as usize;
            animate_process_scroll(app, target);
            rt.redraw(app, ui::process_block_rect(app));
        }
        return;
    }
    if app.settings_open {
        if pages.is_finite() && pages != 0.0 && ui::settings_rect(app).contains(x, y)
            && ui::settings_change_page(app, if pages > 0.0 { 1 } else { -1 }) {
            rt.redraw(app, ui::settings_rect(app));
        }
        return;
    }
    let height = app.sb_height();
    if !app.collapsed && height > app.screen_h && pages.is_finite() && pages != 0.0 &&
        [false, true].into_iter().any(|right| ui::sidebar_rect(app, right).contains(x, y)
            && !ui::sidebar_hidden_by_stroke(app, right)) {
        let old_y = app.sidebar_y(height);
        close_all_popups(rt, app);
        let delta = (pages.clamp(-10.0, 10.0) * f64::from(app.sb_btn() + 6)).round() as i32;
        if app.move_sidebar_to(old_y - delta, height) != old_y {
            for right in [false, true] { rt.redraw(app, ui::sidebar_transition_rect(app, right)); }
        }
        return;
    }
    if app.page_picker.is_none() || !ui::page_picker_control_rect(app, ui::PagePickerHit::Wheel).contains(x, y) { return; }
    if let Some(picker) = app.page_picker.as_mut() { picker.scroll(pages, Instant::now()); }
    rt.redraw(app, ui::page_picker_rect(app));
}

/// Animate the process-block list to a new row. The target is applied
/// immediately for hit testing; only the rendered offset eases over 140ms.
fn animate_process_scroll(app: &mut App, target: usize) {
    let from = app.settings_ui.process_scroll_visual(app.process_scroll);
    app.process_scroll = target;
    app.settings_ui.begin_process_scroll(from);
}

pub fn go_next(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    if app.whiteboard {
        let mut p = app.current_slide + 1;
        if p > app::CACHE_BOARD {
            p = 1;
            app.wb_limit_msg_until = now_ms() + 3000;
        }
        app.switch_page(p);
        rt.redraw_full(app);
        return;
    }
    if !external_navigation(rt, app, wps, "NEXT", Key::Down) {
        return;
    }
    app.switch_page(app.current_slide + 1);
    rt.redraw_full(app);
}

fn presentation_action_for(
    rt: &Rt,
    app: &App,
    wps: Option<&WpsBridge>,
) -> ui::PresentationAction {
    let visible = rt.wps_foreground() != Some(false);
    let showing = app.wps_debug && wps.is_some_and(WpsBridge::showing);
    if showing && visible {
        return ui::PresentationAction::End;
    }
    let start_ready = app.wps_debug
        && visible
        && if app.wps_test_mode {
            wps.is_some_and(WpsBridge::start_available)
        } else {
            wps.is_some_and(WpsBridge::connected)
        };
    if start_ready {
        ui::PresentationAction::Start
    } else {
        ui::PresentationAction::Escape
    }
}

fn finish_presentation(rt: &Rt, app: &mut App) {
    app.presentation_fade.reset();
    app.wps_exit_deadline = 0;
    if !app.whiteboard { app.tool_selector.cancel_press(); }
    app.clear_slide_pages();
    app.wps_real_pos = -1;
    if app.whiteboard {
        // The board keeps its own tool; its return target is now the editor.
        app.saved_mode = 0;
        app.saved_drawing_tools = false;
    } else if app.mode != 0 {
        switch_to_cursor(rt, app);
        return;
    }
    rt.redraw_full(app);
}

pub fn exit_presentation(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    if app.whiteboard {
        app.whiteboard_bg_index = (app.whiteboard_bg_index + 1) % app::WHITEBOARD_COLORS.len() as i32;
        rt.redraw_full(app);
        return;
    }
    if app.mode != 0 {
        switch_to_cursor(rt, app);
    }
    // Recompute instead of trusting the last tick: the WPS window may have
    // dropped behind another window since the label was painted. Esc must never
    // turn into a presentation-start shortcut.
    match presentation_action_for(rt, app, wps) {
        ui::PresentationAction::Start => {
            if app.wps_debug && !app.wps_test_mode {
                // Default mode deliberately avoids the WPS command queue for entering
                // or leaving a show. Keyboard shortcuts still work when the add-in is
                // slow or its API is blocked.
                if now_ms() >= app.wps_start_sent_until {
                    if !rt.backend.start_presentation() {
                        crate::diag_log::warn("WPS 默认模式无法注入 Shift+F5，开始放映失败");
                    } else {
                        app.wps_start_sent_until = now_ms() + 2500;
                        crate::diag_log::info("WPS 默认模式已发送 Shift+F5 开始放映");
                    }
                }
            } else if app.wps_debug && wps.is_some_and(WpsBridge::start_available) {
                // START has its own guard against duplicate taps; never send Esc here.
                if let Some(w) = wps { w.enqueue("START"); }
            }
            rt.redraw_full(app);
        }
        ui::PresentationAction::End => {
            if app.wps_debug && !app.wps_test_mode {
                // The add-in ends the show in its own window. Keyboard Esc only
                // reaches the focused window, which may be a duplicate of the
                // same deck or its editor while another window is presenting.
                if wps.is_some_and(WpsBridge::showing) {
                    if wps.is_some_and(WpsBridge::enqueue_exit) {
                        app.wps_exit_deadline = now_ms() + 1500;
                    } else {
                        rt.fake_key(Key::Escape);
                    }
                }
            } else {
                external_navigation(rt, app, wps, "EXIT", Key::Escape);
            }
            rt.redraw_full(app);
        }
        ui::PresentationAction::Escape => {
            // No WPS show is active and the office window is not foreground.
            // Keep the direct-key fallback for truly disconnected desktops,
            // but never start a presentation from the Esc control.
            let linked = app.wps_debug && wps.is_some_and(WpsBridge::connected);
            if !linked {
                external_navigation(rt, app, wps, "EXIT", Key::Escape);
            }
            rt.redraw_full(app);
        }
    }
}

pub fn do_screenshot(rt: &Rt, app: &App) {
    if rt.backend.request_screenshot() { return; }
    match rt.backend.screenshot() {
        Some((rgba, w, h)) => {
            if save_and_clipboard(rgba, w, h) {
                app.screenshot_feedback.saved.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        None => {
            #[cfg(unix)]
            {
                // Wayland（无 screencopy）走 xdg-desktop-portal，异步进行
                log::info!("[INFO] 已提交门户截图任务");
                portal::screenshot_nonblocking(app.screenshot_feedback.saved.clone());
            }
        }
    }
}

/// 保存 PNG 并复制到剪贴板
pub fn save_and_clipboard(rgba: Vec<u8>, w: u32, h: u32) -> bool {
    let Some(img) = image::RgbaImage::from_raw(w, h, rgba) else {
        return false;
    };
    let dir = dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::create_dir_all(&dir);
    let fn_ = dir.join(format!("sidera_{}.png", now_ms()));
    let saved = img.save(&fn_).is_ok();
    if saved {
        log::info!("[INFO] 截图已保存: {}", fn_.display());
    } else {
        log::warn!("[WARN] 截图保存失败: {}", fn_.display());
    }
    clipboard::copy_image(img.into_raw(), w, h);
    saved
}

pub fn collect_system_info(rt: &Rt, app: &App) -> String {
    let mut s = String::new();
    if let Ok(os) = std::fs::read_to_string("/etc/os-release") {
        for line in os.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                s.push_str(&format!("系统: {}\n", v));
            }
        }
    }
    s.push_str(&format!("架构: {}\n", std::env::consts::ARCH));
    s.push_str(&format!(
        "XDG_SESSION_TYPE: {}\n",
        std::env::var("XDG_SESSION_TYPE").unwrap_or_default()
    ));
    s.push_str(&format!(
        "DISPLAY: {}\n",
        std::env::var("DISPLAY").unwrap_or_default()
    ));
    s.push_str(&format!(
        "合成器: {}\n",
        if rt.has_compositor() { "有" } else { "无" }
    ));
    s.push_str(&format!("显示后端: {}\n", rt.backend.description()));
    s.push_str(&format!("渲染: {}\n", rt.backend.render_info()));
    s.push_str(&format!("直接翻页按键: {}\nCtrl+Shift+D: {}\n",
        if rt.backend.can_inject_keys_without_prompt() { "可用" } else { "需要授权或不支持" },
        if app.hotkey_ok { "可用" } else { "不可用" }));
    #[cfg(unix)]
    s.push_str(&format!("WPS 画笔快捷键: {}\n", if keyboard_evdev::active() {
        "evdev 键盘监听"
    } else {
        "evdev 不可用（X11 尝试抓取回退）"
    }));
    s.push_str(&format!(
        "点击区域控制: {}\n",
        if rt.shape_available() {
            "可用"
        } else {
            "不可用"
        }
    ));
    let (logical_w, logical_h) = rt.screen_size();
    let scale = app.scale.max(0.01);
    let physical_w = (logical_w as f64 * scale).round() as i32;
    let physical_h = (logical_h as f64 * scale).round() as i32;
    s.push_str(&format!(
        "屏幕: 逻辑 {}x{} / 物理 {}x{}（缩放 {:.2}x）\n",
        logical_w, logical_h, physical_w, physical_h, scale
    ));
    s.push_str(&format!(
        "缩放来源: SIDERA_SCALE={} QT_SCALE_FACTOR={} GDK_SCALE={} GDK_DPI_SCALE={}\n",
        std::env::var("SIDERA_SCALE").unwrap_or_else(|_| "-".into()),
        std::env::var("QT_SCALE_FACTOR").unwrap_or_else(|_| "-".into()),
        std::env::var("GDK_SCALE").unwrap_or_else(|_| "-".into()),
        std::env::var("GDK_DPI_SCALE").unwrap_or_else(|_| "-".into()),
    ));
    s.push_str(&format!(
        "模式: {}\n",
        match app.mode {
            0 => "光标",
            1 => "画笔",
            _ => "橡皮",
        }
    ));
    s.push_str(&format!("WPS 全屏: {}\n白板避让: {}\n",
        if app.wps_fullscreen { "是" } else { "否" }, if app.avoid_active { "是" } else { "否" }));
    s.push_str(&format!("WPS 联动: {}\n", if app.wps_connected { "已连接" } else { "未连接" }));
    s.push_str(&format!("WPS 模式: {}\n", if app.wps_test_mode { "测试（页码/跳页/开始）" } else { "默认（API 翻页 + 快捷键）" }));
    if let Some(path) = app::config_path() {
        s.push_str(&format!("设置文件: {}\n", path.display()));
    }
    let appearance = if app.theme.preference == ui_theme::Preference::System {
        format!("跟随系统（{}）", if app.theme.dark() { "深色" } else { "浅色" })
    } else { app.theme.preference.label().to_owned() };
    s.push_str(&format!(
        "显示模式: {appearance}\n主题色: {}（{}）\n启动延迟: {} 秒\n工具栏自动展开: {} 分钟\n",
        app.theme.accent.label(),
        app.theme.accent.key(),
        app.startup_delay,
        app.sidebar_expand_minutes
    ));
    if let Some(path) = diag_log::path() {
        s.push_str(&format!("诊断日志: {}\n", path.display()));
    }

    s
}

pub fn set_process_keyboard(rt: &Rt, app: &mut App, on: bool) {
    app.process_input_active = on;
    rt.set_text_input(app, on);
}

fn save_process_rules(app: &App) {
    if let Err(error) = process_block::save_rules(&app.process_rules) {
        diag_log::warn(&format!("保存进程屏蔽规则失败：{error}"));
    }
}

pub fn add_process_input(app: &mut App) {
    let value = app.process_input.trim().to_string();
    if value.is_empty() || value.chars().count() > 256 {
        return;
    }
    if !app.process_rules.iter().any(|rule| rule == &value) {
        if app.process_rules.len()>=64 {return;}
        app.process_rules.push(value.clone());
        if app.process_rules.len() > 64 {
            app.process_rules.truncate(64);
        }
        save_process_rules(app);
    }
    app.process_input.clear();
    app.settings_ui.process_view=settings_state::ProcessView::Rules;
    app.process_scroll=app.process_rules.iter().position(|rule|rule==&value).unwrap_or(0)
        .saturating_sub(ui::process_visible_rows(app).saturating_sub(1));
    app.settings_ui.process_scroll_at = 0;
}

fn handle_process_hit(rt: &Rt, app: &mut App, ip: &mut Ip, x: i32, y: i32) {
    let Some(hit) = ui::process_block_hit(app, x, y) else {
        set_process_keyboard(rt, app, false);
        return;
    };
    match hit {
        ui::ProcessHit::View(view)=>{
            set_process_keyboard(rt,app,false);
            app.settings_ui.process_view=view;
            app.process_scroll=0;
            app.settings_ui.process_scroll_at = 0;
        }
        ui::ProcessHit::Enable => {
            app.settings_ui.begin_toggle(ui::Control::Process(ui::ProcessHit::Enable), app.process_block_enabled);
            app.process_block_enabled = !app.process_block_enabled;
            app::save_settings(app);
            process_block::set_daemon_enabled(app.process_block_enabled);
        }
        ui::ProcessHit::Input => set_process_keyboard(rt, app, true),
        ui::ProcessHit::Add => add_process_input(app),
        ui::ProcessHit::Paste => {
            if let Some(text) = clipboard::get_text() {
                app.process_input = text.chars().take(256).collect();
            }
        }
        ui::ProcessHit::Scan => {
            app.process_scan = process_block::scan();
            app.process_scroll = 0;
            app.settings_ui.process_scroll_at = 0;
        }
        ui::ProcessHit::ScrollUp => {
            let target = app.process_scroll.saturating_sub(ui::process_visible_rows(app));
            animate_process_scroll(app, target);
        }
        ui::ProcessHit::ScrollDown => {
            let max = ui::process_rows(app)
                .len()
                .saturating_sub(ui::process_visible_rows(app));
            let target = (app.process_scroll + ui::process_visible_rows(app)).min(max);
            animate_process_scroll(app, target);
        }
        ui::ProcessHit::Rule(index) => {
            if index < app.process_rules.len() {
                app.process_rules.remove(index);
                save_process_rules(app);
            }
        }
        ui::ProcessHit::Proc(index) => {
            if let Some(proc) = app.process_scan.get(index).cloned() {
                if let Some(pos) = app
                    .process_rules
                    .iter()
                    .position(|rule| process_block::matches(rule, &proc))
                {
                    app.process_rules.remove(pos);
                } else if app.process_rules.len() < 64 {
                    app.process_rules.push(proc.name);
                }
                save_process_rules(app);
            }
        }
        ui::ProcessHit::Done => {
            set_process_keyboard(rt, app, false);
            app.process_block_open = false;
            app.settings_open = true;
            app.settings_ui.opened_at = now_ms();
        }
    }
    ip.pending_ui = None;
    app.process_scroll = app.process_scroll.min(ui::process_rows(app).len().saturating_sub(ui::process_visible_rows(app)));
    app.settings_ui.process_scroll_at = 0;
    apply_input_shape(rt, app);
    rt.redraw_full(app);
}

/// X11 defaults to the 3.1 overlay panel because managed windows are blurred
/// by UKUI/KWin; Wayland keeps the native window. Explicit env overrides win.
#[cfg(unix)]
/// 设置面板默认画在覆盖层上，理由与 3.0/3.1 相同：覆盖层的几何直接落在设备
/// 像素上，UKUI/KWin/XWayland 都不会再对内容做一次位图缩放。3.2 引入的受管
/// 窗口会被合成器按全局缩放放大而发虚（KWin 尤其明显），所以改为需要时用
/// `SIDERA_SETTINGS_NATIVE=1` 显式打开；`SIDERA_SETTINGS_OVERLAY=1` 始终优先。
fn use_native_settings(force_overlay: bool, force_native: bool) -> bool {
    force_native && !force_overlay
}

fn redraw_settings_ripple(rt: &Rt, app: &App) {
    if app.settings_ui.window_size().is_some() {
        rt.redraw_preferences(app, false);
    } else {
        // Also covers the smaller process panel if the user switches pages.
        rt.redraw_overlay(app, ui::Ripple::bounds(ui::settings_rect(app)));
    }
}

fn redraw_toolbar_ripple(rt: &Rt, app: &App) {
    for right in [false, true] {
        // Cover the previous position too, even if a toolbar was dragged,
        // resized or folded between frames. Never enlarge the input mask.
        rt.redraw_overlay(app, ui::Ripple::bounds(ui::sidebar_preview_strip(app, right)));
    }
}

fn pulse_settings(rt: &Rt, app: &mut App, now: i64) {
    #[cfg(unix)]
    if let Some(window) = &app.settings_ui.window { window.raise(); }
    app.settings_ui.ripple.start(now);
    redraw_settings_ripple(rt, app);
}

/// A second normal launch only locates existing UI. It never toggles modes or
/// opens a settings session, and both outlines use the very same clock.
pub fn notify_relaunch(rt: &Rt, app: &mut App) {
    notify_relaunch_at(rt, app, now_ms());
}

fn notify_relaunch_at(rt: &Rt, app: &mut App, now: i64) {
    // A double-click can send another activation before the first launch
    // finishes. Drop it here instead of queuing feedback behind the splash.
    if app.launch.active() { return; }
    app.toolbar_ripple.start(now);
    if app.preferences_visible() && app.settings_ui.closing_at == 0 {
        pulse_settings(rt, app, now);
    }
    redraw_toolbar_ripple(rt, app);
}

pub fn open_settings(rt: &Rt, app: &mut App) {
    if app.preferences_visible() {
        app.settings_ui.closing_at = 0;
        pulse_settings(rt, app, now_ms());
        return;
    }
    app.tool_selector.cancel_press();
    app.settings_ui.ripple = Default::default();
    if std::env::var("SIDERA_TRACE").is_ok() { log::info!("[SETTINGS] 打开"); }
    app.settings_open = true;
    app.settings_page = 0;
    // Open directly on Appearance without animating from the previous tab.
    app.settings_ui.tab = settings_state::Tab::Appearance;
    app.settings_ui.nav_from = app.settings_ui.tab.index() as f32;
    app.settings_ui.tab_at = 0;
    app.settings_ui.addins_unlocked = false;
    app.settings_ui.developer_unlocked = false;
    app.settings_ui.opened_at = now_ms();
    app.settings_ui.closing_at = 0;
    app.settings_ui.overlay_closing_at = 0;
    app.settings_ui.dialog = None;
    app.settings_ui.picker = None;
    app.settings_ui.editor = None;
    app.settings_ui.autostart = ui::is_autostart();
    rt.backend.set_text_input(false);
    app.process_block_open = false;
    app.process_input_active = false;
    app.open_anim = now_ms();
    close_all_popups(rt, app);
    #[cfg(unix)]
    {
        let force_overlay = std::env::var_os("SIDERA_SETTINGS_OVERLAY").is_some();
        let force_native = std::env::var_os("SIDERA_SETTINGS_NATIVE").is_some();
        // 3.0/3.1 把设置画在覆盖层上，在 UKUI/KWin 下是清晰的；3.2 的受管
        // 窗口会被合成器按全局缩放再次放大（Wayland 与 XWayland 都一样）。
        // 因此所有后端默认回到覆盖层，SIDERA_SETTINGS_NATIVE=1 才用独立窗口。
        let use_native = use_native_settings(force_overlay, force_native);
        if !use_native || app.launch.active() || app.show_input_group_prompt {
            crate::diag_log::info("设置窗口：使用覆盖层绘制");
        } else {
            match settings_window::Window::open(rt, app) {
                Ok(window) => {
                    app.settings_ui.window = Some(window);
                    crate::diag_log::info("设置窗口：使用原生窗口");
                    // The annotation canvas stays intact while the preferences
                    // window is open. Clear only its presentation surface.
                    rt.render(app, R { x: 0, y: 0, w: app.screen_w, h: app.screen_h });
                }
                Err(error) => {
                    log::info!("独立设置窗口不可用，使用原有设置面板：{error}");
                    crate::diag_log::warn(&format!("设置窗口回退到覆盖层：{error}"));
                }
            }
        }
    }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
}

fn apply_slider(app: &mut App, id: ui::SliderId, v: f32) {
    match id {
        ui::SliderId::Position => app.set_sidebar_startup_position(v.round() as u8),
        ui::SliderId::AutoExpand => { app.sidebar_expand_minutes = v.round().clamp(1.0,20.0) as u32; }
        ui::SliderId::Alpha => {
            app.sidebar_alpha = v.round().clamp(30.0, 255.0) as u8;
        }
        ui::SliderId::Scale => {
            // Keep exact percent steps stable across pixel rounding and saved settings.
            app.sb_scale = (f64::from(v) * 100.0).round().clamp(50.0, 140.0) / 100.0;
            app.align_sidebar();
        }
        ui::SliderId::StartupDelay => {
            app.startup_delay = (v.round() as i32).clamp(
                app::MIN_STARTUP_DELAY as i32,
                app::MAX_STARTUP_DELAY as i32,
            ) as u32;
        }
        ui::SliderId::Threshold => {
            app.large_touch_threshold = (v as f64).clamp(20.0, 260.0);
        }
        ui::SliderId::EraseScale => {
            app.large_erase_scale10 = (v * 10.0).round().clamp(8.0, 25.0) as i32;
        }
        ui::SliderId::PenTapTime => {
            app.pen_tap.max_ms = (v.round() as i64).clamp(app::PenTapSettings::MIN_MS, app::PenTapSettings::MAX_MS);
        }
        ui::SliderId::PenTapFinger => {
            app.pen_tap.finger_px = (v.round() as i32).clamp(0, app::PenTapSettings::MAX_PX);
        }
        ui::SliderId::PenTapPointer => {
            app.pen_tap.pointer_px = (v.round() as i32).clamp(0, app::PenTapSettings::MAX_PX);
        }
        ui::SliderId::PreviewPages => {
            app.preview_cache_pages = v.round().clamp(1.0, 5.0) as i32;
            app.update_preview_cache_window();
        }
    }
}

pub fn open_value_input(rt:&Rt,app:&mut App,target:value_input::Target) {
    app.settings_ui.editor=Some(value_input::Editor::new(app,target));
    app.press=None;
    rt.set_text_input(app, true);
    apply_input_shape(rt,app);
    rt.redraw_full(app);
}

pub fn value_input_key(rt:&Rt,app:&mut App,key:value_input::Key)->bool {
    use value_input::{Key,Target};
    let Some(target)=app.settings_ui.editor.as_ref().map(|editor|editor.target) else {return false};
    if key==Key::Escape || (key==Key::Enter && app.settings_ui.editor.as_ref().is_some_and(|e|e.text==e.initial)) {
        app.settings_ui.editor=None;
        rt.set_text_input(app, app.process_input_active);
        apply_input_shape(rt,app);
    } else if key==Key::Enter {
        match value_input::parse(app) {
            Err(message)=>{if let Some(editor)=app.settings_ui.editor.as_mut(){editor.error=message;}},
            Ok(value)=>{
                match target {
                    Target::Guide(field) => {
                        let before = app.coord;
                        if let Some(g) = app.coord.as_mut().filter(|g| g.editing) {
                            let (_, lo, hi, _, _) = field.display(g.conic);
                            field.set_fraction(g, (value - lo) / (hi - lo));
                            app.record_coord_change(before);
                        }
                    }
                    Target::Setting(id)=>{
                        let raw=match id {ui::SliderId::Alpha=>value/100.0*255.0,ui::SliderId::Scale=>value/100.0,_=>value};
                        apply_slider(app,id,raw);app::save_settings(app);
                    }
                    Target::Page=>{if let Some(picker)=app.page_picker.as_mut(){picker.set_selected(value as i32);}}
                    Target::Hex=>{app.settings_ui.picker=Some(settings_state::ColorDraft::new(value as u32));}
                    Target::Hue|Target::Saturation|Target::Brightness=>{
                        if let Some(picker)=app.settings_ui.picker.as_mut(){match target {
                            Target::Hue=>picker.hue=(value/360.0).rem_euclid(1.0),
                            Target::Saturation=>picker.saturation=value/100.0,
                            _=>picker.value=value/100.0,
                        }}
                    }
                }
                app.settings_ui.editor=None;
                rt.set_text_input(app, app.process_input_active);
                apply_input_shape(rt,app);
            }
        }
    } else if key==Key::Paste {
        if let Some(text)=clipboard::get_text(){if let Some(editor)=app.settings_ui.editor.as_mut(){editor.insert(text.trim());}}
    } else if let Some(editor)=app.settings_ui.editor.as_mut(){editor.edit(key);}
    rt.redraw_full(app);true
}

pub fn text_input_key(rt:&Rt,app:&mut App,key:value_input::Key)->bool {
    if value_input_key(rt,app,key) {return true;}
    if !app.process_block_open || !app.process_input_active {return false;}
    use value_input::Key;
    match key {
        Key::Escape=>set_process_keyboard(rt,app,false),
        Key::Enter=>add_process_input(app),
        Key::Backspace=>{app.process_input.pop();},
        Key::Paste=>{if let Some(text)=clipboard::get_text(){app.process_input=text.chars().take(256).collect();}},
        Key::Character(ch) if !ch.is_control() && app.process_input.chars().count()<256=>app.process_input.push(ch),
        _=>{},
    }
    rt.redraw_full(app);true
}

fn handle_value_hit(rt:&Rt,app:&mut App,hit:value_input::Hit) {
    use value_input::{Hit,Key};
    match hit {
        Hit::Field=>{value_input_key(rt,app,Key::SelectAll);},
    }
}

fn save_theme_selection(app: &mut App, next: ui_theme::Theme) -> bool {
    let previous = app.theme;
    let recent = app.settings_ui.recent.clone();
    let rgb = next.accent.rgb();
    app.settings_ui.recent.retain(|color| *color != rgb);
    app.settings_ui.recent.insert(0, rgb);
    app.settings_ui.recent.truncate(8);
    let changed = app.apply_theme(next);
    match settings_state::save_appearance(app) {
        Ok(()) => {
            app::save_settings(app);
            // The synchronous atomic writes must not consume the first frames.
            if changed {
                if let Some((_, start)) = app.settings_ui.theme_from.as_mut() {
                    *start = now_ms();
                }
            }
            app.settings_ui.toast_until = 0;
            true
        }
        Err(error) => {
            app.apply_theme(previous);
            app.settings_ui.recent = recent;
            app.settings_ui.notify(format!("外观保存失败：{error}"));
            diag_log::warn(&format!("保存外观失败：{error}"));
            false
        }
    }
}

fn show_inspector(app: &mut App, kind: settings_state::Inspector, text: String) {
    app.diag_text = text;
    app.show_diag = true;
    app.settings_ui.inspector = kind;
    app.settings_ui.inspector_page = 0;
    app.settings_ui.inspector_page_at = 0;
    app.settings_ui.overlay_at = now_ms();
}

fn open_project_link(app: &mut App, url: &'static str) {
    #[cfg(unix)]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(windows)]
    let result = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(any(unix, windows)))]
    let result: std::io::Result<std::process::Child> = Err(std::io::Error::other("当前系统无法打开链接"));
    match result {
        Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
        Err(error) => app.settings_ui.notify(format!("打开链接失败：{error}")),
    }
}

pub fn handle_settings_hit(rt: &Rt, app: &mut App, hit: SetHit) {
    use settings_state::{Dialog, Inspector, Tab};
    match hit {
        SetHit::EditSlider(id) => open_value_input(rt,app,value_input::Target::Setting(id)),
        SetHit::Tab(tab) => {
            if tab == Tab::Addins && !app.settings_ui.addins_unlocked {
                app.settings_ui.show_dialog(Dialog::Addins);
            } else if tab == Tab::Developer && !app.settings_ui.developer_unlocked {
                app.settings_ui.show_dialog(Dialog::Developer);
            } else {
                app.settings_ui.select(tab);
                app.settings_page = 0;
            }
        }
        SetHit::Theme(preference) => { save_theme_selection(app, ui_theme::Theme { preference, ..app.theme }); }
        SetHit::FadeToolbarDuringShow => {
            let old = app.fade_toolbar_during_show;
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            app.fade_toolbar_during_show = !old;
            app.presentation_fade.reset();
            app::save_settings(app);
        }
        SetHit::ToolbarIconsOnly => {
            let old = app.toolbar_icons_only;
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            app.toolbar_icons_only = !old;
            app::save_settings(app);
        }
        SetHit::PenTapEnabled => {
            let old = app.pen_tap.enabled;
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            app.pen_tap.enabled = !old;
            app.settings_page = ui::settings_layout(app).page;
            app::save_settings(app);
        }
        SetHit::PreviewCache => {
            let old = app.preview_cache_enabled;
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            app.preview_cache_enabled = !old;
            app.update_preview_cache_window();
            app::save_settings(app);
            rt.redraw_full(app);
        }
        SetHit::ClassroomTimer => {
            let old = app.classroom_timer_enabled;
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            app.classroom_timer_enabled = !old;
            if !app.classroom_timer_enabled { app.classroom_timer.disable(); }
            app.align_sidebar();
            app::save_settings(app);
            apply_input_shape(rt, app);
            rt.redraw_full(app);
        }
        SetHit::ResetSlider(id) => {
            apply_slider(app, id, id.default_value());
            app::save_settings(app);
            app.settings_ui.notify("已恢复默认值");
        }
        SetHit::GpuRender => {
            app.render_compat = !app.render_compat;
            app::save_settings(app);
            app.settings_ui.notify(if app.render_compat {
                "兼容模式已开启：重启后仅使用 CPU"
            } else {
                "兼容模式已关闭：重启后优先使用 GPU"
            });
        }
        SetHit::RenderBackend => {
            app.render_backend = match app.render_backend {
                crate::app::RenderBackend::Auto => crate::app::RenderBackend::OpenGl,
                crate::app::RenderBackend::OpenGl => crate::app::RenderBackend::Vulkan,
                crate::app::RenderBackend::Vulkan => crate::app::RenderBackend::Auto,
            };
            app::save_settings(app);
            app.settings_ui.notify("渲染后端已切换，重启后生效");
        }
        SetHit::Autostart => {
            let old = ui::is_autostart();
            app.settings_ui.begin_toggle(ui::Control::Setting(hit), old);
            ui::set_autostart(!old);
            app.settings_ui.autostart = ui::is_autostart();
            if app.settings_ui.autostart == old { app.settings_ui.notify("自动启动设置未保存"); }
        }
        SetHit::WpsRemove => app.settings_ui.show_dialog(Dialog::Remove),
        SetHit::WpsRegister => app.settings_ui.show_dialog(Dialog::Register),
        SetHit::ProcessBlock => {
            app.settings_open = false;
            app.process_block_open = true;
            app.process_rules = process_block::load_rules();
            app.process_scan = process_block::scan();
            app.process_input.clear();
            app.settings_ui.process_view=if app.process_rules.is_empty() {settings_state::ProcessView::Running}else{settings_state::ProcessView::Rules};
            app.process_input_active = false;
            app.process_scroll = 0;
            app.settings_ui.process_scroll_at = 0;
            app.settings_ui.overlay_at = now_ms();
        }
        SetHit::ThemeAccent => {
            app.settings_ui.picker = Some(settings_state::ColorDraft::new(app.theme.accent.rgb()));
            app.settings_ui.overlay_at = now_ms();
            app.settings_ui.overlay_closing_at = 0;
        }
        SetHit::ClearLog => app.settings_ui.show_dialog(Dialog::ClearLogs),
        SetHit::Logs => {
            let lines = diag_log::tail(400);
            show_inspector(app, Inspector::Logs, if lines.is_empty() { "暂无日志".into() } else { lines.join("\n") });
        }
        SetHit::SysInfo => { let info = collect_system_info(rt, app); show_inspector(app, Inspector::Diagnostics, info); }
        SetHit::Repository => open_project_link(app, settings_state::REPOSITORY),
        SetHit::License => open_project_link(app, settings_state::LICENSE_URL),
        SetHit::InspectorPage(delta) => {
            let pages = settings_panel::inspector_lines(app, &rt.fonts).len().div_ceil(settings_panel::inspector_page_size(app)).max(1);
            let page=app.settings_ui.inspector_page.min(pages-1);
            let next = (page as i64 + delta as i64).clamp(0, pages as i64 - 1) as usize;
            if next != page {
                app.settings_ui.begin_inspector_page(page);
                app.settings_ui.inspector_page = next;
            }
        }
        SetHit::InspectorClose => { app.show_diag = false; }
        SetHit::Quit => { app.confirm_quit = true; app.settings_ui.overlay_at = now_ms(); }
        SetHit::Done => { app.settings_ui.closing_at = now_ms(); }
        SetHit::SettingsPage(delta) => { ui::settings_change_page(app, delta); }
    }
    apply_input_shape(rt, app);
    let sidebar_preview_dirty = matches!(hit, SetHit::Tab(_) | SetHit::Theme(_) | SetHit::ResetSlider(_) | SetHit::ToolbarIconsOnly);
    rt.redraw_preferences(app, sidebar_preview_dirty);
}

fn handle_dialog(rt: &Rt, app: &mut App, hit: settings_state::DialogHit) {
    use settings_state::{Dialog, DialogHit, Inspector, Tab};
    if hit == DialogHit::Cancel {
        app.settings_ui.overlay_closing_at = now_ms();
    } else if let Some(dialog) = app.settings_ui.dialog.take() {
        match dialog {
            Dialog::Developer => {
                app.settings_ui.developer_unlocked = true;
                app.settings_ui.select(Tab::Developer);
                app.settings_page = 0;
            }
            Dialog::Addins => {
                app.settings_ui.addins_unlocked = true;
                app.settings_ui.select(Tab::Addins);
                app.settings_page = 0;
            }
            Dialog::Register | Dialog::Remove => {
                let result = if dialog == Dialog::Register { wps::register_addin() } else { wps::remove_addin_registration() };
                let text = match result {
                    Ok(detail) => {
                        diag_log::info(&detail);
                        if dialog == Dialog::Register { "已重新登记。重新打开 WPS 后生效。" }
                        else { "已清除登记。重新打开 WPS 后生效。" }.to_owned()
                    }
                    Err(error) => { diag_log::error(&error); error }
                };
                show_inspector(app, Inspector::Notice, text);
            }
            Dialog::ClearLogs => {
                let _ = std::fs::remove_file(wps::log_file());
                diag_log::clear();
                show_inspector(app, Inspector::Logs, "日志已清空".into());
            }
        }
    }
    apply_input_shape(rt, app);
    rt.redraw_preferences(app, true);
}

fn handle_picker(rt: &Rt, app: &mut App, ip: &mut Ip, hit: settings_state::PickerHit, x: i32, y: i32) {
    use settings_state::{ColorDraft, PickerHit};
    match hit {
        PickerHit::Edit(target) => open_value_input(rt,app,target),
        PickerHit::Field | PickerHit::Hue => { settings_panel::picker_drag(app, hit, x, y); ip.picker_drag = Some(hit); }
        PickerHit::Preset(index) => {
            if let Some(accent) = settings_panel::PRESETS.get(index) { app.settings_ui.picker = Some(ColorDraft::new(accent.rgb())); }
        }
        PickerHit::Recent(index) => {
            if let Some(rgb) = app.settings_ui.recent.get(index) { app.settings_ui.picker = Some(ColorDraft::new(*rgb)); }
        }
        PickerHit::Cancel => app.settings_ui.overlay_closing_at = now_ms(),
        PickerHit::Apply => {
            if let Some(rgb) = app.settings_ui.picker.as_ref().map(ColorDraft::rgb) {
                save_theme_selection(app, ui_theme::Theme { accent: ui_theme::Accent::Custom(rgb), ..app.theme });
                app.settings_ui.overlay_closing_at = now_ms();
            }
        }
    }
    rt.redraw_preferences(app, hit == PickerHit::Apply && app.previewing_sidebars());
}

fn set_sidebar_drag_feedback(rt: &Rt, app: &mut App, feedback: Option<ui::SidebarDragFeedback>) {
    if app.sidebar_drag.is_none() && feedback.is_none() { return; }
    app.sidebar_drag = feedback;
    for right in [false, true] { rt.redraw(app, ui::sidebar_rect(app, right)); }
}

fn adjust_guide_slider(app: &mut App, field: WbSlider, x: i32) {
    let fraction = ui::whiteboard_fraction_at(app, field, x);
    if let Some(g) = app.coord.as_mut() { field.set_fraction(g, fraction); }
}

fn handle_whiteboard_release(rt: &Rt, app: &mut App, hit: ui::WhiteboardControl) {
    use app::{ConicDirection, ConicKind};
    use ui::WhiteboardControl as W;
    if matches!(hit, W::Empty | W::Ellipse | W::Hyperbola | W::Parabola | W::Direction(_, _)) {
        if app.floating.is_some() { selection::commit(app); }
        app.select_mode = false;
        app.selection_missed = false;
    }
    close_all_popups(rt, app);
    match hit {
        W::Empty => app.set_coord(ConicKind::None, ConicDirection::Horizontal),
        W::Ellipse | W::Hyperbola | W::Parabola => {
            let kind = match hit { W::Ellipse => ConicKind::Ellipse, W::Hyperbola => ConicKind::Hyperbola, _ => ConicKind::Parabola };
            if app.conic_menu == Some(kind) { app.conic_menu = None; }
            else if let Some(g) = app.coord.filter(|g| g.conic == kind && !g.editing) {
                app.set_coord(kind, g.direction);
            } else { app.conic_menu = Some(kind); }
        }
        W::Direction(kind, direction) => app.set_coord(kind, direction),
        W::Select => {
            let already_selecting = app.select_mode || app.floating.is_some();
            if app.floating.is_some() { selection::commit(app); }
            if let Some(g) = app.coord.as_mut() { g.editing = false; }
            app.select_mode = !already_selecting;
            app.selection_missed = false;
            app.conic_menu = None;
        }
        W::ResetView => {
            let before = app.coord;
            if let Some(g) = app.coord.as_mut() {
                g.origin_x = app.screen_w as f32 / 2.;
                g.origin_y = app.screen_h as f32 / 2.;
                g.rotation = 0.;
            }
            app.record_coord_change(before);
        }
        W::Value(field) => { open_value_input(rt,app,value_input::Target::Guide(field)); return; }
        W::ParameterTab(field) => app.guide_parameter = field,
        W::Delete | W::Done => {
            if hit == W::Delete { app.delete_coord(); }
            switch_to_draw(rt, app, 1);
            return;
        }
        W::SelDone | W::SelCancel => {
            if hit == W::SelDone { selection::commit(app); } else { selection::cancel(app); }
            app.select_mode = false;
            app.selection_missed = false;
        }
        W::ZoomSlider | W::SizeSlider | W::ShapeSlider => return,
    }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
}

fn handle_whiteboard_press(rt: &Rt, app: &mut App, ip: &mut Ip, x: i32, y: i32, button: u8) -> bool {
    use ui::WhiteboardControl as W;
    if !app.whiteboard || app.page_picker.is_some() || app.settings_open || app.show_diag
        || app.settings_ui.modal() || app.show_input_group_prompt || app.confirm_quit || app.process_block_open {
        return false;
    }
    if ip.wb_before.is_some() || ip.wb_lasso || ip.wb_sel_drag.is_some() { return true; }
    if over_timer(app, x, y) { return false; }
    if (app.pen_popup_visible && ui::pen_popup_rect(app).contains(x,y))
        || (app.eraser_popup_visible && ui::eraser_popup_rect(app).contains(x,y))
        || over_sidebar(app, x, y) {
        return false;
    }
    if let Some(control) = ui::whiteboard_hit(app,x,y) {
        let slider = match control {
            W::ZoomSlider => WbSlider::Zoom, W::ShapeSlider => WbSlider::Shape, W::SizeSlider => WbSlider::Size,
            _ => return false, // Discrete buttons activate on release inside the same target.
        };
        if button == 1 {
            close_all_popups(rt,app);
            ip.wb_before = app.coord.map(|g| (app.current_slide, button, g));
            ip.wb_slider = Some(slider);
            adjust_guide_slider(app,slider,x);
            rt.redraw_full(app);
        }
        return true;
    }
    if ui::whiteboard_panel_contains(app,x,y) { return true; }
    if app.conic_menu.take().is_some() {
        rt.redraw_full(app);
        return true;
    }
    if button == 3 && (app.select_mode || app.floating.is_some()) {
        handle_whiteboard_release(rt,app,W::SelCancel);
        return true;
    }
    if let Some(g) = app.coord.filter(|g| g.editing) {
        let handle = match button {
            1 => ui::coord_handle_at(app,x,y), 2 => Some(ui::CoordHandle::Origin), _ => None,
        };
        if let Some(handle) = handle {
            ip.wb_before = Some((app.current_slide, button, g));
            ip.wb_last = (x,y);
            ip.wb_handle = Some(match handle {
                ui::CoordHandle::Origin => WbHandle::Move,
                ui::CoordHandle::Rotate => {
                    ip.wb_start_angle = (y as f32 - g.origin_y).atan2(x as f32 - g.origin_x);
                    ip.wb_start_rotation = g.rotation;
                    WbHandle::Rotate
                }
            });
            return true;
        }
    }
    if app.select_mode && button == 1 && !ui::whiteboard_ui_contains(app, x, y) {
        let start = (x as f32, y as f32);
        app.lasso = marquee_points(start, start);
        ip.wb_sel_start = Some(start);
        ip.wb_lasso = true;
        ip.wb_lasso_rect = lasso_rect(&app.lasso);
        if let Some(r) = ip.wb_lasso_rect { rt.redraw(app, r); }
        return true;
    }
    if app.floating.is_some() && button == 1 {
        let sel = app.floating.as_ref().unwrap();
        let sc = app.scale.max(0.001) as f32;
        let left = sel.x as f32 / sc;
        let top = sel.y as f32 / sc;
        let right = left + sel.pixmap.width() as f32 / sc;
        let bottom = top + sel.pixmap.height() as f32 / sc;
        if (x as f32) >= left && (x as f32) <= right && (y as f32) >= top && (y as f32) <= bottom {
            ip.wb_sel_drag = Some(((x as f32 * sc).round() as i32 - sel.x,
                (y as f32 * sc).round() as i32 - sel.y));
            ip.wb_sel_rect = floating_rect(app);
            return true;
        }
        crate::selection::commit(app);
        rt.redraw_full(app);
        return true;
    }
    false
}

pub fn on_press(
    rt: &Rt, app: &mut App, ip: &mut Ip, wps: Option<&WpsBridge>,
    x: i32, y: i32, button: u8,
) {
    if app.launch.active() { return; }
    if app.settings_ui.closing_at != 0 || app.settings_ui.overlay_closing_at != 0 { return; }
    if button == 4 || button == 5 {
        on_scroll(rt, app, ip, x, y, if button == 4 { -1.0 } else { 1.0 });
        return;
    }
    if app.page_picker.as_ref().is_some_and(|p| p.dragging()) { return; }
    // The press that started a drag owns it until release. A second button
    // must not replace it with a pending click and consume that release.
    if ip.pending_ui.is_some() || ip.slider.is_some() || ip.dragging || ip.picker_drag.is_some() || ip.panel_scroll.is_some() { return; }
    if button == 1 { wake_toolbar_at(rt, app, x, y); }
    if button==1 && !app.show_input_group_prompt && app.settings_ui.editor.is_some()
        && !value_input::controls(app).iter().any(|(_,r)|r.contains(x,y)) {
        value_input_key(rt,app,value_input::Key::Enter);
        if app.settings_ui.editor.is_some() || ui::control_at(app,x,y).is_none() {return;}
    }
    if handle_whiteboard_press(rt, app, ip, x, y, button) { return; }
    if button == 1 && !app.show_input_group_prompt && !app.settings_ui.modal() && !app.confirm_quit {
        if app.process_block_open && settings_panel::process_list_rect(app).contains(x,y) {
            ip.panel_scroll = Some((y, app.process_scroll, false));
        } else if app.show_diag {
            if settings_panel::inspector_body_rect(app).contains(x,y) {
                ip.panel_scroll=Some((y,app.settings_ui.inspector_page,false));
            }
        } else if app.settings_open && settings_panel::content_rect(app).contains(x,y) && ui::settings_slider_hit(app,x,y).is_none() {
            ip.panel_scroll=Some((y,app.settings_page,false));
        }
    }
    let hit = ui::control_at(app, x, y);
    if hit.is_none() && over_timer(app, x, y) { return; }
    app.tool_selector.forget_opening_tap();
    if hit.and_then(ui::Control::tool_segment).is_none() && !app.settings_open && !app.confirm_quit && !app.show_diag
        && ui::sidebar_animating(app) && over_sidebar(app, x, y) { return; }
    if let Some(control) = hit {
        if button != 1 || !ui::control_enabled(app, control) { return; }
        if let ui::Control::Setting(SetHit::InspectorPage(delta))=control {
            if !settings_panel::inspector_can_page(app,&rt.fonts,delta) {return;}
        }
        // The entire tucked tab shares its drag gesture; a stationary release expands it.
        if app.collapsed && matches!(control, ui::Control::Sidebar(Btn::Collapse, _)) {
            activate_press(rt, app, ip, wps, x, y, button);
            return;
        }
        if control == ui::Control::PagePicker(ui::PagePickerHit::Wheel) {
            app.press = None;
            if let Some(picker) = app.page_picker.as_mut() { picker.begin(y, Instant::now()); }
            rt.redraw(app, ui::page_picker_rect(app));
            return;
        }
        if let Some(old) = app.press.take() {
            rt.redraw_press(app, old.control);
        }
        if let Some((button, right)) = control.tool_segment() { app.tool_selector.begin(button, right, x, y); }
        else if !app.collapsed && app.sb_height() > app.screen_h
            && matches!(control, ui::Control::Sidebar(_, _) | ui::Control::PageCount(_)) {
            ip.sidebar_swipe_start = Some((x, y));
        }
        app.press = Some(ui::PressFeedback::new(control));
        rt.redraw_press(app, control);
        if !matches!(control, ui::Control::Slider(_)
            | ui::Control::Picker(settings_state::PickerHit::Field | settings_state::PickerHit::Hue)) {
            ip.pending_ui = Some(control);
            return;
        }
    }
    activate_press(rt, app, ip, wps, x, y, button);
}

// Discrete controls activate on release; drawing and dragging start immediately.
fn activate_press(
    rt: &Rt,
    app: &mut App,
    ip: &mut Ip,
    wps: Option<&WpsBridge>,
    x: i32,
    y: i32,
    button: u8,
) {
    if !app.show_input_group_prompt && app.settings_ui.editor.is_some() {
        if let Some(ui::Control::Editor(hit))=ui::control_at(app,x,y){handle_value_hit(rt,app,hit);}
        return;
    }
    if !app.show_input_group_prompt && app.settings_ui.dialog.is_some() {
        if let Some(ui::Control::Dialog(hit)) = ui::control_at(app,x,y) { handle_dialog(rt,app,hit); }
        return;
    }
    if !app.show_input_group_prompt && app.settings_ui.picker.is_some() {
        if let Some(ui::Control::Picker(hit)) = ui::control_at(app,x,y) { handle_picker(rt,app,ip,hit,x,y); }
        return;
    }
    if app.show_input_group_prompt {
        if let Some(h) = ui::input_group_prompt_hit(app, x, y) {
            match h {
                ui::PromptHit::Authorize => {
                    if app.input_group_state == 0 {
                        start_input_group_auth(app);
                    }
                }
                ui::PromptHit::Close => {
                    app.show_input_group_prompt = false;
                    apply_input_shape(rt, app);
                }
            }
            rt.redraw_full(app);
        }
        return;
    }
    if app.confirm_quit {
        if let Some(h) = ui::confirm_hit(app, x, y) {
            match h {
                ui::ConfirmHit::Yes => {
                    process_block::stop_daemon();
                    std::process::exit(0);
                }
                ui::ConfirmHit::No => {
                    app.confirm_quit = false;
                    apply_input_shape(rt, app);
                    rt.redraw_full(app);
                }
            }
        }
        return;
    }
    if app.show_diag {
        if let Some(ui::Control::Setting(hit)) = ui::control_at(app,x,y) { handle_settings_hit(rt,app,hit); }
        return;
    }
    log::debug!(
        "[INPUT] press ({},{}) btn={} mode={} screen={}x{}",
        x, y, button, app.mode, app.screen_w, app.screen_h
    );
    if app.process_block_open {
        handle_process_hit(rt, app, ip, x, y);
        return;
    }
    if app.settings_open {
        // 先判断滑条（拖动），再判断开关/按钮
        if let Some(def) = ui::settings_slider_hit(app, x, y) {
            apply_slider(app, def.id, def.value_at(x));
            ip.slider = Some(def.id);
            rt.redraw_full(app);
            return;
        }
        if let Some(hit) = ui::settings_hit(app, x, y) {
            handle_settings_hit(rt, app, hit);
        }
        return;
    }
    if let Some(ui::Control::Timer(action)) = ui::control_at(app, x, y) {
        if button == 1 && ui::control_enabled(app, ui::Control::Timer(action)) {
            apply_timer_action(rt, app, action);
        }
        return;
    }
    if app.whiteboard {
        if let Some(ui::Control::Whiteboard(hit)) = ui::control_at(app, x, y) {
            handle_whiteboard_release(rt, app, hit);
            return;
        }
    }
    if app.page_picker.is_some() {
        if ui::page_picker_rect(app).contains(x, y) {
            if button == 1 {
                match ui::page_picker_hit(app, x, y) {
                    Some(ui::PagePickerHit::Cancel) => close_all_popups(rt, app),
                    Some(ui::PagePickerHit::Input) => open_value_input(rt,app,value_input::Target::Page),
                    Some(ui::PagePickerHit::Jump | ui::PagePickerHit::Thumb) => commit_page_picker(rt, app, wps),
                    _ => (),
                }
            }
            return;
        }
        if let Some(right) = ui::page_count_at(app, x, y) {
            let same_side = app.popup_on_right == right;
            close_all_popups(rt, app);
            if !same_side { open_page_picker(rt, app, right); }
            return;
        }
        close_all_popups(rt, app);
    }
    if app.pen_popup_visible && ui::pen_popup_rect(app).contains(x, y) {
        if let Some(hit) = ui::pen_popup_hit(app, x, y) {
            match hit {
                PopupHit::Color(i) => {
                    app.cur_color = i;
                    for right in [false, true] {
                        rt.redraw_control(app, ui::Control::Sidebar(Btn::Pen, right));
                    }
                }
                PopupHit::PenSize(i) => {
                    app.cur_pen = i;
                }
                _ => {}
            }
            rt.redraw(app, ui::pen_popup_rect(app).with_paint_margin());
        }
        return;
    }
    if app.eraser_popup_visible && ui::eraser_popup_rect(app).contains(x, y) {
        if let Some(hit) = ui::eraser_popup_hit(app, x, y) {
            match hit {
                PopupHit::EraserSize(i) => {
                    if app.cur_eraser != i {
                        app.cur_eraser = i;
                        app::save_settings(app);
                        for right in [false, true] {
                            rt.redraw_control(app, ui::Control::Sidebar(Btn::Eraser, right));
                        }
                        rt.redraw(app, ui::eraser_popup_rect(app).with_paint_margin());
                    }
                }
                PopupHit::ClearAll => clear_drawing(rt, app),
                PopupHit::DiscardCleared => {
                    // The current page is already blank. Drop its only restore
                    // snapshot directly without reading it back or clearing again.
                    close_all_popups(rt, app);
                    app.clear_history.clear();
                    finish_clear(rt, app);
                }
                _ => {}
            }
        }
        return;
    }
    if let Some(right) = ui::page_count_at(app, x, y) {
        if button == 1 { open_page_picker(rt, app, right); }
        return;
    }

    // Dispatch from the same touch targets used to capture and release a press.
    // The tucked tab handles a tap and a drag through the shared background path.
    if !app.collapsed {
        if let Some((button, right)) = ui::sidebar_button_at(app, x, y) {
            app.popup_on_right = right;
            handle_btn(rt, app, wps, button, right);
            return;
        }
    }
    for right in [false, true] {
        let sb = ui::sidebar_rect(app, right);
        if sb.contains(x, y) && !ui::sidebar_hidden_by_stroke(app, right) {
            // UI releases are left-button only, so right/wheel presses must
            // never start a drag that their matching release cannot finish.
            if button != 1 { return; }
            log::debug!("[INPUT] sidebar bg drag right={}", right);
            close_all_popups(rt, app);
            app.press = None;
            ip.dragging = true;
            ip.moved = false;
            ip.drag_start_y = sb.y;
            ip.drag_mouse_y0 = y;
            ip.collapse_press = app.collapsed;
            set_sidebar_drag_feedback(rt, app, Some(ui::SidebarDragFeedback {
                right,
            }));
            return;
        }
    }

    log::debug!("[INPUT] 未命中 UI (mode={})", app.mode);
    if dismiss_capture(app) {
        close_all_popups(rt, app);
        rt.redraw_full(app);
        return;
    }
    // 画布区域
    if app.mode != 0 {
        if button == 3 {
            return;
        }
        // 落在弹窗/菜单等 UI 上：不落笔
        if over_ui(app, x, y) {
            return;
        }
        if app.pen_preview.is_some() { return; }
        if app.pen_popup_visible && app.mode == 1 && button == 1 && app.t_prev_pos.is_empty() {
            app.pen_preview = paint::PenPreview::new(app, (x, y), None, false);
        }
        close_all_popups(rt, app);
        if app.pen_preview.is_none() { app.begin_undo(); }
        ip.stroke_skipped = false;
        update_stroke_contacts(rt, app, |app| {
            app.is_drawing = true;
            app.last_pt = (x, y);
            app.stroke_start_ms = now_ms();
            app.last_pen_w = app.timed_pen_width();
        });
        let w;
        if app.mode == 2 {
            w = app.eraser_width();
            paint::stroke_segment(app, (x, y), (x, y), true, w);
        } else {
            w = app.last_pen_w;
            // 增量落笔：直接画圆点到画布，不再攒 stroke_pts 每帧重建整条
            paint::stroke_tapered(app, (x, y), (x, y), w, w);
        }
        let _ = button;
        rt.redraw(
            app,
            R {
                x: x - w,
                y: y - w,
                w: w * 2,
                h: w * 2,
            },
        );
    }
}

pub fn clear_drawing(rt: &Rt, app: &mut App) {
    close_all_popups(rt, app);
    app.remember_before_clear();
    app.is_drawing = false;
    app.reset_palm_gesture();
    app.clear_current_strokes();
    finish_clear(rt, app);
}

// Clearing desktop annotations ends drawing; a whiteboard remains ready to write.
fn finish_clear(rt: &Rt, app: &mut App) {
    if app.whiteboard {
        if let Some(coord) = app.coord.as_mut() { coord.editing = false; }
        app.set_tool_mode(1);
    } else {
        app.set_tool_mode(0);
        let layout = toolbar::DrawerLayout::for_page(false, app.can_restore_cleared());
        app.drawing_tools.set_layout_at(layout, Instant::now());
        app.drawing_tools.settle();
    }
    apply_input_shape(rt, app);
    rt.redraw_full(app);
}

/// Alt+F4 is a close request, never a toggle. A queued repeat after the
/// first close must not reopen the board or reach the presentation controls.
pub fn exit_whiteboard(rt: &Rt, app: &mut App, ip: &mut Ip, wps: Option<&WpsBridge>) {
    if !whiteboard_input(app) || app.settings_open || app.confirm_quit
        || app.show_diag || app.show_input_group_prompt || app.process_block_open {
        return;
    }
    reset_input(app, ip);
    handle_btn(rt, app, wps, Btn::Whiteboard, false);
}

pub fn handle_btn(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>, k: Btn, right: bool) {
    if !ui::control_enabled(app, ui::Control::Sidebar(k, right)) { return; }
    // The final step back can arrive between a press and the next UI frame.
    if k == Btn::Prev && !app.whiteboard && app.wps_debug && wps.is_some_and(WpsBridge::at_show_start) { return; }
    match k {
        Btn::Collapse => toggle_collapse(rt, app),
        Btn::Cursor => switch_to_cursor(rt, app),
        Btn::Pen => {
            if app.mode == 1 && app.drawing_tools.expanded() {
                let was = app.pen_popup_visible;
                close_all_popups(rt, app);
                app.pen_popup_visible = !was;
                if app.pen_popup_visible {
                    app.open_anim = now_ms();
                }
            } else {
                switch_to_draw(rt, app, 1);
                return;
            }
            apply_input_shape(rt, app);
            rt.redraw_full(app);
        }
        Btn::Eraser => {
            if app.mode == 2 && app.drawing_tools.expanded() {
                let was = app.eraser_popup_visible;
                close_all_popups(rt, app);
                app.eraser_popup_visible = !was;
                if app.eraser_popup_visible {
                    app.open_anim = now_ms();
                }
            } else {
                switch_to_draw(rt, app, 2);
                return;
            }
            apply_input_shape(rt, app);
            rt.redraw_full(app);
        }
        Btn::Clear => clear_drawing(rt, app),
        Btn::Restore => {
            if !app.restore_cleared() { return; }
            if app.mode == 0 {
                switch_to_draw(rt, app, 1);
            } else {
                app.drawing_tools.set_expanded(true);
                rt.redraw_full(app);
                apply_input_shape(rt, app);
            }
        }
        Btn::Undo => {
            app.undo_last();
            rt.redraw_full(app);
        }
        Btn::Prev | Btn::Next => {
            let from = app.current_slide;
            if k == Btn::Prev { go_prev(rt, app, wps); }
            else { go_next(rt, app, wps); }
            // Local pages and simulated keys switch synchronously. Linked WPS
            // reports the actual change later, possibly after a slide animation.
            if app.current_slide != from || (app.wps_navigation_ready && app.drawing_tools.toolbar_turn_pending()) {
                app.drawing_tools.defer_toolbar_turn_at(Instant::now());
            }
        }
        Btn::Exit => exit_presentation(rt, app, wps),
        Btn::Whiteboard => {
            close_all_popups(rt, app);
            app.toggle_whiteboard();
            if let Some(w) = wps { w.set_whiteboard(app.whiteboard); }
            apply_input_shape(rt, app);
            rt.redraw_full(app);
        }
        Btn::Screenshot => do_screenshot(rt, app),
        Btn::ClassroomTimer => toggle_timer_panel(rt, app, right),
    }
    let _ = right;
}

fn redraw_tool_tracks(rt: &Rt, app: &App) {
    if app.collapsed || app.avoid_active { return; }
    for right in [false, true] {
        rt.redraw(app, ui::tool_track_rect(app, right).with_paint_margin());
    }
}

/// Once the contact leaves the tap radius, even a loop returning to the
/// origin is ink. A stationary hold is an intentional dot.
fn update_pen_preview(rt: &Rt, app: &mut App, at: Option<(i32, i32)>, released: bool) {
    let Some(preview) = &app.pen_preview else { return };
    let mut dirty = preview.bounds;
    if now_ms() - app.stroke_start_ms > app.pen_tap.max_ms || at.is_some_and(|p| preview.moved(p)) {
        let last = preview.touch.and_then(|id| app.t_prev_pos.get(&id).copied()).unwrap_or(app.last_pt);
        paint::confirm_pen_preview(app);
        // A backend may coalesce a quick stroke into just press and release.
        if let Some(p) = at.filter(|&p| released && p != last) {
            paint::stroke_tapered(app, last, p, app.last_pen_w, app.timed_pen_width());
            dirty = gesture::union(Some(dirty), gesture::dirty_of(last, p, app.pen_width()));
        }
    } else if released {
        app.pen_preview = None;
    } else {
        return;
    }
    rt.redraw(app, dirty);
}

pub fn on_motion(rt: &Rt, app: &mut App, ip: &mut Ip, x: i32, y: i32) {
    if ip.wb_before.is_some_and(|(page, _, _)| !app.whiteboard || page != app.current_slide
        || !app.coord.is_some_and(|g| g.editing)) {
        ip.wb_before = None;
        ip.wb_slider = None;
        ip.wb_handle = None;
    }
    if app.whiteboard {
        let gpu_board = app.whiteboard && rt.backend.gpu_active();
        if let Some(slider) = ip.wb_slider {
            let old_overlay = gpu_board.then(|| ui::coord_overlay_dirty(app)).flatten();
            adjust_guide_slider(app, slider, x);
            // Editing still redraws a full frame on CPU; with the GPU shader
            // redrawing the board itself, only the CPU overlay/handles change.
            let now = now_ms();
            if now - ip.wb_redraw_at >= 20 {
                ip.wb_redraw_at = now;
                if gpu_board {
                    if let Some(r) = old_overlay.into_iter().chain(ui::coord_overlay_dirty(app)).reduce(|a, b| {
                        let x = a.x.min(b.x); let y = a.y.min(b.y);
                        R { x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y }
                    }) {
                        rt.redraw(app, r.with_paint_margin());
                    }
                } else {
                    rt.redraw_full(app);
                }
            }
            return;
        }
        if let Some(handle) = ip.wb_handle {
            let old_overlay = gpu_board.then(|| ui::coord_overlay_dirty(app)).flatten();
            if let Some(coord) = app.coord.as_mut() {
                match handle {
                    WbHandle::Move => {
                        coord.origin_x += (x - ip.wb_last.0) as f32;
                        coord.origin_y += (y - ip.wb_last.1) as f32;
                    }
                    WbHandle::Rotate => {
                        let angle = (y as f32 - coord.origin_y).atan2(x as f32 - coord.origin_x);
                        coord.rotation = ip.wb_start_rotation + (angle - ip.wb_start_angle);
                    }
                }
            }
            ip.wb_last = (x, y);
            let now = now_ms();
            if now - ip.wb_redraw_at >= 20 {
                ip.wb_redraw_at = now;
                if gpu_board {
                    if let Some(r) = old_overlay.into_iter().chain(ui::coord_overlay_dirty(app)).reduce(|a, b| {
                        let x = a.x.min(b.x); let y = a.y.min(b.y);
                        R { x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y }
                    }) {
                        rt.redraw(app, r.with_paint_margin());
                    }
                } else {
                    rt.redraw_full(app);
                }
            }
            return;
        }
        if ip.wb_lasso {
            if let Some(start) = ip.wb_sel_start {
                app.lasso = marquee_points(start, (x as f32, y as f32));
            }
            let new = lasso_rect(&app.lasso);
            let dirty = union_rect(ip.wb_lasso_rect, new);
            let now = now_ms();
            if now - ip.wb_redraw_at >= 16 {
                ip.wb_redraw_at = now;
                if let Some(r) = dirty { rt.redraw(app, r); }
                ip.wb_lasso_rect = new;
            }
            return;
        }
        if let Some(offset) = ip.wb_sel_drag {
            selection::move_to_pointer(app, offset, x, y);
            let new = floating_rect(app);
            let dirty = union_rect(ip.wb_sel_rect, new);
            let now = now_ms();
            if now - ip.wb_redraw_at >= 16 {
                ip.wb_redraw_at = now;
                if let Some(r) = dirty { rt.redraw(app, r); }
                ip.wb_sel_rect = new;
            }
            return;
        }
    }
    if let Some(hit)=ip.picker_drag {
        settings_panel::picker_drag(app,hit,x,y);
        rt.redraw(app,settings_panel::picker_rect(app));
        return;
    }
    if let Some((start, initial, moved))=ip.panel_scroll {
        if moved || (y-start).abs()>9 {
            ip.panel_scroll=Some((start,initial,true));
            ip.pending_ui=None;
            app.press=None;
            let mut changed = false;
            if app.process_block_open {
                let max=ui::process_rows(app).len().saturating_sub(ui::process_visible_rows(app));
                let next=(initial as i64+(start-y) as i64/52).clamp(0,max as i64) as usize;
                if next != app.process_scroll {
                    app.process_scroll=next;
                    app.settings_ui.process_scroll_at = 0;
                    changed = true;
                }
            } else if app.show_diag {
                let pages=settings_panel::inspector_lines(app,&rt.fonts).len().div_ceil(settings_panel::inspector_page_size(app)).max(1);
                let next=(initial as i64+(start-y) as i64/72).clamp(0,pages as i64-1) as usize;
                if next != app.settings_ui.inspector_page {
                    app.settings_ui.inspector_page=next;
                    app.settings_ui.inspector_page_at = 0;
                    changed = true;
                }
            } else if app.settings_open {
                let max=ui::settings_layout(app).pages.saturating_sub(1);
                let next=(initial as i64+(start-y) as i64/72).clamp(0,max as i64) as usize;
                if next != app.settings_page {
                    app.settings_page=next;
                    changed = true;
                }
            }
            if changed {
                if app.process_block_open { rt.redraw(app, ui::process_block_rect(app)); }
                else if app.show_diag { rt.redraw(app, ui::diag_rect(app)); }
                else { rt.redraw(app, ui::settings_rect(app)); }
            }
            return;
        }
    }
    if app.page_picker.as_ref().is_some_and(|p| p.dragging()) {
        if let Some(picker) = app.page_picker.as_mut() { picker.motion(y, Instant::now()); }
        rt.redraw(app, ui::page_picker_rect(app));
        return;
    }
    // On short displays a vertical swipe on an action scrolls the rail. It
    // owns the release even when it ends on Clear, Next, or the canvas.
    if let Some((start_x, start_y)) = ip.sidebar_swipe_start {
        let dy = start_y.abs_diff(y);
        if (x, y) != (-1, -1) && dy >= 8 && dy >= start_x.abs_diff(x) {
            let side = match ip.pending_ui {
                Some(ui::Control::Sidebar(_, side) | ui::Control::PageCount(side)) => Some(side),
                _ => None,
            };
            let still_visible = !app.collapsed && app.sb_height() > app.screen_h
                && !app.avoid_active && !app.settings_open && !app.settings_ui.modal()
                && !app.process_block_open && !app.show_diag && !app.confirm_quit && !app.show_input_group_prompt;
            if let Some(right) = side.filter(|_| still_visible) {
                ip.pending_ui = None;
                app.press = None;
                close_all_popups(rt, app);
                ip.dragging = true;
                ip.moved = true;
                ip.collapse_press = false;
                ip.drag_mouse_y0 = start_y;
                ip.drag_start_y = app.sidebar_y(app.sb_height());
                set_sidebar_drag_feedback(rt, app, Some(ui::SidebarDragFeedback { right }));
            }
            ip.sidebar_swipe_start = None;
        }
    }
    // Moving an idle mouse has no visual effect. Only an active press reacts.
    if let Some(control) = ip.pending_ui {
        let active = if let Some((button, right)) = control.tool_segment() {
            let hit = ui::tool_track_hit(app, right, x, y);
            if app.tool_selector.motion(y, hit) {
                redraw_tool_tracks(rt, app);
            }
            hit.is_some_and(|(target, _)| target == button || app.tool_selector.dragged() == Some(true))
        } else {
            ui::control_enabled(app, control) && ui::control_at(app, x, y) == Some(control)
        };
        if let Some(press) = app.press.as_mut() {
            if press.active != active {
                press.active = active;
                rt.redraw_press(app, control);
            }
        }
        return;
    }
    // 设置面板滑条拖动：只重绘设置面板区域（约 5ms，而非整屏 ~58ms）
    if let Some(id) = ip.slider {
        if let Some(def) = ui::settings_sliders(app).into_iter().find(|s| s.id == id) {
            let old_sidebars = [ui::sidebar_input_rect(app, false), ui::sidebar_input_rect(app, true)];
            apply_slider(app, id, def.value_at(x));
            rt.redraw(app, ui::settings_rect(app));
            // 透明度/大小会改变侧栏本身，需一并重绘两侧栏
            if matches!(id, ui::SliderId::Alpha | ui::SliderId::Scale | ui::SliderId::Position) {
                for old in old_sidebars { rt.redraw(app, old); }
                for right in [false, true] {
                    rt.redraw(app, ui::sidebar_rect(app, right));
                }
            }
        }
        return;
    }
    if ip.dragging {
        let dy = y - ip.drag_mouse_y0;
        if !ip.moved && dy.abs() <= 4 {
            return;
        }
        ip.moved = true;
        let h = if app.collapsed {
            app.collapsed_h()
        } else {
            app.sb_height()
        };
        let old_y = app.sidebar_y(h);
        let new_y = app.move_sidebar_to(ip.drag_start_y + dy, h);
        // Rebase at each sample, including a clamped edge. Reversing direction
        // must move immediately rather than requiring the pointer to retrace
        // the distance it travelled past the screen boundary.
        ip.drag_start_y = new_y;
        ip.drag_mouse_y0 = y;
        if new_y == old_y {
            return;
        }
        // 只重绘左右两条侧栏窄条（新旧位置并集），不整屏也不整宽
        let sbw = app.sb_width();
        let y0 = (old_y.min(new_y) - 8).max(0);
        let y1 = ((old_y.max(new_y) + h) + 8).min(app.screen_h);
        let hh = (y1 - y0).max(1);
        for right in [false, true] {
            let sbx = if right {
                app.sb_x_right()
            } else {
                app.sb_x_left()
            };
            rt.redraw(
                app,
                R {
                    x: sbx - 8,
                    y: y0,
                    w: sbw + 16,
                    h: hh,
                },
            );
        }
        // Keep the original input target alive until release. X11/layer-shell
        // retain their implicit grab; GNOME holds an explicit Clutter grab.
        return;
    }
    if !app.is_drawing || app.mode == 0 {
        return;
    }
    let cur = (x, y);
    let erase = app.mode == 2;
    let w = if erase {
        app.eraser_width()
    } else {
        app.timed_pen_width()
    };
    let prev = app.last_pt;
    let prev_w = app.last_pen_w;
    update_stroke_contacts(rt, app, |app| {
        app.last_pt = cur;
        app.last_pen_w = w;
    });
    if over_fixed_ui(app, x, y) {
        ip.stroke_skipped = true;
        return;
    }
    update_pen_preview(rt, app, Some(cur), false);
    if ip.stroke_skipped {
        // 从弹窗或白板底栏出来后重新起笔，避免跨过控件连线。
        ip.stroke_skipped = false;
        if erase {
            paint::stroke_segment(app, cur, cur, true, w);
        } else {
            paint::stroke_tapered(app, cur, cur, w, w);
        }
        rt.redraw(
            app,
            R {
                x: cur.0 - w,
                y: cur.1 - w,
                w: w * 2,
                h: w * 2,
            },
        );
        return;
    }
    if erase {
        paint::stroke_segment(app, prev, cur, true, w);
    } else {
        // 增量绘制本段（前一宽度→当前宽度），O(1)，不再重建整条笔迹
        paint::stroke_tapered(app, prev, cur, prev_w, w);
    }
    let x1 = prev.0.min(cur.0) - w;
    let y1 = prev.1.min(cur.1) - w;
    let x2 = prev.0.max(cur.0) + w;
    let y2 = prev.1.max(cur.1) + w;
    rt.redraw(
        app,
        R {
            x: x1,
            y: y1,
            w: x2 - x1,
            h: y2 - y1,
        },
    );
}

pub fn on_release(rt: &Rt, app: &mut App, ip: &mut Ip, wps: Option<&WpsBridge>, x: i32, y: i32, button: u8) {
    if button == 1 && (ip.dragging || matches!(ip.pending_ui, Some(ui::Control::Sidebar(..) | ui::Control::PageCount(_)))) {
        wake_toolbar(rt, app);
    }
    if button == 4 || button == 5 { return; }
    if button != 1 && (ip.panel_scroll.is_some() || ip.picker_drag.is_some()) { return; }
    if ip.picker_drag.take().is_some() { app.press=None; rt.redraw_full(app); return; }
    if ip.panel_scroll.take().is_some_and(|(_,_,moved)|moved) { ip.pending_ui=None; app.press=None; rt.redraw_full(app); return; }
    if app.whiteboard {
        if (ip.wb_lasso || ip.wb_sel_drag.is_some()) && button != 1 { return; }
        if ip.wb_lasso {
            ip.wb_lasso = false;
            if let Some(start) = ip.wb_sel_start.take() {
                app.lasso = marquee_points(start, (x as f32, y as f32));
            }
            let lasso = app.lasso.clone();
            let final_rect = lasso_rect(&lasso);
            app.floating = crate::selection::lift(app, &lasso);
            app.lasso.clear();
            app.select_mode = app.floating.is_none();
            app.selection_missed = app.select_mode;
            let mut dirty = union_rect(ip.wb_lasso_rect.take(), final_rect);
            dirty = union_rect(dirty, Some(ui::whiteboard_bar_rect(app)));
            dirty = union_rect(dirty, Some(ui::selection_bar_rect(app)));
            if app.floating.is_some() {
                dirty = union_rect(dirty, floating_rect(app));
            }
            apply_input_shape(rt, app);
            match dirty {
                Some(r) => rt.redraw(app, r),
                None => rt.redraw_full(app),
            }
            return;
        }
        if let Some((page, owner, before)) = ip.wb_before {
            if button != owner { return; }
            if page == app.current_slide && app.coord.is_some_and(|g| g.editing) {
                // Some touch backends deliver the last position only on release.
                on_motion(rt, app, ip, x, y);
                app.record_coord_change(Some(before));
            }
            ip.wb_before = None;
            ip.wb_slider = None;
            ip.wb_handle = None;
            apply_input_shape(rt, app);
            rt.redraw_full(app);
            return;
        }
        if let Some(offset) = ip.wb_sel_drag.take() {
            selection::move_to_pointer(app, offset, x, y);
            let dirty = union_rect(ip.wb_sel_rect.take(), floating_rect(app));
            match dirty {
                Some(r) => rt.redraw(app, r),
                None => rt.redraw_full(app),
            }
            return;
        }
    }
    if app.page_picker.as_ref().is_some_and(|p| p.dragging()) {
        if button != 1 { return; }
        let r = ui::page_picker_control_rect(app, ui::PagePickerHit::Wheel);
        if let Some(picker) = app.page_picker.as_mut() { picker.release(y, r.y + r.h / 2, Instant::now()); }
        rt.redraw(app, ui::page_picker_rect(app));
        return;
    }
    if button != 1 && (ip.pending_ui.is_some() || ip.slider.is_some() || ip.dragging) { return; }
    if ip.sidebar_swipe_start.is_some() {
        on_motion(rt, app, ip, x, y);
        ip.sidebar_swipe_start = None;
    }
    if let Some(control) = ip.pending_ui.take() {
        let activate = if let Some((start, right)) = control.tool_segment() {
            let hit = ui::tool_track_hit(app, right, x, y);
            // A compositor may deliver the final coordinates only on release.
            app.tool_selector.motion(y, hit);
            match app.tool_selector.dragged() {
                Some(true) => {
                    if let Some(press) = app.press.as_mut() {
                        press.active = hit.is_some();
                        press.release();
                    }
                    if let Some((target, _)) = hit.filter(|(b, _)| b.tool_mode() != Some(app.mode)) {
                        app.popup_on_right = right;
                        handle_btn(rt, app, wps, target, right);
                    } else {
                        app.set_tool_mode(app.mode);
                    }
                    redraw_tool_tracks(rt, app);
                    return;
                }
                Some(false) => {
                    app.tool_selector.cancel_press();
                    hit.is_some_and(|(button, _)| button == start)
                }
                None => false, // A mode change or input cancellation invalidated this pointer.
            }
        } else {
            ui::control_enabled(app, control) && ui::control_at(app, x, y) == Some(control)
        };
        if let Some(press) = app.press.as_mut() {
            press.active = activate;
            press.release();
            // A quick tap can close the picker before the first pressed frame.
            // Carry the release highlight over to the same side's page counter.
            if activate && control == ui::Control::PagePicker(ui::PagePickerHit::Thumb) {
                press.control = ui::Control::PageCount(app.popup_on_right);
            }
        }
        if activate {
            if let Some((button, right)) = control.tool_segment() {
                let was_folded = !app.drawing_tools.expanded();
                app.popup_on_right = right;
                handle_btn(rt, app, wps, button, right);
                // At the bottom edge the drawer grows upwards past the first tap.
                if was_folded && app.opening_sidebar_shift() != 0 {
                    app.tool_selector.remember_opening_tap(button, right, x, y);
                }
            } else {
                activate_press(rt, app, ip, wps, x, y, 1);
            }
        }
        rt.redraw_press(app, control);
        return;
    }
    if ip.slider.is_some() {
        ip.slider = None;
        if let Some(press) = app.press.as_mut() { press.release(); }
        app::save_settings(app);
        apply_input_shape(rt, app);
        rt.redraw_full(app);
    }
    if app.is_drawing {
        if app.pen_preview.is_some() {
            if button != 1 { return; }
            let end = (!ip.stroke_skipped && !over_fixed_ui(app, x, y)).then_some((x, y));
            update_pen_preview(rt, app, end, true);
        }
        update_stroke_contacts(rt, app, |app| app.is_drawing = false);
        paint::commit_stroke(app);
        let w = if app.mode == 2 {
            app.eraser_width()
        } else {
            app.pen_width()
        };
        let (px, py) = app.last_pt;
        rt.redraw(
            app,
            R {
                x: px - w,
                y: py - w,
                w: w * 2,
                h: w * 2,
            },
        );
    }
    if ip.dragging {
        // Include the release position even if its final motion was coalesced.
        on_motion(rt, app, ip, x, y);
        let released_inside = app.sidebar_drag.is_some_and(
            |drag| ui::sidebar_rect(app, drag.right).contains(x, y));
        ip.dragging = false;
        set_sidebar_drag_feedback(rt, app, None);
        if ip.collapse_press && !ip.moved && released_inside {
            toggle_collapse(rt, app);
        } else if ip.moved {
            // 拖动结束：按新位置更新输入区域
            apply_input_shape(rt, app);
        }
    }
}

fn reset_input(app: &mut App, ip: &mut Ip) {
    if let Some((page, _, before)) = ip.wb_before {
        if app.whiteboard && page == app.current_slide && app.coord.is_some_and(|g| g.editing) {
            app.coord = Some(before);
            app.save_coord_page();
        }
    }
    if ip.wb_lasso { app.lasso.clear(); }
    if let Some(picker) = app.page_picker.as_mut() { picker.cancel_drag(); }
    if app.is_drawing { paint::commit_stroke(app); }
    app.is_drawing = false;
    app.reset_palm_gesture();
    app.touch_frame_contacts = 0;
    app.press = None;
    app.sidebar_drag = None;
    app.tool_selector.cancel_press();
    // Device capabilities outlive the gesture being cancelled.
    *ip = Ip { evdev_touch: ip.evdev_touch, ignore_core_pointer: ip.ignore_core_pointer,
        last_touch_ms: ip.last_touch_ms, ..Ip::default() };
}

pub fn cancel_input(rt: &Rt, app: &mut App, ip: &mut Ip) {
    reset_input(app, ip);
    apply_input_shape(rt, app);
    rt.redraw_full(app);
}

/// 触摸事件（X11 与 Wayland 共用）
pub fn handle_touch(
    rt: &Rt,
    app: &mut App,
    ip: &mut Ip,
    wps: Option<&WpsBridge>,
    id: i32,
    x: i32,
    y: i32,
    kind: TouchKind,
    diameter: f64,
) {
    handle_contact(rt, app, ip, wps, id, x, y, kind, diameter, false);
}

/// Backends with explicit stylus identification use the pointer tolerance
/// while preserving touch ownership and palm detection.
pub fn handle_contact(
    rt: &Rt, app: &mut App, ip: &mut Ip, wps: Option<&WpsBridge>,
    id: i32, x: i32, y: i32, kind: TouchKind, diameter: f64, stylus: bool,
) {
    ip.last_touch_ms = now_ms();
    // A page/tool switch can discard the preview while the finger is still
    // down. Its remaining updates must not start a new stroke on the next page.
    if app.cancelled_pen_touch == Some(id) {
        if kind == TouchKind::Update { return; }
        app.cancelled_pen_touch = None;
    }
    if kind != TouchKind::End {
        ip.last_touch_pos = (x, y);
    }
    if app.launch.active() {
        // A finger held through the intro remains ignored until its own End;
        // it must not become a drawing stroke when the toolbar becomes ready.
        match kind {
            TouchKind::Begin => { ip.touch_ids.insert(id); ip.touch_over_ui.insert(id, true); }
            TouchKind::End => { ip.touch_ids.remove(&id); ip.touch_over_ui.remove(&id); ip.touch_shape.remove(&id); }
            TouchKind::Update => (),
        }
        return;
    }
    let wants_touch = app.launch.active() || app.whiteboard || app.mode != 0
        || app.settings_open || app.process_block_open || app.settings_ui.modal() || app.confirm_quit || app.show_diag || app.show_input_group_prompt
        || dismiss_capture(app) || over_ui(app, x, y);
    match kind {
        TouchKind::Begin => {
            if !wants_touch { return; }
            if dismiss_capture(app) && !over_ui(app, x, y) {
                close_all_popups(rt, app);
                rt.redraw_full(app);
                return;
            }
            ip.touch_ids.insert(id);
            // The whiteboard cursor/edit/select/lasso states need the pointer
            // path; the palm-gesture engine would otherwise draw a stroke.
            let whiteboard_pointer = app.whiteboard && (app.mode == 0 || app.select_mode
                || app.floating.is_some() || app.conic_menu.is_some() || app.settings_ui.editor.is_some()
                || app.coord.as_ref().is_some_and(|coord| coord.editing));
            if over_ui(app, x, y) || whiteboard_pointer || ip.ui_touch.is_some() {
                ip.touch_over_ui.insert(id, true);
                // 先清掉陈旧拖动状态，再交给 on_press：命中侧栏空白会置 dragging=true，
                // 命中按钮/滑条则不会，从而保留触屏拖动侧边栏的能力。
                // Only the first finger owns a control; other fingers cannot
                // toggle it twice or release somebody else's slider.
                if ip.touch_ids.len() == 1 && ip.pending_ui.is_none() && !app.is_drawing {
                    ip.ui_touch = Some(id);
                    ip.dragging = false;
                    set_sidebar_drag_feedback(rt, app, None);
                    on_press(rt, app, ip, wps, x, y, 1);
                }
                return;
            }
            ip.touch_over_ui.insert(id, false);
            if app.pen_popup_visible && app.mode == 1 && !app.is_drawing && app.t_prev_pos.is_empty()
                && diameter < app.large_touch_threshold {
                app.pen_preview = paint::PenPreview::new(app, (x, y), Some(id), stylus);
            } else if app.is_drawing {
                paint::confirm_pen_preview(app);
            }
            close_all_popups(rt, app);
        }
        TouchKind::Update => {
            if ip.rejected_touch.contains(&id) { return; }
            if !ip.touch_ids.contains(&id) { return; }
            if ip.ui_touch == Some(id) {
                on_motion(rt, app, ip, x, y);
                return;
            }
            if ip.touch_over_ui.get(&id).copied().unwrap_or(false) {
                return;
            }
            if over_fixed_ui(app, x, y) {
                let dirty = app.pen_preview.take().map(|p| p.bounds);
                update_stroke_contacts(rt, app, App::reset_palm_gesture);
                if let Some(r) = dirty { rt.redraw(app, r); }
                return;
            }
            if app.pen_preview.as_ref().is_some_and(|p| p.touch == Some(id)) && diameter < app.large_touch_threshold {
                update_pen_preview(rt, app, Some((x, y)), false);
            }
        }
        TouchKind::End => {
            if ip.rejected_touch.remove(&id) { return; }
            if !ip.touch_ids.contains(&id) { return; }
            ip.touch_ids.remove(&id);
            let over = ip.touch_over_ui.remove(&id).unwrap_or(false);
            if over {
                if ip.ui_touch == Some(id) {
                    ip.ui_touch = None;
                    on_release(rt, app, ip, wps, x, y, 1);
                }
                return;
            }
            if app.pen_preview.as_ref().is_some_and(|p| p.touch == Some(id)) {
                let end = (!over_fixed_ui(app, x, y)).then_some((x, y));
                update_pen_preview(rt, app, end, true);
            }
        }
    }
    let diameter = if kind == TouchKind::End { 0.0 } else { diameter };
    update_stroke_contacts(rt, app, |app| {
        if let Some(r) = gesture::touch_event(app, id, x, y, kind, diameter) {
            rt.redraw(app, r);
        }
    });
}

pub struct Timers {
    undo_available: bool,
    last_wps: Instant,
    unlinked_wps_fullscreen: bool,
    last_foreground: Instant,
    last_avoid: Instant,
    foreground: Option<bool>,
}

impl Timers {
    pub fn new() -> Self {
        Timers {
            undo_available: false,
            last_wps: Instant::now() - Duration::from_secs(10),
            unlinked_wps_fullscreen: false,
            last_foreground: Instant::now() - Duration::from_secs(10),
            last_avoid: Instant::now() - Duration::from_secs(10),
            foreground: None,
        }
    }
}

/// 与具体后端无关的周期性任务：WPS 桥/事件/心跳/全屏检测、白板提示、侧栏动画
pub fn tick(
    rt: &Rt,
    app: &mut App,
    ip: &mut Ip,
    wps_bridge: &mut Option<WpsBridge>,
    t: &mut Timers,
    system_dark: bool,
) {
    #[cfg(unix)]
    settings_window::poll(rt, app, ip, wps_bridge.as_ref());
    let update = poll_wps(app.wps_debug, app.whiteboard, app.wps_test_mode, wps_bridge);
    tick_shared(rt, app, ip, wps_bridge.as_ref(), &update, t, system_dark);
    resolve_drawing_tools_auto_update(rt, app);
}

pub fn set_drawing_tools_expanded(rt: &Rt, app: &mut App, expanded: bool) {
    let layout = toolbar::DrawerLayout::for_page(expanded, app.can_restore_cleared());
    if app.drawing_tools.layout() == layout { return; }
    close_all_popups(rt, app);
    app.drawing_tools.set_layout_at(layout, Instant::now());
    apply_input_shape(rt, app);
    for right in [false, true] { rt.redraw(app, ui::sidebar_transition_rect(app, right)); }
}

pub fn resolve_drawing_tools_auto_update(rt: &Rt, app: &mut App) {
    resolve_drawing_tools_at(rt, app, Instant::now());
}

fn resolve_drawing_tools_at(rt: &Rt, app: &mut App, now: Instant) {
    if app.waiting_for_drawer(now) { return; }
    let Some(update) = app.drawing_tools.take_auto_update() else { return };
    let Some(has_ink) = app.drawing_tools_auto_state() else { return };
    if let Some(expanded) = update.expanded_for(has_ink) {
        set_drawing_tools_expanded(rt, app, expanded);
    }
    // input 组授权结果同步到界面
    let igs = INPUT_GROUP_STATE.load(std::sync::atomic::Ordering::Relaxed);
    if igs != app.input_group_state {
        app.input_group_state = igs;
        if app.show_input_group_prompt {
            rt.redraw(app, ui::input_group_prompt_rect(app));
        }
    }
}

pub struct WpsUpdate {
    connected: bool,
    events: Vec<WpsEvent>,
}

pub fn begin_launch(rt: &Rt, app: &mut App) -> bool {
    if std::env::var_os("SIDERA_NO_SPLASH").is_some() { return false; }
    // The startup card reports the physical display size. On Wayland the
    // logical size is the scaled surface size, which looked wrong on HiDPI.
    let physical_w = (app.screen_w as f64 * app.scale).round() as i32;
    let physical_h = (app.screen_h as f64 * app.scale).round() as i32;
    app.launch = launch::Launch::begin(
        format!("{} · {} × {}", rt.backend.description(), physical_w, physical_h),
        !rt.fonts.list.is_empty() && rt.icon_big.is_some(), app.hotkey_ok, Instant::now());
    true
}

fn tick_launch(rt: &Rt, app: &mut App, bridge: Option<&WpsBridge>, connected: bool) {
    if !app.launch.active() { return; }
    let now = Instant::now();
    let old_alpha = app.launch.panel_alpha();
    let old_reveal = app.launch.reveal();
    let link = if !app.wps_debug { launch::LinkState::Disabled }
        else if connected { launch::LinkState::Connected }
        else if bridge.is_some() { launch::LinkState::Waiting }
        else { launch::LinkState::Unavailable };
    // poll_wps has completed a real service setup attempt before this call.
    let report_changed = app.launch.report_link(link, now);
    let frame_changed = app.launch.advance_at(now);
    // A presentation can add a page counter while the startup card is up.
    // Sample the final height once, before either toolbar is visible.
    if old_reveal == 0.0 && app.launch.reveal() > 0.0 { app.align_sidebar(); }
    let card = ui::launch_rect(app);
    if old_alpha != app.launch.panel_alpha() { rt.redraw(app, card); }
    else if (report_changed || frame_changed) && old_alpha > 0.0 {
        rt.redraw(app, splash_paint::activity_bounds(card));
    }
    if old_reveal != app.launch.reveal() {
        for right in [false, true] { rt.redraw(app, ui::sidebar_transition_rect(app, right)); }
    }
    if (old_alpha > 0.0) != (app.launch.panel_alpha() > 0.0)
        || (old_reveal > 0.0) != (app.launch.reveal() > 0.0) || !app.launch.active() {
        apply_input_shape(rt, app);
    }
}

pub fn poll_wps(enabled: bool, whiteboard: bool, test_mode: bool, wps_bridge: &mut Option<WpsBridge>) -> WpsUpdate {
    // 静止触点没有 Motion 事件，不按闲置时长猜测已经抬手。
    // 取消、设备移除和输出移除由后端明确调用 cancel_input。
    // WPS 桥存在性与设置同步
    if enabled && wps_bridge.is_none() {
        *wps_bridge = WpsBridge::start();
    } else if !enabled && wps_bridge.is_some() {
        *wps_bridge = None;
    }
    if let Some(w) = wps_bridge.as_ref() {
        w.set_whiteboard(whiteboard);
        w.set_test_mode(test_mode);
        w.tick();
        WpsUpdate { connected: w.connected(), events: w.take_events() }
    } else {
        WpsUpdate { connected: false, events: Vec::new() }
    }
}

/// Ctrl+P from evdev: toggle Sidera and ask the add-in to reset WPS to its
/// presentation arrow pointer. Manual WPS pen clicks never take this path.
#[cfg(unix)]
fn handle_pen_shortcut(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    if app.launch.active() || app.whiteboard || app.settings_open
        || app.settings_ui.modal() || app.confirm_quit || app.show_diag
        || app.settings_ui.editor.is_some()
    {
        return;
    }
    if let Some(w) = wps {
        let _ = w.enqueue("CURSOR");
    }
    if app.mode == 1 {
        switch_to_cursor(rt, app);
    } else {
        switch_to_draw(rt, app, 1);
    }
}

fn load_thumbnail(path: &str) -> Option<tiny_skia::Pixmap> {
    let root = std::env::temp_dir().join("sidera-thumbs");
    let file = std::path::Path::new(path);
    if !file.starts_with(&root) { return None; }
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 { return None; }
    let image = image::open(file).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    for (dst, src) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(image.pixels()) {
        let a = u32::from(src[3]);
        let premul = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
        *dst = [premul(src[0]), premul(src[1]), premul(src[2]), src[3]];
    }
    Some(pm)
}

/// Ask the WPS add-in to export the selected page as a small PNG. Only the
/// page picker uses thumbnails; the file is read, decoded and deleted.
fn tick_thumbnails(rt: &Rt, app: &mut App, wps: Option<&WpsBridge>) {
    let now = now_ms();
    if let Some(w) = wps.filter(|_| app.thumb_waiting.is_some()) {
        let (ok, failed) = {
            let mut state = w.shared.lock().unwrap();
            let result = (state.thumb_ok, state.thumb_failed);
            state.thumb_ok = 0;
            state.thumb_failed = 0;
            result
        };
        if ok > 0 || failed > 0 {
            if let Some((epoch, page, path)) = app.thumb_waiting.take() {
                let mut loaded = false;
                if ok > 0 {
                    if let Some(pm) = load_thumbnail(&path) {
                        if app.thumbs.len() >= 24 { app.thumbs.clear(); }
                        app.thumbs.insert((epoch, page), pm);
                        loaded = true;
                    }
                }
                let _ = std::fs::remove_file(&path);
                if failed > 0 || (ok > 0 && !loaded) { app.thumb_target_at = now + 3000; }
                if app.page_preview_enabled() && app.page_picker.is_some() { rt.redraw(app, ui::page_picker_rect(app)); }
            }
        }
    }
    if let Some((_, _, path)) = &app.thumb_waiting {
        if now - app.thumb_target_at > 3000 {
            let path = path.clone();
            app.thumb_waiting = None;
            let _ = std::fs::remove_file(path);
            app.thumb_target_at = now + 3000;
        }
    }
    if !app.page_preview_enabled() || app.thumb_waiting.is_some() { return; }
    let Some(picker) = app.page_picker.as_ref() else { return };
    let page_picker::Source::Wps(epoch) = picker.source else { return };
    let page = picker.selected();
    if picker.dragging() { return; }
    // With the page cache on, prefetch the neighbouring thumbnails while the
    // picker is open; otherwise only the selected page.
    let radius = if app.preview_cache_enabled { app.preview_cache_pages.clamp(1, 5) } else { 0 };
    let mut wanted: Vec<i32> = (page - radius..=page + radius)
        .filter(|p| *p >= 1 && *p <= picker.total)
        .filter(|p| !app.thumbs.contains_key(&(epoch, *p)))
        .collect();
    wanted.sort_by_key(|p| (p - page).abs());
    let Some(target) = wanted.first().copied() else { return };
    let key = (epoch, target);
    if app.thumb_target != Some(key) {
        app.thumb_target = Some(key);
        app.thumb_target_at = now;
    }
    if now - app.thumb_target_at < 160 { return; }
    if now < app.thumb_target_at { return; }
    let Some(w) = wps else { return; };
    let dir = std::env::temp_dir().join("sidera-thumbs");
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let path = dir.join(format!("{}-{}-{}.png", std::process::id(), epoch, target));
    if w.enqueue(&format!("THUMB {target} {}", path.display())) {
        app.thumb_waiting = Some((epoch, target, path.to_string_lossy().into_owned()));
    }
}

fn redraw_toolbar_opacity(rt: &Rt, app: &App) {
    for right in [false, true] {
        rt.redraw_overlay(app, ui::sidebar_input_rect(app, right).with_paint_margin());
    }
}

fn wake_toolbar(rt: &Rt, app: &mut App) {
    if app.presentation_fade.reset() { redraw_toolbar_opacity(rt, app); }
}

fn wake_toolbar_at(rt: &Rt, app: &mut App, x: i32, y: i32) {
    if app.fade_toolbar_during_show && over_sidebar(app, x, y) {
        wake_toolbar(rt, app);
    }
}

fn tick_toolbar_fade(rt: &Rt, app: &mut App, ip: &Ip, showing: bool, now: Instant) {
    let eligible = showing && app.toolbar_can_fade()
        && !ip.dragging && ip.pending_ui.is_none() && ip.ui_touch.is_none();
    if app.presentation_fade.advance_at(eligible, now) { redraw_toolbar_opacity(rt, app); }
}

pub fn tick_shared(rt: &Rt, app: &mut App, ip: &mut Ip,
    wps_bridge: Option<&WpsBridge>, update: &WpsUpdate, t: &mut Timers, system_dark: bool) {
    update_pen_preview(rt, app, None, false);
    // WPS presentation is reported by the add-in on Wayland (where there is
    // no X11 fullscreen state) and by fullscreen detection on X11/Windows.
    let presenting = app.wps_fullscreen || wps_bridge.is_some_and(|w| w.showing());
    if presenting != app.pen_hotkey_grabbed {
        // X11/XWayland grab the key before WPS sees it; native Wayland and
        // Windows implement their own mechanism (or use the bridge reset).
        // Keeping the X11 grab also protects presentations when the add-in is
        // not connected, so WPS never enters its own pen mode.
        rt.backend.set_pen_hotkey(presenting);
        app.pen_hotkey_grabbed = presenting;
    }
    #[cfg(unix)]
    if keyboard_evdev::take_pen_shortcut() && presenting {
        handle_pen_shortcut(rt, app, wps_bridge);
    }
    if app.update_system_theme(system_dark) {
        rt.redraw_preferences(app, app.previewing_sidebars());
    }
    let now=now_ms();
    if app.toolbar_ripple.advance(now) {
        redraw_toolbar_ripple(rt, app);
    }
    if app.settings_ui.ripple.advance(now) && app.preferences_visible() {
        redraw_settings_ripple(rt, app);
    }
    if app.settings_ui.animating() && now-app.settings_ui.last_frame>=16 {
        app.settings_ui.last_frame=now;
        if app.settings_ui.window_size().is_some() {
            // A modal fade changes only its own window. A theme fade also
            // changes the sidebar samples on the Appearance tab.
            rt.redraw_preferences(app, app.previewing_sidebars() && app.settings_ui.theme_from.is_some());
        } else if app.settings_ui.theme_from.is_some() || app.settings_ui.modal() {
            rt.redraw_full(app);
        } else {
            for (visible,r) in [(app.settings_open,ui::settings_rect(app)),
                (app.process_block_open,ui::process_block_rect(app)),
                (app.show_diag,ui::diag_rect(app)),(app.confirm_quit,ui::confirm_rect(app))] {
                if visible { rt.redraw(app,R {x:r.x-12,y:r.y-12,w:r.w+24,h:r.h+24}); }
            }
        }
    }
    if app.settings_ui.closing_at>0 && now-app.settings_ui.closing_at>=120 {
        #[cfg(unix)]
        {
            settings_window::close(rt, app, ip);
            app.settings_ui.closing_at=0;
            app.settings_open=false;
            apply_input_shape(rt,app);
            rt.redraw_full(app);
        }
        #[cfg(windows)]
        if app.settings_ui.window_size().is_none() {
            // The fallback in-canvas panel closes here; a native Windows
            // settings window is closed by the platform loop.
            app.settings_ui.closing_at=0;
            app.settings_open=false;
            apply_input_shape(rt,app);
            rt.redraw_full(app);
        }
    }
    if app.settings_ui.overlay_closing_at>0 && now-app.settings_ui.overlay_closing_at>=120 {
        app.settings_ui.overlay_closing_at=0;
        app.settings_ui.dialog=None;
        app.settings_ui.picker=None;
        ip.picker_drag=None;
        apply_input_shape(rt,app);
        rt.redraw_preferences(app, false);
    }
    if app.settings_ui.theme_from.is_some_and(|(_,start)|now-start>=220) {
        app.settings_ui.theme_from=None;
        app.launch.card.get_mut().take();
        rt.redraw_preferences(app, app.previewing_sidebars());
    }
    if app.settings_ui.toggle.is_some_and(|(_,_,start)|now-start>=180) {
        app.settings_ui.toggle=None;
        rt.redraw_preferences(app, false);
    }
    if app.settings_ui.toast_until>0 && now>=app.settings_ui.toast_until {
        app.settings_ui.toast_until=0;
        if app.settings_open {rt.redraw(app,ui::settings_rect(app));}
    }
    let launch_was_active = app.launch.active();
    tick_launch(rt, app, wps_bridge, update.connected);
    if launch_was_active && !app.launch.active() && app.classroom_timer_enabled {
        for right in [false, true] {
            if let Some(r) = ui::timer_panel_region(app, right) {
                rt.redraw(app, r.with_paint_margin());
            }
        }
        if let Some(r) = ui::timer_display_region(app) { rt.redraw(app, r.with_paint_margin()); }
    }
    tick_sidebar_countdown(rt, app, Instant::now());
    // Limit X11 round trips in the periodic repaint path. User actions also
    // check focus directly so they cannot use stale navigation availability.
    let was_visible = t.foreground != Some(false);
    if t.last_foreground.elapsed() >= Duration::from_millis(250) {
        t.last_foreground = Instant::now();
        t.foreground = rt.wps_foreground();
        let now_visible = t.foreground != Some(false);
        if now_visible != was_visible {
            if now_visible {
                diag_log::info("WPS 演示进入前台，恢复放映联动");
            } else {
                if let Some(bridge) = wps_bridge { bridge.discard_pending_navigation(); }
                diag_log::info("WPS 演示离开前台，暂停放映联动");
            }
        }
    }
    let wps_visible = t.foreground != Some(false);
    if update.connected || !wps_visible { t.unlinked_wps_fullscreen = false; }
    let jump_epoch = if app.wps_debug && wps_visible { wps_bridge.and_then(WpsBridge::jump_epoch) } else { None };
    let jump_changed = app.wps_can_jump != jump_epoch.is_some() || app.wps_deck_epoch != jump_epoch.unwrap_or(-1);
    app.wps_can_jump = jump_epoch.is_some();
    app.wps_deck_epoch = jump_epoch.unwrap_or(-1);
    let pages = if app.wps_debug && wps_visible {
        wps_bridge.map(WpsBridge::page_progress).unwrap_or((-1, -1))
    } else { (-1, -1) };
    let show_pages = app.whiteboard || (app.wps_debug && update.connected && (pages.0 > 0 || pages.1 > 0));
    let layout_changed = app.sidebar_page_visible() != show_pages;
    let old_sidebars = [ui::sidebar_input_rect(app, false), ui::sidebar_input_rect(app, true)];
    // Popups follow toolbar geometry. Close them using their old bounds before
    // changing the layout so no stale panel pixels or hit regions remain.
    if layout_changed { close_all_popups(rt, app); }
    if app.wps_connected != update.connected {
        app.wps_connected = update.connected;
        if app.settings_open { rt.redraw(app, ui::settings_rect(app)); }
    }

    if (app.wps_page_index, app.wps_page_total) != pages {
        (app.wps_page_index, app.wps_page_total) = pages;
        if !layout_changed && show_pages && !app.collapsed {
            for right in [false, true] { rt.redraw(app, ui::sidebar_page_rect(app, right)); }
        }
    }
    if jump_changed && app.sidebar_page_visible() && !app.collapsed {
        for right in [false, true] { rt.redraw(app, ui::sidebar_page_rect(app, right)); }
    }
    if app.page_picker.as_ref().is_some_and(|picker| {
        app.page_picker_context().is_none_or(|(_, total, source)| total != picker.total || source != picker.source)
    }) { close_all_popups(rt, app); }
    if app.page_picker.as_mut().is_some_and(|p| p.advance_at(Instant::now())) {
        rt.redraw(app, ui::page_picker_rect(app));
    }
    if layout_changed {
        for (i, right) in [false, true].into_iter().enumerate() {
            rt.redraw(app, old_sidebars[i]);
            rt.redraw(app, ui::sidebar_input_rect(app, right));
        }
        apply_input_shape(rt, app);
    }

    // WPS 事件（真实页号 / 放映开始）
    // 后台放映的开始/翻页事件不切换当前画布；结束事件仍处理，避免残留放映状态。
    {
        // Several WPS events can arrive in one tick (begin + position, or a
        // burst of page changes). Repaint the full canvas once at the end
        // instead of once per event.
        let mut repaint = false;
        for ev in update.events.iter().cloned() {
            if !wps_visible && !matches!(ev, WpsEvent::SlideshowEnd) {
                continue;
            }
            match ev {
                WpsEvent::SlideshowBegin(pos) => {
                    app.presentation_fade.reset();
                    app.clear_slide_pages();
                    app.wps_real_pos = pos;
                    if app.whiteboard {
                        app.saved_slide = pos;
                    } else {
                        app.current_slide = pos;
                    }
                    repaint = true;
                }
                WpsEvent::SlideshowEnd => {
                    t.unlinked_wps_fullscreen = false;
                    finish_presentation(rt, app);
                }
                WpsEvent::RealPos(pos) | WpsEvent::ToolbarPos(pos) => {
                    if app.whiteboard {
                        app.saved_slide = pos;
                        app.wps_real_pos = pos;
                        continue;
                    }
                    if app.current_slide == pos && app.wps_real_pos == pos { continue; }
                    let had_page = app.wps_real_pos > 0;
                    app.wps_real_pos = pos;
                    if had_page {
                        app.switch_page(pos);
                    } else {
                        app.current_slide = pos;
                        app.load_page(pos);
                    }
                    if matches!(ev, WpsEvent::ToolbarPos(_)) {
                        app.drawing_tools.defer_toolbar_turn_at(Instant::now());
                    }
                    repaint = true;
                }
            }
        }
        if repaint { rt.redraw_full(app); }
    }

    // The targeted EXIT is executed by the add-in. An older add-in ignores an
    // unknown command silently, so fall back to the physical key once the
    // deadline passes and the show is still running.
    if app.wps_exit_deadline > 0 {
        if !wps_bridge.is_some_and(|w| w.showing()) {
            app.wps_exit_deadline = 0;
        } else if now >= app.wps_exit_deadline {
            app.wps_exit_deadline = 0;
            rt.fake_key(Key::Escape);
        }
    }

    // Seewo Whiteboard 5 / Sapientia: collapse the sidebar and keep it closed
    // while either whiteboard window is visible; restoring is deliberate and immediate.
    if t.last_avoid.elapsed() >= Duration::from_millis(500) {
        t.last_avoid = Instant::now();
        let avoid = rt.backend.avoid_window_active();
        if avoid != app.avoid_active {
            app.avoid_active = avoid;
            if avoid {
                if !app.collapsed { collapse_sidebars(rt, app); }
                crate::diag_log::info("白板避让：已自动收起侧边栏");
            } else {
                if app.collapsed { expand_sidebars(rt, app); }
                crate::diag_log::info("白板避让：已恢复侧边栏");
            }
            apply_input_shape(rt, app);
            rt.redraw_full(app);
        }
    }

    // 全屏检测（1s；始终扫描，避免加载项连着但已退出放映时状态变陈旧）
    if t.last_wps.elapsed() >= Duration::from_millis(1000) {
        t.last_wps = Instant::now();
        let fs = rt.is_fullscreen();
        // Alt+Tab can change fullscreen before the periodic focus cache refreshes.
        let unlinked_wps_focused = !update.connected && (fs || t.unlinked_wps_fullscreen)
            && rt.wps_foreground() == Some(true);
        let unlinked_show_ended = !fs && t.unlinked_wps_fullscreen && unlinked_wps_focused;
        t.unlinked_wps_fullscreen = fs && unlinked_wps_focused;
        if fs != app.wps_fullscreen {
            app.wps_fullscreen = fs;
            if unlinked_show_ended {
                finish_presentation(rt, app);
            } else {
                if !app.whiteboard && !app.wps_debug { app.clear_slide_pages(); }
                rt.redraw_full(app);
            }
        }
        if app.mode == 0 && !app.settings_open {
            apply_input_shape(rt, app);
        }
    }

    let linked_show = app.wps_debug && wps_visible && wps_bridge.is_some_and(|w| w.showing());
    let at_start = linked_show && !app.whiteboard && wps_bridge.is_some_and(WpsBridge::at_show_start);
    if app.wps_at_show_start != at_start {
        app.wps_at_show_start = at_start;
        if !app.collapsed && !ui::sidebar_animating(app) {
            for right in [false, true] { rt.redraw_control(app, ui::Control::Sidebar(Btn::Prev, right)); }
        }
    }
    // Reconnecting to the same reported slide need not emit a new WPS event.
    // Reconcile the locally estimated page without filing its ink under an old page.
    if app.wps_debug && wps_visible && !app.whiteboard {
        if let Some(pos) = wps_bridge.and_then(WpsBridge::position_for_resync) {
            if app.current_slide != pos {
                app.switch_page(pos);
                rt.redraw_full(app);
            }
            app.wps_real_pos = pos;
        }
    }
    let navigation_ready = (!app.wps_debug || !update.connected || wps_visible)
        && navigation_route(linked_show, wps_bridge.is_some_and(|w| w.ready()),
            rt.backend.can_inject_keys_without_prompt()) != NavigationRoute::Unavailable;
    let action = if linked_show {
        ui::PresentationAction::End
    } else if app.wps_debug && wps_visible && (
        (!app.wps_test_mode && update.connected)
            || (app.wps_test_mode && wps_bridge.is_some_and(|w| w.start_available()))
    ) {
        ui::PresentationAction::Start
    } else {
        ui::PresentationAction::Escape
    };
    if app.wps_navigation_ready != navigation_ready {
        app.wps_navigation_ready = navigation_ready;
        rt.redraw_full(app);
    }
    let preview_changed = !app.whiteboard && (app.presentation_action == ui::PresentationAction::End)
        != (action == ui::PresentationAction::End);
    let old_picker = (preview_changed && app.page_picker.is_some()).then(|| ui::page_picker_rect(app));
    app.presentation_action = action;
    if let Some(old) = old_picker {
        rt.redraw(app, old.with_paint_margin());
        rt.redraw(app, ui::page_picker_rect(app).with_paint_margin());
        apply_input_shape(rt, app);
    }
    tick_thumbnails(rt, app, wps_bridge);
    let presentation_frame = Instant::now();
    if app.classroom_timer_enabled {
        let (timer_changed, cue) = app.classroom_timer.advance(presentation_frame);
        classroom_timer::play_sound(cue);
        if timer_changed {
            if let Some(r) = ui::timer_display_region(app) { rt.redraw(app, r.with_paint_margin()); }
            if app.classroom_timer.status == classroom_timer::Status::Finished {
                for right in [false, true] {
                    if let Some(r) = ui::timer_panel_region(app, right) { rt.redraw(app, r.with_paint_margin()); }
                }
            }
        }
    }
    if app.screenshot_feedback.advance_at(presentation_frame) && !app.collapsed {
        for right in [false, true] { rt.redraw_control(app, ui::Control::Sidebar(Btn::Screenshot, right)); }
    }
    tick_toolbar_fade(rt, app, ip, linked_show || t.unlinked_wps_fullscreen, presentation_frame);
    if app.tool_selector.advance_at(presentation_frame) && !ui::sidebar_animating(app) {
        redraw_tool_tracks(rt, app);
    }
    // Sample after all ink changes, including touch, delayed pen confirmation
    // and undo. The other sidebar buttons stay live throughout the transition.
    // Strokes normally dirty the canvas alone. Repaint both rails on the
    // first undoable change, even when the Restore layout stays the same.
    let undo_available = app.can_undo();
    let actions_changed = app.advance_restore_at(presentation_frame) || t.undo_available != undo_available;
    t.undo_available = undo_available;
    if actions_changed && app.drawing_tools.expanded()
        && !app.collapsed && !app.avoid_active && !ui::sidebar_animating(app) {
        for right in [false, true] {
            rt.redraw(app, ui::drawing_actions_rect(app, right).with_paint_margin());
        }
    }
    app.presentation_transition.set_action_at(action, presentation_frame);
    if app.presentation_transition.advance_at(presentation_frame)
        && !app.whiteboard && !ui::sidebar_animating(app) {
        // This visual transition does not change geometry, input regions or
        // click availability. Moving sidebars already repaint their full strip.
        for right in [false, true] {
            rt.redraw_control(app, ui::Control::Sidebar(Btn::Exit, right));
        }
    }

    if app.press.is_some_and(|p| p.expired()) {
        let old = app.press.take().unwrap();
        rt.redraw_press(app, old.control);
    }

    // 白板上限提示到点重绘
    if app.wb_limit_msg_until != 0 && now_ms() > app.wb_limit_msg_until {
        app.wb_limit_msg_until = 0;
        rt.redraw_full(app);
    }
    if app.log_cleared_until != 0 && now_ms() > app.log_cleared_until {
        app.log_cleared_until = 0;
        if app.settings_open {
            rt.redraw(app, ui::settings_rect(app));
        }
    }

    if ui::sidebar_animating(app) {
        let old_panels = [ui::timer_panel_region(app, false), ui::timer_panel_region(app, true)];
        app.drawing_tools.advance_at(Instant::now());
        app.finish_sidebar_animation();
        for right in [false, true] { rt.redraw(app, ui::sidebar_transition_rect(app, right)); }
        for (right, old) in [false, true].into_iter().zip(old_panels) {
            if let Some(r) = union_rect(old, ui::timer_panel_region(app, right)) {
                rt.redraw(app, r.with_paint_margin());
            }
        }
        if !ui::sidebar_animating(app) { apply_input_shape(rt, app); }
    }

    // 弹窗/菜单淡入动画期间持续重绘（只重绘对应弹窗区域）
    if app.open_anim != 0 {
        // Present the opaque frame even if the event loop missed the fade
        // deadline, then let the idle loop sleep while the palette stays open.
        if now_ms() - app.open_anim >= ui::POPUP_FADE_MS { app.open_anim = 0; }
        if app.page_picker.is_some() { rt.redraw(app, ui::page_picker_rect(app)); }
        if app.pen_popup_visible {
            rt.redraw(app, ui::pen_popup_rect(app).with_paint_margin());
        }
        if app.eraser_popup_visible {
            rt.redraw(app, ui::eraser_popup_rect(app).with_paint_margin());
        }
    }
}
