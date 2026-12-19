//! Startup artwork and the small live strip repainted as initialization progresses.
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LineCap, LineJoin, Paint, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};
use crate::app::{ConicDirection, VERSION};
use crate::launch::{Detail, Launch, CARD_HEIGHT, CARD_WIDTH};
use crate::text::Fonts;
use crate::ui::{whiteboard_symbol, Ctx, R, WhiteboardControl};
use crate::ui_icons::{self, Glyph};
use crate::ui_theme::{self as theme, c};

const ICON_SIZE: u32 = 72;
pub const ICON_PIXELS: u32 = 2 * ICON_SIZE;
const ART_HEIGHT: i32 = 224;
const INSET: i32 = 30;
const TRACK: R = R { x: INSET, y: 246, w: CARD_WIDTH - 2 * INSET, h: 4 };
const STATUS: R = R { x: INSET - 1, y: 256, w: TRACK.w + 2, h: 31 };

fn draw_cover(ctx: &mut Ctx, icon: Option<&Pixmap>) {
    let (w, h) = (CARD_WIDTH as f32, ART_HEIGHT as f32);
    let mut outline = PathBuilder::new();
    outline.move_to(0.0, h);
    outline.line_to(0.0, 12.0);
    outline.quad_to(0.0, 0.0, 12.0, 0.0);
    outline.line_to(w - 12.0, 0.0);
    outline.quad_to(w, 0.0, w, 12.0);
    outline.line_to(w, h);
    outline.close();
    let light = Point::from_xy(w * 0.32, 0.0);
    let shader = RadialGradient::new(light, light, w * 0.76, vec![
        GradientStop::new(0.0, c(0x1E7664)),
        GradientStop::new(0.55, c(0x115650)),
        GradientStop::new(1.0, c(0x0A383E)),
    ], SpreadMode::Pad, Transform::identity()).unwrap();
    ctx.pm.fill_path(&outline.finish().unwrap(), &Paint { shader, ..Paint::default() },
        FillRule::Winding, ctx.tr, None);
    draw_pattern(ctx);

    // Centre the icon and lettering as a single unit. Keep the lettering
    // centred on its own if the platform could not supply the icon.
    let prefix = if icon.is_some() { ICON_SIZE as f32 + 18.0 } else { 0.0 };
    let x = (w - prefix - 170.0) / 2.0;
    if let Some(icon) = icon {
        let size = ICON_SIZE as f32;
        let tr = ctx.tr.pre_translate(x, (h - size) / 2.0)
            .pre_scale(size / icon.width() as f32, size / icon.height() as f32);
        ctx.pm.draw_pixmap(0, 0, icon.as_ref(), &PixmapPaint {
            quality: FilterQuality::Bilinear, ..Default::default()
        }, tr, None);
    }
    draw_wordmark(ctx, x + prefix, h / 2.0 - 25.0);
}

