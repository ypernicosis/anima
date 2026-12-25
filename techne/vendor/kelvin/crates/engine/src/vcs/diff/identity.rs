use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

use crate::core::pcb_edit::drawing_uuid;
use crate::core::sch_item::set_uuid;
use crate::kiid::Kiid;
use crate::pcb::footprint::Footprint;
use crate::pcb::item::Drawing;
use crate::sch::screen::SchItem;

pub(super) const BOARD_UUIDS_SINCE: i32 = 20_211_014;
pub(super) const SCHEMATIC_UUIDS_SINCE: i32 = 20_211_123;

pub(super) fn written(format_version: i32, uuids_since: i32, id: Kiid) -> bool {
    id != Kiid::NIL && (format_version >= uuids_since || id.0[..12] == [0; 12])
}

pub(super) struct Paired<T> {
    pub both: Vec<(T, T)>,
    pub unchanged: Vec<(T, T)>,
    pub removed: Vec<T>,
    pub added: Vec<T>,
}

pub(super) fn paired<T: Copy, K: Eq + Hash>(
    before: Vec<T>,
    after: Vec<T>,
    uuid: impl Fn(T) -> Kiid,
    before_key: impl Fn(T) -> K,
    after_key: impl Fn(T) -> K,
    same: impl Fn(T, T) -> bool,
) -> Paired<T> {
    let mut holders: HashMap<Kiid, (Vec<usize>, usize)> = HashMap::new();
    for (at, &item) in before.iter().enumerate() {
        holders.entry(uuid(item)).or_default().0.push(at);
    }
    for &item in &after {
        holders.entry(uuid(item)).or_default().1 += 1;
    }
    let mut partner: Vec<Option<usize>> = vec![None; after.len()];
    let mut taken = vec![false; before.len()];
    for (at, &item) in after.iter().enumerate() {
        let id = uuid(item);
        if let (&[was], 1) = (&holders[&id].0[..], holders[&id].1)
            && id != Kiid::NIL
        {
            partner[at] = Some(was);
            taken[was] = true;
        }
    }
    let mut buckets: HashMap<K, VecDeque<usize>> = HashMap::new();
    for (at, &item) in before.iter().enumerate() {
        if !taken[at] {
            buckets.entry(before_key(item)).or_default().push_back(at);
        }
    }
    let mut unchanged = vec![false; after.len()];
    for (at, &item) in after.iter().enumerate() {
        if partner[at].is_some() {
            continue;
        }
        let Some(bucket) = buckets.get_mut(&after_key(item)) else { continue };
        let Some(found) = bucket.iter().position(|&was| same(before[was], item)) else { continue };
        let was = bucket.remove(found).expect("a found position is in the bucket");
        partner[at] = Some(was);
        taken[was] = true;
        unchanged[at] = true;
    }
    let mut shared: HashMap<Kiid, VecDeque<usize>> = HashMap::new();
    for (at, &item) in before.iter().enumerate() {
        if !taken[at] && uuid(item) != Kiid::NIL {
            shared.entry(uuid(item)).or_default().push_back(at);
        }
    }
    for (at, &item) in after.iter().enumerate() {
        if partner[at].is_none()
            && let Some(was) = shared.get_mut(&uuid(item)).and_then(VecDeque::pop_front)
        {
            partner[at] = Some(was);
            taken[was] = true;
        }
    }
    let mut out = Paired { both: Vec::new(), unchanged: Vec::new(), removed: Vec::new(), added: Vec::new() };
    for (at, &item) in after.iter().enumerate() {
        match partner[at] {
            Some(was) if unchanged[at] => out.unchanged.push((before[was], item)),
            Some(was) => out.both.push((before[was], item)),
            None => out.added.push(item),
        }
    }
    out.removed = before.iter().zip(&taken).filter(|(_, taken)| !**taken).map(|(&item, _)| item).collect();
    out
}

pub(super) fn drop_render_cache(drawing: &mut Drawing) {
    match drawing {
        Drawing::Text(text) => text.base.render_cache = None,
        Drawing::TextBox(textbox) => textbox.text.render_cache = None,
        Drawing::Dimension(dimension) => dimension.text.base.render_cache = None,
        Drawing::Table(table) => table.cells.iter_mut().for_each(|cell| cell.textbox.text.render_cache = None),
        Drawing::Shape(_) | Drawing::Target(_) | Drawing::ReferenceImage(_) | Drawing::Barcode(_) => {}
    }
}

fn anonymise_drawing(drawing: &mut Drawing) {
    *drawing_uuid(drawing) = Kiid::NIL;
    if let Drawing::Table(table) = drawing {
        table.cells.iter_mut().for_each(|cell| cell.textbox.uuid = Kiid::NIL);
    }
    drop_render_cache(drawing);
}

pub(super) fn anonymous_drawing(drawing: &Drawing) -> Drawing {
    let mut copy = drawing.clone();
    anonymise_drawing(&mut copy);
    copy
}

pub(super) fn authored(footprint: &Footprint) -> Footprint {
    let mut copy = footprint.clone();
    copy.fields.iter_mut().for_each(|field| field.text.base.render_cache = None);
    copy.drawings.iter_mut().for_each(drop_render_cache);
    copy
}

pub(super) fn anonymous_footprint(footprint: &Footprint) -> Footprint {
    let mut copy = authored(footprint);
    copy.uuid = Kiid::NIL;
    copy.fields.iter_mut().for_each(|field| field.text.uuid = Kiid::NIL);
    copy.generated_field_ids.iter_mut().for_each(|ids| *ids = (Kiid::NIL, Kiid::NIL));
    for pad in &mut copy.pads {
        pad.uuid = Kiid::NIL;
        pad.padstack.copper_props.values_mut().for_each(|props| props.custom_shapes.iter_mut().for_each(|primitive| primitive.shape.uuid = Kiid::NIL));
    }
    copy.drawings.iter_mut().for_each(anonymise_drawing);
    copy.zones.iter_mut().for_each(|zone| zone.uuid = Kiid::NIL);
    copy.points.iter_mut().for_each(|point| point.uuid = Kiid::NIL);
    for group in &mut copy.groups {
        group.uuid = Kiid::NIL;
        group.members.fill(Kiid::NIL);
    }
    copy
}

pub(super) fn anonymous_item(item: &SchItem) -> SchItem {
    let mut copy = item.clone();
    set_uuid(&mut copy, Kiid::NIL);
    match &mut copy {
        SchItem::Sheet(sheet) => sheet.pins.iter_mut().for_each(|pin| pin.uuid = Kiid::NIL),
        SchItem::Symbol(symbol) => symbol.pins.iter_mut().for_each(|pin| pin.uuid = Kiid::NIL),
        SchItem::Table(table) => table.cells.iter_mut().for_each(|cell| cell.uuid = Kiid::NIL),
        SchItem::Group(group) => group.members.fill(Kiid::NIL),
        _ => {}
    }
    copy
}
