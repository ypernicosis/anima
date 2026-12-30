//! Prova visual do letter studio: renderiza Capa, Elenco e Enredo em PNG com
//! o rasterizador de software do egui, sem abrir janela. É `#[ignore]` porque
//! escreve arquivos para QA manual:
//!
//! `cargo test -p techne -- --ignored telas_do_letter_studio`
//!
//! As imagens saem em `/tmp/letter-qa/` (ou em `LETTER_QA_DIR`).

use super::BookTool;
use crate::app::App;
use crate::sc::Sc;
use crate::studios::Studio;
use crate::vault::Vault;
use eframe::egui::{self, vec2};
use egui::epaint::{ImageData, Primitive};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use techne_core::dataview::index::Index;
use techne_core::scriptorium::book;
use techne_core::scriptorium::capa;
use techne_core::scriptorium::enredo as en;
use techne_core::typeset::compose;

struct Bench {
    app: App,
    st: Studio,
    ctx: egui::Context,
    book: String,
    _dir: tempfile::TempDir,
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(p, text).unwrap();
}

fn fixture() -> (tempfile::TempDir, PathBuf, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let book = "Livros/Vórtices/Vórtices.md".to_string();
    write(
        &root,
        &book,
        "---\nscriptorium: livro\ntitulo: Vórtices\nautor: omena\nmeta_palavras: 80000\ncor: \"#2f6b6b\"\n---\n\n## Sinopse\n\nUma torre de vidro e uma cidade que esquece.\n",
    );
    let chapters = [
        ("01 — I — Ferramentas.md", "I — Ferramentas", "Ato I"),
        ("02 — II — Goldkinder.md", "II — Goldkinder & Glückskinder", "Ato I"),
        ("03 — O céu.md", "O céu", "Ato I"),
        ("04 — A caneta e eu.md", "A caneta e eu", "Ato II"),
        ("05 — O orfanato.md", "O orfanato", "Ato II"),
    ];
    for (i, (file, title, part)) in chapters.iter().enumerate() {
        let body = "A cidade acordava devagar, e ninguém lembrava o que havia sonhado.\n".repeat(24);
        write(
            &root,
            &format!("Livros/Vórtices/Manuscrito/{file}"),
            &format!(
                "---\nscriptorium: capitulo\nordem: {}\ntitulo: \"{title}\"\nparte: \"{part}\"\nstatus: rascunho\ntipo: capitulo\n---\n\n{body}",
                i + 1
            ),
        );
    }
    let people = [
        ("Cássio", "Protagonista", "#2f6b6b"),
        ("Ethan Min Jeong", "Protagonista", "#4b5bb3"),
        ("Falter", "", "#6b7280"),
        ("Gomer Koch", "Protagonista", "#b07a36"),
        ("Leo Muller", "", "#5d7a3a"),
        ("Marcos", "", "#8b5fbf"),
        ("Marina Galanis", "Protagonista", "#c0392b"),
        ("Milena Minerva", "Protagonista", "#3f9f98"),
        ("Noah Gyver", "Protagonista", "#7a2e3b"),
        ("Sadie Minerva", "Protagonista", "#a8641b"),
        ("Sapphira", "", "#6b7280"),
        ("Severo", "", "#2f6b6b"),
    ];
    for (name, role, color) in people {
        let extra = if name == "Cássio" {
            "nome_completo: \"Cássio Varnes\"\nidade: 19\ngenero: Masculino\nfiliacao: \"Clã Varnes\"\nfrase: \"A verdade é uma espiral; quem entra não sai igual.\"\napelidos:\n  - Varnes\naliados:\n  - \"[[Ethan Min Jeong]]\"\n  - \"[[Marina Galanis]]\"\ninimigos:\n  - \"[[Gomer Koch]]\"\n"
        } else {
            ""
        };
        let body = if name == "Cássio" {
            "## Descrição física\n\nAlto, magro, cabelo escuro e o hábito de observar antes de falar.\n\n## Personalidade\n\nTeimoso, leal até demais, desconfia de respostas fáceis.\n\n## Arco do personagem\n\nDa certeza de que a verdade liberta à descoberta de que ela também cobra um preço.\n\n## Notas\n\n- Ex-espiral da verdade.\n"
        } else {
            "## Descrição física\n\n\n## Personalidade\n\n\n## Arco do personagem\n\n\n## Notas\n\n- Ficha de exemplo para a prova visual.\n"
        };
        write(
            &root,
            &format!("Livros/Vórtices/Personagens/{name}.md"),
            &format!(
                "---\nscriptorium: personagem\nlivro: \"[[Vórtices]]\"\nretrato: \"\"\npapel: \"{role}\"\ncor: \"{color}\"\n{extra}---\n\n{body}"
            ),
        );
    }
    let ix = Index::build(&root);
    let b = book::book_by_path(&ix, &book, "omena").expect("livro do fixture");
    // Capa com o mesmo estado que causou o bug: lombada manual curta.
    let mut cover = compose::default_cover(&b.title, &b.author, &b.color, "Onde a memória vira labirinto.");
    cover["lombadaAuto"] = serde_json::json!(false);
    cover["lombada"] = serde_json::json!(2.0);
    cover["orelha"] = serde_json::json!(68);
    cover["fundo"] = serde_json::json!("#153030");
    capa::save(&root, &ix, &b, &cover).unwrap();

    // Enredo de exemplo.
    let mut data = en::blank();
    let t1 = en::new_trama(&mut data, "O Vórtice");
    let t2 = en::new_trama(&mut data, "A Mentira de Milena");
    let ch = |i: usize| format!("Livros/Vórtices/Manuscrito/{}", chapters[i].0);
    let scenes = [
        ("Gomer chega na IGA", Some(ch(0)), "rascunho", "Gomer", "Gomer encontra a primeira pista de que a cidade esquece.", vec![t1.as_str()]),
        ("Gomer encontra Milena e vê algo suspeito", Some(ch(1)), "ideia", "Gomer", "Ela estranha o comportamento de Milena e decide investigar.", vec![t2.as_str()]),
        ("casa carlisle", Some(ch(2)), "ideia", "Cássio", "Um abrigo improvável no meio do caminho.", vec![t1.as_str()]),
        ("o orfanato", Some(ch(4)), "rascunho", "Sapphira", "As crianças sabem mais do que deveriam.", vec![t1.as_str(), t2.as_str()]),
        ("próximo teste de Gomer", Some(ch(0)), "ideia", "Gomer", "O primeiro teste de verdade.", vec![t1.as_str()]),
        ("ideia solta para o final", None, "ideia", "", "Talvez a torre não seja um lugar, mas uma escolha.", vec![]),
    ];
    for (title, cap, status, pov, resumo, tramas) in scenes {
        let id = en::new_scene(&mut data, cap.as_deref(), &tramas);
        if let Some(i) = en::scene_index(&data, &id) {
            data["cenas"][i]["titulo"] = serde_json::json!(title);
            data["cenas"][i]["status"] = serde_json::json!(status);
            data["cenas"][i]["pov"] = serde_json::json!(pov);
            data["cenas"][i]["resumo"] = serde_json::json!(resumo);
        }
    }
    en::save(&root, &ix, &b, &data).unwrap();
    (dir, root, book)
}

