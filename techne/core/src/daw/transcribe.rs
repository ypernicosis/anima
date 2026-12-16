//! Audio → MIDI: monophonic pitch tracking (YIN), note segmentation,
//! quantization to a musical grid and conversion to `MidiNote`s.
//!
//! ## Scope and honesty
//!
//! This engine transcribes **one voice at a time** — a sung melody, a solo
//! instrument, a monophonic synth line, a bass line. It is **not** a
//! polyphonic transcriber: when two or more notes sound together, the period
//! detector sees the mixture and reports a single (often the stronger or an
//! inharmonic) pitch, so chords, dyads and dense mixes come out wrong. There
//! is no source separation here.
//!
//! ## Pipeline
//!
//! 1. `load_mono` decodes a session file with `render::decode`, mixes the
//!    channels to mono and resamples to 24 kHz; `transcribe_pcm` accepts any
//!    mono buffer at 8–384 kHz.
//! 2. An RMS envelope in 5 ms frames drives an adaptive energy gate: the
//!    absolute silence threshold (`silence_db`, −45 dBFS by default) raised
//!    above a measured noise floor when the noise sits well below the signal.
//!    Regions shorter than `min_note_secs` are dropped.
//! 3. Pitch: YIN — difference function from an FFT autocorrelation,
//!    cumulative mean normalisation, first dip under 0.15 (fallback: global
//!    minimum under 0.30) and parabolic interpolation — on 5 ms frames with
//!    a window of ~28 ms rounded up to a power of two (1024 samples at
//!    24 kHz = 42.7 ms, reaching down to ~47 Hz). Frames whose confidence
//!    (`1 − cmnd`) is below `min_confidence` are unvoiced; that is what
//!    rejects noise, breaths and percussive hits without a stable pitch.
//! 4. Segmentation: inside each energy region, voiced frames are grouped in
//!    pitch clusters (same pitch within ±0.7 semitone, gaps up to 60 ms).
//!    Cuts between clusters land on an energy attack when there is one,
//!    otherwise on the midpoint of the pitch transition; repeated notes on
//!    the same pitch are split where the envelope dips and attacks again.
//! 5. Each note gets its MIDI key from the median pitch of the cluster, a
//!    velocity from its peak level (−40 dBFS → 32 … −4 dBFS → 127), and its
//!    start/end are optionally quantized to `grid_beats` at `bpm` (absolute
//!    timeline, anchored by `start_offset`), then clipped so monophonic
//!    notes never overlap.
//!
//! Known limits, beyond polyphony: notes below ~47 Hz are out of the YIN
//! window; drums are dropped; pitch bends or vibrato wider than ±0.7
//! semitone split a note; a glide becomes a sequence of fixed-pitch notes
//! (MIDI notes cannot slide); velocity is a level estimate, not dynamics.

use crate::daw::render;
use crate::daw::session::MidiNote;
use std::path::Path;

/// Rate used when decoding files for transcription.
pub const ANALYSIS_RATE: u32 = 24_000;
const HOP_SECS: f64 = 0.005;
const GAP_TOL_SECS: f64 = 0.060;
const PITCH_TOL_SEMITONES: f64 = 0.7;
const MIN_TAU_FREQ_HZ: f64 = 2500.0;

/// Options for the audio → MIDI transcriber.
#[derive(Clone, Debug)]
pub struct TranscribeOptions {
    /// Tempo used for quantization. Ignored when `quantize` is false.
    pub bpm: f64,
    /// Snap note starts and ends to the grid (`grid_beats` in beats at `bpm`).
    pub quantize: bool,
    /// Grid step in beats: 0.25 = sixteenth, 0.5 = eighth, 1.0 = quarter.
    pub grid_beats: f64,
    /// Notes shorter than this (seconds) are discarded.
    pub min_note_secs: f64,
    /// Minimum YIN periodicity confidence (0..1) for a frame to count as voiced.
    pub min_confidence: f64,
    /// Absolute silence gate in dBFS.
    pub silence_db: f64,
    /// Accepted MIDI key range.
    pub min_midi: u8,
    pub max_midi: u8,
    /// Timeline position (seconds) of the audio start. Output note times are
    /// `start_offset + local time`, and quantization snaps on the absolute
    /// timeline so a clip that starts mid-bar still lands on the grid.
    pub start_offset: f64,
}

impl Default for TranscribeOptions {
    fn default() -> Self {
        TranscribeOptions {
            bpm: 120.0,
            quantize: false,
            grid_beats: 0.25,
            min_note_secs: 0.06,
            min_confidence: 0.6,
            silence_db: -45.0,
            min_midi: 21,
            max_midi: 108,
            start_offset: 0.0,
        }
    }
}

impl TranscribeOptions {
    /// Seconds per grid step, when quantization is possible.
    pub fn grid_secs(&self) -> Option<f64> {
        if self.quantize && self.bpm.is_finite() && self.bpm > 0.0 && self.grid_beats > 0.0 {
            Some(self.grid_beats * 60.0 / self.bpm)
        } else {
            None
        }
    }
}

/// One transcribed note plus what the detector measured for it.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscribedNote {
    pub note: MidiNote,
    /// Median fundamental in Hz (equal-tempered from the unrounded pitch).
    pub frequency: f64,
    /// Mean YIN confidence of the frames that formed the note (0..1).
    pub confidence: f64,
}

impl TranscribedNote {
    pub fn name(&self) -> String {
        note_name(self.note.key)
    }
}

/// Result of transcribing one audio span.
#[derive(Clone, Debug, Default)]
pub struct Transcription {
    pub notes: Vec<TranscribedNote>,
    pub sample_rate: u32,
    /// Duration of the analysed audio span in seconds.
    pub duration: f64,
    /// Grid step in seconds when quantization was applied.
    pub grid_secs: Option<f64>,
}

impl Transcription {
    /// Notes without the detector metadata, ready for `Track::midi` or `midi::write`.
    pub fn midi_notes(&self) -> Vec<MidiNote> {
        self.notes.iter().map(|n| n.note.clone()).collect()
    }

