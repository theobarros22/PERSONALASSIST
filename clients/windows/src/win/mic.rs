//! The microphone for `--listen`: the default capture device through WASAPI
//! in shared mode. Windows converts whatever the device runs at to what the
//! brain takes (PCM16, 24 kHz, mono; AUTOCONVERTPCM), so nothing is
//! resampled here. The device is open only while one request is recorded,
//! like push to talk in the macOS app.

use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use freefall_client_core::audio;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eCapture, eConsole,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

/// The runner's `Microphone`: says it is listening, records until Enter or
/// `max`, and says when the microphone is off again.
pub fn record_request(max: Duration) -> Result<Vec<u8>, String> {
    let send = Arc::new(AtomicBool::new(false));
    let flag = send.clone();
    // Enter sends sooner. Without a terminal (stdin closed or redirected
    // empty) only the time limit ends the recording. The thread may outlive
    // the recording when time runs out first; it only sets a flag nobody
    // reads any more.
    std::thread::spawn(move || {
        let mut line = String::new();
        if matches!(std::io::stdin().lock().read_line(&mut line), Ok(n) if n > 0) {
            flag.store(true, Ordering::SeqCst);
        }
    });
    eprintln!(
        "Microphone on: say your request, then press Enter to send (at most {} s).",
        max.as_secs()
    );
    let pcm = record(max, &send);
    eprintln!("Microphone off.");
    pcm
}

fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("microphone: {what}: {e}")
}

/// Record PCM16 24 kHz mono from the default capture device until `stop`
/// is set or `max` has passed.
pub fn record(max: Duration, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    // SAFETY: COM is initialized on this thread (win::init); every pointer
    // handed to WASAPI is valid for the call, and the capture buffer is read
    // only between GetBuffer and ReleaseBuffer, for the frames it reports.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err("device list"))?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(|e| {
            format!(
                "microphone: no input device ({e}). Plug one in, or check Settings > Privacy & security > Microphone"
            )
        })?;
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
        // 200 ms buffer, in 100 ns units.
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000,
                0,
                &format,
                None,
            )
            .map_err(|e| {
                format!(
                    "microphone: access refused or format not supported ({e}). \
                     Allow desktop apps under Settings > Privacy & security > Microphone"
                )
            })?;
        let capture: IAudioCaptureClient = client.GetService().map_err(err("capture service"))?;
        client.Start().map_err(err("start"))?;
        let mut pcm = Vec::new();
        let start = Instant::now();
        let result = (|| {
            while start.elapsed() < max && !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
                loop {
                    let next = capture.GetNextPacketSize().map_err(err("read"))?;
                    if next == 0 {
                        break;
                    }
                    let mut data = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .map_err(err("read"))?;
                    let bytes = frames as usize * 2;
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        pcm.resize(pcm.len() + bytes, 0);
                    } else {
                        pcm.extend_from_slice(std::slice::from_raw_parts(data, bytes));
                    }
                    capture.ReleaseBuffer(frames).map_err(err("read"))?;
                }
            }
            Ok::<(), String>(())
        })();
        let _ = client.Stop();
        result?;
        Ok(audio::cap(&pcm).to_vec())
    }
}
