//! Push-to-talk audio for the brain.
//!
//! The brain takes PCM16 little-endian, 24 kHz, mono, as `AudioIn` media
//! frames followed by `input.audio.end`; it transcribes the clip and starts a
//! task from what was said, as the macOS app does when the talk keys are let
//! go. This module turns a WAV file or a microphone's samples into that
//! format and cuts it into frames. It touches no device: the OS clients
//! record, this decides.

/// The brain's audio rate (`media.rs`: PCM16 24 kHz mono).
pub const RATE: u32 = 24_000;
/// One `AudioIn` frame: 100 ms of PCM16 mono at 24 kHz.
pub const CHUNK_BYTES: usize = (RATE as usize / 10) * 2;
/// The brain drops a recording past `MAX_TALK_S` (120 s); stay under it.
pub const MAX_SECONDS: u64 = 120;

/// Interleaved samples in -1.0..=1.0, with their rate and channel count.
#[derive(Debug, Clone, PartialEq)]
pub struct Samples {
    pub data: Vec<f32>,
    pub rate: u32,
    pub channels: u16,
}

/// Read a RIFF/WAVE file: PCM 8, 16, 24 or 32 bit, or IEEE float 32 or 64
/// bit, also wrapped in WAVE_FORMAT_EXTENSIBLE. Any rate, any channel count.
pub fn parse_wav(bytes: &[u8]) -> Result<Samples, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file (no RIFF/WAVE header)".into());
    }
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut pos = 12;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        // A truncated last chunk (common for streamed WAVs) keeps what is there.
        let end = body.saturating_add(size).min(bytes.len());
        let chunk = &bytes[body..end];
        match id {
            b"fmt " => {
                if chunk.len() < 16 {
                    return Err("WAV fmt chunk too short".into());
                }
                let u16_at = |i: usize| u16::from_le_bytes([chunk[i], chunk[i + 1]]);
                let mut tag = u16_at(0);
                let channels = u16_at(2);
                let rate = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
                let bits = u16_at(14);
                // WAVE_FORMAT_EXTENSIBLE: the real tag is the subformat GUID's first two bytes.
                if tag == 0xFFFE && chunk.len() >= 26 {
                    tag = u16_at(24);
                }
                fmt = Some((tag, channels, rate, bits));
            }
            b"data" => {
                let (tag, channels, rate, bits) = fmt.ok_or("WAV data before fmt")?;
                if channels == 0 || rate == 0 {
                    return Err("WAV with no channels or a zero rate".into());
                }
                let data = decode(tag, bits, chunk)?;
                return Ok(Samples { data, rate, channels });
            }
            _ => {}
        }
        // Chunks are padded to an even size.
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    Err("WAV has no data chunk".into())
}

fn decode(tag: u16, bits: u16, raw: &[u8]) -> Result<Vec<f32>, String> {
    const PCM: u16 = 1;
    const FLOAT: u16 = 3;
    Ok(match (tag, bits) {
        (PCM, 8) => raw.iter().map(|&b| (b as f32 - 128.0) / 128.0).collect(),
        (PCM, 16) => raw
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        (PCM, 24) => raw
            .chunks_exact(3)
            .map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0)
            .collect(),
        (PCM, 32) => raw
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()) as f32 / 2_147_483_648.0)
            .collect(),
        (FLOAT, 32) => raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect(),
        (FLOAT, 64) => raw
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()) as f32)
            .collect(),
        _ => return Err(format!("unsupported WAV encoding (format {tag}, {bits} bit)")),
    })
}

