//! The engine: decode, convert to the project rate, mix tracks and clips
//! with fades and pans, add the click, and write WAV.
//!
//! The mix is sample-accurate. Reaper's media items and FL Studio's audio
//! clips both let a clip be a window into a file; techne renders those
//! windows into one f32 buffer at the project sample rate, so two stems that
//! start on the same frame stay on the same frame. It is an offline render
//! for playback and export, which keeps the audio path deterministic (the
//! same session always produces the same samples) and lets the UI stay
//! responsive while the mix is prepared on a worker thread.

use crate::daw::meta;
use crate::daw::plugin;
use crate::daw::session::{db_to_lin, track_audible, Session};
use crate::daw::wav;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Decoded {
    pub rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub samples: Vec<f32>,
    pub from_container: bool,
}

impl Decoded {
    pub fn stereo_at(&self, rate: u32) -> Vec<f32> {
        let mut stereo = stereoize(&self.samples, self.channels);
        if rate != self.rate && self.rate > 0 {
            stereo = resample(&stereo, self.rate, rate);
        }
        stereo
    }
}

/// Read any audio as f32 at its native rate/channels.
pub fn decode(path: &Path) -> Result<Decoded, String> {
    if let Ok(info) = wav::read_info(path) {
        if info.is_direct() {
            let samples = wav::read_pcm(path, &info)?;
            return Ok(Decoded { rate: info.sample_rate, channels: info.channels, frames: info.frames, samples, from_container: true });
        }
    }
    decode_ffmpeg(path)
}

fn decode_ffmpeg(path: &Path) -> Result<Decoded, String> {
    let info = meta::probe(path).ok_or_else(|| format!("não consegui ler {}", path.display()))?;
    if info.sample_rate == 0 || info.channels == 0 {
        return Err(format!("{} não tem stream de áudio legível", path.display()));
    }
    let ff = crate::audio::ffmpeg()?;
    let out = crate::util::command(ff)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-map", "a:0", "-f", "f32le", "-acodec", "pcm_f32le", "-"])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o ffmpeg não leu o áudio").trim().to_string());
    }
    let mut samples = Vec::with_capacity(out.stdout.len() / 4);
    for c in out.stdout.chunks_exact(4) {
        samples.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    }
    let frames = samples.len() as u64 / info.channels as u64;
    Ok(Decoded { rate: info.sample_rate, channels: info.channels, frames, samples, from_container: false })
}

fn stereoize(samples: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        let mut out = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            out.push(*s);
            out.push(*s);
        }
        return out;
    }
    if ch == 2 {
        return samples.to_vec();
    }
    // A conservative downmix: the first two channels are L/R, the centre and
    // surrounds at −3 dB, LFE at −6 dB. Enough to audition a 5.1 stem.
    let frames = samples.len() / ch;
    let mut out = Vec::with_capacity(frames * 2);
    for f in 0..frames {
        let at = f * ch;
        let mut l = samples[at];
        let mut r = samples[at + 1];
        if ch >= 3 {
            l += samples[at + 2] * 0.707;
            r += samples[at + 2] * 0.707;
        }
        if ch >= 4 {
            l += samples[at + 3] * 0.5;
            r += samples[at + 3] * 0.5;
        }
        if ch >= 5 {
            l += samples[at + 4] * 0.707;
        }
        if ch >= 6 {
            r += samples[at + 5] * 0.707;
        }
        out.push(l.clamp(-2.0, 2.0));
        out.push(r.clamp(-2.0, 2.0));
    }
    out
}

fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == 0 || to == 0 || from == to {
        return input.to_vec();
    }
    let in_frames = input.len() / 2;
    let out_frames = ((in_frames as f64) * to as f64 / from as f64).round().max(1.0) as usize;
    if in_frames == 0 {
        return vec![0.0; out_frames * 2];
    }
    let mut out = Vec::with_capacity(out_frames * 2);
    let ratio = from as f64 / to as f64;
    let at = |frame: isize, ch: usize| -> f32 {
        let f = frame.clamp(0, in_frames.saturating_sub(1) as isize) as usize;
        input[f * 2 + ch]
    };
    for i in 0..out_frames {
        let x = i as f64 * ratio;
        let i0 = x.floor() as isize;
        let t = (x - i0 as f64) as f32;
        for ch in 0..2 {
            let p0 = at(i0 - 1, ch);
            let p1 = at(i0, ch);
            let p2 = at(i0 + 1, ch);
            let p3 = at(i0 + 2, ch);
            // Catmull-Rom, the same four-point curve a DAW uses when it has
            // to change rate without dragging a library behind it.
            let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
            let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
            let c = -0.5 * p0 + 0.5 * p2;
            let v = ((a * t + b) * t + c) * t + p1;
            out.push(v.clamp(-2.0, 2.0));
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub start: f64,
    /// Default: the session end.
    pub end: Option<f64>,
    pub click: bool,
    /// Render one track by itself (stems); `None` follows mute/solo.
    pub solo: Option<usize>,
    /// Scale the peak to −1 dBFS.
    pub normalize: bool,
    /// Keep samples inside ±1. Playback wants this; the float mix does not.
    pub limit: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { start: 0.0, end: None, click: false, solo: None, normalize: false, limit: false }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MixReport {
    pub start: f64,
    pub end: f64,
    pub sample_rate: u32,
    pub frames: u64,
    pub peak: f32,
    pub rms: f32,
    pub track_peaks: Vec<f32>,
    pub clips_rendered: usize,
    pub errors: Vec<String>,
    pub plugin_errors: Vec<String>,
    pub plugins_processed: usize,
}

impl MixReport {
    pub fn peak_db(&self) -> f32 {
        super::peaks::db(self.peak)
    }
    pub fn rms_db(&self) -> f32 {
        super::peaks::db(self.rms)
    }
}

/// Mix the session between two times. `progress` is called with 0..1.
pub fn render(base: &Path, session: &Session, opts: &RenderOptions, progress: &mut dyn FnMut(f32)) -> Result<(Vec<f32>, MixReport), String> {
    let rate = session.sample_rate.max(8000);
    let end = opts.end.unwrap_or_else(|| session.end_time());
    let start = opts.start.clamp(0.0, end.max(0.0));
    if end <= start {
        return Err("a seleção não tem duração".into());
    }
    let frames = ((end - start) * rate as f64).round().max(1.0) as usize;
    let mut out = vec![0.0f32; frames * 2];
    let mut report = MixReport { start, end, sample_rate: rate, frames: frames as u64, track_peaks: vec![0.0; session.tracks.len()], ..Default::default() };
    let n_tracks = session.tracks.len().max(1);
    for (ti, track) in session.tracks.iter().enumerate() {
        // One source cache per track: split clips share the decode, while a
        // thirteen-stem session never holds more than one stem in memory.
        let mut cache: HashMap<String, Arc<Vec<f32>>> = HashMap::new();
        let audible = match opts.solo {
            Some(solo) => ti == solo && !track.mute,
            None => track_audible(&session.tracks, track),
        };
        if !audible {
            progress((ti + 1) as f32 / n_tracks as f32);
            continue;
        }
        // The track bus is rendered first so the insert chain sees the
        // complete clip mix of this track, then the fader/pan is applied.
        let mut track_bus = vec![0.0f32; frames * 2];
        for clip in &track.clips {
            if clip.mute || clip.length <= 0.0 {
                continue;
            }
            let a = clip.start.max(start);
            let b = clip.end().min(end);
            if b <= a {
                continue;
            }
            let path = session.resolve(base, &clip.source);
            let key = path.to_string_lossy().into_owned();
            let stereo = if let Some(s) = cache.get(&key) {
                s.clone()
            } else {
                match decode(&path) {
                    Ok(d) => {
                        let s = Arc::new(d.stereo_at(rate));
                        cache.insert(key.clone(), s.clone());
                        s
                    }
                    Err(e) => {
                        report.errors.push(e);
                        continue;
                    }
                }
            };
            let src_frames = stereo.len() / 2;
            let out_from = (((a - start) * rate as f64).ceil().max(0.0) as usize).min(frames);
            let out_to = (((b - start) * rate as f64).ceil().max(0.0) as usize).min(frames);
            let clip_gain = db_to_lin(clip.gain_db);
            for i in out_from..out_to {
                let t = start + i as f64 / rate as f64;
                let local = t - clip.start;
                if local < 0.0 || local >= clip.length {
                    continue;
                }
                let src_sec = clip.offset + local;
                let sf = src_sec * rate as f64;
                let i0 = sf.floor() as isize;
                let frac = (sf - i0 as f64) as f32;
                let s0 = source_at(&stereo, src_frames, i0, 0);
                let s1 = source_at(&stereo, src_frames, i0 + 1, 0);
                let l = s0 + (s1 - s0) * frac;
                let s0 = source_at(&stereo, src_frames, i0, 1);
                let s1 = source_at(&stereo, src_frames, i0 + 1, 1);
                let r = s0 + (s1 - s0) * frac;
                let env = clip.fade_gain(local) * clip_gain;
                track_bus[i * 2] += l * env;
                track_bus[i * 2 + 1] += r * env;
            }
            report.clips_rendered += 1;
        }
        if let Some(instrument) = &track.instrument {
            let mut inst_bus = vec![0.0f32; frames * 2];
            let inst = plugin::process_instrument(&mut inst_bus, rate, session.bpm, (session.time_sig_num, session.time_sig_den), instrument, &track.midi);
            report.plugins_processed += inst.processed.len();
            report.plugin_errors.extend(inst.errors);
            for i in 0..track_bus.len() {
                track_bus[i] += inst_bus[i];
            }
        }
        if !track.plugins.is_empty() {
            let chain = plugin::process_chain(&mut track_bus, rate, session.bpm, (session.time_sig_num, session.time_sig_den), &track.plugins);
            report.plugins_processed += chain.processed.len();
            report.plugin_errors.extend(chain.errors);
        }
        let track_gain = db_to_lin(track.db);
        let (pl, pr) = pan_gains(track.pan);
        let mut track_peak = 0.0f32;
        for i in (0..track_bus.len()).step_by(2) {
            let vl = track_bus[i] * track_gain * pl;
            let vr = track_bus[i + 1] * track_gain * pr;
            out[i] += vl;
            out[i + 1] += vr;
            track_peak = track_peak.max(vl.abs()).max(vr.abs());
        }
        report.track_peaks[ti] = track_peak;
        progress((ti + 1) as f32 / n_tracks as f32);
    }
    if opts.click {
        add_click(&mut out, session, start, frames, rate);
    }
    let master = db_to_lin(session.master_db);
    let mut peak = 0.0f32;
    let mut sum2 = 0.0f64;
    for v in &mut out {
        *v *= master;
        let a = v.abs();
        if a > peak {
            peak = a;
        }
        sum2 += (*v as f64) * (*v as f64);
    }
    if opts.normalize && peak > 1.0e-6 {
        let target = 10f32.powf(-1.0 / 20.0);
        let g = target / peak;
        for v in &mut out {
            *v *= g;
        }
        peak = target;
        sum2 *= (g as f64) * (g as f64);
    }
    if opts.limit {
        for v in &mut out {
            *v = v.clamp(-1.0, 1.0);
        }
    }
    report.peak = peak.min(8.0);
    report.rms = if !out.is_empty() { (sum2 / out.len() as f64).sqrt() as f32 } else { 0.0 };
    progress(1.0);
    Ok((out, report))
}

fn source_at(stereo: &[f32], frames: usize, i: isize, ch: usize) -> f32 {
    if frames == 0 || i < 0 || i >= frames as isize {
        return 0.0;
    }
    let i = i as usize;
    stereo.get(i * 2 + ch).copied().unwrap_or(0.0)
}

fn pan_gains(pan: f64) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0) as f32;
    // Balance, not a mono pan law: at centre both channels are unity, so
    // importing stereo stems does not change their level.
    if p < 0.0 {
        (1.0, 1.0 + p)
    } else {
        (1.0 - p, 1.0)
    }
}

