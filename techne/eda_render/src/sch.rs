//! Renderização headless de folhas esquemáticas `.kicad_sch` (e `.teda`) com a
//! cena de esquemático do Kelvin (`kelvin_render::sch`): símbolos, fios, buses,
//! rótulos, folhas hierárquicas, moldura e legenda.

use crate::{extract_teda_rel, png_dimensions, validate_size, RenderError};
use kelvin_engine::geom::V2;
use kelvin_engine::project::drawing_sheet::DrawingSheet;
use kelvin_engine::project::project_file::ProjectFile;
use kelvin_engine::sch::{load_schematic, Schematic};
use kelvin_render::sch::{
    build_sheet_scene, kelvin_sheet_theme, sheet_nets, Connectivity, SchRenderSettings,
    SchematicSettings, SheetContext,
};
use kelvin_render::{Camera, Headless};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;
use techne_teda::{sha256_hex, TedaProject};

/// Unidades internas do esquemático Kelvin/KiCad: 10.000 IU por mm (1 mil = 254 IU).
pub const SCH_IU_PER_MM: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SchTheme {
    #[default]
    Kicad,
    KelvinDark,
    KelvinLight,
}

impl SchTheme {
    pub fn parse(s: &str) -> Result<Self, RenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kicad" => Ok(SchTheme::Kicad),
            "kelvin" | "kelvin-dark" | "dark" => Ok(SchTheme::KelvinDark),
            "kelvin-light" | "light" | "porcelain" => Ok(SchTheme::KelvinLight),
            other => Err(RenderError::InvalidConfig(format!(
                "tema de esquemático desconhecido {other:?} (use kicad, kelvin ou kelvin-light)"
            ))),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            SchTheme::Kicad => "kicad",
            SchTheme::KelvinDark => "kelvin",
            SchTheme::KelvinLight => "kelvin-light",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SchRenderConfig {
    pub width: u32,
    pub height: u32,
    /// Margem em fração do menor lado.
    pub margin: f64,
    /// Página (número, nome da folha, arquivo ou caminho hierárquico); None = raiz.
    pub sheet: Option<String>,
    pub theme: SchTheme,
}

impl Default for SchRenderConfig {
    fn default() -> Self {
        SchRenderConfig {
            width: 1600,
            height: 1200,
            margin: 0.03,
            sheet: None,
            theme: SchTheme::Kicad,
        }
    }
}

impl SchRenderConfig {
    pub fn validate(&self) -> Result<(), RenderError> {
        validate_size(self.width, self.height)?;
        if !self.margin.is_finite() || !(0.0..0.45).contains(&self.margin) {
            return Err(RenderError::InvalidConfig(format!(
                "margem {} inválida (use 0.0 a 0.45)",
                self.margin
            )));
        }
        Ok(())
    }
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
    pub fn with_sheet(mut self, sheet: impl Into<String>) -> Self {
        self.sheet = Some(sheet.into());
        self
    }
    pub fn with_theme(mut self, theme: SchTheme) -> Self {
        self.theme = theme;
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SchSheetInfo {
    pub page: String,
    pub name: Option<String>,
    pub file: Option<String>,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SchRenderMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub output_px_per_mm: f64,
    pub page_mm: [f64; 2],
    pub page_number: String,
    pub sheet_name: Option<String>,
    pub sheet_file: Option<String>,
    pub sheet_path: String,
    pub sheet_count: usize,
    pub sheets: Vec<SchSheetInfo>,
    pub primitives: usize,
    pub theme: String,
    pub backend: String,
    pub load_ms: f64,
    pub build_ms: f64,
    pub draw_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SchRenderOutput {
    pub png: Vec<u8>,
    pub meta: SchRenderMeta,
}

impl SchRenderOutput {
    pub fn save(&self, path: &Path) -> Result<(), RenderError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| RenderError::Io(e.to_string()))?;
            }
        }
        fs::write(path, &self.png).map_err(|e| RenderError::Io(format!("{}: {e}", path.display())))
    }
}

