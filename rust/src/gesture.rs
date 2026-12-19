// ============================================================
// Sidera - 手掌/大触点橡皮手势引擎（移植自 C++ widget.h 的 FSM）
// 单点=画笔；多点/大触点=橡皮，锁存到全部抬手
// ============================================================
use crate::app::{now_ms, App, PALM_ERASE_WIDTH, STROKE_MIN_SCALE, STROKE_RAMP_MS};
use crate::paint::{confirm_pen_preview, stroke_segment, stroke_tapered};
use crate::ui::R;

/// Some compositors (notably KWin) never send wl_touch.shape. A palm then
/// arrives as two or more closely spaced contacts with no diameter at all.
/// Treat such a tight cluster as a palm, while contacts farther apart remain
/// independent pen contacts for multi-touch drawing.
const PALM_CLUSTER_RADIUS: f64 = 96.0;

fn unknown_shape_palm_cluster(
    now: &std::collections::HashMap<i32, (i32, i32)>,
    unknown: &std::collections::HashSet<i32>,
) -> bool {
    let points: Vec<(i32, i32)> = unknown.iter().filter_map(|id| now.get(id).copied()).collect();
    if points.len() < 2 {
        return false;
    }
    for (i, &(ax, ay)) in points.iter().enumerate() {
        for &(bx, by) in &points[i + 1..] {
            let dx = f64::from(ax - bx);
            let dy = f64::from(ay - by);
            if dx * dx + dy * dy <= PALM_CLUSTER_RADIUS * PALM_CLUSTER_RADIUS {
                return true;
            }
        }
    }
    false
}

fn contact_pen_width(app: &App, id: i32, start_ms: i64) -> i32 {
    let base = app.pen_width();
    let start = app.t_start_ms.get(&id).copied().unwrap_or(start_ms);
    if start <= 0 {
        return base;
    }
    let minw = ((base as f64 * STROKE_MIN_SCALE).round() as i32).max(1);
    let t = ((now_ms() - start) as f64 / STROKE_RAMP_MS as f64).clamp(0.0, 1.0);
    minw + ((base - minw) as f64 * t).round() as i32
}

#[derive(Clone, Copy, PartialEq)]
pub enum TouchKind {
    Begin,
    Update,
    End,
}

pub(crate) fn dirty_of(a: (i32, i32), b: (i32, i32), w: i32) -> R {
    let x1 = a.0.min(b.0) - w;
    let y1 = a.1.min(b.1) - w;
    let x2 = a.0.max(b.0) + w;
    let y2 = a.1.max(b.1) + w;
    R {
        x: x1,
        y: y1,
        w: x2 - x1,
        h: y2 - y1,
    }
}

pub fn union(a: Option<R>, b: R) -> R {
    match a {
        None => b,
        Some(a) => {
            let x1 = a.x.min(b.x);
            let y1 = a.y.min(b.y);
            let x2 = (a.x + a.w).max(b.x + b.w);
            let y2 = (a.y + a.h).max(b.y + b.h);
            R {
                x: x1,
                y: y1,
                w: x2 - x1,
                h: y2 - y1,
            }
        }
    }
}

