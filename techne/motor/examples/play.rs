//! Preview jogável da Andrômeda dentro da engine.
//!
//! ```sh
//! cargo run -p motor --release --example play -- \
//!   "../arte/andromeda/modelos/Andromeda_Kid.glb"
//! ```
//!
//! WASD move · Shift corre · Espaço pula · mouse (arrastando) gira a câmera ·
//! roda aproxima · R reinicia. A fumaça reage ao passo dela.

use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};
use motor::{load_glb, v3, Camera, Compose, Engine};
use std::path::PathBuf;

const WIN_W: usize = 1280;
const WIN_H: usize = 720;

struct Player {
    pos: motor::V3,
    yaw: f32,
    vy: f32,
    speed: f32,
    grounded: bool,
    clip: &'static str,
    jump_in: f32,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // o caminho do .glb: argumento, senão os lugares onde o projeto guarda
    let candidates: Vec<PathBuf> = args
        .get(1)
        .filter(|a| !a.starts_with("--"))
        .map(|a| vec![PathBuf::from(a)])
        .unwrap_or_else(|| {
            vec![
                PathBuf::from("Andromeda_Kid.glb"),
                PathBuf::from("../../Lady of Steel/arte/andromeda/modelos/Andromeda_Kid.glb"),
                PathBuf::from(
                    "/Users/omena/Documents/Lady of Steel/arte/andromeda/modelos/Andromeda_Kid.glb",
                ),
            ]
        });
    let model = candidates
        .iter()
        .find(|p| p.exists())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone());

    let mut window = Window::new(
        "Lady of Steel — preview jogável (motor)",
        WIN_W,
        WIN_H,
        WindowOptions {
            resize: false,
            ..Default::default()
        },
    )
    .expect("janela");
    window.set_target_fps(60);

    // `--scale 1` renders the 3-D at full 720p, `2` at half (upscaled). The
    // volume is the expensive part; half resolution still reads well.
    let scale: usize = args
        .iter()
        .position(|a| a == "--scale")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)
        .clamp(1, 4);
    let (render_w, render_h) = (WIN_W / scale, WIN_H / scale);
    let mut engine = Engine::new(load_glb(&model));
    engine.set_scene(0);
    engine.set_anim("idle");
    // sem painel duplo nem rótulos: é um jogo, não um filme
    let compose = Compose {
        split: false,
        labels: false,
        exposure: 1.0,
    };

    let mut player = Player {
        pos: v3(5.5, engine.ground(5.5, 4.5), 4.5),
        yaw: 0.6,
        vy: 0.0,
        speed: 0.0,
        grounded: true,
        clip: "idle",
        jump_in: -1.0,
    };
    let mut cam_yaw: f32 = 0.6;
    let mut cam_dist: f32 = 8.0;
    let mut cam_pitch: f32 = 0.22;
    let mut last_mouse: Option<(f32, f32)> = None;
    let mut upscale = Upscaler::new(render_w, render_h, WIN_W, WIN_H);
    let mut gpu = motor::gpu::Gpu::new(WIN_W, WIN_H);
    if let Some(g) = gpu.as_mut() {
        g.seed_fluid();
        eprintln!("motor: GPU (Metal)");
    } else {
        eprintln!("motor: GPU indisponível, CPU");
    }
    let mut clock = std::time::Instant::now();
    // `--frames N` closes by itself: used to smoke-test the loop
    let max_frames: usize = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let mut frame_no = 0usize;
    let demo = args.iter().any(|a| a == "--demo");
    let dump = args.iter().any(|a| a == "--dump");
    if dump {
        std::fs::create_dir_all("/tmp/demo").ok();
    }
    let mut acc_ms = 0.0f64;
    let shot: Option<PathBuf> = args
        .iter()
        .position(|a| a == "--shot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let shot_at: usize = std::env::var("MOTOR_SHOT_AT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(45);

    while window.is_open() && !window.is_key_down(Key::Escape) && frame_no < max_frames {
        frame_no += 1;
        let dt = clock.elapsed().as_secs_f32().clamp(0.0, 0.05);
        clock = std::time::Instant::now();

        // ---- câmera ---------------------------------------------------------
        if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Discard) {
            if window.get_mouse_down(MouseButton::Left) {
                if let Some((px, py)) = last_mouse {
                    cam_yaw -= (mx - px) * 0.008;
                    cam_pitch = (cam_pitch + (my - py) * 0.005).clamp(-0.15, 0.75);
                }
                last_mouse = Some((mx, my));
            } else {
                last_mouse = None;
            }
        }
        if let Some((_, wheel)) = window.get_scroll_wheel() {
            cam_dist = (cam_dist - wheel * 0.5).clamp(2.2, 12.0);
        }
        if window.is_key_down(Key::Q) {
            cam_yaw -= dt * 1.6;
        }
        if window.is_key_down(Key::E) {
            cam_yaw += dt * 1.6;
        }
        // a câmera assenta atrás dela quando ela anda (o mouse ainda manda)
        if player.speed > 0.2 && last_mouse.is_none() {
            let mut d = player.yaw - cam_yaw;
            while d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            }
            while d < -std::f32::consts::PI {
                d += std::f32::consts::TAU;
            }
            cam_yaw += d * (dt * 2.2).min(1.0);
        }
        if window.is_key_down(Key::R) {
            player.pos = v3(5.5, engine.ground(5.5, 4.5), 4.5);
            player.vy = 0.0;
            player.yaw = 0.6;
        }

        // ---- movimento ------------------------------------------------------
        let mut ix = 0.0f32;
        let mut iz = 0.0f32;
        if window.is_key_down(Key::W) || window.is_key_down(Key::Up) {
            iz += 1.0;
        }
        if window.is_key_down(Key::S) || window.is_key_down(Key::Down) {
            iz -= 1.0;
        }
        if window.is_key_down(Key::A) || window.is_key_down(Key::Left) {
            ix -= 1.0;
        }
        if window.is_key_down(Key::D) || window.is_key_down(Key::Right) {
            ix += 1.0;
        }
        let running = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
        // `--demo`: um roteiro de teste (parado, anda, vira, corre, pula)
        let (mut ix, mut iz, mut running, mut jump_now) =
            (ix, iz, running, window.is_key_down(Key::Space));
        if demo {
            let t = frame_no as f32 / 60.0;
            ix = 0.0;
            iz = 0.0;
            running = false;
            jump_now = false;
            if (1.0..3.0).contains(&t) {
                iz = 1.0;
            } else if (3.0..4.5).contains(&t) {
                iz = 1.0;
                ix = 0.6;
            } else if (4.5..6.5).contains(&t) {
                iz = 1.0;
                running = true;
            } else if (6.5..6.7).contains(&t) {
                jump_now = true;
            }
        }
        let _ = &mut ix;
        let want = v3(ix, 0.0, iz);
        let mag = (want.x * want.x + want.z * want.z).sqrt();
        let target_speed = if mag < 0.01 {
            0.0
        } else if running {
            engine.clip_speed("run")
        } else {
            engine.clip_speed("walk")
        };
        // direção relativa à câmera
        let (sy, cy) = cam_yaw.sin_cos();
        let dir = if mag > 0.01 {
            let fwd = v3(sy, 0.0, cy);
            let right = v3(cy, 0.0, -sy);
            ((fwd * (iz / mag)) + (right * (ix / mag))).norm()
        } else {
            v3(0.0, 0.0, 0.0)
        };
        player.speed += (target_speed - player.speed) * (dt * 9.0).min(1.0);
        if mag > 0.01 {
            let goal = dir.x.atan2(dir.z);
            let mut d = goal - player.yaw;
            while d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            }
            while d < -std::f32::consts::PI {
                d += std::f32::consts::TAU;
            }
            player.yaw += d * (dt * 11.0).min(1.0);
        }

        let step = dir * (player.speed * dt);
        let nx = player.pos.x + step.x;
        let nz = player.pos.z + step.z;
        // sem parede invisivel: o terreno existe em todo lugar, so limita
        // o mundo muito longe (mapa bugado era o clamp de 11 m)
        let limit = 60.0;
        player.pos.x = nx.clamp(-limit, limit);
        player.pos.z = nz.clamp(-limit, limit);

        // pulo
        // a antecipação do clipe roda antes do impulso: o agachar é o "game feel"
        if player.grounded && jump_now && player.jump_in < 0.0 {
            player.jump_in = 0.21;
            engine.set_anim("jump");
            player.clip = "jump";
        }
        if player.jump_in >= 0.0 {
            player.jump_in -= dt;
            if player.jump_in < 0.0 {
                player.vy = 3.88;
                player.grounded = false;
            }
        }
        player.vy -= 13.5 * dt;
        let ground = engine.ground(player.pos.x, player.pos.z);
        player.pos.y += player.vy * dt;
        if player.pos.y <= ground {
            player.pos.y = ground;
            player.vy = 0.0;
            player.grounded = true;
        } else {
            player.grounded = false;
        }

        // ---- clipe ----------------------------------------------------------
        let clip = if !player.grounded || player.jump_in >= 0.0 {
            "jump"
        } else if player.speed > 2.0 {
            "run"
        } else if player.speed > 0.12 {
            "walk"
        } else {
            "idle"
        };
        if clip != player.clip {
            player.clip = clip;
            engine.set_anim(clip);
        }
        let foot = engine.clip_speed(clip);
        engine.anim_rate = if foot > 0.01 {
            (player.speed / foot).clamp(0.35, 1.8)
        } else {
            1.0
        };

        // o corpo dela mexe a fumaça
        engine.stir_at(
            player.pos,
            dir.x * player.speed * 0.06,
            dir.z * player.speed * 0.06,
        );

        // ---- câmera atrás dela ---------------------------------------------
        let focus = v3(player.pos.x, player.pos.y + 0.85, player.pos.z);
        let (sy, cy) = cam_yaw.sin_cos();
        let want_eye = v3(
            focus.x - sy * cam_dist * (1.0 - cam_pitch * 0.25),
            focus.y + 0.62 + cam_dist * cam_pitch * 0.55,
            focus.z - cy * cam_dist * (1.0 - cam_pitch * 0.25),
        );
        // colisao da camera: se a linha focus->olho entra no morro, puxa a
        // camera para antes do primeiro ponto enterrado (era o clipping)
        let mut k = 1.0f32;
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let p = focus + (want_eye - focus) * t;
            if p.y < engine.ground(p.x, p.z) + 0.35 {
                k = (i as f32 - 1.0) / 10.0;
                break;
            }
        }
        let mut eye = focus + (want_eye - focus) * k.max(0.22);
        let floor = engine.ground(eye.x, eye.z) + 0.30;
        if eye.y < floor {
            eye.y = floor;
        }
        engine.cam_override = Some(Camera {
            eye,
            target: focus,
            fovy: 46.0,
        });
        engine.char_pos = player.pos;
        engine.char_yaw = player.yaw;

        // ---- simula e desenha ----------------------------------------------
        let dt = dt.min(1.0 / 20.0);
        if gpu.is_some() {
            engine.tick_anim(dt);
        } else {
            engine.update(dt);
        }
        let t0 = std::time::Instant::now();
        let buf = if let Some(g) = gpu.as_mut() {
            // fluid + volume live on the GPU; the character is rasterised here
            let mut gl = engine.scenes[engine.scene].look.clone();
            gl.fog_height = 1.5;
            let look = &gl;
            // o emissor segue o corpo dela, então a fumaça se mexe quando ela anda
            let look0 = &engine.scenes[engine.scene].look;
            let span = look0.span.max(1.0);
            let src = [
                (player.pos.x / span + 0.5).clamp(0.05, 0.95),
                (player.pos.z / span + 0.5).clamp(0.05, 0.95),
                0.05,
                0.05,
            ];
            g.step_fluid(1.0 / 60.0, src);
            // volume em quadro alternado: a névoa deriva devagar (0,14 m/s) e
            // reconstruir 256×80×256 todo quadro custa ~12 ms
            if frame_no.is_multiple_of(2) {
                g.build_volume(look, engine.time, frame_no as u32, player.pos);
            }
            let xform = motor::render::model_matrix(
                engine.glb.as_ref().unwrap(),
                player.pos,
                player.yaw,
                engine.char_height,
            );
            let cam = Camera {
                eye,
                target: focus,
                fovy: 46.0,
            };
            let _ = &xform;
            let model = motor::render::model_matrix(
                engine.glb.as_ref().unwrap(),
                player.pos,
                player.yaw,
                engine.char_height,
            );
            g.draw_char(
                engine.glb.as_ref().unwrap(),
                engine.anim.as_ref(),
                engine.anim_t,
                &model,
                eye,
                &cam,
                look.sun,
                false,
            );
            g.frame(eye, focus, look, player.pos, 1.0)
        } else {
            let frame = engine.frame(render_w, render_h, &compose);
            upscale.run(&frame.rgba, render_w, render_h)
        };
        if let Some(path) = &shot {
            if frame_no == shot_at {
                let mut rgba = Vec::with_capacity(WIN_W * WIN_H * 4);
                for p in &buf {
                    rgba.push(((p >> 16) & 255) as u8);
                    rgba.push(((p >> 8) & 255) as u8);
                    rgba.push((p & 255) as u8);
                    rgba.push(255);
                }
                if let Some(img) = image::RgbaImage::from_raw(WIN_W as u32, WIN_H as u32, rgba) {
                    img.save(path).ok();
                    println!("quadro salvo em {}", path.display());
                }
                break;
            }
        }
        if dump && frame_no.is_multiple_of(5) {
            let mut rgba = Vec::with_capacity(WIN_W * WIN_H * 4);
            for p in &buf {
                rgba.push(((p >> 16) & 255) as u8);
                rgba.push(((p >> 8) & 255) as u8);
                rgba.push((p & 255) as u8);
                rgba.push(255);
            }
            if let Some(img) = image::RgbaImage::from_raw(WIN_W as u32, WIN_H as u32, rgba) {
                img.save(format!("/tmp/demo/{:03}.png", frame_no / 5)).ok();
            }
        }
        let render_ms = t0.elapsed().as_millis();
        acc_ms += t0.elapsed().as_secs_f64() * 1000.0;

        if std::env::var("MOTOR_DEBUG").is_ok() && frame_no.is_multiple_of(15) {
            eprintln!(
                "f{:3} pos=({:+.2},{:+.2},{:+.2}) eye=({:+.2},{:+.2},{:+.2}) d={:.2} clip={} t={:.2} grounded={} speed={:.2}",
                frame_no, player.pos.x, player.pos.y, player.pos.z, eye.x, eye.y, eye.z,
                (eye - player.pos).len(), clip, engine.anim_t, player.grounded, player.speed
            );
        }
        window.set_title(&format!(
            "Lady of Steel — preview jogável · {} · {:.0} km/h · {:.0} ms/quadro",
            clip,
            player.speed * 3.6,
            render_ms as f32
        ));
        window
            .update_with_buffer(&buf, WIN_W, WIN_H)
            .expect("buffer");
    }
    if frame_no > 1 {
        eprintln!(
            "{} quadros · média {:.1} ms/quadro ({:.0} fps) a {}x{}",
            frame_no,
            acc_ms / frame_no as f64,
            1000.0 / (acc_ms / frame_no as f64),
            render_w,
            render_h
        );
    }
}

