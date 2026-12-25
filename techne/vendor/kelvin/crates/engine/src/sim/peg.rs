// Port of the PEGTL 3 rule semantics that KiCad 10.0.8 eeschema/sim grammars use (tao::pegtl rules, `parse_tree`
// node selection and `parse_error` positions).

#[derive(Debug, Clone)]
pub struct Node<K> {
    pub kind: K,
    pub start: usize,
    pub end: usize,
    pub children: Vec<Node<K>>,
}

impl<K: Copy + PartialEq> Node<K> {
    pub fn text<'a>(&self, input: &'a str) -> &'a str {
        &input[self.start..self.end]
    }

    pub fn is(&self, kind: K) -> bool {
        self.kind == kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    pub source: String,
    pub line: usize,
    pub column: usize,
}

impl ParseError {
    pub fn what(&self) -> String {
        format!("{}:{}:{}: {}", self.source, self.line, self.column, self.message)
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.what())
    }
}

pub type Matched = Result<bool, ParseError>;

pub struct Peg<'a, K> {
    pub input: &'a [u8],
    pub pos: usize,
    source: &'a str,
    frames: Vec<Vec<Node<K>>>,
    select: fn(K) -> bool,
}

impl<'a, K: Copy> Peg<'a, K> {
    pub fn new(input: &'a str, source: &'a str) -> Peg<'a, K> {
        Peg::with_selector(input, source, |_| true)
    }

    pub fn with_selector(input: &'a str, source: &'a str, select: fn(K) -> bool) -> Peg<'a, K> {
        Peg { input: input.as_bytes(), pos: 0, source, frames: vec![Vec::new()], select }
    }

    pub fn into_nodes(mut self) -> Vec<Node<K>> {
        self.frames.pop().unwrap_or_default()
    }

    pub fn error(&self, message: &str) -> ParseError {
        let before = &self.input[..self.pos.min(self.input.len())];
        let line = before.iter().filter(|&&c| c == b'\n').count() + 1;
        let line_start = before.iter().rposition(|&c| c == b'\n').map_or(0, |p| p + 1);
        ParseError { message: message.to_string(), source: self.source.to_string(), line, column: self.pos - line_start + 1 }
    }

    pub fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    pub fn at_eof(&self) -> bool {
        self.pos >= self.input.len()
    }

    pub fn attempt(&mut self, rule: impl FnOnce(&mut Self) -> Matched) -> Matched {
        let pos = self.pos;
        let len = self.frames.last().map_or(0, Vec::len);
        let matched = rule(self)?;
        if !matched {
            self.pos = pos;
            if let Some(frame) = self.frames.last_mut() {
                frame.truncate(len);
            }
        }
        Ok(matched)
    }

    pub fn node(&mut self, kind: K, rule: impl FnOnce(&mut Self) -> Matched) -> Matched {
        if !(self.select)(kind) {
            return self.attempt(rule);
        }
        let start = self.pos;
        self.frames.push(Vec::new());
        let matched = rule(self);
        let children = self.frames.pop().unwrap_or_default();
        match matched {
            Ok(true) => {
                let end = self.pos;
                if let Some(frame) = self.frames.last_mut() {
                    frame.push(Node { kind, start, end, children });
                }
                Ok(true)
            }
            Ok(false) => {
                self.pos = start;
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    pub fn opt(&mut self, rule: impl FnOnce(&mut Self) -> Matched) -> Matched {
        self.attempt(rule)?;
        Ok(true)
    }

    pub fn star(&mut self, mut rule: impl FnMut(&mut Self) -> Matched) -> Matched {
        loop {
            let pos = self.pos;
            if !self.attempt(&mut rule)? || self.pos == pos {
                return Ok(true);
            }
        }
    }

    pub fn plus(&mut self, mut rule: impl FnMut(&mut Self) -> Matched) -> Matched {
        if !self.attempt(&mut rule)? {
            return Ok(false);
        }
        self.star(rule)
    }

    pub fn rep_min(&mut self, count: usize, mut rule: impl FnMut(&mut Self) -> Matched) -> Matched {
        self.attempt(|p| {
            for _ in 0..count {
                if !p.attempt(&mut rule)? {
                    return Ok(false);
                }
            }
            p.star(rule)
        })
    }

    pub fn list(&mut self, mut item: impl FnMut(&mut Self) -> Matched, mut separator: impl FnMut(&mut Self) -> Matched) -> Matched {
        self.attempt(|p| {
            if !item(p)? {
                return Ok(false);
            }
            p.star(|p| Ok(separator(p)? && item(p)?))
        })
    }

    pub fn not_at(&mut self, rule: impl FnOnce(&mut Self) -> Matched) -> Matched {
        let pos = self.pos;
        let len = self.frames.last().map_or(0, Vec::len);
        let matched = rule(self)?;
        self.pos = pos;
        if let Some(frame) = self.frames.last_mut() {
            frame.truncate(len);
        }
        Ok(!matched)
    }

    pub fn at(&mut self, rule: impl FnOnce(&mut Self) -> Matched) -> Matched {
        Ok(!self.not_at(rule)?)
    }

    pub fn until(&mut self, mut end: impl FnMut(&mut Self) -> Matched) -> Matched {
        self.attempt(|p| {
            loop {
                if p.attempt(&mut end)? {
                    return Ok(true);
                }
                if p.at_eof() {
                    return Ok(false);
                }
                p.pos += 1;
            }
        })
    }

    pub fn until_with(&mut self, mut end: impl FnMut(&mut Self) -> Matched, mut each: impl FnMut(&mut Self) -> Matched) -> Matched {
        self.attempt(|p| {
            loop {
                if p.attempt(&mut end)? {
                    return Ok(true);
                }
                if !p.attempt(&mut each)? {
                    return Ok(false);
                }
            }
        })
    }

    pub fn must(&mut self, rule: impl FnOnce(&mut Self) -> Matched, message: &str) -> Matched {
        if self.attempt(rule)? { Ok(true) } else { Err(self.error(message)) }
    }

    pub fn one(&mut self, set: &[u8]) -> Matched {
        match self.peek() {
            Some(c) if set.contains(&c) => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn not_one(&mut self, set: &[u8]) -> Matched {
        match self.peek() {
            Some(c) if !set.contains(&c) => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn any(&mut self) -> Matched {
        if self.at_eof() {
            return Ok(false);
        }
        self.pos += 1;
        Ok(true)
    }

    pub fn string(&mut self, text: &str) -> Matched {
        let t = text.as_bytes();
        if self.input[self.pos..].starts_with(t) {
            self.pos += t.len();
            return Ok(true);
        }
        Ok(false)
    }

    pub fn istring(&mut self, text: &str) -> Matched {
        let t = text.as_bytes();
        if self.input.len() >= self.pos + t.len() && self.input[self.pos..self.pos + t.len()].eq_ignore_ascii_case(t) {
            self.pos += t.len();
            return Ok(true);
        }
        Ok(false)
    }

    pub fn eof(&mut self) -> Matched {
        Ok(self.at_eof())
    }

    pub fn eol(&mut self) -> Matched {
        if self.string("\r\n")? {
            return Ok(true);
        }
        self.one(b"\n")
    }

    pub fn eolf(&mut self) -> Matched {
        if self.eol()? {
            return Ok(true);
        }
        self.eof()
    }

    pub fn digit(&mut self) -> Matched {
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn alpha(&mut self) -> Matched {
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn alnum(&mut self) -> Matched {
        match self.peek() {
            Some(c) if c.is_ascii_alphanumeric() => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn space(&mut self) -> Matched {
        self.one(b" \t\n\r\x0b\x0c")
    }

    pub fn identifier(&mut self) -> Matched {
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                self.pos += 1;
                while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_') {
                    self.pos += 1;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}
