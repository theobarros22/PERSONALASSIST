//! Freefall client for Windows.
//!
//! The session, protocol, safety and privacy rules come from
//! `freefall-client-core`. This crate adds the Windows backends:
//!
//! - capture: Windows.Graphics.Capture. Full screen (the default): one
//!   monitor item. Private mode (opt-in): one item per top-level window of
//!   the bound process (pid plus creation time), composited on black; no
//!   window, no frame ([`frame`], [`winlist`], `win::capture`).
//! - accessibility: UI Automation, one cache request on the target's own
//!   windows; password fields are never read ([`uia`], `win::ax`).
//! - input: UIA patterns (Invoke, Toggle, Select, Value, SetFocus) for
//!   element lines and posted window messages for raw lines in background
//!   mode, never moving the pointer ([`background`]); SendInput tagged with
//!   EVENT_TAG only in drive mode, refused while a modifier is held ([`keys`]).
//! - user monitor: low-level keyboard and mouse hooks; Esc twice stops
//!   everything, user input takes over ([`hooks`], `win::monitor`).
//! - consent: an on-screen overlay (the agent's pointer, a tag, an
//!   Approve / Deny card, never captured) asks before drive mode starts and
//!   before each risky step ([`consent_ui`], `win::overlay`, vendored from
//!   carbongotfound/reach, MIT).
//!
//! Everything that decides something is OS-neutral and tested on any OS.
//! The `win` module only calls the Windows APIs and is compiled on Windows
//! (checked from a Mac with `make check-windows`).

pub mod background;
pub mod consent_ui;
pub mod frame;
pub mod hooks;
pub mod keys;
pub mod providers;
pub mod tray;
pub mod uia;
pub mod winlist;

#[cfg(windows)]
pub mod win;

use freefall_client_core::fakes;
use freefall_client_core::runner::{self, Args, FAKE_TARGET, RunHooks};

pub const CLIENT_NAME: &str = "freefall-windows/0.1";

/// Shown before the first frame: what is shared, with whom, and how to stop.
pub fn disclosure(a: &Args) -> String {
    let what = match &a.private {
        Some(name) => format!("only the windows of {name} (Private mode)"),
        None => "your full screen (display 1)".into(),
    };
    let what = if a.live.is_some() && a.live_file.is_none() {
        format!("{what} and your microphone (Live mode)")
    } else {
        what
    };
    format!(
        "Freefall is sharing {what} with the brain at {} until this run ends. \
         Windows draws a yellow border around what is shared. Press Esc twice to stop everything. \
         Esc twice may not reach Freefall while a window running as administrator has focus; \
         click another window first, or close this terminal to stop.",
        a.brain
    )
}

/// The binary: `--fake` runs the fake backends on any OS; otherwise the real
/// Windows backends (Windows only).
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = providers::parse_key_command(&args) {
        return match cmd.and_then(run_key_command) {
            Ok(text) => {
                println!("{text}");
                0
            }
            Err(e) => {
                eprintln!("error: {e}");
                if std::env::var_os(tray::KEY_PROMPT_FROM_TRAY).is_some() {
                    eprintln!("Press Enter to close.");
                    let _ = std::io::stdin().read_line(&mut String::new());
                }
                1
            }
        };
    }
    if let Some(t) = tray::parse_tray_args(&args) {
        return match t {
            Ok(t) => runner::exit_code(run_tray(t)),
            Err(e) => {
                eprintln!("{e}");
                2
            }
        };
    }
    let a = match runner::parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let print = |line: String| println!("{line}");
    let result = if a.fake {
        let backends = fakes::backends(a.private.as_ref().map(|_| FAKE_TARGET)).0;
        runner::run_with_output(CLIENT_NAME, &a, backends, RunHooks::fake(), print)
    } else {
        eprintln!("{}", disclosure(&a));
        real(&a, print)
    };
    runner::exit_code(result)
}

