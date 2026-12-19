// ============================================================
// Sidera - 全局状态 / 常量 / 配置持久化
// 纯 Rust 重写，不依赖 Qt；X11 由 x11.rs 提供
// Copyright (C) 2026 Carl_Jin   GNU GPL v3
// ============================================================
use std::collections::{HashMap, VecDeque};
use crate::page_cache::PageCache;

use tiny_skia::{Color, Pixmap};

// ---------------- 常量（与原 C++ app.h 对齐） ----------------
pub const VERSION: &str = "3.3-Electro-stable.1";
// 侧边栏基准尺寸（与 C++ 版对齐：56/34/24/19；可在设置里用「侧边栏大小」缩放）
pub const SB_BASE_W: f64 = 56.0;
pub const SB_BASE_BTN: f64 = 44.0;
pub const SB_BASE_ICON: f64 = 30.0;
pub const SB_BASE_DOT: f64 = 19.0;
pub const DEFAULT_SB_SCALE: f64 = 1.0;
pub const DEFAULT_SIDEBAR_ALPHA: u8 = 80;
/// 启动时工具栏在可移动范围内的位置（0 = 顶部，100 = 底部）。
pub const DEFAULT_SIDEBAR_POSITION: u8 = 50;
pub const DEFAULT_LARGE_TOUCH_THRESHOLD: f64 = 64.0;
pub const DEFAULT_LARGE_ERASE_SCALE10: i32 = 12;

/// Applies only to the contact that closes the pen palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PenTapSettings {
    pub enabled: bool,
    pub max_ms: i64,
    pub finger_px: i32,
    pub pointer_px: i32,
}

impl PenTapSettings {
    pub const MIN_MS: i64 = 50;
    pub const MAX_MS: i64 = 500;
    pub const MAX_PX: i32 = 20;
}

impl Default for PenTapSettings {
    fn default() -> Self {
        Self { enabled: true, max_ms: 200, finger_px: 6, pointer_px: 3 }
    }
}

pub const DEFAULT_STARTUP_DELAY: u32 = 10;
pub const DEFAULT_SIDEBAR_EXPAND_MINUTES: u32 = 2;
pub const MIN_STARTUP_DELAY: u32 = 5;
pub const MAX_STARTUP_DELAY: u32 = 20;
pub const MAX_UNDO: usize = 12;
/// 撤回瓦片边长（像素）；内存与笔迹覆盖面积成正比，而非整张画布
pub const UNDO_TILE: i32 = 128;
pub const CACHE_BOARD: i32 = 10;
pub const PALM_ERASE_WIDTH: i32 = 64;
pub const STROKE_RAMP_MS: i64 = 600;
pub const STROKE_MIN_SCALE: f64 = 0.85;

pub const WHITEBOARD_COLORS: [(u8, u8, u8); 2] = [(0x0F, 0x3D, 0x2E), (255, 255, 255)];
pub const DEFAULT_COORD_SIZE: f32 = 0.5;

pub const COLORS: [(u8, u8, u8); 10] = [
    (255, 40, 40),
    (50, 120, 255),
    (40, 200, 60),
    (255, 210, 30),
    (240, 240, 240),
    (0x0A, 0xBA, 0xB5),
    (0xAB, 0x47, 0xBC),
    (0xC9, 0xDD, 0x22),
    (0xFF, 0x6D, 0x00),
    (0, 0, 0),
];
pub const PEN_SIZES: [i32; 4] = [2, 3, 5, 10];
pub const ERASER_SIZES: [i32; 4] = [20, 30, 60, 80];
/// 首次启动默认画笔 5px、橡皮 60px（数组索引 2）。
pub const DEFAULT_PEN_INDEX: usize = 2;
pub const DEFAULT_ERASER_INDEX: usize = 2;

pub fn now_ms() -> i64 {
    use std::sync::OnceLock;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    // Keep nonzero, epoch-like values for existing sentinels; subsequent deadlines
    // use elapsed time, so correcting the system clock cannot freeze input/queues.
    static CLOCK: OnceLock<(Instant, i64)> = OnceLock::new();
    let (start, base) = CLOCK.get_or_init(|| (Instant::now(),
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(1)));
    base.saturating_add(start.elapsed().as_millis() as i64)
}

pub fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

pub fn clone_pixmap(p: &Pixmap) -> Pixmap {
    let mut n = Pixmap::new(p.width(), p.height()).expect("pixmap");
    n.data_mut().copy_from_slice(p.data());
    n
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderBackend {
    #[default]
    Auto,
    OpenGl,
    Vulkan,
}

impl RenderBackend {
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::OpenGl => "gl",
            Self::Vulkan => "vulkan",
        }
    }
    pub fn from_key(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "gl" | "opengl" | "gles" => Self::OpenGl,
            "vulkan" | "vk" => Self::Vulkan,
            _ => Self::Auto,
        }
    }
}

pub enum UndoEntry {
    Ink(HashMap<(i32, i32), Vec<u8>>),
    Guide(Option<CoordGuide>),
}

// The presentation can advance while the board is open. Its return page
// (saved_slide) need not be the one that owns these undo tiles.
struct OverlayUndo {
    slide: i32,
    had_ink: bool,
    entries: VecDeque<UndoEntry>,
}

// ---------------- 白板坐标系 / 圆锥曲线 ----------------
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConicKind { None, Ellipse, Hyperbola, Parabola }

