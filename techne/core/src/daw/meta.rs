//! What a media file is, for files the direct WAV/AIFF reader does not
//! understand. `ffprobe` supplies the stream facts for MP3, FLAC, OGG, M4A,
//! AAC and Opus; WAV and AIFF are read by [`crate::daw::wav`] so their frame
//! count and bit depth are exact rather than rounded from a duration.

use crate::daw::wav;
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub container: String,
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub float: bool,
    pub frames: u64,
    pub duration: f64,
    pub title: String,
    pub artist: String,
    pub markers: Vec<(f64, String)>,
    pub detail: String,
}

impl MediaInfo {
    pub fn format_label(&self) -> String {
        let bits = if self.bits > 0 {
            format!("{} {}", if self.float { "float" } else { "bits" }, self.bits)
        } else {
            self.codec.clone()
        };
        format!(
            "{} · {} · {} · {} {}",
            self.container,
            bits,
            wav::fmt_rate(self.sample_rate),
            self.channels,
            if self.channels == 1 { "canal" } else { "canais" }
        )
    }

    pub fn frame_text(&self) -> String {
        if self.frames == 0 {
            "—".into()
        } else {
            group_thousands(self.frames)
        }
    }
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Read the facts of an audio file. Never decodes the whole file.
pub fn probe(path: &Path) -> Option<MediaInfo> {
    if let Ok(info) = wav::read_info(path) {
        return Some(MediaInfo {
            container: info.container.clone(),
            codec: info.codec.clone(),
            sample_rate: info.sample_rate,
            channels: info.channels,
            bits: info.bits,
            float: info.float,
            frames: info.frames,
            duration: info.duration(),
            title: info.title.clone(),
            artist: info.artist.clone(),
            markers: info.markers.iter().map(|m| (m.frame as f64 / info.sample_rate.max(1) as f64, m.name.clone())).collect(),
            detail: info.format_label(),
        });
    }
    ffprobe(path)
}

fn ffprobe(path: &Path) -> Option<MediaInfo> {
    let ff = crate::audio::ffmpeg().ok()?;
    let probe = ff.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    let out = crate::util::command(probe)
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-select_streams", "a:0"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let s = v["streams"].get(0)?;
    let rate = str_u32(s["sample_rate"].as_str()).or_else(|| s["sample_rate"].as_u64().map(|x| x as u32)).unwrap_or(0);
    let channels = s["channels"].as_u64().unwrap_or(0) as u16;
    let sample_fmt = s["sample_fmt"].as_str().unwrap_or("");
    let bits = s["bits_per_raw_sample"].as_str().and_then(|x| x.parse::<u16>().ok()).filter(|b| *b > 0)
        .or_else(|| s["bits_per_raw_sample"].as_u64().map(|x| x as u16))
        .or_else(|| s["bits_per_sample"].as_u64().map(|x| x as u16))
        .unwrap_or_else(|| match sample_fmt {
            "u8" | "u8p" => 8,
            "s16" | "s16p" => 16,
            "s32" | "s32p" | "flt" | "fltp" => 32,
            "dbl" | "dblp" => 64,
            _ => 0,
        });
    let float = sample_fmt.starts_with("flt") || sample_fmt.starts_with("dbl");
    let codec = s["codec_long_name"].as_str().or_else(|| s["codec_name"].as_str()).unwrap_or("áudio").to_string();
    let container = v["format"]["format_long_name"].as_str().or_else(|| v["format"]["format_name"].as_str()).unwrap_or("").to_string();
    let duration = s["duration"].as_str().and_then(|x| x.parse::<f64>().ok())
        .or_else(|| v["format"]["duration"].as_str().and_then(|x| x.parse::<f64>().ok()))
        .unwrap_or(0.0);
    let frames = (duration * rate as f64).round() as u64;
    let tags = &v["format"]["tags"];
    Some(MediaInfo {
        container: container.to_uppercase(),
        codec,
        sample_rate: rate,
        channels,
        bits,
        float,
        frames,
        duration,
        title: tags["title"].as_str().unwrap_or("").to_string(),
        artist: tags["artist"].as_str().unwrap_or("").to_string(),
        markers: Vec::new(),
        detail: format!(
            "{} · {} · {} {}",
            s["codec_name"].as_str().unwrap_or("áudio"),
            sample_fmt,
            if channels == 1 { "mono" } else { "estéreo" },
            if rate > 0 { format!("{} Hz", rate) } else { String::new() }
        ),
    })
}

fn str_u32(v: Option<&str>) -> Option<u32> {
    v.and_then(|x| x.trim().parse().ok())
}

/// The duration of any audio, without a full probe if ffprobe is missing.
pub fn duration(path: &Path) -> f64 {
    probe(path).map(|m| m.duration).or_else(|| crate::audio::duration(path)).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milhares_com_espacos() {
        assert_eq!(group_thousands(1234567), "1 234 567");
        assert_eq!(group_thousands(42), "42");
    }
}
