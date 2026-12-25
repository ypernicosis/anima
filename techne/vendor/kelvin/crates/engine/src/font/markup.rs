// Port of KiCad 10.0.8 common/markup_parser.cpp and include/markup_parser.h.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Root,
    Text,
    Url,
    Subscript,
    Superscript,
    Overbar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub content: Option<String>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn is_root(&self) -> bool {
        self.kind == NodeKind::Root
    }

    pub fn has_content(&self) -> bool {
        self.content.is_some()
    }

    pub fn text(&self) -> &str {
        self.content.as_deref().unwrap_or("")
    }
}

const MAX_NESTING: usize = 100;

struct Parser<'a> {
    input: &'a [char],
    ends: RefCell<HashMap<usize, Option<usize>>>,
    nesting: Cell<usize>,
}

fn is_identifier_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_identifier_other(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn content_node(kind: NodeKind, chars: &[char]) -> Node {
    Node { kind, content: Some(chars.iter().collect()), children: Vec::new() }
}

impl Parser<'_> {
    fn at(&self, position: usize) -> Option<char> {
        self.input.get(position).copied()
    }

    fn starts_with(&self, position: usize, literal: &str) -> bool {
        literal.chars().enumerate().all(|(offset, c)| self.at(position + offset) == Some(c))
    }

    fn url(&self, position: usize) -> Option<usize> {
        let prefix = if self.starts_with(position, "http://") {
            7
        } else if self.starts_with(position, "https://") {
            8
        } else {
            return None;
        };
        let mut end = position + prefix;
        while self.at(end).is_some_and(|c| c != ' ') {
            end += 1;
        }
        (end > position + prefix).then_some(end)
    }

    fn markup(&self, position: usize) -> Option<(usize, Option<Node>)> {
        let end = self.markup_end(position)?;
        let kind = match self.at(position)? {
            '_' => NodeKind::Subscript,
            '^' => NodeKind::Superscript,
            _ => NodeKind::Overbar,
        };
        let mut cursor = position + 2;
        let mut children = Vec::new();
        while cursor + 1 < end {
            if let Some(text_end) = self.any_string_within_braces(cursor) {
                children.push(content_node(NodeKind::Text, &self.input[cursor..text_end]));
                cursor = text_end;
            } else {
                let (markup_end, node) = self.markup(cursor)?;
                children.extend(node);
                cursor = markup_end;
            }
        }
        let node = (!children.is_empty()).then_some(Node { kind, content: None, children });
        Some((end, node))
    }

    fn markup_end(&self, position: usize) -> Option<usize> {
        if !matches!(self.at(position)?, '_' | '^' | '~') || self.at(position + 1) != Some('{') {
            return None;
        }
        if let Some(&known) = self.ends.borrow().get(&position) {
            return known;
        }
        if self.nesting.get() == MAX_NESTING {
            self.ends.borrow_mut().insert(position, None);
            return None;
        }
        self.nesting.set(self.nesting.get() + 1);
        let mut cursor = position + 2;
        let end = loop {
            if self.at(cursor) == Some('}') {
                break Some(cursor + 1);
            }
            match self.any_string_within_braces(cursor).or_else(|| self.markup_end(cursor)) {
                Some(next) => cursor = next,
                None => break None,
            }
        };
        self.nesting.set(self.nesting.get() - 1);
        self.ends.borrow_mut().insert(position, end);
        end
    }

    fn escape_sequence(&self, position: usize) -> Option<usize> {
        if self.at(position) != Some('{') || !self.at(position + 1).is_some_and(is_identifier_first) {
            return None;
        }
        let mut end = position + 2;
        while self.at(end).is_some_and(is_identifier_other) {
            end += 1;
        }
        (self.at(end) == Some('}')).then_some(end + 1)
    }

    fn any_string_within_braces(&self, start: usize) -> Option<usize> {
        let mut cursor = start;
        loop {
            if self.markup_end(cursor).is_some() {
                break;
            }
            if let Some(end) = self.escape_sequence(cursor) {
                cursor = end;
            } else if self.at(cursor).is_some_and(|c| c != '}') {
                cursor += 1;
            } else {
                break;
            }
        }
        (cursor > start).then_some(cursor)
    }

    fn any_string(&self, start: usize) -> Option<usize> {
        let mut cursor = start;
        while self.at(cursor).is_some() && self.markup_end(cursor).is_none() && self.url(cursor).is_none() {
            cursor += 1;
        }
        (cursor > start).then_some(cursor)
    }
}

pub fn parse(source: &str) -> Node {
    let chars: Vec<char> = source.chars().collect();
    let parser = Parser { input: &chars, ends: RefCell::default(), nesting: Cell::new(0) };
    let mut root = Node { kind: NodeKind::Root, content: None, children: Vec::new() };
    let mut cursor = 0;
    while cursor < chars.len() {
        if let Some(end) = parser.any_string(cursor) {
            root.children.push(content_node(NodeKind::Text, &chars[cursor..end]));
            cursor = end;
        } else if let Some(end) = parser.url(cursor) {
            root.children.push(content_node(NodeKind::Url, &chars[cursor..end]));
            cursor = end;
        } else if let Some((end, node)) = parser.markup(cursor) {
            root.children.extend(node);
            cursor = end;
        } else {
            break;
        }
    }
    root
}
