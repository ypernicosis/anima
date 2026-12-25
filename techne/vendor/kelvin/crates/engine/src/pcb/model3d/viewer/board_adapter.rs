// Port of KiCad 10.0.8 3d-viewer/3d_canvas/board_adapter.cpp.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::geom::eda_angle::FULL_CIRCLE;
use crate::geom::geometry_utils::get_arc_to_segment_count;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;
use crate::pcb::board::Board;
use crate::pcb::board_bbox::board_edges_bbox;
use crate::pcb::board_outline::board_polygon_outlines;
use crate::pcb::board_stackup::board_stackup;
use crate::pcb::connectivity::ConnectivityData;
use crate::pcb::export::{Reporter, Severity};
use crate::pcb::dimension::Dimension;
use crate::pcb::footprint_hull::transform_hole_to_polygon;
use crate::pcb::export::vrml::exporter_vrml::{board_colors, find_color, finish_colors, mask_colors, silkscreen_colors};
use crate::pcb::footprint::Footprint;
use crate::pcb::footprint_bbox::{compute_bounding_box, BoardVisibility};
use crate::pcb::layer::*;
use crate::pcb::pad::PadAttrib;
use crate::pcb::setup::StackupItemType;
use crate::pcb::units::mm_to_iu;
use crate::geom::shape::ErrorLoc;
use crate::settings::color4d::Color4d;
use crate::settings::color_settings::{create_builtin_color_settings, ColorSettings};
use crate::settings::eda_3d_viewer_settings::Eda3dViewerSettings;
use crate::settings::layer_id::map_3d_layer_to_pcb_layer;
use crate::settings::layer_ids::{
    LAYER_3D_ADHESIVE, LAYER_3D_BACKGROUND_BOTTOM, LAYER_3D_BACKGROUND_TOP, LAYER_3D_BOARD, LAYER_3D_BOUNDING_BOXES,
    LAYER_3D_COPPER_BOTTOM, LAYER_3D_COPPER_TOP, LAYER_3D_END, LAYER_3D_MODELS_MARKED_DNP, LAYER_3D_MODELS_NOT_IN_POS,
    LAYER_3D_NAVIGATOR, LAYER_3D_OFF_BOARD_SILK, LAYER_3D_PLATED_BARRELS, LAYER_3D_SILKSCREEN_BOTTOM, LAYER_3D_SILKSCREEN_TOP,
    LAYER_3D_SMD_MODELS, LAYER_3D_SOLDERMASK_BOTTOM, LAYER_3D_SOLDERMASK_TOP, LAYER_3D_SOLDERPASTE, LAYER_3D_TH_MODELS,
    LAYER_3D_USER_1, LAYER_3D_USER_45, LAYER_3D_USER_COMMENTS, LAYER_3D_USER_DRAWINGS, LAYER_3D_USER_ECO1, LAYER_3D_USER_ECO2,
    LAYER_3D_VIRTUAL_MODELS, LAYER_FP_REFERENCES, LAYER_FP_TEXT, LAYER_FP_VALUES,
};

use super::layer_items::Layers;
use super::ViewerError;

pub const RANGE_SCALE_3D: f32 = 8.0;
pub const FOLLOW_PCB: &str = "follow_pcb_editor";
pub const FOLLOW_PLOT_SETTINGS: &str = "follow_plot_settings";
pub const LEGACY_PRESET_FLAG: &str = "legacy_preset_flag";
pub const LEGACY_COLORS: &str = "legacy colors";

pub const DEFAULT_BACKGROUND_TOP: [f64; 4] = [0.80, 0.80, 0.90, 1.0];
pub const DEFAULT_BACKGROUND_BOT: [f64; 4] = [0.40, 0.40, 0.50, 1.0];
pub const DEFAULT_SILKSCREEN: [f64; 4] = [0.94, 0.94, 0.94, 1.0];
pub const DEFAULT_SOLDER_MASK: [f64; 4] = [0.08, 0.20, 0.14, 0.83];
pub const DEFAULT_SOLDER_PASTE: [f64; 4] = [0.50, 0.50, 0.50, 1.0];
pub const DEFAULT_SURFACE_FINISH: [f64; 4] = [0.75, 0.61, 0.23, 1.0];
pub const DEFAULT_BOARD_BODY: [f64; 4] = [0.43, 0.45, 0.30, 0.90];
pub const DEFAULT_COMMENTS: [f64; 4] = [0.85, 0.85, 0.85, 1.0];
pub const DEFAULT_ECOS: [f64; 4] = [0.70, 0.10, 0.10, 1.0];

const HOLE_WALL_THICKNESS_MM: f64 = 0.020;
const FP_SMD: i32 = 0x0002;
const FP_THROUGH_HOLE: i32 = 0x0001;

pub type Sfvec4f = [f32; 4];

fn default_board_thickness() -> i32 {
    mm_to_iu(1.6)
}

fn default_copper_thickness() -> i32 {
    mm_to_iu(0.035)
}