impl ConicKind {
    pub fn label(self) -> &'static str {
        match self { Self::None => "空坐标系", Self::Ellipse => "椭圆", Self::Hyperbola => "双曲线", Self::Parabola => "抛物线" }
    }
    pub fn directions(self) -> &'static [(ConicDirection, &'static str)] {
        match self {
            Self::Ellipse | Self::Hyperbola => &[
                (ConicDirection::Horizontal, "横向"),
                (ConicDirection::Vertical, "纵向"),
            ],
            Self::Parabola => &[
                (ConicDirection::Up, "向上"),
                (ConicDirection::Down, "向下"),
                (ConicDirection::Left, "向左"),
                (ConicDirection::Right, "向右"),
            ],
            Self::None => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConicDirection { Horizontal, Vertical, Up, Down, Left, Right }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoordGuide {
    pub origin_x: f32,
    pub origin_y: f32,
    pub scale: f32,
    /// 0..1 normalized conic size multiplier (see `conic::size_scale`).
    pub size: f32,
    pub rotation: f32,
    pub conic: ConicKind,
    pub direction: ConicDirection,
    /// 0..1 normalized shape parameter (eccentricity / focal length).
    pub shape: f32,
    pub editing: bool,
}

impl CoordGuide {
    pub fn new(screen_w: i32, screen_h: i32, conic: ConicKind, direction: ConicDirection) -> Self {
        Self {
            origin_x: screen_w as f32 / 2.0,
            origin_y: screen_h as f32 / 2.0,
            scale: 40.0,
            size: DEFAULT_COORD_SIZE,
            rotation: 0.0,
            conic,
            direction,
            shape: 0.5,
            editing: true,
        }
    }
}

// ---------------- 全局状态 ----------------
pub struct App {
    // 模式 0=光标 1=画笔 2=橡皮
    pub mode: i32,
    // Only native pointer events update this. Touch also uses the UI handlers.
    pub mouse_position: Option<(i32, i32)>,
    pub pen_popup_visible: bool,
    pub eraser_popup_visible: bool,
    pub process_block_open: bool,
    pub process_block_enabled: bool,
    pub process_rules: Vec<String>,
    pub process_scan: Vec<crate::process_block::ProcInfo>,
    pub process_input: String,
    pub process_input_active: bool,
    pub process_scroll: usize,
    pub page_picker: Option<crate::page_picker::PagePicker>,
    pub settings_open: bool,
    pub settings_page: usize,
    pub settings_ui: crate::settings_state::State,
    pub popup_on_right: bool,

    // 触屏按下反馈 / 弹窗淡入动画 / 设置里的确认与诊断
    pub press: Option<crate::ui::PressFeedback>,
    pub open_anim: i64,
    pub confirm_quit: bool,
    pub show_diag: bool,
    pub diag_text: String,
    // input 组授权弹窗：0=待授权 1=授权中 2=成功 3=失败
    pub show_input_group_prompt: bool,
    pub input_group_state: i32,

    // 白板
    pub whiteboard: bool,
    pub whiteboard_bg_index: i32,
    pub coord: Option<CoordGuide>,
    /// Cached background + grid layer for a static (non-editing) guide.
    pub coord_layer: std::cell::RefCell<Option<crate::ui::CoordLayer>>,
    /// One guide per whiteboard page; the active copy lives in `coord`.
    pub coord_pages: HashMap<i32, CoordGuide>,
    pub coord_page: i32,
    pub conic_menu: Option<ConicKind>,
    pub select_mode: bool,
    pub selection_missed: bool,
    pub guide_parameter: crate::conic::Parameter,
    pub lasso: Vec<(f32, f32)>,
    pub floating: Option<crate::selection::FloatingSelection>,
    pub thumbs: HashMap<(i32, i32), Pixmap>,
    pub thumb_waiting: Option<(i32, i32, String)>,
    pub thumb_target: Option<(i32, i32)>,
    pub thumb_target_at: i64,
    pub saved_mode: i32, // 退出白板时恢复进入前的工具。
    pub saved_drawing_tools: bool,

    // 侧边栏
    pub launch: crate::launch::Launch,
    pub collapsed: bool,
    /// Seewo Whiteboard 5 or Sapientia is visible: collapse the toolbar and refuse to open it.
    pub avoid_active: bool,
    /// Optional classroom countdown timer, disabled by default.
    pub classroom_timer_enabled: bool,
    pub classroom_timer: crate::classroom_timer::Timer,
    pub timer_panel_right: bool,
    pub drawing_tools: crate::toolbar::DrawingTools,
    pub(crate) restore_transition: crate::toolbar::RestoreTransition,
    pub tool_selector: crate::toolbar::ToolSelector,
    pub sidebar_drag: Option<crate::ui::SidebarDragFeedback>,
    pub sidebar_startup_position: u8,
    // Each output keeps its own temporary drag position for this session.
    sidebar_moved: bool,
    pub sb_y: i32,
    sidebar_scroll: i32,
    pub sidebar_anim_start: Option<std::time::Instant>,
    pub sidebar_anim_from: f32,
    pub sidebar_collapsed_since: Option<std::time::Instant>,
    pub(crate) sidebar_countdown: u8,

    // 颜色/粗细
    pub cur_color: usize,
    pub cur_pen: usize,
    pub cur_eraser: usize,

    // 绘制状态
    pub is_drawing: bool,
    pub(crate) pen_preview: Option<crate::paint::PenPreview>,
    pub(crate) cancelled_pen_touch: Option<i32>,
    pub last_pt: (i32, i32),
    pub stroke_start_ms: i64,
    pub last_pen_w: i32,

    // 侧边栏外观
    pub sb_scale: f64,
    pub sidebar_alpha: u8,
    pub fade_toolbar_during_show: bool,
    pub toolbar_icons_only: bool,
    /// Compatibility mode forces the tiny-skia CPU path. It is off by default;
    /// when off, startup prefers GPU and only falls back to CPU if needed.
    pub render_compat: bool,
    /// wgpu backend preference. Auto tries OpenGL before Vulkan.
    pub render_backend: RenderBackend,
    /// Runtime-detected backends: bit 1 = Vulkan, bit 2 = OpenGL.
    pub render_backends: std::cell::Cell<u8>,
    /// True while the current frame is rendered through the GPU board path.
    pub gpu_board: std::cell::Cell<bool>,
    /// Keep the neighbouring pages raw in memory and prefetch their thumbnails.
    pub preview_cache_enabled: bool,
    pub preview_cache_pages: i32,
    pub(crate) screenshot_feedback: crate::toolbar::ScreenshotFeedback,
    pub(crate) presentation_fade: crate::toolbar::PresentationFade,
    pub(crate) toolbar_ripple: crate::ui::Ripple,
    /// Main-thread deadline for the keyboard fallback when the add-in is too old
    /// to handle the targeted EXIT command.
    pub(crate) wps_exit_deadline: i64,
    pub theme: crate::ui_theme::Theme,

    // 平台
    pub hotkey_ok: bool,

    // WPS
    pub wps_fullscreen: bool,
    /// Ctrl+P（WPS 画笔）是否已在本进程内被抢占。
    pub pen_hotkey_grabbed: bool,
    pub wps_debug: bool,
    pub wps_test_mode: bool,
    pub startup_delay: u32,
    pub sidebar_expand_minutes: u32,
    pub wps_start_sent_until: i64,
    pub wps_connected: bool,
    pub wps_real_pos: i32,
    pub wps_page_index: i32,
    pub wps_page_total: i32,
    pub wps_can_jump: bool,
    pub wps_deck_epoch: i32,
    pub wps_navigation_ready: bool,
    pub(crate) wps_at_show_start: bool,
    pub presentation_action: crate::ui::PresentationAction,
    pub presentation_transition: crate::toolbar::PresentationTransition,
    pub touch_frame_contacts: usize,

    // 多页缓存
    pub slide_cache: PageCache,
    pub whiteboard_cache: PageCache,
    pub current_slide: i32,
    // 两种模式各自记住上次页码；切换模式不会销毁另一份缓存。
    pub saved_slide: i32,
    pub whiteboard_slide: i32,
    pub page_has_ink: bool,
    pub wb_limit_msg_until: i64,

    // 手掌/大触点橡皮
    pub palm_erase_preview: Vec<(i32, i32)>,
    pub palm_erase_w: i32,
    pub large_touch_threshold: f64,
    pub large_erase_scale10: i32,
    pub pen_tap: PenTapSettings,

    // 手势引擎
    pub t_prev_pos: HashMap<i32, (i32, i32)>,
    pub t_prev_role: HashMap<i32, i32>,
    /// Contacts whose compositor did not report a usable diameter.
    pub t_unknown_shape: std::collections::HashSet<i32>,
    /// Per-contact stroke start time / last width for independent multi-touch pens.
    pub t_start_ms: HashMap<i32, i64>,
    pub t_pen_w: HashMap<i32, i32>,
    pub t_prev_preview: Vec<(i32, i32)>,
    pub t_palm_latched: bool,
    pub t_moved: bool,
    pub t_begin_pos: (i32, i32),
    pub t_begin_role: i32,

    // 进行中的画笔笔画（采样点 x,y,宽度），松手时一次性提交，保证边缘平滑
    pub stroke_pts: Vec<(f32, f32, f32)>,

    // 撤回栈：每个条目只保存本次操作覆盖到的瓦片“原始像素”
    pub undo: VecDeque<UndoEntry>,
    overlay_undo: Option<OverlayUndo>,
    // 手动清空前的整页快照（容量 1，压缩存储）
    pub clear_history: crate::clear_history::ClearHistory,

    // 画布
    pub canvas: Pixmap,
    pub screen_w: i32,
    pub screen_h: i32,
    /// 设备缩放（Wayland fractional scale）；逻辑坐标 → 物理像素 = *scale
    pub scale: f64,

    // 撤销/调试提示：设置面板里“清空日志”反馈
    pub log_cleared_until: i64,
}

pub fn valid_geometry(w: i32, h: i32, scale: f64) -> bool {
    w > 0 && h > 0 && scale.is_finite() && (1.0..=4.0).contains(&scale)
        && ((w as f64 * scale).round() * (h as f64 * scale).round()) <= 67_108_864.0
}

fn fit_pixmap(source: &Pixmap, w: u32, h: u32) -> Pixmap {
    if (source.width(), source.height()) == (w, h) {
        return clone_pixmap(source);
    }
    let mut target = Pixmap::new(w, h).expect("validated canvas geometry");
    target.draw_pixmap(0, 0, source.as_ref(), &tiny_skia::PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear, ..Default::default()
    }, tiny_skia::Transform::from_scale(w as f32 / source.width() as f32,
                                        h as f32 / source.height() as f32), None);
    target
}

pub fn whiteboard_bg(sel: i32) -> Color {
    let i = sel.clamp(0, WHITEBOARD_COLORS.len() as i32 - 1) as usize;
    let (r, g, b) = WHITEBOARD_COLORS[i];
    color(r, g, b, 255)
}

impl App {
    pub fn new(canvas: Pixmap, screen_w: i32, screen_h: i32) -> Self {
        let mut app = App {
            mode: 0,
            mouse_position: None,
            pen_popup_visible: false,
            eraser_popup_visible: false,
            process_block_open: false,
            process_block_enabled: false,
            process_rules: Vec::new(),
            process_scan: Vec::new(),
            process_input: String::new(),
            process_input_active: false,
            process_scroll: 0,
            page_picker: None,
            settings_open: false,
            settings_page: 0,
            settings_ui: crate::settings_state::State::default(),
            popup_on_right: false,
            press: None,
            open_anim: 0,
            confirm_quit: false,
            show_diag: false,
            diag_text: String::new(),
            show_input_group_prompt: false,
            input_group_state: 0,
            whiteboard: false,
            whiteboard_bg_index: 1,
            coord: None,
            coord_layer: std::cell::RefCell::new(None),
            coord_pages: HashMap::new(),
            coord_page: 1,
            conic_menu: None,
            select_mode: false,
            selection_missed: false,
            guide_parameter: crate::conic::Parameter::Zoom,
            lasso: Vec::new(),
            floating: None,
            thumbs: HashMap::new(),
            thumb_waiting: None,
            thumb_target: None,
            thumb_target_at: 0,
            saved_mode: 0,
            launch: crate::launch::Launch::default(),
            collapsed: false,
            avoid_active: false,
            classroom_timer_enabled: false,
            classroom_timer: Default::default(),
            timer_panel_right: false,
            drawing_tools: crate::toolbar::DrawingTools::default(),
            restore_transition: crate::toolbar::RestoreTransition::default(),
            tool_selector: crate::toolbar::ToolSelector::default(),
            sidebar_drag: None,
            saved_drawing_tools: false,
            sidebar_startup_position: DEFAULT_SIDEBAR_POSITION,
            sidebar_moved: false,
            sb_y: 0,
            sidebar_scroll: 0,
            sidebar_anim_start: None,
            sidebar_anim_from: 0.0,
            sidebar_collapsed_since: None,
            sidebar_countdown: 0,
            cur_color: 0,
            cur_pen: DEFAULT_PEN_INDEX,
            cur_eraser: DEFAULT_ERASER_INDEX,
            is_drawing: false,
            pen_preview: None,
            cancelled_pen_touch: None,
            last_pt: (0, 0),
            stroke_start_ms: 0,
            last_pen_w: 0,
            sb_scale: DEFAULT_SB_SCALE,
            sidebar_alpha: DEFAULT_SIDEBAR_ALPHA,
            fade_toolbar_during_show: false,
            toolbar_icons_only: false,
            render_compat: false,
            render_backend: RenderBackend::Auto,
            render_backends: std::cell::Cell::new(0),
            gpu_board: std::cell::Cell::new(false),
            preview_cache_enabled: true,
            preview_cache_pages: 3,
            screenshot_feedback: Default::default(),
            presentation_fade: Default::default(),
            toolbar_ripple: Default::default(),
            wps_exit_deadline: 0,
            theme: crate::ui_theme::Theme::default(),
            hotkey_ok: false,
            wps_fullscreen: false,
            pen_hotkey_grabbed: false,
            wps_debug: true,
            wps_test_mode: true,
            startup_delay: DEFAULT_STARTUP_DELAY,
            sidebar_expand_minutes: DEFAULT_SIDEBAR_EXPAND_MINUTES,
            wps_start_sent_until: 0,
            wps_connected: false,
            wps_real_pos: -1,
            wps_page_index: -1,
            wps_page_total: -1,
            wps_can_jump: false,
            wps_deck_epoch: -1,
            wps_navigation_ready: false,
            wps_at_show_start: false,
            presentation_action: crate::ui::PresentationAction::Escape,
            presentation_transition: crate::toolbar::PresentationTransition::default(),
            touch_frame_contacts: 0,
            slide_cache: PageCache::with_fixed_dir("slide"),
            whiteboard_cache: PageCache::with_previews_and_fixed_dir("board"),
            current_slide: 1,
            saved_slide: 1,
            whiteboard_slide: 1,
            page_has_ink: false,
            wb_limit_msg_until: 0,
            palm_erase_preview: Vec::new(),
            palm_erase_w: PALM_ERASE_WIDTH,
            large_touch_threshold: DEFAULT_LARGE_TOUCH_THRESHOLD,
            large_erase_scale10: DEFAULT_LARGE_ERASE_SCALE10,
            pen_tap: PenTapSettings::default(),
            t_prev_pos: HashMap::new(),
            t_prev_role: HashMap::new(),
            t_unknown_shape: std::collections::HashSet::new(),
            t_start_ms: HashMap::new(),
            t_pen_w: HashMap::new(),
            t_prev_preview: Vec::new(),
            t_palm_latched: false,
            t_moved: false,
            t_begin_pos: (0, 0),
            t_begin_role: 0,
            stroke_pts: Vec::new(),
            undo: VecDeque::new(),
            overlay_undo: None,
            clear_history: crate::clear_history::ClearHistory::default(),
            canvas,
            screen_w,
            screen_h,
            scale: 1.0,
            log_cleared_until: 0,
        };
        app.align_sidebar();
        app.update_preview_cache_window();
        app
    }

    pub fn canvas_w(&self) -> u32 {
        ((self.screen_w as f64) * self.scale).round().max(1.0) as u32
    }
    pub fn canvas_h(&self) -> u32 {
        ((self.screen_h as f64) * self.scale).round().max(1.0) as u32
    }
    fn rebuild_canvas(&mut self) {
        self.canvas = fit_pixmap(&self.canvas, self.canvas_w(), self.canvas_h());
        // Both histories use physical pixel coordinates from the old canvas.
        self.overlay_undo = None;
        self.stroke_pts.clear();
        self.is_drawing = false;
        self.reset_palm_gesture();
        self.clear_undo();
    }
    /// 设置设备缩放（改变时重建物理分辨率画布）
    pub fn set_scale(&mut self, s: f64) {
        if !s.is_finite() { return; }
        let s = s.clamp(1.0, 4.0);
        self.configure_geometry(self.screen_w, self.screen_h, s);
    }

    // ---- 侧边栏尺寸 ----
    pub fn sb_width(&self) -> i32 {
        // Floors match the smallest slider step (0.5) so the rail, buttons and
        // icons keep shrinking together instead of only the icons.
        ((SB_BASE_W * self.sb_scale) as i32).max(28)
    }
    pub fn sb_btn(&self) -> i32 {
        sidebar_button_size(self.sb_scale)
    }
    pub fn sb_icon(&self) -> i32 {
        ((SB_BASE_ICON * self.sb_scale).round() as i32).max(15)
    }
    pub fn sb_dot(&self) -> i32 {
        ((SB_BASE_DOT * self.sb_scale) as i32).max(10)
    }
    /// On a whiteboard the cursor edits the current page's coordinate system
    /// or curve. A finished guide can still be selected again.
    pub fn cursor_available(&self) -> bool {
        !self.whiteboard || self.coord.is_some()
    }
    pub(crate) fn sidebar_pen_slot(&self) -> i32 {
        i32::from(!self.whiteboard) + i32::from(self.cursor_available())
    }
    // Whiteboard pages can alternate between two and three tools. Grow
    // upwards from the pen so the page keys stay under the same finger.
    fn guide_row_height(&self) -> i32 {
        if self.whiteboard && self.cursor_available() { self.sb_btn() + 6 } else { 0 }
    }
    pub fn sb_height(&self) -> i32 {
        let base = sb_compact_height_of(self.sb_scale) + self.drawing_tools_height()
            - self.sb_page_h() - 6 + self.sidebar_page_space();
        let mut height = base - (2 - self.sidebar_pen_slot()) * (self.sb_btn() + 6);
        if self.classroom_timer_enabled { height += self.sb_btn() + 6; }
        height
    }
    /// Keep the visible toolbar on screen without losing its preferred anchor.
    /// Height changes (tools, page count, scale) share these bounds with dragging.
    pub fn sidebar_y(&self, height: i32) -> i32 {
        let space = self.screen_h - height;
        if space < 0 { -self.sidebar_scroll.clamp(0, -space) }
        else { (self.sb_y - self.guide_row_height()).clamp(0, space) }
    }
    /// Use the actual height after loading the scale and optional rows.
    /// Ordinary tool changes keep the anchor so that buttons don't jump.
    pub(crate) fn align_sidebar(&mut self) {
        if self.sidebar_moved { return; }
        let travel = (self.screen_h - self.sidebar_position_height()).max(0);
        let offset = (i64::from(travel) * i64::from(self.sidebar_startup_position) + 50) / 100;
        self.sb_y = offset as i32 + self.guide_row_height();
        self.sidebar_scroll = 0;
    }
    pub(crate) fn set_sidebar_startup_position(&mut self, percent: u8) {
        self.sidebar_startup_position = percent.min(100);
        self.sidebar_moved = false;
        self.align_sidebar();
    }
    /// Scroll an oversized rail without losing the teacher's normal docking position.
    pub fn move_sidebar_to(&mut self, y: i32, height: i32) -> i32 {
        let space = self.screen_h - height;
        if space < 0 {
            self.sidebar_scroll = -y.clamp(space, 0);
        } else {
            self.sidebar_moved = true;
            self.sb_y = y.clamp(0, space) + self.guide_row_height();
            self.sidebar_scroll = 0;
        }
        self.sidebar_y(height)
    }
    pub fn preferences_visible(&self) -> bool {
        self.settings_open || self.process_block_open
    }
    pub fn previewing_sidebars(&self) -> bool {
        self.settings_open && self.settings_ui.tab == crate::settings_state::Tab::Appearance
    }
    pub(crate) fn toolbar_can_fade(&self) -> bool {
        self.fade_toolbar_during_show && !self.whiteboard && !self.launch.active() && !self.avoid_active
            && !self.settings_open && !self.process_block_open && !self.confirm_quit
            && !self.show_diag && !self.show_input_group_prompt && !self.pen_popup_visible
            && !self.eraser_popup_visible && self.page_picker.is_none()
    }
    pub fn sidebar_position_height(&self) -> i32 {
        if self.collapsed && !self.previewing_sidebars() {
            self.collapsed_h()
        } else {
            self.sb_height()
        }
    }
    pub fn sidebar_page_visible(&self) -> bool {
        self.whiteboard || (self.wps_debug && self.wps_connected
            && (self.wps_page_index > 0 || self.wps_page_total > 0))
    }
    pub fn sidebar_page_space(&self) -> i32 {
        if self.sidebar_page_visible() { self.sb_page_h() + 6 } else { 0 }
    }
    pub(crate) fn page_preview_enabled(&self) -> bool {
        self.whiteboard || self.presentation_action == crate::ui::PresentationAction::End
    }
    pub fn page_picker_context(&self) -> Option<(i32, i32, crate::page_picker::Source)> {
        if self.whiteboard {
            Some((self.current_slide, CACHE_BOARD, crate::page_picker::Source::Whiteboard))
        } else if self.wps_debug && self.wps_connected && self.wps_can_jump
            && self.wps_deck_epoch > 0 && self.wps_page_index > 0 && self.wps_page_total >= self.wps_page_index {
            Some((self.wps_page_index, self.wps_page_total, crate::page_picker::Source::Wps(self.wps_deck_epoch)))
        } else { None }
    }
    pub fn drawing_tools_height(&self) -> i32 {
        2 * self.eraser_row_height() + self.clear_row_height()
    }
    pub(crate) fn eraser_row_height(&self) -> i32 {
        ((self.sb_btn() + 6) as f32 * self.drawing_tools.fraction()).round() as i32
    }
    pub(crate) fn clear_row_height(&self) -> i32 {
        ((self.sb_btn() + 6) as f32 * self.drawing_tools.action_fraction()).round() as i32
    }
    pub fn drawing_tools_full_height(&self) -> i32 {
        3 * (self.sb_btn() + 6)
    }
    /// How far the rail still has to rise to fit its open drawer on screen.
    pub(crate) fn opening_sidebar_shift(&self) -> i32 {
        if !self.drawing_tools.expanded() { return 0; }
        let height = self.sb_height();
        self.sidebar_y(height + self.drawing_tools_full_height() - self.drawing_tools_height())
            - self.sidebar_y(height)
    }
    pub fn set_tool_mode(&mut self, mode: i32) {
        if mode == 0 && !self.cursor_available() { return; }
        self.tool_selector.select(self.mode, mode);
        self.mode = mode;
        if mode != 0 { self.drawing_tools.set_expanded(true); }
    }
    pub fn sb_page_h(&self) -> i32 {
        page_counter_height(self.sb_scale)
    }
    pub fn collapsed_h(&self) -> i32 {
        (84.0 * self.sb_scale).round().clamp(72.0, 100.0) as i32
    }
    pub fn collapsed_w(&self) -> i32 {
        (48.0 * self.sb_scale).round().clamp(48.0, 54.0) as i32
    }
    pub fn sidebar_retract(&self) -> f32 {
        let target = if self.collapsed { 1.0 } else { 0.0 };
        let Some(start) = self.sidebar_anim_start else { return target };
        let t = (start.elapsed().as_secs_f32() / 0.09).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        self.sidebar_anim_from + (target - self.sidebar_anim_from) * eased
    }
    pub fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        if self.collapsed != collapsed {
            self.set_sidebar_collapsed_since(collapsed.then(std::time::Instant::now));
        }
    }

    pub(crate) fn set_sidebar_collapsed_since(&mut self, start: Option<std::time::Instant>) {
        let collapsed = start.is_some();
        let now = std::time::Instant::now();
        if self.collapsed != collapsed {
            self.tool_selector.cancel_press();
            self.sidebar_scroll = 0;
            self.sidebar_anim_from = self.sidebar_retract();
            self.sidebar_anim_start = Some(now);
            self.collapsed = collapsed;
            if collapsed { self.classroom_timer.open = false; }
        }
        self.sidebar_collapsed_since = start;
        if let Some(remaining) = self.sidebar_countdown_at(now) { self.sidebar_countdown = remaining; }
    }

    /// One sample drives both the rim and auto-expand. Zero means the deadline has passed.
    pub(crate) fn sidebar_countdown_at(&self, now: std::time::Instant) -> Option<u8> {
        let start = self.sidebar_collapsed_since?;
        let total = std::time::Duration::from_secs(u64::from(self.sidebar_expand_minutes.clamp(1, 20)) * 60);
        let left = total.saturating_sub(now.saturating_duration_since(start));
        Some((left.as_nanos() * u128::from(u8::MAX)).div_ceil(total.as_nanos()) as u8)
    }

    /// Visual animations that need a frame even without input.
    pub fn animating(&self) -> bool {
        self.presentation_fade.animating() || self.restore_transition.animating()
            || self.settings_ui.ripple.active() || self.toolbar_ripple.active()
    }

    pub fn sidebar_expand_due(&self) -> bool {
        self.sidebar_countdown_at(std::time::Instant::now()) == Some(0)
    }
    pub fn finish_sidebar_animation(&mut self) -> bool {
        if self.sidebar_anim_start.is_some_and(|start| start.elapsed().as_millis() >= 90) {
            self.sidebar_anim_start = None;
            return true;
        }
        false
    }
    pub fn sb_x_left(&self) -> i32 {
        4
    }
    pub fn sb_x_right(&self) -> i32 {
        self.screen_w - self.sb_width() - 4
    }

    pub fn pen_color(&self) -> Color {
        let (r, g, b) = COLORS[self.cur_color];
        color(r, g, b, 255)
    }
    pub fn pen_width(&self) -> i32 {
        PEN_SIZES[self.cur_pen]
    }
    pub fn eraser_width(&self) -> i32 {
        ERASER_SIZES[self.cur_eraser]
    }
    pub fn whiteboard_bg_color(&self) -> Color {
        whiteboard_bg(self.whiteboard_bg_index)
    }

    /// A theme switch only invalidates UI artwork, never canvas/undo/page caches.
    pub fn apply_theme(&mut self, theme: crate::ui_theme::Theme) -> bool {
        let changed = self.theme.dark() != theme.dark() || self.theme.accent != theme.accent;
        let previous = self.palette();
        self.theme = theme;
        if changed {
            self.settings_ui.theme_from = Some((previous, now_ms()));
            self.launch.card.get_mut().take();
        }
        changed
    }

    pub fn palette(&self) -> crate::ui_theme::Palette {
        self.settings_ui.palette(self.theme.palette())
    }

    pub fn update_system_theme(&mut self, dark: bool) -> bool {
        self.apply_theme(crate::ui_theme::Theme { system_dark: dark, ..self.theme })
    }

    pub fn timed_pen_width(&self) -> i32 {
        let base = self.pen_width();
        if self.stroke_start_ms <= 0 {
            return base;
        }
        let minw = ((base as f64 * STROKE_MIN_SCALE).round() as i32).max(1);
        let dt = now_ms() - self.stroke_start_ms;
        let t = (dt as f64 / STROKE_RAMP_MS as f64).clamp(0.0, 1.0);
        minw + ((base - minw) as f64 * t).round() as i32
    }

    // ---- 撤回 ----
    pub(crate) fn invalidate_board_preview(&mut self) {
        if let Some(picker) = &mut self.page_picker { picker.live_ink.take(); }
    }
    pub fn clear_undo(&mut self) {
        // A page replacement must never carry an unresolved contact into the
        // new canvas, even when the backend delivers its release afterwards.
        if self.pen_preview.is_some() {
            self.is_drawing = false;
            self.reset_palm_gesture();
        }
        self.invalidate_board_preview();
        self.undo.clear();
    }
    /// Drop the most recent undo entry (used when a selection is cancelled).
    pub fn discard_last_undo(&mut self) {
        self.invalidate_board_preview();
        self.undo.pop_back();
    }
    /// 开始一次新的撤回记录（落笔前调用）；不立即拷贝像素，避免整屏快照
    pub fn begin_undo(&mut self) {
        self.push_undo(UndoEntry::Ink(HashMap::new()));
    }
    fn push_undo(&mut self, entry: UndoEntry) {
        if self.undo.len() >= MAX_UNDO {
            self.undo.pop_front();
        }
        self.undo.push_back(entry);
    }
    /// 在绘制前保存 rect 覆盖到、且本条目尚未保存的瓦片。
    /// rect 使用画布物理像素坐标，右、下边界不包含在区域内。
    pub fn save_undo_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.invalidate_board_preview();
        let cw = self.canvas.width() as i32;
        let ch = self.canvas.height() as i32;
        let x0 = x0.clamp(0, cw);
        let y0 = y0.clamp(0, ch);
        let x1 = x1.clamp(0, cw);
        let y1 = y1.clamp(0, ch);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let Some(UndoEntry::Ink(tiles)) = self.undo.back_mut() else {
            return;
        };
        let tc0 = x0 / UNDO_TILE;
        let tr0 = y0 / UNDO_TILE;
        let tc1 = (x1 - 1) / UNDO_TILE;
        let tr1 = (y1 - 1) / UNDO_TILE;
        let data = self.canvas.data();
        for tr in tr0..=tr1 {
            for tc in tc0..=tc1 {
                if tiles.contains_key(&(tc, tr)) {
                    continue;
                }
                let tx = tc * UNDO_TILE;
                let ty = tr * UNDO_TILE;
                let tw = UNDO_TILE.min(cw - tx) as usize;
                let th = UNDO_TILE.min(ch - ty) as usize;
                let mut buf = Vec::with_capacity(tw * th * 4);
                for row in 0..th {
                    let start = ((ty as usize + row) * cw as usize + tx as usize) * 4;
                    buf.extend_from_slice(&data[start..start + tw * 4]);
                }
                tiles.insert((tc, tr), buf);
            }
        }
    }
    pub fn can_undo(&self) -> bool {
        self.floating.is_some() || !self.undo.is_empty()
    }

    pub fn undo_last(&mut self) {
        self.invalidate_board_preview();
        if self.floating.is_some() {
            crate::selection::cancel(self);
            self.select_mode = false;
            return;
        }
        let tiles = match self.undo.pop_back() {
            Some(UndoEntry::Ink(tiles)) => tiles,
            Some(UndoEntry::Guide(previous)) => {
                let editing = self.coord.is_some_and(|c| c.editing);
                self.coord = previous.map(|mut c| { c.editing = editing; c });
                if self.mode == 0 && !self.cursor_available() { self.set_tool_mode(1); }
                self.conic_menu = None;
                self.save_coord_page();
                return;
            }
            None => return,
        };
        let cw = self.canvas.width() as i32;
        let ch = self.canvas.height() as i32;
        let data = self.canvas.data_mut();
        for (&(tc, tr), buf) in &tiles {
            let tx = tc * UNDO_TILE;
            let ty = tr * UNDO_TILE;
            let tw = UNDO_TILE.min(cw - tx) as usize;
            let th = UNDO_TILE.min(ch - ty) as usize;
            for row in 0..th {
                let dst = ((ty as usize + row) * cw as usize + tx as usize) * 4;
                let src = row * tw * 4;
                data[dst..dst + tw * 4].copy_from_slice(&buf[src..src + tw * 4]);
            }
        }
        // Undoing the first stroke after a clear may uncover the saved page.
        if self.clear_history.available(self.current_slide, self.whiteboard) {
            self.page_has_ink = self.canvas.pixels().iter().any(|pixel| pixel.alpha() != 0);
        }
        self.follow_current_page();
    }

    // ---- 手势复位 ----
    pub fn reset_palm_gesture(&mut self) {
        if let Some(preview) = self.pen_preview.take() {
            self.cancelled_pen_touch = preview.touch;
        }
        self.t_prev_pos.clear();
        self.t_prev_role.clear();
        self.t_unknown_shape.clear();
        self.t_start_ms.clear();
        self.t_pen_w.clear();
        self.t_prev_preview.clear();
        self.t_palm_latched = false;
        self.t_moved = false;
        self.t_begin_role = 0;
        self.palm_erase_preview.clear();
        self.palm_erase_w = PALM_ERASE_WIDTH;
    }

    // ---- 画布 ----
    pub fn request_drawing_tools_collapse(&mut self) {
        if self.mode == 0 {
            self.drawing_tools.request_auto_collapse();
        }
    }

    pub(crate) fn waiting_for_drawer(&self, now: std::time::Instant) -> bool {
        let in_use = self.sidebar_drag.is_some() || self.page_picker.is_some()
            || self.press.is_some_and(|p| p.until.is_none() && matches!(p.control,
                crate::ui::Control::Sidebar(..) | crate::ui::Control::PageCount(_)));
        self.drawing_tools.waiting_for_page(now, in_use)
    }

    fn follow_current_page(&mut self) {
        if self.mode == 0 && !self.collapsed {
            self.drawing_tools.request_page_update();
        }
    }

    /// Check canvas alpha only after a requested update, never on idle frames.
    pub fn drawing_tools_auto_state(&mut self) -> Option<bool> {
        if self.collapsed || self.mode != 0 || self.is_drawing || !self.stroke_pts.is_empty() {
            return None;
        }
        self.page_has_ink = self.canvas.pixels().iter().any(|pixel| pixel.alpha() != 0);
        Some(self.page_has_ink)
    }

    pub fn clear_canvas(&mut self) {
        if self.floating.is_some() { crate::selection::commit(self); }
        self.stroke_pts.clear();
        self.canvas.fill(Color::TRANSPARENT);
        self.page_has_ink = false;
        self.clear_undo();
    }

    pub fn can_restore_cleared(&self) -> bool {
        !self.page_has_ink && self.stroke_pts.is_empty() && self.floating.is_none()
            && self.clear_history.available(self.current_slide, self.whiteboard)
    }

    pub(crate) fn merged_restore(&self) -> bool {
        matches!(self.mode, 1 | 2) && self.drawing_tools.expanded() && self.can_restore_cleared()
    }

    pub(crate) fn advance_restore_at(&mut self, now: std::time::Instant) -> bool {
        // During drawer expansion the available height already animates the key.
        let animate = self.drawing_tools.expanded() && !self.drawing_tools.animating()
            && !self.collapsed && !self.avoid_active;
        self.restore_transition.advance_at(self.can_restore_cleared(), self.merged_restore(), animate, now)
    }

    /// 用户点“清除”前调用；空白页不记录，避免恢复出一张空快照。
    pub fn remember_before_clear(&mut self) {
        crate::paint::commit_stroke(self);
        if self.floating.is_some() { crate::selection::commit(self); }
        if !self.canvas.pixels().iter().any(|pixel| pixel.alpha() != 0) {
            return;
        }
        let snapshot = clone_pixmap(&self.canvas);
        self.clear_history.push(self.current_slide, self.whiteboard, snapshot);
    }

    pub fn restore_cleared(&mut self) -> bool {
        if !self.can_restore_cleared() {
            return false;
        }
        let Some(snapshot) = self.clear_history.take(self.current_slide, self.whiteboard) else {
            return false;
        };
        self.stroke_pts.clear();
        self.is_drawing = false;
        self.reset_palm_gesture();
        self.canvas = fit_pixmap(&snapshot, self.canvas_w(), self.canvas_h());
        self.page_has_ink = true;
        self.clear_undo();
        true
    }

    /// 显示变化时按画面比例保留笔迹；物理像素撤回记录不能跨尺寸复用。
    pub fn resize_screen(&mut self, w: i32, h: i32) {
        self.configure_geometry(w, h, self.scale);
    }

    pub fn configure_geometry(&mut self, w: i32, h: i32, scale: f64) {
        if !valid_geometry(w, h, scale) {
            return;
        }
        // Wayland 首次 configure 可能与默认逻辑尺寸相同，但画布仍是 1×1 占位图。
        if self.screen_w == w
            && self.screen_h == h
            && (self.scale - scale).abs() < 1e-3
            && self.canvas.width() == self.canvas_w()
            && self.canvas.height() == self.canvas_h()
        {
            return;
        }
        let resized = self.screen_w != w || self.screen_h != h;
        self.tool_selector.cancel_press();
        self.drawing_tools.settle();
        self.scale = scale;
        self.screen_w = w;
        self.screen_h = h;
        self.rebuild_canvas();
        if resized { self.align_sidebar(); }
    }

    // ---- 当前生效缓存 ----
    pub fn save_current_page(&mut self) {
        // A floating lasso selection is not on the canvas yet; commit it so a
        // page change does not silently drop the lifted ink.
        if self.floating.is_some() { crate::selection::commit(self); }
        if !self.page_has_ink {
            // 清空后的空白页也要覆盖旧快照，否则重开/翻回该页会复活旧笔迹。
            if self.whiteboard {
                self.whiteboard_cache.remove(&self.current_slide);
            } else {
                self.slide_cache.remove(&self.current_slide);
            }
            crate::wps::wps_log(&format!("[PAGE] save 跳过 page={} (无笔迹)", self.current_slide));
            return;
        }
        crate::wps::wps_log(&format!("[PAGE] save page={}", self.current_slide));
        let slide = self.current_slide;
        if self.whiteboard {
            let snap = clone_pixmap(&self.canvas);
            self.whiteboard_cache.insert(slide, snap);
        } else {
            let snap = clone_pixmap(&self.canvas);
            self.slide_cache.insert(slide, snap);
        }
    }

    /// Page flip without a full-canvas copy: the outgoing page is moved into the
    /// cache and the incoming page is taken out of it. `save_current_page` +
    /// `load_page` stay copy-based for callers that must keep drawing on the
    /// same canvas (screenshots, toggling the whiteboard, tests).
    pub fn switch_page(&mut self, page: i32) {
        if self.floating.is_some() { crate::selection::commit(self); }
        let slide = self.current_slide;
        if self.page_has_ink {
            let blank = Pixmap::new(self.canvas.width(), self.canvas.height()).expect("canvas geometry");
            let snapshot = std::mem::replace(&mut self.canvas, blank);
            if self.whiteboard {
                self.whiteboard_cache.insert(slide, snapshot);
            } else {
                self.slide_cache.insert(slide, snapshot);
            }
        } else if self.whiteboard {
            self.whiteboard_cache.remove(&slide);
        } else {
            self.slide_cache.remove(&slide);
        }
        self.current_slide = page;
        self.install_page(page, true);
    }

    pub fn load_page(&mut self, page: i32) {
        self.install_page(page, false);
    }

    fn install_page(&mut self, page: i32, take: bool) {
        let cached = if self.whiteboard {
            self.whiteboard_cache.contains_key(&page)
        } else {
            self.slide_cache.contains_key(&page)
        };
        crate::wps::wps_log(&format!("[PAGE] load page={} has_cache={}", page, cached));
        if self.whiteboard {
            // Guides belong to their page: stash the active one before showing
            // the target page, and leave edit mode when navigating away.
            let was_editing = self.coord.is_some_and(|c| c.editing);
            if let Some(mut coord) = self.coord {
                coord.editing = false;
                self.coord_pages.insert(self.coord_page, coord);
            } else {
                self.coord_pages.remove(&self.coord_page);
            }
            self.coord = self.coord_pages.get(&page).copied().map(|mut coord| {
                coord.editing = false;
                coord
            });
            self.coord_page = page;
            if was_editing || (self.mode == 0 && !self.cursor_available()) { self.set_tool_mode(1); }
            self.conic_menu = None;
            self.select_mode = false;
            self.lasso.clear();
        }
        self.stroke_pts.clear();
        let (width, height) = (self.canvas_w(), self.canvas_h());
        let cached = if take {
            if self.whiteboard { self.whiteboard_cache.take(page) } else { self.slide_cache.take(page) }
        } else if self.whiteboard {
            self.whiteboard_cache.get(&page)
        } else {
            self.slide_cache.get(&page)
        };
        if let Some(pixmap) = cached {
            // 缓存保留原始分辨率；同尺寸时直接接管，避免整页拷贝。
            self.canvas = if pixmap.width() == width && pixmap.height() == height {
                pixmap
            } else {
                fit_pixmap(&pixmap, width, height)
            };
            self.page_has_ink = true;
        } else {
            self.canvas.fill(Color::TRANSPARENT);
            self.page_has_ink = false;
        }
        self.clear_undo();
        self.follow_current_page();
        self.update_preview_cache_window();
    }

    /// Apply the experimental preview window to both page caches. Called after
    /// every page load and when the setting changes.
    pub(crate) fn update_preview_cache_window(&mut self) {
        let centre = self.current_slide;
        let radius = self.preview_cache_pages.clamp(1, 5);
        let enabled = self.preview_cache_enabled;
        for cache in [&mut self.slide_cache, &mut self.whiteboard_cache] {
            if enabled { cache.set_window(centre, radius); } else { cache.clear_window(); }
        }
    }

    /// Store the active guide into the current whiteboard page.
    pub fn save_coord_page(&mut self) {
        if !self.whiteboard { return; }
        if let Some(coord) = self.coord {
            self.coord_pages.insert(self.coord_page, coord);
        } else {
            self.coord_pages.remove(&self.coord_page);
        }
    }

    /// One gesture is one undo step. Entering or leaving edit mode is not a geometry change.
    pub fn record_coord_change(&mut self, before: Option<CoordGuide>) {
        let geometry = |guide: Option<CoordGuide>| guide.map(|mut c| { c.editing = false; c });
        if geometry(before) != geometry(self.coord) {
            self.push_undo(UndoEntry::Guide(geometry(before)));
            self.save_coord_page();
        }
    }

    /// Create or replace the current page's guide, keeping its transform.
    pub fn set_coord(&mut self, conic: ConicKind, direction: ConicDirection) {
        let before = self.coord;
        let mut coord = match self.coord {
            Some(mut existing) => {
                existing.conic = conic;
                existing.direction = direction;
                existing
            }
            None => CoordGuide::new(self.screen_w, self.screen_h, conic, direction),
        };
        coord.editing = true;
        self.coord = Some(coord);
        self.coord_page = self.current_slide;
        self.record_coord_change(before);
        self.conic_menu = None;
        self.select_mode = false;
        self.lasso.clear();
        self.set_tool_mode(0);
    }

    pub fn delete_coord(&mut self) {
        let before = self.coord.take();
        if self.mode == 0 && !self.cursor_available() { self.set_tool_mode(1); }
        self.coord_page = self.current_slide;
        self.record_coord_change(before);
        self.conic_menu = None;
        self.select_mode = false;
        self.lasso.clear();
    }

    /// 放映开始/结束或全屏状态变化只重置透明批注，不影响独立白板。
    pub fn clear_slide_pages(&mut self) {
        crate::wps::wps_log("[PAGE] clear_slide_pages");
        self.slide_cache.clear();
        self.overlay_undo = None;
        self.saved_slide = 1;
        if self.whiteboard { return; }
        self.clear_history.clear();
        self.current_slide = 1;
        self.is_drawing = false;
        self.clear_canvas();
        if self.mode == 0 && !self.collapsed { self.drawing_tools.request_page_update(); }
    }

    pub fn clear_current_strokes(&mut self) {
        if self.floating.is_some() { crate::selection::commit(self); }
        self.stroke_pts.clear();
        if self.whiteboard {
            self.whiteboard_cache.remove(&self.current_slide);
        } else {
            self.slide_cache.remove(&self.current_slide);
        }
        self.canvas.fill(Color::TRANSPARENT);
        self.page_has_ink = false;
        self.clear_undo();
    }

    pub fn toggle_whiteboard(&mut self) {
        if self.is_drawing { crate::paint::commit_stroke(self); }
        self.is_drawing = false;
        self.stroke_pts.clear();
        self.reset_palm_gesture();
        if !self.whiteboard {
            self.save_current_page();
            // Save after committing any floating selection, before load_page
            // clears the active stack. The board starts with its own history.
            self.overlay_undo = Some(OverlayUndo {
                slide: self.current_slide,
                had_ink: self.page_has_ink,
                entries: std::mem::take(&mut self.undo),
            });
            self.saved_slide = self.current_slide;
            self.saved_mode = self.mode;
            self.saved_drawing_tools = self.drawing_tools.expanded();
            self.whiteboard = true;
            self.set_tool_mode(1);
            self.current_slide = self.whiteboard_slide;
            // Whiteboard has no collapse button; make sure it is visible.
            self.set_sidebar_collapsed(false);
        } else {
            // 手动切回普通模式时丢弃白板全部笔迹，但保留透明批注页缓存。
            self.whiteboard_cache.clear();
            self.clear_history.clear_whiteboard();
            self.whiteboard_slide = 1;
            self.whiteboard = false;
            self.set_tool_mode(self.saved_mode);
            self.drawing_tools.set_expanded(self.saved_drawing_tools);
            self.current_slide = self.saved_slide;
        }
        // Each whiteboard session starts fresh.
        self.coord = None;
        self.coord_pages.clear();
        // 整屏网格缓存只在白板里用；退出后必须放掉，否则一块整屏内存常驻。
        self.coord_layer.borrow_mut().take();
        self.coord_page = 1;
        self.conic_menu = None;
        self.select_mode = false;
        self.lasso.clear();
        self.floating = None;
        self.thumbs.clear();
        self.thumb_waiting = None;
        self.thumb_target = None;
        self.thumb_target_at = 0;
        self.wb_limit_msg_until = 0;
        self.load_page(self.current_slide);
        self.restore_transition = Default::default();
        if !self.whiteboard {
            // A missing cached page must not receive partial tiles from its
            // old image. A genuinely blank page can still undo an erasure.
            if let Some(saved) = self.overlay_undo.take() {
                if saved.slide == self.current_slide && saved.had_ink == self.page_has_ink {
                    self.undo = saved.entries;
                }
            }
        }
        if !self.whiteboard && self.mode == 0 && !self.collapsed {
            self.drawing_tools.request_page_update();
        }
    }
}

