use std::fmt;
use std::path::PathBuf;

use crate::pcb::lexer::PcbError;
use crate::project::ProjectError;
use crate::sch::LoadError;

use super::disk_stamps::ChangedOnDisk;

#[derive(Debug)]
pub enum OpenError {
    Unsupported(PathBuf),
    Io { path: PathBuf, error: std::io::Error },
    Project(ProjectError),
    Schematic(LoadError),
    Board { path: PathBuf, error: PcbError },
    DrawingSheet { path: PathBuf, message: String },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Unsupported(path) => write!(f, "{}: open takes a .kicad_pro, .kicad_sch, .kicad_pcb, or .kicad_wks file", path.display()),
            OpenError::Io { path, error } => write!(f, "{}: {error}", path.display()),
            OpenError::Project(error) => error.fmt(f),
            OpenError::Schematic(error) => error.fmt(f),
            OpenError::Board { path, error } => write!(f, "{}: {error}", path.display()),
            OpenError::DrawingSheet { path, message } => write!(f, "{}: {message}", path.display()),
        }
    }
}

impl std::error::Error for OpenError {}

#[derive(Debug)]
pub struct SaveError {
    pub path: PathBuf,
    pub error: std::io::Error,
}

impl SaveError {
    pub fn changed_on_disk(&self) -> Option<&[PathBuf]> {
        self.error.get_ref().and_then(|inner| inner.downcast_ref::<ChangedOnDisk>()).map(|changed| changed.0.as_slice())
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.changed_on_disk().is_some() {
            return self.error.fmt(f);
        }
        write!(f, "{}: {}", self.path.display(), self.error)
    }
}

impl std::error::Error for SaveError {}