fn draw_pattern(ctx: &mut Ctx) {
    use Glyph::*;
    use WhiteboardControl::{Ellipse, Empty, Hyperbola, Parabola, Select};

    // Centre, size and tilt in the cover's logical coordinates. The gap
    // between the inner columns belongs to the brand, even on a small screen.
    let tools = [
        (Board, 32, 29, 34, -12), (Up, 89, 21, 26, 10), (Restore, 146, 34, 25, -16),
        (Cursor, 203, 26, 32, 12), (Pen, 314, 30, 35, 9), (Down, 365, 22, 25, -10),
        (Screenshot, 418, 34, 30, 12), (CollapseRight, 471, 23, 23, -12), (Clock, 528, 30, 30, 9),
        (Check, 18, 70, 26, -9), (Pen, 65, 72, 40, -8),
        (BoardColor, 445, 74, 23, -12), (Eraser, 495, 74, 37, -8), (Down, 542, 74, 25, 9),
        (CollapseLeft, 29, 115, 26, -10), (Screenshot, 91, 116, 32, 10),
        (Board, 468, 115, 35, -10), (Cursor, 528, 118, 36, 12),
        (CloseBoard, 18, 158, 18, -9), (Clock, 60, 157, 32, 12), (Eraser, 116, 156, 26, -14),
        (Undo, 443, 155, 25, 10), (Restore, 540, 161, 28, 9),
        (Cursor, 29, 201, 30, -10), (BoardColor, 88, 200, 24, 8), (Trash, 146, 193, 27, -10),
        (StartShow, 198, 199, 22, 6), (Check, 309, 196, 28, -10),
        (EndShow, 416, 197, 21, 12), (Pen, 472, 196, 34, 8), (Up, 528, 202, 27, -9),
    ];
    let palette = theme::Palette {
        paper: 0x205F56, accent_light: 0x397B69, eraser: 0x307566, ..ctx.palette
    };
    for (tool, x, y, size, angle) in tools {
        let radius = size as f32 * 0.5;
        let tr = ctx.tr.pre_translate(x as f32, y as f32).pre_rotate(angle as f32);
        let mut tile = Ctx { pm: ctx.pm, tr, palette };
        let ink = theme::alpha(0xA7E7CB, if size >= 30 { 74 } else { 51 });
        ui_icons::draw(&mut tile, tool, -radius, -radius, size as f32, ink, theme::alpha(0xD0F2CE, 86));
    }
    for (tool, x, y, size, angle) in [
        (Ellipse, 258, 22, 26, -15), (Hyperbola, 115, 72, 23, 12),
        (Select, 497, 158, 30, 12), (Empty, 252, 191, 29, -9), (Parabola, 366, 200, 25, 10),
    ] {
        let radius = size as f32 * 0.5;
        let tr = ctx.tr.pre_translate(x as f32, y as f32).pre_rotate(angle as f32);
        let mut tile = Ctx { pm: ctx.pm, tr, palette };
        whiteboard_symbol(&mut tile, tool, ConicDirection::Horizontal,
            -radius, -radius, size as f32, 0x438578);
    }
}

// Sidera lettering follows the round ends of the S in the application icon.
// Vector paths keep its shape and spacing independent of desktop fonts.
fn draw_wordmark(ctx: &mut Ctx, x: f32, y: f32) {
    let mut p = PathBuilder::new();
    // S
    p.move_to(27.0, 6.5);
    p.cubic_to(20.0, 0.6, 4.0, 1.5, 4.0, 12.4);
    p.cubic_to(4.0, 24.4, 28.0, 19.2, 28.0, 31.8);
    p.cubic_to(28.0, 43.0, 11.2, 45.0, 3.0, 37.4);
    // i
    p.move_to(40.0, 15.0);
    p.line_to(40.0, 41.0);
    // d
    p.move_to(76.0, 3.0);
    p.line_to(76.0, 41.0);
    p.push_circle(62.7, 28.0, 13.3);
    // e
    p.move_to(86.0, 27.0);
    p.line_to(110.0, 27.0);
    p.cubic_to(110.0, 10.0, 85.4, 10.0, 85.4, 28.0);
    p.cubic_to(85.4, 41.0, 99.0, 45.0, 107.3, 38.0);
    // r
    p.move_to(120.0, 15.0);
    p.line_to(120.0, 41.0);
    p.move_to(120.0, 27.0);
    p.cubic_to(120.0, 19.0, 125.8, 14.5, 133.0, 14.5);
    // a
    p.push_circle(153.7, 28.0, 13.3);
    p.move_to(167.0, 15.0);
    p.line_to(167.0, 41.0);
    let mut paint = Paint::default();
    paint.set_color(c(0xFAFFF9));
    ctx.pm.stroke_path(&p.finish().unwrap(), &paint, &Stroke {
        width: 5.7, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default()
    }, ctx.tr.pre_translate(x, y), None);
    ctx.fill_circle(x + 40.0, y + 4.0, 3.7, c(0xA4E8C9));
}

const AUTHOR: &str = "作者 Carl_Jin";
const CREDITS: &str = "作者 Carl_Jin  ·  开发 Gary_6Stones  ·  顾问 ofkuyu";

