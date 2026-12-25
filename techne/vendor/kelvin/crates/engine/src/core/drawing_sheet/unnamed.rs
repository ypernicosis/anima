// Port of KiCad 10.0.8 pagelayout_editor/pl_editor_frame.cpp (a frame with no file starts with an empty sheet that has no name; Save asks for the file).

use std::path::{Path, PathBuf};

use crate::project::drawing_sheet::DrawingSheet;

use super::super::design::DocId;
use super::super::{Engine, SaveError, drawing_sheet_engine};

impl Engine {
    pub fn new_drawing_sheet() -> Engine {
        drawing_sheet_engine(PathBuf::new(), PathBuf::new(), DrawingSheet::empty_sheet())
    }

    pub fn save_drawing_sheet_as(&mut self, path: &Path) -> Result<Vec<PathBuf>, SaveError> {
        let path = std::path::absolute(path).map_err(|error| SaveError { path: path.to_path_buf(), error })?;
        self.design.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        if let Some(document) = self.design.drawing_sheet_doc.as_mut() {
            document.path = path;
        }
        self.modified.insert(DocId::DrawingSheet);
        self.write_document(DocId::DrawingSheet)
    }
}
