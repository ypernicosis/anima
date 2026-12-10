//! WAV, RF64 and AIFF, read without guessing.
//!
//! The two mistakes a waveform viewer usually makes are trusting the
//! `data` size and assuming 16-bit PCM. A DAW cannot: a stem may be
//! 32-bit float in a `WAVE_FORMAT_EXTENSIBLE` header, an RF64 file has a
//! 64-bit size, and a recorder may leave `data` at zero until it closes.
//! This module reads the container itself (no ffmpeg in the path), keeps
//! the exact frame count, the BWF time reference, cue markers and the
//! source's native sample format so the engine can mix at full precision.
//!
//! It is deliberately a *reader*: techne never rewrites the source file
//! when you trim or fade a clip (the edit lives in the session, like a
//! Reaper media item).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// One cue point, in frames from the start of the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioMarker {
    pub frame: u64,
    pub name: String,
}

/// What the header says. Fields that do not apply stay at zero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioInfo {
    /// `WAV`, `RF64`, `RIFX`, `AIFF` or `AIFC`.
    pub container: String,
    /// `PCM`, `IEEE float`, `A-law`, `µ-law`, `ADPCM`, `MP3`…
    pub codec: String,
    pub format_tag: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
    /// Valid bits inside a 24-in-32 or 20-in-24 container.
    pub valid_bits: u16,
    pub float: bool,
    pub big_endian: bool,
    pub frames: u64,
    pub data_offset: u64,
    pub data_len: u64,
    pub data_chunks: Vec<(u64, u64)>,
    pub byte_len: u64,
    pub block_align: u16,
    pub channel_mask: u32,
    pub markers: Vec<AudioMarker>,
    pub loop_points: Option<(u64, u64)>,
    pub time_reference: Option<u64>,
    pub title: String,
    pub artist: String,
    pub comment: String,
    /// The BWF originator string, when present.
    pub originator: String,
}

impl AudioInfo {
    pub fn duration(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames as f64 / self.sample_rate as f64
        }
    }

    pub fn is_direct(&self) -> bool {
        self.sample_rate > 0 && self.channels > 0 && (self.codec == "PCM" || self.codec == "IEEE float")
    }

    pub fn bytes_per_sample(&self) -> usize {
        (self.bits as usize).div_ceil(8).max(1)
    }

    pub fn bit_label(&self) -> String {
        let kind = match self.codec.as_str() {
            "IEEE float" => "float",
            "PCM" => "PCM",
            other => other,
        };
        if self.valid_bits > 0 && self.valid_bits < self.bits {
            format!("{kind} {} ({} válidos)", self.bits, self.valid_bits)
        } else {
            format!("{kind} {}", self.bits)
        }
    }

    pub fn format_label(&self) -> String {
        format!(
            "{} · {} · {} · {} {}",
            self.container,
            self.bit_label(),
            fmt_rate(self.sample_rate),
            self.channels,
            if self.channels == 1 { "canal" } else { "canais" }
        )
    }
}

pub fn fmt_rate(rate: u32) -> String {
    if rate == 0 {
        "—".into()
    } else if rate % 1000 == 0 {
        format!("{} kHz", rate / 1000)
    } else {
        format!("{:.1} kHz", rate as f64 / 1000.0)
    }
}

/// A human length, `3:12.4`.
pub fn fmt_time(seconds: f64) -> String {
    let s = seconds.max(0.0);
    let m = (s / 60.0).floor();
    let rest = s - m * 60.0;
    if m > 0.0 {
        format!("{m}:{rest:05.2}")
    } else {
        format!("{rest:.2}s")
    }
}

fn le16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn le32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn be16(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}
fn be32(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Read the header of `path`. Only the header and small metadata chunks
/// are read; the sample data is left on disk.
pub fn read_info(path: &Path) -> Result<AudioInfo, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut file = file;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    parse_reader(&mut file, len)
}

/// Parse a WAV/AIFF from memory (used by tests and by the import preview).
pub fn read_info_bytes(bytes: &[u8]) -> Result<AudioInfo, String> {
    let mut cur = std::io::Cursor::new(bytes);
    parse_reader(&mut cur, bytes.len() as u64)
}