fn footer_layout(fonts: &Fonts, scale: f32, version: &str) -> (f32, &'static str) {
    // On narrow displays, shorten the credit before shrinking the labels.
    let size = ((12.0 * scale).round().max(9.0) / scale).min(18.0);
    let fits = scale >= 0.8 && fonts.text_width(version, size) + 32.0
        + fonts.text_width(CREDITS, size) <= TRACK.w as f32;
    (size, if fits { CREDITS } else { AUTHOR })
}

fn draw_footer(ctx: &mut Ctx, fonts: &Fonts) {
    let version = format!("v{VERSION}");
    let (size, credits) = footer_layout(fonts, ctx.tr.sx, &version);
    let ink = c(ctx.palette.muted);
    ctx.text(fonts, &version, INSET as f32, 311.0, size, ink);
    let right = (CARD_WIDTH - INSET) as f32 - fonts.text_width(credits, size);
    ctx.text(fonts, credits, right, 311.0, size, ink);
}

// Keep one physical-resolution surface per display. Only the track and changed
// status text get repainted; fading reuses the fully composited pixels.
pub(crate) struct Card {
    pub(crate) pixels: Pixmap,
    transform: Transform,
    palette: theme::Palette,
    filled: Option<i32>,
    detail: Option<Detail>,
}

impl Card {
    pub(crate) fn new(fonts: &Fonts, icon: Option<&Pixmap>, w: u32, h: u32, palette: theme::Palette) -> Self {
        let mut pixels = Pixmap::new(w.max(1), h.max(1)).unwrap();
        let scale = (pixels.width() as f32 / CARD_WIDTH as f32).min(pixels.height() as f32 / CARD_HEIGHT as f32);
        let transform = Transform::from_scale(scale, scale);
        let mut ctx = Ctx { palette, pm: &mut pixels, tr: transform };
        // The artwork owns the top corners. Paper behind its antialiased edge
        // would leave a pale fringe on a dark desktop in the light theme.
        ctx.fill_round(R { x: 0, y: ART_HEIGHT - 12, w: CARD_WIDTH, h: CARD_HEIGHT - ART_HEIGHT + 12 }, 12.0, c(palette.paper));

        draw_cover(&mut ctx, icon);
        draw_footer(&mut ctx, fonts);

        Self { pixels, transform, palette, filled: None, detail: None }
    }

    pub(crate) fn update(&mut self, fonts: &Fonts, launch: &Launch) {
        let filled = (launch.progress() * TRACK.w as f32).round() as i32;
        let palette = self.palette;
        let mut ctx = Ctx { palette, pm: &mut self.pixels, tr: self.transform };
        if self.filled != Some(filled) {
            // Clear the antialiased ends so repeated frames never darken them.
            ctx.fill_round(R { x: TRACK.x - 1, y: TRACK.y - 1, w: TRACK.w + 2, h: TRACK.h + 2 }, 0.0, c(palette.paper));
            ctx.fill_round(TRACK, 2.0, c(palette.border));
            if filled > 0 {
                ctx.fill_round(R { w: filled, ..TRACK }, 2.0, c(palette.accent));
            }
            self.filled = Some(filled);
        }
        let detail = launch.detail();
        if self.detail != Some(detail) {
            ctx.fill_round(STATUS, 0.0, c(palette.paper));
            let size = 15.0_f32.max(10.0 / ctx.tr.sx).min(19.0);
            ctx.text(fonts, &launch.status_line(), INSET as f32, 277.0, size, c(palette.text));
            self.detail = Some(detail);
        }
    }
}

pub(crate) fn activity_bounds(card: R) -> R {
    let sx = card.w as f32 / CARD_WIDTH as f32;
    let sy = card.h as f32 / CARD_HEIGHT as f32;
    let left = ((TRACK.x - 2) as f32 * sx).floor() as i32;
    let top = ((TRACK.y - 2) as f32 * sy).floor() as i32;
    let right = ((TRACK.x + TRACK.w + 2) as f32 * sx).ceil() as i32;
    let bottom = ((STATUS.y + STATUS.h + 1) as f32 * sy).ceil() as i32;
    R { x: card.x + left, y: card.y + top, w: right - left, h: bottom - top }
}

