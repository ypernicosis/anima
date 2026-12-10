//! Turning a folder of stems into a session.
//!
//! This is the part that makes the beat folder in this machine open as a
//! record, not as a list of files. It finds the folder that holds the actual
//! multitrack (all files the same length, preferably named `stems`), reads
//! the tempo from the score or the MIDI, turns the score's sections into
//! markers, and gives every file a track with a musical name and its clip
//! already aligned at zero — exactly what Reaper's "insert media files"
//! would do, but knowing the intent of the folder.

use crate::daw::meta;
use crate::daw::midi::Midi;
use crate::daw::session::{Clip, Marker, Session, Track};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Imported {
    pub session: Session,
    /// The folder the clip paths are relative to.
    pub base: PathBuf,
    pub folder: PathBuf,
    pub note: String,
    pub midi: Option<Midi>,
    pub score_bars: Option<f64>,
}

const AUDIO_EXTS: &[&str] = &["wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "m4a", "aac", "ogg", "opus", "mp2", "wma", "caf"];

fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| AUDIO_EXTS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())).unwrap_or(false)
}

fn is_midi(p: &Path) -> bool {
    p.extension().map(|e| matches!(e.to_string_lossy().to_ascii_lowercase().as_str(), "mid" | "midi")).unwrap_or(false)
}

/// Import a folder. Chooses the multitrack folder, reads tempo/markers and
/// creates one track per file.
pub fn import_folder(folder: &Path) -> Result<Imported, String> {
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    if !folder.is_dir() {
        return Err("a pasta não existe".into());
    }
    let mut files: Vec<PathBuf> = Vec::new();
    collect(&folder, 0, 3, &mut files);
    if files.is_empty() {
        return Err("não achei áudio nesta pasta".into());
    }
    let mut by_dir: BTreeMap<PathBuf, Vec<(PathBuf, f64)>> = BTreeMap::new();
    for f in &files {
        let dur = meta::probe(f).map(|m| m.duration).unwrap_or_else(|| crate::audio::duration(f).unwrap_or(0.0));
        if dur <= 0.01 {
            continue;
        }
        let dir = f.parent().unwrap_or(&folder).to_path_buf();
        by_dir.entry(dir).or_default().push((f.clone(), dur));
    }
    if by_dir.is_empty() {
        return Err("os arquivos de áudio não têm duração legível".into());
    }
    let (base, chosen) = pick_group(&folder, &by_dir);
    let mut chosen = chosen;
    chosen.sort_by(|a, b| {
        let ka = (order_of(&a.0), a.0.to_string_lossy().to_lowercase());
        let kb = (order_of(&b.0), b.0.to_string_lossy().to_lowercase());
        ka.cmp(&kb)
    });

    let mut bpm = 120.0f64;
    let mut sig = (4u32, 4u32);
    let mut markers: Vec<Marker> = Vec::new();
    let mut tempo_note = String::new();
    let mut score_bars = None;
    let mut midi = None;

    if let Some((score, path)) = find_score(&folder) {
        if let Some(b) = score["bpm"].as_f64().filter(|b| *b > 0.0) {
            bpm = b;
            tempo_note = "partitura".into();
        }
        if let Some(bars) = score["bars"].as_f64().filter(|b| *b > 0.0) {
            score_bars = Some(bars);
        }
        if let Some(sections) = score["sections"].as_array() {
            let spb = 60.0 / bpm * sig.0 as f64 * 4.0 / sig.1 as f64;
            for s in sections {
                let Some(start) = s["start"].as_f64() else { continue };
                let name = s["name"].as_str().unwrap_or("seção").to_string();
                let time = ((start - 1.0).max(0.0)) * spb;
                markers.push(Marker { time, name: pretty_section(&name), color: "#86C6E3".into(), kind: "section".into() });
            }
        }
        if let Some(key) = score["key"].as_str() {
            tempo_note = if tempo_note.is_empty() { key.into() } else { format!("{tempo_note} · {key}") };
        }
        let _ = path;
    }

    if let Some((m, _)) = find_midi(&folder) {
        if !m.tempos.is_empty() {
            let b = m.bpm();
            if bpm == 120.0 || tempo_note.is_empty() {
                bpm = b;
                tempo_note = "MIDI".into();
            }
            sig = m.time_sig();
            for (t, name) in m.markers_seconds() {
                if name.is_empty() {
                    continue;
                }
                if !markers.iter().any(|x| (x.time - t).abs() < 0.05 && x.name == name) {
                    markers.push(Marker { time: t, name, color: "#9BD3EA".into(), kind: "section".into() });
                }
            }
        }
        midi = Some(m);
    }
    if bpm <= 0.0 {
        bpm = 120.0;
    }

    let mut session = Session::new(&folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "sessão".into()), bpm);
    session.time_sig_num = sig.0;
    session.time_sig_den = sig.1;
    session.base = base.to_string_lossy().replace('\\', "/");
    session.source_folder = folder.to_string_lossy().replace('\\', "/");
    session.markers = markers;
    let colors = ["#D98B5F", "#9BD3EA", "#C9A6E8", "#7FB77E", "#E9C46A", "#E08D9C", "#7AA6C2", "#B5C99A", "#D4A373", "#A3B18A", "#9DB4FF", "#E6B8A2", "#B8B8D1", "#C7B8A1", "#8FB3B3"];
    for (i, (file, dur)) in chosen.iter().enumerate() {
        let raw = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| format!("faixa {}", i + 1));
        let name = pretty_track(&raw);
        let rel = file.strip_prefix(&base).unwrap_or(file);
        let source = rel.to_string_lossy().replace('\\', "/");
        let mut track = Track { name, color: colors[i % colors.len()].into(), ..Default::default() };
        track.clips.push(Clip::new(&raw, &source, 0.0, *dur));
        session.tracks.push(track);
    }
    session.normalize();
    if let Some(bars) = score_bars {
        // The score's last bar is the intended song end even if a stem has a
        // little tail; keep the clips intact but let the default loop match.
        session.loop_start = 0.0;
        session.loop_end = (bars * session.sec_per_bar()).max(0.01);
    }
    let end = session.end_time();
    if session.loop_end <= 0.0 {
        session.loop_start = 0.0;
        session.loop_end = end;
    }
    let note = format!(
        "{} {} · {} BPM{} · {}",
        chosen.len(),
        if chosen.len() == 1 { "faixa" } else { "faixas" },
        if bpm.fract() < 0.01 { format!("{bpm:.0}") } else { format!("{bpm:.2}") },
        if tempo_note.is_empty() { String::new() } else { format!(" ({tempo_note})") },
        if session.markers.len() > 0 { format!("{} marcadores", session.markers.len()) } else { "sem marcadores".into() }
    );
    Ok(Imported { session, base, folder, note, midi, score_bars })
}