fn parse_reader<R: Read + Seek>(r: &mut R, file_len: u64) -> Result<AudioInfo, String> {
    r.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut head = [0u8; 12];
    r.read_exact(&mut head).map_err(|_| "arquivo curto demais para ser áudio".to_string())?;
    let mut info = AudioInfo { byte_len: file_len, ..Default::default() };
    if &head[0..4] == b"RIFF" || &head[0..4] == b"RF64" || &head[0..4] == b"RIFX" {
        if &head[8..12] != b"WAVE" {
            return Err("RIFF sem WAVE".into());
        }
        info.container = match &head[0..4] {
            b"RF64" => "RF64",
            b"RIFX" => "RIFX",
            _ => "WAV",
        }
        .into();
        info.big_endian = &head[0..4] == b"RIFX";
        parse_wave(r, file_len, &mut info)?;
    } else if &head[0..4] == b"FORM" && (&head[8..12] == b"AIFF" || &head[8..12] == b"AIFC") {
        info.container = if &head[8..12] == b"AIFF" { "AIFF" } else { "AIFC" }.into();
        info.big_endian = true;
        parse_aiff(r, file_len, &mut info)?;
    } else {
        return Err("não é WAV, RF64 nem AIFF".into());
    }
    if info.channels == 0 || info.sample_rate == 0 {
        return Err("cabeçalho sem canais ou taxa de amostragem".into());
    }
    if info.frames == 0 && info.block_align > 0 {
        info.frames = info.data_len / info.block_align as u64;
    }
    if info.data_offset == 0 && !info.data_chunks.is_empty() {
        info.data_offset = info.data_chunks[0].0;
    }
    Ok(info)
}

