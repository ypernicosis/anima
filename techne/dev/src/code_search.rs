//! Project-wide text search for the code mode.
//!
//! Walks the project's text files (skipping hidden folders, build outputs and
//! binaries), returns one hit per matching line as `arquivo:linha:trecho`, and
//! knows how to turn a hit into a char range in the buffer so the editor can
//! jump to the file and the line.

use techne_gui::theme::Palette;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

const MAX_HITS: usize = 400;
const MAX_FILE_BYTES: u64 = 1_500_000;
const MAX_FILES: usize = 3000;
const MAX_DEPTH: usize = 8;
const SKIP_DIRS: &[&str] = &["target", "node_modules", "dist", "build", ".git"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Project-relative path with `/` separators.
    pub file: String,
    /// 1-based line number.
    pub line: usize,
    /// 0-based char column of the first match in the line.
    pub col: usize,
    /// Length of the match in chars.
    pub len: usize,
    /// Trimmed line (bounded) — the trecho shown in the results.
    pub excerpt: String,
}

impl Hit {
    /// `arquivo:linha:trecho`
    #[allow(dead_code)]
    pub fn format(&self) -> String {
        format!("{}:{}:{}", self.file, self.line, self.excerpt)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub files_searched: usize,
    pub truncated: bool,
}

fn lower_chars(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn find_in_chars(hay: &[char], needle: &[char]) -> Vec<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            out.push(i);
            i += needle.len().max(1);
        } else {
            i += 1;
        }
    }
    out
}

fn excerpt_of(line: &str) -> String {
    let trimmed = line.trim();
    let out: String = trimmed.chars().take(200).collect();
    if trimmed.chars().count() > 200 {
        format!("{out}…")
    } else {
        out
    }
}

/// One hit per matching line of a single text.
pub fn search_in_text(rel: &str, text: &str, query: &str, case_sensitive: bool) -> Vec<Hit> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle: Vec<char> = if case_sensitive {
        query.chars().collect()
    } else {
        lower_chars(query)
    };
    let mut out = Vec::new();
    for (li, line) in text.split('\n').enumerate() {
        let hay: Vec<char> = if case_sensitive {
            line.chars().collect()
        } else {
            lower_chars(line)
        };
        let found = find_in_chars(&hay, &needle);
        let Some(&col) = found.first() else {
            continue;
        };
        out.push(Hit {
            file: rel.to_string(),
            line: li + 1,
            col,
            len: needle.len(),
            excerpt: excerpt_of(line.trim_end_matches('\r')),
        });
    }
    out
}

fn collect_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    for e in items {
        if out.len() >= MAX_FILES {
            return;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        let path = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            // Do not follow symlinks out of the project.
            if !ft.is_symlink() {
                collect_files(root, &path, depth + 1, out);
            }
        } else if ft.is_file() {
            out.push(path);
        }
    }
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(1024).any(|&b| b == 0)
}

/// Searches every text file under `root`. Only `query` trimmed; empty query
/// returns an empty result.
pub fn search_project(root: &Path, query: &str, case_sensitive: bool) -> SearchResult {
    let query = query.trim();
    let mut result = SearchResult::default();
    if query.is_empty() {
        return result;
    }
    let mut files = Vec::new();
    collect_files(root, root, 0, &mut files);
    'files: for path in files {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if is_binary(&bytes) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        result.files_searched += 1;
        for hit in search_in_text(&rel, &text, query, case_sensitive) {
            if result.hits.len() >= MAX_HITS {
                result.truncated = true;
                break 'files;
            }
            result.hits.push(hit);
        }
    }
    result
}

/// Char offset of the start of a 1-based `line`.
pub fn line_start_char(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    let mut seen = 0usize;
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            seen += 1;
            if seen == line - 1 {
                return i + 1;
            }
        }
    }
    text.chars().count()
}

/// Char range (`start..end`) of a hit inside the whole file text, so the
/// editor can select the match after opening the file.
pub fn jump_range(text: &str, hit: &Hit) -> (usize, usize) {
    let start = line_start_char(text, hit.line) + hit.col;
    let total = text.chars().count();
    let start = start.min(total);
    let end = (start + hit.len.max(1)).min(total);
    (start, end)
}

