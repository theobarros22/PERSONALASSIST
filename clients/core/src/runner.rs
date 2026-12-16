//! The command line both client binaries share.
//!
//! ```text
//! freefall-windows --fake [--brain ws://127.0.0.1:8765/v1/session] [--text "..."]
//!                  [--mode dry-run|background|drive] [--private NAME] [--seconds N]
//! ```
//!
//! Dry-run is the default. `--fake` uses the fake backends (fixture frame,
//! scripted accessibility tree, input recorder): nothing on this machine is
//! captured or touched. Without `--fake` the OS backends are used once they
//! exist. A client without a consent UI denies every confirmation and
//! refuses drive mode; with one (the Windows overlay), drive needs the
//! user's yes on screen before the session starts.
//!
//! A request is typed (`--text`), read from a WAV file (`--voice-file`, any
//! OS, nothing recorded) or spoken (`--listen N`: the OS microphone records
//! for at most N seconds, Enter sends sooner). Voice goes to the brain as
//! push to talk does in the macOS app: the brain transcribes it and plans
//! from what was said.

use std::time::{Duration, Instant};

use crate::audio;
use crate::backend::Backends;
use crate::consent::{self, Consent};
use crate::fakes;
use crate::privacy::{CaptureScope, TargetBinding, private_display};
use crate::protocol::{BrainEvent, DEFAULT_BRAIN_URL, Mode};
use crate::session::{Client, ClientConfig, UserMonitor};
use crate::transport::{Transport, WsTransport};

#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub brain: String,
    pub text: Option<String>,
    pub mode: Mode,
    pub private: Option<String>,
    pub fake: bool,
    pub seconds: u64,
    /// A WAV file to send as the spoken request.
    pub voice_file: Option<String>,
    /// Record the request from the microphone for at most this many seconds.
    pub listen: Option<u64>,
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        brain: DEFAULT_BRAIN_URL.into(),
        text: None,
        mode: Mode::DryRun,
        private: None,
        fake: false,
        seconds: 30,
        voice_file: None,
        listen: None,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--brain" => a.brain = value()?,
            "--text" => a.text = Some(value()?),
            "--mode" => a.mode = Mode::parse(&value()?).ok_or("mode is dry-run, background, guide or drive")?,
            "--private" => a.private = Some(value()?),
            "--seconds" => a.seconds = value()?.parse().map_err(|_| "seconds must be a number")?,
            "--fake" => a.fake = true,
            "--voice-file" => a.voice_file = Some(value()?),
            "--listen" => {
                let n: u64 = value()?.parse().map_err(|_| "listen needs a number of seconds")?;
                if n == 0 || n > audio::MAX_SECONDS {
                    return Err(format!("listen takes 1 to {} seconds", audio::MAX_SECONDS));
                }
                a.listen = Some(n);
            }
            "--help" | "-h" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    // Drive: the drive fixes from the #55 review (held keys, takeover while a
    // batch runs, Private-mode target checks) passed the real-desktop e2e on
    // Windows 11 (tests/e2e_windows.rs, 2026-12-16). The consent is asked on
    // screen in run_with_output; a run without a consent UI refuses drive there.
    if a.text.as_ref().is_some_and(|text| text.trim().is_empty()) {
        return Err("--text needs a non-empty request".into());
    }
    let requests = [a.text.is_some(), a.voice_file.is_some(), a.listen.is_some()];
    if requests.iter().filter(|r| **r).count() > 1 {
        return Err("give one request: --text, --voice-file or --listen".into());
    }
    Ok(a)
}

pub const USAGE: &str = "usage: --fake [--brain URL] [--text TEXT | --voice-file WAV | --listen SECONDS] [--mode dry-run|background|guide] [--private NAME] [--seconds N]";

/// The fake app instance `--private` binds to in fake runs.
pub const FAKE_TARGET: TargetBinding = TargetBinding {
    pid: 4242,
    start_time: 1,
};
const TASK_TIMEOUT: &str = "timed out before the task ended";

