//! Offline artwork preview using the production painters. No desktop backend,
//! application event loop, WPS connection, input injection or test runner.
#![allow(dead_code)]
#[path = "../src/app.rs"] mod app;
#[path = "../src/classroom_timer.rs"] mod classroom_timer;
#[path = "../src/settings_state.rs"] mod settings_state;
#[path = "../src/settings_panel.rs"] mod settings_panel;
#[path = "../src/value_input.rs"] mod value_input;
#[path = "../src/persistence.rs"] mod persistence;
#[path = "../src/process_block.rs"] mod process_block;
#[cfg(unix)]
#[path = "../src/instance.rs"] mod instance;
#[cfg(not(unix))]
mod instance {}
#[path = "../src/selection.rs"] mod selection;
#[path = "../src/conic.rs"] mod conic;
#[path = "../src/page_cache.rs"] mod page_cache;
#[path = "../src/clear_history.rs"] mod clear_history;
#[path = "../src/paint.rs"] mod paint;
#[path = "../src/text.rs"] mod text;
#[path = "../src/toolbar.rs"] mod toolbar;
#[path = "../src/page_picker.rs"] mod page_picker;
#[path = "../src/ui.rs"] mod ui;
#[path = "../src/ui_icons.rs"] mod ui_icons;
#[path = "../src/ui_theme.rs"] mod ui_theme;
#[path = "../src/splash_paint.rs"] mod splash_paint;
#[path = "../src/launch.rs"] mod launch;
mod wps { pub fn wps_log(_: &str) {} }
mod diag_log { pub fn info(_: &str) {} pub fn warn(_: &str) {} }

// Preview examples do not create native settings windows.
#[cfg(unix)]
mod settings_window {
    pub(crate) struct Window;

    impl Window {
        pub(crate) fn logical_size(&self) -> (i32, i32) {
            unreachable!("preview examples do not create native settings windows")
        }
    }
}

use std::path::Path;
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use app::App;
use text::Fonts;
use ui::{Btn, Ctx, R};
use ui_theme::c;
const TEXT: u32 = ui_theme::LIGHT.text;
const MUTED: u32 = ui_theme::LIGHT.muted;

fn fresh() -> App {
    let mut a = App::new(Pixmap::new(1280, 900).unwrap(), 1280, 900);
    a.mode = 1;
    a.drawing_tools.set_expanded(true);
    a.drawing_tools.settle();
    a.wps_connected = true;
    a.wps_page_index = 6;
    a.wps_page_total = 24;
    a.wps_navigation_ready = true;
    a.wps_can_jump = true;
    a.wps_deck_epoch = 1;
    set_presentation(&mut a, ui::PresentationAction::Start);
    a.align_sidebar();
    a
}

fn set_presentation(a: &mut App, action: ui::PresentationAction) {
    a.presentation_action = action;
    a.presentation_transition.set_action_at(action, std::time::Instant::now());
    a.presentation_transition.settle();
}

fn label(pm: &mut Pixmap, fonts: &Fonts, text: &str, x: f32, y: f32, size: f32) {
    fonts.draw(pm, text, x, y, size, c(TEXT), Transform::identity());
}

fn crop(a: &App, fonts: &Fonts, icon: Option<&Pixmap>, r: R) -> Pixmap {
    ui::render_region(a, fonts, icon, r.x, r.y, r.w, r.h).unwrap()
}

fn paste(dest: &mut Pixmap, src: &Pixmap, x: f32, y: f32, scale: f32) {
    dest.draw_pixmap(0, 0, src.as_ref(), &PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear, ..Default::default()
    },
        Transform::from_translate(x, y).pre_scale(scale, scale), None);
}

fn icon(size: u32) -> Option<Pixmap> {
    let image = image::open("../sidera.png").ok()?.to_rgba8();
    let scaled = image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3);
    let mut pm = Pixmap::new(size, size)?;
    for (dst, src) in pm.pixels_mut().iter_mut().zip(scaled.pixels()) {
        *dst = tiny_skia::ColorU8::from_rgba(src[0], src[1], src[2], src[3]).premultiply();
    }
    Some(pm)
}

