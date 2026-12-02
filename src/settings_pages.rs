//! Two pages of the settings: "Arquivos e links" (Obsidian's app.json keys
//! for new notes, attachments, links and deleted files) and "Atalhos" (the
//! commands' shortcuts, written to hotkeys.json as Obsidian does).

use crate::app::App;
use crate::commands::{self, COMMANDS};
use crate::config::VaultConfig;
use crate::icons;
use crate::kit;
use crate::theme::{self, Palette};
use crate::wallpaper as wall;
use eframe::egui::{self, KeyboardShortcut, Modifiers, RichText};
use serde_json::{json, Value};

fn choice(ui: &mut egui::Ui, id: &str, current: &str, options: &[(&str, &str)]) -> Option<String> {
    let mut out = None;
    let shown = options.iter().find(|o| o.0 == current).map(|o| o.1).unwrap_or(options[0].1);
    egui::ComboBox::from_id_salt(id).width(220.0).selected_text(shown).show_ui(ui, |ui| {
        for (k, l) in options {
            if ui.selectable_label(current == *k, *l).clicked() {
                out = Some(k.to_string());
            }
        }
    });
    out
}

pub fn files_page(ui: &mut egui::Ui, cfg: &VaultConfig, p: Palette) {
    let a = cfg.read("app.json");
    let s = |k: &str, d: &str| a[k].as_str().unwrap_or(d).to_string();
    let field = |ui: &mut egui::Ui, v: &mut String| ui.add(egui::TextEdit::singleline(v).desired_width(220.0).margin(egui::Margin::symmetric(8, 5))).changed();
    let loc = s("newFileLocation", "current");
    if let Some(v) = kit::setting(ui, "Onde ficam as notas novas", "", p, |ui| choice(ui, "newFileLocation", &loc, &[("current", "Na pasta da nota aberta"), ("root", "Na raiz do cofre"), ("folder", "Numa pasta escolhida")])) {
        cfg.merge("app.json", json!({ "newFileLocation": v }));
    }
    if loc == "folder" {
        let mut f = s("newFileFolderPath", "");
        if kit::setting(ui, "Pasta das notas novas", "", p, |ui| field(ui, &mut f)) {
            cfg.merge("app.json", json!({ "newFileFolderPath": f }));
        }
    }
    let mut att = s("attachmentFolderPath", "/");
    if kit::setting(ui, "Pasta de anexos", "Onde vão as imagens e arquivos colados ou trazidos para as notas. “/” é a raiz; “./” é a pasta da nota.", p, |ui| field(ui, &mut att)) {
        cfg.merge("app.json", json!({ "attachmentFolderPath": att }));
    }
    let fmt = s("newLinkFormat", "shortest");
    if let Some(v) = kit::setting(ui, "Formato dos links novos", "", p, |ui| choice(ui, "newLinkFormat", &fmt, &[("shortest", "O mais curto possível"), ("relative", "Relativo à nota"), ("absolute", "Caminho completo no cofre")])) {
        cfg.merge("app.json", json!({ "newLinkFormat": v }));
    }
    let mut md = a["useMarkdownLinks"].as_bool().unwrap_or(false);
    if kit::setting(ui, "Links em Markdown", "[texto](caminho.md) em vez de [[nota]].", p, |ui| kit::toggle(ui, &mut md, p).changed()) {
        cfg.merge("app.json", json!({ "useMarkdownLinks": md }));
    }
    let mut upd = a["alwaysUpdateLinks"].as_bool().unwrap_or(true);
    if kit::setting(ui, "Atualizar links ao renomear", "Renomear ou mover um arquivo corrige os links para ele nas outras notas.", p, |ui| kit::toggle(ui, &mut upd, p).changed()) {
        cfg.merge("app.json", json!({ "alwaysUpdateLinks": upd }));
    }
    let trash = s("trashOption", "system");
    if let Some(v) = kit::setting(ui, "Arquivos excluídos", "", p, |ui| choice(ui, "trashOption", &trash, &[("system", "Para a lixeira do sistema"), ("local", "Para a pasta .trash do cofre")])) {
        cfg.merge("app.json", json!({ "trashOption": v }));
    }
}

fn key_name(k: egui::Key) -> String {
    let n = k.name();
    if n.chars().count() == 1 { n.to_uppercase() } else { n.to_string() }
}

fn entry(sc: &KeyboardShortcut) -> Value {
    let mut m = Vec::new();
    if sc.modifiers.command || sc.modifiers.ctrl {
        m.push("Mod");
    }
    if sc.modifiers.alt {
        m.push("Alt");
    }
    if sc.modifiers.shift {
        m.push("Shift");
    }
    json!({ "modifiers": m, "key": key_name(sc.logical_key) })
}