fn parse_wave<R: Read + Seek>(r: &mut R, file_len: u64, info: &mut AudioInfo) -> Result<(), String> {
    let be = info.big_endian;
    let mut fmt: Option<Vec<u8>> = None;
    let mut data_size: u64 = 0;
    let mut ds64_data: Option<u64> = None;
    let mut fact_samples: u64 = 0;
    let mut cues: Vec<(u32, u64)> = Vec::new();
    let mut labels: HashMap<u32, String> = HashMap::new();
    let mut pos = 12u64;
    while pos + 8 <= file_len {
        r.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        let mut h = [0u8; 8];
        if r.read_exact(&mut h).is_err() {
            break;
        }
        let id = [h[0], h[1], h[2], h[3]];
        let size32 = if be { be32(&h, 4) } else { le32(&h, 4) };
        let body = pos + 8;
        let available = file_len.saturating_sub(body);
        let mut size = size32 as u64;
        match &id {
            b"data" => {
                if size32 == 0xFFFF_FFFF {
                    if let Some(d) = ds64_data {
                        size = d;
                    }
                }
                if size == 0 || size > available {
                    size = available;
                }
                info.data_chunks.push((body, size));
                data_size = data_size.saturating_add(size);
                // The RIFF size is often flaky; use the real file length so
                // a recorder that never closed the header still plays.
                if size32 == 0 || size32 == 0xFFFF_FFFF {
                    info.byte_len = info.byte_len.max(body + size);
                }
            }
            b"ds64" => {
                if size >= 28 && size <= 64 {
                    if let Some(b) = read_body(r, body, size as usize) {
                        if b.len() >= 16 {
                            ds64_data = Some(le32(&b, 8) as u64 | ((le32(&b, 12) as u64) << 32));
                        }
                    }
                }
            }
            b"fmt " => {
                if size >= 16 && size <= 4096 {
                    fmt = read_body(r, body, size as usize);
                }
            }
            b"fact" => {
                if size >= 4 {
                    if let Some(b) = read_body(r, body, size as usize) {
                        if b.len() >= 4 {
                            fact_samples = if be { be32(&b, 0) as u64 } else { le32(&b, 0) as u64 };
                        }
                    }
                }
            }
            b"cue " => {
                if let Some(b) = read_body(r, body, size.min(1 << 20) as usize) {
                    let n = if be { be32(&b, 0) } else { le32(&b, 0) } as usize;
                    for i in 0..n {
                        let at = 4 + i * 24;
                        if at + 24 > b.len() {
                            break;
                        }
                        let id = if be { be32(&b, at) } else { le32(&b, at) };
                        let sample = if be { be32(&b, at + 20) } else { le32(&b, at + 20) };
                        cues.push((id, sample as u64));
                    }
                }
            }
            b"LIST" => {
                if let Some(b) = read_body(r, body, size.min(64 << 20) as usize) {
                    parse_list(&b, be, &mut labels, info);
                }
            }
            b"bext" => {
                if let Some(b) = read_body(r, body, size.min(1 << 20) as usize) {
                    parse_bext(&b, info);
                }
            }
            b"smpl" => {
                if let Some(b) = read_body(r, body, size.min(1 << 20) as usize) {
                    let n = if be { be32(&b, 28) } else { le32(&b, 28) } as usize;
                    if n > 0 && b.len() >= 36 + 36 {
                        let at = 36;
                        let start = if be { be32(&b, at + 8) } else { le32(&b, at + 8) } as u64;
                        let end = if be { be32(&b, at + 12) } else { le32(&b, at + 12) } as u64;
                        info.loop_points = Some((start, end));
                    }
                }
            }
            b"iXML" => {
                if let Some(b) = read_body(r, body, size.min(1 << 20) as usize) {
                    let text = String::from_utf8_lossy(&b);
                    if info.originator.is_empty() {
                        info.originator = xml_tag(&text, "PROJECT").unwrap_or_default();
                    }
                }
            }
            _ => {}
        }
        let advance = 8u64.saturating_add(size).saturating_add(size & 1);
        if advance == 0 || pos.saturating_add(advance) <= pos {
            break;
        }
        pos = pos.saturating_add(advance);
    }
    let fmt = fmt.ok_or("WAV sem chunk fmt")?;
    if fmt.len() < 16 {
        return Err("fmt curto".into());
    }
    let tag = if be { be16(&fmt, 0) } else { le16(&fmt, 0) };
    info.format_tag = tag;
    info.channels = if be { be16(&fmt, 2) } else { le16(&fmt, 2) };
    info.sample_rate = if be { be32(&fmt, 4) } else { le32(&fmt, 4) };
    let byte_rate = if be { be32(&fmt, 8) } else { le32(&fmt, 8) };
    info.block_align = if be { be16(&fmt, 12) } else { le16(&fmt, 12) };
    info.bits = if be { be16(&fmt, 14) } else { le16(&fmt, 14) };
    info.valid_bits = info.bits;
    let mut effective_tag = tag;
    if tag == 0xFFFE && fmt.len() >= 40 {
        // WAVE_FORMAT_EXTENSIBLE: cbSize, validBits, channelMask, GUID.
        info.valid_bits = if be { be16(&fmt, 18) } else { le16(&fmt, 18) };
        if info.valid_bits == 0 || info.valid_bits > info.bits {
            info.valid_bits = info.bits;
        }
        info.channel_mask = if be { be32(&fmt, 20) } else { le32(&fmt, 20) };
        effective_tag = if be { be16(&fmt, 24) } else { le16(&fmt, 24) };
    }
    info.float = effective_tag == 3 || (effective_tag == 0xFFFE && tag == 3);
    info.codec = match effective_tag {
        1 => "PCM".into(),
        3 => "IEEE float".into(),
        6 => "A-law".into(),
        7 => "µ-law".into(),
        2 => "ADPCM".into(),
        0x55 => "MP3".into(),
        0x2000 | 0x2001 => "AC-3".into(),
        other => format!("WAV 0x{other:04X}"),
    };
    // Prefer the byte rate when block_align is missing or lying.
    if info.block_align == 0 && byte_rate > 0 && info.sample_rate > 0 {
        info.block_align = (byte_rate / info.sample_rate).max(1) as u16;
    }
    info.data_len = data_size;
    info.frames = if info.block_align > 0 { data_size / info.block_align as u64 } else { 0 };
    if info.frames == 0 && fact_samples > 0 {
        info.frames = fact_samples;
    }
    if info.frames == 0 && info.block_align == 0 {
        let frame_bytes = (info.channels as u64) * info.bytes_per_sample() as u64;
        if frame_bytes > 0 {
            info.frames = data_size / frame_bytes;
        }
    }
    for (id, frame) in cues {
        info.markers.push(AudioMarker { frame, name: labels.remove(&id).unwrap_or_default() });
    }
    if info.markers.is_empty() && !labels.is_empty() {
        for (_, name) in labels {
            info.markers.push(AudioMarker { frame: 0, name });
        }
    }
    if info.markers.iter().all(|m| m.name.is_empty()) {
        info.markers.clear();
    }
    Ok(())
}

