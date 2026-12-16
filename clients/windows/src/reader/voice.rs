// Copyright (c) 2026 Freefall contributors
// SPDX-License-Identifier: MIT

//! The reader's voice: Windows.Media.SpeechSynthesis turns one sentence into
//! an in-memory stream, Windows.Media.Playback plays it. Both run on one
//! audio thread (MTA) so the window never waits on speech.
//!
//! One sentence at a time, never the whole text. Each sentence gets its own
//! MediaPlayer whose event handlers carry that sentence's generation; a
//! replaced player is paused, unhooked and closed before the next one opens,
//! so two sentences never sound at once and a late event from an old player
//! only reaches the window with a stale generation, which the state machine
//! ([`super::Player`]) drops. The text is spoken literally (no SSML), never
//! written to disk, never logged. Nothing here uses the network: these are
//! the voices installed on this PC.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{
    MediaPlaybackSession, MediaPlaybackState, MediaPlayer, MediaPlayerAudioCategory, MediaPlayerError,
    MediaPlayerFailedEventArgs,
};
use windows::Media::SpeechSynthesis::{SpeechSynthesisStream, SpeechSynthesizer, VoiceInformation};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::core::{HSTRING, IInspectable, Ref};

use super::Failure;

/// An installed voice, as the window lists it.
#[derive(Debug, Clone)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
}

/// The installed voices and the id of the system's default voice. The
/// calling thread must have COM initialized.
pub fn voices() -> windows::core::Result<(Vec<VoiceInfo>, Option<String>)> {
    let all = SpeechSynthesizer::AllVoices()?;
    let mut out = Vec::new();
    for i in 0..all.Size()? {
        let v = all.GetAt(i)?;
        out.push(VoiceInfo {
            id: v.Id()?.to_string(),
            name: v.DisplayName()?.to_string(),
            language: v.Language()?.to_string(),
        });
    }
    out.sort_by(|a, b| a.language.cmp(&b.language).then(a.name.cmp(&b.name)));
    let default = SpeechSynthesizer::DefaultVoice()
        .and_then(|v| v.Id())
        .ok()
        .map(|h| h.to_string());
    Ok((out, default))
}

fn find_voice(id: &str) -> Option<VoiceInformation> {
    let all = SpeechSynthesizer::AllVoices().ok()?;
    (0..all.Size().ok()?)
        .filter_map(|i| all.GetAt(i).ok())
        .find(|v| v.Id().is_ok_and(|h| h == id))
}

/// What the audio thread reports. Never holds text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The sentence is synthesized: how long it took and the stream's size.
    Prepared(u64, Duration, u64),
    /// The player reached Playing.
    Started(u64),
    /// The player reached Paused.
    Paused(u64),
    Ended(u64),
    Failed(u64, Failure),
    /// A Stop was carried out: no audio is held any more.
    Stopped,
}

/// One sentence to speak.
pub struct Request {
    pub generation: u64,
    pub text: String,
    pub voice_id: String,
    pub rate: f64,
}

enum Cmd {
    Speak(Request),
    Pause,
    Resume,
    Stop,
    Quit,
}

type Notify = Arc<dyn Fn(Event) + Send + Sync>;

/// The audio thread. Dropping it stops the audio, closes the player and
/// waits for the thread to end.
pub struct Engine {
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// `notify` is called on the audio thread and on Windows' media threads.
    /// `volume` is 0.0 to 1.0 (0.0 only for measuring).
    pub fn start(notify: impl Fn(Event) + Send + Sync + 'static, volume: f64) -> Self {
        let (tx, rx) = mpsc::channel();
        let notify: Notify = Arc::new(notify);
        let thread = std::thread::Builder::new()
            .name("reader-audio".into())
            .spawn(move || worker(rx, notify, volume))
            .expect("start the audio thread");
        Self {
            tx,
            thread: Some(thread),
        }
    }

