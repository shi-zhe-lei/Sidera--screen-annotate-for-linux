//! The timer uses the same themed surfaces and touch feedback as the sidebars.
use super::*;
use crate::classroom_timer::{Action, Status, PRESETS};

const EDGE_GAP: i32 = 12;
const PANEL_GAP: i32 = 6;
const PANEL_HEIGHT: i32 = 158;
const DISPLAY_HEIGHT: i32 = 62;

fn visible(app: &App) -> bool {
    app.classroom_timer_enabled
        && !app.avoid_active && !app.launch.active() && !app.settings_open
        && !app.process_block_open && !app.confirm_quit && !app.show_diag
        && !app.settings_ui.modal() && !app.show_input_group_prompt
        && app.settings_ui.window_size().is_none()
}

/// The settings panel opens between the two rails, mirrored around the
/// sidebar it was launched from: left opens to the right, right opens to the
/// left, with identical width, height and vertical position.
pub(crate) fn panel_region(app: &App, right: bool) -> Option<R> {
    if !app.classroom_timer_enabled || !app.classroom_timer.open
        || app.timer_panel_right != right || app.collapsed
        || !visible(app) || app.screen_h < PANEL_HEIGHT
    {
        return None;
    }
    let left_rail = sidebar_rect(app, false);
    let right_rail = sidebar_rect(app, true);
    let inner_left = left_rail.x + left_rail.w + PANEL_GAP;
    let inner_right = right_rail.x - PANEL_GAP;
    let width = (inner_right - inner_left).min(264);
    if width < 180 { return None; }
    let (_, button) = expanded_sidebar_buttons(app, false).into_iter().last()?;
    if button.y >= app.screen_h || button.y + button.h <= 0 {
        return None;
    }
    let bottom_limit = app.screen_h - PANEL_HEIGHT;
    let top_limit = (EDGE_GAP + DISPLAY_HEIGHT + PANEL_GAP).min(bottom_limit);
    let x = if right { inner_right - width } else { inner_left };
    Some(R {
        x,
        y: (button.y + button.h - PANEL_HEIGHT).clamp(top_limit, bottom_limit),
        w: width,
        h: PANEL_HEIGHT,
    })
}

pub(crate) fn display_region(app: &App) -> Option<R> {
    if app.classroom_timer.status == Status::Ready || !visible(app) {
        return None;
    }
    let edge = (app.sb_width() + 4).max(app.collapsed_w()) + EDGE_GAP;
    let (w, h) = (168, DISPLAY_HEIGHT);
    (app.screen_w >= 2 * edge + w && app.screen_h >= EDGE_GAP + h)
        .then_some(R { x: app.screen_w - edge - w, y: EDGE_GAP, w, h })
}

fn adjustment_cell(panel: R, index: i32) -> R {
    let column = (panel.w - 28) / 5;
    R { x: panel.x + 6 + index * (column + 4), y: panel.y + 56, w: column, h: 44 }
}

fn buttons_for(p: R) -> impl Iterator<Item = (Action, R)> {
    let column = (p.w - 24) / 3;
    let presets = PRESETS.into_iter().enumerate().map(move |(i, minutes)| {
        (Action::Preset(minutes), R { x: p.x + 6 + i as i32 * (column + 6),
            y: p.y + 6, w: column, h: 44 })
    });
    let adjustments = [(0, -5), (1, -1), (3, 1), (4, 5)]
        .into_iter().map(move |(i, delta)| (Action::AdjustMinutes(delta), adjustment_cell(p, i)));
    let half = (p.w - 18) / 2;
    presets.chain(adjustments).chain([
        (Action::ToggleRun, R { x: p.x + 6, y: p.y + 106, w: half, h: 46 }),
        (Action::Reset, R { x: p.x + 12 + half, y: p.y + 106, w: half, h: 46 }),
    ])
}

pub(super) fn hit(app: &App, x: i32, y: i32) -> Option<Action> {
    for right in [false, true] {
        let Some(panel) = panel_region(app, right) else { continue };
        if !panel.contains(x, y) { continue; }
        return buttons_for(panel).find_map(|(action, rect)| rect.contains(x, y).then_some(action));
    }
    None
}

pub(super) fn control_bounds(app: &App, action: Action) -> Option<R> {
    for right in [false, true] {
        let Some(panel) = panel_region(app, right) else { continue };
        if let Some(rect) = buttons_for(panel).find_map(|(candidate, rect)| (candidate == action).then_some(rect)) {
            return Some(rect);
        }
    }
    None
}

fn draw_panel(app: &App, fonts: &Fonts, ctx: &mut Ctx, panel_rect: R) {
    let timer = &app.classroom_timer;
    let palette = ctx.palette;
    panel(ctx, panel_rect, 12.0, 1.0);
    ctx.text_center(fonts, adjustment_cell(panel_rect, 2), &format!("{} 分", timer.minutes),
        13.0, c(palette.text));
    for (action, rect) in buttons_for(panel_rect) {
        let (label, size) = match action {
            Action::TogglePanel => continue,
            Action::Preset(minutes) => (format!("{minutes} 分钟"), 15.0),
            Action::AdjustMinutes(delta) => (if delta < 0 {
                format!("−{}", delta.unsigned_abs())
            } else {
                format!("+{delta}")
            }, 17.0),
            Action::ToggleRun => (match timer.status {
                Status::Running => "暂停",
                Status::Paused => "继续",
                Status::Ready | Status::Finished => "开始",
            }.into(), 19.0),
            Action::Reset => ("重置".into(), 19.0),
        };
        let control = Control::Timer(action);
        let highlighted = matches!(action, Action::ToggleRun)
            || action == Action::Preset(timer.minutes);
        let (fill, border, ink) = match action {
            _ if !control_enabled(app, control) => (palette.paper, palette.border, palette.muted),
            _ if highlighted => (palette.accent_light, palette.accent_line, palette.text),
            _ => (palette.paper, palette.control_border(), palette.text),
        };
        button_surface(app, ctx, control, rect, 10.0, c(fill), c(border));
        ctx.text_center(fonts, rect, &label, size, c(ink));
    }
}

pub(super) fn draw(app: &App, fonts: &Fonts, ctx: &mut Ctx) {
    let timer = &app.classroom_timer;
    let palette = ctx.palette;
    if let Some(rect) = super::timer_display_region(app) {
        let (fill, border, ink) = match timer.status {
            Status::Finished => (palette.danger_light, palette.danger, palette.danger),
            Status::Paused => (palette.warning_light, palette.warning, palette.text),
            _ => (palette.paper, palette.control_border(), palette.text),
        };
        let (label, size) = if timer.status == Status::Finished {
            ("时间到".into(), 32.0)
        } else {
            (format!("{:02}:{:02}", timer.seconds / 60, timer.seconds % 60), 46.0)
        };
        surface(ctx, rect, 10.0, c(fill), c(border));
        ctx.text_center(fonts, rect, &label, size, c(ink));
    }
    for right in [false, true] {
        if let Some(panel_rect) = panel_region(app, right) {
            draw_panel(app, fonts, ctx, panel_rect);
        }
    }
}