impl Bench {
    fn new() -> Bench {
        let (dir, root, book) = fixture();
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let palette = crate::theme::apply(&ctx, &crate::config::Appearance::default());
        app.palette = palette;
        let mut vault = Vault::open(&root, ctx.clone());
        *vault.index.write().unwrap() = Index::build(&root);
        vault.rescan();
        app.vault = Some(vault);
        app.sc = Some(Sc::load(&techne_core::vault::config_dir(&root)));
        let mut st = Studio::default();
        st.kind = crate::studios::Kind::Literature;
        Bench {
            app,
            st,
            ctx,
            book,
            _dir: dir,
        }
    }
}

struct Renderer {
    textures: HashMap<egui::TextureId, egui::ColorImage>,
}

impl Renderer {
    fn new() -> Renderer {
        Renderer {
            textures: HashMap::new(),
        }
    }

    fn frame(&mut self, b: &mut Bench, size: [f32; 2]) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(size[0], size[1]))),
            ..Default::default()
        };
        let studio = std::mem::take(&mut b.st);
        b.app.studio = Some(studio);
        let mut out = b.ctx.run_ui(input, |ui| b.app.studio_ui(ui));
        if let Some(studio) = b.app.studio.take() {
            b.st = studio;
        }
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                let ImageData::Color(patch) = &delta.image;
                if let Some([x, y]) = delta.pos {
                    let image = self.textures.get_mut(id).unwrap();
                    for row in 0..patch.resolution()[1] {
                        let start = (y + row) * image.resolution()[0] + x;
                        image.pixels_mut()[start..start + patch.resolution()[0]]
                            .copy_from_slice(&patch.pixels()[row * patch.resolution()[0]..(row + 1) * patch.resolution()[0]]);
                    }
                } else {
                    self.textures.insert(*id, (**patch).clone());
                }
            }
        }
        for id in &out.textures_delta.free {
            self.textures.remove(id);
        }
        out.textures_delta.clear();
        out
    }

    fn shot(&mut self, name: &str, b: &mut Bench, size: [f32; 2]) {
        let mut last = None;
        for _ in 0..4 {
            last = Some(self.frame(b, size));
        }
        let out = last.unwrap();
        let dir = std::env::var("LETTER_QA_DIR").unwrap_or_else(|_| "/tmp/letter-qa".into());
        std::fs::create_dir_all(&dir).unwrap();
        let path = Path::new(&dir).join(format!("{name}.png"));
        self.render(&b.ctx, &out, size, &path);
        eprintln!("[visual-qa] {}", path.display());
    }

    fn render(&self, ctx: &egui::Context, output: &egui::FullOutput, size: [f32; 2], path: &Path) {
        let perf = output.pixels_per_point.max(1.0);
        let width = (size[0] * perf) as u32;
        let height = (size[1] * perf) as u32;
        let mut canvas = image::RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255]));
        for clipped in ctx.tessellate(output.shapes.clone(), perf) {
            let Primitive::Mesh(mesh) = clipped.primitive else {
                continue;
            };
            let Some(texture) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = clipped.clip_rect * perf;
            for tri in mesh.indices.chunks_exact(3) {
                let v = tri.iter().map(|i| mesh.vertices[*i as usize]).collect::<Vec<_>>();
                let q = v.iter().map(|v| v.pos * perf).collect::<Vec<_>>();
                let det = (q[1].y - q[2].y) * (q[0].x - q[2].x) + (q[2].x - q[1].x) * (q[0].y - q[2].y);
                if det.abs() < 0.001 {
                    continue;
                }
                let min_x = q.iter().map(|p| p.x).fold(f32::INFINITY, f32::min).max(clip.min.x).max(0.0).floor() as u32;
                let min_y = q.iter().map(|p| p.y).fold(f32::INFINITY, f32::min).max(clip.min.y).max(0.0).floor() as u32;
                let max_x = q.iter().map(|p| p.x).fold(0.0, f32::max).min(clip.max.x).min(width as f32).ceil() as u32;
                let max_y = q.iter().map(|p| p.y).fold(0.0, f32::max).min(clip.max.y).min(height as f32).ceil() as u32;
                let tw = texture.resolution()[0] as f32;
                let th = texture.resolution()[1] as f32;
                for y in min_y..max_y {
                    for x in min_x..max_x {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let a = ((q[1].y - q[2].y) * (px - q[2].x) + (q[2].x - q[1].x) * (py - q[2].y)) / det;
                        let b = ((q[2].y - q[0].y) * (px - q[2].x) + (q[0].x - q[2].x) * (py - q[2].y)) / det;
                        let c = 1.0 - a - b;
                        if a < 0.0 || b < 0.0 || c < 0.0 {
                            continue;
                        }
                        let uv = v[0].uv.to_vec2() * a + v[1].uv.to_vec2() * b + v[2].uv.to_vec2() * c;
                        let tx = ((uv.x * tw) as usize).min(texture.resolution()[0] - 1);
                        let ty = ((uv.y * th) as usize).min(texture.resolution()[1] - 1);
                        let texel = texture.pixels()[ty * texture.resolution()[0] + tx].to_array();
                        let mut color = [0.0; 4];
                        for k in 0..4 {
                            color[k] = (v[0].color[k] as f32 * a + v[1].color[k] as f32 * b + v[2].color[k] as f32 * c)
                                * texel[k] as f32
                                / 255.0;
                        }
                        let dest = canvas.get_pixel_mut(x, y);
                        for k in 0..3 {
                            dest[k] = (color[k] + dest[k] as f32 * (1.0 - color[3] / 255.0)).min(255.0) as u8;
                        }
                    }
                }
            }
        }
        canvas.save(path).unwrap();
    }
}

