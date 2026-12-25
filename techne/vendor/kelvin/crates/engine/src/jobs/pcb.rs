// Port of KiCad 10.0.8 common/jobs/job_export_pcb_*.h and .cpp.

use crate::jobs::params::{LayerRef, MillimetresInFile};
use crate::{job_params, json_enum};

json_enum! {
    pub enum DrillMarks { None = "none", Small = "small", Full = "full" }
}

job_params! {
    pub struct PcbPlot {
        param plot_layer_sequence: Vec<LayerRef> = "layers" => Vec::new();
        param plot_on_all_layers_sequence: Vec<LayerRef> = "layers_to_include_on_all_layers" => Vec::new();
        param mirror: bool = "mirror" => false;
        param black_and_white: bool = "black_and_white" => false;
        param negative: bool = "negative" => false;
        param plot_footprint_values: bool = "plot_footprint_values" => true;
        param plot_ref_des: bool = "plot_ref_des" => true;
        param hide_dnp_fps_on_fab_layers: bool = "hide_dnp_footprints_on_fab_layers" => false;
        param sketch_dnp_fps_on_fab_layers: bool = "sketch_dnp_footprints_on_fab_layers" => true;
        param crossout_dnp_fps_on_fab_layers: bool = "crossout_dnp_footprints_on_fab_layers" => true;
        param sketch_pads_on_fab_layers: bool = "sketch_pads_on_fab_layers" => false;
        param plot_pad_numbers: bool = "plot_pad_numbers" => false;
        param plot_drawing_sheet: bool = "plot_drawing_sheet" => true;
        param subtract_solder_mask_from_silk: bool = "subtract_solder_mask_from_silk" => false;
        param use_drill_origin: bool = "use_drill_origin" => false;
        param drill_shape_option: DrillMarks = "drill_shape" => DrillMarks::Full;
        param drawing_sheet: String = "drawing_sheet" => String::new();
        param check_zones_before_plot: bool = "check_zones" => false;
        param variant: String = "variant" => String::new();
        plain arg_layers: Option<String> = None;
        plain arg_common_layers: Option<String> = None;
        plain filename: String = String::new();
    }
}

job_params! {
    pub struct PcbGerber {
        param include_netlist_attributes: bool = "include_netlist_attributes" => true;
        param use_x2_format: bool = "use_x2_format" => true;
        param disable_aperture_macros: bool = "disable_aperture_macros" => false;
        param use_protel_file_extension: bool = "use_protel_file_extension" => true;
        param precision: i32 = "precision" => 5;
    }
}

job_params! {
    pub struct ExportPcbGerbers {
        base: false;
        parent plot: PcbPlot;
        parent gerber: PcbGerber;
        param create_jobs_file: bool = "create_gerber_job_file" => true;
        plain use_board_plot_params: bool = false;
        plain plot_sequence: Option<String> = None;
        after_default |job| { job.plot.plot_drawing_sheet = false; }
    }
}

json_enum! {
    pub enum DrillFormat { Excellon = "excellon", Gerber = "gerber" }
}
json_enum! {
    pub enum DrillOrigin { Abs = "abs", Plot = "plot" }
}
json_enum! {
    pub enum DrillUnits { Inch = "in", Mm = "mm" }
}
json_enum! {
    pub enum ZerosFormat {
        Decimal = "decimal",
        SuppressLeading = "surpress_leading",
        SuppressTrailing = "surpress_trailing",
        KeepZeros = "keep_zeros",
    }
}
json_enum! {
    pub enum DrillMapFormat { Dxf = "dxf", GerberX2 = "gerberx2", Pdf = "pdf", Postscript = "postscript", Svg = "svg" }
}

