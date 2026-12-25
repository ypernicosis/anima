// Port of KiCad 10.0.8 common/board_printout.cpp and pcbnew/pcbnew_printout.cpp (page selection, scale, view box, layer and item visibility; the drawing is the renderer's job).

use super::{fit_scale, PaperSize, PrintoutSettings, SMALL_DRILL_MARK_SIZE_MM};
use crate::geom::V2;
use crate::pcb::board::Board;
use crate::pcb::footprint_bbox::{compute_bounding_box, BoardVisibility};
use crate::pcb::layer::{Lset, PcbLayerId, EDGE_CUTS};
use crate::pcb::units::{mm_to_iu, mils_to_iu};
use crate::settings::app_settings_params::AppSettingsParams;
use crate::settings::layer_ids::{LAYER_ANCHOR, LAYER_DRAWINGSHEET, LAYER_DRC_ERROR, LAYER_DRC_EXCLUSION, LAYER_DRC_SHAPES, LAYER_DRC_WARNING, LAYER_FILLED_SHAPES, LAYER_FOOTPRINTS_BK, LAYER_FOOTPRINTS_FR, LAYER_FP_REFERENCES, LAYER_FP_TEXT, LAYER_FP_VALUES, LAYER_GRID, LAYER_NON_PLATEDHOLES, LAYER_PAD_HOLEWALLS, LAYER_PAD_PLATEDHOLES, LAYER_PADS, LAYER_TRACKS, LAYER_VIA_BLIND, LAYER_VIA_BURIED, LAYER_VIA_HOLES, LAYER_VIA_HOLEWALLS, LAYER_VIA_MICROVIA, LAYER_VIA_THROUGH, LAYER_VIAS, LAYER_ZONES};

pub const MULTIPLE_LAYERS: &str = "Multiple Layers";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrillMarks {
    NoDrillShape = 0,
    SmallDrillShape = 1,
    FullDrillShape = 2,
}

