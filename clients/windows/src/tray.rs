//! The Windows tray app (`freefall-windows --tray`): an icon by the clock and
//! push to talk, like the macOS menu-bar app. Hold the talk keys (Ctrl+Space),
//! say what you want, let go: the recording goes to the brain as one request.
//!
//! Each request runs as its own `freefall-windows --voice-file` process, the
//! same command line that is tested end to end: its capture, UI Automation,
//! hooks (Esc twice), consent overlay and exit all stay per request, and the
//! tray only records, starts the run and shows how it ended. The brain is
//! started once, if nothing answers at the brain URL, and stopped on Quit.
//!
//! Only the decisions live here, tested on any OS; the Win32 window, icon,
//! hotkey and menu are `win::tray`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use freefall_client_core::audio;
use freefall_client_core::protocol::{DEFAULT_BRAIN_URL, Mode};

/// A talk shorter than this is a slip of the keys, not a request.
pub const MIN_TALK: Duration = Duration::from_millis(300);
/// The longest recording (the brain drops anything longer).
pub const MAX_TALK: Duration = Duration::from_secs(audio::MAX_SECONDS);
/// How long one request may run before its process gives up.
pub const RUN_SECONDS: u64 = 120;
/// Set on the key prompt the tray opens: on an error it waits for Enter, so
/// the message stays readable before its console closes.
pub const KEY_PROMPT_FROM_TRAY: &str = "FREEFALL_KEY_PROMPT_FROM_TRAY";

/// The tray's command line: `--tray [--brain URL] [--mode MODE] [--provider NAME]`.
#[derive(Debug, Clone, PartialEq)]
pub struct TrayArgs {
    pub brain: String,
    pub mode: Mode,
    /// The model for this run (a shortcut can pin one); None: the one last
    /// picked in the Model menu.
    pub provider: Option<&'static crate::providers::Provider>,
}

/// None when `args` is not a tray command line (no `--tray`).
pub fn parse_tray_args(args: &[String]) -> Option<Result<TrayArgs, String>> {
    if !args.iter().any(|a| a == "--tray") {
        return None;
    }
    let mut t = TrayArgs {
        brain: DEFAULT_BRAIN_URL.into(),
        // The tray acts in the app you are in without moving your pointer,
        // as the macOS app does by default.
        mode: Mode::Background,
        provider: None,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{flag} needs a value"));
        let r: Result<(), String> = match flag.as_str() {
            "--tray" => Ok(()),
            "--brain" => value().map(|v| t.brain = v),
            "--mode" => value().and_then(|v| {
                Mode::parse(&v)
                    .map(|m| t.mode = m)
                    .ok_or("mode is dry-run, background, guide or drive".to_string())
            }),
            "--provider" => value().and_then(|v| {
                crate::providers::find(&v)
                    .map(|p| t.provider = Some(p))
                    .ok_or(format!("unknown provider {v}"))
            }),
            other => Err(format!(
                "unknown argument {other} (tray: --tray [--brain URL] [--mode MODE] [--provider NAME])"
            )),
        };
        if let Err(e) = r {
            return Some(Err(e));
        }
    }
    Some(Ok(t))
}

/// Push to talk, as a small state machine the window drives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Talk {
    Idle,
    /// The talk keys are down and the microphone is open.
    Listening {
        since: Instant,
    },
    /// A request is running (its own process).
    Working,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TalkAction {
    Nothing,
    /// Open the microphone.
    StartListening,
    /// Close it and send what was recorded.
    Send,
    /// Close it and drop the recording (too short to be a request).
    Discard,
    /// A request is still running: say so instead of listening.
    Busy,
}

impl Talk {
    /// The talk keys went down.
    pub fn pressed(&mut self, now: Instant) -> TalkAction {
        match *self {
            Talk::Idle => {
                *self = Talk::Listening { since: now };
                TalkAction::StartListening
            }
            Talk::Listening { .. } => TalkAction::Nothing,
            Talk::Working => TalkAction::Busy,
        }
    }

    /// A tick while listening: are the talk keys still held? Letting go (or
    /// reaching the longest recording) ends the recording.
    pub fn tick(&mut self, held: bool, now: Instant) -> TalkAction {
        let Talk::Listening { since } = *self else {
            return TalkAction::Nothing;
        };
        let elapsed = now.saturating_duration_since(since);
        if held && elapsed < MAX_TALK {
            return TalkAction::Nothing;
        }
        if elapsed < MIN_TALK {
            *self = Talk::Idle;
            TalkAction::Discard
        } else {
            *self = Talk::Working;
            TalkAction::Send
        }
    }

