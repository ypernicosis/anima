//! O filme da referência, renderizado na GPU: quatro variantes, dois painéis,
//! rótulos em versalete. Escreve PNGs; o ffmpeg monta o MP4.
//!
//! ```sh
//! cargo run -p motor --release --example gpu_film -- modelo.glb /tmp/filme
//! ```

use motor::gpu::Gpu;
use motor::render::{model_matrix, Camera, Look, Mode, Terrain};
use motor::{load_glb, Engine, V3};
use std::path::PathBuf;

const W: usize = 640; // por painel
const H: usize = 720;
const FPS: f32 = 30.0;

struct Variant {
    terrain: Terrain,
    mode: Mode,
    label: &'static str,
    fog_height: f32,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let model = PathBuf::from(a.get(1).cloned().unwrap_or_else(|| {
        "/Users/omena/Documents/Lady of Steel/arte/andromeda/modelos/Andromeda_Kid.glb".into()
    }));
    let out = PathBuf::from(a.get(2).cloned().unwrap_or_else(|| "/tmp/gpu-film".into()));
    let secs: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(4.0);
    std::fs::create_dir_all(&out).expect("pasta");

    let glb = load_glb(&model).expect("modelo");
    let mut engine = Engine::new(Some(glb.clone()));
    engine.set_scene(0);
    engine.set_anim("run");
    let mut gpu = Gpu::new(W, H).expect("gpu");
    let doll = std::env::args().any(|a| a == "--doll");
    let astro = std::env::args().any(|a| a == "--astro");
    if astro {
        gpu.upload_astro(&glb, "/tmp/astro_all.obj", "");
    } else if doll {
        gpu.upload_doll(&glb);
    }
    gpu.seed_fluid();

    let variants = [
        Variant {
            terrain: Terrain::Hills,
            mode: Mode::Column,
            label: "Hills · Column",
            fog_height: 2.4,
        },
        Variant {
            terrain: Terrain::Hills,
            mode: Mode::Layers,
            label: "Hills · Layers",
            fog_height: 3.0,
        },
        Variant {
            terrain: Terrain::Flat,
            mode: Mode::Column,
            label: "Flat · Column",
            fog_height: 2.4,
        },
        Variant {
            terrain: Terrain::Flat,
            mode: Mode::Layers,
            label: "Flat · Layers",
            fog_height: 3.0,
        },
    ];

