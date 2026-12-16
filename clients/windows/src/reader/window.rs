// Copyright (c) 2026 Freefall contributors
// SPDX-License-Identifier: MIT

//! The reader's window: standard Win32 controls only (edit, combo boxes,
//! buttons, progress bar, static text), so keyboard navigation, focus
//! rectangles, high contrast and screen readers (UI Automation through the
//! controls' own providers) work as in any Windows dialog.
//!
//! - Tab order: text, language, voice, speed, Ouvir, Pausar/Continuar,
//!   Repetir frase, Próxima, Parar. Alt plus the underlined letter jumps to a
//!   control. Esc stops the reading. No global hotkeys.
//! - The sentence being read is shown as the edit's selection (system
//!   highlight colours, so it follows high contrast), repeated in a large
//!   "Frase atual" box, and counted in "Frase X de Y" (text, not colour
//!   only). Moving the highlight never moves keyboard focus.
//! - The status line is a polite live region: actions and errors are
//!   announced once; the automatic move to the next sentence is not.
//! - Per-monitor DPI aware (200% and monitor changes), fonts from the
//!   system's message font, system colours only.
//!
//! The text stays in this process: never read from the clipboard by the
//! app, never logged, never saved, never sent anywhere.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, CreateFontIndirectW, DeleteObject, GetMonitorInfoW, HBRUSH, HFONT, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Accessibility::{
    CAccPropServices, IAccPropServices, LiveSetting_Property_GUID, NotifyWinEvent, Polite,
};
use windows::Win32::UI::Controls::{
    EM_SCROLLCARET, EM_SETLIMITTEXT, EM_SETREADONLY, EM_SETSEL, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx, PBM_SETPOS, PBM_SETRANGE32, PROGRESS_CLASSW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    SystemParametersInfoForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, IsWindowEnabled, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE,
    CBS_DROPDOWNLIST, CHILDID_SELF, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EN_CHANGE, EN_MAXTEXT, ES_AUTOVSCROLL, ES_MULTILINE, ES_NOHIDESEL, ES_WANTRETURN, EVENT_OBJECT_LIVEREGIONCHANGED,
    GetClientRect, GetMessageW, GetWindowTextLengthW, GetWindowTextW, HMENU, IDC_ARROW, IDCANCEL, IsDialogMessageW,
    LoadCursorW, MINMAXINFO, MSG, NONCLIENTMETRICSW, OBJID_CLIENT, PostMessageW, PostQuitMessage, RegisterClassW,
    SPI_GETNONCLIENTMETRICS, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW,
    SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_GETMINMAXINFO, WM_SETFONT, WM_SIZE, WNDCLASSW, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_EX_CONTROLPARENT, WS_GROUP, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, w};

use super::voice::{Engine, Event, Request, VoiceInfo, voices};
use super::{
    DEFAULT_RATE, Document, Failure, Player, RATES, State, default_language, language_label, languages, progress_label,
};

const WM_READER: u32 = WM_APP + 1;

const ID_TITLE: i32 = 100;
const ID_TEXT_LABEL: i32 = 101;
const ID_TEXT: i32 = 102;
const ID_LANG_LABEL: i32 = 103;
const ID_LANG: i32 = 104;
const ID_VOICE_LABEL: i32 = 105;
const ID_VOICE: i32 = 106;
const ID_RATE_LABEL: i32 = 107;
const ID_RATE: i32 = 108;
const ID_PLAY: i32 = 110;
const ID_PAUSE: i32 = 111;
const ID_REPEAT: i32 = 112;
const ID_NEXT: i32 = 113;
const ID_STOP: i32 = 114;
const ID_CURRENT_LABEL: i32 = 120;
const ID_CURRENT: i32 = 121;
const ID_PROGRESS_LABEL: i32 = 122;
const ID_PROGRESS: i32 = 123;
const ID_STATUS: i32 = 124;
const ID_FOOTER: i32 = 125;

/// Large enough that a paste over the reader's limit reaches the reader's
/// own check (with its message) instead of being cut by the control.
const EDIT_LIMIT_UNITS: usize = 2_000_000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn set_text(hwnd: HWND, s: &str) {
    let w = wide(s);
    // SAFETY: our own control; the buffer outlives the call.
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // SAFETY: a message to our own control, with plain values or a pointer
    // that outlives the call.
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}

