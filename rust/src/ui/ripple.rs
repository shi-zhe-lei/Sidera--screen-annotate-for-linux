//! Paint-only feedback. All tiles in a frame sample the same elapsed time.
use super::{alpha, App, Ctx, R};

const WAVE_MS: i64 = 580;
const DELAY_MS: i64 = 180;
const REACH: i32 = 42;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Ripple {
    start: Option<i64>,
    elapsed: i64,
}

impl Ripple {
    pub(crate) fn start(&mut self, now: i64) {
        self.start = Some(now);
        self.elapsed = 0;
    }

    pub(crate) fn active(&self) -> bool { self.start.is_some() }

    /// Return true once more on completion to erase the last visible frame.
    pub(crate) fn advance(&mut self, now: i64) -> bool {
        let Some(start) = self.start else { return false };
        let elapsed = now - start;
        if elapsed >= WAVE_MS + DELAY_MS {
            self.start = None;
        } else if elapsed - self.elapsed < 16 {
            return false;
        }
        self.elapsed = elapsed;
        true
    }

    pub(crate) fn bounds(r: R) -> R { expand(r, REACH + 5) }

    fn draw(&self, ctx: &mut Ctx, r: R, radius: f32, from: i32, to: i32) {
        if !self.active() { return; }
        let accent = ctx.palette.accent;
        for delay in [0, DELAY_MS] {
            let t = (self.elapsed - delay) as f32 / WAVE_MS as f32;
            if !(0.0..1.0).contains(&t) { continue; }
            let d = from + ((to - from) as f32 * t * (2.0 - t)).round() as i32;
            let outline = expand(r, d);
            let curve = (radius + d as f32 * 0.7).max(3.0);
            let opacity = (1.0 - t) * if delay == 0 { 1.0 } else { 0.8 };
            ctx.stroke_round(outline, curve, alpha(accent, (48.0 * opacity) as u8), 7.0);
            ctx.stroke_round(outline, curve, alpha(accent, (220.0 * opacity) as u8), 2.0);
        }
    }
}

fn expand(r: R, d: i32) -> R {
    R { x: r.x - d, y: r.y - d, w: r.w + 2 * d, h: r.h + 2 * d }
}

pub(super) fn draw_settings(app: &App, ctx: &mut Ctx) {
    let ripple = &app.settings_ui.ripple;
    if !ripple.active() || !app.preferences_visible() { return; }
    let r = if app.process_block_open { super::process_block_rect(app) } else { super::settings_rect(app) };
    if app.settings_ui.window_size().is_some() {
        // Native surfaces end at the client border. Travel towards that edge
        // without resizing the window or taking input outside the panel.
        ripple.draw(ctx, r, 14.0, -16, -1);
    } else {
        let room = r.x.min(r.y).clamp(8, REACH);
        ripple.draw(ctx, r, 14.0, 2, room);
    }
}

pub(super) fn draw_toolbar(app: &App, ctx: &mut Ctx, right: bool, progress: f32) {
    if !app.toolbar_ripple.active() || (app.avoid_active && !app.settings_open) { return; }
    // Follow the visible housing, including a moving or fully tucked handle.
    let mut r = if progress < 0.5 {
        super::expanded_sidebar_rect(app, right)
    } else {
        super::sidebar_tab_face(app, right)
    };
    let shift = if progress < 0.5 { (r.w + 4) as f32 * progress }
        else { (r.w + 2) as f32 * (1.0 - progress) };
    r.x += shift.round() as i32 * if right { 1 } else { -1 };
    app.toolbar_ripple.draw(ctx, r, (r.w as f32 * 0.27).min(17.0), 2, REACH);
}
