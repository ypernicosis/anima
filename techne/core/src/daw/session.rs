//! The session: tracks, non-destructive clips, tempo, markers and the loop.
//!
//! The model follows the part of Reaper and FL Studio that matters for
//! reading a stem folder: a **clip** is a window into a source file
//! (`source`, `offset`, `length`) placed on the timeline (`start`), with its
//! own fades and gain. Trimming or moving never rewrites the WAV; the
//! session is the only thing that changes. Positions are seconds (not bars),
//! so a file keeps sample alignment even when the tempo is edited — bars are
//! derived from the tempo for the grid and the metronome.

use serde::{Deserialize, Serialize};
use crate::daw::plugin::PluginRef;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "techne.audio/2";

fn default_rate() -> u32 {
    48000
}
fn default_bpm() -> f64 {
    130.0
}
fn default_sig_num() -> u32 {
    4
}
fn default_sig_den() -> u32 {
    4
}
fn default_color() -> String {
    "#9BD3EA".into()
}
fn default_master() -> f64 {
    0.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Session {
    #[serde(default = "format_default")]
    pub format: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_bpm")]
    pub bpm: f64,
    #[serde(default = "default_sig_num")]
    pub time_sig_num: u32,
    #[serde(default = "default_sig_den")]
    pub time_sig_den: u32,
    /// Folder the clip sources are relative to. Empty means the session's
    /// own folder (or the vault, for old files).
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub source_folder: String,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub loop_start: f64,
    #[serde(default)]
    pub loop_end: f64,
    #[serde(default)]
    pub loop_on: bool,
    #[serde(default = "default_master")]
    pub master_db: f64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created: i64,
}

fn format_default() -> String {
    FORMAT.into()
}

impl Default for Session {
    fn default() -> Self {
        Session {
            format: FORMAT.into(),
            name: String::new(),
            sample_rate: default_rate(),
            bpm: default_bpm(),
            time_sig_num: default_sig_num(),
            time_sig_den: default_sig_den(),
            base: String::new(),
            source_folder: String::new(),
            tracks: Vec::new(),
            markers: Vec::new(),
            loop_start: 0.0,
            loop_end: 0.0,
            loop_on: false,
            master_db: 0.0,
            notes: String::new(),
            created: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub db: f64,
    #[serde(default)]
    pub pan: f64,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    /// Visual height in points; the timeline reads it.
    #[serde(default = "default_height")]
    pub height: f32,
    #[serde(default)]
    pub clips: Vec<Clip>,
    /// Insert chain, processed before the track fader/pan.
    #[serde(default)]
    pub plugins: Vec<PluginRef>,
    /// Instrument generator for MIDI notes (VST3i / AU instrument).
    #[serde(default)]
    pub instrument: Option<PluginRef>,
    /// MIDI notes in seconds, absolute on the timeline.
    #[serde(default)]
    pub midi: Vec<MidiNote>,
}

fn default_height() -> f32 {
    62.0
}

impl Default for Track {
    fn default() -> Self {
        Track { name: String::new(), color: default_color(), db: 0.0, pan: 0.0, mute: false, solo: false, height: default_height(), clips: Vec::new(), plugins: Vec::new(), instrument: None, midi: Vec::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MidiNote {
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub key: u8,
    #[serde(default = "default_velocity")]
    pub velocity: u8,
}

fn default_velocity() -> u8 {
    100
}

impl MidiNote {
    pub fn end(&self) -> f64 {
        self.start + self.duration.max(0.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    #[serde(default)]
    pub name: String,
    /// Path relative to the session base, or absolute.
    #[serde(default)]
    pub source: String,
    /// Where the clip begins on the timeline, in seconds.
    #[serde(default)]
    pub start: f64,
    /// Where the audible part begins inside the source, in seconds.
    #[serde(default)]
    pub offset: f64,
    /// How many seconds of the source are heard.
    #[serde(default)]
    pub length: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default)]
    pub mute: bool,
}

impl Default for Clip {
    fn default() -> Self {
        Clip { name: String::new(), source: String::new(), start: 0.0, offset: 0.0, length: 0.0, fade_in: 0.0, fade_out: 0.0, gain_db: 0.0, mute: false }
    }
}

impl Clip {
    pub fn new(name: &str, source: &str, start: f64, length: f64) -> Clip {
        Clip { name: name.into(), source: source.into(), start, offset: 0.0, length, ..Default::default() }
    }

    pub fn end(&self) -> f64 {
        self.start + self.length.max(0.0)
    }

    /// Fade multiplier at `local` seconds from the start of the audible clip.
    pub fn fade_gain(&self, local: f64) -> f32 {
        if self.length <= 0.0 {
            return 0.0;
        }
        let t = local.clamp(0.0, self.length);
        let mut g = 1.0f32;
        if self.fade_in > 0.000_001 && t < self.fade_in {
            g *= (t / self.fade_in) as f32;
        }
        if self.fade_out > 0.000_001 {
            let left = self.length - t;
            if left < self.fade_out {
                g *= (left / self.fade_out).max(0.0) as f32;
            }
        }
        // A smooth shoulder: linear amplitude is easy to read and does not
        // dip the middle of a crossfade the way a cosine does.
        g * g * (3.0 - 2.0 * g) * 0.5 + g * 0.5
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Marker {
    #[serde(default)]
    pub time: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_color")]
    pub color: String,
    /// `section` markers come from a score; `user` markers from the app.
    #[serde(default)]
    pub kind: String,
}

impl Default for Marker {
    fn default() -> Self {
        Marker { time: 0.0, name: String::new(), color: default_color(), kind: String::new() }
    }
}

impl Session {
    pub fn new(name: &str, bpm: f64) -> Session {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        Session { name: name.into(), bpm, created: now, ..Default::default() }
    }

    pub fn normalize(&mut self) {
        self.format = FORMAT.into();
        self.sample_rate = self.sample_rate.clamp(8_000, 384_000);
        self.bpm = self.bpm.clamp(20.0, 300.0);
        self.time_sig_num = self.time_sig_num.clamp(1, 16);
        if !matches!(self.time_sig_den, 1 | 2 | 4 | 8 | 16 | 32) {
            self.time_sig_den = 4;
        }
        for t in &mut self.tracks {
            t.db = t.db.clamp(-120.0, 24.0);
            t.pan = t.pan.clamp(-1.0, 1.0);
            t.height = t.height.clamp(34.0, 160.0);
            for c in &mut t.clips {
                c.start = c.start.max(0.0);
                c.offset = c.offset.max(0.0);
                c.length = c.length.max(0.0);
                c.fade_in = c.fade_in.clamp(0.0, c.length);
                c.fade_out = c.fade_out.clamp(0.0, c.length);
                c.gain_db = c.gain_db.clamp(-96.0, 24.0);
                c.source = c.source.replace('\\', "/");
            }
            t.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
            for n in &mut t.midi {
                n.start = n.start.max(0.0);
                n.duration = n.duration.max(0.001);
                n.key = n.key.min(127);
                n.velocity = n.velocity.clamp(1, 127);
            }
            t.midi.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.master_db = self.master_db.clamp(-96.0, 24.0);
        self.markers.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        let end = self.end_time();
        if self.loop_end <= self.loop_start {
            self.loop_start = 0.0;
            self.loop_end = end;
        }
        self.loop_start = self.loop_start.clamp(0.0, end.max(0.0));
        self.loop_end = self.loop_end.clamp(self.loop_start, end.max(self.loop_start));
    }

    /// The last clip end. Empty tracks do not extend the song.
    pub fn end_time(&self) -> f64 {
        let audio = self.tracks.iter().flat_map(|t| t.clips.iter()).map(Clip::end).fold(0.0, f64::max);
        let midi = self.tracks.iter().flat_map(|t| t.midi.iter()).map(MidiNote::end).fold(0.0, f64::max);
        audio.max(midi)
    }

    pub fn sec_per_beat(&self) -> f64 {
        60.0 / self.bpm.clamp(1.0, 1000.0)
    }

    pub fn beats_per_bar(&self) -> f64 {
        self.time_sig_num as f64 * 4.0 / self.time_sig_den.max(1) as f64
    }

    pub fn sec_per_bar(&self) -> f64 {
        self.sec_per_beat() * self.beats_per_bar()
    }

    pub fn beat_at(&self, seconds: f64) -> f64 {
        seconds / self.sec_per_beat()
    }

    pub fn sec_at_beat(&self, beat: f64) -> f64 {
        beat * self.sec_per_beat()
    }

    pub fn bar_at(&self, seconds: f64) -> f64 {
        self.beat_at(seconds) / self.beats_per_bar()
    }

    pub fn sec_at_bar(&self, bar: f64) -> f64 {
        bar * self.sec_per_bar()
    }

    /// Snap to a grid measured in beats (1/4 = sixteenth notes, 1 = beat,
    /// 4 = bar in 4/4). `None` or a non-positive grid means free.
    pub fn snap(&self, seconds: f64, grid_beats: f64, on: bool) -> f64 {
        if !on || grid_beats <= 0.0 || self.bpm <= 0.0 {
            return seconds.max(0.0);
        }
        let g = grid_beats * self.sec_per_beat();
        (seconds / g).round() * g
    }

    pub fn resolve(&self, base: &Path, source: &str) -> PathBuf {
        let p = Path::new(source);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        }
    }

    pub fn track_gain(&self, track: &Track) -> f32 {
        if !track_audible(&self.tracks, track) {
            0.0
        } else {
            db_to_lin(track.db)
        }
    }

    pub fn any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.solo)
    }

    pub fn split_clip(&mut self, track: usize, clip: usize, at: f64) -> Option<usize> {
        let t = self.tracks.get_mut(track)?;
        let c = t.clips.get(clip)?;
        let local = at - c.start;
        if local <= 0.005 || local >= c.length - 0.005 {
            return None;
        }
        let source = c.source.clone();
        let right = Clip {
            name: c.name.clone(),
            source: source.clone(),
            start: at,
            offset: c.offset + local,
            length: c.length - local,
            fade_in: 0.0,
            fade_out: c.fade_out,
            gain_db: c.gain_db,
            mute: c.mute,
        };
        let c = &mut t.clips[clip];
        c.length = local;
        c.fade_out = 0.0;
        t.clips.push(right);
        t.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        t.clips.iter().position(|x| (x.start - at).abs() < 1e-9 && x.source == source)
    }

    pub fn clip_at(&self, track: usize, seconds: f64) -> Option<usize> {
        let t = self.tracks.get(track)?;
        t.clips.iter().position(|c| seconds >= c.start && seconds < c.end())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(text: &str) -> Result<Session, String> {
        let mut s: Session = serde_json::from_str(text).map_err(|e| e.to_string())?;
        s.normalize();
        Ok(s)
    }
}

pub fn track_audible(tracks: &[Track], track: &Track) -> bool {
    if track.mute {
        return false;
    }
    let any_solo = tracks.iter().any(|t| t.solo);
    !any_solo || track.solo
}

pub fn db_to_lin(db: f64) -> f32 {
    if db <= -120.0 {
        0.0
    } else {
        10f64.powf(db / 20.0) as f32
    }
}

pub fn lin_to_db(v: f32) -> f64 {
    if v <= 1e-8 {
        -120.0
    } else {
        20.0 * (v as f64).log10()
    }
}

/// `A/B` relative path from one directory to another, without a dependency.
pub fn relative_from(base: &Path, target: &Path) -> String {
    let b: Vec<_> = base.components().collect();
    let t: Vec<_> = target.components().collect();
    let mut i = 0;
    while i < b.len() && i < t.len() && b[i] == t[i] {
        i += 1;
    }
    if i == 0 {
        return target.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in i..b.len() {
        parts.push("..".into());
    }
    for c in &t[i..] {
        parts.push(c.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s() -> Session {
        let mut s = Session::new("teste", 120.0);
        s.tracks.push(Track { name: "a".into(), ..Default::default() });
        s.tracks[0].clips.push(Clip::new("a", "a.wav", 10.0, 5.0));
        s
    }

    #[test]
    fn a_sessao_mede_o_fim_pelo_ultimo_clip() {
        assert!((s().end_time() - 15.0).abs() < 1e-9);
        let mut x = s();
        x.tracks[0].clips.push(Clip::new("b", "b.wav", 2.0, 40.0));
        assert!((x.end_time() - 42.0).abs() < 1e-9);
    }

    #[test]
    fn o_snap_respeita_o_compasso() {
        let s = s();
        // 120 BPM: a beat is 0.5 s, a bar (4/4) is 2 s.
        assert!((s.sec_per_bar() - 2.0).abs() < 1e-9);
        assert!((s.snap(2.94, 4.0, true) - 2.0).abs() < 1e-9);
        assert!((s.snap(3.06, 4.0, true) - 4.0).abs() < 1e-9);
        assert!((s.snap(3.06, 4.0, false) - 3.06).abs() < 1e-9);
    }

    #[test]
    fn dividir_mantem_a_fonte_e_o_tempo() {
        let mut s = s();
        let i = s.split_clip(0, 0, 12.5).expect("divisão");
        let left = &s.tracks[0].clips[0];
        let right = &s.tracks[0].clips[i];
        assert!((left.start - 10.0).abs() < 1e-9);
        assert!((left.length - 2.5).abs() < 1e-9);
        assert!((right.start - 12.5).abs() < 1e-9);
        assert!((right.offset - 2.5).abs() < 1e-9);
        assert!((right.length - 2.5).abs() < 1e-9);
        assert_eq!(right.source, "a.wav");
    }

    #[test]
    fn o_fade_nao_estoura_nem_no_comeco_nem_no_fim() {
        let mut c = Clip::new("x", "x.wav", 0.0, 2.0);
        c.fade_in = 0.5;
        c.fade_out = 0.5;
        assert!(c.fade_gain(0.0) < 0.001);
        assert!(c.fade_gain(1.0) > 0.99);
        assert!(c.fade_gain(2.0) < 0.001);
    }

    #[test]
    fn caminho_relativo() {
        let r = relative_from(Path::new("/a/b/c"), Path::new("/a/b/c/stems"));
        assert_eq!(r, "stems");
        let r = relative_from(Path::new("/a/b/c"), Path::new("/a/b/d"));
        assert_eq!(r, "../d");
    }
}