pub fn draw(fonts: &Fonts, icon: Option<&Pixmap>, launch: &Launch, w: u32, h: u32, palette: theme::Palette) -> Pixmap {
    let mut card = Card::new(fonts, icon, w, h, palette);
    card.update(fonts, launch);
    card.pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use crate::launch::LinkState;

    #[test]
    fn centered_brand_with_or_without_an_icon_and_no_icon_in_the_footer() {
        let fonts = Fonts::load();
        // A solid test icon makes its footprint independent of the shipped artwork.
        let mut icon = Pixmap::new(32, 32).unwrap();
        icon.fill(c(0xFF00FF));
        for (w, h) in [(296, 175), (560, 332), (700, 415), (1120, 664)] {
            let with = Card::new(&fonts, Some(&icon), w, h, theme::LIGHT);
            let without = Card::new(&fonts, None, w, h, theme::LIGHT);
            let end = (ART_HEIGHT as f32 * with.transform.sy).ceil() as usize * w as usize;
            assert!(with.pixels.pixels()[end..] == without.pixels.pixels()[end..]);
            for card in [&with, &without] {
                let cover = &card.pixels.pixels()[..end];
                let mut left = w;
                let mut right = 0;
                for (i, _) in cover.iter().enumerate().filter(|(_, p)| p.red() > 230) {
                    let x = i as u32 % w;
                    left = left.min(x);
                    right = right.max(x);
                }
                assert!(right > left && (left + right + 1).abs_diff(w) <= 3);
                assert_eq!(cover[0].alpha(), 0);
                assert_eq!(cover[w as usize - 1].alpha(), 0);
            }
            let count = with.pixels.pixels()[..end].iter().filter(|p| p.red() == 255 && p.green() == 0).count();
            let side = ICON_SIZE as f32 * with.transform.sx;
            assert!((count as f32 - side * side).abs() < 4.0 * side);
        }
    }

    #[test]
    fn narrow_cards_reserve_space_for_the_version_and_author() {
        let fonts = Fonts::load();
        let version = format!("v{VERSION}");
        for scale in [0.53, 0.75, 1.0, 1.25, 2.0] {
            let (size, credits) = footer_layout(&fonts, scale, &version);
            assert!(fonts.text_width(&version, size) + fonts.text_width(credits, size) + 32.0 <= TRACK.w as f32);
            assert!(credits.starts_with(AUTHOR));
            if scale < 0.8 { assert_eq!(credits, AUTHOR); }
        }
    }

    #[test]
    fn one_continuous_track_and_a_stationary_cover_in_both_themes() {
        let start = Instant::now();
        let fonts = Fonts::load();
        for palette in [theme::LIGHT, theme::DARK] {
            let mut launch = Launch::begin("GNOME".into(), true, true, start);
            let mut card = Card::new(&fonts, None, CARD_WIDTH as u32, CARD_HEIGHT as u32, palette);
            card.update(&fonts, &launch);
            let end_of_art = CARD_WIDTH as usize * ART_HEIGHT as usize * 4;
            let original_art = card.pixels.data()[..end_of_art].to_vec();
            launch.report_link(LinkState::Waiting, start);
            for ms in [180, 510, 810, 950] {
                launch.advance_at(start + Duration::from_millis(ms));
                card.update(&fonts, &launch);
                let end = TRACK.x + (launch.progress() * TRACK.w as f32).round() as i32;
                let y = (TRACK.y + TRACK.h / 2) as u32;
                for x in TRACK.x + 2..end - 2 {
                    assert_eq!(card.pixels.pixel(x as u32, y).unwrap(), c(palette.accent).to_color_u8().premultiply());
                }
                for x in end + 2..TRACK.x + TRACK.w - 2 {
                    assert_eq!(card.pixels.pixel(x as u32, y).unwrap(), c(palette.border).to_color_u8().premultiply());
                }
                assert_eq!(&card.pixels.data()[..end_of_art], original_art.as_slice());
            }
        }
    }
}