fn sidebar_button_size(scale: f64) -> i32 {
    // Two additional logical pixels on either side of the face belong to its target.
    (SB_BASE_BTN * scale).round().max(22.0) as i32
}

pub fn sb_height_of(scale: f64) -> i32 {
    let btn = sidebar_button_size(scale);
    22 + 11 * btn + 60 + page_counter_height(scale) + 6
}

fn sb_compact_height_of(scale: f64) -> i32 {
    sb_height_of(scale) - 3 * (sidebar_button_size(scale) + 6)
}

fn page_counter_height(scale: f64) -> i32 {
    sidebar_button_size(scale)
}

// ---------------- 配置持久化（遵循 XDG，兼容原配置） ----------------
fn config_file() -> Option<std::path::PathBuf> {
    dirs::config_dir().filter(|p| p.is_absolute()).map(|p| p.join("sidera/config"))
}

pub fn config_path() -> Option<std::path::PathBuf> {
    config_file()
}

pub fn launched_by_autostart() -> bool {
    std::env::args().any(|arg| arg == "--autostart")
        || std::env::var("SIDERA_AUTOSTART").as_deref() == Ok("1")
}

pub fn load_startup_delay() -> u32 {
    let path = config_file();
    let legacy = dirs::home_dir().map(|home| home.join(".config/sidera/config"));
    let content = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .or_else(|| legacy.and_then(|path| std::fs::read_to_string(path).ok()));
    let Some(content) = content else { return DEFAULT_STARTUP_DELAY; };
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("startupDelay=") {
            if let Ok(n) = value.trim().parse::<u32>() {
                return n.clamp(MIN_STARTUP_DELAY, MAX_STARTUP_DELAY);
            }
        }
    }
    DEFAULT_STARTUP_DELAY
}

