use std::collections::HashSet;
use std::sync::Arc;

use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::layer::{Lset, F_CU};
use crate::pcb::legacy_settings::LegacySettings;
use crate::sch::common::KiidPath;
use crate::sch::lib_symbol::LibSymbol;

use super::item::{Cx, GeneratorView, NetStyle};
use super::symbol_view::{Owner, SymbolView};
use super::walk::{generator_view, locked_by_group, member_tracks};

#[derive(Clone, Debug, Default)]
pub struct Surroundings {
    nets: Arc<Vec<String>>,
    legacy: Option<Arc<LegacySettings>>,
    net_classes: Vec<String>,
    has_board: bool,
    legacy_teardrops: bool,
    copper_layer_count: i32,
    enabled_layers: Lset,
    in_locked_group: bool,
    locked: Arc<HashSet<Kiid>>,
    generator: GeneratorView,
    parent: String,
    sheet_path: Option<KiidPath>,
    part: Option<LibSymbol>,
    view: Option<SymbolView>,
    net_style: Option<NetStyle>,
    component_class: Option<String>,
    pad_edit_mode: bool,
    entered_pad_spoke_width: Option<i32>,
    cell_column_width: i32,
    cell_row_height: i32,
}

impl Surroundings {
    pub fn of_board(board: &Board, net_classes: Vec<String>, id: Kiid) -> Surroundings {
        Surroundings::of_whole_board(board, net_classes).for_item(board, id)
    }

    pub fn for_item(&self, board: &Board, id: Kiid) -> Surroundings {
        let generator = board
            .generators
            .iter()
            .find(|generator| generator.uuid == id)
            .map(|generator| generator_view(generator, &member_tracks(board)))
            .unwrap_or_default();
        Surroundings { in_locked_group: self.locked.contains(&id), generator, ..self.clone() }
    }

    pub fn of_whole_board(board: &Board, net_classes: Vec<String>) -> Surroundings {
        let mut locked = locked_by_group(&board.groups, &[]);
        for footprint in board.footprints.iter().filter(|footprint| !footprint.groups.is_empty()) {
            locked.extend(locked_by_group(&footprint.groups, &board.groups));
        }
        Surroundings {
            nets: Arc::new(board.nets.clone()),
            legacy: Some(Arc::new((*board.legacy).clone())),
            net_classes,
            has_board: true,
            legacy_teardrops: board.legacy_teardrops,
            copper_layer_count: board.copper_layer_count,
            enabled_layers: board.enabled_layers,
            pad_edit_mode: board.footprints.iter().flat_map(|footprint| &footprint.pads).any(|pad| pad.entered),
            entered_pad_spoke_width: board.footprints.iter().flat_map(|footprint| &footprint.pads).rfind(|pad| pad.entered).and_then(|pad| pad.padstack.copper_layer(F_CU).thermal_spoke_width),
            locked: Arc::new(locked),
            parent: Kiid::default().to_string(),
            ..Surroundings::default()
        }
    }

    pub fn of_screen(part: Option<&LibSymbol>, sheet_path: KiidPath) -> Surroundings {
        Surroundings { sheet_path: Some(sheet_path), part: part.cloned(), view: part.map(SymbolView::of), ..Surroundings::default() }
    }

    pub fn with_cell(mut self, column_width: i32, row_height: i32) -> Surroundings {
        self.cell_column_width = column_width;
        self.cell_row_height = row_height;
        self
    }

    pub fn with_component_class(mut self, name: Option<String>) -> Surroundings {
        self.component_class = name;
        self
    }

    pub fn part(&self) -> Option<&LibSymbol> {
        self.part.as_ref()
    }

    pub fn locked(&self) -> &HashSet<Kiid> {
        &self.locked
    }

    pub fn cx(&self, owner: Owner) -> Cx<'_> {
        Cx {
            nets: &self.nets,
            legacy: self.legacy.as_deref(),
            has_board: self.has_board,
            legacy_teardrops: self.legacy_teardrops,
            parent: &self.parent,
            net_classes: &self.net_classes,
            copper_layer_count: self.copper_layer_count,
            enabled_layers: self.enabled_layers,
            in_locked_group: self.in_locked_group,
            cell_column_width: self.cell_column_width,
            cell_row_height: self.cell_row_height,
            pad_edit_mode: self.pad_edit_mode,
            entered_pad_spoke_width: self.entered_pad_spoke_width,
            generator: self.generator,
            symbol: self.view.as_ref(),
            part: self.part.as_ref(),
            sheet_path: self.sheet_path.as_ref(),
            owner,
            net_style: self.net_style,
            component_class: self.component_class.as_deref(),
            has_lib_part: self.part.is_some(),
            parent_multi_unit: self.part.as_ref().is_some_and(|part| part.unit_count > 1),
            parent_multi_body_style: self.part.as_ref().is_some_and(|part| part.is_multi_body_style()),
            ..Cx::default()
        }
    }
}
