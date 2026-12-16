//! Standard MIDI Files, read for the two things a stem session needs:
//! the tempo/meter map and the names the arranger left at the bar lines.
//! The notes are kept too, so a MIDI file can be shown as a reference
//! track without being silently discarded.
//!
//! Reaper and FL Studio both derive the project grid from these events;
//! techne does the same, then keeps audio positions in seconds so moving
//! the tempo never moves a recorded stem.

use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Midi {
    pub format: u16,
    pub ppq: u16,
    pub tracks: Vec<MidiTrack>,
    pub tempos: Vec<Tempo>,
    pub time_sigs: Vec<TimeSig>,
    pub markers: Vec<MidiMarker>,
    pub length_secs: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tempo {
    pub tick: u64,
    pub us_per_beat: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeSig {
    pub tick: u64,
    /// Numerator as written (4 for 4/4).
    pub numerator: u8,
    /// Denominator as a power of two (2 means 4).
    pub denominator_pow: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MidiMarker {
    pub tick: u64,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct MidiTrack {
    pub name: String,
    pub channel: u8,
    pub program: Option<u8>,
    pub notes: Vec<Note>,
    pub markers: Vec<MidiMarker>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub tick: u64,
    pub duration: u64,
    pub key: u8,
    pub velocity: u8,
    pub channel: u8,
}

impl Midi {
    pub fn read(path: &Path) -> Result<Midi, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        parse(&bytes)
    }

    pub fn bpm(&self) -> f64 {
        match self.tempos.first() {
            Some(t) if t.us_per_beat > 0 => 60_000_000.0 / t.us_per_beat as f64,
            _ => 120.0,
        }
    }

    pub fn bpm_at(&self, tick: u64) -> f64 {
        let mut us = 500_000u32;
        for t in &self.tempos {
            if t.tick > tick {
                break;
            }
            us = t.us_per_beat.max(1);
        }
        60_000_000.0 / us as f64
    }

    pub fn time_sig(&self) -> (u32, u32) {
        match self.time_sigs.first() {
            Some(t) => (t.numerator.max(1) as u32, 1u32 << t.denominator_pow.min(6)),
            None => (4, 4),
        }
    }

    /// Seconds at a tick, using the tempo map (120 BPM before the first
    /// tempo event, the MIDI default).
    pub fn seconds_at(&self, tick: u64) -> f64 {
        let mut secs = 0.0f64;
        let mut last = 0u64;
        let mut us = 500_000u32;
        for t in &self.tempos {
            if t.tick > tick {
                break;
            }
            if t.tick > last {
                secs += (t.tick - last) as f64 * us as f64 / self.ppq.max(1) as f64 / 1_000_000.0;
                last = t.tick;
            }
            us = t.us_per_beat.max(1);
        }
        secs + (tick.saturating_sub(last)) as f64 * us as f64 / self.ppq.max(1) as f64 / 1_000_000.0
    }

    pub fn note_seconds(&self, note: &Note) -> (f64, f64) {
        let a = self.seconds_at(note.tick);
        let b = self.seconds_at(note.tick + note.duration);
        (a, (b - a).max(0.0))
    }

    /// All notes as absolute seconds, ready for an instrument track.
    pub fn session_notes(&self) -> Vec<crate::daw::session::MidiNote> {
        let mut out = Vec::new();
        for track in &self.tracks {
            for n in &track.notes {
                let (start, duration) = self.note_seconds(n);
                out.push(crate::daw::session::MidiNote {
                    start,
                    duration: duration.max(0.001),
                    key: n.key.min(127),
                    velocity: n.velocity.clamp(1, 127),
                });
            }
        }
        out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    pub fn markers_seconds(&self) -> Vec<(f64, String)> {
        let mut out: Vec<(f64, String)> = self.markers.iter().map(|m| (self.seconds_at(m.tick), m.name.clone())).collect();
        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        out
    }
}

/// Encode notes (absolute seconds) as a Standard MIDI File: format 1, two
/// tracks — the tempo/meter track and one note track on channel 0 — with
/// PPQ ticks per quarter. Note starts and lengths are rounded to ticks.
pub fn encode_smf(notes: &[crate::daw::session::MidiNote], bpm: f64, ppq: u16, name: &str) -> Vec<u8> {
    let ppq = ppq.max(1);
    let bpm = if bpm.is_finite() && bpm > 0.0 { bpm } else { 120.0 };
    let us_per_beat = (60_000_000.0 / bpm).round().clamp(1.0, 4_294_967_295.0) as u32;
    let ticks_per_sec = bpm / 60.0 * ppq as f64;
    let tick_of = |sec: f64| -> u64 { (sec.max(0.0) * ticks_per_sec).round().max(0.0) as u64 };

    let mut events: Vec<(u64, u8, [u8; 3])> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        let on = tick_of(n.start);
        let len = ((n.duration.max(0.0) * ticks_per_sec).round() as u64).max(1);
        let off = on + len;
        let key = n.key.min(127);
        let vel = n.velocity.clamp(1, 127);
        events.push((on, 1, [0x90, key, vel]));
        events.push((off, 0, [0x80, key, 0]));
    }
    // Offs before ons at the same tick so a repeated key retriggers cleanly.
    events.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

    let mut head = Vec::new();
    push_vlq(&mut head, 0);
    push_meta_text(&mut head, 0x03, name);
    push_vlq(&mut head, 0);
    head.extend_from_slice(&[0xFF, 0x51, 0x03, (us_per_beat >> 16) as u8, (us_per_beat >> 8) as u8, us_per_beat as u8]);
    push_vlq(&mut head, 0);
    head.extend_from_slice(&[0xFF, 0x58, 0x04, 4, 2, 24, 8]);
    push_vlq(&mut head, 0);
    head.extend_from_slice(&[0xFF, 0x2F, 0x00]);

    let mut body = Vec::new();
    push_vlq(&mut body, 0);
    push_meta_text(&mut body, 0x03, "notas");
    let mut at = 0u64;
    for (tick, _, ev) in &events {
        push_vlq(&mut body, tick.saturating_sub(at));
        body.extend_from_slice(ev);
        at = *tick;
    }
    push_vlq(&mut body, 0);
    body.extend_from_slice(&[0xFF, 0x2F, 0x00]);

    let mut out = Vec::with_capacity(14 + 8 + head.len() + 8 + body.len());
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&2u16.to_be_bytes());
    out.extend_from_slice(&ppq.to_be_bytes());
    for trk in [&head, &body] {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(trk.len() as u32).to_be_bytes());
        out.extend_from_slice(trk);
    }
    out
}

/// Write notes to a `.mid` file (see [`encode_smf`]).
pub fn write(path: &Path, notes: &[crate::daw::session::MidiNote], bpm: f64, ppq: u16, name: &str) -> Result<(), String> {
    let bytes = encode_smf(notes, bpm, ppq, name);
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn push_vlq(out: &mut Vec<u8>, mut v: u64) {
    let mut buf = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        buf.push(((v & 0x7F) as u8) | 0x80);
        v >>= 7;
    }
    buf.reverse();
    out.extend_from_slice(&buf);
}

fn push_meta_text(out: &mut Vec<u8>, kind: u8, text: &str) {
    let bytes = text.as_bytes();
    let take = bytes.len().min(127);
    out.extend_from_slice(&[0xFF, kind]);
    push_vlq(out, take as u64);
    out.extend_from_slice(&bytes[..take]);
}

pub fn parse(bytes: &[u8]) -> Result<Midi, String> {
    if bytes.len() < 14 || &bytes[0..4] != b"MThd" {
        return Err("não é um MIDI (MThd ausente)".into());
    }
    let hlen = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if hlen < 6 || bytes.len() < 8 + hlen {
        return Err("MThd curto".into());
    }
    let format = u16::from_be_bytes([bytes[8], bytes[9]]);
    let ntrks = u16::from_be_bytes([bytes[10], bytes[11]]) as usize;
    let division = u16::from_be_bytes([bytes[12], bytes[13]]);
    if division & 0x8000 != 0 {
        return Err("MIDI com divisão SMPTE não é suportado".into());
    }
    let ppq = division.max(1);
    let mut midi = Midi { format, ppq, ..Default::default() };
    let mut pos = 8 + hlen;
    let mut parsed_tracks = 0usize;
    while pos + 8 <= bytes.len() && parsed_tracks < ntrks.max(1) {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        let body = pos + 8;
        if body + len > bytes.len() {
            break;
        }
        if id == b"MTrk" {
            let track = parse_track(&bytes[body..body + len], &mut midi)?;
            midi.tracks.push(track);
            parsed_tracks += 1;
        }
        pos = body + len;
    }
    midi.tempos.sort_by_key(|t| t.tick);
    midi.time_sigs.sort_by_key(|t| t.tick);
    midi.markers.sort_by_key(|m| m.tick);
    // A tempo event at tick zero is the project tempo; keep the first one.
    if midi.tempos.is_empty() {
        midi.tempos.push(Tempo { tick: 0, us_per_beat: 500_000 });
    }
    midi.length_secs = midi
        .tracks
        .iter()
        .flat_map(|t| t.notes.iter().map(|n| n.tick + n.duration))
        .chain(midi.markers.iter().map(|m| m.tick))
        .max()
        .map(|tick| midi.seconds_at(tick))
        .unwrap_or(0.0);
    Ok(midi)
}

fn parse_track(d: &[u8], midi: &mut Midi) -> Result<MidiTrack, String> {
    let mut track = MidiTrack::default();
    let mut i = 0usize;
    let mut tick = 0u64;
    let mut running: Option<u8> = None;
    let mut active: Vec<((u8, u8), (u64, u8))> = Vec::new();
    while i < d.len() {
        let (delta, n) = vlq(d, i)?;
        i += n;
        tick += delta;
        if i >= d.len() {
            break;
        }
        let byte = d[i];
        let status;
        if byte & 0x80 != 0 {
            status = byte;
            i += 1;
            if status < 0xF0 {
                running = Some(status);
            }
        } else {
            let Some(r) = running else { return Err("MIDI com running status sem status".into()) };
            status = r;
        }
        if status == 0xFF {
            if i >= d.len() {
                break;
            }
            let kind = d[i];
            i += 1;
            let (len, n) = vlq(d, i)?;
            i += n;
            if i + len as usize > d.len() {
                break;
            }
            let data = &d[i..i + len as usize];
            match kind {
                0x03 => track.name = text(data),
                0x06 => {
                    let m = MidiMarker { tick, name: text(data) };
                    track.markers.push(m.clone());
                    midi.markers.push(m);
                }
                0x51 if data.len() >= 3 => {
                    let us = ((data[0] as u32) << 16) | ((data[1] as u32) << 8) | data[2] as u32;
                    midi.tempos.push(Tempo { tick, us_per_beat: us.max(1) });
                }
                0x58 if data.len() >= 2 => {
                    midi.time_sigs.push(TimeSig { tick, numerator: data[0], denominator_pow: data[1] });
                }
                0x2F => break,
                _ => {}
            }
            i += len as usize;
            running = None;
            continue;
        }
        if status == 0xF0 || status == 0xF7 {
            let (len, n) = vlq(d, i)?;
            i += n + len as usize;
            running = None;
            continue;
        }
        let kind = status & 0xF0;
        let channel = status & 0x0F;
        if track.channel == 0 && channel != 0 {
            track.channel = channel;
        }
        let need = match kind {
            0xC0 | 0xD0 => 1,
            _ => 2,
        };
        if i + need > d.len() {
            break;
        }
        let a = d[i];
        let b = if need > 1 { d[i + 1] } else { 0 };
        i += need;
        match kind {
            0x90 if b > 0 => {
                active.push(((channel, a), (tick, b)));
            }
            0x80 | 0x90 => {
                if let Some(pos) = active.iter().rposition(|((c, k), _)| *c == channel && *k == a) {
                    let ((_, key), (start, vel)) = active.remove(pos);
                    track.notes.push(Note { tick: start, duration: tick.saturating_sub(start), key, velocity: vel, channel });
                }
            }
            0xC0 => track.program = Some(a),
            _ => {}
        }
    }
    // Notes without an explicit off end at the last event.
    for ((channel, key), (start, vel)) in active {
        track.notes.push(Note { tick: start, duration: tick.saturating_sub(start).max(1), key, velocity: vel, channel });
    }
    track.notes.sort_by_key(|n| n.tick);
    if track.name.is_empty() {
        track.name = format!("MIDI {}", midi.tracks.len() + 1);
    }
    Ok(track)
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().to_string()
}

fn vlq(b: &[u8], mut i: usize) -> Result<(u64, usize), String> {
    let mut v = 0u64;
    let mut n = 0usize;
    loop {
        if i >= b.len() || n > 4 {
            return Err("VLQ inválido".into());
        }
        let c = b[i];
        v = (v << 7) | (c & 0x7F) as u64;
        i += 1;
        n += 1;
        if c & 0x80 == 0 {
            break;
        }
    }
    Ok((v, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vlq(mut v: u64) -> Vec<u8> {
        let mut out = vec![(v & 0x7F) as u8];
        v >>= 7;
        while v > 0 {
            out.push(((v & 0x7F) as u8) | 0x80);
            v >>= 7;
        }
        out.reverse();
        out
    }

    fn track(events: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(events.len() as u32).to_be_bytes());
        out.extend_from_slice(events);
        out
    }

    #[test]
    fn le_tempo_compasso_marcador_e_notas() {
        let us = 60_000_000u32 / 130;
        let mut ev = Vec::new();
        ev.extend_from_slice(&vlq(0));
        ev.extend_from_slice(&[0xFF, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
        ev.extend_from_slice(&vlq(0));
        ev.extend_from_slice(&[0xFF, 0x58, 0x04, 4, 2, 24, 8]);
        ev.extend_from_slice(&vlq(0));
        ev.extend_from_slice(&[0xFF, 0x06, 5]);
        ev.extend_from_slice(b"intro");
        ev.extend_from_slice(&vlq(0));
        ev.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        let mut notes = Vec::new();
        notes.extend_from_slice(&vlq(0));
        notes.extend_from_slice(&[0xC0, 0x00]);
        notes.extend_from_slice(&vlq(0));
        notes.extend_from_slice(&[0x90, 60, 100]);
        notes.extend_from_slice(&vlq(480));
        notes.extend_from_slice(&[0x80, 60, 0]);
        notes.extend_from_slice(&vlq(0));
        notes.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        let mut b = Vec::new();
        b.extend_from_slice(b"MThd");
        b.extend_from_slice(&6u32.to_be_bytes());
        b.extend_from_slice(&1u16.to_be_bytes());
        b.extend_from_slice(&2u16.to_be_bytes());
        b.extend_from_slice(&480u16.to_be_bytes());
        b.extend_from_slice(&track(&ev));
        b.extend_from_slice(&track(&notes));
        let m = parse(&b).unwrap();
        assert!((m.bpm() - 130.0).abs() < 0.01, "{}", m.bpm());
        assert_eq!(m.time_sig(), (4, 4));
        let markers = m.markers_seconds();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].1, "intro");
        assert_eq!(m.tracks[1].notes.len(), 1);
        assert_eq!(m.tracks[1].notes[0].key, 60);
        assert!((m.tracks[1].notes[0].duration as f64 - 480.0).abs() < 1e-9);
    }

    #[test]
    fn escreve_e_le_de_volta_um_midi_com_notas() {
        use crate::daw::session::MidiNote;
        let notes = vec![
            MidiNote { start: 0.0, duration: 0.5, key: 69, velocity: 100 },
            MidiNote { start: 0.5, duration: 0.25, key: 60, velocity: 80 },
            MidiNote { start: 1.0, duration: 1.5, key: 64, velocity: 127 },
        ];
        let bytes = encode_smf(&notes, 120.0, 480, "transcrição");
        assert_eq!(&bytes[0..4], b"MThd");
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("notas.mid");
        write(&path, &notes, 120.0, 480, "transcrição").unwrap();
        let m = Midi::read(&path).unwrap();
        assert_eq!(m.format, 1);
        assert_eq!(m.ppq, 480);
        assert!((m.bpm() - 120.0).abs() < 1e-6);
        assert_eq!(m.time_sig(), (4, 4));
        assert_eq!(m.tracks.len(), 2);
        let back = m.session_notes();
        assert_eq!(back.len(), 3);
        for (a, b) in notes.iter().zip(back.iter()) {
            assert!((a.start - b.start).abs() < 0.002, "{} vs {}", a.start, b.start);
            assert!((a.duration - b.duration).abs() < 0.002, "{} vs {}", a.duration, b.duration);
            assert_eq!(a.key, b.key);
            assert_eq!(a.velocity, b.velocity);
        }
        assert!((m.length_secs - 2.5).abs() < 0.005, "{}", m.length_secs);
    }

    #[test]
    fn midi_vazio_ou_com_notas_repetidas_ainda_volta_do_leitor() {
        use crate::daw::session::MidiNote;
        let bytes = encode_smf(&[], 90.0, 96, "vazio");
        let m = parse(&bytes).unwrap();
        assert!(m.tracks.iter().all(|t| t.notes.is_empty()));
        assert!((m.bpm() - 90.0).abs() < 0.01);
        // mesma nota duas vezes encostada: o note-off vem antes do note-on no mesmo tick
        let notes = vec![
            MidiNote { start: 0.0, duration: 1.0, key: 57, velocity: 90 },
            MidiNote { start: 1.0, duration: 0.5, key: 57, velocity: 70 },
        ];
        let m = parse(&encode_smf(&notes, 120.0, 480, "repetida")).unwrap();
        let back = m.session_notes();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].key, 57);
        assert_eq!(back[1].key, 57);
        assert!((back[1].start - 1.0).abs() < 0.002);
        assert!((back[1].duration - 0.5).abs() < 0.002);
    }
}
