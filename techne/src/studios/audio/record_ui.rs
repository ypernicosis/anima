//! Recording: ffmpeg captures the system input to a WAV in the vault; the
//! take lands in `Áudio/Gravações` and can be inserted in the session.

use super::*;
use eframe::egui;
use std::path::Path;
use std::time::Duration;

impl Audio {
    pub(super) fn record_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Gravar do microfone")
                .font(crate::kit::medium(17.0))
                .color(p.text),
        );
        ui.add_space(4.0);
        ui.label(egui::RichText::new("A gravação usa o ffmpeg e o dispositivo de entrada do sistema. No macOS, autorize o microfone\nem Ajustes do Sistema › Privacidade e Segurança quando o sistema perguntar.").size(12.0).color(p.muted));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("dispositivo").size(12.0).color(p.muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.device)
                    .desired_width(50.0)
                    .hint_text("0"),
            );
            ui.label(
                egui::RichText::new("índice do AVFoundation (0 é o padrão)")
                    .size(11.0)
                    .color(p.faint),
            );
        });
        ui.add_space(8.0);
        if self.record.is_some() {
            let elapsed = self
                .record
                .as_ref()
                .map(|r| r.started.elapsed().as_secs_f64())
                .unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "● gravando  {:02}:{:05.2}",
                        (elapsed / 60.0) as i64,
                        elapsed % 60.0
                    ))
                    .monospace()
                    .size(13.0)
                    .color(p.error),
                );
                if crate::kit::danger(ui, "parar a gravação", p).clicked() {
                    self.record_stop();
                }
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else if self.stop_job.is_some() {
            ui.label(
                egui::RichText::new("finalizando a gravação…")
                    .size(12.0)
                    .color(p.accent_strong),
            );
        } else if crate::kit::primary_icon(ui, crate::icons::MIC, "começar a gravar", p).clicked()
        {
            self.stop_playback(false);
            self.record_start(root);
        }
        ui.add_space(14.0);
        crate::kit::section(ui, "gravado recentemente", p);
        let recs: Vec<String> = self
            .files
            .iter()
            .filter(|m| m.path.contains("Gravações"))
            .map(|m| m.path.clone())
            .collect();
        if recs.is_empty() {
            ui.label(
                egui::RichText::new("nada gravado ainda")
                    .size(12.0)
                    .color(p.faint),
            );
        }
        for r in recs {
            let name = r.rsplit('/').next().unwrap_or(&r);
            ui.horizontal(|ui| {
                if ui.link(name).clicked() {
                    self.tab = Tab::Clip;
                    self.select(root, &r);
                }
                if self.session.is_some()
                    && crate::kit::quiet(ui, Some(crate::icons::PLUS), "inserir na sessão", p)
                        .clicked()
                {
                    self.add_audio_files(vec![root.join(&r)]);
                }
            });
        }
        if self.session.is_some() {
            ui.add_space(14.0);
            ui.label(egui::RichText::new("Uma gravação é um arquivo como outro qualquer: insira na sessão, corte e misture sem destruir o take.").size(10.5).color(p.faint));
        }
    }
}
