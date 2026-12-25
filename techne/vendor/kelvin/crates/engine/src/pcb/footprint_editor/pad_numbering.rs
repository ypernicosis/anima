// Port of KiCad 10.0.8 PAD_TOOL::EnumeratePads (pcbnew/tools/pad_tool.cpp) without the interactive loop: the
// numbering of the pads in the order they are clicked, with SEQUENTIAL_PAD_ENUMERATION_PARAMS.

use std::collections::{BTreeMap, VecDeque};

use crate::kiid::Kiid;

use super::super::footprint::Footprint;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequentialPadEnumeration {
    pub start: i32,
    pub step: i32,
    pub prefix: String,
}

pub fn enumerate_pads(footprint: &mut Footprint, clicks: &[Kiid], params: &SequentialPadEnumeration) -> Option<String> {
    let mut seq = params.start;
    let mut stored: VecDeque<i32> = VecDeque::new();
    let mut old_numbers: BTreeMap<String, (i32, String)> = BTreeMap::new();
    let mut selected: Vec<Kiid> = Vec::new();
    let mut last = None;
    for &id in clicks {
        let Some(pad) = footprint.pads.iter_mut().find(|pad| pad.uuid == id) else { continue };
        if !pad.can_have_number() {
            continue;
        }
        if !selected.contains(&id) {
            let value = match stored.pop_front() {
                Some(value) => value,
                None => {
                    let value = seq;
                    seq += params.step;
                    value
                }
            };
            let number = format!("{}{value}", params.prefix);
            old_numbers.insert(number.clone(), (value, std::mem::replace(&mut pad.number, number.clone())));
            last = Some(number);
            selected.push(id);
        } else {
            if let Some((value, old)) = old_numbers.remove(&pad.number) {
                stored.push_back(value);
                pad.number = old.clone();
                last = Some(old);
            }
            selected.retain(|selected| *selected != id);
        }
    }
    last
}
