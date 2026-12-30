//! O modo de escrita do letter studio: preferências do editor, formatação
//! Markdown, estrutura (outline), busca/substituição e rascunhos (snapshots
//! nomeados do livro).
//!
//! Tudo aqui é puro em relação à UI (exceto os tipos de egui usados nas
//! preferências) para poder ser testado sem abrir a janela. Os arquivos ficam
//! em `.anima/techne/` — nunca dentro da pasta do livro — para não mexer no
//! manuscrito nem no índice do cofre.

use techne_gui::theme::Palette;
use eframe::egui::{Align, Color32, FontFamily, FontId};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Fontes de escrita disponíveis no editor. O terceiro campo é a família
/// registrada em `fonts.rs` (vazio = família padrão do egui).
pub const FONTS: [(&str, &str, &str); 7] = [
    ("garamond", "EB Garamond", "garamond"),
    ("playfair", "Playfair Display", "playfair"),
    ("lora", "Lora", "lora"),
    ("crimson", "Crimson Text", "crimson"),
    ("cormorant", "Cormorant", "cormorant"),
    ("inter", "Inter", ""),
    ("mono", "Mono", "mono"),
];

pub fn font_family(key: &str) -> FontFamily {
    match key {
        "inter" => FontFamily::Proportional,
        "mono" => FontFamily::Monospace,
        _ => FONTS
            .iter()
            .find(|f| f.0 == key)
            .map(|f| FontFamily::Name(f.2.into()))
            .unwrap_or_else(|| FontFamily::Name("garamond".into())),
    }
}

pub fn font_id(key: &str, size: f32) -> FontId {
    FontId::new(size, font_family(key))
}

pub const THEMES: [(&str, &str); 3] = [("paper", "Papel"), ("sepia", "Sépia"), ("night", "Noite")];

/// (fundo da página, tinta, fundo da mesa).
pub fn theme_colors(theme: &str, p: &Palette) -> (Color32, Color32, Color32) {
    match theme {
        "sepia" => (
            Color32::from_rgb(0xF4, 0xEA, 0xD7),
            Color32::from_rgb(0x3B, 0x2F, 0x22),
            Color32::from_rgb(0xE8, 0xDC, 0xC7),
        ),
        "night" => (
            Color32::from_rgb(0x1B, 0x1B, 0x1F),
            Color32::from_rgb(0xE7, 0xE2, 0xD8),
            Color32::from_rgb(0x12, 0x12, 0x15),
        ),
        _ => {
            if p.dark {
                (p.bg, p.text, p.bg_secondary)
            } else {
                (
                    Color32::from_rgb(0xFF, 0xFD, 0xF8),
                    Color32::from_rgb(0x1C, 0x1A, 0x17),
                    p.bg_secondary,
                )
            }
        }
    }
}

pub const PAGE_SIZES: [(&str, &str, f32, f32); 5] = [
    ("A5", "A5 · 14,8 × 21 cm", 148.0, 210.0),
    ("A4", "A4 · 21 × 29,7 cm", 210.0, 297.0),
    ("6x9", "6 × 9 pol (KDP)", 152.4, 228.6),
    ("55x85", "5,5 × 8,5 pol", 139.7, 215.9),
    ("letter", "Carta · 21,6 × 27,9 cm", 215.9, 279.4),
];