/// 处理一个触摸事件；返回需要重绘的区域
pub fn touch_event(
    app: &mut App,
    id: i32,
    x: i32,
    y: i32,
    kind: TouchKind,
    diameter: f64,
) -> Option<R> {
    let mut now = app.t_prev_pos.clone();
    match kind {
        TouchKind::Begin | TouchKind::Update => {
            now.insert(id, (x, y));
            if diameter > 0.0 {
                app.t_unknown_shape.remove(&id);
            } else {
                app.t_unknown_shape.insert(id);
            }
        }
        TouchKind::End => {
            now.remove(&id);
            app.t_unknown_shape.remove(&id);
            app.t_start_ms.remove(&id);
            app.t_pen_w.remove(&id);
        }
    }
    let mut dirty: Option<R> = None;

    let mode = app.mode;
    let mode_erase_only = mode == 2;

    // 新手势
    if app.t_prev_pos.is_empty() && !now.is_empty() {
        if app.pen_preview.is_none() { app.begin_undo(); }
        app.t_moved = true;
        app.t_begin_pos = now.values().next().cloned().unwrap_or((0, 0));
        app.t_begin_role = 0;
        app.stroke_start_ms = now_ms();
        app.last_pen_w = app.timed_pen_width();
    }

    let any_large = diameter >= app.large_touch_threshold
        || unknown_shape_palm_cluster(&now, &app.t_unknown_shape);
    if let Some(preview) = &app.pen_preview {
        if any_large {
            // A late contact shape can turn a tentative pen into a palm.
            dirty = Some(preview.bounds);
            app.pen_preview = None;
            app.begin_undo();
        } else if now.len() > 1 {
            confirm_pen_preview(app);
        }
    }
    // 大接触面积（手背/手掌）临时作为橡皮；所有小触点都可以同时绘画。
    // 没有触点尺寸时（KWin Wayland），用紧邻的多触点簇兜底识别手掌。
    if any_large {
        app.t_palm_latched = true;
    }
    if any_large {
        app.palm_erase_w = ((diameter * app.large_erase_scale10 as f64 / 10.0).round() as i32)
            .clamp(PALM_ERASE_WIDTH, 1024);
    } else {
        app.palm_erase_w = PALM_ERASE_WIDTH;
    }
    if app.t_begin_role == 0 && !now.is_empty() {
        app.t_begin_role = if mode_erase_only || app.t_palm_latched {
            2
        } else {
            1
        };
        let bp = app.t_begin_pos;
        if app.t_begin_role == 1 {
            stroke_tapered(app, bp, bp, app.last_pen_w, app.last_pen_w);
            dirty = Some(dirty_of(bp, bp, app.last_pen_w));
        } else {
            let w = if mode == 2 {
                app.eraser_width()
            } else {
                app.palm_erase_w
            };
            stroke_segment(app, bp, bp, true, w);
            dirty = Some(dirty_of(bp, bp, w));
        }
    }

    let mut ids: Vec<i32> = now.keys().cloned().collect();
    ids.sort_unstable();

    let mut role_map = std::collections::HashMap::new();
    for &i in &ids {
        let role = if mode_erase_only || app.t_palm_latched {
            2
        } else {
            1
        };
        role_map.insert(i, role);
    }

    for &i in &ids {
        let cur = now[&i];
        let cur_role = role_map[&i];
        let have_old = app.t_prev_pos.contains_key(&i);
        let old_role = app.t_prev_role.get(&i).copied().unwrap_or(-1);
        let old_pos = app.t_prev_pos.get(&i).copied().unwrap_or(cur);
        if !have_old {
            // 新触点：先落一个点，后续移动再形成独立笔迹。每个触点保留
            // 自己的起笔时间和上一段宽度，多指同时书写时形状不会互相污染。
            app.t_start_ms.entry(i).or_insert_with(now_ms);
            let w = if cur_role == 1 {
                contact_pen_width(app, i, app.stroke_start_ms)
            } else if mode == 2 {
                app.eraser_width()
            } else {
                app.palm_erase_w
            };
            if cur_role == 1 {
                stroke_tapered(app, cur, cur, w, w);
                app.t_pen_w.insert(i, w);
            } else {
                stroke_segment(app, cur, cur, true, w);
            }
            app.last_pen_w = w;
            dirty = Some(union(dirty, dirty_of(cur, cur, w)));
            continue;
        }
        if cur_role != old_role || old_pos == cur {
            continue;
        }
        let w = if cur_role == 1 {
            contact_pen_width(app, i, app.stroke_start_ms)
        } else if mode == 2 {
            app.eraser_width()
        } else {
            app.palm_erase_w
        };
        if cur_role == 1 {
            let old_w = app.t_pen_w.get(&i).copied().unwrap_or(w);
            stroke_tapered(app, old_pos, cur, old_w, w);
            app.t_pen_w.insert(i, w);
        } else {
            stroke_segment(app, old_pos, cur, true, w);
        }
        app.last_pen_w = w;
        app.t_moved = true;
        dirty = Some(union(dirty, dirty_of(old_pos, cur, w)));
    }

    // 圆形橡皮预览
    let prev_preview = app.t_prev_preview.clone();
    app.palm_erase_preview.clear();
    for &i in &ids {
        if role_map.get(&i).copied().unwrap_or(2) == 2 {
            app.palm_erase_preview.push(now[&i]);
        }
    }
    if !prev_preview.is_empty() || !app.palm_erase_preview.is_empty() {
        for p in prev_preview.iter().chain(app.palm_erase_preview.iter()) {
            let pad = if mode == 2 {
                app.eraser_width()
            } else {
                app.palm_erase_w
            } + 8;
            dirty = Some(union(
                dirty,
                R {
                    x: p.0 - pad,
                    y: p.1 - pad,
                    w: pad * 2,
                    h: pad * 2,
                },
            ));
        }
    }
    app.t_prev_preview = app.palm_erase_preview.clone();

    // 更新状态
    app.t_prev_pos = now;
    app.t_prev_role = role_map;

    if app.t_prev_pos.is_empty() {
        if !app.t_moved && !app.t_palm_latched && mode != 0 && app.t_begin_role != 0 {
            let bp = app.t_begin_pos;
            if app.t_begin_role == 1 {
                let w = app.timed_pen_width();
                stroke_segment(app, bp, bp, false, w);
            } else {
                let w = if mode == 2 {
                    app.eraser_width()
                } else {
                    app.palm_erase_w
                };
                stroke_segment(app, bp, bp, true, w);
            }
        }
        // The preview cleanup above already marks the only pixels that can
        // disappear here. Do not invalidate the whole screen on every finger
        // lift: at 4K that turned each dot into several full-screen renders.
        app.reset_palm_gesture();
    }

    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    fn app() -> App {
        let mut app = App::new(Pixmap::new(200, 200).unwrap(), 200, 200);
        app.mode = 1;
        app.large_touch_threshold = 64.0;
        app
    }

    #[test]
    fn two_small_contacts_draw_independently_without_latching_erase() {
        let mut app = app();
        touch_event(&mut app, 1, 50, 50, TouchKind::Begin, 10.0);
        touch_event(&mut app, 2, 100, 100, TouchKind::Begin, 10.0);
        assert!(
            !app.t_palm_latched,
            "small multi-touch must not latch palm erase"
        );
        assert!(app.palm_erase_preview.is_empty());
        touch_event(&mut app, 1, 60, 60, TouchKind::Update, 10.0);
        touch_event(&mut app, 2, 110, 110, TouchKind::Update, 10.0);
        assert!(app.page_has_ink);
        assert_eq!(app.t_prev_role.get(&1), Some(&1));
        assert_eq!(app.t_prev_role.get(&2), Some(&1));
    }

    #[test]
    fn a_large_contact_still_latches_palm_erase() {
        let mut app = app();
        touch_event(&mut app, 1, 50, 50, TouchKind::Begin, 80.0);
        assert!(app.t_palm_latched);
        assert_eq!(app.palm_erase_preview, vec![(50, 50)]);
    }

    #[test]
    fn tight_unknown_contacts_latch_palm_without_shape_support() {
        let mut app = app();
        touch_event(&mut app, 1, 50, 50, TouchKind::Begin, 0.0);
        assert!(!app.t_palm_latched);
        touch_event(&mut app, 2, 90, 60, TouchKind::Begin, 0.0);
        assert!(app.t_palm_latched, "KWin reports no shape; a close contact cluster is a palm");
        assert_eq!(app.t_prev_role.get(&1), Some(&2));
        assert_eq!(app.t_prev_role.get(&2), Some(&2));
    }

    #[test]
    fn separated_unknown_contacts_keep_multi_touch_drawing() {
        let mut app = app();
        touch_event(&mut app, 1, 40, 40, TouchKind::Begin, 0.0);
        touch_event(&mut app, 2, 160, 160, TouchKind::Begin, 0.0);
        assert!(!app.t_palm_latched);
        touch_event(&mut app, 1, 50, 50, TouchKind::Update, 0.0);
        touch_event(&mut app, 2, 170, 170, TouchKind::Update, 0.0);
        assert_eq!(app.t_prev_role.get(&1), Some(&1));
        assert_eq!(app.t_prev_role.get(&2), Some(&1));
    }

    #[test]
    fn lifting_a_pen_does_not_request_a_full_screen_redraw() {
        let mut app = app();
        touch_event(&mut app, 1, 50, 50, TouchKind::Begin, 10.0);
        let dirty = touch_event(&mut app, 1, 50, 50, TouchKind::End, 0.0);
        assert!(dirty.is_none_or(|r| r.w < app.screen_w || r.h < app.screen_h));
    }

    #[test]
    fn close_contacts_with_reported_small_shape_do_not_trigger_palm() {
        let mut app = app();
        touch_event(&mut app, 1, 50, 50, TouchKind::Begin, 10.0);
        touch_event(&mut app, 2, 80, 55, TouchKind::Begin, 10.0);
        assert!(!app.t_palm_latched);
        assert_eq!(app.t_prev_role.get(&1), Some(&1));
        assert_eq!(app.t_prev_role.get(&2), Some(&1));
    }
}
