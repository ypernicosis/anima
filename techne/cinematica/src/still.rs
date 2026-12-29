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
    /// Amostragem adaptativa do Cycles-Rust (para quando o erro relativo estimado
    /// fica abaixo de 2%); `false` mantém o orçamento fixo de `spp`.
    pub adaptive: bool,
    /// Denoiser nativo À-Trous do Cycles-Rust, aplicado depois da amostragem.
    pub denoise: bool,
    /// Usa o view transform AgX (equivalente ao OCIO do Blender) no lugar do
    /// grau de filme `grade`. A névoa/atmosfera continua sendo aplicada antes.
    pub agx: bool,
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
            adaptive: false,
            denoise: false,
            agx: false,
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
    let mut fr = if opts.adaptive || opts.denoise {
        let adaptive = render::AdaptiveOpts {
            enabled: opts.adaptive,
            threshold: 0.02,
            min_spp: opts.spp.clamp(1, 4).min(opts.spp.max(1)),
            max_spp: opts.spp.max(1),
            check_every: 4,
        };
        let denoise = if opts.denoise {
            render::DenoiseOpts::new(2, 0.65)
        } else {
            render::DenoiseOpts::default()
        };
        render::render_adaptive(
            &sc,
            &project.shot,
            project,
            &maps,
            frame,
            opts.width,
            adaptive,
            denoise,
            &|f| progress(0.15 + 0.75 * f, "cycles adaptativo"),
        )
        .frame
    } else {
        render::render(
            &sc,
            &project.shot,
            project,
            &maps,
            frame,
            opts.width,
            opts.spp,
            &|f| progress(0.15 + 0.75 * f, "cycles"),
        )
    };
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
    if opts.agx {
        progress(0.95, "AgX");
        crate::agx::agx_display_slice(&mut fr.rgb, fr.w, fr.h, 0.0, crate::agx::AgxLook::None);
    } else if opts.grade {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_cycles_aceita_adaptativo_denoise_e_agx() {
        let project = Project::default();
        let opts = StillOpts {
            width: 48,
            spp: 2,
            frame: Some(1.0),
            haze: false,
            grade: false,
            bits: 8,
            adaptive: true,
            denoise: true,
            agx: true,
        };
        let still = render_still(&project, Path::new("."), &opts, &|_, _| {})
            .expect("still mínimo com Cycles adaptativo/denoise/AgX");
        assert_eq!(still.w, 48);
        assert!(still.h > 0);
        assert_eq!(still.rgb.len(), still.w * still.h);
        assert!(still
            .rgb
            .iter()
            .flatten()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
    }
}
