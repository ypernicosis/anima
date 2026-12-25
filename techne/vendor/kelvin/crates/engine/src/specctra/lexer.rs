// Port of KiCad 10.0.8 common/dsnlexer.cpp (DSNLEXER::NextTok in specctraMode).

use super::error::ParseError;
use super::tokens::T;

pub struct Lexer<'a> {
    src: &'a str,
    start: usize,
    next: usize,
    limit: usize,
    line_number: usize,
    cur_tok: T,
    prev_tok: T,
    cur_text: String,
    cur_offset: usize,
    string_delimiter: u8,
    space_in_quoted_tokens: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Lexer<'a> {
        Lexer {
            src,
            start: 0,
            next: 0,
            limit: 0,
            line_number: 0,
            cur_tok: T::NONE,
            prev_tok: T::NONE,
            cur_text: String::new(),
            cur_offset: 0,
            string_delimiter: b'"',
            space_in_quoted_tokens: true,
        }
    }

    pub fn cur_tok(&self) -> T {
        self.cur_tok
    }

    pub fn prev_tok(&self) -> T {
        self.prev_tok
    }

    pub fn cur_text(&self) -> &str {
        &self.cur_text
    }

    pub fn set_string_delimiter(&mut self, delimiter: u8) -> u8 {
        std::mem::replace(&mut self.string_delimiter, delimiter)
    }

    pub fn set_space_in_quoted_tokens(&mut self, on: bool) {
        self.space_in_quoted_tokens = on;
    }

    pub fn error(&self, message: String) -> ParseError {
        ParseError { message, line: self.line_number, offset: self.cur_offset }
    }

    pub fn expecting_tok(&self, tok: T) -> ParseError {
        self.error(format!("Expecting '{}'", syntax(tok)))
    }

    pub fn expecting(&self, text: &str) -> ParseError {
        self.error(format!("Expecting {}. Got '{}'", text, syntax(self.cur_tok)))
    }

    pub fn unexpected_tok(&self, tok: T) -> ParseError {
        self.error(format!("Unexpected '{}'", syntax(tok)))
    }

    pub fn unexpected(&self, text: &str) -> ParseError {
        self.error(format!("Unexpected {text}"))
    }

    pub fn need_right(&mut self) -> Result<(), ParseError> {
        if self.next_tok()? != T::RIGHT {
            return Err(self.expecting_tok(T::RIGHT));
        }
        Ok(())
    }

    pub fn need_symbol(&mut self) -> Result<T, ParseError> {
        let tok = self.next_tok()?;
        if !is_symbol(tok) {
            return Err(self.expecting_tok(T::SYMBOL));
        }
        Ok(tok)
    }

    pub fn need_symbol_or_number(&mut self) -> Result<T, ParseError> {
        let tok = self.next_tok()?;
        if !is_symbol(tok) && tok != T::NUMBER {
            return Err(self.expecting("a symbol or number"));
        }
        Ok(tok)
    }

    pub fn atoi(&self) -> i32 {
        atoi(&self.cur_text)
    }

    pub fn parse_double(&self) -> Result<f64, ParseError> {
        let text = self.cur_text.trim_start_matches([' ', '\t', '\n', '\r']);
        if text.starts_with('+') {
            return Err(self.error("Invalid floating point number".to_string()));
        }
        text.parse().map_err(|_| self.error("Invalid floating point number".to_string()))
    }

    fn read_line(&mut self) -> bool {
        if self.limit >= self.src.len() {
            return false;
        }
        self.start = self.limit;
        self.limit = match self.src[self.start..].find('\n') {
            Some(index) => self.start + index + 1,
            None => self.src.len(),
        };
        self.line_number += 1;
        true
    }

    pub fn next_tok(&mut self) -> Result<T, ParseError> {
        let bytes = self.src.as_bytes();
        let mut cur = self.next;
        self.prev_tok = self.cur_tok;

        if self.cur_tok == T::EOF {
            return Ok(T::EOF);
        }

        let mut fresh = cur >= self.limit;
        loop {
            if fresh {
                if !self.read_line() {
                    self.cur_offset = 0;
                    self.cur_tok = T::EOF;
                    self.next = self.start;
                    return Ok(T::EOF);
                }
                cur = self.start;
            }
            while cur < self.limit && is_space(bytes[cur]) {
                cur += 1;
            }
            if fresh && cur < self.limit && bytes[cur] == b'#' {
                continue;
            }
            if cur >= self.limit {
                fresh = true;
                continue;
            }
            break;
        }

        let byte = bytes[cur];
        let mut head;
        let tok;

        'token: {
            if byte == b'(' || byte == b')' || byte == b'|' {
                self.cur_text = (byte as char).to_string();
                tok = match byte {
                    b'(' => T::LEFT,
                    b')' => T::RIGHT,
                    _ => T::BAR,
                };
                head = cur + 1;
                break 'token;
            }

            if byte == b'-' && cur > self.start && !is_space(bytes[cur - 1]) {
                self.cur_text = "-".to_string();
                tok = T::DASH;
                head = cur + 1;
                break 'token;
            }

            if self.prev_tok == T::STRING_QUOTE {
                self.cur_offset = cur - self.start;
                let bad_delimiter = "String delimiter must be a single character of ', \", or $";
                if !matches!(byte, b'\'' | b'$' | b'"') {
                    return Err(self.error(bad_delimiter.to_string()));
                }
                self.cur_text = (byte as char).to_string();
                head = cur + 1;
                if head < self.limit && !is_sep(bytes[head]) {
                    return Err(self.error(bad_delimiter.to_string()));
                }
                tok = T::QUOTE_DEF;
                break 'token;
            }

            if byte == self.string_delimiter {
                cur += 1;
                head = cur;
                while head < self.limit && !self.is_string_terminator(bytes[head]) {
                    head += 1;
                }
                if head >= self.limit {
                    self.cur_offset = cur - self.start;
                    return Err(self.error("Un-terminated delimited string".to_string()));
                }
                self.cur_text = self.src[cur..head].to_string();
                head += 1;
                tok = T::STRING;
                break 'token;
            }

            head = cur;
            while head < self.limit && !is_sep(bytes[head]) {
                head += 1;
            }
            self.cur_text = self.src[cur..head].to_string();
            tok = if is_number(self.cur_text.as_bytes()) {
                T::NUMBER
            } else if self.cur_text == "string_quote" {
                T::STRING_QUOTE
            } else {
                // Forced by KiCad: its formatter writes `(PN ...)` but its keyword table only holds `pn`; its own reader rejects its own output.
                T::lookup(if self.cur_text == "PN" { "pn" } else { &self.cur_text }).unwrap_or(T::SYMBOL)
            };
        }

        self.cur_tok = tok;
        self.cur_offset = cur - self.start;
        self.next = head;
        Ok(tok)
    }

    fn is_string_terminator(&self, byte: u8) -> bool {
        (!self.space_in_quoted_tokens && byte == b' ') || byte == self.string_delimiter
    }
}

