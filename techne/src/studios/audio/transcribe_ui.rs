//! "áudio → midi": pick a session clip (or an audio file), transcribe it on a
//! worker thread with `techne_core::daw::transcribe`, create (or update) a
//! track's `midi` notes and offer to export the result as a `.mid` file.
//!
//! The dialog is opened from the project bar of the audio studio. The heavy
//! work (decode, resample, YIN) runs off the UI thread and reports through an
//! `mpsc` channel polled in `poll()`, like the import and render jobs.

use super::*;
use std::path::PathBuf;
use techne_core::daw::transcribe::{self, TranscribeOptions, Transcription};

/// What the dialog hands to the app when a transcription finishes.
#[derive(Clone, Debug)]
pub(super) struct TranscribeResult {
    pub notes: Vec<daw::MidiNote>,
    pub source_label: String,
    pub export_stem: String,
    pub summary: String,
    pub bpm: f64,
    pub confidence: f64,
    /// First notes formatted for the preview list.
    pub preview: Vec<String>,
    /// Destination chosen when the job started: new MIDI track or selected track.
    pub new_track: bool,
}

pub(super) struct TranscribeUi {
    pub open: bool,
    /// `true` = use `file`; `false` = selected clip / selected track of the session.
    pub use_file: bool,
    pub file: Option<PathBuf>,
    pub new_track: bool,
    pub quantize: bool,
    pub grid_beats: f64,
    pub job: Option<Receiver<Result<TranscribeResult, String>>>,
    pub result: Option<TranscribeResult>,
    pub status: Option<String>,
}

impl TranscribeUi {
    pub(super) fn new() -> TranscribeUi {
        TranscribeUi {
            open: false,
            use_file: false,
            file: None,
            new_track: true,
            quantize: true,
            grid_beats: 0.25,
            job: None,
            result: None,
            status: None,
        }
    }
}

/// Resolved audio window to transcribe, already placed on the timeline.
struct Source {
    path: PathBuf,
    /// Seconds into the source file (the session clip's `offset`).
    offset: f64,
    /// Audible length in seconds (`None` = to the end of the file).
    length: Option<f64>,
    /// Timeline position of the audio start (the session clip's `start`).
    start_offset: f64,
    label: String,
    stem: String,
}

fn build_result(
    t: Transcription,
    source_label: String,
    stem: String,
    bpm: f64,
    new_track: bool,
) -> TranscribeResult {
    let summary = t.summary();
    let notes = t.midi_notes();
    let confidence = if t.notes.is_empty() {
        0.0
    } else {
        t.notes.iter().map(|n| n.confidence).sum::<f64>() / t.notes.len() as f64
    };
    let preview = t
        .notes
        .iter()
        .take(12)
        .map(|n| {
            format!(
                "{}  {:6.2}s → {:6.2}s  vel {}",
                n.name(),
                n.note.start,
                n.note.end(),
                n.note.velocity
            )
        })
        .collect();
    TranscribeResult {
        notes,
        source_label,
        export_stem: stem,
        summary,
        bpm,
        confidence,
        preview,
        new_track,
    }
}

fn grid_label(beats: f64) -> &'static str {
    if (beats - 1.0).abs() < 1e-6 {
        "1/4"
    } else if (beats - 0.5).abs() < 1e-6 {
        "1/8"
    } else if (beats - 0.25).abs() < 1e-6 {
        "1/16"
    } else if (beats - 0.125).abs() < 1e-6 {
        "1/32"
    } else {
        "?"
    }
}

