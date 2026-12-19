//! Classroom countdown, independent of the current slide and drawing mode.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    TogglePanel,
    Preset(u8),
    AdjustMinutes(i8),
    ToggleRun,
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Ready,
    Running,
    Paused,
    Finished,
}

pub(crate) const PRESETS: [u8; 3] = [1, 3, 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundCue {
    Beep,
    End,
}

pub struct Timer {
    pub open: bool,
    pub minutes: u8,
    pub seconds: u64,
    pub status: Status,
    remaining: Duration,
    deadline: Option<Instant>,
    last_beeped_second: u64,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            open: false,
            minutes: 3,
            seconds: 180,
            status: Status::Ready,
            remaining: Duration::from_secs(180),
            deadline: None,
            last_beeped_second: 6,
        }
    }
}

impl Timer {
    pub fn apply(&mut self, action: Action, now: Instant) -> Option<SoundCue> {
        if action == Action::Reset {
            self.reset();
            return None;
        }
        let was_running = self.status == Status::Running;
        let (_, cue) = self.advance(now);
        match action {
            Action::TogglePanel => self.open = !self.open,
            Action::Preset(minutes) if !was_running && PRESETS.contains(&minutes) => {
                self.minutes = minutes;
                self.reset();
            }
            Action::AdjustMinutes(delta) if !was_running => {
                self.minutes = (i16::from(self.minutes) + i16::from(delta)).clamp(1, 60) as u8;
                self.reset();
            }
            Action::ToggleRun if was_running => {
                // A pause tap arriving at the deadline must not restart the timer.
                if self.status == Status::Running {
                    self.deadline = None;
                    self.status = Status::Paused;
                    return None;
                }
            }
            Action::ToggleRun => {
                if self.status == Status::Finished { self.reset(); }
                self.deadline = Some(now + self.remaining);
                self.status = Status::Running;
                self.open = false;
            }
            Action::Preset(_) | Action::AdjustMinutes(_) | Action::Reset => (),
        }
        cue
    }

    /// Turn the feature off: stop any running countdown and close the panel,
    /// while keeping the chosen duration for the next enable.
    pub fn disable(&mut self) {
        self.open = false;
        self.reset();
    }

    fn reset(&mut self) {
        self.seconds = u64::from(self.minutes) * 60;
        self.remaining = Duration::from_secs(self.seconds);
        self.deadline = None;
        self.status = Status::Ready;
        self.last_beeped_second = 6;
    }

    /// Returns whether the display changed and the cue for the current transition.
    pub fn advance(&mut self, now: Instant) -> (bool, Option<SoundCue>) {
        let Some(deadline) = self.deadline else { return (false, None) };
        self.remaining = deadline.saturating_duration_since(now);
        let seconds = self.remaining.as_secs() + u64::from(self.remaining.subsec_nanos() != 0);
        let changed = seconds != self.seconds;
        self.seconds = seconds;
        if seconds == 0 {
            self.deadline = None;
            self.status = Status::Finished;
            return (true, Some(SoundCue::End));
        }
        if changed && seconds < self.last_beeped_second {
            self.last_beeped_second = seconds;
            return (true, Some(SoundCue::Beep));
        }
        (changed, None)
    }
}

