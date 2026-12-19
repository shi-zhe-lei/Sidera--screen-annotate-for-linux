//! The drawing tool drawer is independent of manually tucking the whole sidebar.
//! A frame samples its animation once, so painting and hit testing share geometry.
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};
use crate::ui::Btn;

const DURATION: Duration = Duration::from_millis(120);
const PAGE_OPEN_DELAY: Duration = Duration::from_millis(600);
const PAGE_CLOSE_DELAY: Duration = Duration::from_millis(900);

const PRESENTATION_IDLE: Duration = Duration::from_secs(6);
const FADE_DURATION: Duration = Duration::from_millis(300);
const IDLE_ALPHA: u8 = 115; // 45%: still readable on a projected slide.

#[derive(Default)]
pub(crate) struct ScreenshotFeedback {
    pub saved: Arc<AtomicBool>,
    until: Option<Instant>,
}

impl ScreenshotFeedback {
    pub fn visible(&self) -> bool { self.until.is_some() }

    pub fn advance_at(&mut self, now: Instant) -> bool {
        let was_visible = self.visible();
        if self.saved.swap(false, Ordering::Relaxed) {
            self.until = Some(now + Duration::from_millis(1800));
        } else if self.until.is_some_and(|end| now >= end) {
            self.until = None;
        }
        self.visible() != was_visible
    }
}

pub(crate) struct PresentationFade {
    idle_since: Option<Instant>,
    alpha: u8,
}

impl Default for PresentationFade {
    fn default() -> Self { Self { idle_since: None, alpha: 255 } }
}

impl PresentationFade {
    pub(crate) fn opacity(&self) -> f32 { f32::from(self.alpha) / 255.0 }

    /// True only while the 300 ms fade is actually moving.
    pub(crate) fn animating(&self) -> bool { self.alpha != 255 && self.alpha != IDLE_ALPHA }

    pub(crate) fn reset(&mut self) -> bool {
        self.idle_since = None;
        std::mem::replace(&mut self.alpha, 255) != 255
    }

    /// Returns true only on a frame that actually changes the displayed alpha.
    pub(crate) fn advance_at(&mut self, eligible: bool, now: Instant) -> bool {
        if !eligible { return self.reset(); }
        if self.alpha == IDLE_ALPHA { return false; }
        let elapsed = now.saturating_duration_since(*self.idle_since.get_or_insert(now));
        if elapsed <= PRESENTATION_IDLE { return false; }
        let t = ((elapsed - PRESENTATION_IDLE).as_secs_f32() / FADE_DURATION.as_secs_f32()).min(1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        let alpha = (255.0 - f32::from(255 - IDLE_ALPHA) * eased).round() as u8;
        std::mem::replace(&mut self.alpha, alpha) != alpha
    }
}

#[derive(Clone, Copy)]
struct Transition { started: Instant, from: f32 }

#[derive(Clone, Copy)]
struct ToolTap { button: Btn, right: bool, x: i32, y: i32 }

const TAP_SLOP: u32 = 8; // Logical pixels, independent of display scale.
const RETAP_WINDOW: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
struct ToolPress {
    tap: ToolTap,
    dragged: bool,
    preview: Option<f32>,
}

/// The thumb is visual feedback. The canvas keeps using App::mode until release.
#[derive(Default)]
pub struct ToolSelector {
    travel: Option<(Transition, i32)>,
    frame: f32,
    press: Option<ToolPress>,
    opening_tap: Option<(ToolTap, Instant)>,
}

impl ToolSelector {
    pub fn position(&self, mode: i32) -> f32 {
        if let Some(preview) = self.press.and_then(|press| press.preview) { return preview; }
        if self.travel.is_some_and(|(_, target)| target == mode) { self.frame } else { mode as f32 }
    }

    pub fn animating(&self) -> bool { self.travel.is_some() }

    pub(crate) fn begin(&mut self, button: Btn, right: bool, x: i32, y: i32) {
        self.press = Some(ToolPress { tap: ToolTap { button, right, x, y }, dragged: false, preview: None });
    }