    /// Lowest and highest MIDI key.
    pub fn key_range(&self) -> Option<(u8, u8)> {
        let mut it = self.notes.iter().map(|n| n.note.key);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), k| (lo.min(k), hi.max(k))))
    }

    pub fn summary(&self) -> String {
        if self.notes.is_empty() {
            return format!("nenhuma nota detectada em {:.2}s de áudio", self.duration);
        }
        let range = self
            .key_range()
            .map(|(lo, hi)| {
                if lo == hi {
                    note_name(lo)
                } else {
                    format!("{}–{}", note_name(lo), note_name(hi))
                }
            })
            .unwrap_or_default();
        format!(
            "{} nota(s) · {} · {:.2}s de áudio{}",
            self.notes.len(),
            range,
            self.duration,
            self.grid_secs
                .map(|g| format!(" · grade {:.0} ms", g * 1000.0))
                .unwrap_or_default()
        )
    }
}

/// Equal-tempered MIDI number (may be fractional) for a frequency in Hz.
pub fn hz_to_midi(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Equal-tempered frequency in Hz for a MIDI number.
pub fn midi_to_hz(midi: f64) -> f64 {
    440.0 * 2f64.powf((midi - 69.0) / 12.0)
}

/// Scientific pitch name, e.g. 69 → "A4", 60 → "C4", 61 → "C#4".
pub fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let key = key.min(127);
    let octave = key as i32 / 12 - 1;
    format!("{}{}", NAMES[(key % 12) as usize], octave)
}

/// Mix interleaved channels down to mono (average of all channels).
pub fn to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        return samples.to_vec();
    }
    let frames = samples.len() / ch;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let at = f * ch;
        let mut sum = 0.0f32;
        for v in &samples[at..at + ch] {
            sum += *v;
        }
        out.push(sum / ch as f32);
    }
    out
}

/// Resample a mono buffer. Upsampling is linear interpolation; downsampling
/// first averages a box window around each output sample so high frequencies
/// do not fold back into the pitch band.
pub fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 || from == to {
        return input.to_vec();
    }
    let out_len = ((input.len() as f64) * to as f64 / from as f64)
        .round()
        .max(1.0) as usize;
    let ratio = from as f64 / to as f64;
    let mut out = Vec::with_capacity(out_len);
    if from > to {
        let half = ratio * 0.5;
        let last = input.len() - 1;
        for i in 0..out_len {
            let center = (i as f64 + 0.5) * ratio - 0.5;
            let lo = (center - half).floor().max(0.0) as usize;
            let hi = ((center + half).ceil().max(0.0) as usize).min(last);
            if hi < lo {
                out.push(input[lo.min(last)]);
                continue;
            }
            let sum: f64 = input[lo..=hi].iter().map(|&v| v as f64).sum();
            out.push((sum / (hi - lo + 1) as f64) as f32);
        }
    } else {
        let last = input.len() - 1;
        for i in 0..out_len {
            let x = i as f64 * ratio;
            let i0 = (x.floor() as usize).min(last);
            let frac = (x - x.floor()) as f32;
            let a = input[i0];
            let b = if i0 < last { input[i0 + 1] } else { a };
            out.push(a + (b - a) * frac);
        }
    }
    out
}

/// Decode any audio file to mono at [`ANALYSIS_RATE`].
pub fn load_mono(path: &Path) -> Result<(Vec<f32>, u32), String> {
    let decoded = render::decode(path)?;
    let mono = to_mono(&decoded.samples, decoded.channels);
    if decoded.rate == 0 {
        return Err(format!("{}: taxa de amostragem ausente", path.display()));
    }
    if decoded.rate == ANALYSIS_RATE {
        return Ok((mono, ANALYSIS_RATE));
    }
    let converted = resample_linear(&mono, decoded.rate, ANALYSIS_RATE);
    Ok((converted, ANALYSIS_RATE))
}

/// Transcribe a whole audio file (WAV/RF64/AIFF directly, others via ffmpeg).
pub fn transcribe_file(path: &Path, opts: &TranscribeOptions) -> Result<Transcription, String> {
    transcribe_file_window(path, 0.0, None, opts)
}

/// Transcribe the audible window `[offset, offset + length)` of a file — the
/// same window a session `Clip` plays (`offset`, `length`) — mixing to mono,
/// resampling to [`ANALYSIS_RATE`] and anchoring the notes on the timeline
/// through `opts.start_offset`.
pub fn transcribe_file_window(
    path: &Path,
    offset: f64,
    length: Option<f64>,
    opts: &TranscribeOptions,
) -> Result<Transcription, String> {
    let (mono, rate) = load_mono(path)?;
    let sr = rate as f64;
    let start = ((offset.max(0.0)) * sr).round() as usize;
    let start = start.min(mono.len());
    let end = match length {
        Some(l) if l > 0.0 => (start + (l * sr).round() as usize).min(mono.len()),
        _ => mono.len(),
    };
    let slice = &mono[start..end.max(start)];
    if slice.is_empty() {
        return Err(format!(
            "{}: a janela pedida está fora do áudio",
            path.display()
        ));
    }
    transcribe_pcm(slice, rate, opts)
}

struct RawNote {
    start: f64,
    end: f64,
    midi: f64,
    confidence: f64,
    velocity: u8,
}