#[test]
#[ignore = "escreve PNGs em /tmp/letter-qa para QA visual"]
fn telas_do_letter_studio() {
    let mut b = Bench::new();
    let book = b.book.clone();
    let size = [1280.0, 800.0];
    let mut renderer = Renderer::new();

    // Capa com simulação de 1200 páginas, mesmo com lombada manual curta salva.
    b.app
        .letter_open_book(&mut b.st, &book, BookTool::Cover, false);
    if let Some(ws) = b.st.literature.workspace.as_mut() {
        ws.cover.simular_paginas_para_teste(1200);
    }
    renderer.shot("capa-1200", &mut b, size);

    // Elenco com Cássio selecionado.
    b.app.letter_switch_tool(&mut b.st, BookTool::Cast);
    let cassio = b
        .app
        .vault
        .as_ref()
        .unwrap()
        .index
        .read()
        .unwrap()
        .page_paths()
        .find(|p| p.ends_with("/Personagens/Cássio.md"))
        .unwrap()
        .to_string();
    b.app.letter_cast_select(&mut b.st, &cassio);
    renderer.shot("elenco", &mut b, size);
    renderer.shot("elenco-alto", &mut b, [1280.0, 1400.0]);

    // Enredo completo na Grade.
    b.app.letter_switch_tool(&mut b.st, BookTool::Plot);
    renderer.shot("enredo", &mut b, size);
}