pub fn is_symbol(tok: T) -> bool {
    tok == T::SYMBOL || tok == T::STRING || tok.is_keyword()
}

pub fn syntax(tok: T) -> &'static str {
    match tok {
        T::NONE => "NONE",
        T::STRING_QUOTE => "string_quote",
        T::QUOTE_DEF => "quoted text delimiter",
        T::DASH => "-",
        T::SYMBOL => "symbol",
        T::NUMBER => "number",
        T::RIGHT => ")",
        T::LEFT => "(",
        T::STRING => "quoted string",
        T::EOF => "end of input",
        T::BAR => "|",
        T::COMMENT => "???",
        keyword => keyword.text(),
    }
}

use crate::ctext::is_dsn_space as is_space;

fn is_sep(byte: u8) -> bool {
    is_space(byte) || matches!(byte, b'(' | b')' | b'|')
}

fn is_number(text: &[u8]) -> bool {
    let mut at = 0;
    let digits = |at: &mut usize| {
        let before = *at;
        while text.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at > before
    };
    if matches!(text.first(), Some(b'-' | b'+')) {
        at += 1;
    }
    let mut saw_number = digits(&mut at);
    if text.get(at) == Some(&b'.') {
        at += 1;
        saw_number |= digits(&mut at);
    }
    if saw_number && matches!(text.get(at), Some(b'E' | b'e')) {
        at += 1;
        if matches!(text.get(at), Some(b'-' | b'+')) {
            at += 1;
        }
        saw_number = digits(&mut at);
    }
    saw_number && at == text.len()
}

pub fn atoi(text: &str) -> i32 {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut value: i64 = 0;
    for byte in digits.bytes().take_while(u8::is_ascii_digit) {
        value = (value * 10 + i64::from(byte - b'0')).min(i64::from(i32::MAX) + 1);
    }
    (if negative { -value } else { value }) as i32
}
