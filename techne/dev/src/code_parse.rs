//! Real syntax trees for the code mode, with tree-sitter for Rust and
//! GDScript.
//!
//! One parse pass gives the editor everything it needs to stop pretending:
//! highlight spans (keywords, strings using the grammar's quote rules,
//! comments, numbers, types, function names, properties), symbols for the
//! outline/breadcrumbs, fold ranges for every multi-line item/block, and the
//! `has_error` flag of the tree. The grammar lives in the crates
//! `tree-sitter-rust` and `tree-sitter-gdscript`; nothing here re-implements
//! the languages by hand.

use super::text::Lang;
use techne_gui::theme::Palette;
use eframe::egui::{self, Color32, FontId};
use std::collections::BTreeSet;
use tree_sitter::{Language, Node, Parser};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
    Keyword,
    String,
    Comment,
    Number,
    Type,
    Function,
    Property,
    Operator,
    Punctuation,
    Text,
}

/// Byte range of a highlighted token. Spans are in source order and never
/// overlap; the gaps between them are plain text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Symbol {
    pub name: String,
    /// `fn`, `struct`, `impl`, `func`, `var`, `class_name`…
    pub kind: &'static str,
    /// 0-based line.
    pub line: usize,
}

/// 0-based fold: the head stays visible on `start_line`, lines
/// `start_line + 1 ..= end_line` are the body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FoldRange {
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub symbols: Vec<Symbol>,
    pub folds: Vec<FoldRange>,
    pub spans: Vec<HighlightSpan>,
    /// The tree-sitter tree has at least one ERROR/missing node.
    pub has_error: bool,
}

impl Parsed {
    pub fn has_spans(&self) -> bool {
        !self.spans.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Rust,
    Gd,
}

fn rust_keyword(word: &str) -> bool {
    const RUST: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ];
    RUST.contains(&word)
}

fn gd_keyword(word: &str) -> bool {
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
        "class",
        "enum",
        "onready",
        "export",
        "setget",
        "tool",
        "breakpoint",
    ];
    GD.contains(&word)
}

fn is_keyword(syntax: Syntax, word: &str) -> bool {
    match syntax {
        Syntax::Rust => rust_keyword(word),
        Syntax::Gd => gd_keyword(word),
    }
}

fn is_string_kind(kind: &str) -> bool {
    kind.contains("string") || kind == "char_literal"
}

fn is_number_kind(kind: &str, parent_kind: Option<&str>) -> bool {
    if parent_kind == Some("type") {
        return false;
    }
    matches!(
        kind,
        "integer_literal" | "float_literal" | "integer" | "float" | "number_literal"
    )
}

fn is_comment_kind(kind: &str) -> bool {
    kind == "comment" || kind.ends_with("_comment")
}

fn symbol_token_kind(word: &str) -> TokenKind {
    if word.is_empty() {
        return TokenKind::Text;
    }
    let first = word.chars().next().unwrap_or(' ');
    if first.is_alphanumeric() || first == '_' || first == '"' || first == '\'' {
        return TokenKind::Text;
    }
    if word.chars().all(|c| "+-*/%=<>!&|^~".contains(c)) {
        TokenKind::Operator
    } else {
        TokenKind::Punctuation
    }
}

