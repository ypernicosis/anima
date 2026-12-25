// Port of KiCad 10.0.8 common/jobs/job_rc.*, job_pcb_drc.*, job_sch_erc.*, job_pcb_render.*, job_pcb_import.*,
// job_*_upgrade.*, job_fp_export_svg.*, job_sym_export_svg.*, job_export_sch_*.*, job_special_*.*.

use crate::jobs::pcb::PcbPlot;
use crate::{job_params, json_enum};

json_enum! {
    pub enum RcUnits { Inch = "in", Mm = "mm", Mils = "mils" }
}
json_enum! {
    pub enum RcFormat { Report = "report", Json = "json" }
}

pub const RPT_SEVERITY_ERROR: i32 = 0x20;
pub const RPT_SEVERITY_WARNING: i32 = 0x10;
pub const RPT_SEVERITY_EXCLUSION: i32 = 0x04;

job_params! {
    pub struct RulesCheck {
        param units: RcUnits = "units" => RcUnits::Mm;
        param severity: i32 = "severity" => RPT_SEVERITY_ERROR | RPT_SEVERITY_WARNING;
        param format: RcFormat = "format" => RcFormat::Report;
        param exit_code_violations: bool = "fail_on_error" => true;
        plain filename: String = String::new();
    }
}

job_params! {
    pub struct PcbDrc {
        base: false;
        parent rc: RulesCheck;
        param parity: bool = "parity" => true;
        param report_all_track_errors: bool = "report_all_track_errors" => false;
        param refill_zones: bool = "refill_zones" => false;
        param save_board: bool = "save_board" => false;
        plain input_was_empty: bool = false;
    }
}

job_params! {
    pub struct SchErc {
        base: false;
        parent rc: RulesCheck;
    }
}

json_enum! {
    pub enum RenderFormat { Jpeg = "jpeg", Png = "png" }
}
// Forced by KiCad: it writes JobSettings as the first table entry, because it is not in the serialization table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderQuality {
    #[default]
    Basic,
    High,
    User,
    JobSettings,
}

impl crate::jobs::params::Param for RenderQuality {
    const EXPECTED: &'static str = "an enumeration name";
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        Some(match value.as_str() {
            Some("high") => RenderQuality::High,
            Some("user") => RenderQuality::User,
            _ => RenderQuality::Basic,
        })
    }
    fn to_json(&self) -> serde_json::Value {
        serde_json::Value::String(
            match self {
                RenderQuality::High => "high",
                RenderQuality::User => "user",
                RenderQuality::Basic | RenderQuality::JobSettings => "basic",
            }
            .to_string(),
        )
    }
}
json_enum! {
    pub enum RenderSide { Back = "back", Bottom = "bottom", Front = "front", Left = "left", Right = "right", Top = "top" }
}
json_enum! {
    pub enum RenderBackground { Default = "default", Opaque = "opaque", Transparent = "transparent" }
}

pub const RENDER_QUALITY_NAMES: [&str; 4] = ["basic", "high", "user", "job_settings"];
pub const RENDER_SIDE_NAMES: [&str; 6] = ["top", "bottom", "left", "right", "front", "back"];
pub const RENDER_BACKGROUND_NAMES: [&str; 3] = ["default", "transparent", "opaque"];

job_params! {
    pub struct PcbRender {
        base: false;
        param format: RenderFormat = "format" => RenderFormat::Png;
        param appearance_preset: String = "preset" => String::new();
        param use_board_stackup_colors: bool = "use_board_stackup_colors" => true;
        param quality: RenderQuality = "quality" => RenderQuality::Basic;
        param bg_style: RenderBackground = "bg_style" => RenderBackground::Default;
        param side: RenderSide = "side" => RenderSide::Top;
        param zoom: f64 = "zoom" => 1.0;
        param perspective: bool = "perspective" => false;
        param floor: bool = "floor" => false;
        param anti_alias: bool = "anti_alias" => true;
        param post_process: bool = "post_process" => false;
        param procedural_textures: bool = "procedural_textures" => false;
        param width: i32 = "width" => 0;
        param height: i32 = "height" => 0;
        param pivot_x: f64 = "pivot_x" => 0.0;
        param pivot_y: f64 = "pivot_y" => 0.0;
        param pivot_z: f64 = "pivot_z" => 0.0;
        param pan_x: f64 = "pan_x" => 0.0;
        param pan_y: f64 = "pan_y" => 0.0;
        param pan_z: f64 = "pan_z" => 0.0;
        param rotation_x: f64 = "rotation_x" => 0.0;
        param rotation_y: f64 = "rotation_y" => 0.0;
        param rotation_z: f64 = "rotation_z" => 0.0;
        param light_top_intensity: [f64; 3] = "light_top_intensity" => [0.0; 3];
        param light_bottom_intensity: [f64; 3] = "light_bottom_intensity" => [0.0; 3];
        param light_side_intensity: [f64; 3] = "light_side_intensity" => [0.5; 3];
        param light_camera_intensity: [f64; 3] = "light_camera_intensity" => [0.0; 3];
        param light_side_elevation: i32 = "light_side_elevation" => 60;
        param variant: String = "variant" => String::new();
        plain filename: String = String::new();
    }
}

