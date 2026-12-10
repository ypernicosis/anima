//! Audio: the waveform a file draws, and the trims and recordings that go
//! through ffmpeg. The player lives in the window crate (rodio); this module
//! has only what can be tested without a sound card.

use std::path::Path;

pub const AUDIO_EXTS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "aiff", "aif"];

pub fn is_audio(path: &str) -> bool {
    path.rsplit_once('.').map(|(_, e)| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false)
}

/// The ffmpeg program, or an error with the install hint.
pub fn ffmpeg() -> Result<std::path::PathBuf, String> {
    crate::board::export::ffmpeg_path().ok_or_else(|| {
        let hint = if cfg!(windows) { "winget install Gyan.FFmpeg" } else if cfg!(target_os = "macos") { "brew install ffmpeg" } else { "sudo apt install ffmpeg" };
        format!("Para o áudio, instale o ffmpeg ({hint}).")
    })
}

/// The file's length in seconds, from ffprobe (or the WAV header).
pub fn duration(path: &Path) -> Option<f64> {
    if let Ok(ff) = ffmpeg() {
        let probe = ff.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
        if probe.is_file() {
            if let Ok(o) = crate::util::command(probe).args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(path).output() {
                if let Some(d) = String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok() {
                    if d > 0.0 {
                        return Some(d);
                    }
                }
            }
        }
    }
    wav_duration(&std::fs::read(path).ok()?)
}

/// A WAV's length, read from its fmt/data chunks.
pub fn wav_duration(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data = 0u32;
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let size = u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
        let body = i + 8;
        match id {
            b"fmt " if body + 16 <= bytes.len() => {
                channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
                rate = u32::from_le_bytes([bytes[body + 4], bytes[body + 5], bytes[body + 6], bytes[body + 7]]);
                bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            }
            b"data" => {
                data = u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]).min((bytes.len() - body) as u32);
            }
            _ => {}
        }
        i = body + size + (size & 1);
    }
    let frame = (channels as u32) * (bits as u32 / 8).max(1);
    (rate > 0 && frame > 0 && data > 0).then(|| data as f64 / (rate as f64 * frame as f64))
}

/// Reads the file as PCM and returns `buckets` peak amplitudes (0..1), for
/// drawing the waveform. The decode is 8 kHz mono, enough for a shape.
pub fn peaks(path: &Path, buckets: usize) -> Result<Vec<f32>, String> {
    let ff = ffmpeg()?;
    let o = crate::util::command(ff)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("não consegui ler o áudio").trim().to_string());
    }
    Ok(peaks_of_s16(&o.stdout, buckets.max(1)))
}

/// Peak per bucket from raw little-endian s16 mono samples.
pub fn peaks_of_s16(bytes: &[u8], buckets: usize) -> Vec<f32> {
    let n = bytes.len() / 2;
    if n == 0 {
        return vec![0.0; buckets];
    }
    let mut out = Vec::with_capacity(buckets);
    for b in 0..buckets {
        let a = b * n / buckets;
        let z = ((b + 1) * n / buckets).max(a + 1).min(n);
        let mut peak = 0.0f32;
        for i in a..z {
            let v = i16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]) as f32 / 32768.0;
            peak = peak.max(v.abs());
        }
        out.push(peak.min(1.0));
    }
    out
}