fn classify_leaf(
    syntax: Syntax,
    kind: &str,
    word: &str,
    parent_kind: Option<&str>,
    field: Option<&str>,
    named: bool,
) -> TokenKind {
    if is_keyword(syntax, word) {
        return TokenKind::Keyword;
    }
    match syntax {
        Syntax::Rust => match kind {
            "type_identifier" | "primitive_type" => TokenKind::Type,
            "field_identifier" => TokenKind::Property,
            "identifier" => {
                if parent_kind == Some("call_expression") && field == Some("function") {
                    TokenKind::Function
                } else if matches!(
                    parent_kind,
                    Some("function_item")
                        | Some("function_signature_item")
                        | Some("macro_definition")
                ) && field == Some("name")
                {
                    TokenKind::Function
                } else if matches!(
                    parent_kind,
                    Some("struct_item")
                        | Some("enum_item")
                        | Some("trait_item")
                        | Some("union_item")
                        | Some("mod_item")
                        | Some("const_item")
                        | Some("static_item")
                        | Some("type_item")
                ) && field == Some("name")
                {
                    TokenKind::Type
                } else if word.chars().next().is_some_and(|c| c.is_uppercase()) {
                    // tuple structs, enum variants, associated constants
                    TokenKind::Type
                } else {
                    TokenKind::Text
                }
            }
            _ => {
                if named && kind.ends_with("_identifier") {
                    TokenKind::Text
                } else {
                    symbol_token_kind(word)
                }
            }
        },
        Syntax::Gd => match kind {
            "identifier" => {
                if parent_kind == Some("call") && field != Some("arguments") {
                    TokenKind::Function
                } else if parent_kind == Some("attribute_call") && field != Some("arguments") {
                    TokenKind::Function
                } else if matches!(
                    parent_kind,
                    Some("function_definition") | Some("constructor_definition")
                ) && field == Some("name")
                {
                    TokenKind::Function
                } else if parent_kind == Some("type") {
                    TokenKind::Type
                } else if word.chars().next().is_some_and(|c| c.is_uppercase()) {
                    TokenKind::Type
                } else {
                    TokenKind::Text
                }
            }
            "attribute" => TokenKind::Property,
            _ => {
                if parent_kind == Some("type") {
                    TokenKind::Type
                } else if named && kind.ends_with("_identifier") {
                    TokenKind::Text
                } else {
                    symbol_token_kind(word)
                }
            }
        },
    }
}

fn span_of(node: &Node, kind: TokenKind, out: &mut Vec<HighlightSpan>) {
    let range = node.byte_range();
    if range.start < range.end {
        out.push(HighlightSpan {
            start: range.start,
            end: range.end,
            kind,
        });
    }
}

fn walk_spans(
    syntax: Syntax,
    node: Node,
    text: &str,
    parent_kind: Option<&str>,
    parent_field: Option<&str>,
    out: &mut Vec<HighlightSpan>,
) {
    let kind = node.kind();
    if is_comment_kind(kind) || (syntax == Syntax::Gd && kind.starts_with("region")) {
        span_of(&node, TokenKind::Comment, out);
        return;
    }
    if is_string_kind(kind) {
        span_of(&node, TokenKind::String, out);
        return;
    }
    if is_number_kind(kind, parent_kind) {
        span_of(&node, TokenKind::Number, out);
        return;
    }
    if node.child_count() == 0 {
        let range = node.byte_range();
        if let Some(word) = text.get(range.clone()) {
            let tok = classify_leaf(
                syntax,
                kind,
                word,
                parent_kind,
                parent_field,
                node.is_named(),
            );
            if !word.is_empty() {
                out.push(HighlightSpan {
                    start: range.start,
                    end: range.end,
                    kind: tok,
                });
            }
        }
        return;
    }
    let mut cursor = node.walk();
    let mut i = 0u32;
    for child in node.children(&mut cursor) {
        let field = node.field_name_for_child(i);
        walk_spans(syntax, child, text, Some(kind), field, out);
        i += 1;
    }
}

fn clean_name(raw: &str) -> String {
    let one_line: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let out: String = one_line.chars().take(60).collect();
    if one_line.chars().count() > 60 {
        format!("{out}…")
    } else {
        out
    }
}

