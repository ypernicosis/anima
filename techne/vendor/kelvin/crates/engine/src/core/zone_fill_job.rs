use std::path::PathBuf;
use std::sync::Arc;

use super::design::RulesText;
use super::{CommandError, Engine, Stamp};
use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::zone_fill::{fill_board_zones_with_progress, fill_board_zones_without_teardrops_with_progress};
use crate::progress_reporter::ProgressReporter;
use crate::project::project_file::ProjectFile;

pub struct ZoneFillInput {
    path: PathBuf,
    board: Arc<Board>,
    project: Option<ProjectFile>,
    rules: RulesText,
    keep_nets: bool,
    of: Stamp,
}

impl Engine {
    pub fn zone_fill_input(&self) -> Result<ZoneFillInput, CommandError> {
        let Some((path, board)) = &self.design().board else {
            return Err(CommandError::Refused("the project has no board".to_string()));
        };
        Ok(ZoneFillInput {
            path: path.clone(),
            board: board.clone(),
            project: self.project.as_ref().map(|project| project.file.clone()),
            rules: self.design().rules_source().to_owned(),
            keep_nets: self.design().keep_nets_on_commit,
            of: self.stamp(),
        })
    }
}

impl ZoneFillInput {
    pub fn stamp(&self) -> &Stamp {
        &self.of
    }

    pub fn run(self, progress: &ProgressReporter) -> Result<Option<(Board, Vec<Kiid>)>, String> {
        let mut filled = (*self.board).clone();
        let report = if self.keep_nets {
            fill_board_zones_without_teardrops_with_progress(&mut filled, &self.path, self.project.as_ref(), progress, self.rules.text.as_deref(), &self.rules.name)
        } else {
            fill_board_zones_with_progress(&mut filled, &self.path, self.project.as_ref(), progress, self.rules.text.as_deref(), &self.rules.name)
        };
        if let Some(error) = report.rules_error {
            return Err(format!("the zones were not filled, the custom rules do not compile: {error}"));
        }
        Ok((!progress.is_cancelled()).then_some((filled, report.refused)))
    }
}