/// A trim to `dst`: from `start` to `end` (end 0 means to the end), with a
/// short fade in and out so a cut never clicks.
pub fn trim_cmd(ffmpeg: &Path, src: &Path, dst: &Path, start: f64, end: f64, gain_db: f64) -> std::process::Command {
    let mut c = crate::util::command(ffmpeg);
    c.arg("-y").arg("-hide_banner").arg("-loglevel").arg("error");
    if start > 0.001 {
        c.args(["-ss", &format!("{start:.3}")]);
    }
    c.arg("-i").arg(src);
    if end > start + 0.01 {
        c.args(["-t", &format!("{:.3}", end - start)]);
    }
    let mut filter = String::from("afade=t=in:st=0:d=0.008");
    if end > start + 0.01 {
        let d = (end - start).max(0.02);
        filter.push_str(&format!(",afade=t=out:st={:.3}:d=0.02", (d - 0.02).max(0.0)));
    }
    if gain_db.abs() > 0.05 {
        filter.push_str(&format!(",volume={gain_db:.2}dB"));
    }
    c.args(["-af", &filter]);
    if dst.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        c.args(["-c:a", "pcm_s16le", "-ar", "48000"]);
    } else {
        c.args(["-c:a", "libmp3lame", "-b:a", "192k"]);
    }
    c.arg(dst);
    c
}

/// Records the default input to `dst` while the process runs. On macOS the
/// input is an AVFoundation device; elsewhere ffmpeg's default input is used.
pub fn record_cmd(ffmpeg: &Path, device: &str, dst: &Path) -> std::process::Command {
    let mut c = crate::util::command(ffmpeg);
    c.arg("-y").arg("-hide_banner").arg("-loglevel").arg("error");
    if cfg!(target_os = "macos") {
        c.args(["-f", "avfoundation", "-i", &format!(":{device}")]);
    } else if cfg!(windows) {
        c.args(["-f", "dshow", "-i", "audio=default"]);
    } else {
        c.args(["-f", "pulse", "-i", "default"]);
    }
    c.args(["-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le"]);
    c.arg(dst);
    c
}

/// Cuts the file. Blocks: call it from a worker thread.
pub fn export_trim(src: &Path, dst: &Path, start: f64, end: f64, gain_db: f64) -> Result<(), String> {
    let ff = ffmpeg()?;
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let o = trim_cmd(&ff, src, dst, start, end, gain_db).output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o ffmpeg falhou").trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_corte_tem_fades_e_duracao() {
        let c = trim_cmd(Path::new("/ffmpeg"), Path::new("/a.mp3"), Path::new("/b.wav"), 1.5, 4.0, -3.0);
        let all = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        assert!(all.contains("-ss 1.500"), "{all}");
        assert!(all.contains("-t 2.500"), "{all}");
        assert!(all.contains("afade=t=in"), "{all}");
        assert!(all.contains("afade=t=out"), "{all}");
        assert!(all.contains("volume=-3.00dB"), "{all}");
        assert!(all.contains("pcm_s16le"), "{all}");
    }

    #[test]
    fn o_pico_de_cada_faixa() {
        // 4 samples, 2 buckets: [1000, -3000] and [-32768, 0]
        let mut bytes = Vec::new();
        for v in [1000i16, -3000, -32768, 0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let p = peaks_of_s16(&bytes, 2);
        assert!((p[0] - 3000.0 / 32768.0).abs() < 1e-6, "{p:?}");
        assert!((p[1] - 1.0).abs() < 1e-6, "{p:?}");
    }

    /// The real cut, with ffmpeg: a 3 s tone becomes a 1.5 s WAV.
    #[test]
    fn corta_um_wav_de_verdade() {
        let Ok(ff) = ffmpeg() else {
            eprintln!("ffmpeg ausente: o teste de corte foi pulado");
            return;
        };
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("tom.wav");
        let o = crate::util::command(&ff)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-ac", "2"])
            .arg(&src)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let dst = d.path().join("corte.wav");
        export_trim(&src, &dst, 0.75, 2.25, -3.0).expect("o corte sai");
        let secs = duration(&dst).expect("o wav tem duração");
        assert!((secs - 1.5).abs() < 0.05, "{secs}");
    }

    #[test]
    fn a_duracao_de_um_wav() {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"WAVE");
        b.extend_from_slice(b"fmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&48000u32.to_le_bytes());
        b.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        b.extend_from_slice(&vec![0u8; 48000 * 4]);
        // 48000 frames at 48 kHz = 1 second
        assert!((wav_duration(&b).unwrap() - 1.0).abs() < 1e-6);
    }
}
