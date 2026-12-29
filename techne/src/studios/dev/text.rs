//! The text side of the dev studio: buffers, the file tree, a small real
//! tokenizer for `rs`, `gd`, `json`, `toml` and `md`, the modification gutter
//! and the search index. Nothing here draws; the studio does.

use crate::theme::Palette;
use eframe::egui::{self, Color32, FontId};
use std::collections::BTreeSet;
use std::time::SystemTime;

/// Hash determinístico do conteúdo (FNV-1a) para detectar mudança externa
/// mesmo quando o sistema de arquivos tem `mtime` grosso ou alguém faz `touch`.
pub fn content_hash(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    Plain,
    Rust,
    Gd,
    Json,
    Toml,
    Markdown,
}

impl Lang {
    pub fn from_path(path: &str) -> Lang {
        match path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
            .as_str()
        {
            "rs" => Lang::Rust,
            "gd" => Lang::Gd,
            "json" => Lang::Json,
            "toml" => Lang::Toml,
            "md" | "markdown" => Lang::Markdown,
            _ => Lang::Plain,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Lang::Plain => "texto",
            Lang::Rust => "rust",
            Lang::Gd => "gdscript",
            Lang::Json => "json",
            Lang::Toml => "toml",
            Lang::Markdown => "markdown",
        }
    }
}

/// How many edits one buffer keeps. Enough for an afternoon; the snapshots are
/// strings, so the cost is bounded by the file, not by the history depth.
const UNDO_LIMIT: usize = 256;

/// One open file in the code workspace.
///
/// The undo history belongs to the buffer, not to the editor widget: closing
/// the tab (or switching to the game/board and back) keeps `⌘Z` working on the
/// text that was typed there. `last` is the text as the editor left it last
/// frame, so a change is recorded once per edit, not once per keystroke.
#[derive(Clone, Debug)]
pub struct Buffer {
    pub rel: String,
    pub text: String,
    pub saved: String,
    undo: Vec<String>,
    redo: Vec<String>,
    last: String,
    /// Modificação do arquivo no disco quando foi aberto/salvo pela última vez.
    pub mtime: Option<SystemTime>,
    /// Hash do conteúdo conhecido no disco; `None` quando o arquivo não existia.
    pub disk_hash: Option<u64>,
    /// O arquivo mudou no disco depois da última leitura/gravação e este
    /// buffer tem edições locais: salvar por cima perderia a mudança externa.
    pub external_changed: bool,
    /// O que esta pilha conta ao histórico unificado do techne.
    pub(crate) history: crate::studios::history::Feed,
}

impl Buffer {
    #[allow(dead_code)]
    pub fn new(rel: &str, text: String) -> Buffer {
        Buffer::new_with_mtime(rel, text, None)
    }

    pub fn new_with_mtime(rel: &str, text: String, mtime: Option<SystemTime>) -> Buffer {
        Buffer {
            rel: rel.into(),
            saved: text.clone(),
            last: text.clone(),
            disk_hash: Some(content_hash(&text)),
            text,
            undo: Vec::new(),
            redo: Vec::new(),
            mtime,
            external_changed: false,
            history: crate::studios::history::Feed::fresh(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.text.clone();
        self.disk_hash = Some(content_hash(&self.saved));
        self.external_changed = false;
    }

    pub fn mark_saved_at(&mut self, mtime: Option<SystemTime>) {
        self.mark_saved();
        self.mtime = mtime;
    }

    /// Recarrega o conteúdo do disco (descarta edições locais e o histórico
    /// que poderia trazê-las de volta).
    pub fn reload_from_disk(&mut self, text: String, mtime: Option<SystemTime>) {
        self.disk_hash = Some(content_hash(&text));
        self.text = text.clone();
        self.saved = text.clone();
        self.last = text;
        self.mtime = mtime;
        self.external_changed = false;
        self.clear_history();
    }

    /// O usuário escolheu manter as edições locais sobre a versão do disco.
    pub fn accept_external(&mut self, mtime: Option<SystemTime>, disk_hash: Option<u64>) {
        self.external_changed = false;
        self.mtime = mtime;
        self.disk_hash = disk_hash;
    }

    /// Called after the editor drew the buffer: if the text changed since the
    /// previous frame, that previous text is one undo step.
    pub fn observe(&mut self) {
        if self.text == self.last {
            return;
        }
        if self.undo.len() >= UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(self.last.clone());
        self.redo.clear();
        let name = self.rel.rsplit('/').next().unwrap_or(&self.rel);
        self.history.push(format!("editar {name}"));
        self.last = self.text.clone();
    }

    #[allow(dead_code)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[allow(dead_code)]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.text.clone());
        self.text = prev;
        self.last = self.text.clone();
        self.history.note_undo();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        if self.undo.len() >= UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(self.text.clone());
        self.text = next;
        self.last = self.text.clone();
        self.history.note_redo();
        true
    }

    /// Throws the unsaved edit away and forgets the history that could bring
    /// it back (used by the "descartar" door of the exit dialog).
    pub fn discard_changes(&mut self) {
        self.text = self.saved.clone();
        self.last = self.text.clone();
        self.external_changed = false;
        self.clear_history();
    }

    /// Empties this buffer's undo stack and tells the unified history.
    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.history.clear();
    }
}

