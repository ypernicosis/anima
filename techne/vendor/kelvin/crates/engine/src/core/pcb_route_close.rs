use std::collections::{BTreeMap, BTreeSet};

use crate::pcb::board::Board;
use crate::router::pns_kicad_iface::BoardChange;

use super::job::{Job, Phase};
use super::pcb_route::RouterInputs;
use super::pcb_route_auto::{Connection, Entry, Plan};
use super::pcb_route_limits::{apply_to_board, built_on};
use super::pcb_route_spec::{Spec, Window};
use super::pcb_route_tune::{Tuned, open_edges, tune};

pub(super) fn read_spec(plan: &Plan, base_board: &Board, inputs: &RouterInputs, job: Option<&Job>) -> Spec {
    let mut nets: BTreeSet<i32> = plan.connections.iter().map(|connection| connection.net).collect();
    if plan.vias && let Some(intent) = &plan.intent {
        nets.extend(intent.decoupling.iter().map(|pair| pair.ground).filter(|net| plan.plane_nets.contains(net)));
    }
    if let Some(job) = job {
        job.begin_phase(Phase::Reading, nets.len());
    }
    Spec::read(base_board, &plan.file, inputs.project_file(), inputs.rules(), &nets, job)
}

pub(super) fn length_windows(plan: &Plan, spec: &Spec) -> BTreeMap<i32, Vec<Window>> {
    plan.connections.iter().filter_map(|connection| Some((connection.net, spec.net(connection.net)?.length.clone())).filter(|(_, windows)| !windows.is_empty())).collect()
}

pub(super) fn lowered(log: &[Entry], connections: &[Connection], closed: &BTreeSet<i32>, mut cut: usize) -> usize {
    loop {
        let held: BTreeSet<i32> = log[cut..].iter().flat_map(|entry| &entry.of).map(|&index| connections[index].net).filter(|net| closed.contains(net)).collect();
        match log[..cut].iter().position(|entry| entry.of.iter().any(|&index| held.contains(&connections[index].net))) {
            Some(earlier) => cut = earlier,
            None => return cut,
        }
    }
}

pub(super) fn close_lengths(plan: &Plan, base_board: &Board, inputs: &RouterInputs, log: &mut Vec<Entry>, failed: &mut BTreeMap<usize, String>, closed: &mut BTreeSet<i32>, job: &Job) -> Vec<usize> {
    let mut retry = Vec::new();
    for (&net, windows) in &plan.windows {
        if job.cancelled() {
            break;
        }
        let of_net = |index: &usize| plan.connections[*index].net == net;
        let wanted = (0..plan.connections.len()).filter(of_net).count();
        let slots: Vec<usize> = (0..log.len()).filter(|&slot| log[slot].of.iter().all(of_net)).collect();
        let Some(&last) = slots.last() else { continue };
        if slots.iter().map(|&slot| log[slot].of.len()).sum::<usize>() < wanted {
            continue;
        }
        let mut board = base_board.clone();
        for (_, entry) in log.iter().enumerate().filter(|(slot, _)| !slots.contains(slot)) {
            apply_to_board(&mut board, &entry.changes);
        }
        let laid: Vec<BoardChange> = slots.iter().flat_map(|&slot| log[slot].changes.clone()).collect();
        if built_on(log, &slots) {
            continue;
        }
        let mut whole = board.clone();
        apply_to_board(&mut whole, &laid);
        if open_edges(&whole, net) > 0 {
            continue;
        }
        let result = tune(&board, inputs, &laid, net, windows, job);
        if matches!(result, Ok(Tuned::Long { .. })) && wanted == 1 && slots.len() == 1 && log[last].of.len() == 1
            && windows.len() == 1 && windows[0].max.is_some()
        {
            retry.push(log[last].of[0]);
        }
        match result {
            Ok(Tuned::Reached { changes, .. }) => {
                for &slot in &slots {
                    log[slot].changes.clear();
                }
                log[last].changes = changes;
                closed.insert(net);
            }
            Ok(Tuned::Short { reason, .. } | Tuned::Long { reason, .. }) => {
                for &slot in slots.iter().rev() {
                    let entry = log.remove(slot);
                    failed.extend(entry.of.into_iter().map(|index| (index, format!("the length rule cannot be met: {reason}"))));
                }
            }
            Err(_) => {}
        }
    }
    retry
}