#[cfg(windows)]
fn real(a: &Args, output: impl FnMut(String)) -> Result<(), String> {
    win::init()?;
    let target = a.private.as_deref().map(win::find_target).transpose()?;
    let backends = win::backends(target, a.mode == freefall_client_core::protocol::Mode::Background)?;
    let monitor = win::monitor::Monitor::start()?;
    let screen = win::overlay::WinScreen::start();
    let hooks = RunHooks {
        // Unused without --private (full screen binds nothing).
        target: target.unwrap_or(FAKE_TARGET),
        // The session owns the monitor; the hooks come off when it ends.
        user_events: Box::new(move || monitor.drain()),
        microphone: Some(Box::new(win::mic::record_request)),
        consent: Some(Box::new(consent_ui::OverlayConsent::new(screen))),
        marks: Some(Box::new(win::overlay::WinMarks)),
        live_mic: Some(win::mic::live_mic()),
        speaker: if a.speak {
            match win::speaker::WinSpeaker::start() {
                Ok(s) => Some(Box::new(s)),
                Err(e) => {
                    eprintln!("{e}: Live goes on without the voice");
                    None
                }
            }
        } else {
            None
        },
        stop: live_stop_on_enter(a),
    };
    let result = runner::run_with_output(CLIENT_NAME, a, backends, hooks, output);
    win::overlay::linger();
    result
}

/// A live run ends when a line arrives on stdin (Enter in a terminal; the
/// tray writes one to its Live child). An empty or closed stdin never stops
/// it: then the time limit, Esc twice or the tray's job object does.
#[cfg(windows)]
fn live_stop_on_enter(a: &Args) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    use std::io::BufRead;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if a.live.is_some() {
        let flag = stop.clone();
        std::thread::spawn(move || {
            let mut line = String::new();
            if matches!(std::io::stdin().lock().read_line(&mut line), Ok(n) if n > 0) {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        });
    }
    stop
}

/// `--tray`: the icon by the clock and push to talk (Windows only).
#[cfg(windows)]
fn run_tray(t: tray::TrayArgs) -> Result<(), String> {
    win::init()?;
    // No console window behind the tray when started from a shortcut.
    // SAFETY: detaches this process from its console; nothing reads it later.
    let _ = unsafe { windows::Win32::System::Console::FreeConsole() };
    win::tray::run(t)
}

/// `--set-key`, `--delete-key`, `--keys`: Credential Manager (Windows only).
#[cfg(windows)]
fn run_key_command(cmd: providers::KeyCommand) -> Result<String, String> {
    win::creds::run(cmd)
}

#[cfg(not(windows))]
fn run_key_command(_: providers::KeyCommand) -> Result<String, String> {
    Err("API keys are kept in Windows Credential Manager: run this on Windows".into())
}

#[cfg(not(windows))]
fn run_tray(_: tray::TrayArgs) -> Result<(), String> {
    Err("the tray runs on Windows only".into())
}

#[cfg(not(windows))]
fn real(_: &Args, _: impl FnMut(String)) -> Result<(), String> {
    let _ = RunHooks::fake();
    Err("the real Windows backends run on Windows only; use --fake here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disclosure_names_what_is_shared() {
        let full = runner::parse_args(&["--fake".to_string()]).unwrap();
        assert!(disclosure(&full).contains("full screen"));
        assert!(disclosure(&full).contains("Esc twice"));
        assert!(
            disclosure(&full).contains("running as administrator has focus"),
            "the hooks' known gap is said"
        );
        let private = runner::parse_args(&["--private".to_string(), "notepad".to_string()]).unwrap();
        assert!(disclosure(&private).contains("only the windows of notepad"));
        let live = runner::parse_args(&["--live".to_string(), "60".to_string()]).unwrap();
        assert!(disclosure(&live).contains("your microphone (Live mode)"));
        let file = runner::parse_args(&["--live", "60", "--live-file", "a.wav"].map(String::from)).unwrap();
        assert!(!disclosure(&file).contains("microphone"));
    }

    #[test]
    fn real_backends_say_where_they_run() {
        #[cfg(not(windows))]
        assert!(
            real(&runner::parse_args(&[]).unwrap(), |_| {})
                .unwrap_err()
                .contains("Windows only")
        );
    }
}
