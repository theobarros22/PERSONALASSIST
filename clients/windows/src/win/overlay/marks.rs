//! The drawings the brain sends in Guide mode and every other mode
//! (freefall_client_core::draw: box, circle, arrow, step, label, card, pen,
//! marker, answer, ...), kept for the overlay thread to paint. The board in
//! the core keeps the limits (24 on screen, 8 kept, the same @id replaces,
//! erase, clear) and the timing (fade in, about 6 s, fade out), as on macOS.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use freefall_client_core::backend::MarkLayer;
use freefall_client_core::draw::{self, Board, Drawing, Item, Pt, Shape};

/// An answer card that is not kept stays this long. On macOS it stays until
/// the user closes it; this overlay takes no clicks on drawings yet, so it
/// fades instead.
pub const ANSWER_LIFE: f64 = 20.0;
/// How long the process waits at exit for kept drawings (they go with it).
pub const KEPT_LINGER: Duration = Duration::from_secs(12);
/// Shapes take this long to draw themselves on; ink goes at its pace.
const DRAW_ON: f64 = 0.45;

struct State {
    board: Board,
    epoch: Instant,
    next: u64,
    /// The stop generation the board was last checked against: Esc twice
    /// clears every drawing.
    stop: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut g = STATE.lock().ok()?;
    let s = g.get_or_insert_with(|| State {
        board: Board::default(),
        epoch: Instant::now(),
        next: 1,
        stop: super::stop_gen(),
    });
    let stop = super::stop_gen();
    if stop != s.stop {
        s.stop = stop;
        s.board.clear();
    }
    Some(f(s))
}

fn secs(s: &State, now: Instant) -> f64 {
    now.saturating_duration_since(s.epoch).as_secs_f64()
}

/// Show, erase or clear. `unit`: screen pixels per point where it goes (ink pace).
pub fn apply(d: Drawing, now: Instant, unit: f64) -> Result<(), String> {
    with(|s| {
        let t = secs(s, now);
        s.board.expire(t);
        match d {
            Drawing::Clear => {
                s.board.clear();
            }
            Drawing::EraseId(id) => {
                s.board.erase_name(&id);
            }
            Drawing::EraseRect(r) => {
                s.board.erase_touching(r);
            }
            Drawing::Show { spec, place } => {
                let shape = spec.shape();
                let draw_time = match &place {
                    Some(p) if matches!(shape, Shape::Pen | Shape::Marker | Shape::Stroke) => {
                        let speed = spec.speed.map(f64::from).unwrap_or(draw::default_speed(shape));
                        draw::ink_duration(&p.points, speed * unit)
                    }
                    _ if matches!(shape, Shape::Label | Shape::Text | Shape::Card | Shape::Answer) => 0.0,
                    _ => DRAW_ON,
                };
                let life = if shape == Shape::Answer {
                    ANSWER_LIFE
                } else {
                    draw::LIFE
                };
                let key = s.next;
                s.next += 1;
                s.board.add(Item::new(key, spec, place, t, draw_time, life))?;
            }
        }
        Ok(())
    })
    .unwrap_or_else(|| Err("draw_limit: the overlay is not available".into()))
}

/// The drawings still on screen and the board's time now (seconds).
pub fn current(now: Instant) -> (f64, Vec<Item>) {
    with(|s| {
        let t = secs(s, now);
        s.board.expire(t);
        (t, s.board.items.clone())
    })
    .unwrap_or_default()
}

/// True while anything is drawn (the overlay keeps animating).
pub fn any(now: Instant) -> bool {
    !current(now).1.is_empty()
}

/// How long the drawings still show: the last fade, or KEPT_LINGER when a
/// kept one is up (zero when none is).
pub fn showing_for(now: Instant) -> Duration {
    with(|s| {
        let t = secs(s, now);
        s.board.expire(t);
        let fading = Duration::from_secs_f64(s.board.fading_left(t).max(0.0));
        if s.board.kept() > 0 {
            fading.max(KEPT_LINGER)
        } else {
            fading
        }
    })
    .unwrap_or_default()
}

/// The overlay as the session's drawing layer. The overlay thread starts
/// with the consent UI's screen (`WinScreen::start`), before the session.
pub struct WinMarks;

impl MarkLayer for WinMarks {
    fn show(&mut self, d: Drawing) -> Result<(), String> {
        let unit = match &d {
            Drawing::Show { place: Some(p), .. } => self.scale_at(p.anchor),
            _ => 1.0,
        };
        apply(d, Instant::now(), unit)?;
        super::SHOWN.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn scale_at(&self, p: Pt) -> f64 {
        super::dpi::dpi_scale_at(p.0 as i32, p.1 as i32) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freefall_client_core::draw::{DrawSpec, Placement};

    fn show(spec: DrawSpec, at: Instant) -> Result<(), String> {
        let place = Some(Placement {
            rect: [0.0, 0.0, 10.0, 10.0],
            points: vec![(0.0, 0.0), (100.0, 0.0)],
            anchor: (0.0, 0.0),
        });
        apply(Drawing::Show { spec, place }, at, 1.0)
    }

    #[test]
    fn drawings_fade_erase_and_clear() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        apply(Drawing::Clear, t0, 1.0).unwrap();
        let mut named = DrawSpec::new(Shape::Box);
        named.id = Some("a".into());
        show(named.clone(), t0).unwrap();
        show(named, t0).unwrap();
        show(DrawSpec::new(Shape::Circle), at(1000)).unwrap();
        assert_eq!(current(at(100)).1.len(), 2, "the same @id replaces");
        assert!(showing_for(at(1000)) > Duration::from_secs(6));
        assert_eq!(current(at(7500)).1.len(), 1, "the first one faded out");
        apply(Drawing::EraseRect([-1.0, -1.0, 2.0, 2.0]), at(7500), 1.0).unwrap();
        assert!(current(at(7500)).1.is_empty());
        let mut kept = DrawSpec::new(Shape::Pen);
        kept.keep = true;
        kept.id = Some("k".into());
        show(kept, at(8000)).unwrap();
        assert_eq!(showing_for(at(8000)), KEPT_LINGER);
        apply(Drawing::EraseId("k".into()), at(8000), 1.0).unwrap();
        assert!(!any(at(8000)));
        for _ in 0..30 {
            show(DrawSpec::new(Shape::Circle), at(9000)).unwrap();
        }
        assert_eq!(current(at(9000)).1.len(), draw::MAX_ON_SCREEN);
        apply(Drawing::Clear, at(9000), 1.0).unwrap();
        assert!(!any(at(9000)));
    }
}