fn read_body<R: Read + Seek>(r: &mut R, at: u64, len: usize) -> Option<Vec<u8>> {
    if len > 128 << 20 {
        return None;
    }
    let mut b = vec![0u8; len];
    r.seek(SeekFrom::Start(at)).ok()?;
    r.read_exact(&mut b).ok()?;
    Some(b)
}

fn parse_list(b: &[u8], be: bool, labels: &mut HashMap<u32, String>, info: &mut AudioInfo) {
    if b.len() < 4 {
        return;
    }
    let kind = &b[0..4];
    let mut i = 4usize;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let size = if be { be32(b, i + 4) } else { le32(b, i + 4) } as usize;
        let body = i + 8;
        if body + size > b.len() {
            break;
        }
        let data = &b[body..body + size];
        if kind == b"INFO" {
            let text = cstring(data);
            match id {
                b"INAM" => info.title = text,
                b"IART" => info.artist = text,
                b"ICMT" => info.comment = text,
                b"ISFT" => {
                    if info.originator.is_empty() {
                        info.originator = text;
                    }
                }
                _ => {}
            }
        } else if kind == b"adtl" {
            match id {
                b"labl" if data.len() >= 4 => {
                    let cue = if be { be32(data, 0) } else { le32(data, 0) };
                    labels.insert(cue, cstring(&data[4..]));
                }
                b"ltxt" if data.len() >= 4 => {
                    let cue = if be { be32(data, 0) } else { le32(data, 0) };
                    labels.entry(cue).or_insert_with(|| format!("marcador {cue}"));
                }
                _ => {}
            }
        }
        i = body + size + (size & 1);
    }
}

fn cstring(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}

fn parse_bext(b: &[u8], info: &mut AudioInfo) {
    if b.len() < 346 {
        return;
    }
    info.title = cstring(&b[0..256]);
    info.originator = cstring(&b[256..288]);
    let low = le32(b, 338) as u64;
    let high = le32(b, 342) as u64;
    info.time_reference = Some(low | (high << 32));
}

fn xml_tag(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let a = text.find(&open)? + open.len();
    let b = text[a..].find(&close)? + a;
    Some(text[a..b].trim().to_string())
}

fn parse_aiff<R: Read + Seek>(r: &mut R, file_len: u64, info: &mut AudioInfo) -> Result<(), String> {
    let mut comm: Option<Vec<u8>> = None;
    let mut compression = *b"NONE";
    let mut pos = 12u64;
    while pos + 8 <= file_len {
        r.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        let mut h = [0u8; 8];
        if r.read_exact(&mut h).is_err() {
            break;
        }
        let id = [h[0], h[1], h[2], h[3]];
        let size = be32(&h, 4) as u64;
        let body = pos + 8;
        match &id {
            b"COMM" => {
                comm = read_body(r, body, size.min(4096) as usize);
            }
            b"SSND" => {
                if size >= 8 {
                    if let Some(b) = read_body(r, body, 8) {
                        let offset = be32(&b, 0) as u64;
                        let data_at = body + 8 + offset;
                        let data_len = size.saturating_sub(8 + offset).min(file_len.saturating_sub(data_at));
                        info.data_chunks.push((data_at, data_len));
                        info.data_len = info.data_len.saturating_add(data_len);
                    }
                }
            }
            b"MARK" => {
                if let Some(b) = read_body(r, body, size.min(1 << 20) as usize) {
                    if b.len() >= 2 {
                        let n = be16(&b, 0) as usize;
                        let mut i = 2usize;
                        for _ in 0..n {
                            if i + 7 > b.len() {
                                break;
                            }
                            let _id = be16(&b, i);
                            let frame = be32(&b, i + 2) as u64;
                            let nlen = b[i + 6] as usize;
                            if i + 7 + nlen > b.len() {
                                break;
                            }
                            let name = String::from_utf8_lossy(&b[i + 7..i + 7 + nlen]).to_string();
                            info.markers.push(AudioMarker { frame, name });
                            i += 7 + nlen + (nlen & 1);
                        }
                    }
                }
            }
            _ => {}
        }
        let advance = 8u64.saturating_add(size).saturating_add(size & 1);
        if advance == 0 {
            break;
        }
        pos = pos.saturating_add(advance);
    }
    let comm = comm.ok_or("AIFF sem chunk COMM")?;
    if comm.len() < 18 {
        return Err("COMM curto".into());
    }
    info.channels = be16(&comm, 0);
    info.frames = be32(&comm, 2) as u64;
    info.bits = be16(&comm, 6);
    info.valid_bits = info.bits;
    info.sample_rate = ext80(&comm[8..18]).round() as u32;
    info.block_align = (info.channels as u32 * info.bits as u32).div_ceil(8) as u16;
    if info.container == "AIFC" && comm.len() >= 22 {
        compression = [comm[18], comm[19], comm[20], comm[21]];
    }
    info.format_tag = if &compression == b"sowt" { 1 } else { 1 };
    info.float = &compression == b"fl32" || &compression == b"FL32" || &compression == b"fl64" || &compression == b"FL64";
    info.big_endian = &compression != b"sowt";
    info.codec = if info.float {
        "IEEE float".into()
    } else if &compression == b"alaw" || &compression == b"ALAW" {
        "A-law".into()
    } else if &compression == b"ulaw" || &compression == b"ULAW" {
        "µ-law".into()
    } else {
        "PCM".into()
    };
    if info.data_len == 0 && !info.data_chunks.is_empty() {
        info.data_len = info.data_chunks.iter().map(|(_, n)| n).sum();
    }
    Ok(())
}