json_enum! {
    pub enum ImportFormat {
        Auto = "auto",
        PadsAscii = "pads",
        Altium = "altium",
        Eagle = "eagle",
        Cadstar = "cadstar",
        Fabmaster = "fabmaster",
        Pcad = "pcad",
        Solidworks = "solidworks",
    }
}
json_enum! {
    pub enum ImportReportFormat { None = "none", Json = "json", Text = "text" }
}

job_params! {
    pub struct PcbImport {
        base: false;
        param format: ImportFormat = "format" => ImportFormat::Auto;
        param report_format: ImportReportFormat = "report_format" => ImportReportFormat::None;
        param report_file: String = "report_file" => String::new();
        plain input_file: String = String::new();
    }
}

job_params! {
    pub struct PcbUpgrade {
        base: false;
        plain filename: String = String::new();
        plain force: bool = false;
    }
}

job_params! {
    pub struct SchUpgrade {
        base: false;
        plain filename: String = String::new();
        plain force: bool = false;
    }
}

job_params! {
    pub struct FpUpgrade {
        base: true;
        plain library_path: String = String::new();
        plain output_library_path: String = String::new();
        plain force: bool = false;
    }
}

job_params! {
    pub struct SymUpgrade {
        base: false;
        plain library_path: String = String::new();
        plain output_library_path: String = String::new();
        plain force: bool = false;
    }
}

job_params! {
    pub struct FpExportSvg {
        base: true;
        parent plot: PcbPlot;
        plain library_path: String = String::new();
        plain footprint: String = String::new();
        plain color_theme: String = String::new();
        after_default |job| {
            job.plot.black_and_white = false;
            job.plot.sketch_pads_on_fab_layers = false;
            job.plot.hide_dnp_fps_on_fab_layers = false;
            job.plot.sketch_dnp_fps_on_fab_layers = true;
            job.plot.crossout_dnp_fps_on_fab_layers = true;
        }
    }
}

job_params! {
    pub struct SymExportSvg {
        base: true;
        plain library_path: String = String::new();
        plain symbol: String = String::new();
        plain output_directory: String = String::new();
        plain color_theme: String = String::new();
        plain black_and_white: bool = false;
        plain include_hidden_pins: bool = false;
        plain include_hidden_fields: bool = false;
    }
}

json_enum! {
    pub enum SchPageSize { Auto = "auto", A4 = "A4", A = "A" }
}
json_enum! {
    pub enum SchPlotFormat { Hpgl = "hpgl", Pdf = "pdf", Post = "post", Svg = "svg", Dxf = "dxf" }
}

