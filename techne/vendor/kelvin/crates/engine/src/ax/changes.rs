use std::path::PathBuf;

use serde_json::{Value, json};

use crate::core::{Checkpoint, DocId, Draft, Engine};
use crate::vcs::diff::{DocKind, Pair, Side, Version};

use super::{AxError, Compared, DiffReport, DocumentDiff, Fault, diff_fault};

const SAVED: &str = "the saved files";
const REPLY_BYTES: usize = 2_500;
const ROWS: [usize; 7] = [30, 20, 12, 8, 4, 2, 1];

fn checkpoint_of<'a>(engine: &'a Engine, since: Option<&str>, draft: Option<&'a Draft>) -> Result<Option<&'a Checkpoint>, AxError> {
    let Some(name) = since else { return Ok(None) };
    engine.checkpoint_in(name, draft).map(Some).ok_or_else(|| {
        let known: Vec<&str> = engine.checkpoint_names().collect();
        let known = if known.is_empty() { "none was made".to_owned() } else { format!("the checkpoints are {}", known.join(", ")) };
        AxError::new(Fault::NotFound, Some(name), format!("there is no checkpoint named {name:?}"), format!("{known}; kelvin.checkpoint(name) names the current point"))
    })
}

fn file_name(file: &std::path::Path) -> String {
    file.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn board(engine: &Engine, checkpoint: Option<&Checkpoint>) -> Result<Option<Compared>, AxError> {
    let design = engine.design();
    let file = design.file(DocId::Board).to_path_buf();
    let held = checkpoint.and_then(|checkpoint| checkpoint.texts().get(&DocId::Board));
    let now = design.render(DocId::Board);
    let before = match held {
        Some(text) if *text == now => return Ok(None),
        Some(text) => Side::from_text(file.clone(), text.clone()),
        None if file.is_file() => Side::on_disk(file.clone(), Version::File).map_err(diff_fault)?,
        None => return Ok(Some(Compared::OneSided { kind: DocKind::Board, file: file_name(&file), absent: SAVED.to_owned() })),
    };
    let after = Side::from_text(file, now);
    Ok(Some(Compared::Both(Box::new(Pair { kind: DocKind::Board, before, after }))))
}

fn schematic(engine: &Engine, checkpoint: Option<&Checkpoint>) -> Result<Option<Compared>, AxError> {
    let design = engine.design();
    let Some(held) = design.schematic.as_ref() else { return Ok(None) };
    let Some(top) = held.top_levels.first() else { return Ok(None) };
    let root = held.screens[top.screen].file.clone();
    if !root.is_file() {
        return Ok(Some(Compared::OneSided { kind: DocKind::Schematic, file: file_name(&root), absent: SAVED.to_owned() }));
    }
    let after: Vec<(PathBuf, String)> = held.screens.iter().enumerate().map(|(index, screen)| (screen.file.clone(), design.render(DocId::Screen(index)))).collect();
    let unchanged = |checkpoint: &Checkpoint| after.iter().enumerate().all(|(index, (_, now))| checkpoint.texts().get(&DocId::Screen(index)) == Some(now));
    if checkpoint.is_some_and(unchanged) {
        return Ok(None);
    }
    let mut before: Vec<(PathBuf, String)> = Vec::new();
    let mut from_memory = false;
    for (index, screen) in held.screens.iter().enumerate() {
        match checkpoint.and_then(|checkpoint| checkpoint.texts().get(&DocId::Screen(index))) {
            Some(text) => {
                from_memory = true;
                before.push((screen.file.clone(), text.clone()));
            }
            None => match std::fs::read_to_string(&screen.file) {
                Ok(text) => before.push((screen.file.clone(), text)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(AxError::new(Fault::Refused, Some(&file_name(&screen.file)), error.to_string(), "make the file readable, then ask again")),
            },
        }
    }
    let before = if from_memory { Side::from_sheets(&design.dir, &root, &before) } else { Side::on_disk(root.clone(), Version::File) }.map_err(diff_fault)?;
    let after = Side::from_sheets(&design.dir, &root, &after).map_err(diff_fault)?;
    Ok(Some(Compared::Both(Box::new(Pair { kind: DocKind::Schematic, before, after }))))
}

pub fn compared(engine: &Engine, since: Option<&str>, draft: Option<&Draft>) -> Result<Vec<Compared>, AxError> {
    let checkpoint = checkpoint_of(engine, since, draft)?;
    let mut docs: Vec<DocId> = engine.modified().iter().copied().collect();
    docs.extend(checkpoint.into_iter().flat_map(|checkpoint| checkpoint.texts().keys().copied()));
    let mut found = Vec::new();
    if docs.iter().any(|doc| matches!(doc, DocId::Screen(_))) {
        found.extend(schematic(engine, checkpoint)?);
    }
    if docs.contains(&DocId::Board) {
        found.extend(board(engine, checkpoint)?);
    }
    Ok(found)
}

pub fn since(engine: &Engine, since: Option<&str>, draft: Option<&Draft>) -> Result<Value, AxError> {
    let mut documents = Vec::new();
    for target in compared(engine, since, draft)? {
        documents.push(match target {
            Compared::OneSided { kind, file, absent } => DocumentDiff { kind, file, outcome: Err(absent) },
            Compared::Both(pair) => DocumentDiff { kind: pair.kind, file: pair.name(), outcome: Ok(pair.diff().map_err(diff_fault)?) },
        });
    }
    let settings = since.is_none() && (engine.project_modified() || engine.drc_rules_modified());
    let compared = since.map_or_else(|| format!("{SAVED} \u{2192} this session"), |name| format!("checkpoint {name} \u{2192} this session"));
    let mut report = DiffReport { compared, documents, limit: ROWS[0], pictures: Vec::new(), picture_error: None };
    let mut value = Value::Null;
    for limit in ROWS {
        report.limit = limit;
        value = serde_json::to_value(&report).expect("a difference report serializes");
        if settings {
            value["project"] = json!("settings or design rules changed; they are not listed");
        }
        if value.to_string().len() <= REPLY_BYTES {
            break;
        }
    }
    Ok(value)
}