job_params! {
    pub struct ExportPcbDrill {
        base: true;
        param excellon_mirror_y: bool = "excellon.mirror_y" => false;
        param excellon_minimal_header: bool = "excellon.minimal_header" => false;
        param excellon_combine_pth_npth: bool = "excellon.combine_pth_npth" => true;
        param excellon_oval_drill_route: bool = "excellon.oval_drill_route" => false;
        param format: DrillFormat = "format" => DrillFormat::Excellon;
        param drill_origin: DrillOrigin = "drill_origin" => DrillOrigin::Abs;
        param drill_units: DrillUnits = "units" => DrillUnits::Inch;
        param zero_format: ZerosFormat = "zero_format" => ZerosFormat::Decimal;
        param generate_map: bool = "generate_map" => false;
        param generate_tenting: bool = "generate_tenting" => false;
        param map_format: DrillMapFormat = "map_format" => DrillMapFormat::Pdf;
        param gerber_precision: i32 = "gerber_precision" => 5;
        param generate_report: bool = "generate_report" => false;
        param report_path: String = "report_filename" => String::new();
        plain filename: String = String::new();
        plain drill_offset: Option<(i32, i32)> = None;
        plain gerber_format_unset: bool = false;
    }
}

json_enum! {
    pub enum DxfGenMode { Multi = "multi", Single = "single" }
}
json_enum! {
    pub enum DxfUnits { Inch = "in", Mm = "mm" }
}

job_params! {
    pub struct ExportPcbDxf {
        base: false;
        parent plot: PcbPlot;
        param scale: f64 = "scale" => 1.0;
        param plot_graphic_items_using_contours: bool = "plot_graphic_items_using_contours" => true;
        param dxf_units: DxfUnits = "units" => DxfUnits::Inch;
        param polygon_mode: bool = "polygon_mode" => true;
        param gen_mode: DxfGenMode = "gen_mode" => DxfGenMode::Multi;
        after_default |job| { job.plot.plot_drawing_sheet = false; }
    }
}

json_enum! {
    pub enum PdfGenMode {
        AllLayersOneFile = "all-layers-one-file",
        AllLayersSeparateFile = "all-layers-separate-files",
        OnePagePerLayerOneFile = "one-page-per-layer-one-file",
    }
}

job_params! {
    pub struct ExportPcbPdf {
        base: false;
        parent plot: PcbPlot;
        param scale: f64 = "scale" => 1.0;
        param color_theme: String = "color_theme" => String::new();
        param pdf_metadata: bool = "pdf_metadata" => true;
        param pdf_single: bool = "single_document" => false;
        param pdf_front_fp_property_popups: bool = "front_fp_property_popups" => true;
        param pdf_back_fp_property_popups: bool = "back_fp_property_popups" => true;
        param pdf_gen_mode: PdfGenMode = "pdf_gen_mode" => PdfGenMode::AllLayersOneFile;
        param pdf_background_color: String = "background_color" => "rgba(0,0,0,0)".to_string();
        after_default |job| { job.plot.plot_drawing_sheet = false; }
    }
}

json_enum! {
    pub enum PsGenMode { Multi = "multi", Single = "single" }
}

job_params! {
    pub struct ExportPcbPs {
        base: false;
        parent plot: PcbPlot;
        param scale: f64 = "scale" => 1.0;
        param color_theme: String = "color_theme" => String::new();
        param gen_mode: PsGenMode = "gen_mode" => PsGenMode::Multi;
        param track_width_correction: f64 = "track_width_correction" => 0.0;
        param x_scale_adjust: f64 = "x_scale_factor" => 1.0;
        param y_scale_adjust: f64 = "y_scale_factor" => 1.0;
        param force_a4: bool = "force_a4" => false;
        param use_global_settings: bool = "use_global_settings" => true;
        after_default |job| { job.plot.plot_drawing_sheet = false; }
    }
}

json_enum! {
    pub enum SvgGenMode { Multi = "multi", Single = "single" }
}

job_params! {
    pub struct ExportPcbSvg {
        base: false;
        parent plot: PcbPlot;
        param scale: f64 = "scale" => 1.0;
        param color_theme: String = "color_theme" => String::new();
        param fit_page_to_board: bool = "fit_page_to_board" => false;
        param precision: u32 = "precision" => 4;
        param gen_mode: SvgGenMode = "gen_mode" => SvgGenMode::Single;
        after_default |job| { job.plot.plot_drawing_sheet = true; }
    }
}