pub fn hotkeys_page(app: &mut App, ui: &mut egui::Ui, cfg: &VaultConfig, p: Palette) {
    let ctx = ui.ctx().clone();
    let cap_id = egui::Id::new("hotkey-capture");
    let mut capturing: Option<String> = ui.data(|d| d.get_temp(cap_id));
    let filter_id = egui::Id::new("hotkey-filter");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Filtrar comandos").desired_width(320.0).margin(egui::Margin::symmetric(8, 5)));
    ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
    ui.add_space(8.0);
    // the key pressed while capturing
    if let Some(id) = capturing.clone() {
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if !matches!(key, egui::Key::Escape) => Some(KeyboardShortcut::new(*modifiers, *key)),
                _ => None,
            })
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            capturing = None;
        } else if let Some(sc) = pressed {
            let sc = KeyboardShortcut::new(Modifiers { mac_cmd: false, command: sc.modifiers.command || sc.modifiers.ctrl, ctrl: false, ..sc.modifiers }, sc.logical_key);
            cfg.merge("hotkeys.json", json!({ id: [entry(&sc)] }));
            app.hotkeys = commands::load_hotkeys(cfg);
            capturing = None;
        }
    }
    let mut set = None;
    let mut reset = None;
    let q = filter.to_lowercase();
    // the commands, then the templates on the palette
    let mut rows: Vec<(String, String, Option<KeyboardShortcut>)> = COMMANDS.iter().map(|(c, id, name)| (id.to_string(), name.to_string(), commands::default_shortcut(*c))).collect();
    for t in &app.templater_settings.hotkey_templates {
        let path = if t.to_lowercase().ends_with(".md") { t.clone() } else { format!("{t}.md") };
        rows.push((format!("templater-obsidian:{path}"), format!("Templater: Inserir {}", path.trim_end_matches(".md")), None));
    }
    for (id, name, default) in rows {
        if !q.is_empty() && !name.to_lowercase().contains(&q) {
            continue;
        }
        let custom: Vec<&KeyboardShortcut> = app.hotkeys.iter().filter(|(h, _)| *h == id).map(|(_, k)| k).collect();
        let shown = if capturing.as_deref() == Some(id.as_str()) {
            "Pressione as teclas…".to_string()
        } else if !custom.is_empty() {
            custom.iter().map(|k| ctx.format_shortcut(k)).collect::<Vec<_>>().join(", ")
        } else {
            default.map(|k| ctx.format_shortcut(&k)).unwrap_or_else(|| "—".into())
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(&name).size(13.0).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !custom.is_empty() && kit::icon_button_sized(ui, crate::icons::ROTATE_CCW, "Voltar ao padrão", false, p, 22.0, 12.0).clicked() {
                    reset = Some(id.clone());
                }
                if kit::icon_button_sized(ui, crate::icons::PLUS, "Definir atalho", false, p, 22.0, 12.0).clicked() {
                    set = Some(id.clone());
                }
                ui.label(RichText::new(shown).size(12.5).color(if custom.is_empty() { p.faint } else { p.accent_strong }));
            });
        });
        ui.add_space(2.0);
    }
    if let Some(id) = set {
        capturing = Some(id);
    }
    if let Some(id) = reset {
        cfg.remove("hotkeys.json", &id);
        app.hotkeys = commands::load_hotkeys(cfg);
    }
    ui.data_mut(|d| match capturing {
        Some(c) => { d.insert_temp(cap_id, c); }
        None => { d.remove::<String>(cap_id); }
    });
}

/// Copying the shared library into one of Ateliet's own, in the background.
pub struct CopyJob {
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub state: std::sync::Arc<std::sync::Mutex<(ateliet_core::pictogrep::CopyProgress, Option<Result<std::path::PathBuf, String>>)>>,
}