    pub(crate) fn remember_opening_tap(&mut self, button: Btn, right: bool, x: i32, y: i32) {
        self.opening_tap = Some((ToolTap { button, right, x, y }, Instant::now()));
    }

    pub(crate) fn forget_opening_tap(&mut self) { self.opening_tap = None; }

    pub(crate) fn anchored_button(&self, mode: i32, right: bool, x: i32, y: i32) -> Option<Btn> {
        let tap = match self.press {
            Some(press) if !press.dragged => press.tap,
            Some(_) => return None,
            None => {
                let (tap, at) = self.opening_tap?;
                if at.elapsed() > RETAP_WINDOW || tap.button.tool_mode() != Some(mode) { return None; }
                tap
            }
        };
        (tap.right == right && x.abs_diff(tap.x) <= TAP_SLOP && y.abs_diff(tap.y) <= TAP_SLOP)
            .then_some(tap.button)
    }

    pub(crate) fn motion(&mut self, y: i32, hit: Option<(Btn, f32)>) -> bool {
        let Some(press) = self.press.as_mut() else { return false };
        // Sliding into another tool commits a drag. Finger wobble within the same
        // button and a surface leave without coordinates must still allow a tap.
        let preview = if !press.dragged && y.abs_diff(press.tap.y) <= TAP_SLOP { None } else {
            press.dragged |= hit.is_some_and(|(button, _)| button != press.tap.button);
            hit.map(|(_, position)| position)
        };
        let changed = press.preview != preview;
        press.preview = preview;
        changed
    }

    pub(crate) fn dragged(&self) -> Option<bool> { self.press.map(|press| press.dragged) }

    pub(crate) fn cancel_press(&mut self) { self.press = None; self.opening_tap = None; }

    pub(crate) fn select(&mut self, old: i32, target: i32) {
        self.opening_tap = None;
        let from = self.position(old);
        let preview = self.press.take().and_then(|press| press.preview);
        if old == target && preview.is_none() { return; }
        self.frame = from;
        self.travel = (from != target as f32).then(|| (Transition { started: Instant::now(), from }, target));
    }

