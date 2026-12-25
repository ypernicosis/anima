//! Integração do modelo de edições tipadas com o container `.teda`.
//!
//! O `.teda` guarda a placa original imutável em `source/` e um documento
//! canônico `edits/board.json` com a lista de [`BoardEdit`] aplicada sobre ela.
//! Como `history/` versiona os documentos, desfazer/reverter é simplesmente
//! restaurar uma revisão; `derived` (texto KiCad, DRC, render) é sempre
//! recalculado a partir de `source/` + `edits/board.json`.

use crate::{
    apply_edits_to_pcb, AppliedEdit, BoardEdit, EditError, EditReport, EDIT_REPORT_SCHEMA,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use techne_teda::TedaProject;

/// Schema do documento de edições.
pub const BOARD_EDITS_SCHEMA: &str = "techne.teda.board_edits/1";
/// Caminho do documento de edições dentro do `.teda`.
pub const BOARD_EDITS_DOC: &str = "edits/board.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardEditsDocument {
    pub schema: String,
    pub edits: Vec<BoardEdit>,
}

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_dir() -> Result<TempDir, EditError> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("teda-edit-{}-{}-{}", std::process::id(), nanos, n));
    fs::create_dir_all(&dir).map_err(|e| EditError::Io(format!("{}: {e}", dir.display())))?;
    Ok(TempDir(dir))
}

fn safe_rel(rel: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in rel.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\0') {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Caminho (com prefixo `source/`) da placa preservada no `.teda`.
pub fn teda_board_source_rel(proj: &TedaProject) -> Option<String> {
    let normalize = |s: &str| -> String {
        if s.starts_with("source/") {
            s.to_string()
        } else {
            format!("source/{s}")
        }
    };
    if let Some(project) = proj.documents.get("project.json") {
        if let Some(src) = project
            .pointer("/import/files/board/source")
            .and_then(|v| v.as_str())
        {
            return Some(normalize(src));
        }
        if project.pointer("/source_format").and_then(|v| v.as_str()) == Some("kicad_pcb") {
            if let Some(src) = project.pointer("/import/source").and_then(|v| v.as_str()) {
                return Some(normalize(src));
            }
        }
    }
    proj.blobs
        .keys()
        .find(|k| k.starts_with("source/") && k.ends_with(".kicad_pcb"))
        .cloned()
}

/// Extrai todos os blobs `source/` para `dest` (preservando subpastas; ignora
/// caminhos que tentem sair da pasta).
pub fn materialize_teda_source(proj: &TedaProject, dest: &Path) -> Result<(), EditError> {
    fs::create_dir_all(dest).map_err(|e| EditError::Io(format!("{}: {e}", dest.display())))?;
    for (key, data) in &proj.blobs {
        let Some(rel) = key.strip_prefix("source/") else {
            continue;
        };
        let Some(rel) = safe_rel(rel) else {
            continue;
        };
        let path = dest.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| EditError::Io(format!("{}: {e}", parent.display())))?;
        }
        fs::write(&path, data).map_err(|e| EditError::Io(format!("{}: {e}", path.display())))?;
    }
    Ok(())
}

/// Lista de edições gravada no `.teda` (vazia se o documento não existir).
pub fn edits_from_teda(proj: &TedaProject) -> Result<Vec<BoardEdit>, EditError> {
    let Some(value) = proj.documents.get(BOARD_EDITS_DOC) else {
        return Ok(Vec::new());
    };
    let doc: BoardEditsDocument = serde_json::from_value(value.clone())
        .map_err(|e| EditError::InvalidArgument(format!("{BOARD_EDITS_DOC} inválido: {e}")))?;
    if doc.schema != BOARD_EDITS_SCHEMA {
        return Err(EditError::InvalidArgument(format!(
            "schema inesperado em {BOARD_EDITS_DOC}: {:?} (esperado {BOARD_EDITS_SCHEMA:?})",
            doc.schema
        )));
    }
    Ok(doc.edits)
}

/// Documento serializável de edições (para inspeção/CLI).
pub fn board_edits_document(edits: &[BoardEdit]) -> BoardEditsDocument {
    BoardEditsDocument {
        schema: BOARD_EDITS_SCHEMA.to_string(),
        edits: edits.to_vec(),
    }
}

/// Grava (ou remove, se vazio) o documento de edições no projeto em memória.
/// Não valida as edições contra a placa; use [`apply_edits_to_teda`] para isso.
pub fn set_teda_edits(proj: &mut TedaProject, edits: &[BoardEdit]) -> Result<(), EditError> {
    if edits.is_empty() {
        proj.documents.remove(BOARD_EDITS_DOC);
        return Ok(());
    }
    let doc = BoardEditsDocument {
        schema: BOARD_EDITS_SCHEMA.to_string(),
        edits: edits.to_vec(),
    };
    proj.put_json(BOARD_EDITS_DOC, &doc)
        .map_err(|e| EditError::Io(e.to_string()))
}