fn ext80(b: &[u8]) -> f64 {
    if b.len() < 10 {
        return 0.0;
    }
    let sign = if b[0] & 0x80 != 0 { -1.0 } else { 1.0 };
    let exp = (((b[0] & 0x7f) as i32) << 8) | b[1] as i32;
    let mant = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    if exp == 0 && mant == 0 {
        0.0
    } else {
        sign * (mant as f64) * 2f64.powi(exp - 16383 - 63)
    }
}

/// Read the samples as interleaved f32 (native channels, native rate).
/// Direct containers only; compressed WAV/AIFF goes through ffmpeg.
pub fn read_pcm(path: &Path, info: &AudioInfo) -> Result<Vec<f32>, String> {
    if !info.is_direct() {
        return Err(format!("código {} não tem leitura direta", info.codec));
    }
    let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut raw = Vec::with_capacity(info.data_len as usize);
    for (offset, len) in &info.data_chunks {
        file.seek(SeekFrom::Start(*offset)).map_err(|e| e.to_string())?;
        let mut part = vec![0u8; *len as usize];
        file.read_exact(&mut part).map_err(|e| e.to_string())?;
        raw.extend_from_slice(&part);
    }
    let channels = info.channels as usize;
    if channels == 0 {
        return Err("sem canais".into());
    }
    let bytes = info.bytes_per_sample();
    if bytes == 0 {
        return Err("sem bits por amostra".into());
    }
    let frames = raw.len() / (channels * bytes);
    let mut out = Vec::with_capacity(frames * channels);
    for f in 0..frames {
        for c in 0..channels {
            let at = (f * channels + c) * bytes;
            let v = match (info.bits, info.float, info.big_endian) {
                (8, false, _) => {
                    let v = raw[at];
                    if info.container.starts_with("AIFF") {
                        (v as i8) as f32 / 128.0
                    } else {
                        (v as f32 - 128.0) / 128.0
                    }
                }
                (16, false, false) => i16::from_le_bytes([raw[at], raw[at + 1]]) as f32 / 32768.0,
                (16, false, true) => i16::from_be_bytes([raw[at], raw[at + 1]]) as f32 / 32768.0,
                (24, false, false) => {
                    let v = (raw[at] as i32) | ((raw[at + 1] as i32) << 8) | ((raw[at + 2] as i32) << 16);
                    let v = (v << 8) >> 8;
                    v as f32 / 8_388_608.0
                }
                (24, false, true) => {
                    let v = ((raw[at] as i32) << 16) | ((raw[at + 1] as i32) << 8) | raw[at + 2] as i32;
                    let v = (v << 8) >> 8;
                    v as f32 / 8_388_608.0
                }
                (32, true, false) => f32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]),
                (32, true, true) => f32::from_be_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]),
                (32, false, false) => i32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]) as f32 / 2_147_483_648.0,
                (32, false, true) => i32::from_be_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]) as f32 / 2_147_483_648.0,
                (64, true, false) => f64::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3], raw[at + 4], raw[at + 5], raw[at + 6], raw[at + 7]]) as f32,
                (64, true, true) => f64::from_be_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3], raw[at + 4], raw[at + 5], raw[at + 6], raw[at + 7]]) as f32,
                _ => return Err(format!("{} bits não suportados", info.bits)),
            };
            out.push(v.clamp(-1.5, 1.5));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8], out: &mut Vec<u8>) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        if body.len() & 1 == 1 {
            out.push(0);
        }
    }

    fn wav_pcm(bits: u16, tag: u16, channels: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let block = channels * bits.div_ceil(8);
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&tag.to_le_bytes());
        fmt.extend_from_slice(&channels.to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&(rate * block as u32).to_le_bytes());
        fmt.extend_from_slice(&block.to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        chunk(b"fmt ", &fmt, &mut out);
        chunk(b"data", data, &mut out);
        let len = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&len.to_le_bytes());
        out
    }

    #[test]
    fn le_um_float32_de_48k_com_duracao_exata() {
        let frames = 480u32;
        let mut data = Vec::new();
        for i in 0..frames {
            let v = (i as f32 / frames as f32) * 0.5;
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        let b = wav_pcm(32, 3, 2, 48000, &data);
        let info = read_info_bytes(&b).unwrap();
        assert_eq!(info.container, "WAV");
        assert_eq!(info.codec, "IEEE float");
        assert_eq!(info.channels, 2);
        assert_eq!(info.sample_rate, 48000);
        assert_eq!(info.frames, 480);
        assert!((info.duration() - 0.01).abs() < 1e-9);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("tom.wav");
        std::fs::write(&p, &b).unwrap();
        let pcm = read_pcm(&p, &info).unwrap();
        assert_eq!(pcm.len(), 960);
        assert!((pcm[0] - 0.0).abs() < 1e-6);
        assert!((pcm[2] - 0.5 / 480.0).abs() < 1e-6);
    }

    #[test]
    fn le_24_bits_com_sinal_e_palavra_mp_estendida() {
        // Two mono 24-bit samples: -8388608 and +8388607.
        let data = [0x00, 0x00, 0x80, 0xFF, 0xFF, 0x7F];
        let b = wav_pcm(24, 1, 1, 48000, &data);
        let info = read_info_bytes(&b).unwrap();
        assert_eq!(info.bits, 24);
        assert_eq!(info.frames, 2);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("i24.wav");
        std::fs::write(&p, &b).unwrap();
        let pcm = read_pcm(&p, &info).unwrap();
        assert!((pcm[0] + 1.0).abs() < 1e-6, "{:?}", pcm);
        assert!((pcm[1] - 0.99999988).abs() < 1e-5);
    }

    #[test]
    fn marcadores_do_chunk_cue_e_do_list_adtl() {
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&1u16.to_le_bytes());
        fmt.extend_from_slice(&2u16.to_le_bytes());
        fmt.extend_from_slice(&48000u32.to_le_bytes());
        fmt.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        fmt.extend_from_slice(&4u16.to_le_bytes());
        fmt.extend_from_slice(&16u16.to_le_bytes());
        chunk(b"fmt ", &fmt, &mut out);
        let mut cue = Vec::new();
        cue.extend_from_slice(&1u32.to_le_bytes());
        cue.extend_from_slice(&7u32.to_le_bytes());
        cue.extend_from_slice(&0u32.to_le_bytes());
        cue.extend_from_slice(b"data");
        cue.extend_from_slice(&0u32.to_le_bytes());
        cue.extend_from_slice(&0u32.to_le_bytes());
        cue.extend_from_slice(&48000u32.to_le_bytes());
        chunk(b"cue ", &cue, &mut out);
        let mut adtl = Vec::new();
        adtl.extend_from_slice(b"adtl");
        let mut labl = Vec::new();
        labl.extend_from_slice(&7u32.to_le_bytes());
        labl.extend_from_slice(b"refrao\0");
        chunk(b"labl", &labl, &mut adtl);
        chunk(b"LIST", &adtl, &mut out);
        chunk(b"data", &[0u8; 8], &mut out);
        let len = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&len.to_le_bytes());
        let info = read_info_bytes(&out).unwrap();
        assert_eq!(info.frames, 2);
        assert_eq!(info.markers.len(), 1);
        assert_eq!(info.markers[0].frame, 48000);
        assert_eq!(info.markers[0].name, "refrao");
    }

    #[test]
    fn uma_taxa_extendida_de_80_bits() {
        // 48000 = 0x400E BB80000000000000 in 80-bit extended.
        let rate = ext80(&[0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0]);
        assert!((rate - 48000.0).abs() < 1e-6, "{rate}");
    }
}
