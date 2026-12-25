//! One still, end to end, the way the kit's `look_test.sh` / harbour-still chain does it:
//! generate maps → build the scene → render the HDR beauty (`render`) → haze (`atmos`) → grade
//! (`grade`) → PNG (16-bit by default). Used by the dev studio's engine tab and by the CLI example.
//!
//! OWNER: artista IMAGEM (keep `StillOpts`, `Still`, `render_still`, `Still::save_png`).

use crate::atmos;
use crate::grade;
use crate::project::Project;
use crate::render;
use crate::scene;
use crate::texture::Maps;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct StillOpts {
    /// output width in pixels (height follows shot.aspect)
    pub width: usize,
    /// samples per pixel
    pub spp: u32,
    /// frame (1..=shot.frames); None = the middle frame
    pub frame: Option<f32>,
    pub haze: bool,
    pub grade: bool,
    /// 16 or 8
    pub bits: u8,
}

impl Default for StillOpts {
    fn default() -> Self {
        StillOpts {
            width: 1280,
            spp: 16,
            frame: None,
            haze: true,
            grade: true,
            bits: 16,
        }
    }
}

/// Display-referred picture ready to save (values 0..1 in sRGB).
#[derive(Clone)]
pub struct Still {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Still {
    pub fn save_png(&self, path: &Path, bits: u8) -> Result<(), String> {
        grade::save_png(path, self.w, self.h, &self.rgb, bits)
    }
}

/// The whole chain for one frame. `progress` receives 0..1 and a short stage label.
pub fn render_still(
    project: &Project,
    root: &Path,
    opts: &StillOpts,
    progress: &(dyn Fn(f32, &str) + Sync),
) -> Result<Still, String> {
    let frame = opts.frame.unwrap_or_else(|| project.default_frame());
    // Procedural maps only matter when something is shaded; a sky-only project skips them.
    let has_scene = project.scene.objects.iter().any(|e| e.visible());
    let maps = if has_scene {
        progress(0.0, "mapas procedurais");
        Maps::generate()
    } else {
        progress(0.0, "céu (cena vazia)");
        Maps::default()
    };
    progress(0.05, "cena");
    let sc = scene::build(project, root, &|f, s| progress(0.05 + 0.10 * f, s));
    progress(0.15, "render");
    let mut fr = render::render(
        &sc,
        &project.shot,
        project,
        &maps,
        frame,
        opts.width,
        opts.spp,
        &|f| progress(0.15 + 0.75 * f, "render"),
    );
    if opts.haze {
        progress(0.90, "névoa");
        atmos::apply(
            &mut fr,
            &project.shot,
            &project.look.haze,
            &sc,
            project,
            &maps,
        );
    }
    if opts.grade {
        progress(0.95, "grau");
        grade::grade(
            &mut fr.rgb,
            fr.w,
            fr.h,
            &project.look.grade,
            frame.round() as u32,
        );
    }
    progress(1.0, "pronto");
    Ok(Still {
        w: fr.w,
        h: fr.h,
        rgb: fr.rgb,
    })
}