impl Audio {
    /// Which clip / file the dialog would transcribe right now.
    fn transcribe_source(&self) -> Result<Source, String> {
        if self.transcribe.use_file {
            let path = self
                .transcribe
                .file
                .clone()
                .ok_or_else(|| "escolha um arquivo de áudio primeiro".to_string())?;
            if !path.is_file() {
                return Err(format!("arquivo não encontrado: {}", path.display()));
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "audio".into());
            return Ok(Source {
                path,
                offset: 0.0,
                length: None,
                start_offset: 0.0,
                label: stem.clone(),
                stem: techne_core::techne::slug(&stem),
            });
        }
        let Some(sess) = &self.session else {
            return Err("nenhuma sessão aberta — escolha «arquivo…» ou abra uma sessão".into());
        };
        // The selected clip wins; otherwise the first audible clip of the selected track.
        let mut picked: Option<(usize, usize)> = None;
        if let Some((t, c)) = self.selected_clip {
            if sess
                .tracks
                .get(t)
                .and_then(|tr| tr.clips.get(c))
                .is_some_and(|cl| !cl.mute && cl.length > 0.0)
            {
                picked = Some((t, c));
            }
        }
        if picked.is_none() {
            if let Some(tr) = sess.tracks.get(self.selected_track) {
                if let Some(ci) = tr.clips.iter().position(|c| !c.mute && c.length > 0.0) {
                    picked = Some((self.selected_track, ci));
                }
            }
        }
        let Some((ti, ci)) = picked else {
            return Err("selecione um clipe de áudio (ou uma faixa com clipe) na sessão".into());
        };
        let track = &sess.tracks[ti];
        let clip = &track.clips[ci];
        let path = self.abs_source(&clip.source);
        if !path.is_file() {
            return Err(format!("fonte do clipe não encontrada: {}", path.display()));
        }
        let clip_name = if clip.name.trim().is_empty() {
            clip.source.clone()
        } else {
            clip.name.clone()
        };
        let label = format!("{} · {}", track.name, clip_name);
        let stem = techne_core::techne::slug(&clip_name);
        let stem = if stem.is_empty() {
            "audio".into()
        } else {
            stem
        };
        Ok(Source {
            path,
            offset: clip.offset.max(0.0),
            length: if clip.length > 0.0 {
                Some(clip.length)
            } else {
                None
            },
            start_offset: clip.start.max(0.0),
            label,
            stem,
        })
    }

    fn start_transcribe(&mut self) {
        if self.transcribe.job.is_some() {
            return;
        }
        let src = match self.transcribe_source() {
            Ok(s) => s,
            Err(e) => {
                self.status = Some(e.clone());
                self.transcribe.status = Some(e);
                return;
            }
        };
        let bpm = self
            .session
            .as_ref()
            .map(|s| s.bpm)
            .filter(|b| b.is_finite() && *b > 0.0)
            .unwrap_or(120.0);
        let opts = TranscribeOptions {
            bpm,
            quantize: self.transcribe.quantize,
            grid_beats: self.transcribe.grid_beats,
            start_offset: src.start_offset,
            ..Default::default()
        };
        let new_track = self.transcribe.new_track
            || self.session.as_ref().map_or(true, |s| s.tracks.is_empty());
        self.transcribe.result = None;
        self.transcribe.status = None;
        self.status = Some(format!("Transcrevendo {} para MIDI…", src.label));
        let (tx, rx) = mpsc::channel();
        self.transcribe.job = Some(rx);
        let label = src.label.clone();
        let stem = src.stem.clone();
        let path = src.path.clone();
        let offset = src.offset;
        let length = src.length;
        std::thread::spawn(move || {
            let r = transcribe::transcribe_file_window(&path, offset, length, &opts)
                .map(|t| build_result(t, label, stem, bpm, new_track));
            let _ = tx.send(r);
        });
    }

    /// Put the transcribed notes on a new MIDI track (or replace the selected
    /// track's notes). Returns a description of the destination.
    pub(super) fn apply_transcription(&mut self, res: &TranscribeResult) -> String {
        if self.session.is_none() {
            let mut s = Session::new("sessão", res.bpm.clamp(20.0, 300.0));
            s.sample_rate = 48000;
            self.session = Some(s);
            self.session_path = None;
            self.invalidate(true);
        }
        self.push_undo();
        let mut dest = String::new();
        let mut created = false;
        if let Some(sess) = self.session.as_mut() {
            let idx = if res.new_track || sess.tracks.is_empty() {
                let mut track = daw::Track {
                    name: format!("midi · {}", res.source_label),
                    color: "#D98B5F".into(),
                    ..Default::default()
                };
                track.midi = res.notes.clone();
                sess.tracks.push(track);
                created = true;
                sess.tracks.len() - 1
            } else {
                let i = self.selected_track.min(sess.tracks.len() - 1);
                sess.tracks[i].midi = res.notes.clone();
                i
            };
            self.selected_track = idx;
            if created {
                self.selected_clip = None;
            }
            sess.normalize();
            dest = format!("faixa «{}»", sess.tracks[idx].name);
        }
        self.dirty = true;
        self.invalidate(true);
        dest
    }

