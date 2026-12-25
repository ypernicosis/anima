use std::cell::RefCell;

use crate::kiid::Kiid;
use crate::pcb::layer::PcbLayerId;
use crate::pcb::track::BoardTrack;
use crate::sch::label::{LabelKind, LabelShape};
use crate::sch::lib_symbol::LibSymbol;
use crate::sch::screen::{SchItem, Screen};

use super::item::Cx;
use super::value::PropError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelOrigin {
    HierLabel,
    SheetPin(Option<Kiid>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    ColumnWidth(i32),
    RowHeight(i32),
    PartShowPinNumbers { lib_name: String, show: bool },
    PartShowPinNames { lib_name: String, show: bool },
    LabelShape { text: String, shape: LabelShape, origin: LabelOrigin },
    MemberLayer(PcbLayerId),
    MemberNet(i32),
    MemberSolderMask(bool),
    MemberSolderMaskMargin(Option<i32>),
}

pub type Sink = RefCell<Vec<Effect>>;

const NO_SINK: &str = "a caller that applies the change to the other items";

impl Cx<'_> {
    pub fn emit(&self, effect: Effect) -> Result<(), PropError> {
        match self.effects {
            Some(sink) => {
                sink.borrow_mut().push(effect);
                Ok(())
            }
            None => Err(PropError::SetterIncomplete(NO_SINK)),
        }
    }
}

pub fn take_table(sink: &Sink) -> Vec<Effect> {
    let mut all = sink.borrow_mut();
    let (table, rest): (Vec<Effect>, Vec<Effect>) = all.drain(..).partition(|effect| matches!(effect, Effect::ColumnWidth(_) | Effect::RowHeight(_)));
    *all = rest;
    table
}

pub fn tag_sheet(sink: &Sink, sheet: Kiid) {
    for effect in sink.borrow_mut().iter_mut() {
        if let Effect::LabelShape { origin: origin @ LabelOrigin::SheetPin(None), .. } = effect {
            *origin = LabelOrigin::SheetPin(Some(sheet));
        }
    }
}

pub fn set_hier_labels(screen: &mut Screen, text: &str, shape: LabelShape) {
    for item in &mut screen.items {
        if let SchItem::Label(label) = item
            && label.kind == LabelKind::Hierarchical
            && label.text.text == text
        {
            label.shape = shape;
        }
    }
}

pub fn set_sheet_pins(screen: &mut Screen, text: &str, shape: LabelShape, only: impl Fn(&Kiid) -> bool) {
    for item in &mut screen.items {
        if let SchItem::Sheet(sheet) = item
            && only(&sheet.uuid)
        {
            for pin in sheet.pins.iter_mut().filter(|pin| pin.text.text == text) {
                pin.shape = shape;
            }
        }
    }
}

pub fn part_name(effect: &Effect) -> Option<&str> {
    match effect {
        Effect::PartShowPinNumbers { lib_name, .. } | Effect::PartShowPinNames { lib_name, .. } => Some(lib_name),
        _ => None,
    }
}

pub fn apply_to_lib_symbol(part: &mut LibSymbol, effect: &Effect) {
    match effect {
        Effect::PartShowPinNumbers { show, .. } => part.show_pin_numbers = *show,
        Effect::PartShowPinNames { show, .. } => part.show_pin_names = *show,
        _ => {}
    }
}

pub fn apply_to_screen(screen: &mut Screen, effects: &[Effect]) {
    for effect in effects {
        match effect {
            Effect::PartShowPinNumbers { .. } | Effect::PartShowPinNames { .. } => {
                if let Some(part) = part_name(effect).and_then(|name| screen.lib_symbols.get_mut(name)) {
                    apply_to_lib_symbol(part, effect);
                }
            }
            Effect::LabelShape { text, shape, origin: LabelOrigin::HierLabel } => set_hier_labels(screen, text, *shape),
            Effect::LabelShape { text, shape, origin: LabelOrigin::SheetPin(sheet) } => set_sheet_pins(screen, text, *shape, |id| Some(*id) == *sheet),
            _ => {}
        }
    }
}

pub fn apply_to_member(track: &mut BoardTrack, effect: &Effect, net_count: usize) {
    match (effect, track) {
        (Effect::MemberLayer(layer), BoardTrack::Track(t)) => t.layer = *layer,
        (Effect::MemberLayer(layer), BoardTrack::Via(v)) => v.padstack.drill.start = *layer,
        (Effect::MemberNet(code), BoardTrack::Track(t)) => t.net = member_net(*code, net_count),
        (Effect::MemberNet(code), BoardTrack::Via(v)) => v.net = member_net(*code, net_count),
        (Effect::MemberSolderMask(has), BoardTrack::Track(t)) => t.has_solder_mask = *has,
        (Effect::MemberSolderMaskMargin(margin), BoardTrack::Track(t)) => t.local_solder_mask_margin = *margin,
        _ => {}
    }
}

fn member_net(code: i32, net_count: usize) -> i32 {
    if code >= 0 && (code as usize) < net_count { code } else { -1 }
}

pub fn is_member_effect(effect: &Effect) -> bool {
    matches!(effect, Effect::MemberLayer(_) | Effect::MemberNet(_) | Effect::MemberSolderMask(_) | Effect::MemberSolderMaskMargin(_))
}
