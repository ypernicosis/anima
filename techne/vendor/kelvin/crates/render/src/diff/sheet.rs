use std::collections::HashMap;

use kelvin_engine::kiid::Kiid;
use kelvin_engine::vcs::diff::{Diff, ItemKind, Status};

use super::{ghost, DiffColors, Overlay, Role};
use crate::sch::{sheet_item_prims, Connectivity, SchRenderSettings, SchematicSettings, SheetContext, SheetScene};

pub struct SheetSide<'a, 'b> {
    pub context: &'b SheetContext<'a>,
    pub settings: &'b SchRenderSettings,
    pub schematic: &'b SchematicSettings,
    pub connectivity: &'b Connectivity,
}

fn draw(overlay: &Overlay, scene: &mut SheetScene, side: &SheetSide, wanted: &HashMap<Kiid, Status>, old: bool) {
    let items: Vec<(usize, Status)> = side.context.items().iter().enumerate().filter_map(|(index, item)| Some((index, *wanted.get(&item.uuid())?))).collect();
    let indices: Vec<usize> = items.iter().map(|&(index, _)| index).collect();
    let statuses: HashMap<usize, Status> = items.into_iter().collect();
    for (index, background, shape) in sheet_item_prims(side.context, side.settings, side.schematic, side.connectivity, &indices) {
        let role = match (background, old) {
            (true, _) => Role::Fill,
            (false, true) => Role::Old,
            (false, false) => Role::Solid,
        };
        overlay.put(&mut scene.scene, role, statuses[&index], &shape);
    }
}

pub fn sheet_overlay(scene: &mut SheetScene, before: Option<&SheetSide>, after: Option<&SheetSide>, diff: &Diff, sheet: usize, colors: DiffColors) -> Overlay {
    ghost(&mut scene.scene);
    let mut overlay = Overlay::new(&mut scene.scene, colors, false);
    let mut old: HashMap<Kiid, Status> = HashMap::new();
    let mut new: HashMap<Kiid, Status> = HashMap::new();
    for change in diff.changes.iter().filter(|change| change.sheet == sheet && !matches!(change.kind, ItemKind::Net | ItemKind::Setup)) {
        old.extend(change.before.iter().map(|&id| (id, change.status)));
        new.extend(change.after.iter().map(|&id| (id, change.status)));
    }
    if let Some(before) = before {
        draw(&overlay, scene, before, &old, true);
    }
    if let Some(after) = after {
        draw(&overlay, scene, after, &new, false);
    }
    overlay.mark(diff, Some(sheet));
    overlay
}
