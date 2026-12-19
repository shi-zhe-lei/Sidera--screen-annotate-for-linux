//! Pointer artwork is separate from the canvas, undo history and screenshots.
use crate::{app::App, ui::Ctx, ui_icons::{self, Glyph}, ui_theme::{c, eraser_fill, on_color, LIGHT}};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolCursor {
    /// No pointer over the overlay. Let the underlying desktop decide.
    #[default]
    Inherit,
    /// Explicitly request the desktop's standard arrow on controls.
    Arrow,
    Pen(u32),
    Eraser(u16),
    Erasing { diameter: u16, accent: u32 },
}

pub struct CursorImage {
    pub bitmap: Pixmap,
    pub hot: (u16, u16),
}

impl ToolCursor {
    pub fn at(app: &App, position: Option<(i32, i32)>) -> Self {
        let Some((x, y)) = position else { return Self::Inherit };
        if !(0..app.screen_w).contains(&x) || !(0..app.screen_h).contains(&y) {
            return Self::Inherit;
        }
        // Visible controls use the arrow. A rail hidden during a stroke is
        // part of the canvas until the tool moves away or lifts.
        if app.mode == 0 || app.launch.active() || app.avoid_active || app.settings_open
            || app.select_mode || app.floating.is_some()
            || app.sidebar_drag.is_some() || app.tool_selector.dragged().is_some()
            || crate::over_ui(app, x, y) {
            return Self::Arrow;
        }
        match app.mode {
            1 => {
                let (r, g, b) = crate::app::COLORS[app.cur_color];
                Self::Pen(u32::from_be_bytes([0, r, g, b]))
            }
            2 if app.is_drawing => Self::Erasing {
                diameter: app.eraser_width() as u16,
                accent: app.palette().accent,
            },
            2 => Self::Eraser(app.eraser_width() as u16),
            _ => Self::Arrow,
        }
    }

    pub fn image(self, scale: f64) -> Option<CursorImage> {
        let scale = scale.clamp(1.0, 4.0) as f32;
        let size = match self {
            Self::Inherit | Self::Arrow => return None,
            Self::Pen(_) => 28,
            Self::Eraser(d) | Self::Erasing { diameter: d, .. } => d.checked_add(6)?,
        };
        let pixels = (size as f32 * scale).round() as u32;
        let mut bitmap = Pixmap::new(pixels, pixels)?;
        let hot = match self {
            Self::Pen(rgb) => {
                // The toolbar glyph's nib ends at (3.8, 20.2) on its 24-unit grid.
                let mut rim = Paint::default();
                rim.set_color(Color::WHITE);
                let unit = scale * 28.0 / 24.0;
                bitmap.stroke_path(&ui_icons::pen_outline()?, &rim,
                    &Stroke { width: 3.6, line_join: tiny_skia::LineJoin::Round, ..Default::default() },
                    Transform::from_scale(unit, unit), None);
                let mut ctx = Ctx { pm: &mut bitmap, tr: Transform::from_scale(scale, scale), palette: LIGHT };
                ui_icons::draw(&mut ctx, Glyph::Pen, 0.0, 0.0, 28.0, c(LIGHT.text), c(rgb));
                ((3.8 * pixels as f32 / 24.0) as u16, (20.2 * pixels as f32 / 24.0) as u16)
            }
            Self::Eraser(d) | Self::Erasing { diameter: d, .. } => {
                let center = pixels as f32 / 2.0;
                let circle = PathBuilder::from_circle(center, center, d as f32 * scale / 2.0)?;
                // The ring keeps the same centre and radius when pressed. A
                // contrasting rim keeps pale dark-theme accents visible on paper.
                let strokes = match self {
                    Self::Erasing { accent, .. } => {
                        let mut fill = Paint::default();
                        fill.set_color(eraser_fill(accent));
                        bitmap.fill_path(&circle, &fill, FillRule::Winding, Transform::identity(), None);
                        [(on_color(c(accent)), 3.75), (c(accent), 2.0)]
                    }
                    _ => [(Color::WHITE, 3.0), (c(LIGHT.text), 1.25)],
                };
                for (color, width) in strokes {
                    let mut paint = Paint::default();
                    paint.set_color(color);
                    bitmap.stroke_path(&circle, &paint, &Stroke { width: width * scale, ..Default::default() },
                        Transform::identity(), None);
                }
                (center as u16, center as u16)
            }
            Self::Inherit | Self::Arrow => unreachable!(),
        };
        Some(CursorImage { bitmap, hot })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_follows_the_tool_and_returns_to_arrow_over_controls() {
        let mut app = App::new(Pixmap::new(1280, 900).unwrap(), 1280, 900);
        let pos = Some((640, 450));
        assert_eq!(ToolCursor::at(&app, pos), ToolCursor::Arrow);
        app.set_tool_mode(1);
        let pen = ToolCursor::at(&app, pos);
        assert!(matches!(pen, ToolCursor::Pen(_)));
        app.cur_color = (app.cur_color + 1) % crate::app::COLORS.len();
        assert_ne!(ToolCursor::at(&app, pos), pen);
        app.set_tool_mode(2);
        for (index, width) in crate::app::ERASER_SIZES.iter().enumerate() {
            app.cur_eraser = index;
            assert_eq!(ToolCursor::at(&app, pos), ToolCursor::Eraser(*width as u16));
        }
        assert_eq!(ToolCursor::at(&app, None), ToolCursor::Inherit);
        app.eraser_popup_visible = true;
        for right in [false, true] {
            app.popup_on_right = right;
            for r in [crate::ui::sidebar_rect(&app, right), crate::ui::eraser_popup_rect(&app)] {
                assert_eq!(ToolCursor::at(&app, Some((r.x + 10, r.y + 10))), ToolCursor::Arrow);
            }
        }
        app.eraser_popup_visible = false;
        app.toggle_whiteboard();
        let dock = crate::ui::whiteboard_bar_rect(&app);
        assert_eq!(ToolCursor::at(&app, Some((dock.x + 10, dock.y + 10))), ToolCursor::Arrow);
        app.settings_open = true;
        assert_eq!(ToolCursor::at(&app, pos), ToolCursor::Arrow);
    }

    #[test]
    fn cursor_hotspots_mark_the_nib_and_the_center_of_a_hollow_eraser() {
        for scale in [1.0, 1.25, 1.5, 2.0, 4.0] {
            let pen = ToolCursor::Pen(0xff0000).image(scale).unwrap();
            let (x,y) = pen.hot;
            assert!(pen.bitmap.pixel(x.into(), y.into()).unwrap().alpha() > 0);
            let eraser = ToolCursor::Eraser(80).image(scale).unwrap();
            let (x,y) = eraser.hot;
            assert_eq!(eraser.bitmap.pixel(x.into(), y.into()).unwrap().alpha(), 0);
            assert!(eraser.bitmap.pixel(x as u32 + (40.0 * scale) as u32, y.into()).unwrap().alpha() > 0);
        }
    }
}