struct Controls {
    title: HWND,
    text_label: HWND,
    text: HWND,
    lang_label: HWND,
    lang: HWND,
    voice_label: HWND,
    voice: HWND,
    rate_label: HWND,
    rate: HWND,
    play: HWND,
    pause: HWND,
    repeat: HWND,
    next: HWND,
    stop: HWND,
    current_label: HWND,
    current: HWND,
    progress_label: HWND,
    progress: HWND,
    status: HWND,
    footer: HWND,
}

struct Fonts {
    normal: HFONT,
    title: HFONT,
    reading: HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let mut m = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: a correctly sized struct for SPI_GETNONCLIENTMETRICS.
        let ok = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                m.cbSize,
                Some(&mut m as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0).0,
                dpi,
            )
            .is_ok()
        };
        let mut base = m.lfMessageFont;
        if !ok || base.lfHeight == 0 {
            base.lfHeight = -(9 * dpi as i32 / 72);
            let face = wide("Segoe UI");
            base.lfFaceName[..face.len()].copy_from_slice(&face);
        }
        let scaled = |num: i32, weight: i32| {
            let mut f = base;
            f.lfHeight = base.lfHeight * num / 10;
            if weight > 0 {
                f.lfWeight = weight;
            }
            // SAFETY: a valid LOGFONTW.
            unsafe { CreateFontIndirectW(&f) }
        };
        Self {
            normal: scaled(11, 0),
            title: scaled(14, 600),
            reading: scaled(13, 0),
        }
    }

    fn delete(&self) {
        // SAFETY: fonts we created and no longer select anywhere.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.normal.0));
            let _ = DeleteObject(HGDIOBJ(self.title.0));
            let _ = DeleteObject(HGDIOBJ(self.reading.0));
        }
    }
}

struct App {
    hwnd: HWND,
    c: Controls,
    fonts: Fonts,
    dpi: u32,
    voices: Vec<VoiceInfo>,
    default_voice: Option<String>,
    languages: Vec<String>,
    /// Indices into `voices` of the voices listed for the chosen language.
    shown: Vec<usize>,
    doc: Option<Document>,
    player: Player,
    engine: Option<Engine>,
    /// The (document number, sentence) highlighted last.
    highlighted: Option<(u64, usize)>,
    doc_number: u64,
    last_state: State,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app unless it is missing or already in use (a control
/// notifying us while we change it: those notifications are not needed).
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(app) = guard.as_mut()
        {
            f(app);
        }
    });
}

impl App {
    fn px(&self, v: i32) -> i32 {
        v * self.dpi as i32 / 96
    }

    fn all(&self) -> [HWND; 20] {
        let c = &self.c;
        [
            c.title,
            c.text_label,
            c.text,
            c.lang_label,
            c.lang,
            c.voice_label,
            c.voice,
            c.rate_label,
            c.rate,
            c.play,
            c.pause,
            c.repeat,
            c.next,
            c.stop,
            c.current_label,
            c.current,
            c.progress_label,
            c.progress,
            c.status,
            c.footer,
        ]
    }

    fn apply_fonts(&self) {
        for h in self.all() {
            let font = if h == self.c.title {
                self.fonts.title
            } else if h == self.c.text || h == self.c.current {
                self.fonts.reading
            } else {
                self.fonts.normal
            };
            send(h, WM_SETFONT, font.0 as usize, 1);
        }
    }