/// "Copiar biblioteca…": what the shared library holds, where the copy goes,
/// the progress; when done, the copy becomes the library in use.
pub fn copy_library_ui(app: &mut App, ui: &mut egui::Ui, root: &std::path::Path, p: Palette) -> bool {
    use std::sync::atomic::Ordering;
    let mut rescan = false;
    if let Some(job) = &app.copy_job {
        let (prog, done) = job.state.lock().map(|s| (s.0.clone(), s.1.clone())).unwrap_or_default();
        match done {
            Some(Ok(dest)) => {
                crate::images_ui::ImagesState::save_settings(root, json!({ "shared": dest.to_string_lossy() }));
                app.copy_job = None;
                rescan = true;
                app.toast("Biblioteca copiada; o Ateliet passa a usar a cópia.");
            }
            Some(Err(e)) => {
                app.copy_job = None;
                app.toast(format!("A cópia não terminou: {e}"));
            }
            None => {
                let frac = if prog.total_bytes > 0 { prog.bytes as f32 / prog.total_bytes as f32 } else { 0.0 };
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(frac).desired_width(300.0).text(format!("{} de {} arquivos", prog.files, prog.total_files)));
                    if kit::button(ui, None, "Cancelar", p).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        return rescan;
    }
    let st = crate::images_ui::ImagesState::settings(root);
    let home = match st["shared"].as_str().unwrap_or("auto").trim() {
        "" => None,
        "auto" => app.images.shared.clone(),
        path => Some(ateliet_core::pictogrep::Home::new(std::path::PathBuf::from(path))).filter(|h| h.root.is_dir()),
    };
    let Some(home) = home else { return false };
    if ateliet_core::pictogrep::copied_from(&home).is_some() {
        ui.label(RichText::new("A biblioteca em uso já é uma cópia só do Ateliet.").size(12.0).color(p.faint));
        return false;
    }
    let plan_id = egui::Id::new("copy-plan");
    let plan: Option<Result<ateliet_core::pictogrep::CopyPlan, String>> = ui.data(|d| d.get_temp(plan_id));
    if kit::button(ui, Some(crate::icons::COPY), "Copiar biblioteca…", p).on_hover_text("Uma cópia da pasta do Pictogrep só para o Ateliet: imagens, coleções, análises, quadros do Pinterest e storyboards").clicked() {
        ui.data_mut(|d| d.insert_temp(plan_id, ateliet_core::pictogrep::copy_plan(&home)));
    }
    match plan {
        Some(Ok(pl)) => {
            let dest = ateliet_core::pictogrep::own_library_dir();
            ui.label(RichText::new(format!("{} imagens, {} coleções, {} storyboards, {} arquivos ({:.1} MB) para {}", pl.pictures, pl.collections, pl.storyboards, pl.files, pl.bytes as f64 / 1e6, dest.display())).size(12.0).color(p.muted));
            // a copy made earlier: use it, or put it aside and copy again
            let earlier = std::fs::read_dir(&dest).map(|mut d| d.next().is_some()).unwrap_or(false);
            if earlier {
                ui.label(RichText::new("Já existe uma cópia nessa pasta. Copiar de novo guarda a anterior ao lado, com a data no nome.").size(12.0).color(p.faint));
            }
            ui.horizontal(|ui| {
                if earlier && kit::button(ui, None, "Usar a cópia que já existe", p).clicked() {
                    crate::images_ui::ImagesState::save_settings(root, json!({ "shared": dest.to_string_lossy() }));
                    rescan = true;
                    ui.data_mut(|d| d.remove::<Result<ateliet_core::pictogrep::CopyPlan, String>>(plan_id));
                    app.toast("O Ateliet passa a usar a cópia que já existia.");
                }
                if kit::primary(ui, if earlier { "Copiar de novo" } else { "Copiar" }, p).clicked() {
                    if earlier {
                        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                        let aside = dest.with_file_name(format!("{}-anterior-{secs}", dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
                        if let Err(e) = std::fs::rename(&dest, &aside) {
                            app.toast(format!("Não deu para guardar a cópia anterior: {e}"));
                            return;
                        }
                    }
                    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let state = std::sync::Arc::new(std::sync::Mutex::new((ateliet_core::pictogrep::CopyProgress::default(), None)));
                    let (c2, s2, home2, dest2) = (cancel.clone(), state.clone(), home.clone(), dest.clone());
                    std::thread::spawn(move || {
                        let r = ateliet_core::pictogrep::copy_home(&home2, &dest2, &c2, |pr| {
                            if let Ok(mut s) = s2.lock() {
                                s.0 = pr.clone();
                            }
                        });
                        if let Ok(mut s) = s2.lock() {
                            s.1 = Some(r.map(|h| h.root));
                        }
                    });
                    app.copy_job = Some(CopyJob { cancel, state });
                    ui.data_mut(|d| d.remove::<Result<ateliet_core::pictogrep::CopyPlan, String>>(plan_id));
                }
                if kit::button(ui, None, "Agora não", p).clicked() {
                    ui.data_mut(|d| d.remove::<Result<ateliet_core::pictogrep::CopyPlan, String>>(plan_id));
                }
            });
        }
        Some(Err(e)) => {
            ui.label(RichText::new(e).size(12.0).color(p.faint));
        }
        None => {}
    }
    rescan
}

/// "Estilo" and "Fundo e vidro" in Aparência. Returns true when the appearance
/// (light/dark) changed and the palette has to be rebuilt.
pub fn wallpaper_page(app: &mut App, ui: &mut egui::Ui, cfg: &VaultConfig, p: Palette) -> bool {
    let mut retheme = false;
    let mut s = app.wallpaper.settings.clone();
    let before = s.clone();

    kit::section(ui, "Estilo do Ateliet", p);
    let current = match s.preset.as_str() {
        "shire" if app.appearance.dark => "shire-noite".to_string(),
        "shire-noite" if !app.appearance.dark => "shire".to_string(),
        p => p.to_string(),
    };
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().item_spacing.y = 6.0;
        for (id, title, _, _, _) in wall::PRESETS {
            if preset_card(ui, id, title, current == id, p).clicked() {
                picked = Some(id);
            }
        }
    });
    ui.label(RichText::new("Um atalho para o papel de sempre ou para um fundo com vidro. As cores continuam vindo do tema e do destaque.").size(11.5).color(p.faint));
    if let Some(id) = picked {
        if let Some((dark, _, preset, accent)) = wall::preset(id) {
            app.appearance.dark = dark;
            if let Some(a) = accent {
                app.appearance.accent = a;
            }
            if preset.layout == "column" {
                app.left_open = false;
                app.right_open = false;
            }
            app.wallpaper.settings = preset;
            app.wallpaper.save(cfg);
            app.appearance.save(cfg);
            app.sync_glass();
            retheme = true;
        }
    }

    ui.add_space(18.0);
    kit::section(ui, "Fundo e vidro", p);
    let mut chose: Option<wall::Kind> = None;
    let mut changed = false;
    let mut layout_changed = false;
    changed |= kit::setting(ui, "Vidro líquido", "A página, as barras e as abas viram vidro fosco sobre o fundo. Sem fundo, a opção escolhe a Colina.", p, |ui| {
        let r = kit::toggle(ui, &mut s.glass, p);
        if r.changed() && s.glass && s.kind == wall::Kind::None {
            s.kind = wall::Kind::Scene;
            s.scene = "colina".to_string();
        }
        r.changed()
    });

    let kinds = [("", "Nenhum"), (icons::SPARKLES, "Cena"), (icons::IMAGE, "Imagem"), (icons::FILM, "Vídeo")];
    let selected = match s.kind {
        wall::Kind::None => 0,
        wall::Kind::Scene => 1,
        wall::Kind::Image => 2,
        wall::Kind::Video => 3,
    };
    ui.label(RichText::new("Fundo da janela").font(kit::medium(theme::UI)).color(p.text));
    ui.label(RichText::new("Uma cena desenhada pelo Ateliet, uma imagem, um GIF ou um vídeo.").size(theme::UI_SMALL + 0.5).color(p.faint));
    ui.add_space(4.0);
    if let Some(i) = kit::segmented(ui, &kinds, selected, p) {
        match i {
            0 => {
                s.kind = wall::Kind::None;
                s.path.clear();
            }
            1 => {
                s.kind = wall::Kind::Scene;
                if !wall::scenes().iter().any(|x| x.0 == s.scene) {
                    s.scene = "colina".to_string();
                }
            }
            2 => {
                if s.kind != wall::Kind::Image || s.path.is_empty() {
                    chose = Some(wall::Kind::Image);
                }
            }
            _ => {
                if s.kind != wall::Kind::Video || s.path.is_empty() {
                    chose = Some(wall::Kind::Video);
                }
            }
        }
        changed = true;
    }
    ui.add_space(10.0);

    if s.kind == wall::Kind::Scene {
        let mut scene = s.scene.clone();
        changed |= kit::setting(ui, "Cena", "Desenhada em baixa resolução e ampliada, como um fundo de pixel art.", p, |ui| {
            egui::ComboBox::from_id_salt("wallpaper-scene").width(180.0).selected_text(crate::wallpaper::scene_label(&scene)).show_ui(ui, |ui| {
                for (id, name, _) in wall::scenes() {
                    if ui.selectable_label(scene == *id, *name).clicked() {
                        scene = id.to_string();
                    }
                }
            });
            if scene != s.scene {
                s.scene = scene.clone();
                true
            } else {
                false
            }
        });
        if matches!(s.scene.as_str(), "colina" | "shire" | "koi" | "dunes") {
            changed |= kit::setting(ui, "Seguir o relógio do Mac", "A cena amanhece, anoitece e acende as janelas na hora certa. Desligado, o dia passa em três minutos.", p, |ui| kit::toggle(ui, &mut s.follow_time, p).changed());
        }
    } else if s.kind == wall::Kind::Image || s.kind == wall::Kind::Video {
        let video = s.kind == wall::Kind::Video;
        let path = crate::wallpaper::stored_name(&s.path);
        let label = if path.is_empty() { "Nenhum arquivo".to_string() } else { path.clone() };
        let mut open_file = false;
        let mut remove = false;
        let mut adjust = false;
        kit::setting(ui, if video { "Vídeo" } else { "Imagem" }, "O arquivo fica onde está; o caminho é guardado no cofre quando ele está dentro dele.", p, |ui| {
            if kit::button(ui, Some(if video { icons::FILM } else { icons::IMAGE }), "Trocar…", p).clicked() {
                open_file = true;
            }
            if kit::button(ui, Some(icons::CROP), "Ajustar…", p).clicked() {
                adjust = true;
            }
            if !app.wallpaper.picking() && kit::icon_button(ui, icons::TRASH_2, "Remover o fundo", false, p).clicked() {
                remove = true;
            }
            false
        });
        if open_file {
            chose = Some(s.kind);
        }
        if adjust {
            app.wallpaper.adjusting = true;
        }
        if remove {
            s.kind = wall::Kind::None;
            s.path.clear();
        }
        ui.label(RichText::new(&label).size(11.5).color(if path.is_empty() { p.error } else { p.faint }));
        if app.wallpaper.picking() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0).color(p.accent_strong));
                ui.label(RichText::new("Escolhendo o arquivo…").size(11.5).color(p.faint));
            });
        }
        if video && !cfg!(target_os = "macos") {
            ui.label(RichText::new("O vídeo de fundo está disponível no macOS; nos outros sistemas, use uma cena ou uma imagem.").size(11.5).color(p.faint));
        }
    }

    if let Some(e) = app.wallpaper.error() {
        ui.label(RichText::new(e).size(11.5).color(p.error));
    }

    if s.kind != wall::Kind::None {
        ui.add_space(4.0);
        kit::section(ui, "Tratamento da imagem", p);
        let items: Vec<(&str, &str)> = wall::effects::NAMES.iter().map(|e| ("", e.1)).collect();
        let sel = wall::effects::NAMES.iter().position(|e| e.0 == s.effect).unwrap_or(0);
        if let Some(i) = kit::segmented(ui, &items, sel, p) {
            s.effect = wall::effects::NAMES[i].0.to_string();
            changed = true;
        }
        ui.add_space(6.0);
        if s.effect != "none" {
            let strengths: Vec<(&str, &str)> = wall::effects::INTENSITY.iter().map(|e| ("", e.1)).collect();
            let si = wall::effects::INTENSITY.iter().position(|e| e.0 == s.intensity).unwrap_or(1);
            changed |= kit::setting(ui, "Intensidade", "Quanto do efeito cobre a imagem; o resto fica nítido.", p, |ui| {
                if let Some(i) = kit::segmented(ui, &strengths, si, p) {
                    s.intensity = wall::effects::INTENSITY[i].0.to_string();
                    true
                } else {
                    false
                }
            });
            if s.effect == "ascii" {
                let densities: Vec<(&str, &str)> = wall::effects::DENSITY.iter().map(|e| ("", e.1)).collect();
                let di = wall::effects::DENSITY.iter().position(|e| e.0 == s.density).unwrap_or(1);
                changed |= kit::setting(ui, "Densidade", "Quantos caracteres a grade de ASCII segura.", p, |ui| {
                    if let Some(i) = kit::segmented(ui, &densities, di, p) {
                        s.density = wall::effects::DENSITY[i].0.to_string();
                        true
                    } else {
                        false
                    }
                });
            }
            changed |= kit::setting(ui, "Esmaecer até a base", "A imagem some no rodapé da janela, como uma impressão.", p, |ui| kit::toggle(ui, &mut s.fade, p).changed());
        }
        let layout = [("continuous", "Contínuo"), ("islands", "Ilhas de vidro"), ("column", "Coluna difusa")];
        let li = layout.iter().position(|l| l.0 == s.layout).unwrap_or(0);
        kit::setting(ui, "Janela", "Contínuo preenche a janela; Ilhas de vidro separa os painéis; Coluna difusa dissolve o centro na cena.", p, |ui| {
            let mut idx = li;
            egui::ComboBox::from_id_salt("glass-layout").width(170.0).selected_text(layout[idx].1).show_ui(ui, |ui| {
                for (k, (id, name)) in layout.iter().enumerate() {
                    if ui.selectable_label(idx == k, *name).clicked() {
                        idx = k;
                        s.layout = id.to_string();
                        layout_changed = true;
                    }
                }
            });
        });
        changed |= layout_changed;
    }

    if s.kind != wall::Kind::None {
        ui.add_space(4.0);
        let mut veil = (s.veil * 100.0).round() as u32;
        changed |= kit::setting(ui, "Véu do vidro", "Quanto da cor do tema cobre o fundo. Em 0 o vidro fica cristalino.", p, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            let r = ui.add(egui::Slider::new(&mut veil, 0..=60).suffix("%"));
            if r.changed() {
                s.veil = veil as f32 / 100.0;
            }
            r.changed()
        });
        let mut blur = s.blur.round() as u32;
        changed |= kit::setting(ui, "Desfoque", "O raio do vidro fosco, em pixels.", p, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            let r = ui.add(egui::Slider::new(&mut blur, 0..=60).suffix(" px"));
            if r.changed() {
                s.blur = blur as f32;
            }
            r.changed()
        });
        let mut detail = (s.detail * 100.0).round() as u32;
        changed |= kit::setting(ui, "Detalhe", "Uma pincelada da cena nítida por cima do vidro: devolve textura ao pixel art.", p, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            let r = ui.add(egui::Slider::new(&mut detail, 0..=55).suffix("%"));
            if r.changed() {
                s.detail = detail as f32 / 100.0;
            }
            r.changed()
        });
        let mut dim = (s.dim * 100.0).round() as u32;
        changed |= kit::setting(ui, "Escurecer o fundo", "Uma lavagem escura sobre o papel de parede.", p, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            let r = ui.add(egui::Slider::new(&mut dim, 0..=70).suffix("%"));
            if r.changed() {
                s.dim = dim as f32 / 100.0;
            }
            r.changed()
        });
        let mut bend = (s.bend * 100.0).round() as u32;
        changed |= kit::setting(ui, "Curvatura do vidro", "A lente suave nas bordas de cada painel.", p, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            let r = ui.add(egui::Slider::new(&mut bend, 0..=100).suffix("%"));
            if r.changed() {
                s.bend = bend as f32 / 100.0;
            }
            r.changed()
        });
        changed |= kit::setting(ui, "Mover com o ponteiro", "O fundo se inclina um pouco quando o mouse atravessa a janela.", p, |ui| kit::toggle(ui, &mut s.parallax, p).changed());
        changed |= kit::setting(ui, "Animar o fundo", "Desligado, a cena, o GIF ou o vídeo repousam num quadro parado.", p, |ui| kit::toggle(ui, &mut s.animate, p).changed());
    }

    if let Some(tex) = app.wallpaper.preview() {
        ui.add_space(4.0);
        let size = egui::vec2(ui.available_width().min(300.0), 96.0);
        ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), size)).corner_radius(9.0));
    }

    if changed {
        s.preset.clear();
    }
    if layout_changed && s.layout == "column" {
        app.left_open = false;
        app.right_open = false;
    }
    if s != before || changed {
        app.wallpaper.settings = s;
        app.wallpaper.save(cfg);
        app.sync_glass();
        app.wallpaper.dirty = false;
        ui.ctx().request_repaint();
    }
    if let Some(kind) = chose {
        app.wallpaper.choose(ui.ctx(), kind);
    }
    retheme
}