pub fn page_mm(key: &str, landscape: bool) -> (f32, f32) {
    let (w, h) = PAGE_SIZES
        .iter()
        .find(|p| p.0 == key)
        .map(|p| (p.2, p.3))
        .unwrap_or((148.0, 210.0));
    if landscape {
        (h, w)
    } else {
        (w, h)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WriterAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

impl WriterAlign {
    pub const ALL: [(WriterAlign, &'static str); 4] = [
        (WriterAlign::Left, "Esquerda"),
        (WriterAlign::Center, "Centro"),
        (WriterAlign::Right, "Direita"),
        (WriterAlign::Justify, "Justificado"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|x| x.0 == self)
            .map(|x| x.1)
            .unwrap_or("Esquerda")
    }

    pub fn halign(self) -> Align {
        match self {
            WriterAlign::Left | WriterAlign::Justify => Align::LEFT,
            WriterAlign::Center => Align::Center,
            WriterAlign::Right => Align::RIGHT,
        }
    }

    pub fn justify(self) -> bool {
        self == WriterAlign::Justify
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageMode {
    #[default]
    Pageless,
    Pages,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelTab {
    #[default]
    Format,
    Outline,
    Find,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WriterPrefs {
    pub font: String,
    pub size: f32,
    pub line_height: f32,
    pub align: WriterAlign,
    pub page_mode: PageMode,
    pub page_size: String,
    pub landscape: bool,
    pub margins: String,
    pub show_toolbar: bool,
    pub show_panel: bool,
    pub page_numbers: bool,
    pub editor_theme: String,
    pub goal: i64,
}

impl Default for WriterPrefs {
    fn default() -> Self {
        WriterPrefs {
            font: "garamond".into(),
            size: 18.0,
            line_height: 1.65,
            align: WriterAlign::Left,
            page_mode: PageMode::Pageless,
            page_size: "A5".into(),
            landscape: false,
            margins: "normal".into(),
            show_toolbar: true,
            show_panel: true,
            page_numbers: true,
            editor_theme: "paper".into(),
            goal: 500,
        }
    }
}

pub fn margins_factor(key: &str) -> (f32, f32) {
    // (horizontal, vertical) como fração da página.
    match key {
        "narrow" => (0.085, 0.085),
        "wide" => (0.16, 0.14),
        _ => (0.12, 0.11),
    }
}

fn editor_path(root: &Path) -> PathBuf {
    techne_core::vault::config_dir(root)
        .join("techne")
        .join("letter-writer.json")
}

pub fn load_prefs(root: &Path) -> WriterPrefs {
    std::fs::read_to_string(editor_path(root))
        .ok()
        .and_then(|s| serde_json::from_str::<WriterPrefs>(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(root: &Path, prefs: &WriterPrefs) {
    let path = editor_path(root);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(prefs) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

// ── formatação Markdown ─────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatAction {
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Quote,
    BulletList,
    NumberedList,
    Heading(u8),
    Paragraph,
}

impl FormatAction {
    pub fn label(self) -> &'static str {
        match self {
            FormatAction::Bold => "Negrito",
            FormatAction::Italic => "Itálico",
            FormatAction::Strike => "Riscado",
            FormatAction::Code => "Código",
            FormatAction::Link => "Link",
            FormatAction::Quote => "Citação",
            FormatAction::BulletList => "Lista",
            FormatAction::NumberedList => "Lista numerada",
            FormatAction::Heading(1) => "Título 1",
            FormatAction::Heading(2) => "Título 2",
            FormatAction::Heading(3) => "Título 3",
            FormatAction::Heading(_) => "Título",
            FormatAction::Paragraph => "Texto normal",
        }
    }
}

fn clamp_chars(chars: &[char], a: usize, b: usize) -> (usize, usize) {
    let a = a.min(chars.len());
    let b = b.min(chars.len());
    (a.min(b), a.max(b))
}

fn replace_chars(chars: &mut Vec<char>, start: usize, end: usize, insert: &str) {
    let insert: Vec<char> = insert.chars().collect();
    chars.splice(start..end, insert);
}

fn toggle_wrap(text: &str, sel_start: usize, sel_end: usize, marker: &str) -> (String, usize, usize) {
    let mut chars: Vec<char> = text.chars().collect();
    let (s, e) = clamp_chars(&chars, sel_start, sel_end);
    let m: Vec<char> = marker.chars().collect();
    let mlen = m.len();
    // Já envolvido imediatamente por marcadores?
    if s >= mlen
        && e + mlen <= chars.len()
        && chars[s - mlen..s] == m[..]
        && chars[e..e + mlen] == m[..]
    {
        chars.drain(e..e + mlen);
        chars.drain(s - mlen..s);
        return (chars.into_iter().collect(), s - mlen, e - mlen);
    }
    // A própria seleção já começa/termina com os marcadores?
    if e - s >= 2 * mlen && chars[s..s + mlen] == m[..] && chars[e - mlen..e] == m[..] {
        let inner_start = s + mlen;
        let inner_end = e - mlen;
        let inner: String = chars[inner_start..inner_end].iter().collect();
        let before: String = chars[..s].iter().collect();
        let after: String = chars[e..].iter().collect();
        return (format!("{before}{inner}{after}"), s, s + out_char_len(&inner));
    }
    replace_chars(&mut chars, e, e, marker);
    replace_chars(&mut chars, s, s, marker);
    (chars.into_iter().collect(), s + mlen, e + mlen)
}

fn out_char_len(s: &str) -> usize {
    s.chars().count()
}

fn line_bounds(chars: &[char], s: usize, e: usize) -> (usize, usize) {
    let n = chars.len();
    let s = s.min(n);
    let e = e.min(n);
    let mut start = s;
    while start > 0 && chars[start - 1] != '\n' {
        start -= 1;
    }
    let mut end = e;
    while end < n && chars[end] != '\n' {
        end += 1;
    }
    (start, end)
}

fn line_slices(chars: &[char], start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = start;
    loop {
        let line_start = i;
        while i < end && chars[i] != '\n' {
            i += 1;
        }
        out.push((line_start, i));
        if i >= end {
            break;
        }
        i += 1;
    }
    out
}

fn leading_heading_len(rest: &[char]) -> usize {
    let mut n = 0;
    while n < rest.len() && rest[n] == '#' && n < 6 {
        n += 1;
    }
    if n > 0 && n < rest.len() && (rest[n] == ' ' || rest[n] == '\t') {
        n + 1
    } else {
        0
    }
}

fn leading_quote_len(rest: &[char]) -> usize {
    if rest.first() == Some(&'>') {
        if rest.get(1).is_some_and(|c| *c == ' ') {
            2
        } else {
            1
        }
    } else {
        0
    }
}

fn leading_bullet_len(rest: &[char]) -> usize {
    if rest.len() >= 2
        && matches!(rest[0], '-' | '*' | '+')
        && (rest[1] == ' ' || rest[1] == '\t')
    {
        2
    } else {
        0
    }
}

fn leading_numbered_len(rest: &[char]) -> usize {
    let mut n = 0;
    while n < rest.len() && rest[n].is_ascii_digit() {
        n += 1;
    }
    if n > 0 && n + 1 < rest.len() && rest[n] == '.' && rest[n + 1] == ' ' {
        n + 2
    } else {
        0
    }
}

fn line_prefix_action(text: &str, sel_start: usize, sel_end: usize, action: FormatAction) -> (String, usize, usize) {
    let mut chars: Vec<char> = text.chars().collect();
    let (s, e) = clamp_chars(&chars, sel_start, sel_end);
    let (ls, le) = line_bounds(&chars, s, e);
    let lines = line_slices(&chars, ls, le);
    if lines.is_empty() {
        return (text.to_string(), s, e);
    }
    let all = match action {
        FormatAction::Quote => lines
            .iter()
            .all(|&(a, b)| leading_quote_len(&chars[a..b]) > 0),
        FormatAction::BulletList => lines
            .iter()
            .all(|&(a, b)| leading_bullet_len(&chars[a..b]) > 0),
        FormatAction::NumberedList => lines
            .iter()
            .all(|&(a, b)| leading_numbered_len(&chars[a..b]) > 0),
        FormatAction::Heading(level) => lines.iter().all(|&(a, b)| {
            let rest = &chars[a..b];
            let h = leading_heading_len(rest);
            h > 0 && rest[..h].iter().filter(|c| **c == '#').count() == level as usize
        }),
        FormatAction::Paragraph => false,
        _ => false,
    };
    // Aplica de baixo para cima para os índices não escorregarem.
    let mut delta_s = 0isize;
    let mut delta_e = 0isize;
    for (idx, &(a, b)) in lines.iter().enumerate().rev() {
        let rest: Vec<char> = chars[a..b].to_vec();
        let any_prefix = || {
            leading_bullet_len(&rest)
                .max(leading_numbered_len(&rest))
                .max(leading_heading_len(&rest))
                .max(leading_quote_len(&rest))
        };
        let remove_len = match action {
            FormatAction::Quote => leading_quote_len(&rest),
            FormatAction::BulletList => leading_bullet_len(&rest),
            FormatAction::NumberedList => leading_numbered_len(&rest),
            FormatAction::Heading(_) => leading_heading_len(&rest),
            FormatAction::Paragraph => any_prefix(),
            _ => 0,
        };
        let mut removed = remove_len;
        let mut inserted: String = String::new();
        if !all {
            if action == FormatAction::Paragraph {
                // Parágrafo remove qualquer prefixo de bloco da linha.
            } else if removed == 0 {
                // Troca qualquer prefixo de lista/heading/citação anterior.
                removed = any_prefix();
            }
            if action != FormatAction::Paragraph {
                inserted = match action {
                    FormatAction::Quote => "> ".into(),
                    FormatAction::BulletList => "- ".into(),
                    FormatAction::NumberedList => format!("{}. ", idx + 1),
                    FormatAction::Heading(l) => {
                        format!("{} ", "#".repeat(l.clamp(1, 6) as usize))
                    }
                    _ => String::new(),
                };
            }
        } else if matches!(action, FormatAction::Heading(_)) {
            // Mesmo nível em todas as linhas: alterna o título de volta a texto.
            removed = leading_heading_len(&rest);
        }
        if removed == 0 && inserted.is_empty() {
            continue;
        }
        replace_chars(&mut chars, a, a + removed, &inserted);
        let delta = inserted.chars().count() as isize - removed as isize;
        if a <= s {
            delta_s += delta;
        }
        if a <= e {
            delta_e += delta;
        }
    }
    let new_s = (s as isize + delta_s).max(0) as usize;
    let new_e = (e as isize + delta_e).max(new_s as isize) as usize;
    let out: String = chars.iter().collect();
    let len = out.chars().count();
    (out, new_s.min(len), new_e.min(len))
}

/// Aplica uma ação de formatação Markdown sobre a seleção em índices de
/// caractere e devolve o novo texto e a nova seleção.
pub fn apply_format(
    text: &str,
    sel_start: usize,
    sel_end: usize,
    action: FormatAction,
) -> (String, usize, usize) {
    match action {
        FormatAction::Bold => toggle_wrap(text, sel_start, sel_end, "**"),
        FormatAction::Italic => toggle_wrap(text, sel_start, sel_end, "*"),
        FormatAction::Strike => toggle_wrap(text, sel_start, sel_end, "~~"),
        FormatAction::Code => toggle_wrap(text, sel_start, sel_end, "`"),
        FormatAction::Link => {
            let chars: Vec<char> = text.chars().collect();
            let (s, e) = clamp_chars(&chars, sel_start, sel_end);
            let label: String = chars[s..e].iter().collect();
            let label = if label.trim().is_empty() { "texto".into() } else { label };
            let inserted = format!("[{label}](url)");
            let mut out: String = chars[..s].iter().collect();
            out.push_str(&inserted);
            out.extend(chars[e..].iter());
            let start = s + label.chars().count() + 3; // dentro de (url)
            (out, start, start + 3)
        }
        FormatAction::Paragraph => line_prefix_action(text, sel_start, sel_end, FormatAction::Paragraph),
        other => line_prefix_action(text, sel_start, sel_end, other),
    }
}

// ── outline ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub level: usize,
    pub title: String,
    pub char_idx: usize,
}

pub fn outline(text: &str) -> Vec<OutlineItem> {
    let mut out = Vec::new();
    let mut char_idx = 0usize;
    for line in text.split_inclusive('\n') {
        let raw = line.trim_end_matches(['\r', '\n']);
        let hashes = raw.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) {
            let rest: String = raw.chars().skip(hashes).collect();
            if let Some(title) = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('\t')) {
                let title = title.trim().trim_end_matches('#').trim();
                if !title.is_empty() {
                    out.push(OutlineItem {
                        level: hashes,
                        title: title.to_string(),
                        char_idx,
                    });
                }
            }
        }
        char_idx += line.chars().count();
    }
    out
}

// ── busca e substituição ────────────────────────────────────────────────────

fn lower_chars(s: &str) -> Vec<char> {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Todas as ocorrências (índices de caractere, sem sobreposição).
pub fn find_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let query = lower_chars(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let hay = lower_chars(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i + query.len() <= hay.len() {
        if hay[i..i + query.len()] == query[..] {
            out.push((i, i + query.len()));
            i += query.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Próxima ocorrência a partir de `from` (índice de caractere), voltando ao
/// início quando chega ao fim.
pub fn next_match(matches: &[(usize, usize)], from: usize) -> Option<(usize, usize)> {
    matches
        .iter()
        .copied()
        .find(|(s, _)| *s >= from)
        .or_else(|| matches.first().copied())
}

pub fn replace_range(text: &str, start: usize, end: usize, replacement: &str) -> (String, usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let (s, e) = clamp_chars(&chars, start, end);
    let mut out: String = chars[..s].iter().collect();
    out.push_str(replacement);
    out.extend(chars[e..].iter());
    let pos = s + replacement.chars().count();
    (out, pos, pos)
}

pub fn replace_all(text: &str, query: &str, replacement: &str) -> (String, usize) {
    let matches = find_matches(text, query);
    if matches.is_empty() {
        return (text.to_string(), 0);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut last = 0;
    for (s, e) in &matches {
        out.extend(chars[last..*s].iter());
        out.push_str(replacement);
        last = *e;
    }
    out.extend(chars[last..].iter());
    (out, matches.len())
}

// ── rascunhos (snapshots do livro) ──────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DraftChapter {
    pub path: String,
    pub title: String,
    pub head: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub name: String,
    pub book: String,
    pub created_at: u64,
    pub chapters: Vec<DraftChapter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftMeta {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub words: usize,
    pub chapters: usize,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fnv_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn drafts_dir(root: &Path, book: &str) -> PathBuf {
    techne_core::vault::config_dir(root)
        .join("techne")
        .join("letter-drafts")
        .join(fnv_hex(book))
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

fn draft_slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = fold_accent(c.to_ascii_lowercase());
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if (c.is_whitespace() || c == '-' || c == '_') && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "rascunho".into()
    } else {
        out
    }
}

fn draft_meta(d: &Draft) -> DraftMeta {
    DraftMeta {
        id: d.id.clone(),
        name: d.name.clone(),
        created_at: d.created_at,
        words: d
            .chapters
            .iter()
            .map(|c| techne_core::scriptorium::count_words(&c.body))
            .sum(),
        chapters: d.chapters.len(),
    }
}

pub fn save_draft(
    root: &Path,
    book: &str,
    name: &str,
    chapters: Vec<DraftChapter>,
) -> Result<Draft, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Dê um nome ao rascunho.".into());
    }
    let created_at = now_ms();
    let id = format!("{created_at}-{}", draft_slug(name));
    let draft = Draft {
        id: id.clone(),
        name: name.to_string(),
        book: book.to_string(),
        created_at,
        chapters,
    };
    let dir = drafts_dir(root, book);
    std::fs::create_dir_all(&dir).map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    let path = dir.join(format!("{id}.json"));
    let text = serde_json::to_string_pretty(&draft).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(draft)
}

pub fn list_drafts(root: &Path, book: &str) -> Vec<DraftMeta> {
    let dir = drafts_dir(root, book);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<DraftMeta> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(d) = serde_json::from_str::<Draft>(&text) else {
            continue;
        };
        if d.chapters.is_empty() && d.name.is_empty() {
            continue;
        }
        out.push(draft_meta(&d));
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn load_draft(root: &Path, book: &str, id: &str) -> Result<Draft, String> {
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("rascunho inválido.".into());
    }
    let path = drafts_dir(root, book).join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("não consegui ler o rascunho: {e}"))?;
    serde_json::from_str::<Draft>(&text).map_err(|e| format!("rascunho corrompido: {e}"))
}

pub fn delete_draft(root: &Path, book: &str, id: &str) -> Result<(), String> {
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("rascunho inválido.".into());
    }
    let path = drafts_dir(root, book).join(format!("{id}.json"));
    std::fs::remove_file(&path).map_err(|e| format!("não consegui apagar o rascunho: {e}"))
}

pub fn draft_date(created_at: u64) -> String {
    let secs = created_at / 1000;
    let dt = chrono::DateTime::from_timestamp(secs as i64, 0).unwrap_or_else(chrono::Utc::now);
    let local = dt.with_timezone(&chrono::Local);
    local.format("%d/%m/%Y · %H:%M").to_string()
}

// ── estado do escritor ──────────────────────────────────────────────────────

pub struct WriterTimer {
    pub total_secs: u64,
    pub remaining_secs: u64,
    pub running: bool,
    last: Option<Instant>,
}

impl Default for WriterTimer {
    fn default() -> Self {
        WriterTimer {
            total_secs: 25 * 60,
            remaining_secs: 25 * 60,
            running: false,
            last: None,
        }
    }
}

impl WriterTimer {
    pub fn tick(&mut self) -> bool {
        if !self.running {
            self.last = None;
            return false;
        }
        let now = Instant::now();
        if let Some(last) = self.last {
            let dt = now.duration_since(last);
            if dt >= std::time::Duration::from_millis(250) {
                let secs = dt.as_secs();
                if secs > 0 {
                    self.remaining_secs = self.remaining_secs.saturating_sub(secs);
                    self.last = Some(last + std::time::Duration::from_secs(secs));
                    if self.remaining_secs == 0 {
                        self.running = false;
                        self.last = None;
                    }
                }
            }
        } else {
            self.last = Some(now);
        }
        self.running
    }

    pub fn toggle(&mut self) {
        if self.remaining_secs == 0 {
            self.remaining_secs = self.total_secs;
        }
        self.running = !self.running;
        self.last = None;
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.remaining_secs = self.total_secs;
        self.last = None;
    }

    pub fn set_minutes(&mut self, minutes: u64) {
        self.total_secs = minutes.saturating_mul(60).max(60);
        self.remaining_secs = self.total_secs;
        self.running = false;
        self.last = None;
    }

    pub fn label(&self) -> String {
        let m = self.remaining_secs / 60;
        let s = self.remaining_secs % 60;
        format!("{m:02}:{s:02}")
    }
}

pub struct DraftPreviewState {
    pub draft: Draft,
    pub chapter: usize,
    pub confirm_restore: bool,
    pub confirm_delete: bool,
}

pub struct WriterState {
    pub prefs: WriterPrefs,
    pub loaded_root: Option<PathBuf>,
    pub focus: bool,
    pub panel: PanelTab,
    pub pending: Option<FormatAction>,
    pub jump: Option<usize>,
    pub jump_sel: Option<(usize, usize)>,
    pub selection: Option<(usize, usize)>,
    pub caret_epoch: f64,
    pub find_query: String,
    pub replace_query: String,
    pub find_at: usize,
    pub drafts: Vec<DraftMeta>,
    pub drafts_book: Option<String>,
    pub draft_name: Option<String>,
    pub draft_error: Option<String>,
    pub preview: Option<DraftPreviewState>,
    pub timer: WriterTimer,
}

impl Default for WriterState {
    fn default() -> Self {
        WriterState {
            prefs: WriterPrefs::default(),
            loaded_root: None,
            focus: false,
            panel: PanelTab::Format,
            pending: None,
            jump: None,
            jump_sel: None,
            selection: None,
            caret_epoch: 0.0,
            find_query: String::new(),
            replace_query: String::new(),
            find_at: 0,
            drafts: Vec::new(),
            drafts_book: None,
            draft_name: None,
            draft_error: None,
            preview: None,
            timer: WriterTimer::default(),
        }
    }
}

impl WriterState {
    pub fn modal_open(&self) -> bool {
        self.preview.is_some()
    }

    pub fn ensure_loaded(&mut self, root: &Path) {
        if self.loaded_root.as_deref() != Some(root) {
            self.prefs = load_prefs(root);
            self.loaded_root = Some(root.to_path_buf());
            self.focus = false;
            self.preview = None;
            self.drafts_book = None;
            self.jump = None;
            self.jump_sel = None;
            self.selection = None;
            self.caret_epoch = 0.0;
            self.pending = None;
        }
    }

    pub fn save_prefs(&self, root: &Path) {
        save_prefs(root, &self.prefs);
    }

    pub fn sync_drafts(&mut self, root: &Path, book: &str, force: bool) {
        if force || self.drafts_book.as_deref() != Some(book) {
            self.drafts = list_drafts(root, book);
            self.drafts_book = Some(book.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_e_italico_envolvem_e_desfazem() {
        let (t, s, e) = apply_format("um texto aqui", 3, 8, FormatAction::Bold);
        assert_eq!(t, "um **texto** aqui");
        assert_eq!((s, e), (5, 10));
        let (t2, s2, e2) = apply_format(&t, s, e, FormatAction::Bold);
        assert_eq!(t2, "um texto aqui");
        assert_eq!((s2, e2), (3, 8));
        let (t3, _, _) = apply_format("abc", 0, 3, FormatAction::Italic);
        assert_eq!(t3, "*abc*");
    }

    #[test]
    fn heading_quote_e_listas_trocam_prefixo_da_linha() {
        let (t, _, _) = apply_format("o céu\nsegunda", 0, 0, FormatAction::Heading(1));
        assert_eq!(t, "# o céu\nsegunda");
        let (t, _, _) = apply_format(&t, 2, 2, FormatAction::Heading(2));
        assert_eq!(t, "## o céu\nsegunda");
        let (t, _, _) = apply_format(&t, 2, 2, FormatAction::Paragraph);
        assert_eq!(t, "o céu\nsegunda");
        let (t, _, _) = apply_format("a\nb", 0, 3, FormatAction::BulletList);
        assert_eq!(t, "- a\n- b");
        let (t, _, _) = apply_format(&t, 0, 6, FormatAction::NumberedList);
        assert_eq!(t, "1. a\n2. b");
        let (t, _, _) = apply_format("fala", 0, 4, FormatAction::Quote);
        assert_eq!(t, "> fala");
    }

    #[test]
    fn outline_le_titulos_markdown() {
        let items = outline("intro\n# o céu\ntexto\n## parte\n## grafia ##\n###\n");
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].title, "o céu");
        assert_eq!(items[0].level, 1);
        assert_eq!(items[0].char_idx, 6);
        assert_eq!(items[1].title, "parte");
        assert_eq!(items[2].title, "grafia");
    }

    #[test]
    fn busca_e_substituicao_em_caracteres() {
        let text = "Céu azul, céu claro";
        let m = find_matches(text, "céu");
        assert_eq!(m, vec![(0, 3), (10, 13)]);
        let (out, n) = replace_all(text, "céu", "mar");
        assert_eq!(out, "mar azul, mar claro");
        assert_eq!(n, 2);
        let (out2, s, e) = replace_range(text, 10, 13, "sol");
        assert_eq!(out2, "Céu azul, sol claro");
        assert_eq!((s, e), (13, 13));
    }

    #[test]
    fn rascunhos_gravam_listam_carregam_e_apagam() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let chapters = vec![DraftChapter {
            path: "Livros/A/Manuscrito/01.md".into(),
            title: "Um".into(),
            head: "---\ntitulo: Um\n---\n".into(),
            body: "texto do primeiro".into(),
        }];
        let d = save_draft(root, "Livros/A/A.md", "Versão azul", chapters.clone()).unwrap();
        assert!(d.id.ends_with("-versao-azul"));
        let list = list_drafts(root, "Livros/A/A.md");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Versão azul");
        assert_eq!(list[0].words, 3);
        let back = load_draft(root, "Livros/A/A.md", &d.id).unwrap();
        assert_eq!(back.chapters.len(), 1);
        assert_eq!(back.chapters[0].body, "texto do primeiro");
        delete_draft(root, "Livros/A/A.md", &d.id).unwrap();
        assert!(list_drafts(root, "Livros/A/A.md").is_empty());
        assert!(save_draft(root, "Livros/A/A.md", "   ", chapters).is_err());
    }

    #[test]
    fn prefs_vao_e_voltam() {
        let tmp = tempfile::tempdir().unwrap();
        let mut prefs = WriterPrefs::default();
        prefs.font = "lora".into();
        prefs.size = 21.0;
        prefs.align = WriterAlign::Justify;
        prefs.page_mode = PageMode::Pages;
        prefs.page_size = "A4".into();
        prefs.landscape = true;
        prefs.show_toolbar = false;
        prefs.goal = 800;
        save_prefs(tmp.path(), &prefs);
        assert_eq!(load_prefs(tmp.path()), prefs);
    }

    #[test]
    fn timer_conta_e_para() {
        let mut t = WriterTimer::default();
        t.set_minutes(1);
        assert_eq!(t.label(), "01:00");
        t.running = true;
        t.remaining_secs = 1;
        t.last = Some(Instant::now() - std::time::Duration::from_secs(2));
        assert!(!t.tick());
        assert_eq!(t.remaining_secs, 0);
    }
}
