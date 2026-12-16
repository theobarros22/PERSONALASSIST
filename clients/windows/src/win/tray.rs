//! The tray app's Win32 side: a hidden window that owns the notification
//! icon, the push-to-talk hotkey (Ctrl+Space) and the right-click menu. What
//! it decides is in `crate::tray`; each request runs as its own
//! `freefall-windows --voice-file` process.

use std::cell::RefCell;
use std::net::{SocketAddr, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use freefall_client_core::audio;
use freefall_client_core::protocol::Mode;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos,
    GetMessageW, IDI_APPLICATION, KillTimer, LoadIconW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{PCWSTR, w};

use super::mic;
use crate::tray::{self, Talk, TalkAction, TrayArgs};

const WM_TRAY: u32 = WM_APP + 1;
const WM_DONE: u32 = WM_APP + 2;
const HOTKEY_ID: i32 = 1;
const TIMER_ID: usize = 1;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CMD_QUIT: usize = 100;
const MODES: [(usize, Mode); 4] = [
    (10, Mode::DryRun),
    (11, Mode::Background),
    (12, Mode::Guide),
    (13, Mode::Drive),
];

struct App {
    hwnd: HWND,
    args: TrayArgs,
    talk: Talk,
    exe: PathBuf,
    /// Set to end the recording; the recorder thread returns the PCM.
    stop: Arc<AtomicBool>,
    recorder: Option<JoinHandle<Result<Vec<u8>, String>>>,
    /// The finished request's summary, handed over with WM_DONE.
    done: Arc<Mutex<Option<String>>>,
    brain: Option<Child>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

/// Run the tray until Quit. Returns the process exit code.
pub fn run(args: TrayArgs) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("this program's path: {e}"))?;
    // SAFETY: plain Win32 calls on this thread; the window procedure only
    // touches APP, which lives on this thread too.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| format!("module: {e}"))?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("FreefallTray"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err("tray window class could not be registered".into());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("FreefallTray"),
            w!("Freefall"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| format!("tray window: {e}"))?;
        RegisterHotKey(Some(hwnd), HOTKEY_ID, MOD_CONTROL | MOD_NOREPEAT, VK_SPACE.0 as u32).map_err(|e| {
            format!("Ctrl+Space is taken by another program (or another Freefall tray is running): {e}")
        })?;
        let mut app = App {
            hwnd,
            args,
            talk: Talk::Idle,
            exe,
            stop: Arc::new(AtomicBool::new(false)),
            recorder: None,
            done: Arc::new(Mutex::new(None)),
            brain: None,
        };
        icon(&app, NIM_ADD, None);
        let started = start_brain(&mut app);
        if let Some(note) = started {
            icon(&app, NIM_MODIFY, Some(&note));
        }
        APP.with(|a| *a.borrow_mut() = Some(app));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
    }
    if let Some(mut app) = APP.with(|a| a.borrow_mut().take()) {
        icon(&app, NIM_DELETE, None);
        if let Some(mut brain) = app.brain.take() {
            let _ = brain.kill();
            let _ = brain.wait();
        }
    }
    Ok(())
}

/// Start the brain when nothing answers at a loopback brain URL. Returns a
/// note for the user when something needs saying.
fn start_brain(app: &mut App) -> Option<String> {
    let port = tray::brain_port(&app.args.brain)?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok() {
        return None; // a brain is already running: use it as is
    }
    let python = tray::brain_python(&app.exe, std::env::var("FREEFALL_PYTHON").ok(), &|p| p.exists());
    let Some(python) = python else {
        return Some(
            "No brain is running and none was found to start. Set FREEFALL_PYTHON or run `freefall serve`.".into(),
        );
    };
    let log_dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Freefall");
    let _ = std::fs::create_dir_all(&log_dir);
    let log = std::fs::File::create(log_dir.join("brain.log")).ok();
    let (out, err) = match log
        .as_ref()
        .and_then(|f| f.try_clone().ok().map(|g| (f.try_clone().ok(), g)))
    {
        Some((Some(a), b)) => (Stdio::from(a), Stdio::from(b)),
        _ => (Stdio::null(), Stdio::null()),
    };
    match Command::new(&python)
        .args(tray::brain_args(port))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
    {
        Ok(child) => {
            tie_to_tray(&child);
            app.brain = Some(child);
            Some(format!(
                "Brain started. Hold Ctrl+Space and talk. Log: {}",
                log_dir.join("brain.log").display()
            ))
        }
        Err(e) => Some(format!("The brain did not start ({}): {e}", python.display())),
    }
}

/// Add, update or remove the icon; `info` shows a notification balloon.
fn icon(app: &App, op: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE, info: Option<&str>) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: app.hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        ..Default::default()
    };
    // SAFETY: a stock icon, loaded by the system.
    if let Ok(i) = unsafe { LoadIconW(None, IDI_APPLICATION) } {
        data.hIcon = i;
    }
    fill(&mut data.szTip, &app.talk.tooltip(app.args.mode));
    if let Some(text) = info {
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        fill(&mut data.szInfoTitle, "Freefall");
        fill(&mut data.szInfo, text);
    }
    // SAFETY: `data` is fully initialized and lives for the call.
    let _ = unsafe { Shell_NotifyIconW(op, &data) };
}