impl DrillMarks {
    fn from_setting(value: i32) -> DrillMarks {
        match value {
            0 => DrillMarks::NoDrillShape,
            2 => DrillMarks::FullDrillShape,
            _ => DrillMarks::SmallDrillShape,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagination {
    LayerPerPage = 0,
    AllLayers = 1,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PcbnewPrintoutSettings {
    pub base: PrintoutSettings,
    pub layer_set: Lset,
    pub mirror: bool,
    pub drill_marks: DrillMarks,
    pub pagination: Pagination,
    pub print_edge_cuts_on_all_pages: bool,
    pub as_item_checkboxes: bool,
    pub theme: Option<String>,
}

impl Default for PcbnewPrintoutSettings {
    fn default() -> PcbnewPrintoutSettings {
        PcbnewPrintoutSettings {
            base: PrintoutSettings::default(),
            layer_set: Lset::default(),
            mirror: false,
            drill_marks: DrillMarks::SmallDrillShape,
            pagination: Pagination::AllLayers,
            print_edge_cuts_on_all_pages: true,
            as_item_checkboxes: false,
            theme: None,
        }
    }
}

impl PcbnewPrintoutSettings {
    pub fn load(&mut self, config: &AppSettingsParams) {
        self.base.load(config);
        self.layer_set = Lset::default();
        for &layer in &config.printing_layers {
            self.layer_set.set(PcbLayerId(layer));
        }
        self.mirror = config.printing_mirror;
        self.drill_marks = DrillMarks::from_setting(config.printing_drill_marks);
        self.pagination = if config.printing_pagination == 0 { Pagination::LayerPerPage } else { Pagination::AllLayers };
        self.print_edge_cuts_on_all_pages = config.printing_edge_cuts_on_all_pages;
        self.as_item_checkboxes = config.printing_as_item_checkboxes;
    }

    pub fn save(&self, config: &mut AppSettingsParams) {
        self.base.save(config);
        config.printing_layers = (0..crate::pcb::layer::PCB_LAYER_ID_COUNT).filter(|&layer| self.layer_set.contains(PcbLayerId(layer))).collect();
        config.printing_mirror = self.mirror;
        config.printing_drill_marks = self.drill_marks as i32;
        config.printing_pagination = self.pagination as i32;
        config.printing_edge_cuts_on_all_pages = self.print_edge_cuts_on_all_pages;
        config.printing_as_item_checkboxes = self.as_item_checkboxes;
    }

    pub fn set_background_and_theme(&mut self, config: &mut AppSettingsParams, background: bool, use_theme: bool, selected_theme: Option<&str>) {
        config.printing_background = background;
        self.base.background = background;
        config.printing_use_theme = use_theme;
        self.theme = selected_theme.filter(|_| use_theme).map(str::to_string);
        if let Some(theme) = &self.theme {
            config.printing_color_theme.clone_from(theme);
        }
    }

    pub fn set_layer_set_from_list(&mut self, checked: &[PcbLayerId], page_per_layer: bool) -> usize {
        self.layer_set = Lset::default();
        for &layer in checked {
            self.layer_set.set(layer);
        }
        let mut page_count = checked.len();
        if !page_per_layer && page_count > 0 {
            page_count = 1;
        }
        self.base.page_count = page_count;
        page_count
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HoleLayers {
    pub marks: DrillMarks,
    pub mark_size: i32,
    pub walls: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoardPage {
    pub number: usize,
    pub title: String,
    pub layers: Lset,
    pub paper_iu: (i32, i32),
    pub scale: f64,
    pub center: V2,
    pub mirror: bool,
    pub black_white: bool,
    pub background_white: bool,
    pub print_drawing_sheet: bool,
    pub items: Vec<i32>,
    pub holes: Option<HoleLayers>,
    pub theme: Option<String>,
}

pub fn page_size_iu(paper: PaperSize) -> (i32, i32) {
    (mils_to_iu(paper.width_inches * 1000.0), mils_to_iu(paper.height_inches * 1000.0))
}

pub fn board_print_plan(board: &Board, visibility: &BoardVisibility, settings: &PcbnewPrintoutSettings, paper: PaperSize) -> Vec<BoardPage> {
    let mut working = settings.clone();
    let mut pages = Vec::new();
    for page in 1..=settings.base.page_count {
        if let Some(printed) = print_page(board, visibility, &mut working, paper, page) {
            pages.push(printed);
        }
    }
    pages
}

pub fn print_page(board: &Board, visibility: &BoardVisibility, settings: &mut PcbnewPrintoutSettings, paper: PaperSize, page: usize) -> Option<BoardPage> {
    let original = settings.layer_set;
    let mut layers = original;
    if settings.pagination == Pagination::LayerPerPage {
        let sequence = original.ui_order();
        if let Some(&layer) = page.checked_sub(1).and_then(|index| sequence.get(index)) {
            layers = Lset::of(&[layer]);
        }
    }
    if !layers.any() {
        return None;
    }
    let title = if layers.count() == 1 { board.layer_name(layers.first()) } else { MULTIPLE_LAYERS.to_string() };
    if settings.print_edge_cuts_on_all_pages {
        layers.set(EDGE_CUTS);
    }

    let paper_iu = page_size_iu(paper);
    let sheet_iu = (mils_to_iu(board.page.width_mils), mils_to_iu(board.page.height_mils));
    let (area_width, area_height, center) = if settings.base.title_block {
        (i64::from(sheet_iu.0), i64::from(sheet_iu.1), V2::new(sheet_iu.0 / 2, sheet_iu.1 / 2))
    } else {
        let bbox = compute_bounding_box(board, visibility, false, false);
        (bbox.width(), bbox.height(), bbox.centre())
    };
    if settings.base.scale <= 0.0 {
        settings.base.scale = fit_scale((f64::from(paper_iu.0), f64::from(paper_iu.1)), (area_width, area_height)).unwrap_or(1.0);
    }

    let copper = layers.and(Lset::all_cu()).any();
    let holes = (settings.drill_marks != DrillMarks::NoDrillShape).then(|| HoleLayers {
        marks: settings.drill_marks,
        mark_size: if settings.drill_marks == DrillMarks::SmallDrillShape { mm_to_iu(SMALL_DRILL_MARK_SIZE_MM) } else { 0 },
        walls: settings.drill_marks == DrillMarks::FullDrillShape && !settings.base.black_white,
    });
    Some(BoardPage {
        number: page,
        title,
        layers,
        paper_iu,
        scale: settings.base.scale,
        center,
        mirror: settings.mirror,
        black_white: settings.base.black_white,
        background_white: settings.base.black_white || !settings.base.background,
        print_drawing_sheet: settings.base.title_block,
        items: page_items(visibility, settings, copper),
        holes,
        theme: settings.theme.clone(),
    })
}

const ITEMS_FOLLOWING_THE_BOARD: [i32; 21] = [
    LAYER_FOOTPRINTS_FR,
    LAYER_FOOTPRINTS_BK,
    LAYER_FP_VALUES,
    LAYER_FP_REFERENCES,
    LAYER_FP_TEXT,
    LAYER_PADS,
    LAYER_TRACKS,
    LAYER_VIAS,
    LAYER_VIA_MICROVIA,
    LAYER_VIA_BLIND,
    LAYER_VIA_BURIED,
    LAYER_VIA_THROUGH,
    LAYER_ZONES,
    LAYER_FILLED_SHAPES,
    LAYER_DRC_WARNING,
    LAYER_DRC_ERROR,
    LAYER_DRC_SHAPES,
    LAYER_DRC_EXCLUSION,
    LAYER_ANCHOR,
    LAYER_DRAWINGSHEET,
    LAYER_GRID,
];

pub fn items_hidden_by_visibility(visibility: &BoardVisibility) -> Vec<i32> {
    ITEMS_FOLLOWING_THE_BOARD.iter().copied().filter(|&item| !visibility.is_element_visible(item)).collect()
}

const ITEMS_ALWAYS_ON: [i32; 10] = [
    LAYER_FP_TEXT,
    LAYER_FP_VALUES,
    LAYER_FP_REFERENCES,
    LAYER_FOOTPRINTS_FR,
    LAYER_FOOTPRINTS_BK,
    LAYER_TRACKS,
    LAYER_VIAS,
    LAYER_ZONES,
    LAYER_FILLED_SHAPES,
    LAYER_PADS,
];

const VIA_ITEMS: [i32; 4] = [LAYER_VIA_THROUGH, LAYER_VIA_MICROVIA, LAYER_VIA_BLIND, LAYER_VIA_BURIED];

fn page_items(visibility: &BoardVisibility, settings: &PcbnewPrintoutSettings, copper: bool) -> Vec<i32> {
    let mut items: Vec<i32> = if settings.as_item_checkboxes {
        ITEMS_FOLLOWING_THE_BOARD.iter().copied().filter(|&item| visibility.is_element_visible(item)).collect()
    } else {
        let mut always: Vec<i32> = ITEMS_ALWAYS_ON.to_vec();
        if copper {
            always.extend(VIA_ITEMS);
        }
        always
    };
    if settings.drill_marks != DrillMarks::NoDrillShape {
        items.extend([LAYER_PAD_PLATEDHOLES, LAYER_NON_PLATEDHOLES, LAYER_VIA_HOLES]);
        if settings.drill_marks == DrillMarks::FullDrillShape && !settings.base.black_white {
            items.extend([LAYER_PAD_HOLEWALLS, LAYER_VIA_HOLEWALLS]);
        }
    }
    if settings.base.title_block {
        if !items.contains(&LAYER_DRAWINGSHEET) {
            items.push(LAYER_DRAWINGSHEET);
        }
    } else {
        items.retain(|&item| item != LAYER_DRAWINGSHEET);
    }
    items
}