    pub fn speak(&self, request: Request) {
        let _ = self.tx.send(Cmd::Speak(request));
    }

    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(Cmd::Resume);
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The player of one sentence and its event registrations.
struct Active {
    player: MediaPlayer,
    session: MediaPlaybackSession,
    stream: SpeechSynthesisStream,
    ended: i64,
    failed: i64,
    state: i64,
}

impl Active {
    fn open(
        generation: u64,
        stream: SpeechSynthesisStream,
        notify: &Notify,
        volume: f64,
    ) -> windows::core::Result<Self> {
        let player = MediaPlayer::new()?;
        let _ = player.SetAudioCategory(MediaPlayerAudioCategory::Speech);
        player.SetAutoPlay(false)?;
        player.SetVolume(volume)?;
        let n = notify.clone();
        let ended = player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
            n(Event::Ended(generation));
            Ok(())
        }))?;
        let n = notify.clone();
        let failed = player.MediaFailed(&TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(
            move |_, args: Ref<MediaPlayerFailedEventArgs>| {
                let failure = args.ok().map_or(Failure::Playback, classify);
                n(Event::Failed(generation, failure));
                Ok(())
            },
        ))?;
        let session = player.PlaybackSession()?;
        let n = notify.clone();
        let started = Arc::new(AtomicBool::new(false));
        let state = session.PlaybackStateChanged(&TypedEventHandler::<MediaPlaybackSession, IInspectable>::new(
            move |s: Ref<MediaPlaybackSession>, _| {
                match s.ok().and_then(|s| s.PlaybackState()) {
                    Ok(MediaPlaybackState::Playing) => {
                        // Started once; a resume is not a new start.
                        if !started.swap(true, Ordering::SeqCst) {
                            n(Event::Started(generation));
                        }
                    }
                    Ok(MediaPlaybackState::Paused) => n(Event::Paused(generation)),
                    _ => {}
                }
                Ok(())
            },
        ))?;
        let source = MediaSource::CreateFromStream(&stream, &stream.ContentType()?)?;
        player.SetSource(&source)?;
        Ok(Self {
            player,
            session,
            stream,
            ended,
            failed,
            state,
        })
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        let _ = self.player.RemoveMediaEnded(self.ended);
        let _ = self.player.RemoveMediaFailed(self.failed);
        let _ = self.session.RemovePlaybackStateChanged(self.state);
        let _ = self.player.Close();
        let _ = self.stream.Close();
    }
}

/// AUDCLNT_E_* (device gone, endpoint failed) and MF_E_NO_AUDIO_PLAYBACK_DEVICE
/// mean the output device; anything else is a playback failure.
fn classify(args: &MediaPlayerFailedEventArgs) -> Failure {
    let code = args.ExtendedErrorCode().map(|h| h.0 as u32).unwrap_or(0);
    if code & 0xFFFF_0000 == 0x8889_0000 || code == 0xC00D_36FA {
        return Failure::Device;
    }
    match args.Error() {
        Ok(MediaPlayerError::DecodingError) | Ok(MediaPlayerError::SourceNotSupported) => Failure::Playback,
        _ => Failure::Device,
    }
}

fn synthesize(synth: Option<&SpeechSynthesizer>, r: &Request) -> Result<SpeechSynthesisStream, Failure> {
    let synth = synth.ok_or(Failure::Synthesis)?;
    let voice = find_voice(&r.voice_id).ok_or(Failure::NoVoice)?;
    synth.SetVoice(&voice).map_err(|_| Failure::NoVoice)?;
    synth
        .Options()
        .and_then(|o| o.SetSpeakingRate(r.rate))
        .map_err(|_| Failure::Synthesis)?;
    // Plain text, never SSML: markup in the text is read, not obeyed.
    synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(r.text.as_str()))
        .and_then(|op| op.join())
        .map_err(|_| Failure::Synthesis)
}