fn default_tech_layer_thickness() -> i32 {
    mm_to_iu(0.025)
}

fn solderpaste_layer_thickness() -> i32 {
    mm_to_iu(0.04)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerFlags(Vec<bool>);

impl LayerFlags {
    pub fn new() -> LayerFlags {
        LayerFlags(vec![false; LAYER_3D_END as usize])
    }

    pub fn test(&self, layer: i32) -> bool {
        self.0[layer as usize]
    }

    pub fn set(&mut self, layer: i32, value: bool) {
        self.0[layer as usize] = value;
    }
}

impl Default for LayerFlags {
    fn default() -> LayerFlags {
        LayerFlags::new()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PcbVisibility {
    pub layers: Lset,
    pub fp_references: bool,
    pub fp_values: bool,
    pub fp_text: bool,
}

impl Default for PcbVisibility {
    fn default() -> PcbVisibility {
        PcbVisibility { layers: Lset(u128::MAX), fp_references: true, fp_values: true, fp_text: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bbox3d {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DimensionShape {
    Segment(V2, V2),
    Circle(V2, i32),
}

pub type DimensionShapes = fn(&Dimension, &str) -> Vec<DimensionShape>;

pub struct BoardAdapter {
    pub board: Arc<Board>,
    pub connectivity: Arc<ConnectivityData>,
    pub dimension_shapes: DimensionShapes,
    pub cfg: Eda3dViewerSettings,
    pub color_settings: ColorSettings,
    pub pcb_visibility: PcbVisibility,
    pub is_board_view: bool,
    pub outer_polygons_only: bool,
    pub silk_line_width: i32,
    pub color_overrides: HashMap<i32, Color4d>,
    pub board_pos: V2,
    pub board_size: V2,
    pub board_center: [f32; 3],
    pub board_bounding_box: Bbox3d,
    pub copper_layers_count: i32,
    pub biu_to_3d_units: f64,
    pub board_body_thickness_3du: f32,
    pub front_copper_thickness_3du: f32,
    pub back_copper_thickness_3du: f32,
    pub non_copper_layer_thickness_3du: f32,
    pub front_mask_thickness_3du: f32,
    pub back_mask_thickness_3du: f32,
    pub solder_paste_layer_thickness_3du: f32,
    pub layer_zcoord_top: BTreeMap<PcbLayerId, f32>,
    pub layer_zcoord_bottom: BTreeMap<PcbLayerId, f32>,
    pub board_poly: ShapePolySet,
    pub layers: Layers,
    pub bg_color_top: Sfvec4f,
    pub bg_color_bot: Sfvec4f,
    pub solder_paste_color: Sfvec4f,
    pub silk_screen_color_bot: Sfvec4f,
    pub silk_screen_color_top: Sfvec4f,
    pub solder_mask_color_bot: Sfvec4f,
    pub solder_mask_color_top: Sfvec4f,
    pub copper_color: Sfvec4f,
    pub board_body_color: Sfvec4f,
    pub user_drawings_color: Sfvec4f,
    pub user_comments_color: Sfvec4f,
    pub eco1_color: Sfvec4f,
    pub eco2_color: Sfvec4f,
    pub user_defined_layer_color: [Sfvec4f; 45],
    pub board_editor_colors: Vec<Sfvec4f>,
}

fn to_sfvec4f(color: &Color4d) -> Sfvec4f {
    [color.r as f32, color.g as f32, color.b as f32, color.a as f32]
}

impl BoardAdapter {
    pub fn new(board: Arc<Board>, connectivity: Arc<ConnectivityData>, dimension_shapes: DimensionShapes, cfg: Eda3dViewerSettings) -> BoardAdapter {
        BoardAdapter {
            board,
            connectivity,
            dimension_shapes,
            cfg,
            color_settings: create_builtin_color_settings().remove(0).values,
            pcb_visibility: PcbVisibility::default(),
            is_board_view: true,
            outer_polygons_only: false,
            silk_line_width: mm_to_iu(0.1),
            color_overrides: HashMap::new(),
            board_pos: V2::default(),
            board_size: V2::default(),
            board_center: [0.0; 3],
            board_bounding_box: Bbox3d::default(),
            copper_layers_count: 2,
            biu_to_3d_units: 1.0,
            board_body_thickness_3du: default_board_thickness() as f32,
            front_copper_thickness_3du: default_copper_thickness() as f32,
            back_copper_thickness_3du: default_copper_thickness() as f32,
            non_copper_layer_thickness_3du: default_tech_layer_thickness() as f32,
            front_mask_thickness_3du: default_tech_layer_thickness() as f32,
            back_mask_thickness_3du: default_tech_layer_thickness() as f32,
            solder_paste_layer_thickness_3du: solderpaste_layer_thickness() as f32,
            layer_zcoord_top: BTreeMap::new(),
            layer_zcoord_bottom: BTreeMap::new(),
            board_poly: ShapePolySet::new(),
            layers: Layers::default(),
            bg_color_bot: [0.4, 0.4, 0.5, 1.0],
            bg_color_top: [0.8, 0.8, 0.9, 1.0],
            board_body_color: [0.4, 0.4, 0.5, 0.9],
            solder_mask_color_top: [0.1, 0.2, 0.1, 0.83],
            solder_mask_color_bot: [0.1, 0.2, 0.1, 0.83],
            solder_paste_color: [0.4, 0.4, 0.4, 1.0],
            silk_screen_color_top: [0.9, 0.9, 0.9, 1.0],
            silk_screen_color_bot: [0.9, 0.9, 0.9, 1.0],
            copper_color: [0.75, 0.61, 0.23, 1.0],
            user_drawings_color: [0.85, 0.85, 0.85, 1.0],
            user_comments_color: [0.85, 0.85, 0.85, 1.0],
            eco1_color: [0.70, 0.10, 0.10, 1.0],
            eco2_color: [0.70, 0.10, 0.10, 1.0],
            user_defined_layer_color: [[0.70, 0.10, 0.10, 1.0]; 45],
            board_editor_colors: Self::reload_color_settings(),
        }
    }

    fn reload_color_settings() -> Vec<Sfvec4f> {
        let settings = create_builtin_color_settings().remove(0).values;
        (0..PCB_LAYER_ID_COUNT).map(|layer| to_sfvec4f(&settings.get_color(layer))).collect()
    }

    pub fn layer_color(&self, layer: i32) -> Sfvec4f {
        let layer = if (LAYER_3D_USER_1..=LAYER_3D_USER_45).contains(&layer) { map_3d_layer_to_pcb_layer(layer) } else { layer };
        self.board_editor_colors[layer as usize]
    }

    pub fn layer_top_z_pos(&self, layer: PcbLayerId) -> f32 {
        self.layer_zcoord_top.get(&layer).copied().unwrap_or(-(self.board_body_thickness_3du / 2.0))
    }

    pub fn layer_bottom_z_pos(&self, layer: PcbLayerId) -> f32 {
        self.layer_zcoord_bottom
            .get(&layer)
            .copied()
            .unwrap_or(-(self.board_body_thickness_3du / 2.0) - self.back_copper_thickness_3du)
    }

    pub fn max_error(&self) -> i32 {
        self.board.design.max_error
    }

    pub fn is_3d_layer_enabled(&self, layer: PcbLayerId, flags: &LayerFlags) -> bool {
        if !self.board.is_layer_enabled(layer) {
            return false;
        }
        match layer {
            B_CU => flags.test(LAYER_3D_COPPER_BOTTOM),
            F_CU => flags.test(LAYER_3D_COPPER_TOP),
            B_ADHES | F_ADHES => flags.test(LAYER_3D_ADHESIVE),
            B_PASTE | F_PASTE => flags.test(LAYER_3D_SOLDERPASTE),
            B_SILKS => flags.test(LAYER_3D_SILKSCREEN_BOTTOM),
            F_SILKS => flags.test(LAYER_3D_SILKSCREEN_TOP),
            B_MASK => flags.test(LAYER_3D_SOLDERMASK_BOTTOM),
            F_MASK => flags.test(LAYER_3D_SOLDERMASK_TOP),
            DWGS_USER => flags.test(LAYER_3D_USER_DRAWINGS),
            CMTS_USER => flags.test(LAYER_3D_USER_COMMENTS),
            ECO1_USER => flags.test(LAYER_3D_USER_ECO1),
            ECO2_USER => flags.test(LAYER_3D_USER_ECO2),
            _ => {
                let layer_3d = crate::settings::layer_id::map_pcb_layer_to_3d_layer(layer.0);
                if layer_3d != UNDEFINED_LAYER.0 {
                    return flags.test(layer_3d);
                }
                self.is_layer_visible(layer)
            }
        }
    }

    fn is_layer_visible(&self, layer: PcbLayerId) -> bool {
        self.board.is_layer_enabled(layer) && self.pcb_visibility.layers.contains(layer)
    }

    fn board_is_back_layer(&self, layer: PcbLayerId) -> bool {
        layer.is_back() || self.board.layer_type(layer) == LayerType::Back
    }

    pub fn is_footprint_shown(&self, footprint: &Footprint) -> bool {
        let render = &self.cfg;
        let variant = &self.board.current_variant;
        let excluded_from_pos = footprint.excluded_from_pos_files_for_variant(variant);
        let dnp = footprint.dnp_for_variant(variant);
        if excluded_from_pos && !render.render_show_footprints_not_in_posfile {
            return false;
        }
        if dnp && !render.render_show_footprints_dnp {
            return false;
        }
        if footprint.attributes & FP_SMD != 0 {
            return render.render_show_footprints_insert;
        }
        if footprint.attributes & FP_THROUGH_HOLE != 0 {
            return render.render_show_footprints_normal;
        }
        render.render_show_footprints_virtual
    }

    pub fn hole_plating_thickness(&self) -> i32 {
        mm_to_iu(HOLE_WALL_THICKNESS_MM)
    }

    pub fn circle_segment_count_3du(&self, diameter_3du: f32) -> u32 {
        self.circle_segment_count((f64::from(diameter_3du) / self.biu_to_3d_units) as i32)
    }

    pub fn circle_segment_count(&self, diameter_biu: i32) -> u32 {
        get_arc_to_segment_count(diameter_biu / 2, self.max_error(), FULL_CIRCLE) as u32
    }

    pub fn differentiate_plated_copper(&self) -> bool {
        if self.cfg.render_engine == 0 && self.cfg.render_use_board_editor_copper_colors {
            return false;
        }
        self.cfg.render_plated_and_bare_copper
    }

    pub fn init_settings(&mut self, footprint_bbox: &dyn Fn(usize) -> crate::geom::box2::Box2I, status: &mut Reporter) -> Result<(), ViewerError> {
        status.report("Build board outline", Severity::Info);
        let have_outline = self.create_board_polygon();
        if have_outline {
            status.report("", Severity::Info);
        } else {
            status.report("Board outline is missing or malformed. Run DRC for a full analysis.", Severity::Warning);
        }
        let mut bbbox = if have_outline {
            board_edges_bbox(&self.board)
        } else {
            compute_bounding_box(&self.board, &BoardVisibility::default(), false, true)
        };
        if bbbox.width() == 0 && bbbox.height() == 0 {
            bbbox.inflate(mm_to_iu(10.0), mm_to_iu(10.0));
        }
        let size = bbbox.size();
        self.board_size = V2::new(size.x as i32, size.y as i32);
        self.board_pos = bbbox.centre();
        self.board_pos.y = -self.board_pos.y;
        self.copper_layers_count = self.board.copper_layer_count.max(2);
        self.biu_to_3d_units = f64::from(RANGE_SCALE_3D) / f64::from(self.board_size.x.max(self.board_size.y));
        self.biu_to_3d_units *= f64::from(1.6f32);
        let biu = self.biu_to_3d_units;
        let scaled = |value: i32| (f64::from(value) * biu) as f32;
        self.board_body_thickness_3du = scaled(default_board_thickness());
        self.front_copper_thickness_3du = scaled(default_copper_thickness());
        self.back_copper_thickness_3du = scaled(default_copper_thickness());
        self.non_copper_layer_thickness_3du = scaled(default_tech_layer_thickness());
        self.front_mask_thickness_3du = scaled(default_tech_layer_thickness());
        self.back_mask_thickness_3du = scaled(default_tech_layer_thickness());
        self.solder_paste_layer_thickness_3du = scaled(solderpaste_layer_thickness());
        let stackup = board_stackup(&self.board);
        if !stackup.items.is_empty() {
            let mut body_thickness = 0;
            for item in &stackup.items {
                match item.item_type {
                    StackupItemType::Dielectric => {
                        for sublayer in &item.sublayers {
                            body_thickness += sublayer.thickness;
                        }
                    }
                    StackupItemType::Copper => {
                        let copper_thickness = item.sublayers[0].thickness.max(mm_to_iu(0.001));
                        if item.layer == F_CU {
                            self.front_copper_thickness_3du = scaled(copper_thickness);
                        } else if item.layer == B_CU {
                            self.back_copper_thickness_3du = scaled(copper_thickness);
                        } else {
                            body_thickness += copper_thickness;
                        }
                    }
                    StackupItemType::SolderMask => {
                        let mask_thickness = item.sublayers[0].thickness.max(mm_to_iu(0.001));
                        if item.layer == F_MASK {
                            self.front_mask_thickness_3du = scaled(mask_thickness);
                        } else if item.layer == B_MASK {
                            self.back_mask_thickness_3du = scaled(mask_thickness);
                        }
                    }
                    _ => {}
                }
            }
            self.board_body_thickness_3du = scaled(body_thickness);
        }
        let count = self.copper_layers_count;
        for layer_id in Lset::all_cu_mask(count).cu_stack() {
            let layer_pos = match layer_id {
                F_CU => 0,
                B_CU => count - 1,
                _ => (layer_id.0 - B_CU.0) / 2,
            };
            let body = self.board_body_thickness_3du;
            let bottom = (f64::from(body) / 2.0 - f64::from(body * layer_pos as f32 / (count - 1) as f32)) as f32;
            self.layer_zcoord_bottom.insert(layer_id, bottom);
            let top =
                if layer_pos < count / 2 { bottom + self.front_copper_thickness_3du } else { bottom - self.back_copper_thickness_3du };
            self.layer_zcoord_top.insert(layer_id, top);
        }
        let zpos_offset = (f64::from(self.non_copper_layer_thickness_3du) * 1.1) as f32;
        let zpos_copper_top_back = self.layer_zcoord_top[&B_CU];
        let zpos_copper_top_front = self.layer_zcoord_top[&F_CU];
        for layer in 0..crate::pcb::layer::PCB_LAYER_ID_COUNT {
            let layer_id = PcbLayerId(layer);
            if layer_id.is_copper() {
                continue;
            }
            let (zpos_bottom, zpos_top) = match layer_id {
                B_MASK => (zpos_copper_top_back, zpos_copper_top_back - self.back_mask_thickness_3du),
                B_PASTE => (zpos_copper_top_back, zpos_copper_top_back - self.solder_paste_layer_thickness_3du),
                F_MASK => (zpos_copper_top_front, zpos_copper_top_front + self.front_mask_thickness_3du),
                F_PASTE => (zpos_copper_top_front, zpos_copper_top_front + self.solder_paste_layer_thickness_3du),
                B_SILKS => {
                    let bottom = zpos_copper_top_back - 1.0 * zpos_offset;
                    (bottom, bottom - self.non_copper_layer_thickness_3du)
                }
                F_SILKS => {
                    let bottom = zpos_copper_top_front + 1.0 * zpos_offset;
                    (bottom, bottom + self.non_copper_layer_thickness_3du)
                }
                _ if self.board_is_back_layer(layer_id) => {
                    let bottom = zpos_copper_top_back - 2.0 * zpos_offset;
                    (bottom, bottom - self.non_copper_layer_thickness_3du)
                }
                _ => {
                    let bottom = zpos_copper_top_front + 2.0 * zpos_offset;
                    (bottom, bottom + self.non_copper_layer_thickness_3du)
                }
            };
            self.layer_zcoord_top.insert(layer_id, zpos_top);
            self.layer_zcoord_bottom.insert(layer_id, zpos_bottom);
        }
        self.board_center = [(f64::from(self.board_pos.x) * biu) as f32, (f64::from(self.board_pos.y) * biu) as f32, 0.0];
        let half = [(f64::from(self.board_size.x) * biu) as f32 / 2.0, (f64::from(self.board_size.y) * biu) as f32 / 2.0];
        let c = self.board_center;
        self.board_bounding_box = Bbox3d {
            min: [c[0] - half[0], c[1] - half[1], self.layer_zcoord_top[&B_ADHES]],
            max: [c[0] + half[0], c[1] + half[1], self.layer_zcoord_top[&F_ADHES]],
        };
        status.report("Create layers", Severity::Info);
        if self.outer_polygons_only {
            self.create_outer_polygons()?;
        } else {
            self.create_layers(footprint_bbox, status)?;
        }
        let colors = self.layer_colors();
        let color = |layer: i32| to_sfvec4f(&colors.get(&layer).cloned().unwrap_or_default());
        self.bg_color_top = color(LAYER_3D_BACKGROUND_TOP);
        self.bg_color_bot = color(LAYER_3D_BACKGROUND_BOTTOM);
        self.solder_paste_color = color(LAYER_3D_SOLDERPASTE);
        self.silk_screen_color_bot = color(LAYER_3D_SILKSCREEN_BOTTOM);
        self.silk_screen_color_top = color(LAYER_3D_SILKSCREEN_TOP);
        self.solder_mask_color_bot = color(LAYER_3D_SOLDERMASK_BOTTOM);
        self.solder_mask_color_top = color(LAYER_3D_SOLDERMASK_TOP);
        self.copper_color = color(LAYER_3D_COPPER_TOP);
        self.board_body_color = color(LAYER_3D_BOARD);
        self.user_drawings_color = color(LAYER_3D_USER_DRAWINGS);
        self.user_comments_color = color(LAYER_3D_USER_COMMENTS);
        self.eco1_color = color(LAYER_3D_USER_ECO1);
        self.eco2_color = color(LAYER_3D_USER_ECO2);
        for layer in LAYER_3D_USER_1..=LAYER_3D_USER_45 {
            self.user_defined_layer_color[(layer - LAYER_3D_USER_1) as usize] = color(layer);
        }
        Ok(())
    }

    pub fn default_colors(color_settings: &ColorSettings) -> BTreeMap<i32, Color4d> {
        let colors = [
            (LAYER_3D_BACKGROUND_TOP, DEFAULT_BACKGROUND_TOP),
            (LAYER_3D_BACKGROUND_BOTTOM, DEFAULT_BACKGROUND_BOT),
            (LAYER_3D_BOARD, DEFAULT_BOARD_BODY),
            (LAYER_3D_COPPER_TOP, DEFAULT_SURFACE_FINISH),
            (LAYER_3D_COPPER_BOTTOM, DEFAULT_SURFACE_FINISH),
            (LAYER_3D_SILKSCREEN_TOP, DEFAULT_SILKSCREEN),
            (LAYER_3D_SILKSCREEN_BOTTOM, DEFAULT_SILKSCREEN),
            (LAYER_3D_SOLDERMASK_TOP, DEFAULT_SOLDER_MASK),
            (LAYER_3D_SOLDERMASK_BOTTOM, DEFAULT_SOLDER_MASK),
            (LAYER_3D_SOLDERPASTE, DEFAULT_SOLDER_PASTE),
            (LAYER_3D_USER_DRAWINGS, DEFAULT_COMMENTS),
            (LAYER_3D_USER_COMMENTS, DEFAULT_COMMENTS),
            (LAYER_3D_USER_ECO1, DEFAULT_ECOS),
            (LAYER_3D_USER_ECO2, DEFAULT_ECOS),
        ];
        let mut colors: BTreeMap<i32, Color4d> = colors.into_iter().map(|(layer, [r, g, b, a])| (layer, Color4d::new(r, g, b, a))).collect();
        for layer in LAYER_3D_USER_1..=LAYER_3D_USER_45 {
            colors.insert(layer, color_settings.get_color(layer));
        }
        colors
    }

    pub fn layer_colors(&self) -> BTreeMap<i32, Color4d> {
        let mut colors = match self.cfg.find_preset(&self.cfg.current_layer_preset) {
            Some(preset) => preset.colors.clone(),
            None => Self::default_colors(&self.color_settings).into_keys().map(|layer| (layer, self.color_settings.get_color(layer))).collect(),
        };
        if self.cfg.use_stackup_colors {
            let stackup = board_stackup(&self.board);
            let transparent = Color4d::new(0.0, 0.0, 0.0, 0.0);
            let mut body_color = transparent.clone();
            for item in &stackup.items {
                let color_name = &item.sublayers[0].color;
                match item.item_type {
                    StackupItemType::Silkscreen if item.layer == F_SILKS => {
                        colors.insert(LAYER_3D_SILKSCREEN_TOP, find_color(color_name, &silkscreen_colors()));
                    }
                    StackupItemType::Silkscreen => {
                        colors.insert(LAYER_3D_SILKSCREEN_BOTTOM, find_color(color_name, &silkscreen_colors()));
                    }
                    StackupItemType::SolderMask if item.layer == F_MASK => {
                        colors.insert(LAYER_3D_SOLDERMASK_TOP, find_color(color_name, &mask_colors()));
                    }
                    StackupItemType::SolderMask => {
                        colors.insert(LAYER_3D_SOLDERMASK_BOTTOM, find_color(color_name, &mask_colors()));
                    }
                    StackupItemType::Dielectric => {
                        let layer_color = find_color(color_name, &board_colors());
                        if body_color == transparent {
                            body_color = layer_color.clone();
                        } else {
                            body_color = body_color.mix(&layer_color, 1.0 - layer_color.a);
                        }
                        body_color.a += (1.0 - body_color.a) * layer_color.a / 2.0;
                    }
                    _ => {}
                }
            }
            if body_color != transparent {
                colors.insert(LAYER_3D_BOARD, body_color);
            }
            let finish_name = &stackup.finish_type;
            let finish = if finish_name.ends_with("OSP") {
                Some("Copper")
            } else if finish_name.ends_with("IG") || finish_name.ends_with("gold") {
                Some("Gold")
            } else if finish_name.starts_with("HAL")
                || finish_name.starts_with("HASL")
                || finish_name.ends_with("tin")
                || finish_name.ends_with("nickel")
            {
                Some("Tin")
            } else if finish_name.ends_with("silver") {
                Some("Silver")
            } else {
                None
            };
            if let Some(finish) = finish {
                colors.insert(LAYER_3D_COPPER_TOP, find_color(finish, &finish_colors()));
            }
        }
        let copper = colors.entry(LAYER_3D_COPPER_TOP).or_default().clone();
        colors.insert(LAYER_3D_COPPER_BOTTOM, copper);
        for (layer, value) in &self.color_overrides {
            colors.insert(*layer, value.clone());
        }
        colors
    }

    pub fn set_layer_colors(&mut self, colors: &BTreeMap<i32, Color4d>) {
        for (layer, color) in colors {
            self.color_settings.set_color(*layer, color.clone());
            if (LAYER_3D_USER_1..=LAYER_3D_USER_45).contains(layer) {
                self.user_defined_layer_color[(layer - LAYER_3D_USER_1) as usize] = to_sfvec4f(color);
            }
        }
    }

    pub fn set_visible_layers(&mut self, layers: &LayerFlags) {
        let render = &mut self.cfg;
        render.render_show_board_body = layers.test(LAYER_3D_BOARD);
        render.render_show_plated_barrels = layers.test(LAYER_3D_PLATED_BARRELS);
        render.render_show_copper_top = layers.test(LAYER_3D_COPPER_TOP);
        render.render_show_copper_bottom = layers.test(LAYER_3D_COPPER_BOTTOM);
        render.render_show_silkscreen_top = layers.test(LAYER_3D_SILKSCREEN_TOP);
        render.render_show_silkscreen_bottom = layers.test(LAYER_3D_SILKSCREEN_BOTTOM);
        render.render_show_soldermask_top = layers.test(LAYER_3D_SOLDERMASK_TOP);
        render.render_show_soldermask_bottom = layers.test(LAYER_3D_SOLDERMASK_BOTTOM);
        render.render_show_solderpaste = layers.test(LAYER_3D_SOLDERPASTE);
        render.render_show_adhesive = layers.test(LAYER_3D_ADHESIVE);
        render.render_show_comments = layers.test(LAYER_3D_USER_COMMENTS);
        render.render_show_drawings = layers.test(LAYER_3D_USER_DRAWINGS);
        render.render_show_eco1 = layers.test(LAYER_3D_USER_ECO1);
        render.render_show_eco2 = layers.test(LAYER_3D_USER_ECO2);
        for layer in LAYER_3D_USER_1..=LAYER_3D_USER_45 {
            *render.show_user_mut()[(layer - LAYER_3D_USER_1) as usize] = layers.test(layer);
        }
        render.render_show_footprints_normal = layers.test(LAYER_3D_TH_MODELS);
        render.render_show_footprints_insert = layers.test(LAYER_3D_SMD_MODELS);
        render.render_show_footprints_virtual = layers.test(LAYER_3D_VIRTUAL_MODELS);
        render.render_show_footprints_not_in_posfile = layers.test(LAYER_3D_MODELS_NOT_IN_POS);
        render.render_show_footprints_dnp = layers.test(LAYER_3D_MODELS_MARKED_DNP);
        render.render_show_fp_references = layers.test(LAYER_FP_REFERENCES);
        render.render_show_fp_values = layers.test(LAYER_FP_VALUES);
        render.render_show_fp_text = layers.test(LAYER_FP_TEXT);
        render.render_opengl_show_model_bbox = layers.test(LAYER_3D_BOUNDING_BOXES);
        render.render_opengl_show_off_board_silk = layers.test(LAYER_3D_OFF_BOARD_SILK);
        render.render_show_navigator = layers.test(LAYER_3D_NAVIGATOR);
    }

    pub fn visible_layers(&self) -> LayerFlags {
        let render = &self.cfg;
        let mut ret = LayerFlags::new();
        ret.set(LAYER_3D_BOARD, render.render_show_board_body);
        ret.set(LAYER_3D_PLATED_BARRELS, render.render_show_plated_barrels);
        ret.set(LAYER_3D_COPPER_TOP, render.render_show_copper_top);
        ret.set(LAYER_3D_COPPER_BOTTOM, render.render_show_copper_bottom);
        ret.set(LAYER_3D_SILKSCREEN_TOP, render.render_show_silkscreen_top);
        ret.set(LAYER_3D_SILKSCREEN_BOTTOM, render.render_show_silkscreen_bottom);
        ret.set(LAYER_3D_SOLDERMASK_TOP, render.render_show_soldermask_top);
        ret.set(LAYER_3D_SOLDERMASK_BOTTOM, render.render_show_soldermask_bottom);
        ret.set(LAYER_3D_SOLDERPASTE, render.render_show_solderpaste);
        ret.set(LAYER_3D_ADHESIVE, render.render_show_adhesive);
        ret.set(LAYER_3D_USER_COMMENTS, render.render_show_comments);
        ret.set(LAYER_3D_USER_DRAWINGS, render.render_show_drawings);
        ret.set(LAYER_3D_USER_ECO1, render.render_show_eco1);
        ret.set(LAYER_3D_USER_ECO2, render.render_show_eco2);
        for layer in LAYER_3D_USER_1..=LAYER_3D_USER_45 {
            ret.set(layer, render.show_user()[(layer - LAYER_3D_USER_1) as usize]);
        }
        ret.set(LAYER_FP_REFERENCES, render.render_show_fp_references);
        ret.set(LAYER_FP_VALUES, render.render_show_fp_values);
        ret.set(LAYER_FP_TEXT, render.render_show_fp_text);
        ret.set(LAYER_3D_TH_MODELS, render.render_show_footprints_normal);
        ret.set(LAYER_3D_SMD_MODELS, render.render_show_footprints_insert);
        ret.set(LAYER_3D_VIRTUAL_MODELS, render.render_show_footprints_virtual);
        ret.set(LAYER_3D_MODELS_NOT_IN_POS, render.render_show_footprints_not_in_posfile);
        ret.set(LAYER_3D_MODELS_MARKED_DNP, render.render_show_footprints_dnp);
        ret.set(LAYER_3D_BOUNDING_BOXES, render.render_opengl_show_model_bbox);
        ret.set(LAYER_3D_OFF_BOARD_SILK, render.render_opengl_show_off_board_silk);
        ret.set(LAYER_3D_NAVIGATOR, render.render_show_navigator);
        if self.cfg.current_layer_preset == FOLLOW_PCB {
            let visible = |layer: PcbLayerId| self.is_layer_visible(layer);
            ret.set(LAYER_3D_BOARD, true);
            ret.set(LAYER_3D_COPPER_TOP, visible(F_CU));
            ret.set(LAYER_3D_COPPER_BOTTOM, visible(B_CU));
            ret.set(LAYER_3D_SILKSCREEN_TOP, visible(F_SILKS));
            ret.set(LAYER_3D_SILKSCREEN_BOTTOM, visible(B_SILKS));
            ret.set(LAYER_3D_SOLDERMASK_TOP, visible(F_MASK));
            ret.set(LAYER_3D_SOLDERMASK_BOTTOM, visible(B_MASK));
            ret.set(LAYER_3D_SOLDERPASTE, visible(F_PASTE));
            ret.set(LAYER_3D_ADHESIVE, visible(F_ADHES));
            ret.set(LAYER_3D_USER_COMMENTS, visible(CMTS_USER));
            ret.set(LAYER_3D_USER_DRAWINGS, visible(DWGS_USER));
            ret.set(LAYER_3D_USER_ECO1, visible(ECO1_USER));
            ret.set(LAYER_3D_USER_ECO2, visible(ECO2_USER));
            ret.set(LAYER_FP_REFERENCES, self.pcb_visibility.fp_references);
            ret.set(LAYER_FP_VALUES, self.pcb_visibility.fp_values);
            ret.set(LAYER_FP_TEXT, self.pcb_visibility.fp_text);
        } else if self.cfg.current_layer_preset == FOLLOW_PLOT_SETTINGS {
            let plot_params = &self.board.plot_params;
            let mut layers = plot_params.layer_selection;
            for common_layer in plot_params.plot_on_all_layers.seq() {
                layers.set(common_layer);
            }
            ret.set(LAYER_3D_BOARD, true);
            ret.set(LAYER_3D_COPPER_TOP, layers.contains(F_CU));
            ret.set(LAYER_3D_COPPER_BOTTOM, layers.contains(B_CU));
            ret.set(LAYER_3D_SILKSCREEN_TOP, layers.contains(F_SILKS));
            ret.set(LAYER_3D_SILKSCREEN_BOTTOM, layers.contains(B_SILKS));
            ret.set(LAYER_3D_SOLDERMASK_TOP, layers.contains(F_MASK));
            ret.set(LAYER_3D_SOLDERMASK_BOTTOM, layers.contains(B_MASK));
            ret.set(LAYER_3D_SOLDERPASTE, layers.contains(F_PASTE));
            ret.set(LAYER_3D_ADHESIVE, layers.contains(F_ADHES));
            ret.set(LAYER_3D_USER_COMMENTS, layers.contains(CMTS_USER));
            ret.set(LAYER_3D_USER_DRAWINGS, layers.contains(DWGS_USER));
            ret.set(LAYER_3D_USER_ECO1, layers.contains(ECO1_USER));
            ret.set(LAYER_3D_USER_ECO2, layers.contains(ECO2_USER));
            for layer in LAYER_3D_USER_1..=LAYER_3D_USER_45 {
                ret.set(layer, layers.contains(PcbLayerId(map_3d_layer_to_pcb_layer(layer))));
            }
            ret.set(LAYER_FP_REFERENCES, plot_params.plot_reference);
            ret.set(LAYER_FP_VALUES, plot_params.plot_value);
            ret.set(LAYER_FP_TEXT, plot_params.plot_fp_text);
        } else if let Some(preset) = self.cfg.find_preset(&self.cfg.current_layer_preset) {
            ret = preset.layers.clone();
        }
        ret
    }

    pub fn default_visible_layers() -> LayerFlags {
        let mut ret = LayerFlags::new();
        for layer in [
            LAYER_3D_BOARD,
            LAYER_3D_PLATED_BARRELS,
            LAYER_3D_COPPER_TOP,
            LAYER_3D_COPPER_BOTTOM,
            LAYER_3D_SILKSCREEN_TOP,
            LAYER_3D_SILKSCREEN_BOTTOM,
            LAYER_3D_SOLDERMASK_TOP,
            LAYER_3D_SOLDERMASK_BOTTOM,
            LAYER_3D_SOLDERPASTE,
            LAYER_3D_ADHESIVE,
            LAYER_FP_REFERENCES,
            LAYER_FP_VALUES,
            LAYER_FP_TEXT,
            LAYER_3D_TH_MODELS,
            LAYER_3D_SMD_MODELS,
            LAYER_3D_VIRTUAL_MODELS,
            LAYER_3D_NAVIGATOR,
        ] {
            ret.set(layer, true);
        }
        ret
    }

    fn create_board_polygon(&mut self) -> bool {
        let (success, mut outlines) = board_polygon_outlines(&self.board, true);
        for footprint in &self.board.footprints {
            for pad in &footprint.pads {
                if pad.attribute != PadAttrib::Npth {
                    continue;
                }
                let mut hole = ShapePolySet::new();
                transform_hole_to_polygon(pad, &mut hole, 0, self.max_error(), ErrorLoc::Inside);
                if hole.outline_count() > 0 {
                    outlines.boolean_subtract(&hole);
                }
            }
        }
        outlines.simplify();
        self.board_poly = outlines;
        success
    }

    pub fn footprint_z_pos(&self, is_flipped: bool) -> f32 {
        if is_flipped {
            self.layer_zcoord_bottom.get(&B_PASTE).copied().unwrap_or(0.0)
        } else {
            self.layer_zcoord_top.get(&F_PASTE).copied().unwrap_or(0.0)
        }
    }
}