/// The binaries' exit code for a run: 0 when the task finished (or there was
/// no task, only a connection check), 1 with the reason on stderr otherwise.
/// Lines already went to stdout, so a failed task still shows its results.
pub fn exit_code(result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

pub fn main(client_name: &str, real: fn() -> Result<Backends, String>) -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let backends = if a.fake {
        fakes::backends(a.private.as_ref().map(|_| FAKE_TARGET)).0
    } else {
        match real() {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{e}");
                return 2;
            }
        }
    };
    exit_code(run_with_output(client_name, &a, backends, RunHooks::fake(), |line| {
        println!("{line}")
    }))
}

/// What an OS binary adds to [`run`]: the real Private-mode target and the
/// user-input monitor (low-level hooks on Windows).
pub struct RunHooks {
    /// The app instance `--private NAME` binds to.
    pub target: TargetBinding,
    /// User input from the OS monitor. The session owns it and polls it
    /// between brain messages and before every command (Esc twice stops
    /// everything, other input takes over).
    pub user_events: UserMonitor,
    /// The on-screen consent UI (drive mode, confirmations). None: drive is
    /// refused and every confirmation is denied.
    pub consent: Option<Box<dyn Consent>>,
    /// The OS microphone for `--listen`: records PCM16 24 kHz mono for at
    /// most the given time, or less when the user sends sooner. None where
    /// the client has no microphone backend.
    pub microphone: Option<Microphone>,
    /// The overlay that draws the v1 marks (circle, arrow, highlight,
    /// clear). None: they are acknowledged as no input.
    pub marks: Option<Box<dyn crate::backend::MarkLayer>>,
}

/// Records one spoken request (PCM16 24 kHz mono, see [`crate::audio`]).
/// The microphone is open only while it runs.
pub type Microphone = Box<dyn FnMut(Duration) -> Result<Vec<u8>, String>>;

/// What the user asked for, ready to send.
enum Request {
    Text(String),
    Voice(Vec<u8>),
}

/// The request from the arguments: text as is, a WAV file converted for the
/// brain, or a recording. Read before connecting, so a bad file or a missing
/// microphone fails before anything is shared.
fn request(
    a: &Args,
    microphone: &mut Option<Microphone>,
    output: &mut impl FnMut(String),
) -> Result<Option<Request>, String> {
    if let Some(text) = &a.text {
        return Ok(Some(Request::Text(text.clone())));
    }
    if let Some(path) = &a.voice_file {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let pcm = audio::to_brain_pcm(&audio::parse_wav(&bytes).map_err(|e| format!("{path}: {e}"))?);
        output(format!("voice: {:.1} s from {path}", audio::seconds(&pcm)));
        return Ok(Some(Request::Voice(pcm)));
    }
    if let Some(seconds) = a.listen {
        let mic = microphone
            .as_mut()
            .ok_or("this client has no microphone backend; use --voice-file")?;
        let pcm = mic(Duration::from_secs(seconds))?;
        output(format!("voice: {:.1} s recorded", audio::seconds(&pcm)));
        return Ok(Some(Request::Voice(pcm)));
    }
    Ok(None)
}

impl RunHooks {
    /// The hooks of a `--fake` run: the fake target, no user input, no consent UI.
    pub fn fake() -> Self {
        RunHooks {
            target: FAKE_TARGET,
            user_events: Box::new(Vec::new),
            microphone: None,
            consent: None,
            marks: None,
        }
    }
}

/// Set by the app that started the brain (the Windows tray) for the brain and
/// for each request it runs; the same name the macOS app uses.
pub const OWNER_TOKEN_ENV: &str = "FREEFALL_OWNER_TOKEN";

/// The owner token from the environment, if it is long enough to count (the
/// brain ignores one shorter than 32 characters).
pub fn owner_token(env: Option<String>) -> Option<String> {
    env.map(|t| t.trim().to_string()).filter(|t| t.len() >= 32)
}

pub const DRIVE_REFUSED: &str = "drive mode needs a consent UI, which this headless client does not have";
pub const DRIVE_DECLINED: &str = "drive mode was not allowed: nothing was shared and nothing was touched";