    pub fn advance_at(&mut self, now: Instant) -> bool {
        let Some((motion, target)) = self.travel else { return false };
        let t = (now.saturating_duration_since(motion.started).as_secs_f32() / 0.08).min(1.0);
        self.frame = motion.from + (target as f32 - motion.from) * (1.0 - (1.0 - t).powi(3));
        if t >= 1.0 { self.travel = None; }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoUpdate { CollapseIfEmpty, FollowPage }

impl AutoUpdate {
    pub fn expanded_for(self, has_ink: bool) -> Option<bool> {
        if !has_ink { Some(false) }
        else if self == Self::FollowPage { Some(true) }
        else { None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DrawerLayout { #[default] Compact, RestoreOnly, Expanded }

impl DrawerLayout {
    pub(crate) fn for_page(expanded: bool, can_restore: bool) -> Self {
        if expanded { Self::Expanded } else if can_restore { Self::RestoreOnly } else { Self::Compact }
    }

    fn frame(self) -> DrawerFrame {
        DrawerFrame {
            tools: if self == Self::Expanded { 1.0 } else { 0.0 },
            action: if self == Self::Compact { 0.0 } else { 1.0 },
        }
    }
}

#[derive(Clone, Copy, Default)]
struct DrawerFrame { tools: f32, action: f32 }

#[derive(Default)]
pub struct DrawingTools {
    layout: DrawerLayout,
    frame: DrawerFrame,
    transition: Option<(Instant, DrawerFrame)>,
    auto_update: Option<AutoUpdate>,
    toolbar_deadline: Option<Instant>,
}

impl DrawingTools {
    pub fn expanded(&self) -> bool { self.layout == DrawerLayout::Expanded }
    pub(crate) fn layout(&self) -> DrawerLayout { self.layout }
    pub fn fraction(&self) -> f32 { self.frame.tools }
    pub(crate) fn action_fraction(&self) -> f32 { self.frame.action }
    pub fn animating(&self) -> bool { self.transition.is_some() }

    pub fn request_auto_collapse(&mut self) {
        if self.layout != DrawerLayout::Compact && self.auto_update != Some(AutoUpdate::FollowPage) {
            self.auto_update = Some(AutoUpdate::CollapseIfEmpty);
        }
    }

    pub fn request_page_update(&mut self) {
        // An external turn supersedes any earlier run of toolbar taps.
        self.toolbar_deadline = None;
        self.auto_update = Some(AutoUpdate::FollowPage);
    }

    /// Only defer a pending layout decision. The page and its ink are already live.
    pub(crate) fn defer_toolbar_turn_at(&mut self, now: Instant) {
        if self.auto_update == Some(AutoUpdate::FollowPage) {
            let delay = if self.expanded() { PAGE_CLOSE_DELAY } else { PAGE_OPEN_DELAY };
            self.toolbar_deadline = Some(now + delay);
        }
    }

    pub(crate) fn toolbar_turn_pending(&self) -> bool { self.toolbar_deadline.is_some() }

    pub(crate) fn waiting_for_page(&self, now: Instant, in_use: bool) -> bool {
        in_use || self.toolbar_deadline.is_some_and(|deadline| now < deadline)
    }

    pub fn take_auto_update(&mut self) -> Option<AutoUpdate> {
        self.toolbar_deadline = None;
        self.auto_update.take()
    }

    pub fn set_expanded(&mut self, expanded: bool) {
        self.set_expanded_at(expanded, Instant::now());
    }

    pub fn set_expanded_at(&mut self, expanded: bool, now: Instant) {
        self.set_layout_at(DrawerLayout::for_page(expanded, false), now);
    }

    pub(crate) fn set_layout_at(&mut self, layout: DrawerLayout, now: Instant) {
        self.auto_update = None;
        self.toolbar_deadline = None;
        if self.layout == layout { return; }
        self.advance_at(now);
        self.layout = layout;
        self.transition = Some((now, self.frame));
    }

    pub fn advance_at(&mut self, now: Instant) -> bool {
        let Some((started, from)) = self.transition else { return false };
        let t = (now.saturating_duration_since(started).as_secs_f32()
            / DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let target = self.layout.frame();
        let eased = 1.0 - (1.0 - t).powi(3);
        self.frame.tools = from.tools + (target.tools - from.tools) * eased;
        self.frame.action = from.action + (target.action - from.action) * eased;
        if t >= 1.0 { self.settle(); }
        true
    }

    pub fn settle(&mut self) {
        self.frame = self.layout.frame();
        self.transition = None;
    }
}

// Pen and eraser share the same two-row Restore button. In cursor mode the
// compact drawer keeps the Restore symbol in a single row.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct RestoreFrame {
    pub joined: f32,
    pub restore: f32,
}

#[derive(Default)]
pub(crate) struct RestoreTransition {
    target: Option<RestoreFrame>,
    frame: RestoreFrame,
    motion: Option<(Instant, RestoreFrame)>,
}

impl RestoreTransition {
    pub(crate) fn frame(&self) -> Option<RestoreFrame> { self.target.map(|_| self.frame) }
    pub(crate) fn animating(&self) -> bool { self.motion.is_some() }

    pub(crate) fn advance_at(&mut self, available: bool, joined: bool, animate: bool, now: Instant) -> bool {
        let target = RestoreFrame { joined: u8::from(joined) as f32, restore: u8::from(available) as f32 };
        let old = self.target.replace(target);
        let before = self.frame;
        if !animate || old.is_none() || (before.joined == 0.0 && !joined) {
            self.frame = target;
            self.motion = None;
        } else if old != Some(target) {
            // A quick undo or tool change reverses from the last painted frame.
            self.motion = (before != target).then_some((now, before));
        }
        if let Some((start, from)) = self.motion {
            let distance = (target.joined - from.joined).abs().max((target.restore - from.restore).abs());
            let t = (now.saturating_duration_since(start).as_secs_f32() / (0.18 * distance.sqrt())).min(1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            self.frame.joined = from.joined + (target.joined - from.joined) * eased;
            self.frame.restore = from.restore + (target.restore - from.restore) * eased;
            if t >= 1.0 {
                self.frame = target;
                self.motion = None;
            }
        }
        self.frame != before
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresentationAction { Escape, Start, End }

const PRESENTATION_DURATION: Duration = Duration::from_millis(240);

#[derive(Clone, Copy)]
struct PresentationFrame { started: Instant, from: [f32; 3] }

/// Visual state only: commands and hit testing use the current action immediately.
pub struct PresentationTransition {
    action: PresentationAction,
    weights: [f32; 3],
    transition: Option<PresentationFrame>,
}

impl Default for PresentationTransition {
    fn default() -> Self {
        Self { action: PresentationAction::Escape, weights: [1.0, 0.0, 0.0], transition: None }
    }
}

impl PresentationTransition {
    pub fn weights(&self) -> [f32; 3] { self.weights }

    pub fn set_action_at(&mut self, action: PresentationAction, now: Instant) {
        // Repeated WPS reports must not restart a transition that is in flight.
        if self.action == action { return; }
        self.advance_at(now);
        self.action = action;
        self.transition = Some(PresentationFrame { started: now, from: self.weights });
    }

    pub fn advance_at(&mut self, now: Instant) -> bool {
        let Some(frame) = self.transition else { return false };
        let t = (now.saturating_duration_since(frame.started).as_secs_f32()
            / PRESENTATION_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        for (index, weight) in self.weights.iter_mut().enumerate() {
            let target = if index == self.action as usize { 1.0 } else { 0.0 };
            *weight = frame.from[index] + (target - frame.from[index]) * eased;
        }
        if t >= 1.0 { self.settle(); }
        true
    }

    pub fn settle(&mut self) {
        self.weights = [0.0; 3];
        self.weights[self.action as usize] = 1.0;
        self.transition = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_feedback_starts_on_save_and_renews_on_a_second_save() {
        let mut feedback = ScreenshotFeedback::default();
        let now = Instant::now();
        assert!(!feedback.advance_at(now) && !feedback.visible());
        feedback.saved.store(true, Ordering::Relaxed);
        assert!(feedback.advance_at(now) && feedback.visible());
        feedback.saved.store(true, Ordering::Relaxed);
        assert!(!feedback.advance_at(now + Duration::from_secs(1)));
        assert!(!feedback.advance_at(now + Duration::from_secs(2)) && feedback.visible());
        assert!(feedback.advance_at(now + Duration::from_secs(3)) && !feedback.visible());
    }

    #[test]
    fn presentation_fade_waits_six_seconds_and_only_repaints_changed_frames() {
        let mut fade = PresentationFade::default();
        let start = Instant::now();
        assert!(!fade.advance_at(true, start));
        assert!(!fade.advance_at(true, start + Duration::from_secs(6)));
        assert_eq!(fade.alpha, 255);
        assert!(fade.advance_at(true, start + Duration::from_millis(6150)));
        assert_eq!(fade.alpha, 185);
        assert!(fade.reset());
        let again = start + Duration::from_secs(20);
        assert!(!fade.advance_at(true, again));
        assert!(!fade.advance_at(true, again + Duration::from_secs(6)));
        assert!(fade.advance_at(true, again + Duration::from_millis(6300)));
        assert_eq!(fade.alpha, 115);
        assert!(!fade.advance_at(true, again + Duration::from_secs(300)));
        assert!(fade.advance_at(false, again + Duration::from_secs(301)));
        assert_eq!(fade.alpha, 255);
    }

    #[test]
    fn only_toolbar_turns_defer_layout_and_each_tap_restarts_the_delay() {
        let mut tools = DrawingTools::default();
        let start = Instant::now();
        for (expanded, millis) in [(false, 600), (true, 900)] {
            tools.set_expanded_at(expanded, start);
            tools.request_page_update();
            assert!(!tools.waiting_for_page(start, false));
            tools.defer_toolbar_turn_at(start);
            let second = start + Duration::from_millis(300);
            tools.defer_toolbar_turn_at(second);
            let deadline = second + Duration::from_millis(millis);
            assert!(tools.waiting_for_page(deadline - Duration::from_millis(1), false));
            assert!(!tools.waiting_for_page(deadline, false));
            assert!(tools.waiting_for_page(deadline, true));
            tools.request_page_update();
            assert!(!tools.waiting_for_page(second, false), "external navigation overrides the delay");
            assert_eq!(tools.take_auto_update(), Some(AutoUpdate::FollowPage));
        }
    }

    #[test]
    fn page_updates_reconcile_folded_tools_but_explicit_choices_win() {
        let mut tools = DrawingTools::default();
        tools.request_page_update();
        tools.request_auto_collapse();
        assert_eq!(tools.take_auto_update(), Some(AutoUpdate::FollowPage));
        assert_eq!(AutoUpdate::FollowPage.expanded_for(true), Some(true));
        assert_eq!(AutoUpdate::FollowPage.expanded_for(false), Some(false));
        assert_eq!(AutoUpdate::CollapseIfEmpty.expanded_for(true), None);
        tools.request_page_update();
        tools.set_expanded(false);
        assert_eq!(tools.take_auto_update(), None, "a manual tuck cancels a queued reopen");
        tools.request_page_update();
        tools.set_expanded(true);
        assert_eq!(tools.take_auto_update(), None, "choosing the pen cancels a queued empty-page fold");
    }

    #[test]
    fn presentation_transition_keeps_the_visible_mix_when_retargeted() {
        let mut animation = PresentationTransition::default();
        let start = Instant::now();
        animation.set_action_at(PresentationAction::Start, start);
        let interrupted = start + Duration::from_millis(80);
        animation.advance_at(interrupted);
        let visible = animation.weights();
        assert!(visible[0] > 0.0 && visible[1] > 0.0);
        animation.set_action_at(PresentationAction::End, interrupted);
        assert_eq!(animation.weights(), visible);
        animation.advance_at(interrupted + Duration::from_millis(60));
        let visible = animation.weights();
        animation.set_action_at(PresentationAction::Escape, interrupted + Duration::from_millis(60));
        assert_eq!(animation.weights(), visible);
        // A heartbeat with the same action cannot postpone the final frame.
        animation.set_action_at(PresentationAction::Escape, interrupted + Duration::from_millis(180));
        assert!(animation.advance_at(interrupted + Duration::from_millis(300)));
        assert_eq!(animation.weights(), [1.0, 0.0, 0.0]);
        assert!(!animation.advance_at(start + Duration::from_secs(60)));
    }

    #[test]
    fn reversing_is_continuous_and_idle_ticks_never_reopen_the_drawer() {
        let mut tools = DrawingTools::default();
        let start = Instant::now();
        tools.set_expanded_at(true, start);
        let reverse = start + Duration::from_millis(70);
        tools.advance_at(reverse);
        let visible = tools.fraction();
        assert!(visible > 0.0 && visible < 1.0);
        tools.set_expanded_at(false, reverse);
        assert_eq!(tools.fraction(), visible);
        tools.advance_at(reverse + Duration::from_millis(60));
        assert!(tools.fraction() < visible && tools.fraction() > 0.0);
        tools.advance_at(reverse + DURATION);
        assert_eq!(tools.fraction(), 0.0);
        assert!(!tools.animating());
        tools.advance_at(start + Duration::from_secs(600));
        assert!(!tools.expanded());
        assert_eq!(tools.fraction(), 0.0);
    }
}
