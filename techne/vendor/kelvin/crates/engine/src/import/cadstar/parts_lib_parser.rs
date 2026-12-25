// Port of KiCad 10.0.8 common/io/cadstar/cadstar_parts_lib_grammar.h and common/io/cadstar/cadstar_parts_lib_parser.cpp.
// A PEG matcher replaces PEGTL. As in PEGTL, an action runs as soon as its rule matches, and it stays applied when an
// enclosing rule fails later; rules inside `not_at` run no action.

use std::collections::BTreeSet;
use std::mem::take;
use std::path::Path;

use super::parts_lib_model::*;

pub(super) type Match = Result<bool, ParseError>;
pub(super) type Exclusion = fn(&mut Parser) -> Match;

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    pub position: usize,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) current_string: String,
    pub(super) current_attr_name: String,
    pub(super) current_signal_name: String,
    pub(super) current_long: i64,
    pub(super) current_node: CadstarPartNode,
    pub(super) current_node_idx: i64,
    pub(super) current_pin_equivalence_group: Vec<i64>,
    pub(super) current_elements_parsed: BTreeSet<&'static str>,
    pub(super) read_only: bool,
    pub(super) current_swap_group: CadstarSwapGroup,
    pub(super) current_pin: CadstarPartPin,
    pub(super) current_pin_list: Vec<CadstarPartPin>,
    pub(super) current_symbol: CadstarPartSymbolEntry,
    pub(super) current_part: CadstarPartEntry,
    pub(super) parsed_model: CadstarPartsLibModel,
}

pub(super) struct Parser {
    pub(super) input: Vec<u8>,
    pub(super) pos: usize,
    pub(super) actions: bool,
    pub(super) s: State,
}

pub(super) fn helper_string_to_long(digits: &str) -> i64 {
    let max = i64::from(i32::MAX);
    digits.parse::<i64>().map_or(max, |value| value.min(max))
}

pub(super) const RESERVED_WORDS_STAR_LINES: [&str; 14] =
    ["VALUE", "PNM", "PLB", "EQU", "SYM", "INT", "EXT", "DFN", "NGS", "NPV", "STM", "MXP", "SPI", "PAC"];

impl Parser {
    pub(super) fn new(input: Vec<u8>, actions: bool) -> Parser {
        Parser { input, pos: 0, actions, s: State::default() }
    }

    pub(super) fn text(&self, start: usize) -> String {
        String::from_utf8_lossy(&self.input[start..self.pos]).into_owned()
    }

    pub(super) fn long_at(&self, start: usize) -> i64 {
        helper_string_to_long(&self.text(start))
    }

