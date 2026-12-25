use std::collections::{BTreeSet, HashMap};

use crate::ax::Names;
use crate::ax::review::{Parts, Rails, decoupling_pairs};
use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::drc::dp_suffix::match_dp_suffix;
use crate::pcb::net_settings::NetSettings;
use crate::project::Project;

use super::Design;
use super::pcb_route_intent::rule_constrained_nets;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LensSet {
    pub nets: BTreeSet<i32>,
    pub footprints: Vec<Kiid>,
}

pub fn power_rails(design: &Design, board: &Board) -> LensSet {
    let rails = Rails::of(design, board);
    let parts = Parts::of(design, &Names::for_design(design), board);
    let nets = (1..board.nets.len() as i32).filter(|&net| rails.is_power(net)).collect();
    let capacitors: BTreeSet<usize> = decoupling_pairs(board, &rails, &parts).iter().map(|pair| pair.cap_pad.0).collect();
    LensSet { nets, footprints: capacitors.into_iter().map(|f| board.footprints[f].uuid).collect() }
}

pub fn high_speed_pairs(design: &Design, project: Option<&Project>, board: &Board) -> LensSet {
    let classes = NetSettings::load(project.map(|project| &project.file), &board.legacy);
    let mut nets = differential_pair_nets(board);
    nets.extend(rule_constrained_nets(design, project, board));
    nets.extend((1..board.nets.len()).filter(|&net| classes.effective_net_class(&board.nets[net]).has_tuning_profile()).map(|net| net as i32));
    LensSet { nets, footprints: Vec::new() }
}

fn differential_pair_nets(board: &Board) -> BTreeSet<i32> {
    let codes: HashMap<&str, i32> = board.nets.iter().enumerate().skip(1).map(|(code, name)| (name.as_str(), code as i32)).collect();
    let mut pairs = BTreeSet::new();
    for (&name, &code) in &codes {
        let (polarity, complement, _) = match_dp_suffix(name);
        if let Some(&partner) = codes.get(complement.as_str()).filter(|_| polarity != 0) {
            pairs.extend([code, partner]);
        }
    }
    pairs
}