/// State and UI of the global search side panel.
#[derive(Default)]
pub struct SearchPanel {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub hits: Vec<Hit>,
    pub files_searched: usize,
    pub truncated: bool,
    pub selected: usize,
    last_run: Option<(String, bool, PathBuf)>,
}

impl SearchPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run(&mut self, root: &Path) {
        let res = search_project(root, &self.query, self.case_sensitive);
        self.hits = res.hits;
        self.files_searched = res.files_searched;
        self.truncated = res.truncated;
        self.selected = 0;
        self.last_run = Some((self.query.clone(), self.case_sensitive, root.to_path_buf()));
    }

    #[allow(dead_code)]
    pub fn open_search(&mut self, root: &Path, query: &str, case_sensitive: bool) {
        self.open = true;
        self.query = query.to_string();
        self.case_sensitive = case_sensitive;
        self.last_run = None;
        self.run(root);
    }

    fn refresh_if_needed(&mut self, root: &Path) {
        let key = (self.query.clone(), self.case_sensitive, root.to_path_buf());
        if self.last_run.as_ref() != Some(&key) {
            self.run(root);
        }
    }

    /// Draws the panel. Returns the hit the user clicked (or pressed Enter on).
    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) -> Option<Hit> {
        let mut chosen: Option<Hit> = None;
        ui.horizontal(|ui| {
            techne_gui::chrome::panel_head(
                ui,
                Some(techne_gui::icons::SEARCH),
                "busca no projeto",
                p,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if techne_gui::kit::quiet(ui, None, "arquivos", p).clicked() {
                    self.open = false;
                }
            });
        });
        let r = techne_gui::kit::search_field(ui, &mut self.query, "buscar em todos os arquivos", p);
        self.refresh_if_needed(root);
        ui.horizontal(|ui| {
            let mut cs = self.case_sensitive;
            if techne_gui::kit::chip(ui, None, "Aa", cs, p).clicked() {
                cs = !cs;
            }
            if cs != self.case_sensitive {
                self.case_sensitive = cs;
                self.run(root);
            }
            let count = if self.truncated {
                format!("{} (parcial)", self.hits.len())
            } else {
                format!("{}", self.hits.len())
            };
            ui.label(
                RichText::new(format!("{count} em {} arquivos", self.files_searched))
                    .monospace()
                    .size(9.0)
                    .color(p.faint),
            );
        });
        let enter_pressed = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            || (r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        let up = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowUp));
        let down = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown));
        if !self.hits.is_empty() {
            if down {
                self.selected = (self.selected + 1) % self.hits.len();
            }
            if up {
                self.selected = (self.selected + self.hits.len() - 1) % self.hits.len();
            }
            if enter_pressed {
                chosen = self.hits.get(self.selected).cloned();
            }
        }
        ui.add_space(2.0);
        techne_gui::kit::hairline(ui, p);
        egui::ScrollArea::vertical()
            .id_salt("dev-code-search-results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.query.trim().is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("digite para procurar no projeto inteiro")
                            .size(10.5)
                            .color(p.faint),
                    );
                } else if self.hits.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("nada encontrado").size(10.5).color(p.faint));
                }
                for (i, hit) in self.hits.iter().take(200).enumerate() {
                    let title = format!("{}:{}", hit.file, hit.line);
                    let row = techne_gui::kit::Row::new(&title)
                        .selected(i == self.selected)
                        .show(ui, p);
                    if row.clicked() {
                        self.selected = i;
                        chosen = Some(hit.clone());
                    }
                    ui.add_space(-2.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let text: String = hit.excerpt.chars().take(80).collect();
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).monospace().size(9.5).color(p.muted),
                            )
                            .truncate(),
                        );
                    });
                }
            });
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        std::fs::create_dir_all(d.path().join("target/debug")).unwrap();
        std::fs::create_dir_all(d.path().join(".oculto")).unwrap();
        std::fs::write(
            d.path().join("src/main.rs"),
            "// projeto techne\nfn main() {\n    println!(\"Techne\");\n}\n",
        )
        .unwrap();
        std::fs::write(d.path().join("README.md"), "# techne\n\noutro texto\n").unwrap();
        std::fs::write(d.path().join("target/debug/gerado.rs"), "techne ignorado\n").unwrap();
        std::fs::write(d.path().join(".oculto/segredo.txt"), "techne escondido\n").unwrap();
        std::fs::write(
            d.path().join("dados.bin"),
            [0u8, 159, 146, 150, b't', b'e', b'c', b'h', b'n', b'e'],
        )
        .unwrap();
        d
    }

    #[test]
    fn busca_no_projeto_inteiro_e_ignora_lixo() {
        let d = temp_project();
        let res = search_project(d.path(), "techne", false);
        let files: Vec<&str> = res.hits.iter().map(|h| h.file.as_str()).collect();
        assert!(files.contains(&"src/main.rs"), "{:?}", res.hits);
        assert!(files.contains(&"README.md"), "{:?}", res.hits);
        assert!(!files.iter().any(|f| f.starts_with("target/")), "{files:?}");
        assert!(!files.iter().any(|f| f.starts_with(".oculto")), "{files:?}");
        assert!(!files.contains(&"dados.bin"), "binário fica de fora");
        assert_eq!(res.files_searched, 2);
        assert!(!res.truncated);

        // uma linha com duas ocorrências ainda é um resultado (o primeiro).
        let main_hits: Vec<&Hit> = res
            .hits
            .iter()
            .filter(|h| h.file == "src/main.rs")
            .collect();
        assert_eq!(main_hits.len(), 2);
        assert_eq!(main_hits[0].line, 1);
        assert_eq!(main_hits[0].col, 11);
        assert_eq!(main_hits[0].excerpt, "// projeto techne");
        assert_eq!(main_hits[1].line, 3);
        assert_eq!(main_hits[1].col, 14);

        let first = &main_hits[0];
        assert_eq!(first.format(), "src/main.rs:1:// projeto techne");
        let readme = res.hits.iter().find(|h| h.file == "README.md").unwrap();
        assert_eq!(readme.format(), "README.md:1:# techne");
    }

    #[test]
    fn maiusculas_e_vazio() {
        let d = temp_project();
        let res = search_project(d.path(), "Techne", true);
        let files: Vec<&str> = res.hits.iter().map(|h| h.file.as_str()).collect();
        assert_eq!(files, vec!["src/main.rs"]);
        assert_eq!(res.hits[0].line, 3);
        assert_eq!(res.hits[0].col, 14);

        assert!(search_project(d.path(), "", false).hits.is_empty());
        assert!(search_project(d.path(), "   ", false).hits.is_empty());
        assert!(
            search_project(d.path(), "nao-existe-em-lugar-nenhum", false)
                .hits
                .is_empty()
        );
    }

    #[test]
    fn acentos_e_colunas_em_chars_para_navegar() {
        let d = tempfile::tempdir().unwrap();
        let text = "linha um\nação techne fim\noutra\n";
        std::fs::write(d.path().join("nota.txt"), text).unwrap();
        let res = search_project(d.path(), "techne", false);
        assert_eq!(res.hits.len(), 1);
        let hit = &res.hits[0];
        assert_eq!(hit.line, 2);
        assert_eq!(hit.col, 5, "coluna em chars, não em bytes");
        assert_eq!(hit.format(), "nota.txt:2:ação techne fim");
        let (s, e) = jump_range(text, hit);
        let picked: String = text.chars().skip(s).take(e - s).collect();
        assert_eq!(picked, "techne");
        assert_eq!(line_start_char(text, 1), 0);
        assert_eq!(line_start_char(text, 2), 9);
        assert_eq!(line_start_char(text, 3), 25);
        // case-insensitive com acento não desloca a coluna
        let res2 = search_in_text("nota.txt", "AÇÃO TÉCNE\nAção techne", "ação", false);
        assert_eq!(res2.len(), 2);
        assert_eq!(res2[1].col, 0);
    }

    #[test]
    fn painel_abre_busca_e_marca_resultados() {
        let d = temp_project();
        let mut panel = SearchPanel::new();
        panel.open_search(d.path(), "techne", false);
        assert!(panel.open);
        assert!(!panel.hits.is_empty());
        assert_eq!(panel.selected, 0);
        panel.open_search(d.path(), "zzz-nao-existe", false);
        assert!(panel.hits.is_empty());
        assert_eq!(panel.files_searched, 2);
    }
}