    pub(super) fn error(message: String, position: usize) -> ParseError {
        ParseError { message, position }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    pub(super) fn one(&mut self, chars: &[u8]) -> bool {
        self.class(|c| chars.contains(&c))
    }

    pub(super) fn class(&mut self, test: impl Fn(u8) -> bool) -> bool {
        match self.peek() {
            Some(c) if test(c) => {
                self.pos += 1;
                true
            }
            _ => false,
        }
    }

    pub(super) fn digits(&mut self) -> bool {
        if !self.class(|c| c.is_ascii_digit()) {
            return false;
        }
        while self.class(|c| c.is_ascii_digit()) {}
        true
    }

    pub(super) fn any(&mut self) -> bool {
        self.class(|_| true)
    }

    pub(super) fn istring(&mut self, text: &str) -> bool {
        let end = self.pos + text.len();
        if self.input.get(self.pos..end).is_some_and(|bytes| bytes.eq_ignore_ascii_case(text.as_bytes())) {
            self.pos = end;
            return true;
        }
        false
    }

    pub(super) fn bol(&self) -> bool {
        self.pos == 0 || self.input[self.pos - 1] == b'\n'
    }

    pub(super) fn eof(&self) -> bool {
        self.pos == self.input.len()
    }

    pub(super) fn eol(&mut self) -> bool {
        if self.peek() == Some(b'\n') {
            self.pos += 1;
            return true;
        }
        if self.input.get(self.pos..self.pos + 2) == Some(b"\r\n") {
            self.pos += 2;
            return true;
        }
        false
    }

    pub(super) fn eolf(&mut self) -> bool {
        self.eol() || self.eof()
    }

    pub(super) fn attempt(&mut self, rule: impl FnOnce(&mut Parser) -> Match) -> Match {
        let start = self.pos;
        let matched = rule(self)?;
        if !matched {
            self.pos = start;
        }
        Ok(matched)
    }

    pub(super) fn star(&mut self, mut rule: impl FnMut(&mut Parser) -> Match) -> Match {
        while self.attempt(&mut rule)? {}
        Ok(true)
    }

    pub(super) fn plus(&mut self, mut rule: impl FnMut(&mut Parser) -> Match) -> Match {
        if !self.attempt(&mut rule)? {
            return Ok(false);
        }
        self.star(rule)
    }

    pub(super) fn opt(&mut self, rule: impl FnOnce(&mut Parser) -> Match) -> Match {
        self.attempt(rule)?;
        Ok(true)
    }

    pub(super) fn not_at(&mut self, rule: impl FnOnce(&mut Parser) -> Match) -> Match {
        let (start, actions) = (self.pos, self.actions);
        self.actions = false;
        let matched = rule(self);
        self.actions = actions;
        self.pos = start;
        Ok(!matched?)
    }

    pub(super) fn rep_min_max(&mut self, min: usize, max: usize, rule: fn(&mut Parser) -> Match) -> Match {
        self.attempt(|p| {
            let mut count = 0;
            while count < max && p.attempt(rule)? {
                count += 1;
            }
            Ok(count >= min && p.not_at(rule)?)
        })
    }

    pub(super) fn rule(
        &mut self,
        body: impl FnOnce(&mut Parser) -> Match,
        action: impl FnOnce(&mut Parser, usize) -> Result<(), ParseError>,
    ) -> Match {
        let start = self.pos;
        if !self.attempt(body)? {
            return Ok(false);
        }
        if self.actions {
            action(self, start)?;
        }
        Ok(true)
    }

    pub(super) fn must(&mut self, rule: impl FnOnce(&mut Parser) -> Match, name: &str) -> Result<(), ParseError> {
        if self.attempt(rule)? {
            return Ok(());
        }
        Err(Parser::error(format!("parse error matching {name}"), self.pos))
    }

    pub(super) fn whitespace(&mut self) -> bool {
        self.one(b" \t")
    }

    pub(super) fn star_whitespace(&mut self) {
        while self.whitespace() {}
    }

    pub(super) fn plus_whitespace(&mut self) -> bool {
        if !self.whitespace() {
            return false;
        }
        self.star_whitespace();
        true
    }

    pub(super) fn empty_line(&mut self) -> Match {
        self.attempt(|p| {
            if !p.bol() {
                return Ok(false);
            }
            p.star_whitespace();
            Ok(p.eol())
        })
    }

    pub(super) fn line_continuation(&mut self) -> Match {
        self.attempt(|p| Ok(p.one(b"&") && p.eol()))
    }

    pub(super) fn whitespace_or_continuation(&mut self) -> Match {
        Ok(self.whitespace() || self.line_continuation()?)
    }

    pub(super) fn str_segment_excluding(&mut self, exclusion: Exclusion) -> Match {
        self.rule(
            |p| p.plus(|p| Ok(p.not_at(|p| Ok(p.eolf() || p.line_continuation()? || exclusion(p)?))? && p.any())),
            |p, start| {
                let segment = p.text(start);
                p.s.current_string.push_str(&segment);
                Ok(())
            },
        )
    }

    pub(super) fn string_excluding(&mut self, exclusion: Exclusion) -> Match {
        self.plus(|p| Ok(p.str_segment_excluding(exclusion)? && p.opt(Parser::line_continuation)?))
    }

    pub(super) fn spaced_ch(&mut self, chars: &[u8]) -> Match {
        self.attempt(|p| {
            p.star_whitespace();
            Ok(p.one(chars))
        })
    }

    pub(super) fn quoted_string(&mut self) -> Match {
        self.attempt(|p| Ok(p.one(b"\"") && p.string_excluding(|p| Ok(p.one(b"\"")))? && p.one(b"\"")))
    }

    pub(super) fn single_quoted_string(&mut self) -> Match {
        self.attempt(|p| Ok(p.one(b"'") && p.string_excluding(|p| Ok(p.one(b"'")))? && p.one(b"'")))
    }

    pub(super) fn string_in_brackets(&mut self) -> Match {
        self.attempt(|p| {
            Ok(p.spaced_ch(b"(")? && (p.quoted_string()? || p.string_excluding(|p| Ok(p.one(b")")))?) && p.one(b")"))
        })
    }

    pub(super) fn close_bracket_eolf(&mut self) -> Match {
        self.attempt(|p| Ok(p.one(b")") && p.eolf()))
    }

    pub(super) fn string_in_brackets_eolf(&mut self) -> Match {
        self.attempt(|p| {
            Ok(p.spaced_ch(b"(")?
                && (p.quoted_string()? || p.string_excluding(Parser::close_bracket_eolf)?)
                && p.close_bracket_eolf()?)
        })
    }

    pub(super) fn take_string(&mut self) -> String {
        take(&mut self.s.current_string)
    }

    pub(super) fn format(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.one(b"#")) {
                return Ok(false);
            }
            p.star_whitespace();
            if !p.istring("FORMAT") {
                return Ok(false);
            }
            p.star_whitespace();
            let number = p.rule(
                |p| Ok(p.digits()),
                |p, start| {
                    p.s.parsed_model.format_number = Some(p.long_at(start));
                    Ok(())
                },
            )?;
            p.eol();
            Ok(number)
        })
    }
}

pub fn check_content_header(source: &[u8]) -> bool {
    Parser::new(source.to_vec(), false).valid_header().unwrap_or(false)
}

pub fn check_file_header(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| check_content_header(&bytes))
}

pub fn read_content(source: &[u8]) -> (CadstarPartsLibModel, Option<String>) {
    let mut parser = Parser::new(source.to_vec(), true);
    let report = parser.grammar().err().map(|error| parser.error_report(&error));
    (parser.s.parsed_model, report)
}

pub fn read_file(path: &Path) -> (CadstarPartsLibModel, Option<String>) {
    read_content(&std::fs::read(path).unwrap_or_default())
}