fn preset_card(ui: &mut egui::Ui, id: &str, title: &str, selected: bool, p: Palette) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(112.0, 76.0), egui::Sense::click());
    let fill = if selected {
        p.accent_soft
    } else if r.hovered() {
        p.bg_hover
    } else {
        p.bg
    };
    let stroke = if selected { egui::Stroke::new(1.5_f32, p.accent_strong) } else { egui::Stroke::new(1.0_f32, p.border) };
    ui.painter().rect(rect, 9.0, fill, stroke, egui::StrokeKind::Inside);
    let sw = egui::Rect::from_min_max(rect.min + egui::vec2(6.0, 6.0), egui::pos2(rect.max.x - 6.0, rect.min.y + 49.0));
    swatch(ui.painter(), sw, id, p);
    ui.painter().text(egui::pos2(rect.center().x, rect.max.y - 13.0), egui::Align2::CENTER_CENTER, title, kit::medium(11.5), p.text);
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

fn swatch(painter: &egui::Painter, r: egui::Rect, id: &str, p: Palette) {
    let (sky, low, ink) = match id {
        "vidro" => (egui::Color32::from_rgb(0xae, 0xcc, 0xd8), egui::Color32::from_rgb(0x88, 0xb0, 0x8a), egui::Color32::from_rgb(0x24, 0x33, 0x31)),
        "noite" => (egui::Color32::from_rgb(0x13, 0x1d, 0x3c), egui::Color32::from_rgb(0x2a, 0x3b, 0x50), egui::Color32::from_rgb(0xdc, 0xe6, 0xea)),
        "aurora" => (egui::Color32::from_rgb(0x07, 0x12, 0x27), egui::Color32::from_rgb(0x14, 0x2b, 0x3b), egui::Color32::from_rgb(0xe6, 0xef, 0xf2)),
        _ => (egui::Color32::from_rgb(0xfa, 0xf8, 0xf1), egui::Color32::from_rgb(0xee, 0xe9, 0xdc), egui::Color32::from_rgb(0x4a, 0x47, 0x3f)),
    };
    for i in 0..9 {
        let t = i as f32 / 8.0;
        let c = theme::mix(sky, low, t);
        let band = egui::Rect::from_min_max(egui::pos2(r.min.x + 1.0, r.min.y + r.height() * i as f32 / 9.0), egui::pos2(r.max.x - 1.0, r.min.y + r.height() * (i + 1) as f32 / 9.0));
        painter.rect_filled(band, 0.0, c);
    }
    // the scene's own shapes, just enough to read as a backdrop
    if id != "papel" {
        let ground = egui::Color32::from_rgb(0x4f, 0x72, 0x54);
        painter.add(egui::Shape::convex_polygon(vec![
            egui::pos2(r.left(), r.bottom()),
            egui::pos2(r.left() + r.width() * 0.18, r.bottom() - r.height() * 0.34),
            egui::pos2(r.left() + r.width() * 0.38, r.bottom() - r.height() * 0.18),
            egui::pos2(r.left() + r.width() * 0.62, r.bottom() - r.height() * 0.42),
            egui::pos2(r.right(), r.bottom()),
        ], ground, egui::Stroke::NONE));
    }
    match id {
        "noite" => {
            painter.circle_filled(r.right_top() + egui::vec2(-r.width() * 0.2, r.height() * 0.25), r.height() * 0.09, egui::Color32::from_rgb(0xf0, 0xea, 0xcb));
        }
        "vidro" => {
            painter.circle_filled(r.right_top() + egui::vec2(-r.width() * 0.18, r.height() * 0.22), r.height() * 0.10, egui::Color32::from_rgb(0xff, 0xee, 0xbe));
        }
        "aurora" => {
            painter.circle_filled(r.right_top() + egui::vec2(-r.width() * 0.18, r.height() * 0.22), r.height() * 0.08, egui::Color32::from_rgb(0xf0, 0xea, 0xcb));
            for i in 0..3 {
                let c = [egui::Color32::from_rgba_unmultiplied(0x58, 0xf5, 0xb4, 90), egui::Color32::from_rgba_unmultiplied(0x6c, 0xc8, 0xff, 70), egui::Color32::from_rgba_unmultiplied(0xb0, 0x8c, 0xff, 60)][i];
                let y = r.top() + r.height() * (0.20 + i as f32 * 0.11);
                painter.line_segment([egui::pos2(r.left() + r.width() * 0.08, y), egui::pos2(r.right() - r.width() * 0.05, y + r.height() * 0.07)], egui::Stroke::new(2.0_f32, c));
            }
        }
        _ => {
            for i in 0..3 {
                let y = r.top() + r.height() * (0.35 + i as f32 * 0.11);
                painter.hline(r.shrink(7.0).x_range(), y, egui::Stroke::new(1.0_f32, theme::mix(ink, sky, 0.65)));
            }
        }
    }
    if id == "papel" {
        return;
    }
    // a small pane of frosted glass floating over the scene
    let glass = egui::Rect::from_center_size(r.center() + egui::vec2(0.0, r.height() * 0.06), egui::vec2(r.width() * 0.52, r.height() * 0.38));
    painter.rect(glass, 4.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, if p.dark { 34 } else { 96 }), egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(45)), egui::StrokeKind::Inside);
}

