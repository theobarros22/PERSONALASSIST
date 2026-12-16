//! The live model's voice (`voice.out`): PCM16 24 kHz mono from the brain,
//! played on the default output device through WASAPI in shared mode
//! (AUTOCONVERTPCM, so nothing is resampled here). Playback runs on its own
//! thread; `play` and `flush` only send it a message and never block the
//! session.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use freefall_client_core::audio;
use freefall_client_core::backend::Speaker;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
    eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

/// At most this much voice waits to be played (a minute); more is dropped.
const MAX_QUEUED: usize = 60 * audio::RATE as usize * 2;

enum Msg {
    Pcm(Vec<u8>),
    Flush,
}

pub struct WinSpeaker {
    tx: Sender<Msg>,
}

impl WinSpeaker {
    /// Open the default output device on a playback thread. An error (no
    /// output device) is returned before anything is played.
    pub fn start() -> Result<WinSpeaker, String> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: this thread's own COM apartment, for WASAPI.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            match Output::open() {
                Ok(out) => {
                    let _ = ready_tx.send(Ok(()));
                    out.run(rx);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        });
        ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "speaker: the output device did not open".to_string())??;
        Ok(WinSpeaker { tx })
    }
}

impl Speaker for WinSpeaker {
    fn play(&mut self, pcm: &[u8]) {
        let _ = self.tx.send(Msg::Pcm(pcm.to_vec()));
    }

    fn flush(&mut self) {
        let _ = self.tx.send(Msg::Flush);
    }
}

fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("speaker: {what}: {e}")
}

struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    /// The device buffer, in frames (one frame = one 16-bit sample).
    size: u32,
}

impl Output {
    fn open() -> Result<Output, String> {
        // SAFETY: COM is initialized on this thread; every pointer handed to
        // WASAPI is valid for the call.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err("device list"))?;
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("speaker: no output device ({e})"))?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(err("open"))?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 1,
                nSamplesPerSec: audio::RATE,
                nAvgBytesPerSec: audio::RATE * 2,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            // 200 ms device buffer, in 100 ns units: a flush is heard at once.
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(err("format"))?;
            let render: IAudioRenderClient = client.GetService().map_err(err("render service"))?;
            let size = client.GetBufferSize().map_err(err("buffer"))?;
            client.Start().map_err(err("start"))?;
            Ok(Output { client, render, size })
        }
    }

    /// Feed the device until the session's end drops the sender.
    fn run(self, rx: Receiver<Msg>) {
        let mut queued: VecDeque<u8> = VecDeque::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(Msg::Pcm(pcm)) => {
                    if queued.len() + pcm.len() <= MAX_QUEUED {
                        queued.extend(pcm);
                    }
                }
                Ok(Msg::Flush) => {
                    queued.clear();
                    // SAFETY: our own stream; Reset needs it stopped.
                    unsafe {
                        let _ = self.client.Stop();
                        let _ = self.client.Reset();
                        let _ = self.client.Start();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if self.write(&mut queued).is_err() {
                // The device went away (unplugged): drop the voice, keep going.
                queued.clear();
            }
        }
        // SAFETY: stops our own stream.
        let _ = unsafe { self.client.Stop() };
    }

    fn write(&self, queued: &mut VecDeque<u8>) -> Result<(), String> {
        if queued.len() < 2 {
            return Ok(());
        }
        // SAFETY: GetBuffer gives `n` frames of 2 bytes we fill before ReleaseBuffer.
        unsafe {
            let padding = self.client.GetCurrentPadding().map_err(err("padding"))?;
            let n = (self.size.saturating_sub(padding)).min((queued.len() / 2) as u32);
            if n == 0 {
                return Ok(());
            }
            let data = self.render.GetBuffer(n).map_err(err("buffer"))?;
            let out = std::slice::from_raw_parts_mut(data, n as usize * 2);
            for (o, b) in out.iter_mut().zip(queued.drain(..n as usize * 2)) {
                *o = b;
            }
            self.render.ReleaseBuffer(n, 0).map_err(err("release"))?;
        }
        Ok(())
    }
}