fn field_name(node: &Node, field: &str, text: &str) -> Option<String> {
    let child = node.child_by_field_name(field)?;
    let raw = text.get(child.byte_range())?;
    let name = clean_name(raw);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn push_symbol(symbols: &mut Vec<Symbol>, name: Option<String>, kind: &'static str, node: &Node) {
    if let Some(name) = name {
        symbols.push(Symbol {
            name,
            kind,
            line: node.start_position().row,
        });
    }
}

fn rust_symbol(syntax: Syntax, node: Node, text: &str, symbols: &mut Vec<Symbol>) {
    let kind = node.kind();
    let parent = node.parent().map(|p| p.kind().to_string());
    let is_container = parent.as_deref() == Some("source")
        || parent.as_deref() == Some("declaration_list")
        || parent.as_deref() == Some("field_declaration_list")
        || parent.as_deref() == Some("enum_variant_list");
    match kind {
        "function_item" | "function_signature_item" => {
            push_symbol(symbols, field_name(&node, "name", text), "fn", &node)
        }
        "struct_item" => push_symbol(symbols, field_name(&node, "name", text), "struct", &node),
        "enum_item" => push_symbol(symbols, field_name(&node, "name", text), "enum", &node),
        "trait_item" => push_symbol(symbols, field_name(&node, "name", text), "trait", &node),
        "impl_item" => push_symbol(symbols, field_name(&node, "type", text), "impl", &node),
        "mod_item" => push_symbol(symbols, field_name(&node, "name", text), "mod", &node),
        "const_item" => push_symbol(symbols, field_name(&node, "name", text), "const", &node),
        "static_item" => push_symbol(symbols, field_name(&node, "name", text), "static", &node),
        "type_item" => push_symbol(symbols, field_name(&node, "name", text), "type", &node),
        "union_item" => push_symbol(symbols, field_name(&node, "name", text), "union", &node),
        "macro_definition" => push_symbol(symbols, field_name(&node, "name", text), "macro", &node),
        "enum_variant" if is_container => {
            push_symbol(symbols, field_name(&node, "name", text), "variant", &node)
        }
        _ => {
            let _ = syntax;
        }
    }
}

fn gd_symbol(node: Node, text: &str, symbols: &mut Vec<Symbol>) {
    let kind = node.kind();
    let parent = node.parent().map(|p| p.kind().to_string());
    let top_or_class = matches!(parent.as_deref(), Some("source") | Some("class_body"));
    match kind {
        "function_definition" => {
            push_symbol(symbols, field_name(&node, "name", text), "func", &node)
        }
        "constructor_definition" => {
            let name = field_name(&node, "name", text).unwrap_or_else(|| "_init".into());
            push_symbol(symbols, Some(name), "func", &node);
        }
        "class_definition" => push_symbol(symbols, field_name(&node, "name", text), "class", &node),
        "class_name_statement" => push_symbol(
            symbols,
            field_name(&node, "name", text),
            "class_name",
            &node,
        ),
        "variable_statement" | "onready_variable_statement" | "export_variable_statement"
            if top_or_class =>
        {
            push_symbol(symbols, field_name(&node, "name", text), "var", &node)
        }
        "const_statement" if top_or_class => {
            push_symbol(symbols, field_name(&node, "name", text), "const", &node)
        }
        "signal_statement" => {
            push_symbol(symbols, field_name(&node, "name", text), "signal", &node)
        }
        "enum_definition" => push_symbol(symbols, field_name(&node, "name", text), "enum", &node),
        "lambda" => push_symbol(symbols, field_name(&node, "name", text), "lambda", &node),
        _ => {}
    }
}

fn is_rust_fold(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "impl_item"
            | "trait_item"
            | "struct_item"
            | "enum_item"
            | "union_item"
            | "mod_item"
            | "macro_definition"
            | "match_expression"
            | "if_expression"
            | "while_expression"
            | "loop_expression"
            | "for_expression"
            | "use_declaration"
    )
}

fn is_gd_fold(kind: &str) -> bool {
    matches!(
        kind,
        "function_definition"
            | "constructor_definition"
            | "class_definition"
            | "if_statement"
            | "for_statement"
            | "while_statement"
            | "match_statement"
            | "enum_definition"
    )
}

