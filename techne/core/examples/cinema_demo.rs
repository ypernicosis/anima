//! Creates a small vault with a unified cinema project for manual review and
//! the evidence screenshots:
//!
//! `cargo run -p techne_core --example cinema_demo -- <vault-dir>`

use std::path::Path;
use techne_core::anim2d::Animation2D;
use techne_core::anim3d::{CameraPose, LightAnim, Stage3D};
use techne_core::board::compose::{thumbnail_png, Pictures};
use techne_core::board::doc::BoardDoc;
use techne_core::board::tile::DabMode;
use techne_core::color::ColorGrade;
use techne_core::compositor::{
    Animated, Comp, Interp as CompInterp, LayerKind, ShapeKind, ShapeSpec, TextSpec,
};
use techne_core::model::anim::Interp;
use techne_core::model::io as mio;
use techne_core::model::{Main, Primitive, Transform};
use techne_core::native::{Kind, Package};
use techne_core::nle::{
    Clip, ClipSource, ExportSettings, NleTimeline, TrackKind, Transition, TransitionKind,
};
use motor::math::v3;

fn main() {
    let root = std::env::args().nth(1).expect("uso: cinema_demo <vault-dir>");
    let root = Path::new(&root);
    std::fs::create_dir_all(root.join("Modelos")).unwrap();
    std::fs::create_dir_all(root.join("Storyboard")).unwrap();
    std::fs::create_dir_all(root.join("Midia")).unwrap();
    std::fs::create_dir_all(root.join("Filmes")).unwrap();

    // 1) 3D model from the visual studio
    let mut main = Main::new();
    let cube = main.add_primitive(Primitive::Cube, 1.6);
    if let Some(o) = main.object_mut(cube) {
        o.name = "cubo".into();
        o.color = [0.85, 0.55, 0.25];
    }
    let sphere = main.add_primitive(Primitive::Sphere, 0.7);
    if let Some(o) = main.object_mut(sphere) {
        o.name = "esfera".into();
        o.transform.location = v3(1.7, 0.0, 0.4);
        o.color = [0.35, 0.65, 0.85];
    }
    mio::save(&main, &root.join("Modelos/cena.tmodel")).unwrap();

    // 2) storyboard with three drawings and holds
    let mut doc = BoardDoc::new(
        "animatic",
        1280,
        720,
        "#2a2e35",
        8,
    );
    for (i, (x, y, color)) in [(200.0f32, 260.0f32, [230u8, 90, 60]), (640.0, 360.0, [240, 200, 80]), (980.0, 460.0, [80, 180, 230])].iter().enumerate() {
        if i > 0 {
            doc.add_frame(i);
        }
        doc.board["frames"][i]["duration"] = serde_json::json!(8);
        doc.board["frames"][i]["name"] = serde_json::json!(format!("pose {}", i + 1));
        let layer = doc.active_layer(i);
        doc.layer_mut(&layer)["name"] = serde_json::json!("line art");
        for (dx, dy, r) in [(0.0, 0.0, 70.0), (150.0, -40.0, 45.0), (-120.0, 60.0, 38.0)] {
            doc.tile_mut(&layer, 0, 0).dab(x + dx, y + dy, r, 1.0, *color, 1.0, DabMode::Over);
        }
    }
    let mut pics = Pictures::default();
    doc.save(&root.join("Storyboard/desenho.storyboard"), |d, i| thumbnail_png(d, &mut pics, i)).unwrap();

    // 3) sample video and audio
    if let Some(ff) = techne_core::board::export::ffmpeg_path() {
        let _ = techne_core::util::command(&ff)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=12:duration=2", "-pix_fmt", "yuv420p"])
            .arg(root.join("Midia/video.mp4"))
            .status();
    }
    let rate = 48000u32;
    let mut tone = vec![0.0f32; rate as usize * 4];
    for i in 0..rate as usize * 2 {
        let v = (i as f32 / rate as f32 * 220.0 * std::f32::consts::TAU).sin() * 0.15;
        tone[i * 2] = v;
        tone[i * 2 + 1] = v;
    }
    let _ = techne_core::daw::render::write_wav(&root.join("Midia/tom.wav"), &tone, rate, techne_core::daw::render::Depth::Pcm16);

    // 4) unified cinema project
    let mut comp = Comp::new("demo cinema unificado", 1280, 720, 12.0, 4.0);
    comp.background = [0.07, 0.08, 0.10, 1.0];
    // motion layers
    let bg = comp.add(LayerKind::Solid { color: [0.10, 0.12, 0.16] });
    comp.layers[bg].name = "fundo".into();
    let rect = comp.add(LayerKind::Shape {
        shape: ShapeSpec { kind: ShapeKind::Rect { w: 420.0, h: 240.0, round: 24.0 }, fill: [0.30, 0.55, 0.72, 1.0], ..Default::default() },
    });
    comp.layers[rect].name = "plano azul".into();
    comp.layers[rect].transform.position = Animated::new([640.0, 360.0]);
    comp.layers[rect].transform.position.set(0.0, [420.0, 360.0], CompInterp::EaseInOut);
    comp.layers[rect].transform.position.set(0.9, [640.0, 360.0], CompInterp::EaseInOut);
    comp.layers[rect].opacity.set(0.0, 0.0, CompInterp::Linear);
    comp.layers[rect].opacity.set(0.25, 100.0, CompInterp::Linear);
    let title = comp.add(LayerKind::Text {
        text: TextSpec { text: "cinema".into(), size: 160.0, fill: [0.96, 0.94, 0.89, 1.0], ..Default::default() },
    });
    comp.layers[title].name = "título motion".into();
    comp.layers[title].transform.position = Animated::new([640.0, 360.0]);
    comp.layers[title].opacity.set(0.1, 0.0, CompInterp::EaseInOut);
    comp.layers[title].opacity.set(0.5, 100.0, CompInterp::EaseInOut);

    // 3D stage with object/camera/light keys
    let mut stage = Stage3D::from_source(root, 1, "cena 3d", "Modelos/cena.tmodel").unwrap();
    stage.duration = 2.0;
    stage.background = [0.08, 0.09, 0.12, 1.0];
    stage.key_object("cubo", 0.0, &Transform { location: v3(-1.4, 0.0, 0.0), rotation: v3(0.0, 0.0, 0.0), scale: v3(1.0, 1.0, 1.0) }, Interp::Linear);
    stage.key_object("cubo", 1.0, &Transform { location: v3(0.6, 0.0, 0.4), rotation: v3(15.0, 140.0, 0.0), scale: v3(1.0, 1.0, 1.0) }, Interp::Ease);
    stage.key_object("cubo", 2.0, &Transform { location: v3(0.6, 0.0, 0.4), rotation: v3(15.0, 360.0, 0.0), scale: v3(1.0, 1.0, 1.0) }, Interp::Linear);
    stage.key_camera(0.0, &CameraPose { location: [5.2, -6.8, 3.6], target: [0.0, 0.0, 0.0], fov: 42.0, ortho: false }, Interp::Linear);
    stage.key_camera(2.0, &CameraPose { location: [4.2, -5.8, 3.0], target: [0.3, 0.0, 0.2], fov: 38.0, ortho: false }, Interp::Ease);
    let li = stage.add_light(LightAnim { name: "sol".into(), intensity: 1.0, color: [1.0, 0.93, 0.82], ..Default::default() });
    stage.lights[li].intensity_keys.insert(techne_core::anim::TrackKey::new(0.0, 1.0, Interp::Linear));
    stage.lights[li].intensity_keys.insert(techne_core::anim::TrackKey::new(2.0, 0.75, Interp::Ease));
    comp.stages3d.push(stage);

    // 2D animation with onion/light table and three held drawings
    let mut anim = Animation2D::from_source(root, 1, "desenho 2d", "Storyboard/desenho.storyboard").unwrap();
    anim.onion = true;
    anim.onion_before = 1;
    anim.onion_after = 1;
    anim.light_table = true;
    anim.loop_start = 0;
    anim.loop_end = 2;
    comp.anim2d.push(anim);

    // unified timeline
    let mut tl = NleTimeline::new();
    let v1 = tl.add_track(TrackKind::Video, "V1");
    tl.add_clip(v1, Clip::new("motion", ClipSource::Motion, 0.0, 1.0));
    let s3 = tl.add_clip(v1, Clip::new("cena 3d", ClipSource::Stage3D { stage: 1 }, 1.0, 1.0)).unwrap();
    tl.set_transition_in(s3, Some(Transition::new(TransitionKind::CrossDissolve, 0.25)));
    let s2 = tl.add_clip(v1, Clip::new("desenho 2d", ClipSource::Animation2D { anim: 1 }, 2.0, 1.0)).unwrap();
    tl.set_transition_in(s2, Some(Transition::new(TransitionKind::DipToBlack, 0.2)));
    let sv = tl.add_clip(v1, Clip::new("vídeo", ClipSource::Video { path: "Midia/video.mp4".into() }, 3.0, 1.0)).unwrap();
    tl.set_transition_in(sv, Some(Transition::new(TransitionKind::CrossDissolve, 0.25)));
    let v2 = tl.add_track(TrackKind::Video, "V2");
    tl.add_title(
        v2,
        TextSpec { text: "techne cinema".into(), size: 54.0, fill: [0.96, 0.94, 0.89, 0.95], ..Default::default() },
        0.4,
        3.2,
    );
    let a1 = tl.add_track(TrackKind::Audio, "A1");
    if root.join("Midia/tom.wav").is_file() {
        let ac = tl.add_clip(a1, Clip::new("tom", ClipSource::Audio { path: "Midia/tom.wav".into() }, 0.0, 4.0)).unwrap();
        if let Some(c) = tl.clip_mut(ac) {
            c.volume = 0.6;
            c.fade_in = 0.3;
            c.fade_out = 0.6;
        }
    }
    tl.master_grade = ColorGrade { contrast: 1.06, saturation: 1.05, ..Default::default() };
    comp.edit = Some(tl);
    comp.export = ExportSettings { codec: "h264".into(), bitrate_kbps: 8000, crf: 18, width: Some(1920), height: Some(1080), audio_bitrate_kbps: 192 };

    let pkg = Package::new(Kind::Cinema, &comp.name, serde_json::to_value(&comp).unwrap())
        .with_source("Filmes/demo-cinema.tcinema");
    pkg.save(&root.join("Filmes/demo-cinema.tcinema")).unwrap();
    println!("vault de demonstração pronto em {}", root.display());
}