/// Copy `text` into a fixed UTF-16 buffer, cut to fit, NUL-terminated.
fn fill<const N: usize>(buf: &mut [u16; N], text: &str) {
    let units: Vec<u16> = text.encode_utf16().take(N - 1).collect();
    buf[..units.len()].copy_from_slice(&units);
    buf[units.len()] = 0;
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_ID => {
            with_app(on_hotkey);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ID => {
            with_app(on_tick);
            LRESULT(0)
        }
        WM_DONE => {
            with_app(|app| {
                app.talk.finished();
                let text = app.done.lock().ok().and_then(|mut d| d.take());
                icon(app, NIM_MODIFY, text.as_deref());
            });
            LRESULT(0)
        }
        WM_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if matches!(event, WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONUP) {
                with_app(menu);
            }
            LRESULT(0)
        }
        // SAFETY: the default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn on_hotkey(app: &mut App) {
    match app.talk.pressed(Instant::now()) {
        TalkAction::StartListening => {
            app.stop = Arc::new(AtomicBool::new(false));
            let stop = app.stop.clone();
            app.recorder = Some(std::thread::spawn(move || {
                // SAFETY: this thread's own COM apartment, for WASAPI.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                mic::record(tray::MAX_TALK, &stop)
            }));
            // SAFETY: a timer on our own window.
            unsafe { SetTimer(Some(app.hwnd), TIMER_ID, 30, None) };
            icon(app, NIM_MODIFY, None);
        }
        TalkAction::Busy => icon(
            app,
            NIM_MODIFY,
            Some("Still working on the last request. Esc twice stops it."),
        ),
        _ => {}
    }
}

fn on_tick(app: &mut App) {
    // SAFETY: reads the key's state; no pointers.
    let held = unsafe { GetAsyncKeyState(VK_SPACE.0 as i32) } < 0;
    let action = app.talk.tick(held, Instant::now());
    if !matches!(action, TalkAction::Send | TalkAction::Discard) {
        return;
    }
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(app.hwnd), TIMER_ID) };
    app.stop.store(true, Ordering::SeqCst);
    let recorded = app.recorder.take().map(|r| {
        r.join()
            .unwrap_or_else(|_| Err("the recorder stopped unexpectedly".into()))
    });
    if action == TalkAction::Discard {
        icon(app, NIM_MODIFY, None);
        return;
    }
    let pcm = match recorded {
        Some(Ok(pcm)) => pcm,
        Some(Err(e)) => return finish_now(app, &e),
        None => return finish_now(app, "nothing was recorded"),
    };
    icon(app, NIM_MODIFY, None);
    send(app, pcm);
}

fn finish_now(app: &mut App, text: &str) {
    app.talk.finished();
    icon(app, NIM_MODIFY, Some(text));
}

/// Write the recording to a temporary WAV and run it as one request in its
/// own process; WM_DONE brings back the summary.
fn send(app: &mut App, pcm: Vec<u8>) {
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let wav = std::env::temp_dir().join(format!(
        "freefall-{}-{}.wav",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::SeqCst)
    ));
    if let Err(e) = std::fs::write(&wav, audio::write_wav(&pcm)) {
        return finish_now(app, &format!("could not save the recording: {e}"));
    }
    let exe = app.exe.clone();
    let args = tray::run_args(&app.args, &wav);
    let done = app.done.clone();
    // HWND is not Send; its value is all the thread needs to post back.
    let hwnd = app.hwnd.0 as isize;
    std::thread::spawn(move || {
        let out = Command::new(&exe)
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .output();
        let _ = std::fs::remove_file(&wav);
        let text = match out {
            Ok(o) => tray::summary(
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
                o.status.success(),
                255,
            ),
            Err(e) => format!("Not done: the request did not start: {e}"),
        };
        if let Ok(mut d) = done.lock() {
            *d = Some(text);
        }
        // SAFETY: posting to our tray window, which outlives every request
        // until Quit; a failed post only loses the summary.
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_DONE, WPARAM(0), LPARAM(0)) };
    });
}

fn menu(app: &mut App) {
    // SAFETY: a popup menu we create, show and destroy here.
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (id, mode) in MODES {
            let flags = if mode == app.args.mode {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let label: Vec<u16> = format!("{} mode", tray::mode_label(mode))
                .encode_utf16()
                .chain([0])
                .collect();
            let _ = AppendMenuW(m, flags, id, PCWSTR(label.as_ptr()));
        }
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, CMD_QUIT, w!("Quit Freefall"));
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(app.hwnd);
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, app.hwnd, None);
        let _ = DestroyMenu(m);
        let chosen = chosen.0 as usize;
        if chosen == CMD_QUIT {
            PostQuitMessage(0);
        } else if let Some((_, mode)) = MODES.iter().find(|(id, _)| *id == chosen) {
            app.args.mode = *mode;
            icon(app, NIM_MODIFY, None);
        }
    }
}

/// Put the brain in a job that Windows closes when the tray process ends,
/// however it ends (Quit, a crash, Task Manager): the brain goes with it
/// instead of staying behind with the user's keys. The job's handle is
/// never closed by hand; the process exit closes it.
fn tie_to_tray(child: &Child) {
    static JOB: std::sync::OnceLock<Option<isize>> = std::sync::OnceLock::new();
    let job = JOB.get_or_init(|| {
        // SAFETY: a new unnamed job and a fully initialized limit record.
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .ok()?;
            Some(job.0 as isize)
        }
    });
    if let Some(job) = job {
        // SAFETY: our job and the child's own process handle, both open.
        let _ = unsafe { AssignProcessToJobObject(HANDLE(*job as *mut _), HANDLE(child.as_raw_handle())) };
    }
}
