use super::{Board, DrcCode, Entry, Job, Plan, RouterInputs, Severity, Stop, board_with, violations};
use crate::core::CommandError;
use crate::pcb::design_settings::BoardDesignSettings;
use crate::pcb::zone_fill::fill_board_zones_with_progress;
use std::collections::BTreeMap;

pub(in crate::core) fn check(plan: &Plan, base: &Board, log: &[Entry], inputs: &RouterInputs, job: &Job) -> Result<(), CommandError> {
    let Some(original) = &inputs.original_rules else { return Ok(()) };
    if job.stop() != Stop::Run {
        return Ok(());
    }
    let mut board = board_with(base, log);
    let limits: BTreeMap<_, _> = board
        .nets
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            let net = i as i32;
            Some((net, (name.clone(), plan.net_intent(net)?.high_voltage_spacing()?)))
        })
        .collect();
    if limits.is_empty() {
        return Ok(());
    }
    let names = || limits.values().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
    let codes = [DrcCode::Clearance, DrcCode::ShortingItems];
    let settings = BoardDesignSettings::load(inputs.project_file(), &board);
    if codes.iter().any(|&code| settings.severity(code) == Severity::Ignore) {
        return Err(CommandError::Refused(format!("Enable clearance and short checks to verify {} after project refill", names())));
    }
    if board.zones.iter().any(|z| !z.is_rule_area) {
        let fill = fill_board_zones_with_progress(&mut board, &plan.file, inputs.project_file(), &job.reporter_until(Stop::Finish), original.text.as_deref(), &original.name);
        if job.stop() != Stop::Run {
            return Ok(());
        }
        if let Some(message) = fill.rules_refusal(&format!("Project refill failed while checking {}", names())) {
            return Err(CommandError::Refused(message));
        }
        if !fill.refill_converged || !fill.refused.is_empty() {
            return Err(CommandError::Refused(format!("Project refill failed while checking {}. Repair the zones before routing.", names())));
        }
    }
    let filled: Vec<_> = board.zones.iter().enumerate().filter(|(_, z)| !z.is_rule_area).map(|(i, _)| i as u32).collect();
    let nets: BTreeMap<_, _> = board
        .footprints
        .iter()
        .flat_map(|fp| &fp.pads)
        .map(|p| (p.uuid, p.net))
        .chain(board.tracks.iter().map(|t| (t.uuid(), t.net())))
        .chain(board.zones.iter().map(|z| (z.uuid, z.net)))
        .filter(|(_, net)| limits.contains_key(net))
        .collect();
    for rules in [Some(original), inputs.rules()] {
        for issue in violations(&plan.file, inputs.project_file(), rules, board.clone(), Some(&codes), &filled, job) {
            let Some((name, nm)) = issue.items.iter().find_map(|id| limits.get(nets.get(id)?)) else { continue };
            let mm = f64::from(*nm) / 1e6;
            return Err(CommandError::Refused(format!(
                "{name} after project refill: {} at ({:.4}, {:.4}) mm. Set a persistent project clearance of at least {mm} mm, retain stricter rules and correct pad or zone spacing.",
                issue.error_message(),
                f64::from(issue.position.x) / 1e6,
                f64::from(issue.position.y) / 1e6
            )));
        }
    }
    Ok(())
}
