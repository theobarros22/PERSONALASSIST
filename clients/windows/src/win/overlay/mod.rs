//! The on-screen overlay: the agent's own pointer, a tag saying what it does,
//! and the approval card (Approve / Deny). One click-through, layered,
//! topmost window over the whole virtual screen that never takes focus and
//! is excluded from screen capture (`WDA_EXCLUDEFROMCAPTURE`), so the brain
//! never sees it. It takes clicks only on the card's buttons.
//!
//! `pill` and `dpi` are vendored from carbongotfound/reach (MIT); this file is
//! the small surface they expect from reach-core (events, config, stop
//! generation, cursor position) and the [`Screen`] the consent UI drives.

// Vendored nearly as is, so a later reach fix applies cleanly: reach uses
// more of them than Freefall does, it is Rust 2021 code (an unsafe fn's body
// is one unsafe block), and its style differs from clippy's defaults. Only
// clippy's style and complexity groups are allowed; correctness and
// suspicious lints still apply.
#[allow(dead_code, unsafe_op_in_unsafe_fn, clippy::style, clippy::complexity)]
mod dpi;
#[allow(
    dead_code,
    unsafe_op_in_unsafe_fn,
    unreachable_patterns,
    clippy::style,
    clippy::complexity
)]
mod pill;

pub mod marks;
pub use marks::WinMarks;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, RwLock};

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::consent_ui::Screen;

const AGENT: &str = "Freefall";

/// What the overlay thread is told (reach-core's `Event`, the overlay's part).
#[allow(dead_code)] // UserPause: reach's "you have control"; Freefall stops instead
#[derive(Clone, Debug)]
pub enum Event {
    Pointer {
        agent: String,
        x: i32,
        y: i32,
        kind: String,
        real: bool,
    },
    UserPause {
        agent: String,
        paused: bool,
    },
    Status {
        agent: String,
        state: String,
        text: String,
        id: u32,
    },
    Doing {
        agent: String,
        kind: String,
    },
}

type Sink = Box<dyn Fn(&Event) + Send + Sync>;
static SINKS: RwLock<Vec<Sink>> = RwLock::new(Vec::new());

pub mod events {
    pub fn subscribe(f: impl Fn(&super::Event) + Send + Sync + 'static) {
        super::SINKS.write().unwrap().push(Box::new(f));
    }
}

pub fn emit(e: Event) {
    for f in SINKS.read().unwrap().iter() {
        f(&e);
    }
}

/// Keep the overlay in screen captures (tests and recordings only).
pub static INCLUDE_OVERLAY_IN_CAPTURE: AtomicBool = AtomicBool::new(false);

static STOP_GEN: AtomicU64 = AtomicU64::new(0);
/// Bumped by a stop (Esc twice): the overlay shows "Stopped" and drops a card.
pub fn stop_gen() -> u64 {
    STOP_GEN.load(SeqCst)
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: GetCursorPos writes one POINT we own.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub mod config {
    pub struct Config {
        pub agent_cursor: bool,
        pub cursor_ripple: bool,
    }
    pub fn get() -> Config {
        Config {
            agent_cursor: true,
            cursor_ripple: true,
        }
    }
    pub fn log(s: &str) {
        eprintln!("{s}");
    }
}

/// Answers from the card's buttons, by question id: true is Approve.
static ANSWERS: Mutex<Option<HashMap<u32, bool>>> = Mutex::new(None);

fn on_click(id: u32, decision: &str) {
    if let Ok(mut a) = ANSWERS.lock() {
        a.get_or_insert_with(HashMap::new).insert(id, decision == "approve");
    }
}

/// The overlay as the consent UI's [`Screen`]. Starts the overlay thread.
pub struct WinScreen {
    /// Where the agent's pointer was last shown; a question with no pointer
    /// on screen yet puts it at the middle of the monitor under the user's
    /// cursor, so the card is where the user is looking.
    shown: bool,
}

impl WinScreen {
    pub fn start() -> WinScreen {
        let _ = pill::ANSWER.set(on_click);
        pill::start();
        WinScreen { shown: false }
    }
}

/// The middle of the work area of the monitor under the user's cursor.
fn middle_of_users_monitor() -> (i32, i32) {
    let (x, y) = cursor_pos();
    dpi::displays()
        .into_iter()
        .find(|d| x >= d.bounds.x && x < d.bounds.right() && y >= d.bounds.y && y < d.bounds.bottom())
        .map(|d| (d.work.x + d.work.w / 2 - 150, d.work.y + d.work.h / 2 - 60))
        .unwrap_or((x, y))
}

impl Screen for WinScreen {
    fn ask(&mut self, id: u32, text: &str) -> bool {
        if let Ok(mut a) = ANSWERS.lock() {
            a.get_or_insert_with(HashMap::new).remove(&id);
        }
        if !self.shown {
            let (x, y) = middle_of_users_monitor();
            self.pointer(x, y, "move");
        }
        emit(Event::Status {
            agent: AGENT.into(),
            state: "waiting".into(),
            text: text.into(),
            id,
        });
        true
    }

    fn answer(&mut self, id: u32) -> Option<bool> {
        ANSWERS.lock().ok()?.as_mut()?.remove(&id)
    }

    fn withdraw(&mut self, _id: u32) {
        emit(Event::Status {
            agent: AGENT.into(),
            state: "thinking".into(),
            text: String::new(),
            id: 0,
        });
    }

    fn pointer(&mut self, x: i32, y: i32, kind: &str) {
        self.shown = true;
        SHOWN.store(true, SeqCst);
        emit(Event::Pointer {
            agent: AGENT.into(),
            x,
            y,
            kind: kind.into(),
            real: false,
        });
    }

    fn doing(&mut self, kind: &str) {
        emit(Event::Doing {
            agent: AGENT.into(),
            kind: kind.into(),
        });
    }

    fn status(&mut self, state: &str, text: &str) {
        if state == "stopped" {
            STOP_GEN.fetch_add(1, SeqCst);
        }
        emit(Event::Status {
            agent: AGENT.into(),
            state: state.into(),
            text: text.into(),
            id: 0,
        });
    }
}

static SHOWN: AtomicBool = AtomicBool::new(false);

/// Give the overlay time to draw the run's last state (Done, Stopped, an
/// error) before the process exits, when it showed anything at all, and let
/// the drawings the brain made last (Guide mode) stay until they fade (kept
/// ones a little longer). Esc twice ends the wait.
pub fn linger() {
    if SHOWN.load(SeqCst) {
        let start = std::time::Instant::now();
        let stop = stop_gen();
        let min = std::time::Duration::from_millis(1600);
        loop {
            let now = std::time::Instant::now();
            let left = marks::showing_for(now).max(min.saturating_sub(now - start));
            if left.is_zero() || (stop_gen() != stop && now - start >= min) {
                break;
            }
            std::thread::sleep(left.min(std::time::Duration::from_millis(100)));
        }
    }
}