/// Read the compatibility preference before the platform backend is created.
/// Missing values keep the default: compatibility off, i.e. prefer GPU.
pub fn load_render_compat() -> bool {
    if let Ok(value) = std::env::var("SIDERA_RENDER") {
        match value.trim().to_ascii_lowercase().as_str() {
            "cpu" => return true,
            "gpu" | "vulkan" | "gl" | "opengl" | "dx12" => return false,
            _ => (),
        }
    }
    let path = config_file();
    let legacy = dirs::home_dir().map(|home| home.join(".config/sidera/config"));
    let content = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .or_else(|| legacy.and_then(|path| std::fs::read_to_string(path).ok()));
    let Some(content) = content else { return false; };
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("renderCompat=") {
            return value.trim() == "1";
        }
    }
    // Migration from the old gpuRender switch: gpuRender=0 meant CPU only.
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("gpuRender=") {
            return value.trim() == "0";
        }
    }
    false
}

pub fn load_render_backend() -> RenderBackend {
    let path = config_file();
    let legacy = dirs::home_dir().map(|home| home.join(".config/sidera/config"));
    let content = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .or_else(|| legacy.and_then(|path| std::fs::read_to_string(path).ok()));
    let Some(content) = content else { return RenderBackend::Auto; };
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("renderBackend=") {
            return RenderBackend::from_key(value);
        }
    }
    RenderBackend::Auto
}