job_params! {
    pub struct ExportPcbHpgl {
        base: false;
        parent plot: PcbPlot;
    }
}

json_enum! {
    pub enum Export3dFormat {
        Unknown = null,
        Stpz = "stpz",
        Step = "step",
        Brep = "brep",
        Glb = "glb",
        Vrml = "vrml",
        Xao = "xao",
        Ply = "ply",
        Stl = "stl",
        U3d = "u3d",
        Pdf = "pdf",
    }
}
json_enum! {
    pub enum VrmlUnits { Inch = "in", Meters = "m", Mm = "mm", Tenths = "tenths" }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OcctFormat {
    #[default]
    Step = 0,
    Stepz = 1,
    Brep = 2,
    Xao = 3,
    Glb = 4,
    Ply = 5,
    Stl = 6,
    U3d = 7,
    Pdf = 8,
}

impl crate::jobs::params::Param for OcctFormat {
    const EXPECTED: &'static str = "a number";
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        use OcctFormat::*;
        Some([Step, Stepz, Brep, Xao, Glb, Ply, Stl, U3d, Pdf].get(value.as_f64()? as usize).copied().unwrap_or(Step))
    }
    fn to_json(&self) -> serde_json::Value {
        serde_json::Value::from(*self as i32)
    }
}

job_params! {
    pub struct ExportPcb3d {
        base: false;
        param overwrite: bool = "overwrite" => false;
        param use_grid_origin: bool = "use_grid_origin" => false;
        param use_drill_origin: bool = "use_drill_origin" => false;
        param use_defined_origin: bool = "use_defined_origin" => false;
        param use_pcb_center_origin: bool = "use_pcb_center_origin" => false;
        param board_only: bool = "board_only" => false;
        param include_unspecified: bool = "include_unspecified" => true;
        param include_dnp: bool = "include_dnp" => true;
        param subst_models: bool = "subst_models" => true;
        param optimize_step: bool = "optimize_step" => true;
        param has_user_origin: bool = "has_user_origin" => false;
        param origin_x: MillimetresInFile = "user_origin.x" => MillimetresInFile(0.0);
        param origin_y: MillimetresInFile = "user_origin.y" => MillimetresInFile(0.0);
        param board_outlines_chaining_epsilon: f64 = "board_outlines_chaining_epsilon" => 0.01;
        param cut_vias_in_body: bool = "cut_vias_in_body" => false;
        param export_board_body: bool = "export_board_body" => true;
        param export_components: bool = "export_components" => true;
        param export_tracks_vias: bool = "export_tracks" => false;
        param export_pads: bool = "export_pads" => false;
        param export_zones: bool = "export_zones" => false;
        param export_inner_copper: bool = "export_inner_copper" => false;
        param export_silkscreen: bool = "export_silkscreen" => false;
        param export_soldermask: bool = "export_soldermask" => false;
        param fuse_shapes: bool = "fuse_shapes" => false;
        param fill_all_vias: bool = "fill_all_vias" => false;
        param extra_pad_thickness: bool = "extra_pad_thickness" => true;
        param net_filter: String = "net_filter" => String::new();
        param component_filter: String = "component_filter" => String::new();
        param vrml_model_dir: String = "vrml_model_dir" => String::new();
        param vrml_relative_paths: bool = "vrml_relative_paths" => false;
        param vrml_units: VrmlUnits = "vrml_units" => VrmlUnits::Meters;
        param format: Export3dFormat = "format" => Export3dFormat::Unknown;
        param occt_format: OcctFormat = "occt_format" => OcctFormat::Step;
        param variant: String = "variant" => String::new();
        plain filename: String = String::new();
        plain vrml_scale: Option<f64> = None;
    }
}

job_params! {
    pub struct ExportPcbGencad {
        base: false;
        param flip_bottom_pads: bool = "flip_bottom_pads" => false;
        param use_individual_shapes: bool = "use_individual_shapes" => false;
        param store_origin_coords: bool = "store_origin_coords" => false;
        param use_drill_origin: bool = "use_drill_origin" => false;
        param use_unique_pins: bool = "use_unique_pins" => false;
        plain filename: String = String::new();
    }
}