/// Transcribe a mono PCM buffer. Note times are in seconds relative to the
/// buffer start plus `opts.start_offset`.
pub fn transcribe_pcm(
    samples: &[f32],
    sample_rate: u32,
    opts: &TranscribeOptions,
) -> Result<Transcription, String> {
    let sr = sample_rate;
    if !(8_000..=384_000).contains(&sr) {
        return Err(format!(
            "taxa de amostragem não suportada para transcrição: {sr} Hz"
        ));
    }
    let duration = samples.len() as f64 / sr as f64;
    let mut out = Transcription {
        notes: Vec::new(),
        sample_rate: sr,
        duration,
        grid_secs: opts.grid_secs(),
    };
    if samples.is_empty() {
        return Ok(out);
    }
    let hop = ((sr as f64 * HOP_SECS).round() as usize).max(1);
    let hop_s = hop as f64 / sr as f64;
    let n = samples.len().div_ceil(hop);
    let env: Vec<f64> = (0..n)
        .map(|k| {
            let a = k * hop;
            let b = (a + hop).min(samples.len());
            if b <= a {
                return 0.0;
            }
            let mut sum = 0.0f64;
            for &v in &samples[a..b] {
                sum += (v as f64) * (v as f64);
            }
            (sum / (b - a) as f64).sqrt()
        })
        .collect();

    // Energy gate: absolute silence threshold, lifted above the noise floor
    // only when the floor is clearly below the signal (a continuous tone has
    // no silent frames, so its "floor" is not used).
    let abs_thr = 10f64.powf(opts.silence_db / 20.0);
    let peak_env = percentile(&env, 0.98);
    if !peak_env.is_finite() || peak_env < abs_thr {
        return Ok(out);
    }
    let noise = percentile(&env, 0.10);
    let thr = if noise < peak_env * 0.4 {
        abs_thr.max(noise * 2.5)
    } else {
        abs_thr
    };

    // Active regions: runs above the gate, bridging dips shorter than 25 ms.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut k = 0usize;
    while k < n {
        if env[k] < thr {
            k += 1;
            continue;
        }
        let start = k;
        while k + 1 < n && env[k + 1] >= thr {
            k += 1;
        }
        runs.push((start, k));
        k += 1;
    }
    let merge_gap = ((0.025 / hop_s).round() as usize).max(1);
    let mut regions: Vec<(usize, usize)> = Vec::new();
    for r in runs {
        if let Some(last) = regions.last_mut() {
            if r.0 <= last.1 + 1 + merge_gap {
                last.1 = r.1;
                continue;
            }
        }
        regions.push(r);
    }
    let min_len = opts.min_note_secs.max(0.02);
    regions.retain(|&(a, b)| ((b + 1 - a) as f64 * hop_s) >= min_len);

    // Pitch track (YIN) on the frames inside the regions.
    let mut yin = Yin::new(sr);
    let mut pitch: Vec<Option<(f64, f64)>> = vec![None; n];
    let pitch_floor = abs_thr * 0.5;
    let lo_key = opts.min_midi.min(127) as f64;
    let hi_key = opts.max_midi.min(127) as f64;
    for &(a, b) in &regions {
        for k in a..=b {
            let center = (k as f64 + 0.5) * hop as f64;
            let Some(p) = yin.detect(samples, center, pitch_floor) else {
                continue;
            };
            if p.confidence < opts.min_confidence {
                continue;
            }
            let freq = sr as f64 / p.tau;
            let midi = hz_to_midi(freq);
            if !midi.is_finite() {
                continue;
            }
            let key = midi.round();
            if key < lo_key || key > hi_key {
                continue;
            }
            pitch[k] = Some((midi, p.confidence));
        }
    }

    let mut raw: Vec<RawNote> = Vec::new();
    for &(ra, rb) in &regions {
        // Group voiced frames into pitch clusters.
        let mut clusters: Vec<Cluster> = Vec::new();
        for k in ra..=rb {
            let Some((midi, conf)) = pitch[k] else {
                continue;
            };
            let t = (k as f64 + 0.5) * hop_s;
            let join = clusters.last().is_some_and(|c| {
                (midi - c.median()).abs() <= PITCH_TOL_SEMITONES && t - c.last_t() <= GAP_TOL_SECS
            });
            if join {
                clusters.last_mut().unwrap().push(t, midi, conf);
            } else {
                clusters.push(Cluster::new(t, midi, conf));
            }
        }
        // Drop one-frame glitches (mixture frames at a transition).
        clusters.retain(|c| c.mids.len() >= 2 && c.last_t() - c.first_t() >= 0.010);
        if clusters.is_empty() {
            continue;
        }
        let region_t0 = ra as f64 * hop_s;
        let region_t1 = (((rb + 1) as f64) * hop_s).min(duration);
        let region_peak = env[ra..=rb].iter().cloned().fold(0.0f64, f64::max);
        let mut cuts: Vec<f64> = Vec::with_capacity(clusters.len() + 1);
        cuts.push(region_t0);
        for i in 0..clusters.len() - 1 {
            let a = clusters[i].last_t();
            let b = clusters[i + 1].first_t();
            let prev = *cuts.last().unwrap_or(&region_t0);
            let c = refine_cut(
                &env,
                hop_s,
                a - hop_s,
                b + hop_s,
                0.5 * (a + b),
                region_peak,
            );
            cuts.push(c.max(prev).min(region_t1));
        }
        cuts.push(region_t1);
        for (i, c) in clusters.iter().enumerate() {
            let t0 = cuts[i];
            let t1 = cuts[i + 1];
            if t1 - t0 < min_len {
                continue;
            }
            let midi_f = c.median();
            let key = midi_f.round();
            if key < lo_key || key > hi_key {
                continue;
            }
            // Repeated notes on the same pitch: split where the envelope dips and attacks again.
            let mut starts = vec![t0];
            starts.extend(
                reattack_cuts(&env, hop_s, t0, t1, min_len)
                    .into_iter()
                    .filter(|&x| x > t0 + 1e-6 && x < t1 - 1e-6),
            );
            let conf = c.mean_conf();
            for (j, &s) in starts.iter().enumerate() {
                let e = starts.get(j + 1).copied().unwrap_or(t1);
                if e - s < min_len {
                    continue;
                }
                let (peak_db, _) = segment_levels(samples, sr, s, e);
                raw.push(RawNote {
                    start: s,
                    end: e,
                    midi: midi_f,
                    confidence: conf,
                    velocity: velocity_from_peak_db(peak_db),
                });
            }
        }
    }

    // Timeline placement, optional quantization and monophonic cleanup.
    let grid = out.grid_secs;
    let offset = if opts.start_offset.is_finite() {
        opts.start_offset
    } else {
        0.0
    };
    let mut items: Vec<TranscribedNote> = Vec::with_capacity(raw.len());
    for r in &raw {
        let abs_start = (offset + r.start).max(0.0);
        let abs_end = (offset + r.end).max(abs_start);
        let (start, end) = match grid {
            Some(g) if g > 1e-9 => {
                let s = (abs_start / g).round() * g;
                let mut e = (abs_end / g).round() * g;
                if e <= s + 1e-9 {
                    e = s + g;
                }
                (s.max(0.0), e)
            }
            _ => (abs_start, abs_end),
        };
        let key = (r.midi.round() as i64).clamp(0, 127) as u8;
        items.push(TranscribedNote {
            note: MidiNote {
                start,
                duration: (end - start).max(0.001),
                key,
                velocity: r.velocity.clamp(1, 127),
            },
            frequency: midi_to_hz(r.midi),
            confidence: r.confidence,
        });
    }
    items.sort_by(|a, b| {
        a.note
            .start
            .partial_cmp(&b.note.start)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.note
                    .duration
                    .partial_cmp(&a.note.duration)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let mut notes: Vec<TranscribedNote> = Vec::with_capacity(items.len());
    for n in items {
        if notes
            .last()
            .is_some_and(|p| n.note.start <= p.note.start + 1e-6)
        {
            // Two notes quantized onto the same onset: keep the longer one (first after the sort).
            continue;
        }
        notes.push(n);
    }
    for i in 0..notes.len() {
        if let Some(next_start) = notes.get(i + 1).map(|x| x.note.start) {
            if notes[i].note.end() > next_start {
                notes[i].note.duration = (next_start - notes[i].note.start).max(0.0);
            }
        }
    }
    notes.retain(|n| n.note.duration >= 0.001);
    out.notes = notes;
    Ok(out)
}

struct Cluster {
    times: Vec<f64>,
    mids: Vec<f64>,
    confs: Vec<f64>,
    sorted: Vec<f64>,
}

impl Cluster {
    fn new(t: f64, midi: f64, conf: f64) -> Cluster {
        Cluster {
            times: vec![t],
            mids: vec![midi],
            confs: vec![conf],
            sorted: vec![midi],
        }
    }

    fn push(&mut self, t: f64, midi: f64, conf: f64) {
        self.times.push(t);
        self.mids.push(midi);
        self.confs.push(conf);
        let at = self.sorted.partition_point(|&v| v < midi);
        self.sorted.insert(at, midi);
    }

    fn median(&self) -> f64 {
        if self.sorted.is_empty() {
            return 60.0;
        }
        let m = self.sorted.len() / 2;
        if self.sorted.len() % 2 == 1 {
            self.sorted[m]
        } else {
            0.5 * (self.sorted[m - 1] + self.sorted[m])
        }
    }

    fn mean_conf(&self) -> f64 {
        if self.confs.is_empty() {
            0.0
        } else {
            self.confs.iter().sum::<f64>() / self.confs.len() as f64
        }
    }

    fn first_t(&self) -> f64 {
        self.times[0]
    }

    fn last_t(&self) -> f64 {
        *self.times.last().unwrap_or(&self.times[0])
    }
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = (((v.len() - 1) as f64) * p.clamp(0.0, 1.0)).round() as usize;
    v[idx.min(v.len() - 1)]
}

/// Peak and RMS (dBFS) of the raw samples inside `[start, end)`.
fn segment_levels(samples: &[f32], sr: u32, start: f64, end: f64) -> (f64, f64) {
    let a = ((start.max(0.0) * sr as f64).floor() as usize).min(samples.len());
    let b = ((end.max(0.0) * sr as f64).ceil() as usize)
        .min(samples.len())
        .max(a);
    if b <= a {
        return (-120.0, -120.0);
    }
    let mut peak = 0.0f64;
    let mut sum = 0.0f64;
    for &v in &samples[a..b] {
        let v = v as f64;
        peak = peak.max(v.abs());
        sum += v * v;
    }
    let rms = (sum / (b - a) as f64).sqrt();
    (20.0 * peak.max(1e-9).log10(), 20.0 * rms.max(1e-9).log10())
}

/// Peak level (dBFS) → MIDI velocity: −40 dBFS = 32, −4 dBFS = 127.
fn velocity_from_peak_db(peak_db: f64) -> u8 {
    let t = ((peak_db + 40.0) / 36.0).clamp(0.0, 1.0);
    (32.0 + 95.0 * t).round().clamp(1.0, 127.0) as u8
}

/// Put a cut between two clusters on the strongest energy attack nearby, or
/// keep the midpoint when the transition is legato (no attack).
fn refine_cut(env: &[f64], hop_s: f64, lo: f64, hi: f64, mid: f64, peak: f64) -> f64 {
    if env.is_empty() || peak <= 0.0 || hi <= lo {
        return mid;
    }
    let k_lo = ((lo.max(hop_s) / hop_s).floor() as usize).max(1);
    let k_hi = ((hi.max(0.0) / hop_s).ceil() as usize).min(env.len() - 1);
    if k_hi < k_lo {
        return mid;
    }
    let mut best_step = 0.0f64;
    let mut best_t = mid;
    for k in k_lo..=k_hi {
        let step = env[k] - env[k - 1];
        if step > best_step {
            best_step = step;
            best_t = k as f64 * hop_s;
        }
    }
    if best_step > 0.15 * peak {
        best_t
    } else {
        mid
    }
}

/// Cuts inside `[t0, t1)` where the envelope dips and attacks again —
/// repeated notes on the same pitch inside one pitch cluster.
fn reattack_cuts(env: &[f64], hop_s: f64, t0: f64, t1: f64, min_len: f64) -> Vec<f64> {
    let mut cuts = Vec::new();
    if env.is_empty() || t1 <= t0 {
        return cuts;
    }
    let k0 = ((t0.max(0.0) / hop_s).ceil() as usize).min(env.len());
    let k1 = ((t1.max(0.0) / hop_s).floor() as usize).min(env.len());
    if k1 <= k0 + 2 {
        return cuts;
    }
    // A three-frame (~15 ms) moving average removes the frame-alignment ripple
    // of rich steady tones (a low sawtooth swings ±25 % of RMS between 5 ms
    // frames) while a real re-attack dip of ≥ 15 ms still falls below half level.
    let n = k1 - k0;
    let mut sm = vec![0.0f64; n];
    for i in 0..n {
        let a = env[k0 + i.saturating_sub(1)];
        let b = env[k0 + i];
        let c = env[k0 + (i + 1).min(n - 1)];
        sm[i] = (a + b + c) / 3.0;
    }
    let mut vals = sm.clone();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let level = vals[vals.len() / 2];
    if level <= 0.0 {
        return cuts;
    }
    let min_frames = ((min_len / hop_s).floor() as usize).max(2);
    let mut dipped: Option<usize> = None;
    let mut last_cut_i = 0usize;
    for i in 1..n {
        let e = sm[i];
        if e < 0.5 * level {
            dipped = Some(i);
            continue;
        }
        if let Some(d) = dipped {
            let step = e - sm[i - 1];
            let attack = step > 0.08 * level;
            if attack
                && i - d <= 16
                && i.saturating_sub(last_cut_i) >= min_frames
                && n.saturating_sub(i) >= min_frames
            {
                cuts.push((k0 + i) as f64 * hop_s);
                last_cut_i = i;
            }
            dipped = None;
        }
    }
    cuts
}

// ── YIN ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Default)]
struct Cpx {
    re: f64,
    im: f64,
}

/// In-place radix-2 FFT. `inverse` divides by `a.len()`.
fn fft(a: &mut [Cpx], inverse: bool) {
    let n = a.len();
    if n <= 1 {
        return;
    }
    debug_assert!(n.is_power_of_two());
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            a.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = 2.0 * std::f64::consts::PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let w_step = Cpx {
            re: ang.cos(),
            im: ang.sin(),
        };
        let half = len / 2;
        let mut i = 0usize;
        while i < n {
            let mut w = Cpx { re: 1.0, im: 0.0 };
            for k in 0..half {
                let u = a[i + k];
                let v = a[i + k + half];
                let t = Cpx {
                    re: v.re * w.re - v.im * w.im,
                    im: v.re * w.im + v.im * w.re,
                };
                a[i + k] = Cpx {
                    re: u.re + t.re,
                    im: u.im + t.im,
                };
                a[i + k + half] = Cpx {
                    re: u.re - t.re,
                    im: u.im - t.im,
                };
                w = Cpx {
                    re: w.re * w_step.re - w.im * w_step.im,
                    im: w.re * w_step.im + w.im * w_step.re,
                };
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv = 1.0 / n as f64;
        for v in a.iter_mut() {
            v.re *= inv;
            v.im *= inv;
        }
    }
}

struct PitchReading {
    /// Period in samples (fractional, after parabolic interpolation).
    tau: f64,
    /// 1 − cmnd at the chosen dip, clamped to 0..1.
    confidence: f64,
}

struct Yin {
    w: usize,
    fft_len: usize,
    min_tau: usize,
    max_tau: usize,
    buf: Vec<f64>,
    spec: Vec<Cpx>,
    cmnd: Vec<f64>,
}

impl Yin {
    fn new(sample_rate: u32) -> Yin {
        let sr = sample_rate.max(1) as f64;
        let target = (sr * 0.028).ceil().max(512.0) as usize;
        let w = target.next_power_of_two();
        let min_tau = ((sr / MIN_TAU_FREQ_HZ).floor() as usize).max(2);
        let max_tau = (w / 2).max(min_tau + 4).min(w - 2);
        Yin {
            w,
            fft_len: w * 2,
            min_tau,
            max_tau,
            buf: vec![0.0; w],
            spec: vec![Cpx::default(); w * 2],
            cmnd: vec![1.0; max_tau + 2],
        }
    }

    /// Analyse the window of `w` samples centred on `center` (zero-padded past
    /// the buffer edges). Returns `None` for silence or aperiodic frames.
    fn detect(&mut self, samples: &[f32], center: f64, rms_floor: f64) -> Option<PitchReading> {
        let w = self.w;
        let start = center as isize - (w / 2) as isize;
        let len = samples.len() as isize;
        let mut mean = 0.0f64;
        for (j, slot) in self.buf.iter_mut().enumerate() {
            let idx = start + j as isize;
            let v = if idx >= 0 && idx < len {
                samples[idx as usize] as f64
            } else {
                0.0
            };
            *slot = v;
            mean += v;
        }
        mean /= w as f64;
        let mut energy = 0.0f64;
        for v in self.buf.iter_mut() {
            *v -= mean;
            energy += *v * *v;
        }
        if energy <= 0.0 || (energy / w as f64).sqrt() < rms_floor {
            return None;
        }
        let n = self.fft_len;
        for i in 0..w {
            self.spec[i] = Cpx {
                re: self.buf[i],
                im: 0.0,
            };
        }
        for c in self.spec.iter_mut().skip(w).take(n - w) {
            *c = Cpx::default();
        }
        fft(&mut self.spec, false);
        for c in self.spec.iter_mut() {
            let power = c.re * c.re + c.im * c.im;
            *c = Cpx { re: power, im: 0.0 };
        }
        fft(&mut self.spec, true);

        // Difference function d(τ) = E0 + Eτ − 2 r(τ), then CMND.
        let max_tau = self.max_tau;
        let mut suffix = energy;
        let mut running = 0.0f64;
        self.cmnd[0] = 1.0;
        for tau in 1..=max_tau + 1 {
            suffix = (suffix - self.buf[tau - 1] * self.buf[tau - 1]).max(0.0);
            let r = self.spec[tau].re;
            let d = (energy + suffix - 2.0 * r).max(0.0);
            running += d;
            self.cmnd[tau] = if running > 1e-12 {
                d * tau as f64 / running
            } else {
                1.0
            };
        }

        // First dip under the YIN threshold, descending to its local minimum.
        let mut best: Option<usize> = None;
        let mut tau = self.min_tau;
        while tau <= max_tau {
            if self.cmnd[tau] < 0.15 {
                while tau + 1 <= max_tau && self.cmnd[tau + 1] < self.cmnd[tau] {
                    tau += 1;
                }
                best = Some(tau);
                break;
            }
            tau += 1;
        }
        // Fallback: accept the global minimum only if it is still periodic enough.
        if best.is_none() {
            let mut min_t = self.min_tau;
            for t in self.min_tau..=max_tau {
                if self.cmnd[t] < self.cmnd[min_t] {
                    min_t = t;
                }
            }
            if self.cmnd[min_t] < 0.30 {
                best = Some(min_t);
            }
        }
        let t = best?;
        let c = self.cmnd[t];
        let mut tau_ref = t as f64;
        if t > self.min_tau {
            let a = self.cmnd[t - 1];
            let b = self.cmnd[t];
            let cc = self.cmnd[t + 1];
            let denom = a - 2.0 * b + cc;
            if denom.abs() > 1e-12 {
                let shift = 0.5 * (a - cc) / denom;
                tau_ref += shift.clamp(-1.0, 1.0);
            }
        }
        Some(PitchReading {
            tau: tau_ref.max(1.0),
            confidence: (1.0 - c).clamp(0.0, 1.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn tone(freq: f64, amp: f64, secs: f64) -> Vec<f32> {
        let n = (secs * SR as f64).round() as usize;
        (0..n)
            .map(|i| {
                (std::f64::consts::TAU * freq * i as f64 / SR as f64).sin() as f32 * amp as f32
            })
            .collect()
    }

    fn silence(secs: f64) -> Vec<f32> {
        vec![0.0f32; (secs * SR as f64).round() as usize]
    }

    /// Deterministic white noise (LCG), no rand crate.
    fn noise(secs: f64, amp: f64) -> Vec<f32> {
        let n = (secs * SR as f64).round() as usize;
        let mut state = 0x1234_5678u64;
        (0..n)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let u = ((state >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0;
                (u * amp) as f32
            })
            .collect()
    }

    fn concat(parts: &[&[f32]]) -> Vec<f32> {
        let mut out = Vec::new();
        for p in parts {
            out.extend_from_slice(p);
        }
        out
    }

    pub(super) fn synth_wav(mono: &[f32], rate: u32, channels: u16) -> Vec<u8> {
        let bits = 16u16;
        let block = channels * 2;
        let frames = mono.len();
        let data_len = (frames * block as usize) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * block as u32).to_le_bytes());
        out.extend_from_slice(&block.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for &v in mono {
            let s = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            for _ in 0..channels {
                out.extend_from_slice(&s.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn frequencia_e_nota_midi_ida_e_volta() {
        assert!((hz_to_midi(440.0) - 69.0).abs() < 1e-9);
        assert!((hz_to_midi(261.625565) - 60.0).abs() < 1e-4);
        assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-9);
        assert!((midi_to_hz(60.0) - 261.625565).abs() < 1e-4);
        assert_eq!(note_name(69), "A4");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(61), "C#4");
        assert_eq!(note_name(21), "A0");
        assert_eq!(note_name(127), "G9");
    }

    #[test]
    fn yin_acha_o_periodo_de_seno_puro() {
        let samples = tone(440.0, 0.5, 0.3);
        let mut yin = Yin::new(SR);
        let p = yin
            .detect(&samples, (samples.len() / 2) as f64, 0.003)
            .expect("440 Hz tem que ser detectado");
        let freq = SR as f64 / p.tau;
        assert!((freq - 440.0).abs() / 440.0 < 0.005, "freq {freq}");
        assert!(p.confidence > 0.9, "confiança {}", p.confidence);
        for f in [110.0, 220.0, 880.0, 1318.5] {
            let s = tone(f, 0.4, 0.3);
            let p = yin.detect(&s, (s.len() / 2) as f64, 0.003).expect("tom");
            let got = SR as f64 / p.tau;
            assert!((got - f).abs() / f < 0.01, "{f} Hz deu {got} Hz");
        }
        // silêncio e ruído não têm pitch
        let sil = silence(0.2);
        assert!(yin.detect(&sil, 100.0, 0.003).is_none());
        let nz = noise(0.2, 0.3);
        let nz_frames = (0..20)
            .filter(|k| yin.detect(&nz, 2000.0 + *k as f64 * 600.0, 0.003).is_some())
            .count();
        assert!(
            nz_frames <= 1,
            "ruído virou pitch em {nz_frames} de 20 quadros"
        );
    }

    #[test]
    fn transcreve_um_la_sustentado_com_silencio_em_volta() {
        let a4 = tone(440.0, 0.5, 0.6);
        let audio = concat(&[&silence(0.1), &a4, &silence(0.2)]);
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        let n = &t.notes[0];
        assert_eq!(n.note.key, 69, "nota {} freq {}", n.name(), n.frequency);
        assert!((n.note.start - 0.1).abs() < 0.02, "início {}", n.note.start);
        assert!((n.note.end() - 0.7).abs() < 0.02, "fim {}", n.note.end());
        assert!(n.note.velocity > 90, "velocity {}", n.note.velocity);
        assert!(n.confidence > 0.8, "confiança {}", n.confidence);
        assert!((n.frequency - 440.0).abs() < 3.0, "freq {}", n.frequency);
        assert!(t.grid_secs.is_none());
        assert_eq!(t.key_range(), Some((69, 69)));
    }

    #[test]
    fn transcreve_duas_notas_sequenciais_sem_intervalo() {
        // A4 (0.5 s) seguido de C4 (0.5 s), emendados, depois D4 sustenido? Não: A4, C4 e E4.
        let audio = concat(&[
            &tone(440.0, 0.4, 0.5),
            &tone(261.625565, 0.4, 0.5),
            &tone(329.627557, 0.4, 0.5),
        ]);
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        let keys: Vec<u8> = t.notes.iter().map(|n| n.note.key).collect();
        assert_eq!(keys, vec![69, 60, 64], "{}", t.summary());
        for (i, n) in t.notes.iter().enumerate() {
            let want = i as f64 * 0.5;
            assert!(
                (n.note.start - want).abs() < 0.03,
                "nota {i} início {} (esperado {want})",
                n.note.start
            );
            assert!(
                (n.note.duration - 0.5).abs() < 0.04,
                "nota {i} duração {}",
                n.note.duration
            );
        }
    }

    #[test]
    fn transcreve_com_intervalo_entre_as_notas() {
        let audio = concat(&[
            &silence(0.05),
            &tone(440.0, 0.4, 0.3),
            &silence(0.15),
            &tone(523.251131, 0.4, 0.3),
            &silence(0.05),
        ]);
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        let keys: Vec<u8> = t.notes.iter().map(|n| n.note.key).collect();
        assert_eq!(keys, vec![69, 72], "{}", t.summary());
        assert!(
            (t.notes[0].note.start - 0.05).abs() < 0.02,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[0].note.end() - 0.35).abs() < 0.02,
            "{}",
            t.notes[0].note.end()
        );
        assert!(
            (t.notes[1].note.start - 0.5).abs() < 0.02,
            "{}",
            t.notes[1].note.start
        );
        assert!(
            (t.notes[1].note.end() - 0.8).abs() < 0.02,
            "{}",
            t.notes[1].note.end()
        );
    }

    #[test]
    fn transcreve_harmonicos_sem_erro_de_oitava() {
        // A3 = 220 Hz com harmônicos 2 e 3 mais fortes que a fundamental.
        let n = (0.5 * SR as f64) as usize;
        let audio: Vec<f32> = (0..n)
            .map(|i| {
                let ph = std::f64::consts::TAU * 220.0 * i as f64 / SR as f64;
                ((0.2 * ph.sin() + 0.5 * (2.0 * ph).sin() + 0.35 * (3.0 * ph).sin()) * 0.5) as f32
            })
            .collect();
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        assert_eq!(
            t.notes[0].note.key,
            57,
            "A3 esperado, veio {} ({:.1} Hz)",
            t.notes[0].name(),
            t.notes[0].frequency
        );
    }

    #[test]
    fn silencio_e_ruido_nao_geram_notas() {
        let opts = TranscribeOptions::default();
        let empty = transcribe_pcm(&[], SR, &opts).unwrap();
        assert!(empty.notes.is_empty());
        let sil = transcribe_pcm(&silence(1.0), SR, &opts).unwrap();
        assert!(sil.notes.is_empty());
        let nz = transcribe_pcm(&noise(1.0, 0.3), SR, &opts).unwrap();
        assert!(nz.notes.is_empty(), "{}", nz.summary());
        // ruído de fundo baixo + um tom: o tom sai, o ruído não vira nota
        let mut with_noise = silence(0.05);
        with_noise.extend(tone(440.0, 0.4, 0.4));
        with_noise.extend(silence(0.05));
        for (i, v) in with_noise.iter_mut().enumerate() {
            let n = noise(0.5, 0.012);
            *v += n[i % n.len()];
        }
        let t = transcribe_pcm(&with_noise, SR, &opts).unwrap();
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        assert_eq!(t.notes[0].note.key, 69);
    }

    #[test]
    fn nota_muito_baixa_que_nao_ecoa_e_ruido_sao_tratados() {
        let opts = TranscribeOptions::default();
        // amplitude abaixo do portão de silêncio (-60 dBFS < -45 dBFS): nada
        let quiet = tone(440.0, 0.001, 0.5);
        let t = transcribe_pcm(&quiet, SR, &opts).unwrap();
        assert!(t.notes.is_empty(), "{}", t.summary());
        // notas muito curtas (20 ms < min_note_secs 60 ms): descartadas
        let mut audio = silence(0.05);
        audio.extend(tone(440.0, 0.4, 0.02));
        audio.extend(silence(0.1));
        let t = transcribe_pcm(&audio, SR, &opts).unwrap();
        assert!(t.notes.is_empty(), "{}", t.summary());
    }

    #[test]
    fn quantiza_na_grade_com_bpm_e_ancora() {
        let audio = concat(&[
            &silence(0.07),
            &tone(440.0, 0.4, 0.16),
            &silence(0.14),
            &tone(261.625565, 0.4, 0.3),
        ]);
        let opts = TranscribeOptions {
            bpm: 120.0,
            quantize: true,
            grid_beats: 0.25,
            ..Default::default()
        };
        let t = transcribe_pcm(&audio, SR, &opts).unwrap();
        // 120 BPM, 1/4 de tempo = 0.125 s. Notas cruas ~0.07–0.23 e ~0.37–0.67.
        assert_eq!(t.notes.len(), 2, "{}", t.summary());
        let g = 0.125;
        assert!(
            (t.notes[0].note.start - 0.125).abs() < 1e-9,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[0].note.end() - 0.25).abs() < 1e-9,
            "{}",
            t.notes[0].note.end()
        );
        assert!(
            (t.notes[1].note.start - 0.375).abs() < 1e-9,
            "{}",
            t.notes[1].note.start
        );
        assert!(
            (t.notes[1].note.end() - 0.625).abs() < 1e-9,
            "{}",
            t.notes[1].note.end()
        );
        assert_eq!(t.grid_secs, Some(g));
        for n in &t.notes {
            let steps_start = n.note.start / g;
            let steps_end = n.note.end() / g;
            assert!(
                (steps_start - steps_start.round()).abs() < 1e-6,
                "início fora da grade: {}",
                n.note.start
            );
            assert!(
                (steps_end - steps_end.round()).abs() < 1e-6,
                "fim fora da grade: {}",
                n.note.end()
            );
        }
    }

    #[test]
    fn quantizacao_ancora_no_inicio_do_clipe_e_nao_deixa_sobrepor() {
        // Clipe começa em 1.0 s numa grade de 0.5 s (60 BPM, 1/2 tempo = 0.5 s).
        let audio = concat(&[&tone(440.0, 0.4, 0.42), &tone(261.625565, 0.4, 0.42)]);
        let opts = TranscribeOptions {
            bpm: 60.0,
            quantize: true,
            grid_beats: 0.5,
            start_offset: 1.0,
            ..Default::default()
        };
        let t = transcribe_pcm(&audio, SR, &opts).unwrap();
        assert_eq!(t.notes.len(), 2, "{}", t.summary());
        assert!(
            (t.notes[0].note.start - 1.0).abs() < 1e-9,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[1].note.start - 1.5).abs() < 1e-9,
            "{}",
            t.notes[1].note.start
        );
        assert!(
            t.notes[0].note.end() <= t.notes[1].note.start + 1e-9,
            "sobreposição: {:?}",
            t.midi_notes()
        );
        assert!(
            (t.notes[1].note.end() - 2.0).abs() < 1e-9,
            "{}",
            t.notes[1].note.end()
        );
    }

    #[test]
    fn start_offset_sem_quantizacao_desloca_as_notas() {
        let audio = tone(440.0, 0.4, 0.4);
        let opts = TranscribeOptions {
            start_offset: 2.5,
            ..Default::default()
        };
        let t = transcribe_pcm(&audio, SR, &opts).unwrap();
        assert_eq!(t.notes.len(), 1);
        assert!(
            (t.notes[0].note.start - 2.5).abs() < 0.02,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[0].note.end() - 2.9).abs() < 0.02,
            "{}",
            t.notes[0].note.end()
        );
    }

    #[test]
    fn notas_repetidas_no_mesmo_pitch_sao_separadas_pelo_ataque() {
        // Dó4, silêncio curto de 30 ms, Dó4 de novo (fica dentro do mesmo cluster de pitch).
        let audio = concat(&[
            &tone(261.625565, 0.4, 0.25),
            &silence(0.015),
            &tone(261.625565, 0.4, 0.25),
        ]);
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        let keys: Vec<u8> = t.notes.iter().map(|n| n.note.key).collect();
        assert_eq!(keys, vec![60, 60], "{}", t.summary());
        assert!(
            (t.notes[0].note.start - 0.0).abs() < 0.02,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[1].note.start - 0.265).abs() < 0.02,
            "{}",
            t.notes[1].note.start
        );
    }

    #[test]
    fn dente_de_serra_sustentado_nao_e_quebrado_em_varias_notas() {
        // 110 Hz com 12 harmônicos e fases alinhadas: timbre rico em que o RMS
        // de quadros de 5 ms oscila, mas a nota é uma só.
        let n = (0.6 * SR as f64) as usize;
        let audio: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / SR as f64;
                let mut s = 0.0;
                for h in 1..=12 {
                    s += (1.0 / h as f64) * (std::f64::consts::TAU * 110.0 * h as f64 * t).sin();
                }
                (0.25 * s) as f32
            })
            .collect();
        let t = transcribe_pcm(&audio, SR, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        assert_eq!(
            t.notes[0].note.key,
            45,
            "{} {:.1} Hz",
            t.notes[0].name(),
            t.notes[0].frequency
        );
        assert!(
            t.notes[0].note.duration > 0.5,
            "duração {}",
            t.notes[0].note.duration
        );
    }

    #[test]
    fn limitacao_conhecida_acorde_nao_e_separado() {
        // Documenta a fronteira: duas notas simultâneas (A4 + C4) não viram
        // duas notas — no máximo sai uma (pitch fantasma ou uma das vozes).
        let n = (0.6 * SR as f64) as usize;
        let chord: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (0.3 * (std::f64::consts::TAU * 440.0 * t).sin()
                    + 0.3 * (std::f64::consts::TAU * 261.625565 * t).sin()) as f32
            })
            .collect();
        let t = transcribe_pcm(&chord, SR, &TranscribeOptions::default()).unwrap();
        assert!(
            t.notes.len() <= 1,
            "polifonia não é suportada: {}",
            t.summary()
        );
    }

    #[test]
    fn transcreve_arquivo_wav_estereo_44k() {
        // C4 = 261.63 Hz em estéreo 44.1 kHz, 16-bit, com 150 ms de silêncio antes.
        let rate = 44_100u32;
        let n = (0.5 * rate as f64) as usize;
        let mut mono = vec![0.0f32; (0.15 * rate as f64) as usize];
        mono.extend((0..n).map(|i| {
            0.35 * (std::f64::consts::TAU * 261.625565 * i as f64 / rate as f64).sin() as f32
        }));
        mono.extend(vec![0.0f32; (0.1 * rate as f64) as usize]);
        let wav = synth_wav(&mono, rate, 2);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dó4.wav");
        std::fs::write(&path, &wav).unwrap();
        let t = transcribe_file(&path, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.sample_rate, ANALYSIS_RATE);
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        let n = &t.notes[0];
        assert_eq!(n.note.key, 60, "{} {:.1} Hz", n.name(), n.frequency);
        assert!(
            (n.note.start - 0.15).abs() < 0.03,
            "início {}",
            n.note.start
        );
        assert!((n.note.end() - 0.65).abs() < 0.03, "fim {}", n.note.end());
    }

    #[test]
    fn transcreve_janela_do_clipe_e_ancora_na_timeline() {
        // Arquivo com Lá4 (0–0.5 s) e Dó4 (0.5–1.0 s); a janela do clipe é só o Dó4 em offset 0.5,
        // colocado no tempo 2.0 da timeline.
        let rate = 48_000u32;
        let mut mono = tone(440.0, 0.4, 0.5);
        mono.extend(tone(261.625565, 0.4, 0.5));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("two.wav");
        std::fs::write(&path, synth_wav(&mono, rate, 1)).unwrap();
        let opts = TranscribeOptions {
            start_offset: 2.0,
            ..Default::default()
        };
        let t = transcribe_file_window(&path, 0.5, Some(0.5), &opts).unwrap();
        assert_eq!(t.notes.len(), 1, "{}", t.summary());
        assert_eq!(t.notes[0].note.key, 60);
        assert!(
            (t.notes[0].note.start - 2.0).abs() < 0.03,
            "{}",
            t.notes[0].note.start
        );
        assert!(
            (t.notes[0].note.end() - 2.5).abs() < 0.03,
            "{}",
            t.notes[0].note.end()
        );
    }

    #[test]
    fn to_mono_e_resample_conservam_tempo_e_frequencia() {
        let stereo: Vec<f32> = (0..1000)
            .flat_map(|i| [i as f32 * 0.001, i as f32 * 0.001])
            .collect();
        let mono = to_mono(&stereo, 2);
        assert_eq!(mono.len(), 1000);
        assert!((mono[10] - 0.01).abs() < 1e-6);
        let three = to_mono(&[0.3, 0.6, 0.0], 3);
        assert_eq!(three, vec![0.3]);
        let sr = 48_000u32;
        let down = resample_linear(&tone(440.0, 0.5, 0.5), sr, 24_000);
        assert_eq!(down.len(), 12_000);
        let t = transcribe_pcm(&down, 24_000, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.notes.len(), 1);
        assert_eq!(t.notes[0].note.key, 69);
        assert!(
            (t.notes[0].note.end() - 0.5).abs() < 0.03,
            "{}",
            t.notes[0].note.end()
        );
        let at_22k: Vec<f32> = (0..11_025)
            .map(|i| 0.5 * (std::f64::consts::TAU * 440.0 * i as f64 / 22_050.0).sin() as f32)
            .collect();
        let up = resample_linear(&at_22k, 22_050, 44_100);
        assert_eq!(up.len(), 22_050);
        let t = transcribe_pcm(&up, 44_100, &TranscribeOptions::default()).unwrap();
        assert_eq!(t.notes.len(), 1);
        assert_eq!(t.notes[0].note.key, 69);
    }
}