pub fn load_settings(app: &mut App) {
    load_main_settings(app);
    crate::settings_state::load_appearance(app);
    app.settings_ui.theme_from = None;
    app.wps_debug = true;
}

fn load_main_settings(app: &mut App) {
    let Some(path) = config_file() else {
        crate::diag_log::warn("设置未加载：无法确定配置目录");
        return;
    };
    let (content, loaded_path) = match std::fs::read_to_string(&path) {
        Ok(content) => (content, path.clone()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Migrate on the next save without deleting the previous user's file.
            let Some(legacy) = dirs::home_dir().map(|p| p.join(".config/sidera/config")) else {
                crate::diag_log::info("设置未加载：配置文件不存在");
                return;
            };
            let Ok(content) = std::fs::read_to_string(&legacy) else {
                crate::diag_log::info("设置未加载：配置文件不存在");
                return;
            };
            (content, legacy)
        }
        Err(e) => {
            log::warn!("读取设置失败：{e}");
            crate::diag_log::warn(&format!("读取设置失败：{}：{e}", path.display()));
            return;
        }
    };
    parse_settings(app, &content);
    crate::diag_log::info(&format!(
        "设置已加载：{}（theme={} accent={}）",
        loaded_path.display(),
        app.theme.preference.key(),
        app.theme.accent.key()
    ));
}