json_enum! {
    pub enum Ipc2581Units { Inch = "in", Mm = "mm" }
}
json_enum! {
    pub enum Ipc2581Version { B = "B", C = "C" }
}

job_params! {
    pub struct ExportPcbIpc2581 {
        base: false;
        param drawing_sheet: String = "drawing_sheet" => String::new();
        param units: Ipc2581Units = "units" => Ipc2581Units::Mm;
        param version: Ipc2581Version = "version" => Ipc2581Version::C;
        param precision: i32 = "precision" => 6;
        param compress: bool = "compress" => false;
        param col_internal_id: String = "field_bom_map.internal_id" => String::new();
        param col_mfg_pn: String = "field_bom_map.mfg_pn" => String::new();
        param col_mfg: String = "field_bom_map.mfg" => String::new();
        param col_dist_pn: String = "field_bom_map.dist_pn" => String::new();
        param col_dist: String = "field_bom_map.dist" => String::new();
        param bom_rev: String = "bom_rev" => String::new();
        param variant: String = "variant" => String::new();
        plain filename: String = String::new();
    }
}

job_params! {
    pub struct ExportPcbIpcd356 {
        base: false;
        plain filename: String = String::new();
        plain do_not_export_unconnected_pads: bool = false;
    }
}

json_enum! {
    pub enum OdbUnits { Inch = "in", Mm = "mm" }
}
json_enum! {
    pub enum OdbCompression { None = "none", Zip = "zip", Tgz = "tgz" }
}

job_params! {
    pub struct ExportPcbOdb {
        base: false;
        param drawing_sheet: String = "drawing_sheet" => String::new();
        param units: OdbUnits = "units" => OdbUnits::Mm;
        param precision: i32 = "precision" => 4;
        param compression_mode: OdbCompression = "compression" => OdbCompression::Zip;
        param variant: String = "variant" => String::new();
        param check_zones_before_export: bool = "check_zones" => false;
        plain filename: String = String::new();
    }
}

json_enum! {
    pub enum PosFormat { Ascii = "ascii", Csv = "csv", Gerber = "gerber" }
}
json_enum! {
    pub enum PosSide { Front = "front", Back = "back", Both = "both" }
}
json_enum! {
    pub enum PosUnits { Inch = "in", Mm = "mm" }
}

job_params! {
    pub struct ExportPcbPos {
        base: false;
        param use_drill_place_file_origin: bool = "use_drill_place_file_origin" => true;
        param smd_only: bool = "smd_only" => false;
        param exclude_footprints_with_th: bool = "exclude_footprints_with_th" => false;
        param exclude_dnp: bool = "exclude_dnp" => false;
        param exclude_bom: bool = "exclude_bom" => false;
        param negate_bottom_x: bool = "negate_bottom_x" => false;
        param single_file: bool = "single_file" => false;
        param gerber_board_edge: bool = "gerber_board_edge" => true;
        param side: PosSide = "side" => PosSide::Both;
        param units: PosUnits = "units" => PosUnits::Mm;
        param format: PosFormat = "format" => PosFormat::Ascii;
        param variant: String = "variant" => String::new();
        plain filename: String = String::new();
        plain naked_filename: bool = false;
    }
}

json_enum! {
    pub enum StatsFormat { Report = "report", Json = "json" }
}
json_enum! {
    pub enum StatsUnits { Inch = "in", Mm = "mm" }
}

job_params! {
    pub struct ExportPcbStats {
        base: false;
        param format: StatsFormat = "output_format" => StatsFormat::Report;
        param units: StatsUnits = "units" => StatsUnits::Mm;
        param exclude_footprints_without_pads: bool = "exclude_footprints_without_pads" => false;
        param subtract_holes_from_board_area: bool = "subtract_holes_from_board" => false;
        param subtract_holes_from_copper_areas: bool = "subtract_holes_from_copper" => false;
        plain filename: String = String::new();
    }
}