    /// Poll the transcription worker (called from `Audio::poll`).
    pub(super) fn poll_transcribe(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.transcribe.job else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(res)) => {
                self.transcribe.job = None;
                let n = res.notes.len();
                if n == 0 {
                    let msg = format!("Nenhuma nota detectada em «{}» — o transcritor é monofônico (voz ou instrumento solo, acima de ~47 Hz).", res.source_label);
                    self.status = Some(msg.clone());
                    self.transcribe.status = Some(msg);
                    self.transcribe.result = Some(res);
                    return;
                }
                let dest = self.apply_transcription(&res);
                let msg = format!("{n} nota(s) transcritas → {dest}. Exporte o .mid abaixo; para tocar, escolha um instrumento na aba plugins.");
                self.status = Some(format!("{n} nota(s) transcritas → {dest}"));
                self.transcribe.status = Some(msg);
                self.transcribe.result = Some(res);
            }
            Ok(Err(e)) => {
                self.transcribe.job = None;
                self.status = Some(format!("transcrição falhou: {e}"));
                self.transcribe.status = Some(e);
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.transcribe.job = None;
                let msg = "a transcrição parou sem resposta".to_string();
                self.status = Some(msg.clone());
                self.transcribe.status = Some(msg);
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }

    /// The "áudio → midi" dialog, drawn as a floating window like the export one.
    pub(super) fn transcribe_window(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.transcribe.open {
            return;
        }
        let mut open = self.transcribe.open;
        let mut start = false;
        let mut pick_file = false;
        let mut export = false;
        let has_session = self.session.is_some();
        if !has_session {
            self.transcribe.use_file = true;
        }
        let source_desc = if self.transcribe.use_file {
            match &self.transcribe.file {
                Some(f) => f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| f.display().to_string()),
                None => "nenhum arquivo escolhido".into(),
            }
        } else {
            match self.transcribe_source() {
                Ok(s) => s.label,
                Err(e) => e,
            }
        };
        let bpm = self
            .session
            .as_ref()
            .map(|s| s.bpm)
            .filter(|b| b.is_finite() && *b > 0.0)
            .unwrap_or(120.0);
        let has_track = self.session.as_ref().is_some_and(|s| !s.tracks.is_empty());

