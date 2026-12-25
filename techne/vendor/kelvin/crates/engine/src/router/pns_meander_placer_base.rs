// Port of KiCad 10.0.8 pcbnew/router/pns_meander_placer_base.h and pns_meander_placer_base.cpp.

use crate::geom::V2;

use super::pns_item::{ItemId, ItemRef, ANY_T};
use super::pns_itemset::ItemSet;
use super::pns_line::Line;
use super::pns_meander::{MeanderSettings, MeanderShape, MeanderType, MeanderedLine};
use super::pns_node::{Constraint, ConstraintType, NodeId, World};
use super::pns_solid::Solid;

const LENGTH_TARGET_TOLERANCE: i32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuningStatus {
    TooShort = 0,
    TooLong,
    Tuned,
}

pub trait MeanderPlacerBase {
    fn meander_settings(&self) -> &MeanderSettings;

    fn update_settings(&mut self, settings: &MeanderSettings);

    fn clearance(&self) -> i32;

    fn check_fit(&self, _result: &MeanderedLine, _shape: &MeanderShape) -> bool {
        false
    }
}

pub fn amplitude_step(settings: &mut MeanderSettings, sign: i32) {
    let a = settings.max_amplitude + sign * settings.step;
    settings.max_amplitude = a.max(settings.min_amplitude);
}

pub fn spacing_step(settings: &mut MeanderSettings, current_width: i32, clearance: i32, sign: i32) {
    let s = settings.spacing + sign * settings.step;
    settings.spacing = s.max(current_width + clearance);
}

pub fn clearance(world: &World<'_>, item_to_check: ItemRef<'_>, current_layer: i32, current_width: i32) -> i32 {
    let mut constraint = Constraint::default();
    let resolver = world.get_rule_resolver().expect("meander placer needs a rule resolver");
    resolver.query_constraint(ConstraintType::Clearance, Some(item_to_check), None, current_layer, &mut constraint);

    if !constraint.value.has_min() {
        return current_width;
    }
    constraint.value.min()
}

fn solid<'w>(world: &'w World<'_>, pad: Option<ItemId>) -> Option<&'w Solid> {
    pad.and_then(|id| world.item(id).as_solid())
}

pub fn line_length(world: &World<'_>, line: &ItemSet, start_pad: Option<ItemId>, end_pad: Option<ItemId>, net_class: Option<&str>) -> i64 {
    if line.empty() {
        return 0;
    }
    let iface = world.iface().expect("meander placer needs a router interface");
    iface.calculate_routed_path_length(world, line, solid(world, start_pad), solid(world, end_pad), net_class)
}

pub fn line_delay(world: &World<'_>, line: &ItemSet, start_pad: Option<ItemId>, end_pad: Option<ItemId>, net_class: Option<&str>) -> i64 {
    if line.empty() {
        return 0;
    }
    let iface = world.iface().expect("meander placer needs a router interface");
    iface.calculate_routed_path_delay(world, line, solid(world, start_pad), solid(world, end_pad), net_class)
}

pub fn pad_to_die(world: &World<'_>, pads: [Option<ItemId>; 2]) -> (i32, i64) {
    let mut length = 0;
    let mut delay = 0;
    for pad in pads.into_iter().flatten() {
        let solid = world.item(pad).as_solid().expect("a terminal pad is a solid");
        length += solid.pad_to_die;
        delay += solid.pad_to_die_delay as i64;
    }
    (length, delay)
}

pub enum FitLines<'a> {
    Single(&'a Line),
    Pair(&'a Line, &'a Line),
}

pub struct MeanderFit<'a, 'r> {
    pub world: &'a World<'r>,
    pub node: NodeId,
    pub settings: &'a mut MeanderSettings,
    pub clearance: i32,
    pub lines: FitLines<'a>,
}

impl MeanderPlacerBase for MeanderFit<'_, '_> {
    fn meander_settings(&self) -> &MeanderSettings {
        self.settings
    }

    fn update_settings(&mut self, settings: &MeanderSettings) {
        *self.settings = settings.clone();
    }

    fn clearance(&self) -> i32 {
        self.clearance
    }

    fn check_fit(&self, result: &MeanderedLine, shape: &MeanderShape) -> bool {
        let w = shape.width();
        let clearance = match self.lines {
            FitLines::Single(origin) => {
                let l = Line::from_base(origin, shape.cline(0).clone());
                if self.world.check_colliding(self.node, ItemRef::from(&l), ANY_T).is_some() {
                    return false;
                }
                w + self.settings.spacing
            }
            FitLines::Pair(origin_p, origin_n) => {
                let l1 = Line::from_base(origin_p, shape.cline(0).clone());
                let l2 = Line::from_base(origin_n, shape.cline(1).clone());
                if self.world.check_colliding(self.node, ItemRef::from(&l1), ANY_T).is_some() {
                    return false;
                }
                if self.world.check_colliding(self.node, ItemRef::from(&l2), ANY_T).is_some() {
                    return false;
                }
                w + w * 3
            }
        };
        result.check_self_intersections(shape, clearance)
    }
}