/// Bilinear upscale from the render resolution to the window.
struct Upscaler {
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
}

impl Upscaler {
    fn new(sw: usize, sh: usize, dw: usize, dh: usize) -> Upscaler {
        Upscaler { sw, sh, dw, dh }
    }

    fn run(&mut self, src: &[u8], sw: usize, sh: usize) -> Vec<u32> {
        debug_assert_eq!((sw, sh), (self.sw, self.sh));
        let mut out = vec![0u32; self.dw * self.dh];
        let sx = self.sw as f32 / self.dw as f32;
        let sy = self.sh as f32 / self.dh as f32;
        for y in 0..self.dh {
            let fy = (y as f32 + 0.5) * sy - 0.5;
            let y0 = fy.floor().clamp(0.0, (self.sh - 1) as f32) as usize;
            let y1 = (y0 + 1).min(self.sh - 1);
            let ty = (fy - y0 as f32).clamp(0.0, 1.0);
            for x in 0..self.dw {
                let fx = (x as f32 + 0.5) * sx - 0.5;
                let x0 = fx.floor().clamp(0.0, (self.sw - 1) as f32) as usize;
                let x1 = (x0 + 1).min(self.sw - 1);
                let tx = (fx - x0 as f32).clamp(0.0, 1.0);
                let p = |xx: usize, yy: usize| {
                    let i = (yy * self.sw + xx) * 4;
                    (src[i] as f32, src[i + 1] as f32, src[i + 2] as f32)
                };
                let (r00, g00, b00) = p(x0, y0);
                let (r10, g10, b10) = p(x1, y0);
                let (r01, g01, b01) = p(x0, y1);
                let (r11, g11, b11) = p(x1, y1);
                let mix = |a: f32, b: f32, c: f32, d: f32| {
                    (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty
                };
                let r = mix(r00, r10, r01, r11) as u32;
                let g = mix(g00, g10, g01, g11) as u32;
                let b = mix(b00, b10, b01, b11) as u32;
                out[y * self.dw + x] = (r << 16) | (g << 8) | b;
            }
        }
        out
    }
}
