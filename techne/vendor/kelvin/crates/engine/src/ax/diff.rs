use std::path::Path;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::vcs::diff::{Diff, DiffError, DocKind, NO_CHANGES, Pair, Status, absent_sides, named_design, resolve_pair};

use super::{AxError, Fault, Hint};

const SOURCES: &str = "name revisions git knows and, if the project is elsewhere, its .kicad_pro; with no names, HEAD is compared with the working tree";

pub enum Compared {
    Both(Box<Pair>),
    OneSided { kind: DocKind, file: String, absent: String },
}

pub fn diff_fault(error: DiffError) -> AxError {
    let fault = match &error {
        DiffError::Argument(_) => Fault::BadArgument,
        DiffError::Missing { .. } => Fault::NotFound,
        DiffError::Git(_) | DiffError::Io { .. } | DiffError::Parse { .. } => Fault::Refused,
    };
    AxError::new(fault, None, error.to_string(), SOURCES)
}

pub fn diff_targets(sources: &[String], view: Option<DocKind>, cwd: &Path) -> Result<Vec<Compared>, AxError> {
    let design = sources.iter().rev().find_map(|source| named_design(source, cwd)).ok_or_else(|| AxError::argument("versions", "no design file is named", SOURCES))?;
    let shown = design.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let held: &[DocKind] = match design.extension().and_then(|extension| extension.to_str()) {
        Some("kicad_pcb" | "brd") => &[DocKind::Board],
        Some("kicad_sch" | "sch") => &[DocKind::Schematic],
        _ => &[DocKind::Schematic, DocKind::Board],
    };
    if let Some(view) = view.filter(|view| !held.contains(view)) {
        return Err(AxError::argument("view", format!("{shown} holds no {}", view.noun()), "leave --view out"));
    }
    let mut targets = Vec::new();
    for &kind in held.iter().filter(|&&kind| view.is_none_or(|view| view == kind)) {
        match absent_sides(kind, sources, cwd).map_err(diff_fault)? {
            [None, None] => targets.push(Compared::Both(Box::new(resolve_pair(kind, sources, cwd).map_err(diff_fault)?))),
            [Some(_), Some(_)] => {}
            [before, after] => {
                let file = design.with_extension(kind.extension()).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                targets.push(Compared::OneSided { kind, file, absent: before.or(after).unwrap_or_default() });
            }
        }
    }
    if targets.is_empty() {
        return Err(AxError::new(Fault::NotFound, Some(&shown), "neither version holds the document", SOURCES));
    }
    Ok(targets)
}

pub struct DocumentDiff {
    pub kind: DocKind,
    pub file: String,
    pub outcome: Result<Diff, String>,
}

#[derive(Debug, Serialize)]
pub struct DiffPicture {
    pub view: &'static str,
    pub png: String,
}

pub struct DiffReport {
    pub compared: String,
    pub documents: Vec<DocumentDiff>,
    pub limit: usize,
    pub pictures: Vec<DiffPicture>,
    pub picture_error: Option<String>,
}

impl DiffReport {
    pub fn differences(&self) -> usize {
        self.documents.iter().map(|document| document.outcome.as_ref().map_or(1, |diff| diff.entries.len())).sum()
    }

    pub fn next(&self, recall: &[(&'static str, Value)]) -> Vec<Hint> {
        let most = self.documents.iter().filter_map(|document| document.outcome.as_ref().ok()).map(|diff| diff.entries.len()).max().unwrap_or(0);
        if most <= self.limit {
            return Vec::new();
        }
        let mut hint = Hint::new("diff", "the same comparison with every change listed");
        hint.args = recall.to_vec();
        vec![hint.arg("limit", most)]
    }
}

#[derive(Serialize)]
struct Counted<'a> {
    view: &'static str,
    file: &'a str,
    added: usize,
    removed: usize,
    moved: usize,
    changed: usize,
}

#[derive(Serialize)]
struct ChangeRow<'a> {
    status: &'static str,
    category: &'static str,
    name: &'a str,
    change: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheet: Option<&'a str>,
}

fn rows(diff: &Diff, limit: usize) -> Vec<ChangeRow<'_>> {
    let sheets = diff.sheets.len() > 1;
    diff.entries
        .iter()
        .take(limit)
        .map(|entry| ChangeRow {
            status: entry.status.word(),
            category: entry.category.title(),
            name: &entry.name,
            change: &entry.headline,
            sheet: diff.sheets.get(entry.sheet).filter(|_| sheets).map(|sheet| sheet.title.as_str()),
        })
        .collect()
}

impl Serialize for DiffReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("compared", &self.compared)?;
        let differences = self.differences();
        map.serialize_entry("differences", &differences)?;
        if differences == 0 {
            map.serialize_entry("summary", NO_CHANGES)?;
        }
        let counted: Vec<Counted> = self
            .documents
            .iter()
            .filter_map(|document| {
                let diff = document.outcome.as_ref().ok()?;
                Some(Counted {
                    view: document.kind.noun(),
                    file: &document.file,
                    added: diff.count(Status::Added),
                    removed: diff.count(Status::Removed),
                    moved: diff.count(Status::Moved),
                    changed: diff.count(Status::Changed),
                })
            })
            .collect();
        if !counted.is_empty() {
            map.serialize_entry("documents", &counted)?;
        }
        for document in &self.documents {
            let view = document.kind.noun();
            match &document.outcome {
                Err(absent) => map.serialize_entry(&format!("{view}_one_sided"), &format!("{} is not in {absent}, so its items are not listed", document.file))?,
                Ok(diff) if diff.entries.is_empty() => {}
                Ok(diff) => {
                    if diff.entries.len() > self.limit {
                        map.serialize_entry(&format!("{view}_showing"), &format!("{} of {}", self.limit, diff.entries.len()))?;
                    }
                    map.serialize_entry(view, &rows(diff, self.limit))?;
                }
            }
        }
        if !self.pictures.is_empty() {
            map.serialize_entry("pictures", &self.pictures)?;
        }
        if let Some(failure) = &self.picture_error {
            map.serialize_entry("picture_error", failure)?;
        }
        map.end()
    }
}
