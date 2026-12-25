use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::core::pcb_route_limits::apply_to_board;
use crate::core::{Call, Engine};
use crate::pcb::board::Board;
use crate::pcb::write_board;
use crate::pcb::zone_fill::{fill_board_zones_with_progress, fill_board_zones_without_teardrops_with_progress};
use crate::progress_reporter::ProgressReporter;
use crate::project::project_file::ProjectFile;
use crate::router::pns_kicad_iface::BoardChange;
use crate::vcs::sha256::hash256_hex_string;
use crate::vcs::{AUTOSAVE_BASELINE, AutosaveSnapshot, HistoryConfig, HistoryManager, LocalHistory, autosave_root, autosave_snapshot, autosave_write, local_history_dir, project_file_names};

const RECOVERED: [&str; 2] = ["kicad_sch", "kicad_pcb"];

type Files = Vec<(String, PathBuf, String)>;

#[derive(Debug, Default)]
pub(in crate::core) struct RouteDraft {
    start: Option<Start>,
    written: Option<Written>,
}

#[derive(Debug)]
struct Start {
    dir: PathBuf,
    board_file: PathBuf,
    unsaved: Files,
    on_disk: Vec<(PathBuf, Option<String>)>,
    project_files: Vec<String>,
    rules_text: Option<String>,
    rules_name: String,
    project: Option<ProjectFile>,
    keeps_nets: bool,
    contract: Value,
    inexact: Option<&'static str>,
}

#[derive(Debug)]
struct Written {
    head: String,
    sha256: String,
    board_file: PathBuf,
    dir: PathBuf,
    before: Files,
    project_files: Vec<String>,
    routed: usize,
}

fn disk_hash(file: &Path) -> Option<String> {
    std::fs::read(file).ok().map(|bytes| hash256_hex_string(&bytes))
}

pub(in crate::core) fn begin(engine: &Engine, calls: &[Call]) {
    let start = Start::capture(engine, calls);
    engine.run_job().draft().start = start;
}

impl Start {
    fn capture(engine: &Engine, calls: &[Call]) -> Option<Start> {
        let at = calls.iter().position(|call| call.command == "board.autoroute" && call.args["dry_run"] != true && call.args["plan_only"] != true)?;
        let design = engine.design();
        let board_file = design.board.as_ref()?.0.clone();
        let snapshot = autosave_snapshot(engine);
        let inexact = if engine.project_modified() || engine.drc_rules_modified() {
            Some("unsaved project settings or design rules cannot be restored from a draft")
        } else if !engine.disk_changes().is_empty() {
            Some("files changed on disk after they were read")
        } else if snapshot.kept_back {
            Some("a sheet with unsaved changes cannot be written")
        } else if calls[..at].iter().any(|call| !call.command.starts_with("board.") && !call.command.starts_with("zone.")) {
            Some("the same apply changes other documents before routing")
        } else {
            None
        };
        let rules = design.rules_source();
        Some(Start {
            dir: design.dir.clone(),
            board_file,
            unsaved: snapshot.rendered(),
            on_disk: engine.stamped_files().into_iter().map(|file| (file.clone(), disk_hash(&file))).collect(),
            project_files: project_file_names(&design.dir),
            rules_text: rules.text.map(str::to_owned),
            rules_name: rules.name,
            project: engine.project.as_ref().map(|project| project.file.clone()),
            keeps_nets: design.keep_nets_on_commit,
            contract: calls[at].args.clone(),
            inexact,
        })
    }

    fn candidate(&self, base: &Board, changes: &[BoardChange], progress: &ProgressReporter) -> Result<String, String> {
        if changes.iter().any(|change| matches!(change, BoardChange::Add { group: Some(_), .. } | BoardChange::MoveFootprint { .. })) {
            return Err("the route changes groups or footprints".to_owned());
        }
        let mut board = base.clone();
        apply_to_board(&mut board, changes);
        if board.zones.iter().any(|zone| !zone.is_rule_area) {
            let fill = if self.keeps_nets { fill_board_zones_without_teardrops_with_progress } else { fill_board_zones_with_progress };
            let report = fill(&mut board, &self.board_file, self.project.as_ref(), progress, self.rules_text.as_deref(), &self.rules_name);
            if let Some(message) = report.rules_refusal("the zones were not refilled") {
                return Err(message);
            }
            if progress.is_cancelled() {
                return Err("the zone refill was stopped".to_owned());
            }
        }
        Ok(write_board(&board))
    }
}

fn manifest_file(config: &HistoryConfig, dir: &Path) -> PathBuf {
    if config.enabled { local_history_dir(config, dir).join("route-draft.json") } else { autosave_root(config, dir).join("_autosave-route-draft.json") }
}