#[cfg(windows)]
pub fn play_sound(cue: Option<SoundCue>) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let wav: &'static [u8] = match cue {
        Some(SoundCue::Beep) => include_bytes!("../assets/sounds/beep.wav"),
        Some(SoundCue::End) => include_bytes!("../assets/sounds/end.wav"),
        None => return,
    };
    // The embedded slices live for the whole program, so asynchronous playback
    // can safely read them directly as an in-memory WAV image.
    unsafe {
        PlaySoundW(
            wav.as_ptr() as *const u16,
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
pub fn play_sound(cue: Option<SoundCue>) {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    let (filename, wav): (&str, &[u8]) = match cue {
        Some(SoundCue::Beep) => ("beep.wav", include_bytes!("../assets/sounds/beep.wav")),
        Some(SoundCue::End) => ("end.wav", include_bytes!("../assets/sounds/end.wav")),
        None => return,
    };

    let _ = std::thread::Builder::new().spawn(move || {
        let exe = std::env::current_exe().ok();
        let path = exe.as_deref().and_then(Path::parent).into_iter()
            .flat_map(|dir| [dir.join(filename), dir.join("assets/sounds").join(filename)])
            .chain([Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds").join(filename)])
            .find(|path| path.is_file());

        for player in ["paplay", "aplay"] {
            let mut command = Command::new(player);
            command.stdout(Stdio::null()).stderr(Stdio::null());
            if let Some(path) = &path {
                command.arg(path).stdin(Stdio::null());
            } else {
                command.stdin(Stdio::piped());
                if player == "paplay" {
                    // Embedded WAVs use a standard 44-byte header and 24 kHz mono PCM.
                    command.args(["--raw", "--format=s16le", "--rate=24000", "--channels=1"]);
                }
            }
            if let Ok(mut child) = command.spawn() {
                if let Some(mut input) = child.stdin.take() {
                    let data = if player == "paplay" { &wav[44..] } else { wav };
                    let _ = input.write_all(data);
                }
                if child.wait().is_ok_and(|status| status.success()) {
                    break;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_minutes_set_duration_and_clamp() {
        let now = Instant::now();
        let mut timer = Timer::default();
        for delta in [5, 5, 1, 1] {
            timer.apply(Action::AdjustMinutes(delta), now);
        }
        assert_eq!((timer.minutes, timer.seconds), (15, 900));
        for _ in 0..10 {
            timer.apply(Action::AdjustMinutes(5), now);
        }
        assert_eq!((timer.minutes, timer.seconds), (60, 3600));
        for _ in 0..12 {
            timer.apply(Action::AdjustMinutes(-5), now);
        }
        assert_eq!((timer.minutes, timer.seconds), (1, 60));
    }

    #[test]
    fn duration_controls_are_disabled_while_running() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::ToggleRun, now);
        let later = now + Duration::from_secs(10);
        timer.apply(Action::AdjustMinutes(5), later);
        timer.apply(Action::Preset(1), later);
        assert_eq!((timer.status, timer.minutes, timer.seconds), (Status::Running, 3, 170));
        timer.apply(Action::ToggleRun, later);
        timer.apply(Action::AdjustMinutes(5), later);
        assert_eq!((timer.status, timer.minutes, timer.seconds), (Status::Ready, 8, 480));
    }

    #[test]
    fn last_five_displayed_seconds_beep_once_each() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::ToggleRun, now);
        assert_eq!(timer.advance(now + Duration::from_secs(174)), (true, None));
        for second in (1..=5).rev() {
            let transition = now + Duration::from_secs(180 - second);
            assert_eq!(timer.advance(transition), (true, Some(SoundCue::Beep)));
            assert_eq!(timer.seconds, second);
            assert_eq!(timer.advance(transition + Duration::from_millis(500)), (false, None));
        }
        assert_eq!(timer.advance(now + Duration::from_secs(180)), (true, Some(SoundCue::End)));
        assert_eq!(timer.advance(now + Duration::from_secs(181)), (false, None));
        let restart = now + Duration::from_secs(182);
        timer.apply(Action::ToggleRun, restart);
        assert_eq!(timer.advance(restart + Duration::from_secs(175)), (true, Some(SoundCue::Beep)));
    }

    #[test]
    fn pause_is_silent_and_reset_suppresses_expiry() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::ToggleRun, now);
        assert_eq!(timer.apply(Action::ToggleRun, now + Duration::from_secs(175)), None);
        let resume = now + Duration::from_secs(181);
        assert_eq!(timer.advance(resume), (false, None));
        assert_eq!(timer.apply(Action::ToggleRun, resume), None);
        assert_eq!(timer.advance(resume), (false, None));
        assert_eq!(timer.advance(resume + Duration::from_secs(1)), (true, Some(SoundCue::Beep)));
        let reset = resume + Duration::from_secs(6);
        assert_eq!(timer.apply(Action::Reset, reset), None);
        assert_eq!(timer.advance(reset), (false, None));
        assert_eq!((timer.status, timer.seconds), (Status::Ready, 180));
    }

    #[test]
    fn skipped_seconds_only_cue_the_current_transition() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::ToggleRun, now);
        let after_skip = now + Duration::from_secs(178);
        assert_eq!(timer.advance(after_skip), (true, Some(SoundCue::Beep)));
        assert_eq!(timer.seconds, 2);
        assert_eq!(timer.advance(after_skip), (false, None));
        let after_deadline = now + Duration::from_secs(182);
        assert_eq!(timer.advance(after_deadline), (true, Some(SoundCue::End)));
        assert_eq!(timer.advance(after_deadline), (false, None));
    }

    #[test]
    fn pause_and_resume_preserve_fractional_seconds() {
        let start = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::Preset(1), start);
        timer.apply(Action::ToggleRun, start);
        assert!(!timer.advance(start + Duration::from_millis(500)).0);
        timer.apply(Action::ToggleRun, start + Duration::from_millis(1500));
        assert_eq!((timer.status, timer.seconds), (Status::Paused, 59));

        let resume = start + Duration::from_secs(70);
        assert!(!timer.advance(resume).0);
        timer.apply(Action::ToggleRun, resume);
        assert!(timer.advance(resume + Duration::from_millis(58_499)).0);
        assert_eq!((timer.status, timer.seconds), (Status::Running, 1));
        assert!(timer.advance(resume + Duration::from_millis(58_500)).0);
        assert_eq!((timer.status, timer.seconds), (Status::Finished, 0));
        assert!(!timer.advance(resume + Duration::from_secs(60)).0);
    }

    #[test]
    fn pause_at_the_deadline_leaves_the_expiry_notice_visible() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::ToggleRun, now);
        timer.apply(Action::ToggleRun, now + Duration::from_secs(180));
        assert_eq!((timer.status, timer.seconds), (Status::Finished, 0));
    }

    #[test]
    fn reset_cancels_deadline_and_finished_timer_can_restart() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.apply(Action::TogglePanel, now);
        timer.apply(Action::Preset(5), now);
        timer.apply(Action::ToggleRun, now);
        assert!(!timer.open);
        timer.apply(Action::Preset(1), now);
        assert_eq!(timer.minutes, 5);
        let later = now + Duration::from_secs(310);
        assert!(timer.advance(later).0);
        timer.apply(Action::ToggleRun, later);
        assert_eq!((timer.status, timer.seconds), (Status::Running, 300));
        timer.apply(Action::Reset, later);
        assert!(!timer.advance(later + Duration::from_secs(310)).0);
        assert_eq!((timer.status, timer.seconds), (Status::Ready, 300));
    }
}
