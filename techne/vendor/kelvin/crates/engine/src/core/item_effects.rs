use std::collections::BTreeMap;

use crate::kiid::Kiid;
use crate::pcb::track::BoardTrack;
use crate::properties::effects::{self, Effect, LabelOrigin};
use crate::sch::Schematic;
use crate::sch::screen::{SchItem, Screen};

use super::commit::Commit;
use super::pcb_item::BoardItem;
use super::{CommandError, DocId, Item};

pub(super) fn apply(commit: &mut Commit, doc: DocId, holder: Kiid, effects: Vec<Effect>) -> Result<(), CommandError> {
    let pin_display = |wanted: fn(&Effect) -> Option<bool>| effects.iter().filter_map(wanted).last();
    let numbers = pin_display(|effect| match effect {
        Effect::PartShowPinNumbers { show, .. } => Some(*show),
        _ => None,
    });
    let names = pin_display(|effect| match effect {
        Effect::PartShowPinNames { show, .. } => Some(*show),
        _ => None,
    });
    if numbers.is_some() || names.is_some() {
        super::sch_pin_display::set_pin_display(commit, holder, numbers, names)?;
    }
    apply_label_shapes(commit, doc, &effects)?;
    apply_members(commit, holder, &effects)
}

fn apply_label_shapes(commit: &mut Commit, doc: DocId, effects: &[Effect]) -> Result<(), CommandError> {
    let DocId::Screen(own) = doc else { return Ok(()) };
    let mut copies: BTreeMap<usize, Screen> = BTreeMap::new();
    {
        let schematic = commit.design().schematic();
        for effect in effects {
            let Effect::LabelShape { text, shape, origin } = effect else { continue };
            match origin {
                LabelOrigin::HierLabel => {
                    effects::set_hier_labels(copy_of(&mut copies, schematic, own), text, *shape);
                    for (parent, loaded) in schematic.screens.iter().enumerate() {
                        for (sheet, &child) in loaded.screen.sheets().zip(&schematic.sheet_screens[parent]) {
                            if child == own {
                                effects::set_sheet_pins(copy_of(&mut copies, schematic, parent), text, *shape, |id| *id == sheet.uuid);
                            }
                        }
                    }
                }
                LabelOrigin::SheetPin(Some(sheet)) => {
                    effects::set_sheet_pins(copy_of(&mut copies, schematic, own), text, *shape, |id| id == sheet);
                    let child = schematic.screens[own].screen.sheets().zip(&schematic.sheet_screens[own]).find(|(found, _)| found.uuid == *sheet).map(|(_, &child)| child);
                    if let Some(child) = child {
                        effects::set_hier_labels(copy_of(&mut copies, schematic, child), text, *shape);
                    }
                }
                LabelOrigin::SheetPin(None) => {}
            }
        }
    }
    for (index, copy) in copies {
        let changed: Vec<SchItem> = commit.design().schematic().screens[index]
            .screen
            .items
            .iter()
            .zip(&copy.items)
            .filter(|(old, new)| old != new)
            .map(|(_, new)| new.clone())
            .collect();
        for item in changed {
            commit.replace(DocId::Screen(index), item.uuid(), Item::Sch(item))?;
        }
    }
    Ok(())
}

fn copy_of<'a>(copies: &'a mut BTreeMap<usize, Screen>, schematic: &Schematic, index: usize) -> &'a mut Screen {
    copies.entry(index).or_insert_with(|| Screen::clone(&schematic.screens[index].screen))
}

fn apply_members(commit: &mut Commit, holder: Kiid, effects: &[Effect]) -> Result<(), CommandError> {
    if !effects.iter().any(effects::is_member_effect) || commit.design().board.is_none() {
        return Ok(());
    }
    let board = commit.design().pcb();
    let net_count = board.nets.len();
    let Some(generator) = board.generators.iter().find(|generator| generator.uuid == holder) else { return Ok(()) };
    let changed: Vec<BoardTrack> = board
        .tracks
        .iter()
        .filter(|track| generator.members.contains(&track.uuid()))
        .filter_map(|track| {
            let mut new = track.clone();
            for effect in effects.iter().filter(|effect| effects::is_member_effect(effect)) {
                effects::apply_to_member(&mut new, effect, net_count);
            }
            (new != *track).then_some(new)
        })
        .collect();
    for track in changed {
        commit.replace(DocId::Board, track.uuid(), Item::Board(BoardItem::Track(track)))?;
    }
    Ok(())
}
