//! The waveform cache: min/max envelopes at several resolutions.
//!
//! Reaper keeps a `.reapeaks` beside every file for the same reason FL Studio
//! caches its waveform: decoding a 40 MB stem again for every repaint is what
//! makes a DAW feel heavy. Techne stores the envelopes under
//! `.obsidian/techne/waveforms/`, keyed by the absolute path, and validates
//! them against the file's length and modification time.
//!
//! Level 0 keeps 32 frames per bucket — about 0.67 ms at 48 kHz, fine enough
//! to trim a transient at full zoom. Each following level is four times
//! coarser, so drawing a two-hour file is still a few thousand reads.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 9] = b"TECHNEPK2";
const VERSION: u32 = 2;
pub const BASE_BUCKET: u32 = 32;

#[derive(Clone, Debug, Default)]
pub struct PeakLevel {
    pub bucket: u32,
    pub min: Vec<f32>,
    pub max: Vec<f32>,
}

impl PeakLevel {
    pub fn len(&self) -> usize {
        self.min.len().min(self.max.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn at(&self, i: usize) -> (f32, f32) {
        if self.len() == 0 {
            (0.0, 0.0)
        } else {
            (self.min[i.min(self.len() - 1)], self.max[i.min(self.len() - 1)])
        }
    }
}

/// The envelope of a whole file, plus its measured peak and RMS.
#[derive(Clone, Debug, Default)]
pub struct Peaks {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub levels: Vec<PeakLevel>,
    pub peak: f32,
    pub rms: f32,
    pub source_len: u64,
    pub source_mtime: i64,
}

impl Peaks {
    /// Build the levels from interleaved f32 samples at their native rate.
    pub fn build(samples: &[f32], channels: u16, sample_rate: u32) -> Peaks {
        let ch = channels.max(1) as usize;
        let frames = samples.len() / ch;
        let mut peak = 0.0f32;
        let mut sum2 = 0.0f64;
        for (i, v) in samples.iter().enumerate() {
            let a = v.abs();
            if a > peak {
                peak = a;
            }
            if i < frames * ch {
                sum2 += (*v as f64) * (*v as f64);
            }
        }
        let rms = if frames > 0 { (sum2 / (frames * ch) as f64).sqrt() as f32 } else { 0.0 };
        let mut levels = Vec::new();
        let base = BASE_BUCKET;
        let count = frames.div_ceil(base as usize).max(1);
        let mut min = Vec::with_capacity(count);
        let mut max = Vec::with_capacity(count);
        for b in 0..count {
            let a = b * base as usize;
            let z = ((b + 1) * base as usize).min(frames);
            let mut lo = 0.0f32;
            let mut hi = 0.0f32;
            let mut first = true;
            for f in a..z {
                for c in 0..ch {
                    let v = samples[f * ch + c];
                    if first {
                        lo = v;
                        hi = v;
                        first = false;
                    } else {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
            min.push(lo);
            max.push(hi);
        }
        levels.push(PeakLevel { bucket: base, min, max });
        loop {
            let prev = levels.last().unwrap();
            if prev.len() <= 1 || levels.len() >= 16 {
                break;
            }
            let mut min = Vec::with_capacity(prev.len().div_ceil(4));
            let mut max = Vec::with_capacity(prev.len().div_ceil(4));
            for b in 0..prev.len().div_ceil(4) {
                let a = b * 4;
                let z = (a + 4).min(prev.len());
                let mut lo = prev.min[a];
                let mut hi = prev.max[a];
                for i in a..z {
                    lo = lo.min(prev.min[i]);
                    hi = hi.max(prev.max[i]);
                }
                min.push(lo);
                max.push(hi);
            }
            levels.push(PeakLevel { bucket: prev.bucket.saturating_mul(4), min, max });
        }
        Peaks { sample_rate, channels, frames: frames as u64, levels, peak: peak.min(8.0), rms, source_len: 0, source_mtime: 0 }
    }

    /// The min/max between two times (seconds, source time). Picks the
    /// coarsest level that still gives at least two buckets for the range,
    /// so a screen column costs one or two reads.
    pub fn envelope(&self, t0: f64, t1: f64) -> (f32, f32) {
        if self.levels.is_empty() || self.sample_rate == 0 || t1 <= t0 {
            return (0.0, 0.0);
        }
        let a = (t0 * self.sample_rate as f64).floor().max(0.0) as u64;
        let b = (t1 * self.sample_rate as f64).ceil().max(0.0) as u64;
        let (a, b) = (a.min(self.frames), b.min(self.frames));
        if b <= a {
            return (0.0, 0.0);
        }
        let span = b - a;
        let mut chosen = 0usize;
        for (i, level) in self.levels.iter().enumerate() {
            if level.bucket as u64 <= (span / 2).max(1) {
                chosen = i;
            }
        }
        let level = &self.levels[chosen];
        if level.is_empty() {
            return (0.0, 0.0);
        }
        let bucket = level.bucket.max(1) as u64;
        let i0 = (a / bucket) as usize;
        let i1 = ((b.saturating_sub(1)) / bucket) as usize;
        let mut lo = 0.0f32;
        let mut hi = 0.0f32;
        let mut first = true;
        for i in i0..=i1.min(level.len().saturating_sub(1)) {
            let (l, h) = level.at(i);
            if first {
                lo = l;
                hi = h;
                first = false;
            } else {
                lo = lo.min(l);
                hi = hi.max(h);
            }
        }
        (lo, hi)
    }

    /// The envelope at a single bucket of the finest level (for meters and
    /// previews).
    pub fn at_time(&self, t: f64) -> (f32, f32) {
        if self.levels.is_empty() {
            return (0.0, 0.0);
        }
        let level = &self.levels[0];
        let frame = (t * self.sample_rate as f64).max(0.0) as u64;
        level.at((frame / level.bucket.max(1) as u64) as usize)
    }

    pub fn duration(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames as f64 / self.sample_rate as f64
        }
    }

    pub fn peak_db(&self) -> f32 {
        db(self.peak)
    }
    pub fn rms_db(&self) -> f32 {
        db(self.rms)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(128 + self.levels.iter().map(|l| l.len() * 8 + 16).sum::<usize>());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&self.sample_rate.to_le_bytes());
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&(self.levels.first().map(|l| l.bucket).unwrap_or(BASE_BUCKET)).to_le_bytes());
        out.extend_from_slice(&(self.levels.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.peak.to_le_bytes());
        out.extend_from_slice(&self.rms.to_le_bytes());
        out.extend_from_slice(&self.frames.to_le_bytes());
        out.extend_from_slice(&self.source_len.to_le_bytes());
        out.extend_from_slice(&self.source_mtime.to_le_bytes());
        for level in &self.levels {
            out.extend_from_slice(&level.bucket.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(level.len() as u64).to_le_bytes());
            for i in 0..level.len() {
                out.extend_from_slice(&level.min[i].to_le_bytes());
                out.extend_from_slice(&level.max[i].to_le_bytes());
            }
        }
        out
    }

    pub fn from_bytes(b: &[u8]) -> Option<Peaks> {
        if b.len() < MAGIC.len() + 4 || &b[..MAGIC.len()] != MAGIC {
            return None;
        }
        let mut i = MAGIC.len();
        let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u64_at = |b: &[u8], i: usize| u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
        let i64_at = |b: &[u8], i: usize| i64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
        if b.len() < i + 4 {
            return None;
        }
        if u32_at(b, i) != VERSION {
            return None;
        }
        i += 4;
        if b.len() < i + 58 {
            return None;
        }
        let sample_rate = u32_at(b, i);
        i += 4;
        let channels = u16_at(b, i);
        i += 2;
        i += 4; // base bucket (stored for humans)
        let nlevels = u32_at(b, i) as usize;
        i += 4;
        let peak = f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        i += 4;
        let rms = f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        i += 4;
        let frames = u64_at(b, i);
        i += 8;
        let source_len = u64_at(b, i);
        i += 8;
        let source_mtime = i64_at(b, i);
        i += 8;
        if nlevels == 0 || nlevels > 32 {
            return None;
        }
        let mut levels = Vec::with_capacity(nlevels);
        for _ in 0..nlevels {
            if b.len() < i + 16 {
                return None;
            }
            let bucket = u32_at(b, i);
            i += 4;
            i += 4;
            let count = u64_at(b, i) as usize;
            i += 8;
            if count > (b.len().saturating_sub(i)) / 8 {
                return None;
            }
            let mut min = Vec::with_capacity(count);
            let mut max = Vec::with_capacity(count);
            for _ in 0..count {
                min.push(f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]));
                i += 4;
                max.push(f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]));
                i += 4;
            }
            levels.push(PeakLevel { bucket, min, max });
        }
        Some(Peaks { sample_rate, channels, frames, levels, peak, rms, source_len, source_mtime })
    }
}

