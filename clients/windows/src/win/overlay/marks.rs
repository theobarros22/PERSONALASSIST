//! The v1 marks the brain draws in Guide mode and every other mode
//! (`circle`, `arrow`, `highlight`, `clear`), kept for the overlay thread to
//! paint. Each one fades out after about 6 s, as on macOS; at most 24 are on
//! screen, and the oldest goes first.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use freefall_client_core::backend::MarkLayer;
use freefall_client_core::plan::ScreenMark;

/// How long a mark stays, fade included.
pub const TTL: Duration = Duration::from_millis(6000);
/// The fade at the end of TTL.
pub const FADE: Duration = Duration::from_millis(700);
pub const MAX_ON_SCREEN: usize = 24;

static MARKS: Mutex<Vec<(ScreenMark, Instant)>> = Mutex::new(Vec::new());

pub fn add(mark: ScreenMark, now: Instant) {
    let Ok(mut m) = MARKS.lock() else { return };
    if mark == ScreenMark::Clear {
        m.clear();
        return;
    }
    m.push((mark, now));
    while m.len() > MAX_ON_SCREEN {
        m.remove(0);
    }
}

/// How visible a mark drawn at `at` is at `now`: 1 until the fade, then down
/// to 0 at TTL.
pub fn alpha(at: Instant, now: Instant) -> f64 {
    let age = now.saturating_duration_since(at);
    if age >= TTL {
        return 0.0;
    }
    let left = TTL - age;
    if left >= FADE {
        1.0
    } else {
        left.as_secs_f64() / FADE.as_secs_f64()
    }
}

/// The marks still on screen with their alpha; expired ones are dropped.
pub fn current(now: Instant) -> Vec<(ScreenMark, f64)> {
    let Ok(mut m) = MARKS.lock() else { return vec![] };
    m.retain(|(_, at)| alpha(*at, now) > 0.0);
    m.iter().map(|(mark, at)| (*mark, alpha(*at, now))).collect()
}

/// How long the newest mark still shows (zero when none does).
pub fn showing_for(now: Instant) -> Duration {
    MARKS
        .lock()
        .ok()
        .and_then(|m| m.iter().map(|(_, at)| (*at + TTL).saturating_duration_since(now)).max())
        .unwrap_or_default()
}

/// The overlay as the session's drawing layer. The overlay thread starts
/// with the consent UI's screen (`WinScreen::start`), before the session.
pub struct WinMarks;

impl MarkLayer for WinMarks {
    fn show(&mut self, mark: ScreenMark) -> Result<(), String> {
        add(mark, Instant::now());
        super::SHOWN.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_fade_and_clear() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        assert_eq!(alpha(t0, at(0)), 1.0);
        assert_eq!(alpha(t0, at(5000)), 1.0);
        assert!((alpha(t0, at(5650)) - 0.5).abs() < 0.01);
        assert_eq!(alpha(t0, at(6000)), 0.0);
        add(ScreenMark::Clear, t0);
        add(
            ScreenMark::Circle {
                cx: 1.0,
                cy: 1.0,
                r: 5.0,
            },
            t0,
        );
        add(
            ScreenMark::Arrow {
                x1: 0.0,
                y1: 0.0,
                x2: 9.0,
                y2: 9.0,
            },
            at(1000),
        );
        assert_eq!(current(at(100)).len(), 2);
        assert_eq!(showing_for(at(1000)), TTL);
        assert_eq!(current(at(6500)).len(), 1, "the first one expired");
        add(ScreenMark::Clear, at(6500));
        assert!(current(at(6500)).is_empty());
        for i in 0..30 {
            add(
                ScreenMark::Circle {
                    cx: i as f64,
                    cy: 0.0,
                    r: 3.0,
                },
                at(7000),
            );
        }
        let left = current(at(7000));
        assert_eq!(left.len(), MAX_ON_SCREEN);
        assert!(
            matches!(left[0].0, ScreenMark::Circle { cx, .. } if cx == 6.0),
            "the oldest went first"
        );
        add(ScreenMark::Clear, at(7000));
    }
}