/// Esquema raiz preservado em `source/` de um `.teda`.
pub fn schematic_source_rel(proj: &TedaProject) -> Option<String> {
    let normalize = |s: &str| -> String {
        if s.starts_with("source/") {
            s.to_string()
        } else {
            format!("source/{s}")
        }
    };
    if let Some(project) = proj.documents.get("project.json") {
        let sheets = project
            .pointer("/import/files/schematics")
            .and_then(|v| v.as_object())
            .or_else(|| {
                project
                    .pointer("/import/schematics")
                    .and_then(|v| v.as_object())
            });
        if let Some(sheets) = sheets {
            // Prefere a folha raiz (doc == schematic.json), senão a primeira em ordem.
            let root = sheets
                .values()
                .find(|v| v.get("doc").and_then(|d| d.as_str()) == Some("schematic.json"))
                .or_else(|| sheets.values().next());
            if let Some(src) = root.and_then(|v| v.get("source")).and_then(|s| s.as_str()) {
                return Some(normalize(src));
            }
        }
        if project.pointer("/source_format").and_then(|v| v.as_str()) == Some("kicad_sch") {
            if let Some(src) = project.pointer("/import/source").and_then(|v| v.as_str()) {
                return Some(normalize(src));
            }
        }
    }
    proj.blobs
        .keys()
        .find(|k| k.starts_with("source/") && k.ends_with(".kicad_sch"))
        .cloned()
}

fn sheet_infos(schematic: &Schematic, text_vars: &[(String, String)]) -> Vec<SchSheetInfo> {
    schematic
        .hierarchy
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let ctx = SheetContext::new(schematic, i, text_vars);
            let name = ctx.sheet_names.last().cloned().filter(|s| !s.is_empty());
            let file = Some(ctx.file_name()).filter(|s| !s.is_empty());
            SchSheetInfo {
                page: path.page_number.clone(),
                name,
                file,
                path: ctx.path_human_readable(),
            }
        })
        .collect()
}

fn select_sheet(sheets: &[SchSheetInfo], wanted: Option<&str>) -> Result<usize, RenderError> {
    let Some(w) = wanted.map(str::trim).filter(|w| !w.is_empty()) else {
        return Ok(0);
    };
    let matches = |s: &SchSheetInfo| {
        s.page == w
            || s.path == w
            || s.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(w))
            || s.file.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(w))
    };
    if let Some(i) = sheets.iter().position(matches) {
        return Ok(i);
    }
    let list: Vec<String> = sheets
        .iter()
        .map(|s| {
            let mut label = format!("{} {}", s.page, s.name.clone().unwrap_or_default());
            if let Some(f) = &s.file {
                label.push_str(&format!(" ({f})"));
            }
            label.trim().to_string()
        })
        .collect();
    Err(RenderError::InvalidConfig(format!(
        "folha {w:?} não encontrada; páginas: {}",
        list.join(", ")
    )))
}