fn parse_settings(app: &mut App, content: &str) {
    // Earlier builds stored the three eraser widths [30,60,80] by index. This
    // build prepends a 20px tier, so legacy files must shift their index once.
    let legacy_eraser_index = !content.lines().any(|line| line.trim().starts_with("configVersion="));
    let config_version = content.lines().find_map(|line| {
        line.trim().strip_prefix("configVersion=")?.trim().parse::<u32>().ok()
    }).unwrap_or(0);
    // v3 stored the old experimental default (off). Ignore that value once so
    // existing installations pick up the new default-on page cache. A user who
    // turns it off later writes v4 and keeps that choice.
    let legacy_preview_cache_setting = config_version < 4;
    for line in content.lines() {
        let line = line.trim();
        let Some(eq) = line.find('=') else { continue };
        let k = &line[..eq];
        let v = &line[eq + 1..];
        match k {
            "theme" => {
                if let Some(preference) = crate::ui_theme::Preference::parse(v) {
                    app.apply_theme(crate::ui_theme::Theme { preference, ..app.theme });
                }
            }
            "wpsDebug" => app.wps_debug = true,
            "themeAccent" => {
                if let Some(accent) = crate::ui_theme::Accent::parse(v) { app.theme.accent = accent; }
            }
            "wpsTestMode" => app.wps_test_mode = true,
            "startupDelay" => {
                if let Ok(n) = v.parse::<u32>() {
                    app.startup_delay = n.clamp(MIN_STARTUP_DELAY, MAX_STARTUP_DELAY);
                }
            }
            "sidebarExpandMinutes" => {
                if let Ok(minutes) = v.parse::<u32>() { app.sidebar_expand_minutes = minutes.clamp(1,20); }
            }
            "sidebarStartupPosition" => {
                if let Ok(percent) = v.trim().parse::<i32>() {
                    app.sidebar_startup_position = percent.clamp(0, 100) as u8;
                }
            }
            "sbScale" => {
                if let Ok(f) = v.parse::<f64>() {
                    if f.is_finite() { app.sb_scale = f.clamp(0.5, 1.4); }
                }
            }
            "sidebarAlpha" => {
                if let Ok(n) = v.parse::<i32>() {
                    app.sidebar_alpha = n.clamp(30, 255) as u8;
                }
            }
            "fadeToolbarDuringShow" => app.fade_toolbar_during_show = v == "1",
            "toolbarIconsOnly" => app.toolbar_icons_only = v == "1",
            "renderCompat" => app.render_compat = v == "1",
            "renderBackend" => app.render_backend = RenderBackend::from_key(v),
            // Old configs used gpuRender=1 for GPU. Migrate it only when the
            // new key is absent, so a new config always wins.
            "gpuRender" => {
                if !content.contains("renderCompat=") {
                    app.render_compat = v == "0";
                }
            }
            "previewCacheEnabled" => {
                if !legacy_preview_cache_setting {
                    app.preview_cache_enabled = v == "1";
                }
            }
            "previewCachePages" => {
                if let Ok(n) = v.parse::<i32>() { app.preview_cache_pages = n.clamp(1, 5); }
            }
            "whiteboardDots" | "whiteboardDotSize" => {}
            "processBlock" => app.process_block_enabled = v == "1",
            "classroomTimer" => {
                app.classroom_timer_enabled = v == "1";
                if !app.classroom_timer_enabled { app.classroom_timer.disable(); }
            }
            // Pen choices last only for this session; ignore values saved by older versions.
            "penColor" | "penSize" => {}
            "eraserSize" => {
                if let Ok(n) = v.parse::<usize>() {
                    let n = if legacy_eraser_index { n.saturating_add(1) } else { n };
                    app.cur_eraser = n.min(ERASER_SIZES.len() - 1);
                }
            }
            "largeTouchThreshold" => {
                if let Ok(n) = v.parse::<i32>() {
                    app.large_touch_threshold = n.clamp(20, 260) as f64;
                }
            }
            "largeEraseScale10" => {
                if let Ok(n) = v.parse::<i32>() {
                    app.large_erase_scale10 = n.clamp(8, 25);
                }
            }
            "penTapEnabled" => match v {
                "0" => app.pen_tap.enabled = false,
                "1" => app.pen_tap.enabled = true,
                _ => {}
            },
            "penTapMaxMs" => if let Ok(n) = v.parse::<i64>() {
                app.pen_tap.max_ms = n.clamp(PenTapSettings::MIN_MS, PenTapSettings::MAX_MS);
            },
            "penTapFingerPx" => if let Ok(n) = v.parse::<i32>() {
                app.pen_tap.finger_px = n.clamp(0, PenTapSettings::MAX_PX);
            },
            "penTapPointerPx" => if let Ok(n) = v.parse::<i32>() {
                app.pen_tap.pointer_px = n.clamp(0, PenTapSettings::MAX_PX);
            },
            _ => {}
        }
    }
    app.align_sidebar();
}

pub fn save_settings(app: &App) {
    // Unit tests exercise the real settings handlers; never let `cargo test`
    // rewrite the developer's live ~/.config/sidera/config (which previously
    // reset the saved theme accent).
    if cfg!(test) { return; }
    let Some(path) = config_file() else {
        log::warn!("无法确定设置目录");
        crate::diag_log::warn("保存设置失败：无法确定配置目录");
        return;
    };
    if let Err(e) = crate::persistence::atomic_write(&path, serialize_settings(app).as_bytes()) {
        log::warn!("保存设置失败：{e}");
        crate::diag_log::warn(&format!("保存设置失败：{}：{e}", path.display()));
    }
}

fn serialize_settings(app: &App) -> String {
    format!(
        "configVersion=4\nwpsDebug={}\nwpsTestMode={}\nstartupDelay={}\nsidebarExpandMinutes={}\nsidebarStartupPosition={}\nsbScale={:.2}\nsidebarAlpha={}\nfadeToolbarDuringShow={}\ntoolbarIconsOnly={}\nrenderCompat={}\nrenderBackend={}\npreviewCacheEnabled={}\npreviewCachePages={}\nprocessBlock={}\nclassroomTimer={}\neraserSize={}\nlargeTouchThreshold={}\nlargeEraseScale10={}\n\
         penTapEnabled={}\npenTapMaxMs={}\npenTapFingerPx={}\npenTapPointerPx={}\ntheme={}\nthemeAccent={}\n",
        1,
        1,
        app.startup_delay,
        app.sidebar_expand_minutes.clamp(1,20),
        app.sidebar_startup_position,
        app.sb_scale,
        app.sidebar_alpha,
        u8::from(app.fade_toolbar_during_show),
        u8::from(app.toolbar_icons_only),
        u8::from(app.render_compat),
        app.render_backend.key(),
        u8::from(app.preview_cache_enabled),
        app.preview_cache_pages.clamp(1, 5),
        if app.process_block_enabled { 1 } else { 0 },
        u8::from(app.classroom_timer_enabled),
        app.cur_eraser,
        app.large_touch_threshold as i32,
        app.large_erase_scale10,
        u8::from(app.pen_tap.enabled),
        app.pen_tap.max_ms,
        app.pen_tap.finger_px,
        app.pen_tap.pointer_px,
        app.theme.preference.key(),
        app.theme.accent.key(),
    )
}

#[cfg(test)]
mod canvas_tests {
    use super::*;

    #[test]
    fn first_configure_repairs_placeholder_canvas_and_allows_edge_drawing() {
        for (cw, ch) in [(1, 1), (1920, 1), (1, 1080)] {
            let mut app = App::new(Pixmap::new(cw, ch).unwrap(), 1920, 1080);
            app.resize_screen(1920, 1080);
            app.set_scale(1.0);
            assert_eq!((app.canvas.width(), app.canvas.height()), (1920, 1080));

            app.begin_undo();
            crate::paint::stroke_tapered(&mut app, (1890, 1060), (1910, 1060), 6, 6);
            assert!(app.canvas.pixel(1900, 1060).unwrap().alpha() > 0);
            app.undo_last();
            assert!(app.canvas.data().iter().all(|&byte| byte == 0));
        }
    }

    #[test]
    fn repeated_configure_preserves_ink_undo_and_sidebar_position() {
        let mut app = App::new(Pixmap::new(320, 240).unwrap(), 320, 240);
        app.begin_undo();
        crate::paint::stroke_tapered(&mut app, (270, 220), (310, 220), 6, 6);
        app.sb_y = 37;
        let before = app.canvas.data().to_vec();

        app.resize_screen(320, 240);

        assert_eq!(app.canvas.data(), before.as_slice());
        assert!(app.page_has_ink);
        assert_eq!(app.sb_y, 37);
        assert_eq!(app.undo.len(), 1);
        app.undo_last();
        assert!(app.canvas.data().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn configure_and_scale_in_either_order_produce_expected_canvas_size() {
        for (w, h, scale, expected) in [
            (1920, 1080, 1.0, (1920, 1080)),
            (1920, 1080, 1.25, (2400, 1350)),
            (1280, 720, 2.0, (2560, 1440)),
            (1919, 1079, 1.25, (2399, 1349)),
            (1920, 1080, 2.0, (3840, 2160)),
        ] {
            for scale_first in [false, true] {
                let mut app = App::new(Pixmap::new(1, 1).unwrap(), 1920, 1080);
                if scale_first {
                    app.set_scale(scale);
                    app.resize_screen(w, h);
                } else {
                    app.resize_screen(w, h);
                    app.set_scale(scale);
                }
                assert_eq!((app.screen_w, app.screen_h), (w, h));
                assert_eq!((app.canvas.width(), app.canvas.height()), expected);
            }
        }
    }

    #[test]
    fn physical_canvas_at_4k_accepts_ink_in_the_bottom_right_corner() {
        let mut app = App::new(Pixmap::new(3840, 2160).unwrap(), 1920, 1080);
        app.set_scale(2.0);
        assert_eq!((app.canvas.width(), app.canvas.height()), (3840, 2160));
        app.begin_undo();
        crate::paint::stroke_tapered(&mut app, (1890, 1060), (1910, 1060), 6, 6);
        assert!(app.canvas.pixel(3800, 2120).unwrap().alpha() > 0);
        assert!(app.canvas.pixel(1900, 1060).unwrap().alpha() == 0);
    }

    #[test]
    fn invalid_configure_dimensions_leave_existing_canvas_untouched() {
        let mut app = App::new(Pixmap::new(320, 240).unwrap(), 320, 240);
        app.begin_undo();
        crate::paint::stroke_tapered(&mut app, (20, 20), (40, 20), 6, 6);
        let before = app.canvas.data().to_vec();

        for (w, h) in [(0, 240), (-1, 240), (320, 0), (320, -1)] {
            app.resize_screen(w, h);
            assert_eq!((app.screen_w, app.screen_h), (320, 240));
            assert_eq!(app.canvas.data(), before.as_slice());
            assert!(app.page_has_ink);
            assert_eq!(app.undo.len(), 1);
        }
    }
}

#[cfg(test)]
mod whiteboard_tests {
    use super::*;

    fn app_with_ink() -> App {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        app.current_slide = 7;
        draw(&mut app, 20);
        app
    }

    fn draw(app: &mut App, y: i32) {
        app.begin_undo();
        crate::paint::stroke_tapered(app, (20, y), (80, y), 6, 6);
    }

    #[test]
    fn switching_back_discards_whiteboard_ink_and_keeps_overlay() {
        let mut app = app_with_ink();
        let overlay = app.canvas.data().to_vec();
        app.toggle_whiteboard();
        assert_eq!(app.current_slide, 1);
        assert!(!app.page_has_ink);
        draw(&mut app, 40);
        app.save_current_page();
        app.current_slide = 2;
        app.load_page(2);
        draw(&mut app, 60);
        app.whiteboard_bg_index = 0;

        app.toggle_whiteboard();
        assert!(!app.whiteboard);
        assert_eq!(app.current_slide, 7);
        assert_eq!(app.canvas.data(), overlay.as_slice());
        assert!(app.whiteboard_cache.is_empty());
        assert_eq!(app.whiteboard_slide, 1);
        assert_eq!(app.whiteboard_bg_index, 0);

        // Re-entering starts from a blank whiteboard, not the previous session.
        app.toggle_whiteboard();
        assert!(app.whiteboard);
        assert_eq!(app.current_slide, 1);
        assert!(!app.page_has_ink);
        assert!(app.canvas.data().iter().all(|&b| b == 0));
        app.toggle_whiteboard();
        assert_eq!(app.canvas.data(), overlay.as_slice());
    }

    #[test]
    fn whiteboard_edits_never_replace_or_leak_into_overlay_undo() {
        let mut app = app_with_ink();
        let first = app.canvas.clone();
        draw(&mut app, 35);
        app.toggle_whiteboard();
        assert!(!app.can_undo());
        draw(&mut app, 45);
        app.switch_page(2);
        app.set_coord(ConicKind::Ellipse, ConicDirection::Horizontal);
        draw(&mut app, 60);
        assert!(app.can_undo());
        app.toggle_whiteboard();
        app.undo_last();
        assert_eq!(app.canvas.data(), first.data());
        app.undo_last();
        assert!(!app.can_undo() && app.canvas.pixels().iter().all(|p| p.alpha() == 0));

        app.toggle_whiteboard();
        draw(&mut app, 45);
        app.toggle_whiteboard();
        assert!(!app.can_undo());
    }

    #[test]
    fn whiteboard_drops_saved_undo_when_the_overlay_is_invalidated() {
        let mut app = app_with_ink();
        app.toggle_whiteboard();
        app.set_scale(1.5);
        app.toggle_whiteboard();
        assert!(app.page_has_ink && !app.can_undo());

        let mut app = app_with_ink();
        app.toggle_whiteboard();
        app.slide_cache.remove(&7);
        app.toggle_whiteboard();
        assert!(!app.page_has_ink && !app.can_undo());
    }

    #[test]
    fn cleared_whiteboard_page_stays_blank_and_other_pages_survive() {
        for clear in [App::clear_canvas, App::clear_current_strokes] {
            let mut app = app_with_ink();
            app.toggle_whiteboard();
            draw(&mut app, 30);
            let first = app.canvas.data().to_vec();
            app.save_current_page();
            app.current_slide = 2;
            app.load_page(2);
            draw(&mut app, 50);
            clear(&mut app);
            assert_eq!(app.current_slide, 2);
            assert!(!app.page_has_ink);
            assert!(app.canvas.data().iter().all(|&b| b == 0));
            assert!(!app.whiteboard_cache.contains_key(&2));
            app.current_slide = 1;
            app.load_page(1);
            assert_eq!(app.canvas.data(), first.as_slice());
        }
    }

    #[test]
    fn slide_reset_preserves_visible_whiteboard() {
        let mut app = app_with_ink();
        app.toggle_whiteboard();
        app.current_slide = 3;
        draw(&mut app, 40);
        let board = app.canvas.data().to_vec();
        app.clear_slide_pages();
        assert!(app.slide_cache.is_empty());
        assert_eq!(app.current_slide, 3);
        assert_eq!(app.canvas.data(), board.as_slice());
        assert_eq!(app.undo.len(), 1);
        app.toggle_whiteboard();
        assert!(!app.can_undo());
    }

    #[test]
    fn pending_stroke_is_discarded_when_leaving_whiteboard() {
        let mut app = app_with_ink();
        let overlay = app.canvas.data().to_vec();
        app.toggle_whiteboard();
        app.current_slide = 3;
        app.is_drawing = true;
        app.stroke_pts = vec![(20.0, 40.0, 6.0), (80.0, 40.0, 6.0)];
        app.toggle_whiteboard();
        assert!(!app.is_drawing);
        assert!(app.stroke_pts.is_empty());
        assert!(!app.whiteboard);
        assert_eq!(app.current_slide, 7);
        assert_eq!(app.canvas.data(), overlay.as_slice());
        app.toggle_whiteboard();
        assert!(app.whiteboard);
        assert_eq!(app.current_slide, 1);
        assert!(!app.page_has_ink);
        assert!(app.canvas.data().iter().all(|&b| b == 0));
    }
}

#[cfg(test)]
mod clear_restore_tests {
    use super::*;

    fn draw(app: &mut App, y: i32) {
        app.begin_undo();
        crate::paint::stroke_tapered(app, (20, y), (80, y), 6, 6);
    }

    #[test]
    fn clearing_then_restoring_returns_the_exact_canvas_once() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        app.current_slide = 3;
        draw(&mut app, 30);
        let before = app.canvas.data().to_vec();
        app.remember_before_clear();
        app.clear_current_strokes();
        assert!(app.can_restore_cleared());
        assert!(app.restore_cleared());
        assert_eq!(app.canvas.data(), before.as_slice());
        assert!(app.page_has_ink);
        assert!(!app.can_restore_cleared());
        assert!(!app.restore_cleared());
    }

    #[test]
    fn new_ink_after_clearing_disables_restore_until_the_next_clear() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        draw(&mut app, 30);
        app.remember_before_clear();
        app.clear_current_strokes();
        draw(&mut app, 50);
        assert!(!app.can_restore_cleared());
        assert!(!app.restore_cleared());
        let drawn = app.canvas.data().to_vec();
        app.remember_before_clear();
        app.clear_current_strokes();
        assert!(app.restore_cleared());
        assert_eq!(app.canvas.data(), drawn.as_slice());
    }