pub fn find_amplitude_binary_search(
    placer: &dyn MeanderPlacerBase,
    copy: &mut MeanderShape,
    target_length: i32,
    min_amp: i32,
    max_amp: i32,
) -> i32 {
    if min_amp == max_amp {
        return max_amp;
    }

    copy.resize(placer, min_amp);
    let min_len = copy.current_length() as i32;

    copy.resize(placer, max_amp);
    let max_len = copy.current_length() as i32;

    if min_len > target_length {
        return 0;
    }
    if max_len < target_length {
        return 0;
    }

    let min_error = min_len - target_length;
    let max_error = max_len - target_length;

    if min_error.abs() < LENGTH_TARGET_TOLERANCE || max_error.abs() < LENGTH_TARGET_TOLERANCE {
        return if min_error.abs() < max_error.abs() { min_amp } else { max_amp };
    }

    let left = find_amplitude_binary_search(placer, copy, target_length, min_amp, (min_amp + max_amp) / 2);
    if left != 0 {
        return left;
    }

    let right = find_amplitude_binary_search(placer, copy, target_length, (min_amp + max_amp) / 2, max_amp);
    if right != 0 {
        return right;
    }

    0
}

pub fn find_amplitude_for_length(placer: &dyn MeanderPlacerBase, m: &MeanderShape, target_length: i32, min_amp: i32, max_amp: i32) -> i32 {
    let mut copy = m.clone();
    copy.set_target_baseline_length(m.baseline_length());

    let initial_guess = m.amplitude() as i64 - (m.current_length() - target_length as i64) / 2;

    if initial_guess >= min_amp as i64 && initial_guess <= max_amp as i64 {
        copy.resize(placer, min_amp);
        if (copy.current_length() - target_length as i64).abs() < LENGTH_TARGET_TOLERANCE as i64 {
            return initial_guess as i32;
        }
    }

    find_amplitude_binary_search(placer, &mut copy, target_length, min_amp, max_amp)
}

fn is_tunable(m: &MeanderShape) -> bool {
    m.type_() != MeanderType::Corner && m.type_() != MeanderType::Arc
}

pub fn tune_line_length(placer: &dyn MeanderPlacerBase, tuned: &mut MeanderedLine, elongation: i64) {
    let mut max_elongation: i64 = 0;
    let mut min_elongation: i64 = 0;
    let mut finished = false;

    for m in tuned.meanders().iter_mut() {
        if !is_tunable(m) {
            continue;
        }
        let mut end = m.clone();
        let end_type = if m.type_() == MeanderType::Start || m.type_() == MeanderType::Single {
            MeanderType::Single
        } else {
            MeanderType::Finish
        };

        end.set_type(end_type);
        end.recalculate(placer);

        let max_end_elongation = end.current_length() - end.baseline_length() as i64;

        if max_elongation + max_end_elongation > elongation {
            if !finished {
                m.set_type(end_type);
                m.recalculate(placer);

                if end_type == MeanderType::Single {
                    let end_min_elongation = m.min_tunable_length(placer) - m.baseline_length() as i64;
                    if min_elongation + end_min_elongation >= elongation {
                        m.make_empty(placer);
                    }
                }
                finished = true;
            } else {
                m.make_empty(placer);
            }
        }

        max_elongation += m.current_length() - m.baseline_length() as i64;
        min_elongation += m.min_tunable_length(placer) - m.baseline_length() as i64;
    }

    let mut remaining_elongation = elongation;
    let mut meander_count = 0;

    for m in tuned.meanders().iter() {
        if is_tunable(m) && m.type_() != MeanderType::Empty {
            remaining_elongation -= m.current_length() - m.baseline_length() as i64;
            meander_count += 1;
        }
    }

    let mut len_reduction_left = -remaining_elongation;
    let mut meanders_left = meander_count;

    if len_reduction_left < 0 || meanders_left == 0 {
        return;
    }

    for m in tuned.meanders().iter_mut() {
        if is_tunable(m) && m.type_() != MeanderType::Empty {
            let len_reduction_here = len_reduction_left / meanders_left as i64;
            let initial_len = m.current_length();
            let min_ampl = m.min_amplitude(placer);

            let mut amp = find_amplitude_for_length(placer, m, (initial_len - len_reduction_here) as i32, min_ampl, m.amplitude());

            if amp < min_ampl {
                amp = min_ampl;
            }

            let baseline = m.baseline_length();
            m.set_target_baseline_length(baseline);
            m.resize(placer, amp);

            len_reduction_left -= initial_len - m.current_length();
            meanders_left -= 1;

            if meanders_left == 0 {
                break;
            }
        }
    }
}

pub fn get_snapped_start_point(start_item: ItemRef<'_>, start_point: V2) -> V2 {
    if let Some(segment) = start_item.as_segment() {
        return segment.seg().nearest_point(start_point);
    }
    let arc = start_item.as_arc().expect("snapped start item is a segment or an arc");
    let a0 = arc.anchor(0);
    let a1 = arc.anchor(1);
    if (a0 - start_point).squared_euclidean_norm() <= (a1 - start_point).squared_euclidean_norm() {
        a0
    } else {
        a1
    }
}