fn render_sch_with(
    gpu: &mut Headless,
    schematic_path: &Path,
    display_source: &str,
    cfg: &SchRenderConfig,
    backend_tag: Option<&str>,
) -> Result<SchRenderOutput, RenderError> {
    cfg.validate()?;
    let t0 = Instant::now();
    let project_path = schematic_path.with_extension("kicad_pro");
    let project = fs::read_to_string(&project_path)
        .ok()
        .and_then(|t| ProjectFile::load(&t).ok());
    let settings = project
        .as_ref()
        .map_or_else(SchematicSettings::default, SchematicSettings::from_project);
    let project_name = project_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("esquema")
        .to_string();
    let schematic = load_schematic(schematic_path, &project_name)
        .map_err(|e| RenderError::Load(format!("{display_source}: {e}")))?;
    let mut warnings: Vec<String> = schematic
        .errors
        .iter()
        .map(|e| format!("{e:?}"))
        .take(16)
        .collect();
    if schematic.errors.len() > warnings.len() {
        warnings.push(format!(
            "mais {} erros de carga no esquemático",
            schematic.errors.len() - warnings.len()
        ));
    }
    let sheets = sheet_infos(&schematic, &settings.text_vars);
    let index = select_sheet(&sheets, cfg.sheet.as_deref())?;
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let mut context = SheetContext::new(&schematic, index, &settings.text_vars);
    context.drawing_sheet = DrawingSheet::default_sheet();
    let mut connectivity = Connectivity::defaults(&settings);
    let nets = sheet_nets(&schematic, project.as_ref(), &settings);
    if let Some(sheet) = nets.get(index) {
        sheet.apply(&mut connectivity);
    }
    let mut render = SchRenderSettings::editor(&settings);
    match cfg.theme {
        SchTheme::Kicad => {}
        SchTheme::KelvinDark => {
            render.layer_colors = kelvin_sheet_theme(true)
                .into_iter()
                .collect::<HashMap<_, _>>();
        }
        SchTheme::KelvinLight => {
            render.layer_colors = kelvin_sheet_theme(false)
                .into_iter()
                .collect::<HashMap<_, _>>();
        }
    }
    let mut built = build_sheet_scene(&context, &render, &settings, &connectivity);
    let page_size = built.page_size;
    if page_size.x <= 0 || page_size.y <= 0 {
        return Err(RenderError::Load(format!(
            "{display_source}: folha com página vazia"
        )));
    }
    let primitives = built.scene.primitive_count();
    let size = (cfg.width, cfg.height);
    let margin_px = cfg.margin * f64::from(size.0.min(size.1));
    let camera = Camera::fit(V2::ZERO, page_size, size, margin_px);
    let build_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let png = gpu.png(&mut built.scene, &camera, size);
    let draw_ms = t2.elapsed().as_secs_f64() * 1000.0;
    if png.is_empty() {
        return Err(RenderError::Gpu("renderizador devolveu PNG vazio".into()));
    }
    if png_dimensions(&png) != Some(size) {
        return Err(RenderError::Gpu(format!(
            "PNG fora do tamanho esperado {size:?}"
        )));
    }
    let current = &sheets[index];
    let backend = match backend_tag {
        Some(tag) => format!("kelvin-wgpu/sch/{tag}"),
        None => "kelvin-wgpu/sch".to_string(),
    };
    let meta = SchRenderMeta {
        source: display_source.to_string(),
        width: cfg.width,
        height: cfg.height,
        output_px_per_mm: camera.pixels_per_nm * SCH_IU_PER_MM,
        page_mm: [
            f64::from(page_size.x) / SCH_IU_PER_MM,
            f64::from(page_size.y) / SCH_IU_PER_MM,
        ],
        page_number: current.page.clone(),
        sheet_name: current.name.clone(),
        sheet_file: current.file.clone(),
        sheet_path: current.path.clone(),
        sheet_count: sheets.len(),
        sheets,
        primitives,
        theme: cfg.theme.name().to_string(),
        backend,
        load_ms,
        build_ms,
        draw_ms,
        png_bytes: png.len(),
        png_sha256: sha256_hex(&png),
        warnings,
    };
    Ok(SchRenderOutput { png, meta })
}

impl crate::PcbRenderer {
    /// Renderiza um `.kicad_sch` reutilizando o dispositivo wgpu.
    pub fn render_sch(
        &mut self,
        path: &Path,
        cfg: &SchRenderConfig,
    ) -> Result<SchRenderOutput, RenderError> {
        let name = path.display().to_string();
        let gpu = self.gpu_mut()?;
        render_sch_with(gpu, path, &name, cfg, None)
    }

    /// Renderiza uma folha esquemática preservada em um `.teda`.
    pub fn render_teda_sch(
        &mut self,
        path: &Path,
        cfg: &SchRenderConfig,
    ) -> Result<SchRenderOutput, RenderError> {
        let proj = TedaProject::load(path).map_err(|e| RenderError::Teda(e.to_string()))?;
        let extracted = extract_teda_rel(
            &proj,
            schematic_source_rel(&proj),
            "esquemático",
            "projeto não tem esquemático KiCad preservado em source/",
        )?;
        let display = format!("{}#source/{}", path.display(), extracted.rel);
        let gpu = self.gpu_mut()?;
        render_sch_with(gpu, &extracted.path, &display, cfg, Some("teda"))
    }
}

/// Renderiza um `.kicad_sch` criando um dispositivo novo.
pub fn render_sch_file(path: &Path, cfg: &SchRenderConfig) -> Result<SchRenderOutput, RenderError> {
    let mut gpu = Headless::new().map_err(RenderError::Gpu)?;
    let name = path.display().to_string();
    render_sch_with(&mut gpu, path, &name, cfg, None)
}

/// Renderiza o esquemático raiz preservado em um `.teda`.
pub fn render_teda_sch_file(
    path: &Path,
    cfg: &SchRenderConfig,
) -> Result<SchRenderOutput, RenderError> {
    let mut gpu = Headless::new().map_err(RenderError::Gpu)?;
    let proj = TedaProject::load(path).map_err(|e| RenderError::Teda(e.to_string()))?;
    let extracted = extract_teda_rel(
        &proj,
        schematic_source_rel(&proj),
        "esquemático",
        "projeto não tem esquemático KiCad preservado em source/",
    )?;
    let display = format!("{}#source/{}", path.display(), extracted.rel);
    render_sch_with(&mut gpu, &extracted.path, &display, cfg, Some("teda"))
}
