//! The engine has to draw a frame without a GPU, a window or a model file.

use motor::{v3, Compose, Engine, M4};

#[test]
fn matrix_inverse_round_trips() {
    let m = M4::look_at(v3(1.0, 2.0, 3.0), v3(0.0, 0.5, 0.0), v3(0.0, 1.0, 0.0));
    let inv = m.inverse();
    let p = v3(0.3, -0.2, 1.1);
    let q = inv.point(m.point(p));
    assert!((q.x - p.x).abs() < 1e-4 && (q.y - p.y).abs() < 1e-4 && (q.z - p.z).abs() < 1e-4);
}

#[test]
fn rigid_inverse_moves_the_camera_back() {
    let eye = v3(2.0, 1.5, -3.0);
    let v = M4::look_at(eye, v3(0.0, 1.0, 0.0), v3(0.0, 1.0, 0.0));
    let p = v.inv_rigid().point(v3(0.0, 0.0, 0.0));
    assert!((p.x - eye.x).abs() < 1e-4 && (p.y - eye.y).abs() < 1e-4 && (p.z - eye.z).abs() < 1e-4);
}

#[test]
fn renders_a_frame_without_a_model() {
    let mut e = Engine::new(None);
    e.set_scene(0);
    for _ in 0..24 {
        e.update(1.0 / 60.0);
    }
    let f = e.frame(
        96,
        54,
        &Compose {
            split: true,
            labels: false,
            exposure: 1.0,
        },
    );
    assert_eq!(f.rgba.len(), 96 * 54 * 4);
    assert!(f.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let bright = f
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30)
        .count();
    assert!(bright > 96 * 54 / 4, "frame ficou preto");
}

#[test]
fn fluid_keeps_a_blob_alive() {
    let mut f = motor::fluid::Fluid::new(48, 48);
    f.add_density(0.5, 0.5, 0.08, 1.0);
    let before: f32 = f.d.iter().sum();
    for _ in 0..30 {
        f.step();
    }
    let after: f32 = f.d.iter().sum();
    assert!(
        after > before * 0.35,
        "a fumaça evaporou: {after} de {before}"
    );
}

#[test]
fn density_sample_stays_inside_the_grid() {
    let mut f = motor::fluid::Fluid::new(32, 32);
    f.add_density(0.5, 0.5, 0.1, 1.0);
    assert!(f.density_at(0.5, 0.5) > 0.1);
    assert_eq!(f.density_at(-1.0, 2.0), f.density_at(0.0, 1.0));
}
