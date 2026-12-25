//! Sprite light: one tool, two homes.
//!
//! The technique is the same in motion design and in a game: a 2D sprite is
//! lit from behind, the rim follows the normal map, and a soft shadow falls
//! opposite the light. In the cinema it is a light for a motion-design layer;
//! in the dev studio it is a sprite/GLSL asset for a game. The bug that made
//! the top and bottom rims swap is fixed in the core: the silhouette normal
//! map is now OpenGL (green up), with an explicit DirectX toggle for imported
//! normal maps.

use crate::icons;
use crate::kit;
use crate::theme::Palette;
use eframe::egui;
use egui::{Color32, RichText};
use std::path::Path;
use techne_core::sprite_light::{self, Settings, Sprite};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Motion,
    Game,
}

pub struct LightTool {
    pub sprite: Sprite,
    pub normal: Option<Sprite>,
    pub settings: Settings,
    pub path: String,
    pub status: String,
    pub rev: u64,
    tex: Option<(u64, egui::TextureHandle)>,
}

impl Default for LightTool {
    fn default() -> Self {
        LightTool {
            sprite: sprite_light::demo(),
            normal: None,
            settings: Settings::default(),
            path: String::new(),
            status: String::new(),
            rev: 1,
            tex: None,
        }
    }
}

fn color_edit(ui: &mut egui::Ui, rgba: &mut [f32; 4]) -> bool {
    let mut c = [rgba[0], rgba[1], rgba[2]];
    let changed = ui.color_edit_button_rgb(&mut c).changed();
    if changed {
        rgba[0] = c[0];
        rgba[1] = c[1];
        rgba[2] = c[2];
    }
    changed
}

impl LightTool {
    pub fn open_sprite(&mut self, path: &Path) -> Result<(), String> {
        let s = Sprite::load(path)?;
        self.sprite = s;
        self.normal = None;
        self.path = path.to_string_lossy().into_owned();
        self.status = format!("sprite: {}", path.display());
        self.rev += 1;
        Ok(())
    }