fn collect(dir: &Path, depth: usize, max: usize, out: &mut Vec<PathBuf>) {
    if depth > max {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if matches!(name.to_ascii_lowercase().as_str(), "node_modules" | "target" | "waveforms" | "__macosx") {
                continue;
            }
            collect(&p, depth + 1, max, out);
        } else if ft.is_file() && is_audio(&p) && !name.ends_with(".tpk") {
            out.push(p);
        }
    }
}

fn pick_group<'a>(root: &Path, by_dir: &'a BTreeMap<PathBuf, Vec<(PathBuf, f64)>>) -> (PathBuf, Vec<(PathBuf, f64)>) {
    let mut best: Option<(i64, PathBuf, Vec<(PathBuf, f64)>)> = None;
    for (dir, files) in by_dir {
        if files.is_empty() {
            continue;
        }
        let max = files.iter().map(|(_, d)| *d).fold(0.0, f64::max);
        let tol = (max * 0.002).max(0.05);
        let coherent = files.iter().filter(|(_, d)| (d - max).abs() <= tol).count();
        let mut score = (coherent as i64) * 100 + files.len() as i64;
        let name = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(name.as_str(), "stems" | "stem" | "tracks" | "multitrack" | "multitracks" | "audio" | "audio files") {
            score += 180;
        }
        if matches!(name.as_str(), "out" | "export" | "exports" | "bounce" | "bounces" | "mix" | "mixes" | "master" | "masters" | "preview") {
            score -= 120;
        }
        if *dir == root {
            score += 20;
        }
        let better = match &best {
            None => true,
            Some((s, _, _)) => score > *s,
        };
        if better {
            best = Some((score, dir.clone(), files.clone()));
        }
    }
    best.map(|(_, p, f)| (p, f)).unwrap_or_else(|| (root.to_path_buf(), Vec::new()))
}

fn find_score(root: &Path) -> Option<(Value, PathBuf)> {
    let mut dirs = vec![root.to_path_buf(), root.join("score"), root.join("scores"), root.join("partitura")];
    if let Some(parent) = root.parent() {
        dirs.push(parent.to_path_buf());
        dirs.push(parent.join("score"));
        dirs.push(parent.join("scores"));
        dirs.push(parent.join("partitura"));
    }
    let mut found: Vec<(u64, Value, PathBuf)> = Vec::new();
    dirs.dedup();
    for dir in dirs.drain(..) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                let Ok(text) = std::fs::read(&p) else { continue };
                if text.len() > 8 << 20 {
                    continue;
                }
                let Ok(v) = serde_json::from_slice::<Value>(&text) else { continue };
                if v["bpm"].as_f64().is_some() && v["sections"].as_array().is_some() {
                    let bars = v["bars"].as_u64().unwrap_or(0);
                    let sections = v["sections"].as_array().map(|a| a.len()).unwrap_or(0) as u64;
                    found.push((bars * 10 + sections, v, p));
                }
            }
        }
    }
    found.sort_by_key(|(s, _, _)| *s);
    found.pop().map(|(_, v, p)| (v, p))
}