    fn layout(&self) {
        let mut rc = RECT::default();
        // SAFETY: our own window.
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let m = self.px(16);
        let gap = self.px(8);
        let line = self.px(24);
        let combo = self.px(30);
        let current_h = self.px(72);
        let bar_h = self.px(14);
        let buttons_h = self.px(40);
        let status_h = self.px(48);
        let inner = (w - 2 * m).max(self.px(100));
        let place = |hwnd: HWND, x: i32, y: i32, cw: i32, ch: i32| {
            // SAFETY: our own child control.
            unsafe {
                let _ = SetWindowPos(hwnd, None, x, y, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        };
        let mut y = m;
        place(self.c.title, m, y, inner, self.px(32));
        y += self.px(32) + gap;
        place(self.c.text_label, m, y, inner, line);
        y += line;
        let below = gap
            + line
            + combo
            + gap
            + line
            + current_h
            + gap
            + line
            + bar_h
            + gap
            + buttons_h
            + gap
            + status_h
            + line
            + m;
        let edit_h = (h - y - below).max(self.px(90));
        place(self.c.text, m, y, inner, edit_h);
        y += edit_h + gap;
        let col = inner - 2 * gap;
        let (w1, w2) = (col * 30 / 100, col * 45 / 100);
        let w3 = col - w1 - w2;
        let x2 = m + w1 + gap;
        let x3 = x2 + w2 + gap;
        place(self.c.lang_label, m, y, w1, line);
        place(self.c.voice_label, x2, y, w2, line);
        place(self.c.rate_label, x3, y, w3, line);
        y += line;
        // A combo box's height includes its drop-down list.
        place(self.c.lang, m, y, w1, self.px(300));
        place(self.c.voice, x2, y, w2, self.px(300));
        place(self.c.rate, x3, y, w3, self.px(200));
        y += combo + gap;
        place(self.c.current_label, m, y, inner, line);
        y += line;
        place(self.c.current, m, y, inner, current_h);
        y += current_h + gap;
        place(self.c.progress_label, m, y, inner, line);
        y += line;
        place(self.c.progress, m, y, inner, bar_h);
        y += bar_h + gap;
        let bw = (inner - 4 * gap) / 5;
        for (i, b) in [self.c.play, self.c.pause, self.c.repeat, self.c.next, self.c.stop]
            .into_iter()
            .enumerate()
        {
            place(b, m + i as i32 * (bw + gap), y, bw, buttons_h);
        }
        y += buttons_h + gap;
        place(self.c.status, m, y, inner, status_h);
        y += status_h;
        place(self.c.footer, m, y, inner, line);
    }

    fn selected(&self, combo: HWND) -> Option<usize> {
        usize::try_from(send(combo, CB_GETCURSEL, 0, 0)).ok()
    }

    fn voice_id(&self) -> Option<String> {
        let i = self.selected(self.c.voice)?;
        self.shown.get(i).map(|&v| self.voices[v].id.clone())
    }

    fn rate(&self) -> f64 {
        self.selected(self.c.rate)
            .and_then(|i| RATES.get(i))
            .map_or(1.0, |r| r.0)
    }

    fn fill_languages(&mut self) {
        send(self.c.lang, CB_RESETCONTENT, 0, 0);
        self.languages = languages(self.voices.iter().map(|v| v.language.as_str()));
        if self.languages.is_empty() {
            let s = wide("Nenhuma voz instalada");
            send(self.c.lang, CB_ADDSTRING, 0, s.as_ptr() as isize);
            send(self.c.lang, CB_SETCURSEL, 0, 0);
            return;
        }
        for l in &self.languages {
            let s = wide(&language_label(l));
            send(self.c.lang, CB_ADDSTRING, 0, s.as_ptr() as isize);
        }
        let default_lang = self
            .default_voice
            .as_ref()
            .and_then(|id| self.voices.iter().find(|v| &v.id == id))
            .map(|v| v.language.clone());
        if let Some(i) = default_language(&self.languages, default_lang.as_deref()) {
            send(self.c.lang, CB_SETCURSEL, i, 0);
        }
    }

    fn fill_voices(&mut self) {
        send(self.c.voice, CB_RESETCONTENT, 0, 0);
        self.shown.clear();
        let Some(lang) = self.selected(self.c.lang).and_then(|i| self.languages.get(i)).cloned() else {
            let s = wide("Nenhuma voz instalada");
            send(self.c.voice, CB_ADDSTRING, 0, s.as_ptr() as isize);
            send(self.c.voice, CB_SETCURSEL, 0, 0);
            return;
        };
        self.shown = (0..self.voices.len())
            .filter(|&i| self.voices[i].language.eq_ignore_ascii_case(&lang))
            .collect();
        for &i in &self.shown {
            let v = &self.voices[i];
            let s = wide(&format!("{} ({})", v.name, v.language));
            send(self.c.voice, CB_ADDSTRING, 0, s.as_ptr() as isize);
        }
        let pick = self
            .shown
            .iter()
            .position(|&i| self.default_voice.as_deref() == Some(self.voices[i].id.as_str()))
            .unwrap_or(0);
        send(self.c.voice, CB_SETCURSEL, pick, 0);
    }

    fn edit_text(&self) -> String {
        // SAFETY: our own edit control; the buffer is sized to its length.
        unsafe {
            let n = GetWindowTextLengthW(self.c.text).max(0) as usize;
            let mut buf = vec![0u16; n + 1];
            let got = GetWindowTextW(self.c.text, &mut buf).max(0) as usize;
            String::from_utf16_lossy(&buf[..got])
        }
    }

    /// Writes the status line and tells screen readers once (live region).
    fn announce(&self, s: &str) {
        set_text(self.c.status, s);
        // SAFETY: our own control.
        unsafe {
            NotifyWinEvent(
                EVENT_OBJECT_LIVEREGIONCHANGED,
                self.c.status,
                OBJID_CLIENT.0,
                CHILDID_SELF as i32,
            )
        };
    }

    fn play(&mut self) {
        match self.player.state() {
            State::Paused => {
                self.player.resume();
                self.announce("Lendo.");
                return;
            }
            State::Preparing | State::Playing => return,
            _ => {}
        }
        let text = self.edit_text();
        if self.doc.as_ref().is_none_or(|d| !d.same_text(&text)) {
            match Document::new(text) {
                Ok(d) => {
                    self.player = Player::new(d.len());
                    self.doc = Some(d);
                    self.doc_number += 1;
                    self.highlighted = None;
                }
                Err(e) => {
                    self.announce(&e.message());
                    return;
                }
            }
        }
        if self.voice_id().is_none() {
            self.announce(Failure::NoVoice.message());
            return;
        }
        self.player.play();
        let n = self.player.len();
        self.announce(&format!("Lendo. {n} {}.", if n == 1 { "frase" } else { "frases" }));
    }

    fn command(&mut self, id: i32, code: u32) {
        // Guards, not constant patterns: imported constants in patterns read
        // as new bindings to some scanners (CodeQL), which they are not.
        let clicked = code == BN_CLICKED;
        let selchange = code == CBN_SELCHANGE;
        match id {
            ID_PLAY if clicked => self.play(),
            ID_PAUSE if clicked => {
                self.player.toggle_pause();
                match self.player.state() {
                    State::Paused => self.announce("Pausado. Continuar retoma desta frase."),
                    State::Playing | State::Preparing => self.announce("Lendo."),
                    _ => {}
                }
            }
            ID_REPEAT if clicked => {
                self.player.repeat();
                self.announce("Repetindo a frase.");
            }
            ID_NEXT if clicked => self.player.next(),
            ID_STOP if clicked => self.stop(),
            x if x == IDCANCEL.0 => self.stop(),
            ID_TEXT if code == EN_CHANGE => {
                if !self.player.state().active() && self.doc.is_some() {
                    self.doc = None;
                    self.player = Player::new(0);
                    self.clear_highlight();
                    self.announce("Texto alterado. Ouvir lê o novo texto desde o início.");
                }
            }
            ID_TEXT if code == EN_MAXTEXT => self.announce(
                "O texto colado passou do tamanho máximo do campo e não entrou inteiro. Cole uma parte menor.",
            ),
            ID_LANG if selchange => {
                self.fill_voices();
                self.player.settings_changed();
            }
            ID_VOICE | ID_RATE if selchange => self.player.settings_changed(),
            _ => return,
        }
        self.pump();
        self.refresh();
    }

    fn stop(&mut self) {
        if self.player.state().active() || matches!(self.player.state(), State::Done | State::Error(_)) {
            self.player.stop();
            self.clear_highlight();
            self.announce("Leitura parada. Ouvir recomeça do início.");
        }
    }

    /// Carries the player's orders to the audio thread.
    fn pump(&mut self) {
        loop {
            let effects = self.player.drain();
            if effects.is_empty() {
                return;
            }
            let Some(engine) = &self.engine else { return };
            for e in effects {
                match e {
                    super::Effect::Speak { generation, index } => match (self.voice_id(), &self.doc) {
                        (Some(voice_id), Some(doc)) if index < doc.len() => engine.speak(Request {
                            generation,
                            text: doc.sentence(index).to_string(),
                            voice_id,
                            rate: self.rate(),
                        }),
                        _ => self.player.failed(generation, Failure::NoVoice),
                    },
                    super::Effect::Pause => engine.pause(),
                    super::Effect::Resume => engine.resume(),
                    super::Effect::Stop => engine.stop(),
                }
            }
        }
    }

    fn audio_event(&mut self, wp: usize, lp: isize) {
        let generation = lp as u64;
        match wp & 0xFF {
            1 => self.player.started(generation),
            2 => self.player.ended(generation),
            3 => self.player.failed(generation, Failure::from_code(wp >> 8)),
            _ => return,
        }
        self.pump();
        let state = self.player.state();
        if state != self.last_state {
            match state {
                State::Done => self.announce("Leitura concluída. Ouvir recomeça do início."),
                State::Error(f) => self.announce(f.message()),
                _ => {}
            }
        }
        self.refresh();
    }

    fn clear_highlight(&mut self) {
        self.highlighted = None;
        send(self.c.text, EM_SETSEL, 0, 0);
    }

    fn enable(&self, hwnd: HWND, on: bool) {
        // SAFETY: our own controls. A control losing focus by being disabled
        // hands it to Ouvir or Pausar instead of leaving focus nowhere.
        unsafe {
            if IsWindowEnabled(hwnd).as_bool() == on {
                return;
            }
            if !on && GetFocus() == hwnd {
                let to = if IsWindowEnabled(self.c.pause).as_bool() && hwnd != self.c.pause {
                    self.c.pause
                } else {
                    self.c.play
                };
                let _ = EnableWindow(to, true);
                let _ = SetFocus(Some(to));
            }
            let _ = EnableWindow(hwnd, on);
        }
    }

    fn refresh(&mut self) {
        let state = self.player.state();
        self.last_state = state;
        let len = self.player.len();
        let index = self.player.index();
        set_text(self.c.progress_label, &progress_label(index, len, state));
        let pos = match state {
            State::Done => len,
            State::Ready | State::Empty => 0,
            _ => index + 1,
        };
        send(self.c.progress, PBM_SETRANGE32, 0, len.max(1) as isize);
        send(self.c.progress, PBM_SETPOS, pos, 0);
        let showing = matches!(
            state,
            State::Preparing | State::Playing | State::Paused | State::Done | State::Error(_)
        );
        match (&self.doc, showing) {
            (Some(doc), true) if index < doc.len() => {
                set_text(self.c.current, doc.sentence(index));
                let key = (self.doc_number, index);
                if self.highlighted != Some(key) {
                    let (a, b) = doc.utf16_range(index);
                    send(self.c.text, EM_SETSEL, a as usize, b as isize);
                    send(self.c.text, EM_SCROLLCARET, 0, 0);
                    self.highlighted = Some(key);
                }
            }
            _ => set_text(self.c.current, ""),
        }
        send(self.c.text, EM_SETREADONLY, state.active() as usize, 0);
        set_text(
            self.c.pause,
            if state == State::Paused {
                "&Continuar"
            } else {
                "&Pausar"
            },
        );
        let playing = matches!(state, State::Preparing | State::Playing);
        let has_doc = !matches!(state, State::Empty | State::Ready);
        self.enable(self.c.pause, playing || state == State::Paused);
        self.enable(self.c.repeat, has_doc);
        self.enable(self.c.next, state.active() || matches!(state, State::Error(_)));
        self.enable(self.c.stop, has_doc);
        self.enable(self.c.play, !state.active());
    }

    fn shutdown(&mut self) {
        self.player.shutdown();
        self.pump();
        // Joins the audio thread after it closed the player.
        self.engine = None;
    }
}

fn make_live_region(status: HWND) {
    // SAFETY: COM is initialized on this thread; our own control.
    unsafe {
        let Ok(svc) = CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER) else {
            return;
        };
        let v = VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_I4,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: VARIANT_0_0_0 { lVal: Polite.0 },
                }),
            },
        };
        let _ = svc.SetHwndProp(
            status,
            OBJID_CLIENT.0 as u32,
            CHILDID_SELF,
            LiveSetting_Property_GUID,
            &v,
        );
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            with_app(|a| a.command(id, code));
            LRESULT(0)
        }
        WM_READER => {
            with_app(|a| a.audio_event(wparam.0, lparam.0));
            LRESULT(0)
        }
        WM_SIZE => {
            with_app(|a| a.layout());
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            // SAFETY: Windows passes a valid MINMAXINFO for this message.
            unsafe {
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                info.ptMinTrackSize.x = 520 * dpi / 96;
                info.ptMinTrackSize.y = 600 * dpi / 96;
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            with_app(|a| {
                a.dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
                a.fonts.delete();
                a.fonts = Fonts::new(a.dpi);
                a.apply_fonts();
                // SAFETY: Windows passes the suggested rectangle in lparam.
                unsafe {
                    let r = &*(lparam.0 as *const RECT);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                a.layout();
            });
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|a| a.shutdown());
            // SAFETY: our own window.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn child(parent: HWND, class: PCWSTR, title: &str, style: u32, ex: u32, id: i32) -> windows::core::Result<HWND> {
    let t = wide(title);
    // SAFETY: a child window of our own top-level window.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(ex),
            class,
            PCWSTR(t.as_ptr()),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            0,
            0,
            10,
            10,
            Some(parent),
            Some(HMENU(id as isize as *mut _)),
            None,
            None,
        )
    }
}