pub fn db(v: f32) -> f32 {
    if v <= 1.0e-8 {
        -160.0
    } else {
        20.0 * v.log10()
    }
}

/// A stable file name for a source's cache. The length and mtime are
/// validated inside the file; the name depends only on the path, so a
/// re-render after an edit overwrites the same cache.
pub fn cache_name(source: &Path) -> String {
    let canon = std::fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let mut h = Sha256::new();
    h.update(canon.to_string_lossy().as_bytes());
    let d = h.finalize();
    let mut out = String::with_capacity(32);
    for b in &d[..16] {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn cache_path(dir: &Path, source: &Path) -> PathBuf {
    dir.join(format!("{}.tpk", cache_name(source)))
}

pub fn stamp(source: &Path) -> (u64, i64) {
    let Ok(m) = std::fs::metadata(source) else { return (0, 0) };
    let len = m.len();
    let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
    (len, mt)
}

/// Load a cache that matches the source's current length and mtime.
pub fn load_cache(dir: &Path, source: &Path) -> Option<Peaks> {
    let (len, mtime) = stamp(source);
    if len == 0 {
        return None;
    }
    let bytes = std::fs::read(cache_path(dir, source)).ok()?;
    let p = Peaks::from_bytes(&bytes)?;
    (p.source_len == len && p.source_mtime == mtime).then_some(p)
}

/// Store a cache; failures are ignored (the cache is only an optimisation).
pub fn store_cache(dir: &Path, source: &Path, peaks: &Peaks) {
    let (len, mtime) = stamp(source);
    let mut p = peaks.clone();
    p.source_len = len;
    p.source_mtime = mtime;
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let _ = std::fs::write(cache_path(dir, source), p.to_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_envelope_mostra_o_pico_e_a_media() {
        // 64 frames, one channel: silence, +0.8, -0.4, then zeros.
        let mut s = vec![0.0f32; 64];
        s[32] = 0.8;
        s[33] = -0.4;
        let p = Peaks::build(&s, 1, 48000);
        assert!((p.peak - 0.8).abs() < 1e-6);
        let (lo, hi) = p.envelope(0.0, 64.0 / 48000.0);
        assert!(lo <= -0.39 && hi >= 0.79, "{lo} {hi}");
        assert!(p.levels.len() >= 2);
        assert_eq!(p.source_len, 0);
    }

    #[test]
    fn o_cache_volta_igual_e_respeita_a_assinatura() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.wav");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        std::fs::write(&src, bytes).unwrap();
        let samples = vec![0.1f32, -0.2, 0.3, -0.4];
        let p = Peaks::build(&samples, 1, 48000);
        store_cache(d.path(), &src, &p);
        let back = load_cache(d.path(), &src).expect("cache");
        assert_eq!(back.frames, p.frames);
        assert_eq!(back.levels.len(), p.levels.len());
        assert!((back.peak - p.peak).abs() < 1e-6);
        // Changing the source invalidates the stamp (the length differs).
        std::fs::write(&src, b"changed").unwrap();
        assert!(load_cache(d.path(), &src).is_none());
    }
}