    /// The tool as a panel. `true` means the host should apply these settings
    /// to the chosen layer (cinema) — the game host ignores it.
    pub fn ui(&mut self, ui: &mut egui::Ui, p: Palette, root: &Path, purpose: Purpose) -> bool {
        let mut apply = false;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if kit::quiet(ui, Some(icons::UPLOAD), "sprite…", p).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("imagens", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                    if let Err(e) = self.open_sprite(&f) {
                        self.status = e;
                    }
                }
            }
            if kit::quiet(ui, Some(icons::LAYERS), "normal map…", p).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("normal map", &["png", "jpg", "jpeg"]).pick_file() {
                    match Sprite::load(&f) {
                        Ok(n) if n.width == self.sprite.width && n.height == self.sprite.height => {
                            self.normal = Some(n);
                            self.status = format!("normal map: {}", f.display());
                            self.rev += 1;
                        }
                        Ok(_) => self.status = "O normal map precisa ter o mesmo tamanho do sprite.".into(),
                        Err(e) => self.status = e,
                    }
                }
            }
            if kit::quiet(ui, Some(icons::SUN), "exemplo", p).clicked() {
                self.sprite = sprite_light::demo();
                self.normal = None;
                self.path.clear();
                self.rev += 1;
            }
            ui.separator();
            if kit::quiet(ui, Some(icons::DOWNLOAD), "PNG", p).clicked() {
                let out = sprite_light::render_padded(&self.sprite, self.normal.as_ref(), &self.settings, 64);
                let name = if self.path.is_empty() {
                    "sprite-luz".to_string()
                } else {
                    Path::new(&self.path).file_stem().map(|s| format!("{}-luz", s.to_string_lossy())).unwrap_or_else(|| "sprite-luz".into())
                };
                let dir = root.join("Modelos");
                let _ = std::fs::create_dir_all(&dir);
                match out.save(&dir.join(format!("{name}.png"))) {
                    Ok(()) => self.status = format!("PNG em Modelos/{name}.png"),
                    Err(e) => self.status = e,
                }
            }
            if kit::quiet(ui, Some(icons::LAYERS), "normal PNG", p).clicked() {
                let n = sprite_light::normal_map(&self.sprite);
                let dir = root.join("Modelos");
                let _ = std::fs::create_dir_all(&dir);
                match n.save(&dir.join("sprite-normal.png")) {
                    Ok(()) => self.status = "normal map em Modelos/sprite-normal.png".into(),
                    Err(e) => self.status = e,
                }
            }
            if kit::quiet(ui, Some(icons::CODE), "shader GLSL", p).clicked() {
                let dir = root.join("Modelos");
                let _ = std::fs::create_dir_all(&dir);
                let mut src = sprite_light::shader_glsl();
                src.push_str("\n// o mesmo rim light do techne; verde para baixo? uniform u_flip_green = true\n");
                match std::fs::write(dir.join("rim-light.glsl"), src) {
                    Ok(()) => self.status = "shader em Modelos/rim-light.glsl".into(),
                    Err(e) => self.status = e.to_string(),
                }
            }
            if purpose == Purpose::Motion && kit::primary(ui, "aplicar à camada", p).clicked() {
                apply = true;
            }
        });
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).size(10.0).color(p.faint));
        }
        crate::kit::hairline(ui, p);
        // preview
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), ui.available_width().min(340.0) * 0.8),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 6.0, p.code_bg);
        let cell = 14.0;
        let mut cy = rect.top();
        let mut row = 0;
        while cy < rect.bottom() {
            let mut cx = rect.left();
            let mut col = 0;
            while cx < rect.right() {
                if (row + col) % 2 == 0 {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(egui::pos2(cx, cy), egui::vec2(cell, cell)),
                        0.0,
                        crate::theme::veil(p.text, 0.035),
                    );
                }
                cx += cell;
                col += 1;
            }
            cy += cell;
            row += 1;
        }
        if self.tex.as_ref().is_none_or(|(r, _)| *r != self.rev) {
            let out =
                sprite_light::render_padded(&self.sprite, self.normal.as_ref(), &self.settings, 64);
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [out.width as usize, out.height as usize],
                &out.rgba,
            );
            self.tex = Some((
                self.rev,
                ui.ctx()
                    .load_texture("sprite-light", img, egui::TextureOptions::LINEAR),
            ));
        }
        if let Some((_, tex)) = &self.tex {
            let room = rect.shrink(12.0);
            let k = (room.width() / tex.resolution_vec2().x)
                .min(room.height() / tex.resolution_vec2().y)
                .min(2.0);
            let dst = egui::Rect::from_center_size(room.center(), tex.resolution_vec2() * k);
            ui.painter().add(
                egui::epaint::RectShape::filled(dst, 0.0, Color32::WHITE).with_texture(
                    tex.id(),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                ),
            );
            let a = self.settings.angle.to_radians();
            let c = dst.center() + egui::vec2(a.cos(), -a.sin()) * (dst.width() * 0.34);
            let tip = dst.center() + egui::vec2(a.cos(), -a.sin()) * (dst.width() * 0.46);
            ui.painter()
                .circle_filled(c, 5.0, Color32::from_rgb(0xf0, 0xd7, 0x8a));
            ui.painter().line_segment(
                [c, tip],
                egui::Stroke::new(1.2_f32, Color32::from_rgb(0xf0, 0xd7, 0x8a)),
            );
        }
        ui.add_space(6.0);
        let old = self.settings.clone();
        let l = &mut self.settings;
        crate::kit::section(ui, "luz", p);
        ui.add(
            egui::Slider::new(&mut l.angle, 0.0..=360.0)
                .text("ângulo")
                .suffix("°"),
        );
        ui.add(
            egui::Slider::new(&mut l.elevation, -90.0..=90.0)
                .text("elevação")
                .suffix("°"),
        );
        ui.label(
            RichText::new("negativa = atrás do sprite · positiva = na frente")
                .size(9.5)
                .color(p.faint),
        );
        crate::kit::section(ui, "rim", p);
        ui.add(
            egui::Slider::new(&mut l.rim_width, 1.0..=60.0)
                .text("largura")
                .suffix(" px"),
        );
        ui.add(egui::Slider::new(&mut l.intensity, 0.0..=3.0).text("intensidade"));
        changed |= color_edit(ui, &mut l.rim_color);
        if ui.checkbox(&mut l.flip, "inverter o dot product").changed() {
            changed = true;
        }
        if ui.checkbox(&mut l.flip_green, "normal map DirectX (verde para baixo)").on_hover_text("O mapa gerado pela silhueta é OpenGL (verde para cima); mapas DirectX precisam desta troca.").changed() {
            changed = true;
        }
        crate::kit::section(ui, "sombra", p);
        ui.checkbox(&mut l.shadow, "projetar sombra");
        ui.add(
            egui::Slider::new(&mut l.shadow_offset, 0.0..=60.0)
                .text("distância")
                .suffix(" px"),
        );
        ui.add(
            egui::Slider::new(&mut l.shadow_blur, 0.0..=40.0)
                .text("desfoque")
                .suffix(" px"),
        );
        ui.add(egui::Slider::new(&mut l.shadow_opacity, 0.0..=1.0).text("opacidade"));
        if *l != old || changed {
            self.rev += 1;
        }
        if purpose == Purpose::Game {
            ui.add_space(6.0);
            crate::kit::section(ui, "para o jogo", p);
            ui.label(RichText::new("O PNG sai com alfa e sombra; o normal map e o shader ficam em Modelos/. O shader usa u_flip_green para o mapa DirectX e o mesmo u_behind do techne.").size(9.5).color(p.faint));
        } else {
            ui.add_space(6.0);
            ui.label(RichText::new("O rim só acende quando a luz está atrás. Aplicar cria um efeito rim light na camada escolhida; o PNG sai com sombra e transparência.").size(9.5).color(p.faint));
        }
        apply
    }
}