    #[test]
    fn undoing_new_ink_reenables_restore_without_overwriting_another_page() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        draw(&mut app, 20);
        let original = app.canvas.data().to_vec();
        app.remember_before_clear();
        app.clear_current_strokes();
        draw(&mut app, 50);
        assert!(!app.can_restore_cleared());
        app.undo_last();
        assert!(app.can_restore_cleared() && app.restore_cleared());
        assert_eq!(app.canvas.data(), original.as_slice());
    }

    #[test]
    fn clearing_an_empty_page_keeps_the_previous_snapshot() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        draw(&mut app, 30);
        let before = app.canvas.data().to_vec();
        app.remember_before_clear();
        app.clear_current_strokes();
        app.remember_before_clear(); // empty canvas must not replace the snapshot
        assert!(app.restore_cleared());
        assert_eq!(app.canvas.data(), before.as_slice());
    }

    #[test]
    fn restore_is_bound_to_its_page_and_whiteboard_mode() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        app.current_slide = 3;
        draw(&mut app, 30);
        app.remember_before_clear();
        app.current_slide = 4;
        assert!(!app.can_restore_cleared());
        assert!(!app.restore_cleared());
        app.current_slide = 3;
        app.toggle_whiteboard();
        assert!(!app.can_restore_cleared());
        assert!(!app.restore_cleared());
    }

    #[test]
    fn whiteboard_clear_can_be_restored_without_reaching_overlay_ink() {
        let mut app = App::new(Pixmap::new(100, 80).unwrap(), 100, 80);
        draw(&mut app, 20);
        app.toggle_whiteboard();
        draw(&mut app, 50);
        let board = app.canvas.data().to_vec();
        app.remember_before_clear();
        app.clear_current_strokes();
        assert!(app.restore_cleared());
        assert!(app.whiteboard);
        assert_eq!(app.canvas.data(), board.as_slice());
    }
}

#[cfg(test)]
mod sidebar_idle_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn collapsed_sidebar_becomes_due_after_two_minutes_and_resets_on_expand() {
        let mut app = App::new(Pixmap::new(100, 100).unwrap(), 100, 100);
        app.set_sidebar_collapsed(true);
        let start = app.sidebar_collapsed_since.unwrap();
        assert_eq!(app.sidebar_countdown_at(start), Some(255));
        assert_eq!(app.sidebar_countdown_at(start + Duration::from_secs(60)), Some(128));
        assert!(!app.sidebar_expand_due());
        for minutes in [1, 2, 20] {
            app.sidebar_expand_minutes = minutes;
            let deadline = start + Duration::from_secs(60 * u64::from(minutes));
            assert_eq!(app.sidebar_countdown_at(deadline - Duration::from_nanos(1)), Some(1));
            assert_eq!(app.sidebar_countdown_at(deadline), Some(0));
        }
        app.sidebar_expand_minutes = 2;
        app.sidebar_collapsed_since = Some(Instant::now() - Duration::from_secs(120));
        assert!(app.sidebar_expand_due());
        app.set_sidebar_collapsed(false);
        assert!(!app.sidebar_expand_due());
        assert!(app.sidebar_collapsed_since.is_none());
        assert_eq!(app.sidebar_countdown_at(start), None);
    }
}

#[cfg(test)]
mod undo_tests {
    use super::*;
    use tiny_skia::Color;