fn consider_fold(node: &Node, parent_kind: Option<&str>, folds: &mut Vec<FoldRange>) {
    let kind = node.kind();
    let foldable = match kind {
        // `block` covers plain blocks, closures and function bodies whose
        // parent item is not already a fold; when the parent is a fold the
        // outer node already spans the same lines.
        "block"
        | "declaration_list"
        | "field_declaration_list"
        | "enum_variant_list"
        | "match_block" => match parent_kind {
            Some(p) => !(is_rust_fold(p) || p == "block" || p == "closure_expression"),
            None => true,
        },
        _ => is_rust_fold(kind) || is_gd_fold(kind),
    };
    if !foldable {
        return;
    }
    let start_line = node.start_position().row;
    let end_line = node.end_position().row;
    if end_line > start_line {
        folds.push(FoldRange {
            start_line,
            end_line,
        });
    }
}

fn walk_structure(
    syntax: Syntax,
    node: Node,
    text: &str,
    parent_kind: Option<&str>,
    symbols: &mut Vec<Symbol>,
    folds: &mut Vec<FoldRange>,
) {
    match syntax {
        Syntax::Rust => rust_symbol(syntax, node, text, symbols),
        Syntax::Gd => gd_symbol(node, text, symbols),
    }
    consider_fold(&node, parent_kind, folds);
    let kind = node.kind();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.is_named() {
            walk_structure(syntax, child, text, Some(kind), symbols, folds);
        }
    }
}

fn parse_with(language: Language, syntax: Syntax, text: &str) -> Parsed {
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return Parsed::default();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Parsed::default();
    };
    let root = tree.root_node();
    let mut parsed = Parsed {
        has_error: root.has_error(),
        ..Default::default()
    };
    walk_spans(syntax, root, text, None, None, &mut parsed.spans);
    walk_structure(
        syntax,
        root,
        text,
        None,
        &mut parsed.symbols,
        &mut parsed.folds,
    );
    parsed.symbols.sort_by_key(|s| s.line);
    parsed.folds.sort_by_key(|f| (f.start_line, f.end_line));
    parsed.folds.dedup();
    parsed
}

/// Parses Rust or GDScript with tree-sitter. Other languages return an empty
/// `Parsed`; their highlight stays with `text::highlight`.
pub fn parse(lang: Lang, text: &str) -> Parsed {
    match lang {
        Lang::Rust => parse_with(tree_sitter_rust::LANGUAGE.into(), Syntax::Rust, text),
        Lang::Gd => parse_with(tree_sitter_gdscript::LANGUAGE.into(), Syntax::Gd, text),
        _ => Parsed::default(),
    }
}

struct Tones {
    keyword: Color32,
    string: Color32,
    comment: Color32,
    number: Color32,
    ty: Color32,
    func: Color32,
    prop: Color32,
    operator: Color32,
    text: Color32,
}

fn tones(p: Palette) -> Tones {
    if p.dark {
        Tones {
            keyword: p.accent_strong,
            string: Color32::from_rgb(0x9d, 0xc4, 0xae),
            comment: p.faint,
            number: Color32::from_rgb(0xd6, 0xb2, 0x55),
            ty: Color32::from_rgb(0xa9, 0xb8, 0xd0),
            func: p.accent,
            prop: Color32::from_rgb(0xc7, 0xb8, 0x9a),
            operator: p.muted,
            text: p.text,
        }
    } else {
        Tones {
            keyword: p.accent_strong,
            string: Color32::from_rgb(0x3f, 0x6b, 0x55),
            comment: p.faint,
            number: Color32::from_rgb(0x8a, 0x6a, 0x12),
            ty: Color32::from_rgb(0x52, 0x64, 0x80),
            func: p.accent_strong,
            prop: Color32::from_rgb(0x6b, 0x54, 0x2e),
            operator: p.muted,
            text: p.text,
        }
    }
}

fn color_of(kind: TokenKind, t: &Tones) -> Color32 {
    match kind {
        TokenKind::Keyword => t.keyword,
        TokenKind::String => t.string,
        TokenKind::Comment => t.comment,
        TokenKind::Number => t.number,
        TokenKind::Type => t.ty,
        TokenKind::Function => t.func,
        TokenKind::Property => t.prop,
        TokenKind::Operator | TokenKind::Punctuation => t.operator,
        TokenKind::Text => t.text,
    }
}