fn another_session_left_work(history: &LocalHistory, config: &HistoryConfig, dir: &Path) -> bool {
    let pending = if config.enabled {
        history.checked_recovery_offer().is_some()
    } else {
        !HistoryManager::new(history.clone()).find_stale_autosave_files(&RECOVERED).is_empty()
    };
    let ours = std::fs::read(manifest_file(config, dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|manifest| manifest["pid"] == std::process::id() && manifest["head"] == history.head_hash());
    pending && !ours
}

fn store(dir: &Path, files: Files, config: &HistoryConfig, route_candidate: bool, first: bool, project_files: &[String]) -> bool {
    let mut snapshot = AutosaveSnapshot::of_rendered(dir.to_path_buf(), files);
    snapshot.route_candidate = route_candidate;
    autosave_write(snapshot, config, first.then(Vec::new), project_files)
}

impl RouteDraft {
    pub(in crate::core) fn resume(&mut self, contract: Value) {
        if let Some(start) = &mut self.start {
            start.contract = contract;
        }
    }

    pub(in crate::core) fn keep(&mut self, base: &Board, changes: &[BoardChange], routed: usize, progress: &ProgressReporter) -> Option<String> {
        self.start.as_ref()?;
        let written = self.written.as_ref().map(|written| written.routed);
        Some(match self.publish(base, changes, routed, progress) {
            Ok(()) => format!("{routed} routed connections are stored for recovery"),
            Err(why) => match written {
                Some(kept) => format!("{kept} routed connections are stored for recovery; a later update failed: {why}"),
                None => format!("none stored: {why}"),
            },
        })
    }

    fn publish(&mut self, base: &Board, changes: &[BoardChange], routed: usize, progress: &ProgressReporter) -> Result<(), String> {
        let Some(start) = &self.start else { return Err("no start state".to_owned()) };
        if let Some(inexact) = start.inexact {
            return Err(inexact.to_owned());
        }
        let text = start.candidate(base, changes, progress)?;
        if start.on_disk.iter().any(|(file, then)| disk_hash(file) != *then) {
            return Err("files changed on disk during routing".to_owned());
        }
        let config = HistoryConfig::for_agent(&start.dir);
        if !config.enabled && !config.backup_enabled {
            return Err("local history and backups are off".to_owned());
        }
        let history = LocalHistory::with_config(&start.dir, config.clone());
        let first = self.written.is_none();
        if first && start.unsaved.is_empty() && another_session_left_work(&history, &config, &start.dir) {
            return Err("an earlier session's unsaved work is waiting; recover or discard it first".to_owned());
        }
        let relative = crate::vcs::relative_to_project(&start.dir, &start.board_file).ok_or("the board is outside the project folder")?;
        let sha256 = hash256_hex_string(text.as_bytes());
        let mut files: Files = start.unsaved.iter().filter(|(_, file, _)| *file != start.board_file).cloned().collect();
        files.push((relative.clone(), start.board_file.clone(), text));
        if !store(&start.dir, files, &config, true, first, &start.project_files) {
            return Err("the recovery copy could not be written".to_owned());
        }
        let head = history.head_hash();
        let manifest = json!({
            "board": relative,
            "sha256": sha256,
            "head": head,
            "pid": std::process::id(),
            "kelvin": env!("CARGO_PKG_VERSION"),
            "contract": start.contract,
            "on_disk": start.on_disk.iter().map(|(file, hash)| json!([file, hash])).collect::<Vec<_>>(),
            "routed": routed,
        });
        let before = self.written.take().map_or_else(|| start.unsaved.clone(), |written| written.before);
        self.written = Some(Written { head, sha256, board_file: start.board_file.clone(), dir: start.dir.clone(), before, project_files: start.project_files.clone(), routed });
        if let Err(error) = crate::atomic_file::write(&manifest_file(&config, &start.dir), manifest.to_string().as_bytes()) {
            eprintln!("kelvin: the route draft was stored without its description: {error}");
        }
        Ok(())
    }

    pub(in crate::core) fn retract(&mut self) {
        let Some(written) = self.written.take() else { return };
        let config = HistoryConfig::for_agent(&written.dir);
        let history = LocalHistory::with_config(&written.dir, config.clone());
        if config.enabled {
            if history.head_hash() != written.head {
                return;
            }
            if !history.mark_the_files_on_disk_as_saved(AUTOSAVE_BASELINE) {
                eprintln!("kelvin: the discarded route draft could not be removed");
                return;
            }
        } else {
            let manager = HistoryManager::new(history);
            let ours = manager.find_stale_autosave_files(&RECOVERED).iter().any(|(copy, file)| *file == written.board_file && disk_hash(copy).as_ref() == Some(&written.sha256));
            if !ours {
                return;
            }
            manager.remove_autosave_files_of(std::slice::from_ref(&written.board_file));
        }
        if !written.before.is_empty() && !store(&written.dir, written.before, &config, false, false, &written.project_files) {
            eprintln!("kelvin: the recovery copy of the earlier unsaved work was not written");
        }
        let _ = std::fs::remove_file(manifest_file(&config, &written.dir));
    }
}

#[cfg(test)]
mod tests;