    /// The request's process ended (or could not start).
    pub fn finished(&mut self) {
        *self = Talk::Idle;
    }

    /// The tray icon's tooltip.
    pub fn tooltip(&self, mode: Mode) -> String {
        let state = match self {
            Talk::Idle => "ready: hold Ctrl+Space and talk",
            Talk::Listening { .. } => "listening: let go to send",
            Talk::Working => "working: Esc twice stops it",
        };
        format!("Freefall ({}) {state}", mode_label(mode))
    }
}

pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::DryRun => "Dry-run",
        Mode::Background => "Background",
        Mode::Guide => "Guide",
        Mode::Drive => "Drive",
    }
}

/// The command line of one request's process.
pub fn run_args(t: &TrayArgs, wav: &Path) -> Vec<String> {
    vec![
        "--brain".into(),
        t.brain.clone(),
        "--mode".into(),
        t.mode.as_str().into(),
        "--seconds".into(),
        RUN_SECONDS.to_string(),
        "--voice-file".into(),
        wav.to_string_lossy().into_owned(),
    ]
}

/// What the tray says when a request ends: the agent's replies, else the
/// error, else a plain done. At most `limit` characters (a balloon holds 255).
pub fn summary(stdout: &str, stderr: &str, ok: bool, limit: usize) -> String {
    let said: Vec<&str> = stdout.lines().filter_map(|l| l.strip_prefix("say: ")).collect();
    let text = if !said.is_empty() {
        said.join(" ")
    } else if stdout.lines().any(|l| l == "stopped: Esc pressed twice") {
        "Stopped (Esc twice).".into()
    } else if !ok {
        let err = stderr
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("error: "))
            .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("the request failed");
        format!("Not done: {err}")
    } else {
        "Done.".into()
    };
    if text.chars().count() <= limit {
        return text;
    }
    let cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{cut}…")
}

/// The Python that runs the brain, in order: `FREEFALL_PYTHON`; the
/// installer's layout (`bin\freefall-windows.exe` next to
/// `brain\python\python.exe`); a checkout's `.venv` above the executable.
pub fn brain_python(exe: &Path, env: Option<String>, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if let Some(p) = env.filter(|p| !p.trim().is_empty()) {
        return Some(PathBuf::from(p));
    }
    let dir = exe.parent()?;
    let installed = dir
        .parent()
        .map(|root| root.join("brain").join("python").join("python.exe"));
    if let Some(p) = installed.filter(|p| exists(p)) {
        return Some(p);
    }
    dir.ancestors()
        .map(|d| d.join(".venv").join("Scripts").join("python.exe"))
        .find(|p| exists(p))
}

/// Host and port of a `ws://host:port/...` brain URL, for "is it up?" and
/// for starting it on the same port. Only loopback brains are started.
pub fn brain_port(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("ws://")?;
    let authority = rest.split('/').next()?;
    let (host, port) = authority.rsplit_once(':')?;
    matches!(host, "127.0.0.1" | "localhost").then_some(())?;
    port.parse().ok()
}