/// Connect, send one request, answer the brain until the task ends or time is up.
/// A timeout or a task the brain stopped is an error; its lines are dropped
/// (the binaries use [`run_with_output`], which prints them first).
pub fn run(client_name: &str, a: &Args, backends: Backends) -> Result<Vec<String>, String> {
    run_with(client_name, a, backends, RunHooks::fake())
}

/// [`run`] with a real target and a user-input monitor.
pub fn run_with(client_name: &str, a: &Args, backends: Backends, hooks: RunHooks) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    run_with_output(client_name, a, backends, hooks, |line| lines.push(line))?;
    Ok(lines)
}

/// [`run_with`] that hands each line to `output` as it comes, so command
/// results and replies stay visible even when the task fails.
pub fn run_with_output(
    client_name: &str,
    a: &Args,
    backends: Backends,
    hooks: RunHooks,
    mut output: impl FnMut(String),
) -> Result<(), String> {
    let mut hooks = hooks;
    let asks = a.text.is_some() || a.voice_file.is_some() || a.listen.is_some();
    // Don't submit a task the client would abandon at once.
    if asks && a.seconds == 0 {
        return Err(TASK_TIMEOUT.into());
    }
    if a.mode == Mode::Drive && hooks.consent.is_none() {
        return Err(DRIVE_REFUSED.into());
    }
    let request = request(a, &mut hooks.microphone, &mut output)?;
    let mut cfg = ClientConfig::new(client_name);
    cfg.mode = a.mode;
    cfg.owner_token = owner_token(std::env::var(OWNER_TOKEN_ENV).ok());
    if let Some(name) = &a.private {
        // Select once. Capture still checks the bound instance on every frame.
        let display = if cfg.platform.as_deref() == Some("windows") {
            match backends.capture.displays().as_slice() {
                [] => return Err("no display".into()),
                [only] => only.id,
                displays => private_display(hooks.target, displays, &backends.capture.windows())
                    .ok_or_else(|| format!("no visible window of {name:?} on any display"))?,
            }
        } else {
            1
        };
        cfg.scope = CaptureScope::Private {
            display,
            binding: hooks.target,
            name: name.clone(),
        };
    }
    let mut user_events = hooks.user_events;
    let mut ui = hooks.consent;
    // Asked before connecting (the brain does not wait for a slow answer) and
    // before the first frame: a no shares nothing. session.create carries it.
    if a.mode == Mode::Drive {
        let yes = ui
            .as_mut()
            .is_some_and(|ui| consent::ask_drive(ui.as_mut(), &mut user_events));
        if !yes {
            return Err(DRIVE_DECLINED.into());
        }
        cfg.drive_consent = true;
    }
    let t = WsTransport::connect(&a.brain, Duration::from_secs(5))?;
    let mut c = Client::new(cfg, t, backends);
    c.set_user_monitor(user_events);
    if let Some(ui) = ui {
        c.set_consent(ui);
    }
    if let Some(layer) = hooks.marks {
        c.set_marks(layer);
    }
    let created = c.start(Duration::from_secs(5))?;
    output(format!("session {} with {}", created.session, created.brain));
    let sent = c.capture_once()?;
    for line in log_lines("capture", c.log.drain(..)) {
        output(line);
    }
    if !sent {
        // A refused first capture (Private-mode plan or guard) used to leave
        // no trace: the run exited 0 with nothing on screen (#793).
        output("first capture sent no frame".into());
    }
    let outcome = match request {
        None => {
            output("no --text: connection check only".into());
            Ok(())
        }
        Some(req) => {
            match req {
                Request::Text(text) => c.send_text(&text)?,
                Request::Voice(pcm) => c.send_audio(&pcm)?,
            }
            c.consent_status("thinking", "");
            let start = Instant::now();
            wait_for_task(&mut c, Duration::from_secs(a.seconds), || start.elapsed())
        }
    };
    match (&outcome, c.stopped()) {
        (_, true) => c.consent_status("stopped", ""),
        (Ok(()), false) => c.consent_status("done", ""),
        (Err(e), false) => c.consent_status("error", e),
    }
    // Exit: let go of anything the agent still holds (the Drop does it too,
    // for error paths; this one reports what was released).
    let released = c.release_input();
    for r in &c.results {
        output(format!(
            "{} ok={} {}",
            r.cmd_id,
            r.ok,
            r.error.as_deref().unwrap_or_default()
        ));
    }
    for s in &c.said {
        output(format!("say: {s}"));
    }
    if c.stopped() {
        output("stopped: Esc pressed twice".into());
    }
    if !released.is_empty() {
        output(format!("released: {}", released.join(", ")));
    }
    // Windows Background input refusals, one hint per command (public #900).
    for hint in c.refusal_hints() {
        output(hint);
    }
    // The rest of the session log: capture refusals, brain errors,
    // confirmations and release failures (public #907, #806).
    for line in log_lines("log", c.log.drain(..)) {
        output(line);
    }
    outcome
}