    let bytes: &'static [u8] = Box::leak(
        std::fs::read("/Library/Fonts/ArchivoNarrow-Regular.ttf")
            .or_else(|_| std::fs::read("/System/Library/Fonts/Monaco.ttf"))
            .expect("fonte")
            .into_boxed_slice(),
    );
    let face = motor::text::Face::new(bytes).expect("fonte");

    // atalhos de iteração: MOTOR_ONLY=0 (variante) e MOTOR_SECS=0.4
    let only: Option<usize> = std::env::var("MOTOR_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    let secs = std::env::var("MOTOR_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(secs);
    let total = (secs * FPS) as usize;
    let mut frame_no = 0usize;
    for (vi, v) in variants.iter().enumerate() {
        if let Some(o) = only {
            if o != vi {
                continue;
            }
        }
        let mut look = Look {
            terrain: v.terrain,
            mode: v.mode,
            fog_height: v.fog_height,
            ..Default::default()
        };
        look.span = 48.0;
        look.fog_height *= 0.95;
        look.density = 9.0;
        look.near_clear = std::env::var("MOTOR_NEAR")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(2.2);
        look.march = 0.32;
        look.fog_density = 0.006;
        look.fog_planes = 0.35;
        look.ground = [0.075, 0.070, 0.062];
        look.fog_gain = 3.0;
        look.bias = std::env::var("MOTOR_BIAS")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(2.0);
        look.amb_shade = std::env::var("MOTOR_SHADE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0);
        look.fill = std::env::var("MOTOR_FILL")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.40);
        // deslocamento lateral dos puffs (reusa o vento, que ficou livre)
        let ox = std::env::var("MOTOR_OFFX")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0);
        let oz = std::env::var("MOTOR_OFFZ")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0);
        look.wind = motor::v3(ox, 0.0, oz);
        println!("OFF = {:?}", look.wind);
        // cada variante começa com o campo semeado: senão a fumaça acumula
        gpu.seed_fluid();
        // aquece até o regime estacionário: sem isso a névoa adensa ao longo
        // do clipe e a densidade muda de um quadro para o outro
        for _ in 0..200 {
            let warm = [
                (0.5 - 0.17, 0.5 + 0.11, 0.10),
                (0.5 + 0.19, 0.5 + 0.04, 0.09),
                (0.5 + 0.04, 0.5 - 0.15, 0.11),
                (0.5 - 0.12, 0.5 - 0.06, 0.08),
            ];
            for (ex, ez, amt) in warm {
                gpu.add_source([ex, ez, 0.05, amt * 0.55]);
            }
            gpu.step_fluid(1.0 / 60.0, [0.5, 0.5, 0.0, 0.0]);
        }
        // o banco fica na origem; ela anda em volta devagar
        let mut t_anim = 0.0f32;
        for f in 0..total {
            let t = f as f32 / FPS;
            let orbit = std::env::var("MOTOR_ORBIT")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(2.45)
                + t * 0.16;
            let ground = engine.ground(0.0, 0.0);
            let focus = motor::v3(0.0, ground + 0.95, 0.0);
            let eye = motor::v3(orbit.sin() * 5.4, ground + 3.6, orbit.cos() * 5.4);
            let cam = Camera {
                eye,
                target: focus,
                fovy: 44.0,
            };

            t_anim += 1.0 / FPS;
            // o campo de fluidos precisa andar, senão a névoa não tem corpo
            // quatro emissores em volta do centro da nuvem (que fica atrás dela)
            let away = (motor::v3(0.0, ground, 0.0) - eye).norm() * 2.5;
            let _cloud = motor::v3(0.0, ground, 0.0) + away;
            // o campo já foi aquecido; só o transporte, para a densidade
            // não crescer de um quadro para o outro
            // campo congelado no regime: o solver concentra densidade com o
            // tempo, então só o ruído anima a nuvem
            if false {
                gpu.step_fluid(1.0 / 60.0, [0.0, 0.0, 0.0, 0.0]);
            }
            engine.anim_t = t_anim % 0.667;
            let model_m = model_matrix(&glb, motor::v3(0.0, ground, 0.0), 0.5, engine.char_height);

            // dois painéis: sem e com "stir"
            let mut panel: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
            for (k, slot) in panel.iter_mut().enumerate() {
                look.stir = if k == 1 { 1.0 } else { 0.0 };
                let cx = std::env::var("MOTOR_CX")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let cz = std::env::var("MOTOR_CZ")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0);
                gpu.build_volume(&look, t, frame_no as u32, motor::v3(cx, ground, cz));
                gpu.draw_char(
                    &glb,
                    engine.anim.as_ref(),
                    engine.anim_t,
                    &model_m,
                    eye,
                    &cam,
                    look.sun,
                    k == 1,
                );
                let expo = std::env::var("MOTOR_EXP")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.86);
                *slot = gpu.frame(eye, focus, &look, motor::v3(0.0, ground, 0.0), expo);
            }
            // junta os painéis e escreve
            let mut rgba = vec![0u8; W * 2 * H * 4];
            for y in 0..H {
                for x in 0..W * 2 {
                    let p = panel[x / W][y * W + (x % W)];
                    let i = (y * W * 2 + x) * 4;
                    rgba[i] = ((p >> 16) & 255) as u8;
                    rgba[i + 1] = ((p >> 8) & 255) as u8;
                    rgba[i + 2] = (p & 255) as u8;
                    rgba[i + 3] = 255;
                }
            }
            // rótulos
            let paper = [0.95, 0.94, 0.91];
            for k in 0..2 {
                let x0 = (k * W) as f32;
                let title = if k == 0 {
                    "Stable Fluids"
                } else {
                    "Stable Fluids + Stir"
                };
                face.draw(
                    &mut rgba,
                    W * 2,
                    H,
                    title,
                    x0 + 22.0,
                    34.0,
                    19.0,
                    0.5,
                    paper,
                    0.95,
                );
                face.draw(
                    &mut rgba,
                    W * 2,
                    H,
                    &v.label.to_uppercase(),
                    x0 + 23.0,
                    52.0,
                    10.0,
                    2.2,
                    paper,
                    0.62,
                );
                motor::text::hairline(
                    &mut rgba,
                    W * 2,
                    H,
                    x0 + 23.0,
                    59.0,
                    x0 + 23.0 + 120.0,
                    paper,
                    0.22,
                );
            }
            if f.is_multiple_of(15) || f == total - 1 {
                if let Some(img) = image::RgbaImage::from_raw((W * 2) as u32, H as u32, rgba) {
                    img.save(out.join(format!("v{}f{:03}.png", vi, f))).ok();
                }
            }
            frame_no += 1;
        }
        println!("variante {} ({}) pronta", vi + 1, v.label);
    }
    println!("{} quadros em {}", frame_no, out.display());
}

fn _unused(_: V3) {}