/// Lowercase hex of `bytes` (the owner token).
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The brain's command line on `port` (after the Python executable).
pub fn brain_args(port: u16) -> Vec<String> {
    ["-B", "-m", "freefall.cli", "serve", "--port"]
        .iter()
        .map(|s| s.to_string())
        .chain([port.to_string()])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn tray_args() {
        assert_eq!(parse_tray_args(&s(&["--text", "hi"])), None);
        let t = parse_tray_args(&s(&["--tray"])).unwrap().unwrap();
        assert_eq!((t.mode, t.brain.as_str()), (Mode::Background, DEFAULT_BRAIN_URL));
        let t = parse_tray_args(&s(&[
            "--tray",
            "--mode",
            "dry-run",
            "--brain",
            "ws://127.0.0.1:9/v1/session",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            (t.mode, t.brain.as_str()),
            (Mode::DryRun, "ws://127.0.0.1:9/v1/session")
        );
        assert!(parse_tray_args(&s(&["--tray", "--mode", "fly"])).unwrap().is_err());
        assert!(parse_tray_args(&s(&["--tray", "--text", "hi"])).unwrap().is_err());
        assert!(parse_tray_args(&s(&["--tray", "--brain"])).unwrap().is_err());
        let t = parse_tray_args(&s(&["--tray", "--provider", "anthropic"]))
            .unwrap()
            .unwrap();
        assert_eq!(t.provider.map(|p| p.name), Some("Anthropic"));
        assert_eq!(parse_tray_args(&s(&["--tray"])).unwrap().unwrap().provider, None);
        assert!(parse_tray_args(&s(&["--tray", "--provider", "nope"])).unwrap().is_err());
    }

    #[test]
    fn push_to_talk() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut talk = Talk::Idle;
        assert_eq!(talk.pressed(t0), TalkAction::StartListening);
        assert_eq!(talk.pressed(ms(10)), TalkAction::Nothing, "key repeat");
        assert_eq!(talk.tick(true, ms(200)), TalkAction::Nothing);
        assert_eq!(talk.tick(false, ms(1500)), TalkAction::Send);
        assert_eq!(talk, Talk::Working);
        assert_eq!(talk.pressed(ms(1600)), TalkAction::Busy, "one request at a time");
        assert_eq!(talk.tick(false, ms(1700)), TalkAction::Nothing);
        talk.finished();
        // A tap is not a request.
        assert_eq!(talk.pressed(ms(2000)), TalkAction::StartListening);
        assert_eq!(talk.tick(false, ms(2100)), TalkAction::Discard);
        assert_eq!(talk, Talk::Idle);
        // Holding past the longest recording sends it.
        talk.pressed(ms(3000));
        assert_eq!(talk.tick(true, ms(3000) + MAX_TALK), TalkAction::Send);
        assert!(talk.tooltip(Mode::Drive).contains("Drive"));
        assert!(Talk::Idle.tooltip(Mode::Background).contains("Ctrl+Space"));
    }

    #[test]
    fn one_request_is_the_tested_command_line() {
        let t = TrayArgs {
            brain: "ws://127.0.0.1:8765/v1/session".into(),
            mode: Mode::Background,
            provider: None,
        };
        let a = run_args(&t, Path::new("C:/tmp/r.wav"));
        let parsed = freefall_client_core::runner::parse_args(&a).unwrap();
        assert_eq!(parsed.voice_file.as_deref(), Some("C:/tmp/r.wav"));
        assert_eq!((parsed.mode, parsed.seconds), (Mode::Background, RUN_SECONDS));
    }

    #[test]
    fn summaries() {
        let out = "session s_1 with freefall/0.2\nc_1 ok=true \nsay: Opened Notepad.\nsay: Typed it.\n";
        assert_eq!(summary(out, "", true, 255), "Opened Notepad. Typed it.");
        assert_eq!(summary("session s\n", "", true, 255), "Done.");
        assert_eq!(
            summary("session s\nstopped: Esc pressed twice\n", "", true, 255),
            "Stopped (Esc twice)."
        );
        assert_eq!(
            summary(
                "",
                "Freefall is sharing...\nerror: voice: No speech heard\n",
                false,
                255
            ),
            "Not done: voice: No speech heard"
        );
        assert_eq!(summary("", "", false, 255), "Not done: the request failed");
        let long = format!("say: {}\n", "a".repeat(400));
        let cut = summary(&long, "", true, 255);
        assert_eq!(cut.chars().count(), 255);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn hex_is_two_lowercase_digits_per_byte() {
        assert_eq!(hex(&[0, 0xab, 0x0f]), "00ab0f");
        assert_eq!(hex(&[7; 32]).len(), 64);
    }

    #[test]
    fn finds_the_brain_python() {
        let exe = Path::new("C:/Program Files/Freefall/bin/freefall-windows.exe");
        let none = |_: &Path| false;
        assert_eq!(
            brain_python(exe, Some("D:/py/python.exe".into()), &none),
            Some(PathBuf::from("D:/py/python.exe"))
        );
        let installed = Path::new("C:/Program Files/Freefall/brain/python/python.exe");
        assert_eq!(
            brain_python(exe, None, &|p| p == installed),
            Some(installed.to_path_buf())
        );
        let dev = Path::new("C:/ff/_t/debug/freefall-windows.exe");
        let venv = Path::new("C:/ff/.venv/Scripts/python.exe");
        assert_eq!(
            brain_python(dev, Some(" ".into()), &|p| p == venv),
            Some(venv.to_path_buf())
        );
        assert_eq!(brain_python(dev, None, &none), None);
    }

    #[test]
    fn only_loopback_brains_are_started() {
        assert_eq!(brain_port(DEFAULT_BRAIN_URL), Some(8765));
        assert_eq!(brain_port("ws://localhost:9000/v1/session"), Some(9000));
        assert_eq!(brain_port("ws://10.0.0.2:8765/v1/session"), None);
        assert_eq!(brain_port("wss://127.0.0.1:8765/"), None);
        assert_eq!(brain_port("ws://127.0.0.1/v1"), None);
        assert_eq!(brain_args(8765).join(" "), "-B -m freefall.cli serve --port 8765");
    }
}