fn worker(rx: Receiver<Cmd>, notify: Notify, volume: f64) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let synth = SpeechSynthesizer::new().ok();
    let mut backlog: VecDeque<Cmd> = VecDeque::new();
    let mut current: Option<Active> = None;
    while let Some(cmd) = backlog.pop_front().or_else(|| rx.recv().ok()) {
        match cmd {
            Cmd::Quit => break,
            Cmd::Stop => {
                current = None;
                notify(Event::Stopped);
            }
            Cmd::Pause => {
                if let Some(a) = &current {
                    let _ = a.player.Pause();
                }
            }
            Cmd::Resume => {
                if let Some(a) = &current {
                    let _ = a.player.Play();
                }
            }
            Cmd::Speak(r) => {
                current = None;
                let mut paused = false;
                let t0 = Instant::now();
                let stream = match synthesize(synth.as_ref(), &r) {
                    Ok(s) => s,
                    Err(f) => {
                        notify(Event::Failed(r.generation, f));
                        continue;
                    }
                };
                let took = t0.elapsed();
                // Orders that came in during the synthesis: a pause holds the
                // audio, anything else replaces it, in the order sent.
                let mut superseded = false;
                while let Ok(c) = rx.try_recv() {
                    match c {
                        Cmd::Pause if !superseded => paused = true,
                        Cmd::Resume if !superseded => paused = false,
                        other => {
                            superseded = true;
                            backlog.push_back(other);
                        }
                    }
                }
                if superseded {
                    let _ = stream.Close();
                    continue;
                }
                let size = stream.Size().unwrap_or(0);
                notify(Event::Prepared(r.generation, took, size));
                match Active::open(r.generation, stream, &notify, volume) {
                    Ok(a) => {
                        if !paused && a.player.Play().is_err() {
                            notify(Event::Failed(r.generation, Failure::Device));
                        }
                        current = Some(a);
                    }
                    Err(_) => notify(Event::Failed(r.generation, Failure::Playback)),
                }
            }
        }
    }
    drop(current);
    drop(synth);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