/// Opens the window and runs until it is closed. Returns the exit code.
pub fn run() -> i32 {
    match open() {
        Ok(()) => 0,
        Err(e) => {
            super::voice::attach_console();
            eprintln!("freefall-reader: {e}");
            1
        }
    }
}

fn open() -> windows::core::Result<()> {
    // SAFETY: process setup, a plain Win32 window on this thread and its
    // message loop. Everything created here is our own.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);
        let instance = GetModuleHandleW(None)?;
        let class = w!("FreefallReader");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as isize as *mut _),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class,
            w!("Leitura Inteligente - PERSONALASSIST"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let dpi = GetDpiForWindow(hwnd).max(96);
        let label = w!("STATIC");
        let edit = w!("EDIT");
        let button = w!("BUTTON");
        let combo = w!("COMBOBOX");
        let push = (WS_TABSTOP.0) | BS_PUSHBUTTON as u32;
        let list = (WS_TABSTOP | WS_VSCROLL).0 | CBS_DROPDOWNLIST as u32;
        // Creation order is the tab order, and each label right before its
        // control gives the control its accessible name.
        let c = Controls {
            title: child(hwnd, label, "PERSONALASSIST · Leitura Inteligente", 0, 0, ID_TITLE)?,
            text_label: child(
                hwnd,
                label,
                "&Texto da aula (cole aqui o que deseja ouvir)",
                0,
                0,
                ID_TEXT_LABEL,
            )?,
            text: child(
                hwnd,
                edit,
                "",
                (WS_TABSTOP | WS_VSCROLL | WS_GROUP).0
                    | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32,
                WS_EX_CLIENTEDGE.0,
                ID_TEXT,
            )?,
            lang_label: child(hwnd, label, "&Idioma", 0, 0, ID_LANG_LABEL)?,
            lang: child(hwnd, combo, "", list | WS_GROUP.0, 0, ID_LANG)?,
            voice_label: child(hwnd, label, "&Voz", 0, 0, ID_VOICE_LABEL)?,
            voice: child(hwnd, combo, "", list | WS_GROUP.0, 0, ID_VOICE)?,
            rate_label: child(hwnd, label, "Ve&locidade", 0, 0, ID_RATE_LABEL)?,
            rate: child(hwnd, combo, "", list | WS_GROUP.0, 0, ID_RATE)?,
            play: child(hwnd, button, "&Ouvir", push | WS_GROUP.0, 0, ID_PLAY)?,
            pause: child(hwnd, button, "&Pausar", push, 0, ID_PAUSE)?,
            repeat: child(hwnd, button, "&Repetir frase", push, 0, ID_REPEAT)?,
            next: child(hwnd, button, "Pró&xima", push, 0, ID_NEXT)?,
            stop: child(hwnd, button, "P&arar", push, 0, ID_STOP)?,
            current_label: child(hwnd, label, "Frase atual", 0, 0, ID_CURRENT_LABEL)?,
            current: child(hwnd, label, "", 0x80 /* SS_NOPREFIX */, 0, ID_CURRENT)?,
            progress_label: child(hwnd, label, "Nenhuma frase", 0x80, 0, ID_PROGRESS_LABEL)?,
            progress: child(hwnd, PROGRESS_CLASSW, "", 0, 0, ID_PROGRESS)?,
            status: child(hwnd, label, "", 0x80, 0, ID_STATUS)?,
            footer: child(
                hwnd,
                label,
                "Processamento local: o texto não sai deste computador e não é salvo. Esc para a leitura.",
                0x80,
                0,
                ID_FOOTER,
            )?,
        };
        send(c.text, EM_SETLIMITTEXT, EDIT_LIMIT_UNITS, 0);
        for (_, label) in RATES {
            let s = wide(label);
            send(c.rate, CB_ADDSTRING, 0, s.as_ptr() as isize);
        }
        send(c.rate, CB_SETCURSEL, DEFAULT_RATE, 0);
        make_live_region(c.status);

        let (voice_list, default_voice, voice_error) = match voices() {
            Ok((v, d)) => (v, d, None),
            Err(e) => (Vec::new(), None, Some(e)),
        };
        let raw = hwnd.0 as isize;
        let engine = Engine::start(
            move |e| {
                let (kind, generation) = match e {
                    Event::Started(g) => (1, g),
                    Event::Ended(g) => (2, g),
                    Event::Failed(g, f) => (3 | (f.code() << 8), g),
                    _ => return,
                };
                // Posting to our window fails harmlessly once it is gone.
                let _ = PostMessageW(
                    Some(HWND(raw as *mut _)),
                    WM_READER,
                    WPARAM(kind),
                    LPARAM(generation as isize),
                );
            },
            1.0,
        );
        let mut app = App {
            hwnd,
            c,
            fonts: Fonts::new(dpi),
            dpi,
            voices: voice_list,
            default_voice,
            languages: Vec::new(),
            shown: Vec::new(),
            doc: None,
            player: Player::new(0),
            engine: Some(engine),
            highlighted: None,
            doc_number: 0,
            last_state: State::Empty,
        };
        app.apply_fonts();
        app.fill_languages();
        app.fill_voices();
        let has_pt = app.voices.iter().any(|v| v.language.eq_ignore_ascii_case("pt-BR"));
        let first = if voice_error.is_some() || app.voices.is_empty() {
            "Nenhuma voz do Windows foi encontrada. Instale uma em Configurações > Hora e idioma > Fala > Adicionar vozes e abra o leitor de novo.".to_string()
        } else if !has_pt {
            "Cole um texto e pressione Ouvir. Nenhuma voz em português do Brasil está instalada: para instalar, abra Configurações > Hora e idioma > Fala > Adicionar vozes.".to_string()
        } else {
            "Cole um texto e pressione Ouvir.".to_string()
        };
        set_text(app.c.status, &first);
        app.refresh();

        // A comfortable first size, inside the monitor's work area.
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let ww = app.px(820).min(work.right - work.left);
        let wh = app.px(780).min(work.bottom - work.top);
        let _ = SetWindowPos(
            hwnd,
            None,
            work.left + ((work.right - work.left) - ww) / 2,
            work.top + ((work.bottom - work.top) - wh) / 2,
            ww,
            wh,
            SWP_NOZORDER,
        );
        app.layout();
        let text = app.c.text;
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        with_app(|a| a.layout());
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(text));

        let mut msg = MSG::default();
        // 0 is WM_QUIT and -1 an error: both end the loop.
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            // Tab, Shift+Tab, Alt+letter, Esc (IDCANCEL) as in a dialog.
            if IsDialogMessageW(hwnd, &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|cell| {
            if let Some(mut app) = cell.borrow_mut().take() {
                app.shutdown();
                app.fonts.delete();
            }
        });
        if com.is_ok() {
            CoUninitialize();
        }
    }
    Ok(())
}