/// Session log lines for the terminal, each with `prefix`. A run whose
/// target stays hidden logs the same refusal on every capture, so repeats
/// in a row print once with a count.
pub fn log_lines(prefix: &str, log: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut runs: Vec<(String, usize)> = Vec::new();
    for line in log {
        match runs.last_mut() {
            Some((last, n)) if *last == line => *n += 1,
            _ => runs.push((line, 1)),
        }
    }
    runs.into_iter()
        .map(|(line, n)| match n {
            1 => format!("{prefix}: {line}"),
            n => format!("{prefix}: {line} (x{n})"),
        })
        .collect()
}

/// Answer the brain until the task ends. `Ok` when it is done or the user
/// pressed Esc twice (their own stop, reported as a line); an error when the
/// brain stopped it or `budget` ran out. Polls take the remaining budget, so a
/// huge `--seconds` never overflows an `Instant`.
fn wait_for_task<T: Transport>(
    c: &mut Client<T>,
    budget: Duration,
    mut elapsed: impl FnMut() -> Duration,
) -> Result<(), String> {
    let mut last_frame = Duration::ZERO;
    loop {
        let remaining = budget.saturating_sub(elapsed());
        if remaining.is_zero() {
            break;
        }
        c.poll_user()?;
        if c.stopped() {
            return Ok(());
        }
        let event = c.pump(remaining.min(Duration::from_millis(100)))?;
        if c.stopped() {
            return Ok(()); // Esc twice while a batch ran
        }
        match event {
            Some(BrainEvent::TaskUpdated(t)) => match t.state.as_str() {
                "done" => return Ok(()),
                "stopped" => return Err("task stopped".into()),
                _ => {}
            },
            // A spoken request that never became a task: no speech heard,
            // no speech-to-text key, too long. Waiting would only time out.
            Some(BrainEvent::Error(e)) if e.code.starts_with("audio") => {
                return Err(format!("voice: {}", e.message));
            }
            _ => {}
        }
        // A read can cross both the refresh interval and the task timeout.
        let now = elapsed();
        if now >= budget {
            break;
        }
        if now.saturating_sub(last_frame) >= Duration::from_secs(1) {
            c.capture_once()?;
            last_frame = elapsed();
        }
    }
    Err(TASK_TIMEOUT.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_token_needs_32_characters() {
        assert_eq!(owner_token(None), None);
        assert_eq!(owner_token(Some("short".into())), None);
        assert_eq!(owner_token(Some(format!(" {} ", "a".repeat(64)))), Some("a".repeat(64)));
    }

    #[test]
    fn log_lines_prefix_each_line_and_count_repeats() {
        // public #907: a hidden Private-mode target logs one refusal per
        // capture; the exit print says it once with a count.
        let log = [
            "no frame: NoTargetWindow",
            "no frame: NoTargetWindow",
            "brain error x: y",
            "no frame: NoTargetWindow",
        ];
        assert_eq!(
            log_lines("log", log.map(String::from)),
            [
                "log: no frame: NoTargetWindow (x2)",
                "log: brain error x: y",
                "log: no frame: NoTargetWindow",
            ]
        );
        assert!(log_lines("capture", Vec::new()).is_empty());
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn refresh_only_while_the_task_is_pending() {
        use crate::protocol::{encode, ev};
        use crate::transport::mem_pair;
        use serde_json::json;

        let check = |states: &[&str], seconds, expected, frames| {
            let (transport, mut brain) = mem_pair();
            let (backends, h) = fakes::backends(Some(FAKE_TARGET));
            let mut cfg = ClientConfig::new("test");
            cfg.scope = CaptureScope::Private {
                display: 1,
                binding: FAKE_TARGET,
                name: "Fixture".into(),
            };
            let mut c = Client::new(cfg, transport, backends);
            let created = json!({"session": "s_1", "brain": "test"});
            brain
                .send_text(encode(ev::SESSION_CREATED, Some("s_1"), 0.0, 1, &created))
                .unwrap();
            c.start(Duration::from_secs(1)).unwrap();
            c.capture_once().unwrap();
            for (i, state) in states.iter().enumerate() {
                let task = json!({"task_id": 1, "state": state, "title": "test"});
                brain
                    .send_text(encode(ev::TASK_UPDATED, Some("s_1"), 1.0, i as u64 + 2, &task))
                    .unwrap();
            }
            // The first read reaches the one-second refresh boundary.
            let budget = Duration::from_secs(seconds);
            let mut clock = [0, 1, 1, 1].into_iter().map(Duration::from_secs);
            let outcome = wait_for_task(&mut c, budget, || clock.next().unwrap_or(budget));
            assert_eq!(outcome, expected);
            assert_eq!(*h.grabs.borrow(), frames);
            assert_eq!(h.ax_reads.borrow().len(), frames as usize);
        };
        check(&["done"], u64::MAX, Ok(()), 1);
        check(&["stopped"], 2, Err("task stopped".into()), 1);
        check(&["active"], 1, Err(TASK_TIMEOUT.into()), 1);
        check(&["active", "done"], 2, Ok(()), 2);
    }

    #[test]
    fn one_request_at_a_time_and_listen_is_bounded() {
        let a = parse_args(&s(&["--voice-file", "x.wav"])).unwrap();
        assert_eq!(a.voice_file.as_deref(), Some("x.wav"));
        assert_eq!(parse_args(&s(&["--listen", "8"])).unwrap().listen, Some(8));
        for bad in [
            &["--listen", "0"][..],
            &["--listen", "121"],
            &["--listen", "x"],
            &["--text", "hi", "--listen", "5"],
            &["--text", "hi", "--voice-file", "x.wav"],
            &["--voice-file", "x.wav", "--listen", "5"],
        ] {
            assert!(parse_args(&s(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_missing_voice_file_fails_before_connecting() {
        let a = parse_args(&s(&["--fake", "--voice-file", "/no/such.wav"])).unwrap();
        let err = run("test", &a, fakes::backends(None).0).unwrap_err();
        assert!(err.starts_with("/no/such.wav:"), "{err}");
    }

    #[test]
    fn dry_run_is_the_default_and_drive_needs_a_consent_ui() {
        let a = parse_args(&s(&["--fake", "--text", "hi"])).unwrap();
        assert_eq!(
            (a.mode, a.fake, a.brain.as_str()),
            (Mode::DryRun, true, DEFAULT_BRAIN_URL)
        );
        assert!(parse_args(&s(&["--text", "  "])).is_err());
        // Drive parses; it is refused at run time without a consent UI.
        assert_eq!(parse_args(&s(&["--mode", "drive"])).unwrap().mode, Mode::Drive);
        let drive = parse_args(&s(&["--fake", "--mode", "drive", "--text", "hi"])).unwrap();
        let backends = fakes::backends(None).0;
        assert_eq!(
            run_with_output("test", &drive, backends, RunHooks::fake(), |_| {}),
            Err(DRIVE_REFUSED.into())
        );
        assert!(parse_args(&s(&["--mode"])).is_err());
        assert!(parse_args(&s(&["--bogus"])).is_err());
        assert_eq!(
            parse_args(&s(&["--mode", "background", "--private", "FixtureApp"]))
                .unwrap()
                .private
                .as_deref(),
            Some("FixtureApp")
        );
    }
}