/// A GUI-subsystem program has no console: borrow the parent's, if any, so
/// `--vozes` and `--medir` can print.
pub fn attach_console() {
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// `--vozes`: the installed voices, one per line. Prints no text to read.
pub fn list_command() -> i32 {
    attach_console();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    match voices() {
        Ok((list, default)) => {
            println!(
                "{} voz(es) instalada(s) para Windows.Media.SpeechSynthesis:",
                list.len()
            );
            for v in &list {
                let mark = if default.as_deref() == Some(v.id.as_str()) {
                    " (padrão)"
                } else {
                    ""
                };
                println!(
                    "  {} | {} | {}{}",
                    v.language,
                    v.name,
                    super::language_label(&v.language),
                    mark
                );
            }
            if !list.iter().any(|v| v.language.eq_ignore_ascii_case("pt-BR")) {
                println!("Nenhuma voz pt-BR instalada.");
            }
            0
        }
        Err(e) => {
            println!("Não foi possível listar as vozes: {e}");
            1
        }
    }
}

/// Synthetic sentences for measuring, written for this purpose.
const BENCH_PT: &str = "Um assistente pode organizar ideias em uma lista, e você pode pedir um exemplo.";
const BENCH_EN: &str = "An assistant can organize ideas in a list, and you can ask for an example.";

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The 19th of 20 sorted samples, as VALIDACAO.md defines p95.
fn p95(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[(samples.len() * 19).div_ceil(20) - 1]
}

fn p50(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

/// `--medir`: per voice (pt-BR and English, if installed), one cold and 20
/// warm runs of: Speak -> synthesized -> player Playing -> Pause -> Paused ->
/// Stop -> closed. Muted (volume 0): these are API times, not what an ear
/// hears; the audible check is manual.
pub fn bench_command() -> i32 {
    attach_console();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let (list, _) = match voices() {
        Ok(v) => v,
        Err(e) => {
            println!("Não foi possível listar as vozes: {e}");
            return 1;
        }
    };
    let mut picks = Vec::new();
    if let Some(v) = list.iter().find(|v| v.language.eq_ignore_ascii_case("pt-BR")) {
        picks.push((v.clone(), BENCH_PT));
    }
    if let Some(v) = list.iter().find(|v| v.language.to_ascii_lowercase().starts_with("en")) {
        picks.push((v.clone(), BENCH_EN));
    }
    if picks.is_empty() {
        println!("Nenhuma voz pt-BR ou inglês instalada; nada a medir.");
        return 1;
    }
    let (tx, rx) = mpsc::channel::<(Event, Instant)>();
    let engine = Engine::start(
        move |e| {
            let _ = tx.send((e, Instant::now()));
        },
        0.0,
    );
    let wait = |want: &dyn Fn(&Event) -> bool| -> Result<(Event, Instant), String> {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok((e, t)) if want(&e) => return Ok((e, t)),
                Ok((Event::Failed(_, f), _)) => return Err(format!("falha: {f:?}")),
                Ok(_) => {}
                Err(_) => return Err("tempo esgotado (15 s)".into()),
            }
        }
    };
    let mut generation = 0u64;
    let mut code = 0;
    println!("Medição muda (volume 0). Tempos de API, não de audição. 1 execução fria + 20 aquecidas por voz.");
    for (voice, text) in picks {
        println!("\nVoz: {} [{}]", voice.name, voice.language);
        let (mut synth, mut start, mut pause, mut stop) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut min_bytes = u64::MAX;
        for run in 0..21 {
            generation += 1;
            let g = generation;
            let t0 = Instant::now();
            engine.speak(Request {
                generation: g,
                text: text.into(),
                voice_id: voice.id.clone(),
                rate: 1.0,
            });
            let result = (|| {
                let (e, t1) = wait(&|e| matches!(e, Event::Prepared(x, ..) if *x == g))?;
                let Event::Prepared(_, _, bytes) = e else {
                    unreachable!()
                };
                let (_, t2) = wait(&|e| *e == Event::Started(g))?;
                let tp = Instant::now();
                engine.pause();
                let (_, t3) = wait(&|e| *e == Event::Paused(g))?;
                let ts = Instant::now();
                engine.stop();
                let (_, t4) = wait(&|e| *e == Event::Stopped)?;
                Ok::<_, String>((ms(t1 - t0), ms(t2 - t0), ms(t3 - tp), ms(t4 - ts), bytes))
            })();
            match result {
                Ok((s, p, pa, st, bytes)) => {
                    min_bytes = min_bytes.min(bytes);
                    if run == 0 {
                        println!(
                            "  fria: síntese {s:.0} ms, até Playing {p:.0} ms, pausa {pa:.0} ms, parada {st:.0} ms, stream {bytes} bytes"
                        );
                    } else {
                        synth.push(s);
                        start.push(p);
                        pause.push(pa);
                        stop.push(st);
                    }
                }
                Err(e) => {
                    println!("  execução {run}: {e}");
                    engine.stop();
                    code = 1;
                }
            }
        }
        if synth.len() == 20 {
            println!("  20 aquecidas (p50 / p95):");
            println!(
                "    síntese da frase      {:.0} / {:.0} ms",
                p50(&mut synth),
                p95(&mut synth)
            );
            println!(
                "    Ouvir até Playing     {:.0} / {:.0} ms",
                p50(&mut start),
                p95(&mut start)
            );
            println!(
                "    Pausar até Paused     {:.0} / {:.0} ms",
                p50(&mut pause),
                p95(&mut pause)
            );
            println!(
                "    Parar até fechado     {:.0} / {:.0} ms",
                p50(&mut stop),
                p95(&mut stop)
            );
            println!(
                "    menor stream          {min_bytes} bytes (não vazio: {})",
                min_bytes > 0 && min_bytes != u64::MAX
            );
        } else {
            println!("  só {} de 20 execuções aquecidas concluíram", synth.len());
            code = 1;
        }
    }
    drop(engine);
    code
}