/// A row of the file tree, already ordered and indented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub dir: bool,
    pub open: bool,
}

/// The visible rows of a flat list of relative paths, respecting the folders
/// the user opened. Directories come before files, both alphabetical.
pub fn tree_rows(files: &[String], expanded: &BTreeSet<String>) -> Vec<TreeRow> {
    fn join(prefix: &str, name: &str) -> String {
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        }
    }
    fn children(prefix: &str, files: &[String]) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        for f in files {
            let rest = if prefix.is_empty() {
                Some(f.as_str())
            } else {
                f.strip_prefix(prefix).and_then(|r| r.strip_prefix('/'))
            };
            let Some(rest) = rest else { continue };
            if rest.is_empty() {
                continue;
            }
            let (name, dir) = match rest.split_once('/') {
                Some((name, _)) => (name, true),
                None => (rest, false),
            };
            let entry = (name.to_string(), dir);
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }
    fn walk(
        prefix: &str,
        depth: usize,
        files: &[String],
        expanded: &BTreeSet<String>,
        out: &mut Vec<TreeRow>,
    ) {
        for (name, dir) in children(prefix, files) {
            let path = join(prefix, &name);
            let open = dir && expanded.contains(&path);
            out.push(TreeRow {
                path: path.clone(),
                name,
                depth,
                dir,
                open,
            });
            if open {
                walk(&path, depth + 1, files, expanded, out);
            }
        }
    }
    let mut out = Vec::new();
    walk("", 0, files, expanded, &mut out);
    out
}

/// Which lines differ from the saved copy: the modification gutter.
pub fn changed_lines(text: &str, saved: &str) -> Vec<bool> {
    let now: Vec<&str> = text.split('\n').collect();
    let was: Vec<&str> = saved.split('\n').collect();
    (0..now.len()).map(|i| now.get(i) != was.get(i)).collect()
}

/// Case-insensitive matches as char offsets (`start..end`).
pub fn find_all(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle: Vec<char> = query.to_lowercase().chars().collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let hay: Vec<char> = text.chars().collect();
    let lower: Vec<char> = hay
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= lower.len() {
        if lower[i..i + needle.len()] == needle[..] {
            out.push((i, i + needle.len()));
            i += needle.len().max(1);
        } else {
            i += 1;
        }
    }
    out
}

const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];
const GD: &[&str] = &[
    "and",
    "as",
    "await",
    "break",
    "class_name",
    "const",
    "continue",
    "elif",
    "else",
    "extends",
    "false",
    "for",
    "func",
    "if",
    "in",
    "is",
    "match",
    "not",
    "null",
    "or",
    "pass",
    "preload",
    "return",
    "self",
    "signal",
    "static",
    "true",
    "var",
    "while",
];

fn keyword(lang: Lang, word: &str) -> bool {
    match lang {
        Lang::Rust => RUST.contains(&word),
        Lang::Gd => GD.contains(&word),
        Lang::Json => matches!(word, "true" | "false" | "null"),
        Lang::Toml => matches!(word, "true" | "false"),
        _ => false,
    }
}

struct Tones {
    keyword: Color32,
    string: Color32,
    comment: Color32,
    number: Color32,
    ty: Color32,
    text: Color32,
    accent: Color32,
}

fn tones(p: Palette) -> Tones {
    if p.dark {
        Tones {
            keyword: p.accent_strong,
            string: Color32::from_rgb(0x9d, 0xc4, 0xae),
            comment: p.faint,
            number: Color32::from_rgb(0xd6, 0xb2, 0x55),
            ty: Color32::from_rgb(0xa9, 0xb8, 0xd0),
            text: p.text,
            accent: p.accent,
        }
    } else {
        Tones {
            keyword: p.accent_strong,
            string: Color32::from_rgb(0x3f, 0x6b, 0x55),
            comment: p.faint,
            number: Color32::from_rgb(0x8a, 0x6a, 0x12),
            ty: Color32::from_rgb(0x52, 0x64, 0x80),
            text: p.text,
            accent: p.accent_strong,
        }
    }
}