fn render_with_edits(
    proj: &TedaProject,
    edits: &[BoardEdit],
) -> Result<(String, EditReport), EditError> {
    let rel = teda_board_source_rel(proj).ok_or_else(|| {
        EditError::InvalidArgument("projeto .teda não tem placa KiCad preservada em source/".into())
    })?;
    if !proj.blobs.contains_key(&rel) {
        return Err(EditError::InvalidArgument(format!(
            "blob {rel} ausente no .teda"
        )));
    }
    let clean = rel.strip_prefix("source/").unwrap_or(&rel);
    let rel_path = safe_rel(clean)
        .ok_or_else(|| EditError::InvalidArgument(format!("caminho de placa inválido: {clean}")))?;
    let temp = make_temp_dir()?;
    materialize_teda_source(proj, &temp.0)?;
    let board_path = temp.0.join(&rel_path);
    if !board_path.is_file() {
        return Err(EditError::InvalidArgument(format!(
            "placa extraída não encontrada em {}",
            board_path.display()
        )));
    }
    apply_edits_to_pcb(&board_path, edits)
}

/// Texto KiCad atual da placa do `.teda` (origem preservada + edições),
/// normalizado pelo engine. Devolve também o relatório das edições.
pub fn current_teda_board_text(proj: &TedaProject) -> Result<(String, EditReport), EditError> {
    let edits = edits_from_teda(proj)?;
    render_with_edits(proj, &edits)
}

/// Grava o texto KiCad atual da placa (com edições) em `out`, atomicamente.
pub fn write_teda_current_board(proj: &TedaProject, out: &Path) -> Result<EditReport, EditError> {
    let (text, report) = current_teda_board_text(proj)?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| EditError::Io(format!("{}: {e}", parent.display())))?;
        }
    }
    let tmp = out.with_extension(format!("teda-edit-{}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes())
        .map_err(|e| EditError::Io(format!("{}: {e}", tmp.display())))?;
    if let Err(e) = fs::rename(&tmp, out) {
        let _ = fs::remove_file(&tmp);
        return Err(EditError::Io(format!("{}: {e}", out.display())));
    }
    Ok(report)
}

/// Valida `existing + new_edits` sobre a placa preservada e atualiza o
/// documento `edits/board.json`. Transacional: em erro o projeto fica intacto.
pub fn apply_edits_to_teda(
    proj: &mut TedaProject,
    new_edits: &[BoardEdit],
) -> Result<EditReport, EditError> {
    let existing = edits_from_teda(proj)?;
    let existing_len = existing.len();
    let mut combined = existing;
    combined.extend_from_slice(new_edits);
    let (_text, full) = render_with_edits(proj, &combined)?;
    // O relatório devolve apenas as edições desta chamada, com índices
    // reiniciados; as contagens refletem o board já com todas as edições.
    let report = EditReport {
        schema: EDIT_REPORT_SCHEMA.to_string(),
        applied: full
            .applied
            .into_iter()
            .skip(existing_len)
            .enumerate()
            .map(|(index, a)| AppliedEdit {
                index,
                op: a.op,
                detail: a.detail,
            })
            .collect(),
        footprints: full.footprints,
        tracks: full.tracks,
        vias: full.vias,
        nets: full.nets,
    };
    let previous = proj.documents.get(BOARD_EDITS_DOC).cloned();
    if let Err(e) = set_teda_edits(proj, &combined) {
        match previous {
            Some(v) => {
                proj.documents.insert(BOARD_EDITS_DOC.into(), v);
            }
            None => {
                proj.documents.remove(BOARD_EDITS_DOC);
            }
        }
        return Err(e);
    }
    Ok(report)
}

/// Aplica uma edição, atualiza o documento e cria uma revisão no histórico.
/// Em falha de validação ou de histórico o projeto em memória fica intacto.
pub fn apply_edit_to_teda(
    proj: &mut TedaProject,
    edit: BoardEdit,
    author: &str,
    logical_time: &str,
    label: Option<&str>,
) -> Result<EditReport, EditError> {
    let previous_docs = proj.documents.clone();
    let report = apply_edits_to_teda(proj, &[edit.clone()])?;
    let label = label
        .map(str::to_string)
        .unwrap_or_else(|| format!("edição: {}", edit.op_name()));
    if let Err(e) = proj.commit_history(&label, author, logical_time) {
        proj.documents = previous_docs;
        return Err(EditError::Write(format!("histórico: {e}")));
    }
    Ok(report)
}

/// Remove todas as edições (volta à placa original preservada em `source/`).
pub fn clear_teda_edits(proj: &mut TedaProject) -> Result<(), EditError> {
    set_teda_edits(proj, &[])
}