fn add_click(out: &mut [f32], session: &Session, start: f64, frames: usize, rate: u32) {
    let spb = session.sec_per_beat().max(0.01);
    let beats = session.beats_per_bar().max(1.0);
    let first = (start / spb).floor() as i64 - 1;
    let last = ((start + frames as f64 / rate as f64) / spb).ceil() as i64 + 1;
    for b in first..=last {
        let t = b as f64 * spb;
        if t < start {
            continue;
        }
        let at = ((t - start) * rate as f64).round() as isize;
        if at < 0 || at as usize >= frames {
            continue;
        }
        let accent = (b.rem_euclid(beats as i64)) == 0;
        let freq = if accent { 1760.0 } else { 1100.0 };
        let amp = if accent { 0.42 } else { 0.28 };
        let n = (0.04 * rate as f64) as usize;
        for i in 0..n {
            let x = i as f64 / rate as f64;
            let env = (-x * 95.0).exp() as f32;
            let v = (x * freq * std::f64::consts::TAU).sin() as f32 * env * amp;
            let k = at as usize + i;
            if k * 2 + 1 < out.len() {
                out[k * 2] += v;
                out[k * 2 + 1] += v;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Pcm16,
    Pcm24,
    Float32,
}

impl Depth {
    pub fn label(self) -> &'static str {
        match self {
            Depth::Pcm16 => "WAV 16-bit",
            Depth::Pcm24 => "WAV 24-bit",
            Depth::Float32 => "WAV float 32",
        }
    }
}

/// Write interleaved stereo f32 to a WAV at the chosen depth.
pub fn write_wav(path: &Path, samples: &[f32], rate: u32, depth: Depth) -> Result<(), String> {
    let channels = 2u16;
    let bits = match depth {
        Depth::Pcm16 => 16u16,
        Depth::Pcm24 => 24,
        Depth::Float32 => 32,
    };
    let block = channels * bits.div_ceil(8);
    let data_len = (samples.len() as u64) * (bits.div_ceil(8) as u64);
    if data_len + 44 > u32::MAX as u64 - 8 {
        return Err("o arquivo passa de 4 GB; exporte em partes".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(f);
    let mut head = Vec::with_capacity(44);
    head.extend_from_slice(b"RIFF");
    head.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    head.extend_from_slice(b"WAVE");
    head.extend_from_slice(b"fmt ");
    head.extend_from_slice(&16u32.to_le_bytes());
    head.extend_from_slice(&(if depth == Depth::Float32 { 3u16 } else { 1u16 }).to_le_bytes());
    head.extend_from_slice(&channels.to_le_bytes());
    head.extend_from_slice(&rate.to_le_bytes());
    head.extend_from_slice(&(rate * block as u32).to_le_bytes());
    head.extend_from_slice(&block.to_le_bytes());
    head.extend_from_slice(&bits.to_le_bytes());
    head.extend_from_slice(b"data");
    head.extend_from_slice(&(data_len as u32).to_le_bytes());
    w.write_all(&head).map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(1 << 20);
    match depth {
        Depth::Float32 => {
            for s in samples {
                bytes.extend_from_slice(&s.clamp(-8.0, 8.0).to_le_bytes());
            }
        }
        Depth::Pcm24 => {
            for s in samples {
                let v = (s.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                bytes.extend_from_slice(&[(v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8]);
            }
        }
        Depth::Pcm16 => {
            for s in samples {
                let v = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    w.write_all(&bytes).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn safe_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '(' | ')' | '[' | ']') { c } else if c.is_alphanumeric() { c } else { '-' })
        .collect();
    out = out.trim().trim_matches('-').to_string();
    if out.is_empty() {
        out = "faixa".into();
    }
    out.chars().take(80).collect()
}

/// Render each track to its own file. Stems keep the session level and pan.
pub fn export_stems(base: &Path, session: &Session, dir: &Path, depth: Depth, progress: &mut dyn FnMut(f32)) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let n = session.tracks.len().max(1);
    let mut out = Vec::new();
    for (i, track) in session.tracks.iter().enumerate() {
        let opts = RenderOptions { start: 0.0, end: Some(session.end_time()), solo: Some(i), click: false, normalize: false, limit: false };
        let (mix, _) = render(base, session, &opts, &mut |_| {})?;
        let name = format!("{:02} {}.wav", i + 1, safe_name(&track.name));
        let p = dir.join(name);
        write_wav(&p, &mix, session.sample_rate, depth)?;
        out.push(p);
        progress((i + 1) as f32 / n as f32);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daw::session::{Clip, Track};

    fn wav16(seconds: f32, impulse_frame: Option<usize>) -> Vec<u8> {
        let rate = 48000u32;
        let frames = (rate as f32 * seconds) as usize;
        let mut samples = vec![0i16; frames];
        if let Some(f) = impulse_frame {
            if f < frames {
                samples[f] = 20000;
            }
        }
        let data_len = (samples.len() * 2) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn o_clip_cai_no_frame_certo() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.wav"), wav16(0.5, Some(0))).unwrap();
        let mut s = Session::new("teste", 120.0);
        s.sample_rate = 48000;
        let mut t = Track { name: "a".into(), ..Default::default() };
        t.clips.push(Clip::new("x", "x.wav", 1.0, 0.1));
        s.tracks.push(t);
        s.normalize();
        let opts = RenderOptions { start: 0.0, end: Some(1.2), ..Default::default() };
        let (mix, rep) = render(d.path(), &s, &opts, &mut |_| {}).unwrap();
        assert_eq!(mix.len(), (1.2f64 * 48000.0).round() as usize * 2);
        let at = 48000usize;
        let v = mix[at * 2].abs();
        assert!(v > 0.5, "{v}");
        // and nothing at 0.5 s
        let before = mix[24000 * 2].abs();
        assert!(before < 1e-6, "{before}");
        assert!(rep.clips_rendered == 1);
    }

    #[test]
    fn wav_24_volta_do_leitor() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("mix.wav");
        let s = vec![0.0f32, 0.5, -0.5, 0.25];
        write_wav(&p, &s, 48000, Depth::Pcm24).unwrap();
        let info = wav::read_info(&p).unwrap();
        assert_eq!(info.bits, 24);
        assert_eq!(info.channels, 2);
        assert_eq!(info.frames, 2);
        let back = wav::read_pcm(&p, &info).unwrap();
        assert!((back[1] - 0.5).abs() < 1e-5);
        assert!((back[2] + 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_reexamostragem_preserva_o_comprimento() {
        let input = vec![0.0f32; 44100 * 2];
        let out = resample(&input, 44100, 48000);
        assert_eq!(out.len(), 48000 * 2);
    }
}
