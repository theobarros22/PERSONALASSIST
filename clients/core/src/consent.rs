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