/// A layout job with real colours: comments, strings, keywords, numbers and
/// type-like names are told apart. It is deliberately small — one pass, no
/// grammar, no tree-sitter — but it never paints the whole file one colour.
pub fn highlight(text: &str, lang: Lang, p: Palette) -> egui::text::LayoutJob {
    let t = tones(p);
    let font = FontId::monospace(12.0);
    let mut job = egui::text::LayoutJob::default();
    let push = |job: &mut egui::text::LayoutJob, s: &str, color: Color32| {
        if s.is_empty() {
            return;
        }
        job.append(
            s,
            0.0,
            egui::text::TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    };
    let mut block_comment = false;
    let mut fence = false;
    for (li, line) in text.split('\n').enumerate() {
        if li > 0 {
            push(&mut job, "\n", t.text);
        }
        if lang == Lang::Markdown {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                fence = !fence;
                push(&mut job, line, t.accent);
                continue;
            }
            if fence {
                push(&mut job, line, t.string);
                continue;
            }
            if trimmed.starts_with('#') {
                push(&mut job, line, t.keyword);
                continue;
            }
            let mut i = 0;
            let bytes = line.as_bytes();
            while i < line.len() {
                if bytes[i] == b'`' {
                    if let Some(end) = line[i + 1..].find('`') {
                        let stop = i + 1 + end + 1;
                        push(&mut job, &line[i..stop], t.accent);
                        i = stop;
                        continue;
                    }
                }
                let next = line[i..]
                    .char_indices()
                    .nth(1)
                    .map(|(j, _)| i + j)
                    .unwrap_or(line.len());
                push(&mut job, &line[i..next], t.text);
                i = next;
            }
            continue;
        }
        let mut i = 0;
        let bytes = line.as_bytes();
        while i < line.len() {
            if block_comment {
                let end = line[i..].find("*/").map(|e| i + e + 2);
                let stop = end.unwrap_or(line.len());
                push(&mut job, &line[i..stop], t.comment);
                i = stop;
                if end.is_some() {
                    block_comment = false;
                }
                continue;
            }
            let b = bytes[i];
            if b == b'/' && bytes.get(i + 1) == Some(&b'/')
                || (b == b'#' && matches!(lang, Lang::Gd | Lang::Toml))
            {
                push(&mut job, &line[i..], t.comment);
                break;
            }
            if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                if let Some(end) = line[i + 2..].find("*/") {
                    let stop = i + 2 + end + 2;
                    push(&mut job, &line[i..stop], t.comment);
                    i = stop;
                } else {
                    push(&mut job, &line[i..], t.comment);
                    block_comment = true;
                    break;
                }
                continue;
            }
            if b == b'"' || b == b'\'' || b == b'`' {
                let quote = b;
                let mut j = i + 1;
                let mut escaped = false;
                while j < line.len() {
                    let c = bytes[j];
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == quote {
                        j += 1;
                        break;
                    }
                    j += 1;
                }
                push(&mut job, &line[i..j], t.string);
                i = j;
                continue;
            }
            if b.is_ascii_digit() {
                let mut j = i + 1;
                while j < line.len()
                    && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'.' || bytes[j] == b'_')
                {
                    j += 1;
                }
                push(&mut job, &line[i..j], t.number);
                i = j;
                continue;
            }
            if b.is_ascii_alphabetic() || b == b'_' {
                let mut j = i + 1;
                while j < line.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                let word = &line[i..j];
                let color = if keyword(lang, word) {
                    t.keyword
                } else if matches!(lang, Lang::Toml) && line[j..].trim_start().starts_with('=') {
                    t.ty
                } else if word.chars().next().is_some_and(|c| c.is_uppercase()) {
                    t.ty
                } else {
                    t.text
                };
                push(&mut job, word, color);
                i = j;
                continue;
            }
            let start = i;
            i += line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            while i < line.len() {
                let c = bytes[i];
                if c.is_ascii_alphanumeric()
                    || c == b'_'
                    || c == b'"'
                    || c == b'\''
                    || c == b'`'
                    || c == b'/'
                    || c == b'#'
                {
                    break;
                }
                i += line[i..]
                    .chars()
                    .next()
                    .map(|ch| ch.len_utf8())
                    .unwrap_or(1);
            }
            push(&mut job, &line[start..i], t.text);
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Palette;

    fn palette() -> Palette {
        Palette {
            bg: Color32::WHITE,
            bg_secondary: Color32::from_gray(245),
            bg_hover: Color32::from_gray(235),
            bg_active: Color32::from_gray(225),
            border: Color32::from_gray(220),
            border_strong: Color32::from_gray(200),
            text: Color32::from_rgb(30, 30, 30),
            muted: Color32::from_gray(100),
            faint: Color32::from_gray(150),
            accent: Color32::from_rgb(0x40, 0x80, 0xc0),
            accent_strong: Color32::from_rgb(0x20, 0x50, 0x90),
            accent_soft: Color32::from_rgb(0xe0, 0xec, 0xf8),
            on_accent: Color32::WHITE,
            code_bg: Color32::from_gray(250),
            highlight: Color32::from_rgb(0xff, 0xf0, 0x90),
            error: Color32::RED,
            dark: false,
            wallpaper: false,
            paper: 1.0,
            paper_tint: Color32::WHITE,
            islands: false,
            column: false,
        }
    }

    #[test]
    fn a_arvore_mostra_e_esconde_pastas() {
        let files = vec![
            "src/main.rs".to_string(),
            "src/studios/dev.rs".to_string(),
            "README.md".to_string(),
        ];
        let mut open = BTreeSet::new();
        let rows = tree_rows(&files, &open);
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            vec!["src", "README.md"]
        );
        open.insert("src".into());
        let rows = tree_rows(&files, &open);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["src", "studios", "main.rs", "README.md"]);
        open.insert("src/studios".into());
        let rows = tree_rows(&files, &open);
        assert!(rows.iter().any(|r| r.path == "src/studios/dev.rs"));
        assert!(rows.iter().find(|r| r.name == "src").unwrap().open);
    }

    #[test]
    fn a_busca_devolve_offsets_em_chars() {
        let text = "fn main() {\n  let nome = \"main\";\n}\n";
        let m = find_all(text, "main");
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], (3, 7));
        assert_eq!(find_all(text, "MAIN").len(), 2);
        assert!(find_all(text, "").is_empty());
    }

    #[test]
    fn o_gutter_marca_as_linhas_que_mudaram() {
        let saved = "a\nb\nc";
        let now = "a\nB\nc\nd";
        assert_eq!(changed_lines(now, saved), vec![false, true, false, true]);
        assert!(changed_lines(saved, saved).iter().all(|c| !c));
    }

    #[test]
    fn o_highlight_separa_comentario_string_e_palavra() {
        let src = "// nota\nfn main() {\n    let nome = \"techne\";\n}\n";
        let job = highlight(src, Lang::Rust, palette());
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        let distinct = colors.iter().fold(Vec::new(), |mut acc: Vec<Color32>, c| {
            if !acc.contains(c) {
                acc.push(*c);
            }
            acc
        });
        assert!(
            distinct.len() >= 3,
            "comentário, palavra-chave e string: {distinct:?}"
        );
        assert!(job
            .sections
            .iter()
            .any(|s| s.format.color == palette().faint));
        assert!(job
            .sections
            .iter()
            .any(|s| s.format.color == palette().accent_strong));
    }

    #[test]
    fn o_buffer_desfaz_e_refaz_a_propria_edicao() {
        let mut b = Buffer::new("a.rs", "um\n".into());
        b.text = "um\ndois\n".into();
        b.observe();
        b.text = "um\ndois\ntres\n".into();
        b.observe();
        assert!(b.dirty());
        assert_eq!(b.text, "um\ndois\ntres\n");

        assert!(b.undo());
        assert_eq!(b.text, "um\ndois\n");
        assert!(b.undo());
        assert_eq!(b.text, "um\n");
        assert!(!b.undo());
        assert!(b.can_redo());

        assert!(b.redo());
        assert_eq!(b.text, "um\ndois\n");
        assert!(b.redo());
        assert_eq!(b.text, "um\ndois\ntres\n");
        assert!(!b.redo());

        // a new edit after undoing drops the redo branch
        assert!(b.undo());
        b.text = "um\ndois\noutro\n".into();
        b.observe();
        assert!(!b.can_redo());
    }

    #[test]
    fn os_dois_arquivos_tem_historicos_independentes() {
        let mut a = Buffer::new("a.rs", "a".into());
        let mut b = Buffer::new("b.rs", "b".into());
        a.text = "a1".into();
        a.observe();
        b.text = "b1".into();
        b.observe();
        assert!(a.undo());
        assert_eq!(a.text, "a");
        assert_eq!(b.text, "b1", "desfazer em um arquivo não toca o outro");
        assert!(b.undo());
        assert_eq!(b.text, "b");
        assert!(a.can_redo());
    }

    #[test]
    fn descartar_volta_ao_salvo_e_limpa_o_historico() {
        let mut b = Buffer::new("a.rs", "salvo".into());
        b.text = "editado".into();
        b.observe();
        b.discard_changes();
        assert_eq!(b.text, "salvo");
        assert!(!b.dirty());
        assert!(!b.can_undo());
        assert!(!b.can_redo());
    }

    #[test]
    fn o_lang_vem_da_extensao() {
        assert_eq!(Lang::from_path("src/main.rs"), Lang::Rust);
        assert_eq!(Lang::from_path("player.gd"), Lang::Gd);
        assert_eq!(Lang::from_path("dados.JSON"), Lang::Json);
        assert_eq!(Lang::from_path("Cargo.toml"), Lang::Toml);
        assert_eq!(Lang::from_path("nota.md"), Lang::Markdown);
        assert_eq!(Lang::from_path("sem_extensao"), Lang::Plain);
    }
}
