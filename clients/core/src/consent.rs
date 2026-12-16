//! What the user is asked, on screen, before the agent uses the real mouse
//! and keyboard: once per session to allow drive mode, and before each risky
//! step the brain flags (`confirm.request`).
//!
//! A client without a consent UI denies both (`ConfirmPolicy::Deny`, drive
//! refused). The Windows client's UI is the on-screen overlay card
//! (`freefall-windows`, `overlay`). Every answer that is not an explicit yes
//! before the wait runs out is a no, as on macOS: "If you don't choose Now,
//! Freefall does not do it."

use std::time::Duration;

use crate::plan::PlannedEvent;
use crate::safety::{Decision, InputArbiter, UserEventKind};
use crate::session::UserMonitor;

/// The longest a confirmation waits, whatever the brain asks (macOS caps it
/// the same way). A missing, zero or non-finite countdown waits this long.
pub const MAX_CONFIRM_WAIT: Duration = Duration::from_secs(10);
/// The longest the drive-mode question at session start waits.
pub const DRIVE_CONSENT_WAIT: Duration = Duration::from_secs(30);

/// How long a `confirm.request` with `countdown_s` waits for an answer.
pub fn confirm_wait(countdown_s: f64) -> Duration {
    if countdown_s.is_finite() && countdown_s > 0.0 {
        Duration::from_secs_f64(countdown_s).min(MAX_CONFIRM_WAIT)
    } else {
        MAX_CONFIRM_WAIT
    }
}

/// Whether the user stopped everything (Esc twice) while a question was up.
/// The session passes it in; a UI calls it while it waits and answers no
/// as soon as it returns true.
pub type Stopped<'a> = &'a mut dyn FnMut() -> bool;

/// An on-screen consent UI.
pub trait Consent {
    /// Ask once, before the first frame, whether this session may drive the
    /// real mouse and keyboard. True only on an explicit yes within `wait`.
    fn allow_drive(&mut self, wait: Duration, stopped: Stopped) -> bool;

    /// A risky step: `summary` is the brain's one-line description. True only
    /// on an explicit yes within `wait`.
    fn confirm(&mut self, summary: &str, wait: Duration, stopped: Stopped) -> bool;

    /// Drive mode is about to post `events` (screen pixels): show where.
    fn acting(&mut self, _events: &[PlannedEvent]) {}

    /// The run's state for the overlay: thinking, done, stopped, error, idle.
    fn status(&mut self, _state: &str, _text: &str) {}
}

/// Ask `ui` whether this run may drive, before connecting to the brain: the
/// brain closes a socket that sends no `session.create` for a few seconds, and
/// the user may take longer than that to answer. Esc twice (from `monitor`,
/// keys only, as in [`crate::Client`]) is a no. Returns the answer.
pub fn ask_drive(ui: &mut dyn Consent, monitor: &mut UserMonitor) -> bool {
    let mut arbiter = InputArbiter::new();
    let mut stopped = false;
    let yes = ui.allow_drive(DRIVE_CONSENT_WAIT, &mut || {
        for e in monitor() {
            if matches!(e.kind, UserEventKind::KeyDown { .. } | UserEventKind::KeyUp)
                && arbiter.observe(e, false) == Decision::KillAll
            {
                stopped = true;
            }
        }
        stopped
    });
    yes && !stopped
}

/// A scripted consent UI for tests: answers from a list, records the questions.
#[derive(Default)]
pub struct Scripted {
    pub drive: bool,
    pub answers: std::collections::VecDeque<bool>,
    pub asked: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl Consent for Scripted {
    fn allow_drive(&mut self, wait: Duration, stopped: Stopped) -> bool {
        self.asked.borrow_mut().push(format!("drive {}s", wait.as_secs()));
        self.drive && !stopped()
    }

    fn confirm(&mut self, summary: &str, wait: Duration, stopped: Stopped) -> bool {
        self.asked
            .borrow_mut()
            .push(format!("{summary} {:.1}s", wait.as_secs_f64()));
        let yes = self.answers.pop_front().unwrap_or(false);
        yes && !stopped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_are_capped_and_never_zero() {
        assert_eq!(confirm_wait(3.0), Duration::from_secs(3));
        assert_eq!(confirm_wait(60.0), MAX_CONFIRM_WAIT);
        assert_eq!(confirm_wait(0.0), MAX_CONFIRM_WAIT);
        assert_eq!(confirm_wait(-1.0), MAX_CONFIRM_WAIT);
        assert_eq!(confirm_wait(f64::NAN), MAX_CONFIRM_WAIT);
        assert_eq!(confirm_wait(f64::INFINITY), MAX_CONFIRM_WAIT);
    }

    #[test]
    fn esc_twice_before_connecting_is_a_no() {
        use crate::safety::UserEvent;
        let esc = |t| UserEvent {
            kind: UserEventKind::KeyDown { escape: true },
            tag: 0,
            t,
        };
        let mut yes = Scripted {
            drive: true,
            ..Default::default()
        };
        let mut quiet: UserMonitor = Box::new(Vec::new);
        assert!(ask_drive(&mut yes, &mut quiet));
        let mut pending = vec![esc(1.0), esc(1.2)];
        let mut escape: UserMonitor = Box::new(move || std::mem::take(&mut pending));
        assert!(!ask_drive(&mut yes, &mut escape));
    }

    #[test]
    fn scripted_says_no_once_stopped() {
        let mut s = Scripted {
            drive: true,
            answers: [true].into(),
            ..Default::default()
        };
        assert!(!s.allow_drive(DRIVE_CONSENT_WAIT, &mut || true));
        assert!(!s.confirm("Send", Duration::from_secs(1), &mut || true));
    }
}