        egui::Window::new(egui::RichText::new("áudio → midi").font(crate::kit::bold(15.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Transcreve UMA voz (canto, instrumento solo, linha de baixo) para notas MIDI. Acordes e mixes polifônicos não são separados.").size(10.5).color(p.faint));
                ui.add_space(8.0);
                crate::kit::section(ui, "fonte", p);
                let mut use_file = self.transcribe.use_file;
                ui.add_enabled_ui(has_session, |ui| {
                    ui.radio_value(&mut use_file, false, format!("sessão: {source_desc}"));
                });
                if !has_session {
                    ui.label(egui::RichText::new("Abra uma sessão para transcrever um clipe da timeline.").size(10.0).color(p.faint));
                }
                ui.horizontal(|ui| {
                    ui.radio_value(&mut use_file, true, "arquivo…");
                    if crate::kit::button(ui, Some(crate::icons::FOLDER_OPEN), "escolher", p).clicked() {
                        pick_file = true;
                    }
                    if self.transcribe.file.is_some() {
                        ui.label(egui::RichText::new(source_desc.as_str()).size(10.0).color(p.faint));
                    }
                });
                self.transcribe.use_file = use_file;

                ui.add_space(6.0);
                crate::kit::section(ui, "opções", p);
                ui.checkbox(&mut self.transcribe.quantize, "quantizar na grade");
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(self.transcribe.quantize, |ui| {
                        egui::ComboBox::from_id_salt("transcribe-grid").width(56.0).selected_text(grid_label(self.transcribe.grid_beats)).show_ui(ui, |ui| {
                            for (b, label) in [(1.0f64, "1/4"), (0.5, "1/8"), (0.25, "1/16"), (0.125, "1/32")] {
                                if ui.selectable_label((self.transcribe.grid_beats - b).abs() < 1e-6, label).clicked() {
                                    self.transcribe.grid_beats = b;
                                }
                            }
                        });
                        let step_ms = self.transcribe.grid_beats * 60.0 / bpm * 1000.0;
                        ui.label(egui::RichText::new(format!("{bpm:.1} BPM · passo {step_ms:.0} ms")).size(10.0).color(p.faint));
                    });
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.transcribe.new_track, true, "nova faixa MIDI");
                    ui.add_enabled_ui(has_track, |ui| {
                        ui.radio_value(&mut self.transcribe.new_track, false, "substituir notas da faixa selecionada");
                    });
                });
                ui.label(egui::RichText::new("silêncio abaixo de −45 dBFS é ignorado; o resultado é monofônico e a velocity vem do nível (−40 dB → 32 … −4 dB → 127).").size(9.5).color(p.faint));

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if self.transcribe.job.is_some() {
                        ui.spinner();
                        ui.label(egui::RichText::new("analisando o áudio…").size(11.0).color(p.accent_strong));
                    } else {
                        if crate::kit::primary(ui, "transcrever", p).clicked() {
                            start = true;
                        }
                        if let Some(res) = &self.transcribe.result {
                            if !res.notes.is_empty() && crate::kit::button(ui, Some(crate::icons::DOWNLOAD), "exportar .mid", p).clicked() {
                                export = true;
                            }
                        }
                    }
                });

                if let Some(res) = &self.transcribe.result {
                    ui.add_space(8.0);
                    crate::kit::section(ui, "resultado", p);
                    ui.label(egui::RichText::new(&res.summary).size(11.5).color(p.text));
                    ui.label(egui::RichText::new(format!("fonte: {} · confiança média {:.0}%", res.source_label, res.confidence * 100.0)).size(10.0).color(p.faint));
                    if !res.preview.is_empty() {
                        egui::ScrollArea::vertical().id_salt("transcribe-preview").max_height(150.0).show(ui, |ui| {
                            for line in &res.preview {
                                ui.label(egui::RichText::new(line).monospace().size(10.0).color(p.muted));
                            }
                            if res.notes.len() > res.preview.len() {
                                ui.label(egui::RichText::new(format!("… e mais {} nota(s)", res.notes.len() - res.preview.len())).size(10.0).color(p.faint));
                            }
                        });
                    }
                }
                if let Some(st) = &self.transcribe.status {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(st).size(10.5).color(p.muted));
                }
            });

        self.transcribe.open = open;

        if pick_file {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Áudio",
                    &[
                        "wav", "aif", "aiff", "flac", "mp3", "m4a", "ogg", "opus", "aac",
                    ],
                )
                .set_title("Escolher áudio para transcrever")
                .pick_file()
            {
                self.transcribe.file = Some(path);
                self.transcribe.use_file = true;
            }
        }
        if export {
            if let Some((notes, stem, bpm, label)) = self
                .transcribe
                .result
                .as_ref()
                .filter(|r| !r.notes.is_empty())
                .map(|r| {
                    (
                        r.notes.clone(),
                        r.export_stem.clone(),
                        r.bpm,
                        r.source_label.clone(),
                    )
                })
            {
                let dir = if !self.project_folder.as_os_str().is_empty() {
                    self.project_folder.clone()
                } else if !self.base.as_os_str().is_empty() {
                    self.base.clone()
                } else {
                    PathBuf::from(".")
                };
                let file_name = format!(
                    "{}.mid",
                    if stem.is_empty() {
                        "transcricao"
                    } else {
                        stem.as_str()
                    }
                );
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("MIDI", &["mid"])
                    .set_directory(&dir)
                    .set_file_name(&file_name)
                    .save_file()
                {
                    let track_name = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "transcrição".into());
                    match daw::midi::write(&path, &notes, bpm, 480, &track_name) {
                        Ok(()) => {
                            let msg = format!(
                                "MIDI exportado: {} ({} notas de {})",
                                path.display(),
                                notes.len(),
                                label
                            );
                            self.status = Some(msg.clone());
                            self.transcribe.status = Some(msg);
                        }
                        Err(e) => {
                            self.status = Some(format!("não consegui exportar o .mid: {e}"));
                            self.transcribe.status = Some(e);
                        }
                    }
                }
            }
        }
        if start {
            if self.transcribe.use_file && self.transcribe.file.is_none() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Áudio",
                        &[
                            "wav", "aif", "aiff", "flac", "mp3", "m4a", "ogg", "opus", "aac",
                        ],
                    )
                    .set_title("Escolher áudio para transcrever")
                    .pick_file()
                {
                    self.transcribe.file = Some(path);
                    self.transcribe.use_file = true;
                    self.start_transcribe();
                }
            } else {
                self.start_transcribe();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use techne_core::daw::{Clip, Track};

    fn synth_wav(mono: &[f32], rate: u32, channels: u16) -> Vec<u8> {
        let block = channels * 2;
        let data_len = (mono.len() * block as usize) as u32;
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
        out.extend_from_slice(&16u16.to_le_bytes());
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
    fn aplica_notas_numa_faixa_nova_e_depois_na_faixa_selecionada() {
        let mut a = Audio::default();
        let res = TranscribeResult {
            notes: vec![
                daw::MidiNote {
                    start: 0.5,
                    duration: 0.25,
                    key: 69,
                    velocity: 100,
                },
                daw::MidiNote {
                    start: 0.75,
                    duration: 0.25,
                    key: 60,
                    velocity: 90,
                },
            ],
            source_label: "voz · take 1".into(),
            export_stem: "voz".into(),
            summary: "2 nota(s)".into(),
            bpm: 120.0,
            confidence: 0.95,
            preview: vec![],
            new_track: true,
        };
        let dest = a.apply_transcription(&res);
        assert!(dest.contains("midi · voz · take 1"), "{dest}");
        let s = a.session.as_ref().expect("sessão criada");
        assert_eq!(s.tracks.len(), 1);
        assert_eq!(s.tracks[0].midi.len(), 2);
        assert_eq!(s.tracks[0].midi[0].key, 69);
        assert_eq!(a.selected_track, 0);
        assert!(a.dirty);
        // Já existindo sessão com uma faixa, "substituir" troca as notas da faixa selecionada.
        a.session.as_mut().unwrap().tracks.push(Track {
            name: "baixo".into(),
            midi: vec![daw::MidiNote {
                start: 0.0,
                duration: 1.0,
                key: 36,
                velocity: 80,
            }],
            ..Default::default()
        });
        a.selected_track = 1;
        let mut res2 = res.clone();
        res2.new_track = false;
        res2.notes = vec![daw::MidiNote {
            start: 1.0,
            duration: 0.5,
            key: 40,
            velocity: 77,
        }];
        let dest = a.apply_transcription(&res2);
        assert!(dest.contains("baixo"), "{dest}");
        let s = a.session.as_ref().unwrap();
        assert_eq!(s.tracks.len(), 2, "não criou faixa extra");
        assert_eq!(s.tracks[1].midi.len(), 1);
        assert_eq!(s.tracks[1].midi[0].key, 40);
        assert_eq!(s.tracks[0].midi.len(), 2, "a outra faixa ficou intacta");
        // desfazer volta ao estado anterior
        a.undo();
        assert_eq!(a.session.as_ref().unwrap().tracks[1].midi[0].key, 36);
    }

    #[test]
    fn resolve_o_clipe_selecionado_da_sessao() {
        let dir = tempfile::tempdir().unwrap();
        let rate = 48_000u32;
        let mut mono: Vec<f32> = (0..rate / 2)
            .map(|i| 0.4 * (std::f64::consts::TAU * 440.0 * i as f64 / rate as f64).sin() as f32)
            .collect();
        mono.extend((0..rate / 2).map(|i| {
            0.4 * (std::f64::consts::TAU * 261.625565 * i as f64 / rate as f64).sin() as f32
        }));
        std::fs::write(dir.path().join("voz.wav"), synth_wav(&mono, rate, 1)).unwrap();
        let mut a = Audio::default();
        a.base = dir.path().to_path_buf();
        a.session = Some(Session::new("teste", 120.0));
        a.session.as_mut().unwrap().tracks.push(Track {
            name: "voz".into(),
            clips: vec![Clip::new("take", "voz.wav", 1.0, 0.5)],
            ..Default::default()
        });
        a.selected_clip = Some((0, 0));
        let src = a.transcribe_source().unwrap();
        assert_eq!(src.offset, 0.0);
        assert_eq!(src.length, Some(0.5));
        assert_eq!(src.start_offset, 1.0);
        assert!(src.label.contains("voz"), "{}", src.label);
        // sem clipe selecionado, cai no primeiro clipe da faixa selecionada
        a.selected_clip = None;
        let src = a.transcribe_source().unwrap();
        assert_eq!(src.path, dir.path().join("voz.wav"));
        // faixa sem clipes: erro explicativo
        a.session.as_mut().unwrap().tracks.push(Track {
            name: "vazia".into(),
            ..Default::default()
        });
        a.selected_track = 1;
        let err = a.transcribe_source().err().unwrap();
        assert!(err.contains("selecione"), "{err}");
        // arquivo escolhido à mão
        a.transcribe.use_file = true;
        a.transcribe.file = Some(dir.path().join("voz.wav"));
        let src = a.transcribe_source().unwrap();
        assert_eq!(src.offset, 0.0);
        assert_eq!(src.length, None);
        assert_eq!(src.start_offset, 0.0);
    }
}
