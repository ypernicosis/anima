// Port of KiCad 10.0.8 pcbnew/router/pns_optimizer.cpp (OPTIMIZER::Optimize( DIFF_PAIR* ), mergeDpSegments, mergeDpStep,
// findCoupledVertices, verifyDpBypass, coupledBypass, checkDpColliding).

use crate::geom::direction45::{CornerMode, Direction45};
use crate::geom::seg::Seg;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

use super::pns_diff_pair::DiffPair;
use super::pns_item::{ItemRef, ANY_T};
use super::pns_line::Line;
use super::pns_node::{NodeId, World};
use super::pns_optimizer::Optimizer;

pub fn find_coupled_vertices(vertex: V2, orig_seg: &Seg, coupled: &ShapeLineChain, pair: &DiffPair) -> Vec<i32> {
    let mut indices = Vec::new();
    for i in 0..coupled.segment_count() {
        let s = coupled.csegment(i);
        let proj_over_coupled = s.line_project(vertex);

        if s.approx_parallel(orig_seg, 1) {
            let dist = (proj_over_coupled - vertex).euclidean_norm() as i64 - pair.width() as i64;
            if pair.gap_constraint().matches(dist as i32) {
                indices.push(i);
            }
        }
    }
    indices
}

fn pair_line(pair: &mut DiffPair, is_p: bool) -> &mut Line {
    if is_p { pair.pline() } else { pair.nline() }
}

pub fn verify_dp_bypass(
    world: &World<'_>,
    node: NodeId,
    pair: &mut DiffPair,
    ref_is_p: bool,
    new_ref: &ShapeLineChain,
    new_coupled: &ShapeLineChain,
) -> bool {
    let ref_line = Line::from_base(pair_line(pair, ref_is_p), new_ref.clone());
    let coupled_line = Line::from_base(pair_line(pair, !ref_is_p), new_coupled.clone());

    if ItemRef::from(&ref_line).collide(ItemRef::from(&coupled_line), world, node, ref_line.base.layers.start()) {
        return false;
    }
    if world.check_colliding(node, ItemRef::from(&ref_line), ANY_T).is_some() {
        return false;
    }
    if world.check_colliding(node, ItemRef::from(&coupled_line), ANY_T).is_some() {
        return false;
    }
    true
}

pub fn coupled_bypass(
    world: &World<'_>,
    node: NodeId,
    pair: &mut DiffPair,
    ref_is_p: bool,
    ref_: &ShapeLineChain,
    ref_bypass: &ShapeLineChain,
    coupled: &ShapeLineChain,
    new_coupled: &mut ShapeLineChain,
) -> bool {
    let v_start_idx = find_coupled_vertices(ref_bypass.cpoint(0), &ref_bypass.csegment(0), coupled, pair);
    let dir = Direction45::from_seg(&ref_bypass.csegment(0), false);

    let mut best_length: i64 = -1;
    let mut best_bypass = None;

    for &start in &v_start_idx {
        for j in 1..coupled.point_count() - 1 {
            let delta = (start - j).abs();
            if delta > 1 {
                let vs = coupled.cpoint(start);
                let bypass = dir.build_initial_trace(vs, coupled.cpoint(j), dir.is_diagonal(), CornerMode::Mitered45);

                let coupled_length = pair.coupled_length_chains(ref_, &bypass);

                let mut candidate = coupled.clone();
                let si = start;
                let ei = j;

                if si < ei {
                    candidate.replace(si, ei, &bypass);
                } else {
                    candidate.replace(ei, si, &bypass.reverse());
                }

                if coupled_length > best_length && verify_dp_bypass(world, node, pair, ref_is_p, ref_, &candidate) {
                    best_bypass = Some(candidate);
                    best_length = coupled_length;
                }
            }
        }
    }

    match best_bypass {
        Some(bypass) => {
            *new_coupled = bypass;
            true
        }
        None => false,
    }
}

impl Optimizer {
    fn merge_dp_step(&self, world: &World<'_>, pair: &mut DiffPair, try_p: bool, step: i32) -> bool {
        let node = self.world();
        let mut n = 1;

        let current_path = if try_p { pair.cp().clone() } else { pair.cn().clone() };
        let mut coupled_path = if try_p { pair.cn().clone() } else { pair.cp().clone() };

        let n_segs = current_path.segment_count() - 1;

        let clen_pre = pair.coupled_length_chains(&current_path, &coupled_path);
        let budget = clen_pre / 10;

        while n < n_segs - step {
            let s1 = current_path.csegment(n);
            let s2 = current_path.csegment(n + step);

            let dir1 = Direction45::from_seg(&s1, false);
            let dir2 = Direction45::from_seg(&s2, false);

            if dir1.is_obtuse(&dir2) {
                let bypass = Direction45::default().build_initial_trace(s1.a, s2.b, dir1.is_diagonal(), CornerMode::Mitered45);
                let mut new_coup = ShapeLineChain::new();

                let mut new_ref = current_path.clone();
                new_ref.replace(s1.index, s2.index, &bypass);

                let delta_uni = pair.coupled_length_chains(&new_ref, &coupled_path) - clen_pre + budget;

                if coupled_bypass(world, node, pair, try_p, &new_ref, &bypass, &coupled_path, &mut new_coup) {
                    let delta_coupled = pair.coupled_length_chains(&new_ref, &new_coup) - clen_pre + budget;

                    if delta_coupled >= 0 {
                        new_ref.simplify2(true);
                        new_coup.simplify2(true);
                        pair.set_shape(new_ref, new_coup, !try_p);
                        return true;
                    }
                } else if delta_uni >= 0 && verify_dp_bypass(world, node, pair, try_p, &new_ref, &coupled_path) {
                    new_ref.simplify2(true);
                    coupled_path.simplify2(true);
                    pair.set_shape(new_ref, coupled_path, !try_p);
                    return true;
                }
            }
            n += 1;
        }
        false
    }

    fn merge_dp_segments(&self, world: &World<'_>, pair: &mut DiffPair) -> bool {
        let mut step_p = pair.cp().segment_count() - 2;
        let mut step_n = pair.cn().segment_count() - 2;

        loop {
            let max_step_p = pair.cp().segment_count() - 2;
            let max_step_n = pair.cn().segment_count() - 2;

            if step_p > max_step_p {
                step_p = max_step_p;
            }
            if step_n > max_step_n {
                step_n = max_step_n;
            }
            if step_p < 1 && step_n < 1 {
                break;
            }

            let mut found_anything_p = false;
            let mut found_anything_n = false;

            if step_p > 1 {
                found_anything_p = self.merge_dp_step(world, pair, true, step_p);
            }
            if step_n > 1 {
                found_anything_n = self.merge_dp_step(world, pair, false, step_n);
            }
            if !found_anything_n && !found_anything_p {
                step_n -= 1;
                step_p -= 1;
            }
        }
        true
    }

    pub fn optimize_diff_pair(&self, world: &World<'_>, pair: &mut DiffPair) -> bool {
        self.merge_dp_segments(world, pair)
    }
}