fn scene(fonts: &Fonts, dark: bool) -> Pixmap {
    let mut pm = Pixmap::new(1280, 900).unwrap();
    pm.fill(c(if dark { 0x193E35 } else { 0xF7F8F3 }));
    let ink = c(if dark { 0xE6F1E7 } else { TEXT });
    fonts.draw(&mut pm, "课堂练习", 380.0, 240.0, 42.0, ink, Transform::identity());
    fonts.draw(&mut pm, "观察图形，想一想还可以怎样解答？", 380.0, 294.0, 25.0, ink, Transform::identity());
    let mut ctx = Ctx { palette: ui_theme::LIGHT, pm: &mut pm, tr: Transform::identity() };
    ctx.stroke_line((460.0, 565.0), (740.0, 565.0), ink, 2.2);
    ctx.stroke_line((460.0, 565.0), (600.0, 355.0), ink, 2.2);
    ctx.stroke_line((600.0, 355.0), (740.0, 565.0), ink, 2.2);
    ctx.text(fonts, "A", 590.0, 338.0, 24.0, ink);
    ctx.text(fonts, "B", 438.0, 592.0, 24.0, ink);
    ctx.text(fonts, "C", 744.0, 592.0, 24.0, ink);
    pm
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: cargo run --example render_ui -- OUTPUT_DIRECTORY");
    let out = Path::new(&out);
    std::fs::create_dir_all(out).unwrap();
    let mut fonts = Fonts::load();
    // Match the installed app even on a build host with different system fonts.
    // An explicit preview font still takes precedence over the packaged one.
    let packaged = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/NotoSansCJKsc-Regular.otf");
    if let Some(path) = std::env::args_os().nth(2).map(std::path::PathBuf::from)
        .or_else(|| packaged.is_file().then_some(packaged)) {
        fonts.list.insert(0, text::load_face(&path).expect("load preview font"));
    }
    let icon = icon(44);
    let mut pointers = Pixmap::new(660, 368).unwrap();
    pointers.fill(c(0xF8F9FA));
    for (row, bg) in [0xF8F9FA, 0x202327].into_iter().enumerate() {
        let y = row as i32 * 184;
        let mut strip = Pixmap::new(660, 184).unwrap();
        strip.fill(c(bg));
        use sidera_core::cursor::ToolCursor;
        for (x, tool) in [(58, ToolCursor::Pen(0xff3030)), (168, ToolCursor::Eraser(20)),
            (264, ToolCursor::Eraser(30)), (392, ToolCursor::Eraser(60)), (560, ToolCursor::Eraser(80))] {
            let img = tool.image(2.0).unwrap().bitmap;
            paste(&mut strip, &img, (x - img.width() as i32 / 2) as f32, 92.0 - img.height() as f32 / 2.0, 1.0);
        }
        paste(&mut pointers, &strip, 0.0, y as f32, 1.0);
    }
    pointers.save_png(out.join("tool-cursors.png")).unwrap();
    let mut erasing = Pixmap::new(660, 392).unwrap();
    erasing.fill(c(0xF8F9FA));
    for (x, text) in [(90.0, "悬停"), (300.0, "擦除中"), (530.0, "松开")] {
        label(&mut erasing, &fonts, text, x, 42.0, 20.0);
    }
    for (row, preference) in [ui_theme::Preference::Light, ui_theme::Preference::Dark].into_iter().enumerate() {
        use sidera_core::cursor::ToolCursor;
        let palette = ui_theme::Theme { preference, ..Default::default() }.palette();
        let mut strip = Pixmap::new(660, 168).unwrap();
        strip.fill(c(if row == 0 { 0xF8F9FA } else { 0x202327 }));
        let idle = ToolCursor::Eraser(60);
        let active = ToolCursor::Erasing { diameter: 60, accent: palette.accent };
        for (x, tool) in [(110, idle), (330, active), (550, idle)] {
            let image = tool.image(2.0).unwrap();
            paste(&mut strip, &image.bitmap, (x - image.hot.0) as f32, (84 - image.hot.1) as f32, 1.0);
        }
        paste(&mut erasing, &strip, 0.0, 56.0 + row as f32 * 168.0, 1.0);
    }
    erasing.save_png(out.join("eraser-accent.png")).unwrap();

    // Same ongoing stroke and toolbar layout in all three frames.
    let mut writing = fresh();
    writing.configure_geometry(400, 680, 1.0);
    writing.begin_undo();
    writing.is_drawing = true;
    writing.last_pen_w = 5;
    writing.last_pt = (288, 252);
    let mut frames = Pixmap::new(1248, 748).unwrap();
    frames.fill(c(0xE8EDE6));
    let nib = sidera_core::cursor::ToolCursor::Pen(0xff2828).image(1.0).unwrap();
    for (column, (caption, point)) in [
        ("从画布起笔", (132, 303)), ("笔尖碰到左侧工具栏", (30, 336)), ("笔尖移开", (265, 424)),
    ].into_iter().enumerate() {
        let start = writing.last_pt;
        paint::stroke_tapered(&mut writing, start, point, 5, 5);
        writing.last_pt = point;
        let x = 12.0 + column as f32 * 412.0;
        label(&mut frames, &fonts, caption, x + 8.0, 36.0, 20.0);
        let mut frame = Pixmap::new(400, 680).unwrap();
        frame.fill(c(0xFFFFFF));
        paste(&mut frame, &crop(&writing, &fonts, None, R { x: 0, y: 0, w: 400, h: 680 }), 0.0, 0.0, 1.0);
        paste(&mut frame, &nib.bitmap, point.0 as f32 - nib.hot.0 as f32, point.1 as f32 - nib.hot.1 as f32, 1.0);
        paste(&mut frames, &frame, x, 56.0, 1.0);
    }
    frames.save_png(out.join("toolbar-during-stroke.png")).unwrap();

    // The settings panel and both rails share the same logical screen.
    let mut startup = App::new(Pixmap::new(1, 1).unwrap(), 1120, 760);
    startup.set_scale(2.0);
    startup.settings_open = true;
    startup.sidebar_alpha = 204;
    startup.set_sidebar_startup_position(75);
    let mut position = Pixmap::new(startup.canvas_w(), startup.canvas_h()).unwrap();
    position.fill(c(0xEFF2F5));
    paste(&mut position, &crop(&startup, &fonts, icon.as_ref(),
        R { x: 0, y: 0, w: startup.screen_w, h: startup.screen_h }), 0.0, 0.0, 1.0);
    position.save_png(out.join("toolbar-startup-position.png")).unwrap();

    let mut attention = fresh();
    attention.settings_open = true;
    attention.settings_ui.tab = settings_state::Tab::General;
    attention.theme.accent = ui_theme::Accent::Blue;
    attention.settings_ui.ripple.start(0);
    attention.settings_ui.ripple.advance(270);
    for (name, relaunch) in [("settings-ripple.png", false), ("relaunch-ripple.png", true)] {
        if relaunch {
            attention.toolbar_ripple.start(0);
            attention.toolbar_ripple.advance(270);
        }
        let mut preview = Pixmap::new(1280, 900).unwrap();
        preview.fill(c(0xEFF1F4));
        paste(&mut preview, &crop(&attention, &fonts, icon.as_ref(),
            R { x: 0, y: 0, w: 1280, h: 900 }), 0.0, 0.0, 1.0);
        preview.save_png(out.join(name)).unwrap();
    }
    let mut settings = fresh();
    settings.settings_open = true;
    settings.settings_ui.dialog = Some(settings_state::Dialog::Developer);
    crop(&settings, &fonts, icon.as_ref(), ui::settings_rect(&settings))
        .save_png(out.join("developer-confirm.png")).unwrap();
    settings.settings_ui.dialog = None;
    settings.settings_ui.tab = settings_state::Tab::Developer;
    crop(&settings, &fonts, icon.as_ref(), ui::settings_rect(&settings))
        .save_png(out.join("developer-options.png")).unwrap();
    let mut eraser = fresh();
    eraser.mode = 2;
    eraser.eraser_popup_visible = true;
    eraser.set_scale(2.0);
    paint::stroke_tapered(&mut eraser, (640, 100), (710, 100), 5, 5);
    let panel = ui::eraser_popup_rect(&eraser).with_paint_margin();
    crop(&eraser, &fonts, None, panel).save_png(out.join("eraser-clear.png")).unwrap();
    eraser.remember_before_clear();
    eraser.clear_current_strokes();
    crop(&eraser, &fonts, None, panel).save_png(out.join("eraser-discard.png")).unwrap();
    // Keep the display scale fixed so the three toolbar sizes are comparable.
    let mut palettes = Pixmap::new(1740, 1330).unwrap();
    palettes.fill(c(0xE8EDE6));
    for (percent, x) in [(50, 44.0), (100, 360.0), (140, 936.0)] {
        let mut a = fresh();
        a.set_scale(2.0);
        a.sb_scale = percent as f64 / 100.0;
        for mode in [1, 2] {
            a.mode = mode;
            a.pen_popup_visible = mode == 1;
            a.eraser_popup_visible = mode == 2;
            let rect = if mode == 1 { ui::pen_popup_rect(&a) } else { ui::eraser_popup_rect(&a) };
            let tile = crop(&a, &fonts, None, rect.with_paint_margin());
            let y = if mode == 1 { 744.0 - tile.height() as f32 } else { 776.0 };
            if mode == 1 {
                label(&mut palettes, &fonts, &format!("{percent}%"), x + 4.0, y - 30.0, 32.0);
            }
            paste(&mut palettes, &tile, x, y, 1.0);
        }
    }
    palettes.save_png(out.join("classroom-palette-scale.png")).unwrap();
    let intro_icon = self::icon(splash_paint::ICON_PIXELS);
    let mut startup_states = Pixmap::new(1200, 800).unwrap();
    startup_states.fill(c(0xE8EDE6));
    for (index, (caption, ms, state)) in [("显示环境", 180, launch::LinkState::Preparing),
        ("批注工具", 510, launch::LinkState::Preparing), ("WPS 未打开", 810, launch::LinkState::Waiting),
        ("WPS 已连接", 950, launch::LinkState::Connected)].into_iter().enumerate() {
        let start = std::time::Instant::now();
        let mut intro = launch::Launch::begin("GNOME 原生 Wayland · 1280 × 900".into(), true, true, start);
        intro.report_link(state, start);
        intro.advance_at(start + std::time::Duration::from_millis(ms));
        let card = splash_paint::draw(&fonts, intro_icon.as_ref(), &intro, launch::CARD_WIDTH as u32, launch::CARD_HEIGHT as u32, ui_theme::LIGHT);
        let (x, y) = (20.0 + (index % 2) as f32 * 600.0, 48.0 + (index / 2) as f32 * 396.0);
        label(&mut startup_states, &fonts, caption, x + 6.0, y - 16.0, 20.0);
        paste(&mut startup_states, &card, x, y, 1.0);
        if state == launch::LinkState::Waiting {
            card.save_png(out.join("classroom-startup.png")).unwrap();
            for (name, palette) in [("startup-light.png", ui_theme::LIGHT), ("startup-dark.png", ui_theme::DARK)] {
                splash_paint::draw(&fonts, intro_icon.as_ref(), &intro,
                    2 * launch::CARD_WIDTH as u32, 2 * launch::CARD_HEIGHT as u32, palette)
                    .save_png(out.join(name)).unwrap();
            }
        }
    }
    startup_states.save_png(out.join("classroom-startup-states.png")).unwrap();
    let compact = || {
        let mut a = fresh();
        a.mode = 0;
        a.drawing_tools.set_expanded(false);
        a.drawing_tools.settle();
        a
    };
    // Leave room for the title, both grips and the vertical displacement during a drag.
    let row_height = compact().sb_height() as u32 + 84;
    let sheet_height = 60 + 2 * row_height;
    let mut reveal = Pixmap::new(1200, sheet_height).unwrap();
    reveal.fill(c(0xE8EDE6));
    label(&mut reveal, &fonts, "启动时从中间向上下展开 · 按钮完整显现", 26.0, 40.0, 27.0);
    for (row, right) in [false, true].into_iter().enumerate() {
        for (column, ms) in [1240, 1280, 1340, 1420, 1520, 1620].into_iter().enumerate() {
            let mut a = compact();
            let start = std::time::Instant::now();
            a.launch = launch::Launch::begin("GNOME 原生 Wayland · 1280 × 900".into(), true, true, start);
            a.launch.report_link(launch::LinkState::Waiting, start);
            a.launch.advance_at(start + std::time::Duration::from_millis(ms));
            let r = ui::sidebar_rect(&a, right).with_paint_margin();
            let x = 28.0 + column as f32 * 197.0;
            let y = 90.0 + row as f32 * row_height as f32;
            label(&mut reveal, &fonts, &format!("{} · {} ms", if right { "右侧" } else { "左侧" }, ms - 1240), x, y, 18.0);
            paste(&mut reveal, &crop(&a, &fonts, intro_icon.as_ref(), r), x + 35.0, y + 18.0, 1.0);
        }
    }
    reveal.save_png(out.join("classroom-startup-reveal.png")).unwrap();
    let mut drag_states = Pixmap::new(960, sheet_height).unwrap();
    drag_states.fill(c(0xE8EDE6));
    label(&mut drag_states, &fonts, "拖拽交互反馈", 26.0, 44.0, 28.0);
    for (row, right) in [false, true].into_iter().enumerate() {
        for (column, title) in ["常态", "按住", "拖动中", "松开"].into_iter().enumerate() {
            let mut a = compact();
            let offset = if column >= 2 { 15 } else { 0 };
            a.sb_y = 180 + offset;
            if column == 1 || column == 2 {
                a.sidebar_drag = Some(ui::SidebarDragFeedback {
                    right,
                });
            }
            let x = 24.0 + column as f32 * 234.0;
            let y = 90.0 + row as f32 * row_height as f32;
            label(&mut drag_states, &fonts, &format!("{} · {title}", if right { "右侧" } else { "左侧" }), x, y, 20.0);
            let r = ui::sidebar_rect(&a, right).with_paint_margin();
            paste(&mut drag_states, &crop(&a, &fonts, None, r), x + 35.0, y + 16.0 + offset as f32, 1.0);
        }
    }
    drag_states.save_png(out.join("classroom-drag-feedback.png")).unwrap();
    let expanded_height = fresh().sb_height() as u32;
    let drawer_scale = 1.2;
    let mut drawer = Pixmap::new(980, 140 + (expanded_height as f32 * drawer_scale).ceil() as u32).unwrap();
    drawer.fill(c(0xE8EDE6));
    label(&mut drawer, &fonts, "绘图工具按需展开", 30.0, 44.0, 30.0);
    for (column, title) in ["默认精简", "展开中", "画笔已选中", "清除后", "白板清除后"].iter().enumerate() {
        let mut a = fresh();
        a.mode = 0;
        a.drawing_tools.set_expanded(false);
        a.drawing_tools.settle();
        let start = std::time::Instant::now();
        if column == 1 || column == 2 {
            a.mode = 1;
            a.drawing_tools.set_expanded_at(true, start);
            a.drawing_tools.advance_at(start + std::time::Duration::from_millis(if column == 1 { 55 } else { 220 }));
        }
        if column >= 3 {
            if column == 4 {
                a.toggle_whiteboard();
                a.tool_selector.advance_at(std::time::Instant::now() + std::time::Duration::from_millis(100));
            }
            paint::stroke_tapered(&mut a, (100, 100), (130, 100), 5, 5);
            a.remember_before_clear();
            a.clear_current_strokes();
            let layout = toolbar::DrawerLayout::for_page(a.whiteboard, a.can_restore_cleared());
            a.drawing_tools.set_layout_at(layout, start);
            a.drawing_tools.settle();
        }
        let x = 26.0 + column as f32 * 194.0;
        label(&mut drawer, &fonts, title, x, 93.0, 22.0);
        let r = ui::sidebar_rect(&a, false).with_paint_margin();
        paste(&mut drawer, &crop(&a, &fonts, None, r), x + 28.0, 119.0, drawer_scale);
    }
    drawer.save_png(out.join("classroom-drawer.png")).unwrap();

    // Sample the real action rows at 2×, including the gap between the keys.
    let mut restore = Pixmap::new(1216, 584).unwrap();
    restore.fill(c(0xE8EDE6));
    for (row, split) in [false, true].into_iter().enumerate() {
        let mut a = fresh();
        a.set_scale(2.0);
        a.whiteboard = true;
        a.toolbar_icons_only = split;
        if split { a.theme.preference = ui_theme::Preference::Dark; }
        let mut start = std::time::Instant::now();
        a.begin_undo();
        paint::stroke_tapered(&mut a, (100, 100), (130, 100), 5, 5);
        a.advance_restore_at(start);
        a.remember_before_clear();
        a.clear_current_strokes();
        a.advance_restore_at(start);
        if split {
            start += std::time::Duration::from_secs(1);
            a.advance_restore_at(start);
            a.begin_undo();
            paint::stroke_tapered(&mut a, (100, 100), (130, 100), 5, 5);
        }
        let y = 36.0 + row as f32 * 282.0;
        label(&mut restore, &fonts, if split { "重新落笔 · 仅图标" } else { "白板清空 · 图标和文字" }, 28.0, y, 21.0);
        for (col, ms) in (0..=180).step_by(30).enumerate() {
            a.advance_restore_at(start + std::time::Duration::from_millis(ms));
            let area = ui::drawing_actions_rect(&a, split);
            let rail = ui::sidebar_rect(&a, split);
            let r = R { x: rail.x, w: rail.w, y: area.y - 5, h: area.h + 10 };
            let x = 26.0 + col as f32 * 175.0;
            paste(&mut restore, &crop(&a, &fonts, None, r), x, y + 16.0, 1.0);
            if row == 1 { label(&mut restore, &fonts, &format!("{ms} ms"), x + 24.0, 568.0, 17.0); }
        }
    }
    restore.save_png(out.join("classroom-restore-transition.png")).unwrap();

    // Fixed animation-time snapshots near the bottom edge; no desktop or input.
    let mut bottom = Pixmap::new(940, 126 + expanded_height).unwrap();
    bottom.fill(c(0xE8EDE6));
    label(&mut bottom, &fonts, "贴底展开时向上让位，完整留在屏幕内", 26.0, 44.0, 28.0);
    for (i, ms) in [0, 35, 70, 120, 220].into_iter().enumerate() {
        let mut a = fresh();
        a.drawing_tools.set_expanded(false); a.drawing_tools.settle();
        a.sb_y = a.screen_h - a.sb_height();
        let start = std::time::Instant::now();
        a.drawing_tools.set_expanded_at(true, start);
        a.drawing_tools.advance_at(start + std::time::Duration::from_millis(ms));
        let mut r = ui::sidebar_transition_rect(&a, false);
        r.h = r.h.min(a.screen_h - r.y);
        let x = 44.0 + i as f32 * 182.0;
        label(&mut bottom, &fonts, &format!("{ms} ms"), x, 88.0, 20.0);
        paste(&mut bottom, &crop(&a, &fonts, None, r), x, 106.0, 1.0);
    }
    bottom.save_png(out.join("classroom-drawer-bottom.png")).unwrap();
    // Static comparison of real toolbar controls, without input or a backend.
    let mut selection = Pixmap::new(720, 410).unwrap();
    selection.fill(c(0xE8EDE6));
    label(&mut selection, &fonts, "工具选中状态", 30.0, 43.0, 28.0);
    for (column, title) in ["光标选中", "画笔选中", "橡皮选中", "白板模式"].iter().enumerate() {
        let mut a = fresh();
        a.mode = column.min(2) as i32;
        if column == 3 {
            a.toggle_whiteboard();
            a.tool_selector.advance_at(std::time::Instant::now() + std::time::Duration::from_millis(100));
        }
        let x = 36.0 + column as f32 * 174.0;
        label(&mut selection, &fonts, title, x, 87.0, 20.0);
        for (row, button) in [Btn::Cursor, Btn::Pen, Btn::Eraser, Btn::Whiteboard].iter().enumerate() {
            let Some((_, r)) = ui::sidebar_buttons(&a, false).into_iter().find(|(b, _)| b == button) else { continue };
            paste(&mut selection, &crop(&a, &fonts, None, r), x + 18.0, 108.0 + row as f32 * 70.0, 1.5);
        }
    }
    selection.save_png(out.join("classroom-selection.png")).unwrap();

    let mut board_tools = Pixmap::new(600, 654).unwrap();
    board_tools.fill(c(0xF2F4F6));
    for (column, title) in ["普通白板", "编辑图形", "完成编辑"].iter().enumerate() {
        let mut a = fresh();
        a.toggle_whiteboard();
        if column != 0 {
            a.set_coord(app::ConicKind::Ellipse, app::ConicDirection::Horizontal);
            if column == 2 {
                a.coord.as_mut().unwrap().editing = false;
                a.set_tool_mode(1);
            }
        }
        a.drawing_tools.settle();
        a.tool_selector.advance_at(std::time::Instant::now() + std::time::Duration::from_millis(100));
        let rail = ui::sidebar_rect(&a, false);
        let x = 100.0 + column as f32 * 200.0;
        label(&mut board_tools, &fonts, title, x - 40.0, 38.0, 20.0);
        let top = 60.0 + if a.cursor_available() { 0.0 } else { (a.sb_btn() + 6) as f32 };
        paste(&mut board_tools, &crop(&a, &fonts, None, rail.with_paint_margin()),
            x - rail.w as f32 / 2.0 - 2.0, top, 1.0);
    }
    board_tools.save_png(out.join("whiteboard-tools.png")).unwrap();

    let mut counters = Pixmap::new(840, 340).unwrap();
    counters.fill(c(0xE8EDE6));
    label(&mut counters, &fonts, "上下翻页之间的页码", 30.0, 42.0, 28.0);
    for (column, title) in ["WPS 联动", "未联动", "白板", "长文档", "小工具栏"].iter().enumerate() {
        let mut a = fresh();
        match column {
            1 => a.wps_connected = false,
            2 => { a.toggle_whiteboard(); a.current_slide = 3; },
            3 | 4 => { a.wps_page_index = 108; a.wps_page_total = 240; },
            _ => {},
        }
        if column == 4 { a.sb_scale = 0.6; }
        let buttons = ui::sidebar_buttons(&a, false);
        let prev = buttons.iter().find(|(b, _)| *b == Btn::Prev).unwrap().1;
        let next = buttons.iter().find(|(b, _)| *b == Btn::Next).unwrap().1;
        let sidebar = ui::sidebar_rect(&a, false);
        let r = R { x: sidebar.x, y: prev.y - 5, w: sidebar.w, h: next.y + next.h - prev.y + 10 };
        let x = 26.0 + column as f32 * 164.0;
        label(&mut counters, &fonts, title, x, 86.0, 20.0);
        paste(&mut counters, &crop(&a, &fonts, None, r), x + 24.0, 110.0, 1.6);
    }
    counters.save_png(out.join("classroom-pages.png")).unwrap();

    let mut steps = Pixmap::new(704, 380).unwrap();
    steps.fill(c(0xE8EDE6));
    let mut a = fresh();
    a.configure_geometry(600, 720, 2.0);
    set_presentation(&mut a, ui::PresentationAction::End);
    a.wps_real_pos = 1;
    a.wps_page_index = 1;
    a.wps_page_total = 6;
    for (column, first) in [true, false].into_iter().enumerate() {
        let x = 42.0 + column as f32 * 350.0;
        let title = if first { "放映起点" } else { "已播放一步动画" };
        label(&mut steps, &fonts, title, x + 134.0 - fonts.text_width(title, 22.0) / 2.0, 42.0, 22.0);
        a.wps_at_show_start = first;
        for dark in [false, true] {
            a.theme.preference = if dark { ui_theme::Preference::Dark } else { ui_theme::Preference::Light };
            let rail = ui::sidebar_rect(&a, dark);
            let key = |b| ui::control_rect(&a, ui::Control::Sidebar(b, dark)).unwrap();
            let (prev, next) = (key(Btn::Prev), key(Btn::Next));
            let r = R { x: rail.x, y: prev.y - 5, w: rail.w, h: next.y + next.h - prev.y + 10 };
            paste(&mut steps, &crop(&a, &fonts, None, r), x + if dark { 156.0 } else { 0.0 }, 68.0, 1.0);
        }
    }
    steps.save_png(out.join("classroom-previous-step.png")).unwrap();

    let mut transitions = Pixmap::new(1060, 950).unwrap();
    transitions.fill(c(0xE8EDE6));
    label(&mut transitions, &fonts, "放映按钮  /  240 毫秒淡出淡入", 32.0, 52.0, 30.0);
    let actions = [ui::PresentationAction::Escape, ui::PresentationAction::Start, ui::PresentationAction::End];
    let names = ["Esc", "开始放映", "结束放映"];
    for (column, ms) in [0, 60, 120, 180, 240].into_iter().enumerate() {
        label(&mut transitions, &fonts, &format!("{ms} ms"), 340.0 + column as f32 * 140.0, 98.0, 19.0);
    }
    for (row, (from, to)) in [(0, 1), (1, 2), (2, 1), (1, 0), (2, 0), (0, 2)].into_iter().enumerate() {
        let y = 130.0 + row as f32 * 132.0;
        label(&mut transitions, &fonts, &format!("{} → {}", names[from], names[to]), 32.0, y + 43.0, 21.0);
        for (column, ms) in [0, 60, 120, 180, 240].into_iter().enumerate() {
            let mut a = fresh();
            set_presentation(&mut a, actions[from]);
            let start = std::time::Instant::now();
            a.presentation_action = actions[to];
            a.presentation_transition.set_action_at(actions[to], start);
            a.presentation_transition.advance_at(start + std::time::Duration::from_millis(ms));
            let r = ui::sidebar_buttons(&a, false).into_iter().find(|(b, _)| *b == Btn::Exit).unwrap().1;
            paste(&mut transitions, &crop(&a, &fonts, None, r), 340.0 + column as f32 * 140.0, y, 2.0);
        }
    }
    transitions.save_png(out.join("classroom-presentation-transition.png")).unwrap();

    let mut wheels = Pixmap::new(1160, 520).unwrap();
    wheels.fill(c(0xE8EDE6));
    label(&mut wheels, &fonts, "页码拨轮  /  选择后确认跳转", 28.0, 44.0, 30.0);
    for (column, (title, page, total, fraction)) in [
        ("首页边界", 1, 24, 0.0), ("选中与相邻页", 12, 24, 0.0),
        ("滚动途中", 108, 240, 0.38), ("白板末页", 10, 10, 0.0),
    ].into_iter().enumerate() {
        let mut a = fresh();
        a.whiteboard = column == 3;
        let source = if a.whiteboard { page_picker::Source::Whiteboard } else { page_picker::Source::Wps(1) };
        let mut picker = page_picker::PagePicker::new(page, total, source);
        picker.position += fraction;
        a.page_picker = Some(picker);
        label(&mut wheels, &fonts, title, 24.0 + column as f32 * 286.0, 84.0, 20.0);
        let r = ui::page_picker_rect(&a);
        paste(&mut wheels, &crop(&a, &fonts, None, r), 24.0 + column as f32 * 286.0, 108.0, 1.0);
    }
    wheels.save_png(out.join("classroom-page-wheel.png")).unwrap();
    for right in [false, true] {
        let mut a = fresh();
        a.mode = 0; a.popup_on_right = right;
        a.page_picker = Some(page_picker::PagePicker::new(6, 24, page_picker::Source::Wps(1)));
        let mut pm = scene(&fonts, false);
        paste(&mut pm, &ui::render_region(&a, &fonts, None, 0, 0, 1280, 900).unwrap(), 0.0, 0.0, 1.0);
        pm.save_png(out.join(if right { "classroom-page-wheel-right.png" } else { "classroom-page-wheel-left.png" })).unwrap();
    }

    let mut board = Pixmap::new(1440, 1120).unwrap();
    board.fill(c(0xE8EDE6));
    label(&mut board, &fonts, "Sidera  /  课堂浅色界面", 44.0, 64.0, 40.0);
    fonts.draw(&mut board, "暖白面板 · 蓝绿选中态 · 清晰的触摸反馈", 46.0, 103.0, 22.0, c(MUTED), Transform::identity());
    label(&mut board, &fonts, "工具栏与按下状态", 44.0, 151.0, 21.0);
    for i in 0..3 {
        let mut a = fresh();
        a.mode = if i == 1 { 2 } else { 1 };
        a.cur_eraser = 2;
        set_presentation(&mut a, [ui::PresentationAction::Start, ui::PresentationAction::End, ui::PresentationAction::Escape][i]);
        if i == 2 { a.press = Some(ui::PressFeedback::new(ui::Control::Sidebar(Btn::Pen, false))); }
        let pm = crop(&a, &fonts, None, ui::sidebar_rect(&a, false));
        paste(&mut board, &pm, 48.0 + i as f32 * 76.0, 174.0, 1.0);
    }
    label(&mut board, &fonts, "画笔与橡皮", 300.0, 151.0, 21.0);
    let mut a = fresh();
    a.pen_popup_visible = true;
    paste(&mut board, &crop(&a, &fonts, None, ui::pen_popup_rect(&a)), 300.0, 174.0, 1.0);
    a.pen_popup_visible = false; a.eraser_popup_visible = true; a.cur_eraser = 1;
    paste(&mut board, &crop(&a, &fonts, None, ui::eraser_popup_rect(&a)), 582.0, 174.0, 1.0);

    label(&mut board, &fonts, "笔尖跟随颜色（图标放大展示）", 300.0, 540.0, 21.0);
    for i in 0..10 {
        let mut a = fresh(); a.cur_color = i;
        let r = ui::sidebar_buttons(&a, false).into_iter().find(|(b, _)| *b == Btn::Pen).unwrap().1;
        paste(&mut board, &crop(&a, &fonts, None, r), 300.0 + i as f32 * 54.0, 562.0, 1.35);
    }
    label(&mut board, &fonts, "小 / 中 / 大 · 点击范围保持一致", 300.0, 658.0, 21.0);
    for i in 0..3 {
        let mut a = fresh(); a.mode = 2; a.cur_eraser = i;
        let r = ui::sidebar_buttons(&a, false).into_iter().find(|(b, _)| *b == Btn::Eraser).unwrap().1;
        paste(&mut board, &crop(&a, &fonts, None, r), 300.0 + i as f32 * 70.0, 680.0, 1.5);
    }
    label(&mut board, &fonts, "更多窗口沿用相同的视觉规则", 300.0, 831.0, 21.0);
    let mut a = fresh(); a.confirm_quit = true;
    paste(&mut board, &crop(&a, &fonts, None, ui::confirm_rect(&a)), 300.0, 858.0, 1.0);
    label(&mut board, &fonts, "设置", 908.0, 151.0, 21.0);
    let mut a = fresh(); a.settings_open = true;
    paste(&mut board, &crop(&a, &fonts, icon.as_ref(), ui::settings_rect(&a)), 908.0, 174.0, 1.0);
    a.set_scale(1.5);
    crop(&a, &fonts, icon.as_ref(), ui::settings_rect(&a)).save_png(out.join("classroom-settings.png")).unwrap();
    let start = std::time::Instant::now();
    let mut intro = launch::Launch::begin("GNOME 原生 Wayland · 1280 × 900".into(), true, true, start);
    intro.report_link(launch::LinkState::Waiting, start);
    intro.advance_at(start + std::time::Duration::from_millis(810));
    paste(&mut board, &splash_paint::draw(&fonts, intro_icon.as_ref(), &intro, launch::CARD_WIDTH as u32,
        launch::CARD_HEIGHT as u32, ui_theme::LIGHT), 990.0, 882.0, 0.46);
    board.save_png(out.join("classroom-overview.png")).unwrap();

    for dark in [false, true] {
        let mut a = fresh(); a.pen_popup_visible = !dark; a.eraser_popup_visible = dark;
        a.mode = if dark { 2 } else { 1 }; a.cur_eraser = 2;
        let mut pm = scene(&fonts, dark);
        paste(&mut pm, &ui::render_region(&a, &fonts, icon.as_ref(), 0, 0, 1280, 900).unwrap(), 0.0, 0.0, 1.0);
        pm.save_png(out.join(if dark { "classroom-dark-background.png" } else { "classroom-light-background.png" })).unwrap();
    }
    let mut a = fresh(); a.show_diag = true;
    let mut tucked = fresh(); tucked.mode = 0; tucked.set_sidebar_collapsed(true); tucked.sidebar_anim_start = None;
    let mut collapsed_scene = scene(&fonts, false);
    paste(&mut collapsed_scene, &ui::render_region(&tucked, &fonts, None, 0, 0, 1280, 900).unwrap(), 0.0, 0.0, 1.0);
    collapsed_scene.save_png(out.join("classroom-collapsed.png")).unwrap();
    for right in [false, true] {
        let tab = ui::sidebar_rect(&tucked, right);
        crop(&tucked, &fonts, None, tab).save_png(out.join(if right { "classroom-tab-right.png" } else { "classroom-tab-left.png" })).unwrap();
    }
    a.diag_text = "Sidera\n桌面：GNOME 原生 Wayland\n分辨率：1920 × 1080\nWPS 联动：已启用\n一行很长的诊断信息用于静态排版预览：这段文字不应越过面板右边缘或覆盖旁边的桌面内容。".into();
    crop(&a, &fonts, None, ui::diag_rect(&a)).save_png(out.join("classroom-diagnostics.png")).unwrap();
    // 0.6 / 1.0 / 1.4 and fractional physical scales: static rasterization only.
    for (index, scale, dpi) in [(0, 0.6, 1.0), (1, 1.0, 1.25), (2, 1.4, 2.0)] {
        let mut a = fresh(); a.sb_scale = scale; a.set_scale(dpi); a.mode = 2; a.cur_eraser = 2;
        crop(&a, &fonts, None, ui::sidebar_rect(&a, false))
            .save_png(out.join(format!("classroom-toolbar-scale-{index}.png"))).unwrap();
    }
    println!("Static UI artwork written to {}", out.display());
}