    #[test]
    fn tiled_undo_restores_only_saved_tiles() {
        let mut pm = Pixmap::new(300, 300).unwrap();
        pm.fill(Color::TRANSPARENT);
        let mut app = App::new(pm, 300, 300);
        let red = Color::from_rgba8(255, 0, 0, 255);
        let blue = Color::from_rgba8(0, 0, 255, 255);
        app.canvas.fill(red);
        app.begin_undo();
        app.save_undo_rect(100, 100, 130, 130); // 覆盖瓦片 (0,0)
        app.canvas.fill(blue); // 之后整屏变蓝
        app.undo_last();
        let w = app.canvas.width() as usize;
        let px = |x: usize, y: usize| {
            let d = app.canvas.data();
            let i = (y * w + x) * 4;
            (d[i], d[i + 1], d[i + 2], d[i + 3])
        };
        assert_eq!(px(10, 10), (255, 0, 0, 255), "已保存瓦片应恢复为红");
        assert_eq!(px(280, 280), (0, 0, 255, 255), "未保存瓦片区域应保持蓝");
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;
    use crate::ui_theme::{Preference, Theme};

    #[test]
    fn render_compat_is_off_by_default_and_round_trips() {
        let make = || App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        let mut app = make();
        assert!(!app.render_compat);
        assert_eq!(app.render_backend, RenderBackend::Auto);
        app.render_compat = true;
        app.render_backend = RenderBackend::OpenGl;

        let mut loaded = make();
        parse_settings(&mut loaded, &serialize_settings(&app));
        assert!(loaded.render_compat);
        assert_eq!(loaded.render_backend, RenderBackend::OpenGl);

        // Old gpuRender=0 meant "GPU off", so it becomes compatibility mode.
        let mut legacy = make();
        parse_settings(&mut legacy, "gpuRender=0\n");
        assert!(legacy.render_compat);
        let mut legacy = make();
        parse_settings(&mut legacy, "gpuRender=1\n");
        assert!(!legacy.render_compat);
    }

    #[test]
    fn page_cache_defaults_on_and_v3_off_is_migrated() {
        let make = || App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        let mut app = make();
        assert!(app.preview_cache_enabled);

        // v3 wrote the old experimental default; ignore its "off" value once.
        parse_settings(&mut app, "configVersion=3\npreviewCacheEnabled=0\n");
        assert!(app.preview_cache_enabled);

        // A v4 config still lets the user turn it off explicitly.
        let mut current = make();
        parse_settings(&mut current, "configVersion=4\npreviewCacheEnabled=0\n");
        assert!(!current.preview_cache_enabled);
    }

    #[test]
    fn developer_options_preserve_legacy_palm_settings_and_clamp_tap_values() {
        let make = || App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        let mut app = make();
        parse_settings(&mut app, "configVersion=4\nlargeTouchThreshold=73\nlargeEraseScale10=15\n");
        assert_eq!(app.pen_tap, PenTapSettings::default());
        app.pen_tap = PenTapSettings { enabled: false, max_ms: 275, finger_px: 12, pointer_px: 4 };
        let mut loaded = make();
        parse_settings(&mut loaded, &serialize_settings(&app));
        assert_eq!(loaded.pen_tap, app.pen_tap);
        assert_eq!((loaded.large_touch_threshold, loaded.large_erase_scale10), (73.0, 15));
        parse_settings(&mut loaded, "penTapEnabled=?\npenTapMaxMs=9999\npenTapFingerPx=-1\npenTapPointerPx=999\n");
        assert_eq!(loaded.pen_tap, PenTapSettings { enabled: false, max_ms: 500, finger_px: 0, pointer_px: 20 });
    }

    #[test]
    fn sidebar_startup_position_round_trips_independently_of_drag_and_display_size() {
        let mut app = App::new(Pixmap::new(1, 1).unwrap(), 1280, 900);
        parse_settings(&mut app, "sidebarStartupPosition=73\nclassroomTimer=1\nsbScale=1.25\n");
        assert_eq!(app.sb_y, ((900 - app.sb_height()) as f32 * 0.73).round() as i32);
        app.move_sidebar_to(15, app.sb_height());
        app.sidebar_alpha = 200;
        let saved = serialize_settings(&app);
        assert!(saved.contains("sidebarStartupPosition=73\n"));
        assert_eq!(app.sb_y, 15);

        let mut next = App::new(Pixmap::new(1, 1).unwrap(), 1920, 1080);
        parse_settings(&mut next, &saved);
        assert_eq!(next.sidebar_startup_position, 73);
        assert_eq!(next.sb_y, ((1080 - next.sb_height()) as f32 * 0.73).round() as i32);
        next.configure_geometry(640, 360, 1.0);
        assert_eq!(next.sidebar_y(next.sb_height()), 0);
        next.configure_geometry(800, 960, 1.25);
        assert_eq!(next.sb_y, ((960 - next.sb_height()) as f32 * 0.73).round() as i32);
    }

    #[test]
    fn sidebar_startup_position_handles_legacy_configs_and_bounds() {
        for (setting, percent) in [("", 50), ("bad", 50), ("-1", 0), ("0", 0), ("50", 50), ("100", 100), ("101", 100)] {
            let mut app = App::new(Pixmap::new(1, 1).unwrap(), 1280, 901);
            let mut config = String::from("configVersion=4\nsbScale=0.83\n");
            if !setting.is_empty() { config.push_str(&format!("sidebarStartupPosition={setting}\n")); }
            parse_settings(&mut app, &config);
            assert_eq!(app.sidebar_startup_position, percent);
            let travel = app.screen_h - app.sb_height();
            assert_eq!(app.sb_y, (travel as f32 * f32::from(percent) / 100.0).round() as i32);
        }
    }

    #[test]
    fn classroom_timer_setting_defaults_off_and_round_trips() {
        let make = || App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        let mut app = make();
        assert!(!app.classroom_timer_enabled);
        parse_settings(&mut app, "classroomTimer=1\n");
        assert!(app.classroom_timer_enabled);
        assert!(serialize_settings(&app).contains("classroomTimer=1"));
        parse_settings(&mut app, "classroomTimer=0\n");
        assert!(!app.classroom_timer_enabled);
        assert!(serialize_settings(&app).contains("classroomTimer=0"));
    }

    #[test]
    fn preferences_round_trip_without_persisting_system_or_board_state() {
        let make = || App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        let mut legacy = make();
        parse_settings(&mut legacy, "sbScale=1.13\nsidebarAlpha=99\n");
        assert_eq!(legacy.theme.preference, Preference::Light);
        assert_eq!(legacy.whiteboard_bg_index, 1);
        for preference in [Preference::Light, Preference::Dark, Preference::System] {
            for background in 0..WHITEBOARD_COLORS.len() as i32 {
                let mut source = make();
                source.theme = Theme { preference, system_dark: true, ..Default::default() };
                source.whiteboard_bg_index = background;
                source.sb_scale = 1.13;
                let mut loaded = make();
                parse_settings(&mut loaded, &serialize_settings(&source));
                assert_eq!(loaded.theme.preference, preference);
                assert!(!loaded.theme.system_dark);
                assert_eq!(loaded.whiteboard_bg_index, 1);
                assert_eq!(loaded.sb_scale, source.sb_scale);
                assert!(!serialize_settings(&source).contains("whiteboardBackground"));
                // Ignore the withdrawn .32 option, including files saved by it.
                loaded.whiteboard_bg_index = background;
                for old_option in ["theme", "white", "green", "999"] {
                    parse_settings(&mut loaded, &format!("theme=unknown\nwhiteboardBackground={old_option}\n"));
                    assert_eq!(loaded.theme.preference, preference);
                    assert_eq!(loaded.whiteboard_bg_index, background);
                }
            }
        }
    }

    #[test]
    fn toolbar_display_options_are_opt_in_and_round_trip_with_legacy_appearance_settings() {
        let mut app = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        parse_settings(&mut app, "sidebarAlpha=123\nthemeAccent=#12AB34\n");
        assert!(!app.fade_toolbar_during_show);
        assert!(!app.toolbar_icons_only);
        for enabled in [true, false] {
            app.fade_toolbar_during_show = enabled;
            app.toolbar_icons_only = !enabled;
            let mut loaded = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
            parse_settings(&mut loaded, &serialize_settings(&app));
            assert_eq!(loaded.fade_toolbar_during_show, enabled);
            assert_eq!(loaded.toolbar_icons_only, !enabled);
            assert_eq!(loaded.sidebar_alpha, 123);
            assert_eq!(loaded.theme.accent, app.theme.accent);
        }
    }

    #[test]
    fn fresh_defaults_are_pen_five_and_eraser_sixty() {
        let app = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        assert_eq!(app.pen_width(), 5);
        assert_eq!(app.eraser_width(), 60);
    }

    #[test]
    fn pen_choices_are_session_only_and_eraser_choice_roundtrips() {
        let mut source = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        source.cur_color = 5;
        source.cur_pen = 2;
        source.cur_eraser = 0;
        let mut loaded = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        let saved = serialize_settings(&source);
        assert!(!saved.contains("penColor=") && !saved.contains("penSize="));
        parse_settings(&mut loaded, &saved);
        assert_eq!(loaded.cur_color, 0);
        assert_eq!(loaded.cur_pen, 2);
        assert_eq!(loaded.cur_eraser, 0);
        parse_settings(&mut loaded, "penColor=5\npenSize=2\n");
        assert_eq!(loaded.cur_color, 0);
        assert_eq!(loaded.cur_pen, 2);
        // Legacy indexes referred to [30,60,80]; they shift by one for the 20px tier.
        for (legacy, expected) in [("0", 1), ("1", 2), ("2", 3)] {
            let mut app = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
            parse_settings(&mut app, &format!("eraserSize={legacy}\n"));
            assert_eq!(app.cur_eraser, expected, "legacy eraserSize={legacy}");
        }
    }

    #[test]
    fn startup_delay_roundtrips_and_clamps() {
        let mut source = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        source.startup_delay = 15;
        let mut loaded = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
        parse_settings(&mut loaded, &serialize_settings(&source));
        assert_eq!(loaded.startup_delay, 15);
        for (value, expected) in [("1", 5), ("5", 5), ("10", 10), ("20", 20), ("30", 20), ("bad", 10)] {
            let mut app = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
            parse_settings(&mut app, &format!("startupDelay={value}\n"));
            assert_eq!(app.startup_delay, expected, "startupDelay={value}");
        }
    }

    #[test]
    fn theme_accent_roundtrips_through_settings() {
        for accent in [
            crate::ui_theme::Accent::Teal,
            crate::ui_theme::Accent::Blue,
            crate::ui_theme::Accent::Green,
            crate::ui_theme::Accent::Amber,
            crate::ui_theme::Accent::Violet,
            crate::ui_theme::Accent::Rose,
        ] {
            let mut source = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
            source.theme.accent = accent;
            let mut loaded = App::new(Pixmap::new(10, 10).unwrap(), 10, 10);
            parse_settings(&mut loaded, &serialize_settings(&source));
            assert_eq!(loaded.theme.accent, accent);
        }
    }

    #[test]
    fn switching_themes_preserves_ink_pages_undo_and_manual_board_colour() {
        let mut app = App::new(Pixmap::new(120, 100).unwrap(), 120, 100);
        app.begin_undo();
        crate::paint::stroke_tapered(&mut app, (20, 20), (90, 20), 8, 8);
        app.save_current_page();
        let ink = app.canvas.data().to_vec();
        let light_board = app.whiteboard_bg_color();
        let card = crate::splash_paint::Card::new(&crate::text::Fonts { list: vec![] }, None, 8, 8, app.palette());
        app.launch.card.get_mut().replace(card);
        assert!(app.apply_theme(Theme { preference: Preference::Dark, system_dark: false, ..Default::default() }));
        assert!(app.launch.card.borrow().is_none());
        assert_eq!(app.whiteboard_bg_color(), light_board);
        assert_eq!(app.canvas.data(), ink);
        assert_eq!(app.slide_cache.get(&1).unwrap().data(), ink);
        assert_eq!(app.undo.len(), 1);
        app.toggle_whiteboard();
        crate::paint::stroke_tapered(&mut app, (20, 40), (90, 40), 8, 8);
        app.save_current_page();
        let board_ink = app.canvas.data().to_vec();
        app.whiteboard_bg_index = 0;
        let manual_board = app.whiteboard_bg_color();
        app.apply_theme(Theme { preference: Preference::System, system_dark: true, ..Default::default() });
        assert!(app.update_system_theme(false));
        assert_eq!(app.whiteboard_bg_color(), manual_board);
        assert_eq!(app.canvas.data(), board_ink);
        assert_eq!(app.whiteboard_cache.get(&1).unwrap().data(), board_ink);
        app.toggle_whiteboard();
        assert_eq!(app.canvas.data(), ink);
        app.apply_theme(Theme { preference: Preference::Light, system_dark: false, ..Default::default() });
        assert!(!app.update_system_theme(true));
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    #[test]
    fn resize_and_scale_preserve_ink_and_restore_cached_dimensions() {
        let mut canvas = Pixmap::new(20, 10).unwrap();
        canvas.fill(Color::from_rgba8(160, 20, 30, 255));
        let mut app = App::new(canvas, 20, 10);
        app.page_has_ink = true;
        app.slide_cache.insert(7, app.canvas.clone());
        app.configure_geometry(30, 20, 1.5);
        assert_eq!((app.canvas.width(), app.canvas.height()), (45, 30));
        assert!(app.page_has_ink);
        assert!(app.canvas.pixels().iter().all(|p| p.alpha() == 255));
        app.clear_canvas();
        app.load_page(7);
        assert_eq!((app.canvas.width(), app.canvas.height()), (45, 30));
        assert!(app.canvas.pixels().iter().all(|p| p.red() == 160));
        let cached = app.slide_cache.get(&7).unwrap();
        assert_eq!((cached.width(), cached.height()), (20, 10));
    }

    #[test]
    fn invalid_geometry_keeps_existing_canvas() {
        let mut app = App::new(Pixmap::new(20, 10).unwrap(), 20, 10);
        for geometry in [(0, 5, 1.0), (20, 10, f64::NAN), (i32::MAX, i32::MAX, 4.0)] {
            app.configure_geometry(geometry.0, geometry.1, geometry.2);
            assert_eq!((app.screen_w, app.screen_h, app.scale), (20, 10, 1.0));
            assert_eq!((app.canvas.width(), app.canvas.height()), (20, 10));
        }
    }
}
    #[test]
    fn invalid_settings_cannot_produce_nonfinite_toolbar_geometry() {
        let mut app = App::new(Pixmap::new(20, 20).unwrap(), 20, 20);
        for value in ["NaN", "inf", "-inf", "invalid"] {
            parse_settings(&mut app, &format!("sbScale={value}\n"));
            assert_eq!(app.sb_scale, DEFAULT_SB_SCALE);
        }
        parse_settings(&mut app, "sbScale=1.13\nlargeTouchThreshold=9999\nlargeEraseScale10=-9\n");
        assert_eq!(app.sb_scale, 1.13);
        assert_eq!(app.large_touch_threshold, 260.0);
        assert_eq!(app.large_erase_scale10, 8);
    }