fn find_midi(root: &Path) -> Option<(Midi, PathBuf)> {
    let mut cands: Vec<PathBuf> = Vec::new();
    let mut dirs = vec![root.to_path_buf(), root.join("midi"), root.join("MIDI"), root.join("mid"), root.join("score")];
    if let Some(parent) = root.parent() {
        dirs.push(parent.to_path_buf());
        dirs.push(parent.join("midi"));
        dirs.push(parent.join("MIDI"));
        dirs.push(parent.join("mid"));
        dirs.push(parent.join("score"));
    }
    dirs.dedup();
    for dir in dirs.drain(..) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && is_midi(&p) {
                cands.push(p);
            }
        }
    }
    cands.sort();
    let mut best: Option<(usize, Midi, PathBuf)> = None;
    for p in cands {
        let Ok(m) = Midi::read(&p) else { continue };
        let score = m.tracks.iter().map(|t| t.notes.len()).sum::<usize>() + if m.tempos.len() > 1 { 10 } else { 0 };
        if best.as_ref().map(|(s, _, _)| score > *s).unwrap_or(true) {
            best = Some((score, m, p));
        }
    }
    best.map(|(_, m, p)| (m, p))
}

fn order_of(p: &Path) -> u8 {
    let n = p.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let key = n.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-' || c == ' ');
    match key {
        "drums" | "drum" | "bateria" => 0,
        "sub808" | "808" | "sub" => 1,
        "bass" | "baixo" | "bassdi" => 2,
        "sample" | "loop" => 3,
        "perc" | "percussion" | "percussao" => 4,
        "timp" | "timpani" | "timpanos" => 5,
        "lead" | "melody" | "melodia" => 6,
        "vln2" | "violin" | "violins" | "violinos" => 7,
        "vln1" | "violino" => 8,
        "viola" | "violas" => 9,
        "cello" | "cellos" => 10,
        "brass" | "metais" => 11,
        "winds" | "woodwinds" | "madeiras" => 12,
        "fx" | "sfx" | "efeitos" => 13,
        _ => 50,
    }
}

fn pretty_track(raw: &str) -> String {
    let key = raw.trim().to_ascii_lowercase();
    let key = key.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-' || c == ' ');
    match key {
        "vln1" => "violino 1",
        "vln2" | "violin" | "violins" => "violinos",
        "viola" | "violas" => "violas",
        "cello" | "cellos" => "cellos",
        "bass" | "baixo" => "baixo",
        "sub808" | "808" => "808",
        "drums" | "drum" | "bateria" => "bateria",
        "perc" | "percussion" => "percussão",
        "timp" | "timpani" => "tímpanos",
        "brass" => "metais",
        "winds" | "woodwinds" => "madeiras",
        "lead" | "melody" => "melodia",
        "sample" | "loop" => "sample",
        "fx" | "sfx" => "efeitos",
        _ => return raw.replace('_', " ").replace('-', " "),
    }
    .into()
}

fn pretty_section(s: &str) -> String {
    match s.to_ascii_lowercase().as_str() {
        "intro" => "intro",
        "verse" => "verso",
        "chorus" => "refrão",
        "break" => "break",
        "post" => "pós-refrão",
        "tag" | "outro" => "tag",
        _ => s,
    }
    .into()
}

/// Resolve a session's `base` against the folder that holds the `.taudio`.
pub fn base_dir(session: &Session, session_file: Option<&Path>) -> PathBuf {
    if session.base.is_empty() {
        return session_file.and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    }
    let b = PathBuf::from(&session.base);
    if b.is_absolute() {
        b
    } else {
        session_file.and_then(|p| p.parent().map(|x| x.join(&b))).unwrap_or(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(seconds: f32) -> Vec<u8> {
        let rate = 48000u32;
        let frames = (rate as f32 * seconds) as u32;
        let data_len = frames * 4;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&vec![0u8; data_len as usize]);
        out
    }

    #[test]
    fn escolhe_a_pasta_de_stems_e_usa_a_partitura() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("stems")).unwrap();
        std::fs::create_dir_all(d.path().join("out")).unwrap();
        std::fs::create_dir_all(d.path().join("score")).unwrap();
        for n in ["drums", "bass", "vln2"] {
            std::fs::write(d.path().join(format!("stems/{n}.wav")), wav(1.0)).unwrap();
        }
        std::fs::write(d.path().join("out/master.wav"), wav(0.5)).unwrap();
        let score = serde_json::json!({
            "bpm": 130.0, "bars": 4,
            "sections": [{"name":"intro","start":1,"end":2},{"name":"chorus","start":3,"end":4}]
        });
        std::fs::write(d.path().join("score/s.json"), score.to_string()).unwrap();
        let q = import_folder(d.path()).unwrap();
        assert_eq!(q.base, std::fs::canonicalize(d.path().join("stems")).unwrap());
        assert_eq!(q.session.tracks.len(), 3);
        assert!((q.session.bpm - 130.0).abs() < 1e-6);
        assert_eq!(q.session.tracks[0].name, "bateria");
        assert_eq!(q.session.tracks[1].name, "baixo");
        assert_eq!(q.session.tracks[2].name, "violinos");
        assert_eq!(q.session.markers.len(), 2);
        assert!((q.session.markers[0].time - 0.0).abs() < 1e-9);
        assert!((q.session.markers[1].time - 2.0 * 4.0 * 60.0 / 130.0).abs() < 1e-9);
    }
}
