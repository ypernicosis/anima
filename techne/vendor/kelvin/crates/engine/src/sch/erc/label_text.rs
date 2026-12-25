// Port of KiCad 10.0.8 eeschema/sch_label.cpp (SCH_LABEL_BASE::GetShownText, SCH_LABEL_BASE::ResolveTextVar for the
// operating point and the field names, SCH_GLOBALLABEL::ResolveTextVar) and eeschema/schematic.cpp
// (SCHEMATIC::RecomputeIntersheetRefs, SCHEMATIC::GetOperatingPoint without simulation results).

use std::collections::{BTreeSet, HashMap};

use crate::font::strings::{resolve_text_vars, restore_escaped_markers, unescape_string};
use crate::project::project_file::ProjectFile;
use crate::sch::connectivity::graph::ConnectionGraph;
use crate::sch::label::{Label, LabelKind};
use crate::sch::screen::SchItem;

use super::describe::label_field_name;

const RESOLVE_TEXT_RECURSION_DEPTH: i32 = 6;

struct IntersheetRefs {
    list_own_page: bool,
    format_short: bool,
    prefix: String,
    suffix: String,
}

pub struct LabelText<'g, 'a> {
    pub graph: &'g ConnectionGraph<'a>,
    hierarchy: Vec<usize>,
    current: usize,
    settings: IntersheetRefs,
    page_refs: HashMap<String, BTreeSet<usize>>,
}

impl<'g, 'a> LabelText<'g, 'a> {
    pub fn new(graph: &'g ConnectionGraph<'a>, hierarchy: &[usize], project: Option<&ProjectFile>, current: usize) -> LabelText<'g, 'a> {
        let drawing = project.map(|p| p.schematic_drawing()).unwrap_or_default();
        let settings = IntersheetRefs {
            list_own_page: drawing.intersheets_ref_own_page.unwrap_or(false),
            format_short: drawing.intersheets_ref_short.unwrap_or(false),
            prefix: drawing.intersheets_ref_prefix.unwrap_or_default(),
            suffix: drawing.intersheets_ref_suffix.unwrap_or_default(),
        };
        let mut out = LabelText { graph, hierarchy: hierarchy.to_vec(), current, settings, page_refs: HashMap::new() };
        let design = graph.design;
        for (page, &sheet) in hierarchy.iter().enumerate() {
            let screen = design.sheets[sheet].screen;
            for (index, item) in design.screen(screen).items.iter().enumerate() {
                if let SchItem::Label(label) = item
                    && label.kind == LabelKind::Global
                {
                    let text = out.shown_text(screen, index, &label.text.text, sheet, 0);
                    out.page_refs.entry(text).or_default().insert(page + 1);
                }
            }
        }
        out
    }

    fn label(&self, screen: usize, index: usize) -> &'a Label {
        match &self.graph.design.screen(screen).items[index] {
            SchItem::Label(label) => label,
            _ => unreachable!("a label text belongs to a label"),
        }
    }

    pub fn shown_text(&self, screen: usize, index: usize, text: &str, sheet: usize, depth: i32) -> String {
        let text = unescape_string(text);
        if !(text.contains("${") || text.contains("@{")) {
            return text;
        }
        let resolver = |token: &mut String| self.resolve_var(screen, index, sheet, token, depth + 1);
        let mut passes = 0;
        restore_escaped_markers(&resolve_text_vars(&text, Some(&resolver), &mut passes))
    }

    fn resolve_var(&self, screen: usize, index: usize, sheet: usize, token: &mut String, depth: i32) -> bool {
        let label = self.label(screen, index);
        if label.kind == LabelKind::Global && token == "INTERSHEET_REFS" {
            *token = self.intersheet_refs(screen, index, label, sheet, depth);
            return true;
        }
        if is_operating_point(token) {
            *token = self.operating_point(screen, index);
            return true;
        }
        if let Some(field) = label.fields.iter().find(|f| label_field_name(f) == *token) {
            *token = self.shown_text(screen, index, &field.text.text, sheet, depth + 1);
            return true;
        }
        self.graph.design.resolve_path_var(sheet, token, depth + 1)
    }

    fn intersheet_refs(&self, screen: usize, index: usize, label: &Label, sheet: usize, depth: i32) -> String {
        let has_vars = label.text.text.contains("${") || label.text.text.contains("@{");
        let pages = if !has_vars || depth < RESOLVE_TEXT_RECURSION_DEPTH {
            self.page_refs.get(&self.shown_text(screen, index, &label.text.text, sheet, depth))
        } else {
            None
        };
        let reference = match pages {
            None => "?".to_string(),
            Some(pages) => {
                let current_page = 1;
                let pages: Vec<usize> = pages.iter().copied().filter(|&p| self.settings.list_own_page || p != current_page).collect();
                let design = self.graph.design;
                let page_name = |page: usize| design.sheets[self.hierarchy[page - 1]].page_number.clone();
                if self.settings.format_short && pages.len() > 2 {
                    format!("{}..{}", page_name(pages[0]), page_name(pages[pages.len() - 1]))
                } else {
                    pages.iter().map(|&p| page_name(p)).collect::<Vec<_>>().join(",")
                }
            }
        };
        format!("{}{reference}{}", self.settings.prefix, self.settings.suffix)
    }

    fn operating_point(&self, screen: usize, index: usize) -> String {
        let graph = self.graph;
        let connection = graph.table.first[screen][index].and_then(|id| graph.connection(id, self.current));
        match connection {
            None => "?".to_string(),
            Some(conn) => {
                let name = graph.conns.name(conn, false).to_lowercase();
                if name == "gnd" || name == "0" { String::new() } else { "--".to_string() }
            }
        }
    }
}

pub fn is_operating_point(token: &str) -> bool {
    let Some(rest) = token.strip_prefix("OP") else { return false };
    let mut chars = rest.chars();
    if chars.next().is_none() {
        return true;
    }
    let rest = chars.as_str();
    let rest = rest.strip_prefix(|c: char| c.is_ascii_digit()).unwrap_or(rest);
    rest.chars().all(|c| c.is_ascii_alphabetic())
}