/// Down-mix to mono, resample to 24 kHz (linear), clamp, and write PCM16 LE.
pub fn to_brain_pcm(s: &Samples) -> Vec<u8> {
    let ch = s.channels.max(1) as usize;
    let mono: Vec<f32> = s
        .data
        .chunks_exact(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect();
    let out_len = (mono.len() as u64 * RATE as u64 / s.rate.max(1) as u64) as usize;
    let step = s.rate as f64 / RATE as f64;
    let mut out = Vec::with_capacity(out_len * 2);
    for i in 0..out_len {
        let x = i as f64 * step;
        let j = x.floor() as usize;
        let frac = (x - j as f64) as f32;
        let a = mono.get(j).copied().unwrap_or(0.0);
        let b = mono.get(j + 1).copied().unwrap_or(a);
        // The inverse of the 16-bit read (/ 32768), so PCM16 survives unchanged.
        let pcm = ((a + (b - a) * frac) * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

/// Keep at most `MAX_SECONDS` (the brain drops a longer clip whole), on a
/// sample boundary.
pub fn cap(pcm: &[u8]) -> &[u8] {
    let max = RATE as usize * 2 * MAX_SECONDS as usize;
    &pcm[..pcm.len().min(max) & !1]
}

/// A WAV file (PCM16, 24 kHz, mono) holding `pcm` as the brain takes it,
/// for handing a recording to another process (`--voice-file`).
pub fn write_wav(pcm: &[u8]) -> Vec<u8> {
    let data = &pcm[..pcm.len() & !1];
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Seconds of audio in a PCM16 24 kHz mono buffer.
pub fn seconds(pcm: &[u8]) -> f64 {
    pcm.len() as f64 / (RATE as f64 * 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&tag.to_le_bytes());
        fmt.extend_from_slice(&channels.to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        let block = channels * bits / 8;
        fmt.extend_from_slice(&(rate * block as u32).to_le_bytes());
        fmt.extend_from_slice(&block.to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        // An unknown chunk with an odd size, padded, before fmt.
        out.extend_from_slice(b"LIST\x03\0\0\0abc\0");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
        out.extend_from_slice(&fmt);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn pcm16(v: &[i16]) -> Vec<u8> {
        v.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    #[test]
    fn already_brain_format_passes_through() {
        let src = pcm16(&[0, 1000, -1000, 32767, -32767]);
        let s = parse_wav(&wav(1, 1, RATE, 16, &src)).unwrap();
        assert_eq!((s.rate, s.channels, s.data.len()), (RATE, 1, 5));
        assert_eq!(to_brain_pcm(&s), src);
    }

    #[test]
    fn stereo_48k_float_is_mixed_down_and_halved() {
        // 48 kHz stereo: left 0.5, right -0.5 then both 0.5 -> mono 0, 0.5 ...
        let frames: Vec<f32> = (0..480)
            .flat_map(|i| if i % 2 == 0 { [0.5, -0.5] } else { [0.5, 0.5] })
            .collect();
        let raw: Vec<u8> = frames.iter().flat_map(|f| f.to_le_bytes()).collect();
        let s = parse_wav(&wav(3, 2, 48_000, 32, &raw)).unwrap();
        let out = to_brain_pcm(&s);
        assert_eq!(out.len(), 240 * 2, "10 ms at 24 kHz");
        // Every other 48 kHz frame lands on an output sample: the even ones (0.0).
        assert!(out.chunks_exact(2).all(|c| i16::from_le_bytes([c[0], c[1]]) == 0));
    }

    #[test]
    fn upsamples_16k_and_reads_extensible_and_24_bit() {
        let src = pcm16(&[0; 1600]); // 100 ms at 16 kHz
        let s = parse_wav(&wav(1, 1, 16_000, 16, &src)).unwrap();
        assert_eq!(to_brain_pcm(&s).len(), CHUNK_BYTES);

        // WAVE_FORMAT_EXTENSIBLE wrapping 24-bit PCM: tag in the subformat GUID.
        let mut fmt = Vec::new();
        for v in [0xFFFEu16, 1] {
            fmt.extend_from_slice(&v.to_le_bytes());
        }
        fmt.extend_from_slice(&8000u32.to_le_bytes());
        fmt.extend_from_slice(&24000u32.to_le_bytes());
        for v in [3u16, 24, 22, 24] {
            fmt.extend_from_slice(&v.to_le_bytes());
        }
        fmt.extend_from_slice(&4u32.to_le_bytes()); // channel mask
        fmt.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        let mut file = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        file.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
        file.extend_from_slice(&fmt);
        file.extend_from_slice(b"data\x06\0\0\0");
        file.extend_from_slice(&[0, 0, 0x40, 0, 0, 0xC0]); // +0.5, -0.5
        let s = parse_wav(&file).unwrap();
        assert_eq!(s.data, vec![0.5, -0.5]);
    }

    #[test]
    fn bad_files_say_why() {
        assert!(parse_wav(b"nope").unwrap_err().contains("not a WAV"));
        assert!(
            parse_wav(&wav(2, 1, 8000, 4, &[0, 0]))
                .unwrap_err()
                .contains("unsupported")
        );
        let mut no_data = wav(1, 1, RATE, 16, &[]);
        no_data.truncate(no_data.len() - 8);
        assert!(parse_wav(&no_data).unwrap_err().contains("no data"));
    }

    #[test]
    fn written_wav_reads_back_unchanged() {
        let pcm = pcm16(&[0, 1, -1, 12345, -32768, 32767]);
        let s = parse_wav(&write_wav(&pcm)).unwrap();
        assert_eq!((s.rate, s.channels), (RATE, 1));
        assert_eq!(to_brain_pcm(&s), pcm);
        assert_eq!(write_wav(&[1, 2, 3]).len(), 44 + 2, "an odd byte is dropped");
    }

    #[test]
    fn cap_keeps_the_brain_limit_on_a_sample_boundary() {
        let long = vec![0u8; RATE as usize * 2 * (MAX_SECONDS as usize + 1) + 1];
        assert_eq!(cap(&long).len(), RATE as usize * 2 * MAX_SECONDS as usize);
        assert_eq!(cap(&[1, 2, 3]).len(), 2);
        assert_eq!(seconds(&vec![0; CHUNK_BYTES * 10]), 1.0);
    }
}