enum ThemeMsg {
    Catalog(Result<Vec<ateliet_core::themes::Theme>, String>),
    Shot(String, Option<egui::ColorImage>),
    Installed(Result<String, String>),
}

/// The community theme browser in Aparência: the catalog Obsidian reads, with
/// screenshots, a search and a light/dark filter; installing writes the theme
/// into `.obsidian/themes/` and turns it on.
pub struct ThemeBrowser {
    pub open: bool,
    query: String,
    mode: usize,
    list: Option<Result<Vec<ateliet_core::themes::Theme>, String>>,
    loading: bool,
    busy: Option<String>,
    error: Option<String>,
    shots: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    in_flight: usize,
    tx: std::sync::mpsc::Sender<ThemeMsg>,
    rx: std::sync::mpsc::Receiver<ThemeMsg>,
}

impl ThemeBrowser {
    pub fn new() -> ThemeBrowser {
        let (tx, rx) = std::sync::mpsc::channel();
        ThemeBrowser { open: false, query: String::new(), mode: 0, list: None, loading: false, busy: None, error: None, shots: Default::default(), in_flight: 0, tx, rx }
    }

    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce() -> ThemeMsg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    /// Draws the browser; returns the folder of a theme to turn on.
    pub fn ui(&mut self, ui: &mut egui::Ui, themes_dir: &std::path::Path, current: &str, p: Palette) -> Option<String> {
        use ateliet_core::themes;
        let ctx = ui.ctx().clone();
        let mut use_theme = None;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                ThemeMsg::Catalog(r) => {
                    self.loading = false;
                    self.list = Some(r);
                }
                ThemeMsg::Shot(name, img) => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    self.shots.insert(name.clone(), img.map(|i| ctx.load_texture(format!("theme-shot:{name}"), i, egui::TextureOptions::LINEAR)));
                }
                ThemeMsg::Installed(r) => {
                    self.busy = None;
                    match r {
                        Ok(folder) => use_theme = Some(folder),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
        if self.list.is_none() && !self.loading {
            self.loading = true;
            self.spawn(&ctx, || ThemeMsg::Catalog(themes::fetch_catalog()));
        }
        ui.horizontal(|ui| {
            if kit::quiet(ui, Some(crate::icons::ARROW_LEFT), "Voltar", p).clicked() {
                self.open = false;
            }
            ui.add_space(8.0);
            ui.allocate_ui(egui::vec2(200.0, 28.0), |ui| {
                ui.set_width(200.0);
                kit::search_field(ui, &mut self.query, "Buscar tema ou autor", p);
            });
            if let Some(m) = kit::segmented(ui, &[("", "Todos"), ("", "Escuros"), ("", "Claros")], self.mode, p) {
                self.mode = m;
            }
        });
        if let Some(e) = &self.error {
            ui.add_space(6.0);
            ui.label(RichText::new(e).color(p.error).size(12.0));
        }
        ui.add_space(10.0);
        let list = match &self.list {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Carregando o catálogo…").color(p.muted));
                });
                return use_theme;
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Não foi possível carregar o catálogo: {e}")).color(p.muted));
                if kit::button(ui, None, "Tentar de novo", p).clicked() {
                    self.list = None;
                }
                return use_theme;
            }
            Some(Ok(l)) => l.clone(),
        };
        let q = self.query.to_lowercase();
        let want = ["", "dark", "light"][self.mode];
        let shown: Vec<&themes::Theme> = list
            .iter()
            .filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q) || t.author.to_lowercase().contains(&q))
            .filter(|t| want.is_empty() || t.modes.iter().any(|m| m == want))
            .collect();
        ui.label(RichText::new(format!("{} temas", shown.len())).color(p.faint).size(11.5));
        ui.add_space(6.0);
        let gap = 12.0;
        let w = ((ui.available_width() - gap) / 2.0).floor();
        let img_h = (w * 9.0 / 16.0).round();
        egui::ScrollArea::vertical().id_salt("theme-browser").auto_shrink([false, false]).show(ui, |ui| {
            for pair in shown.chunks(2) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for t in pair {
                        ui.allocate_ui_with_layout(egui::vec2(w, img_h + 64.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(w);
                            let (r, _) = ui.allocate_exact_size(egui::vec2(w, img_h), egui::Sense::hover());
                            ui.painter().rect_filled(r, 8.0, p.bg_secondary);
                            match self.shots.get(&t.name) {
                                Some(Some(tex)) => {
                                    let s = tex.size_vec2();
                                    let scale = (r.width() / s.x).max(r.height() / s.y);
                                    let uv_w = (r.width() / (s.x * scale)).min(1.0);
                                    let uv_h = (r.height() / (s.y * scale)).min(1.0);
                                    let uv = egui::Rect::from_min_size(egui::pos2((1.0 - uv_w) / 2.0, 0.0), egui::vec2(uv_w, uv_h));
                                    egui::Image::new(tex).uv(uv).corner_radius(8.0).paint_at(ui, r);
                                }
                                Some(None) => {}
                                None => {
                                    if ui.is_rect_visible(r) && self.in_flight < 4 {
                                        self.in_flight += 1;
                                        self.shots.insert(t.name.clone(), None);
                                        let (t2, name) = ((*t).clone(), t.name.clone());
                                        self.spawn(&ctx, move || ThemeMsg::Shot(name, themes::fetch_screenshot(&t2).ok().and_then(|b| thumbnail(&b, 2.0 * w))));
                                    }
                                }
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&t.name).font(kit::medium(13.5)).color(p.text));
                                    let modes = t.modes.iter().map(|m| if m == "dark" { "escuro" } else { "claro" }).collect::<Vec<_>>().join(" e ");
                                    ui.label(RichText::new(format!("{} · {modes}", t.author)).size(11.5).color(p.muted));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let installed = themes::installed_version(themes_dir, &t.name).is_some();
                                    let folder = themes::folder_name(&t.name).unwrap_or_default();
                                    if self.busy.as_deref() == Some(t.name.as_str()) {
                                        ui.spinner();
                                    } else if installed && folder == current {
                                        ui.label(RichText::new("Em uso").size(12.0).color(p.accent));
                                    } else if installed {
                                        if kit::button(ui, None, "Usar", p).clicked() {
                                            use_theme = Some(folder);
                                        }
                                    } else if kit::primary(ui, "Instalar", p).clicked() && self.busy.is_none() {
                                        self.busy = Some(t.name.clone());
                                        self.error = None;
                                        let (t2, dir) = ((*t).clone(), themes_dir.to_path_buf());
                                        self.spawn(&ctx, move || ThemeMsg::Installed(themes::download(&t2).and_then(|(css, m)| themes::install(&dir, &t2.name, &css, &m))));
                                    }
                                });
                            });
                        });
                    }
                });
                ui.add_space(14.0);
            }
        });
        use_theme
    }
}

fn thumbnail(bytes: &[u8], width: f32) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() as f32 > width { img.resize(width as u32, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba))
}