/// A `LayoutJob` painted from the tree-sitter spans. Gaps between spans are
/// plain text; every byte of `text` is covered exactly once.
pub fn highlight(parsed: &Parsed, text: &str, _lang: Lang, p: Palette) -> egui::text::LayoutJob {
    let t = tones(p);
    let font = FontId::monospace(12.0);
    let mut job = egui::text::LayoutJob::default();
    let mut push = |s: &str, color: Color32| {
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
    if parsed.spans.is_empty() {
        push(text, t.text);
        return job;
    }
    let mut pos = 0usize;
    for span in &parsed.spans {
        if span.start < pos {
            continue;
        }
        let (Some(gap), Some(tok)) = (text.get(pos..span.start), text.get(span.start..span.end))
        else {
            continue;
        };
        push(gap, t.text);
        push(tok, color_of(span.kind, &t));
        pos = span.end;
    }
    if let Some(rest) = text.get(pos..) {
        push(rest, t.text);
    }
    job
}

/// Builds the visible text when some folds are collapsed: every collapsed
/// fold's head line stays, the body lines are replaced by one `⋯` marker
/// line. Returns the display text and, for each display line, the 0-based
/// source line it came from (the marker maps to its fold's head line).
pub fn fold_text(
    text: &str,
    folds: &[FoldRange],
    collapsed: &BTreeSet<usize>,
) -> (String, Vec<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut map: Vec<usize> = Vec::new();
    let mut skip_until = 0usize;
    for (i, line) in lines.iter().enumerate() {
        if i < skip_until {
            continue;
        }
        let mut fold_end: Option<usize> = None;
        if collapsed.contains(&i) {
            for f in folds {
                if f.start_line == i && f.end_line > i && f.end_line < lines.len() {
                    fold_end = Some(match fold_end {
                        Some(prev) => prev.max(f.end_line),
                        None => f.end_line,
                    });
                }
            }
        }
        out.push((*line).to_string());
        map.push(i);
        if let Some(end) = fold_end {
            out.push("    ⋯".to_string());
            map.push(i);
            skip_until = end + 1;
        }
    }
    (out.join("\n"), map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use techne_gui::theme::Palette;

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

    fn has_symbol(parsed: &Parsed, kind: &str, name: &str, line: usize) -> bool {
        parsed
            .symbols
            .iter()
            .any(|s| s.kind == kind && s.name == name && s.line == line)
    }

    fn tokens<'a>(parsed: &'a Parsed, text: &'a str, kind: TokenKind) -> Vec<&'a str> {
        parsed
            .spans
            .iter()
            .filter(|s| s.kind == kind)
            .filter_map(|s| text.get(s.start..s.end))
            .collect()
    }

    #[test]
    fn rust_gera_simbolos_dobras_e_cores() {
        let src = "use std::fmt;\n\n// nota\npub struct Ponto {\n    pub x: i32,\n}\n\nimpl Ponto {\n    pub fn novo(x: i32) -> Self {\n        let s = \"oi\";\n        let n = 42;\n        Self { x }\n    }\n}\n\nfn main() {\n    let p = Ponto::novo(1);\n    println!(\"{}\", p.x);\n}\n";
        let parsed = parse(Lang::Rust, src);
        assert!(!parsed.has_error, "o exemplo precisa ser rust válido");
        assert!(
            has_symbol(&parsed, "struct", "Ponto", 3),
            "{:?}",
            parsed.symbols
        );
        assert!(
            has_symbol(&parsed, "impl", "Ponto", 7),
            "{:?}",
            parsed.symbols
        );
        assert!(has_symbol(&parsed, "fn", "novo", 8), "{:?}", parsed.symbols);
        assert!(
            has_symbol(&parsed, "fn", "main", 15),
            "{:?}",
            parsed.symbols
        );

        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 3,
                end_line: 5
            }),
            "dobra do struct: {:?}",
            parsed.folds
        );
        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 7,
                end_line: 13
            }),
            "dobra do impl: {:?}",
            parsed.folds
        );
        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 8,
                end_line: 12
            }),
            "dobra da fn: {:?}",
            parsed.folds
        );
        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 15,
                end_line: 18
            }),
            "dobra da main: {:?}",
            parsed.folds
        );

        assert_eq!(tokens(&parsed, src, TokenKind::Comment), vec!["// nota"]);
        assert!(
            tokens(&parsed, src, TokenKind::String).contains(&"\"oi\""),
            "{:?}",
            tokens(&parsed, src, TokenKind::String)
        );
        assert!(
            tokens(&parsed, src, TokenKind::String).contains(&"\"{}\""),
            "string com escape: {:?}",
            tokens(&parsed, src, TokenKind::String)
        );
        assert!(tokens(&parsed, src, TokenKind::Number).contains(&"42"));
        assert!(tokens(&parsed, src, TokenKind::Keyword).contains(&"fn"));
        assert!(tokens(&parsed, src, TokenKind::Keyword).contains(&"let"));
        assert!(tokens(&parsed, src, TokenKind::Type).contains(&"Ponto"));
        assert!(tokens(&parsed, src, TokenKind::Type).contains(&"i32"));
        assert!(tokens(&parsed, src, TokenKind::Function).contains(&"novo"));
        assert!(tokens(&parsed, src, TokenKind::Function).contains(&"main"));
        assert!(tokens(&parsed, src, TokenKind::Property).contains(&"x"));

        // Os spans cobrem o texto em ordem e sem sobreposição.
        let mut last = 0;
        for s in &parsed.spans {
            assert!(
                s.start >= last && s.end > s.start && s.end <= src.len(),
                "{s:?}"
            );
            last = s.end;
        }
    }

    #[test]
    fn rust_inexistente_marca_erro_e_ainda_desenha() {
        let src = "fn main() {\n    let x = ;\n}\n";
        let parsed = parse(Lang::Rust, src);
        assert!(parsed.has_error);
        assert!(has_symbol(&parsed, "fn", "main", 0), "{:?}", parsed.symbols);
        assert!(tokens(&parsed, src, TokenKind::Keyword).contains(&"fn"));
        let job = highlight(&parsed, src, Lang::Rust, palette());
        let painted: String = job
            .sections
            .iter()
            .map(|s| &src[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(painted, src, "o job cobre o texto inteiro");
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        assert!(colors.contains(&palette().accent_strong));
    }

    #[test]
    fn gdscript_gera_simbolos_dobras_e_cores() {
        let src = "extends Node2D\nclass_name Player\n\n# comentario\nconst MAX = 3\nsignal hit(dano: int)\nvar speed := 10.0\n\nfunc _ready() -> void:\n\tprint(\"oi\", speed)\n\tif speed > 0:\n\t\tvar x = 1\n\t\tpass\n";
        let parsed = parse(Lang::Gd, src);
        assert!(!parsed.has_error, "{:?}", parsed.symbols);
        assert!(
            has_symbol(&parsed, "class_name", "Player", 1),
            "{:?}",
            parsed.symbols
        );
        assert!(
            has_symbol(&parsed, "const", "MAX", 4),
            "{:?}",
            parsed.symbols
        );
        assert!(
            has_symbol(&parsed, "signal", "hit", 5),
            "{:?}",
            parsed.symbols
        );
        assert!(
            has_symbol(&parsed, "var", "speed", 6),
            "{:?}",
            parsed.symbols
        );
        assert!(
            has_symbol(&parsed, "func", "_ready", 8),
            "{:?}",
            parsed.symbols
        );
        assert!(
            !parsed.symbols.iter().any(|s| s.name == "x"),
            "variável local fica fora do outline: {:?}",
            parsed.symbols
        );
        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 8,
                end_line: 12
            }),
            "dobra da func: {:?}",
            parsed.folds
        );
        assert!(
            parsed.folds.contains(&FoldRange {
                start_line: 10,
                end_line: 12
            }),
            "dobra do if: {:?}",
            parsed.folds
        );

        assert_eq!(
            tokens(&parsed, src, TokenKind::Comment),
            vec!["# comentario"]
        );
        assert!(
            tokens(&parsed, src, TokenKind::String).contains(&"\"oi\""),
            "{:?}",
            tokens(&parsed, src, TokenKind::String)
        );
        assert!(tokens(&parsed, src, TokenKind::Number).contains(&"3"));
        assert!(tokens(&parsed, src, TokenKind::Number).contains(&"10.0"));
        assert!(tokens(&parsed, src, TokenKind::Keyword).contains(&"func"));
        assert!(tokens(&parsed, src, TokenKind::Keyword).contains(&"class_name"));
        assert!(
            tokens(&parsed, src, TokenKind::Type).contains(&"Node2D"),
            "{:?}",
            tokens(&parsed, src, TokenKind::Type)
        );
        assert!(tokens(&parsed, src, TokenKind::Type).contains(&"int"));
        assert!(
            tokens(&parsed, src, TokenKind::Function).contains(&"print"),
            "{:?}",
            tokens(&parsed, src, TokenKind::Function)
        );
    }

    #[test]
    fn outras_linguagens_nao_tem_arvore() {
        let parsed = parse(Lang::Plain, "qualquer coisa");
        assert!(parsed.spans.is_empty());
        assert!(parsed.symbols.is_empty());
        assert!(parsed.folds.is_empty());
        assert!(!parsed.has_error);
    }

    #[test]
    fn o_job_de_highlight_usa_as_cores_da_paleta_e_cobre_tudo() {
        let src = "fn main() {\n    // nota\n    let nome = \"techne\";\n}\n";
        let parsed = parse(Lang::Rust, src);
        let job = highlight(&parsed, src, Lang::Rust, palette());
        let painted: String = job
            .sections
            .iter()
            .map(|s| &src[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(painted, src);
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        for c in [palette().faint, palette().accent_strong] {
            assert!(colors.contains(&c), "faltou cor {c:?}: {colors:?}");
        }
        let distinct = colors.iter().fold(Vec::new(), |mut acc: Vec<Color32>, c| {
            if !acc.contains(c) {
                acc.push(*c);
            }
            acc
        });
        assert!(distinct.len() >= 3, "{distinct:?}");
    }

    #[test]
    fn dobrar_esconde_o_corpo_e_mapeia_as_linhas() {
        let src = "fn a() {\n    um();\n    dois();\n}\nfn b() {}\n";
        let folds = vec![FoldRange {
            start_line: 0,
            end_line: 3,
        }];
        let mut collapsed = BTreeSet::new();
        collapsed.insert(0usize);
        let (view, map) = fold_text(src, &folds, &collapsed);
        assert_eq!(view, "fn a() {\n    ⋯\nfn b() {}\n");
        assert_eq!(map, vec![0, 0, 4, 5]);

        // sem dobra, o texto é idêntico e o mapa é a identidade
        let (same, identity) = fold_text(src, &folds, &BTreeSet::new());
        assert_eq!(same, src);
        assert_eq!(identity, vec![0, 1, 2, 3, 4, 5]);

        // dobra interna com a externa aberta
        let nested = vec![
            FoldRange {
                start_line: 0,
                end_line: 3,
            },
            FoldRange {
                start_line: 1,
                end_line: 2,
            },
        ];
        let mut only_inner = BTreeSet::new();
        only_inner.insert(1usize);
        let (view2, map2) = fold_text(src, &nested, &only_inner);
        assert_eq!(view2, "fn a() {\n    um();\n    ⋯\n}\nfn b() {}\n");
        assert_eq!(map2, vec![0, 1, 1, 3, 4, 5]);
    }
}