job_params! {
    pub struct SchPlotLevel {
        param plot_format: SchPlotFormat = "format" => SchPlotFormat::Pdf;
        param drawing_sheet: String = "drawing_sheet" => String::new();
        param plot_all: bool = "plot_all" => true;
        param plot_drawing_sheet: bool = "plot_drawing_sheet" => true;
        param black_and_white: bool = "black_and_white" => false;
        param show_hop_over: bool = "show_hop_over" => false;
        param page_size_select: SchPageSize = "page_size" => SchPageSize::Auto;
        param use_background_color: bool = "use_background_color" => true;
        param min_pen_width: i32 = "min_pen_width" => 847;
        param pdf_property_popups: bool = "pdf_property_popups" => true;
        param pdf_hierarchical_links: bool = "pdf_hierarchical_links" => true;
        param pdf_metadata: bool = "pdf_metadata" => true;
        param theme: String = "color_theme" => String::new();
        param variant: String = "variant_name" => String::new();
        param variant_names: Vec<String> = "variant_names" => Vec::new();
        plain filename: String = String::new();
        plain default_font: String = String::new();
        plain plot_pages: Vec<String> = Vec::new();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportSchPlot {
    pub base: crate::jobs::params::JobBase,
    pub plot: SchPlotLevel,
    pub earlier_plots: Vec<SchPlotLevel>,
}

impl crate::jobs::params::JobChoices for ExportSchPlot {
    fn option_choices(&self, key: &str) -> Option<Vec<serde_json::Value>> {
        SchPlotLevel::choices(key)
    }
}

impl ExportSchPlot {
    pub fn new(format: SchPlotFormat) -> ExportSchPlot {
        let output_is_directory = format != SchPlotFormat::Pdf;
        let mut plot = SchPlotLevel::default();
        plot.plot_format = format;
        ExportSchPlot { base: crate::jobs::params::JobBase::new(output_is_directory), plot, earlier_plots: Vec::new() }
    }

    pub fn read_params(&mut self, settings: &serde_json::Value) -> Result<(), crate::jobs::params::JobError> {
        self.base.read_params(settings)?;
        self.plot.read_params(settings)
    }

    pub fn write_params(&self, settings: &mut serde_json::Map<String, serde_json::Value>) {
        self.base.write_params(settings);
        self.plot.write_params(settings);
    }
}

job_params! {
    pub struct ExportSchBom {
        base: false;
        param field_delimiter: String = "field_delimiter" => String::new();
        param string_delimiter: String = "string_delimiter" => String::new();
        param ref_delimiter: String = "ref_delimiter" => String::new();
        param ref_range_delimiter: String = "ref_range_delimiter" => String::new();
        param keep_tabs: bool = "keep_tabs" => false;
        param keep_line_breaks: bool = "keep_line_breaks" => false;
        param fields_ordered: Vec<String> = "fields_ordered" => Vec::new();
        param fields_labels: Vec<String> = "fields_labels" => Vec::new();
        param fields_group_by: Vec<String> = "fields_group_by" => Vec::new();
        param sort_field: String = "sort_field" => String::new();
        param sort_asc: bool = "sort_asc" => true;
        param filter_string: String = "filter_string" => String::new();
        param exclude_dnp: bool = "exclude_dnp" => false;
        param group_symbols: bool = "group_symbols" => true;
        param bom_preset_name: String = "bom_preset_name" => String::new();
        param bom_fmt_preset_name: String = "bom_format_preset_name" => String::new();
        param variant_names: Vec<String> = "variant_names" => Vec::new();
        plain filename: String = String::new();
    }
}

json_enum! {
    pub enum SchNetlistFormat {
        KicadSexpr = "kicad",
        KicadXml = "xml",
        Allegro = "allegro",
        Pads = "pads",
        Cadstar = "cadstar",
        OrcadPcb2 = "orcadpcb2",
        Spice = "spice",
        SpiceModel = "spicemodel",
    }
}

job_params! {
    pub struct ExportSchNetlist {
        base: false;
        param format: SchNetlistFormat = "format" => SchNetlistFormat::KicadSexpr;
        param spice_save_all_voltages: bool = "spice.save_all_voltages" => false;
        param spice_save_all_currents: bool = "spice.save_all_currents" => false;
        param spice_save_all_events: bool = "spice.save_all_events" => false;
        param spice_save_all_dissipations: bool = "spice.save_all_dissipations" => false;
        param variant_names: Vec<String> = "variant_names" => Vec::new();
        plain filename: String = String::new();
    }
}

job_params! {
    pub struct ExportSchPythonBom {
        base: false;
        plain filename: String = String::new();
    }
}

job_params! {
    pub struct SpecialCopyFiles {
        base: false;
        param source: String = "source" => String::new();
        param dest: String = "dest" => String::new();
        param generate_error_on_no_copy: bool = "zero_copies_error" => false;
        param overwrite_dest: bool = "overwrite" => true;
    }
}

job_params! {
    pub struct SpecialExecute {
        base: false;
        param command: String = "command" => String::new();
        param ignore_exit_code: bool = "ignore_exit_code" => false;
        param record_output: bool = "record_output" => true;
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct JobsetRun {
    pub project_file: String,
    pub jobset_file: String,
    pub output_key: String,
    pub stop_on_error: bool,
}
