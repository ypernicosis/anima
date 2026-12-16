//! A small line debugger for the scripts of the game.
//!
//! It compiles a subset of GDScript (variables, assignment, `if`/`elif`/
//! `else`, `while`, `funções`, `return`, `print` and expressions) into a flat
//! instruction list with source lines. The debugger pauses at the entry
//! (`_ready` when it exists, else the top-level statements), runs until a
//! line breakpoint, steps line by line (stepping into a called function),
//! inspects locals/globals and the call stack, and can be stopped at any
//! time. Infinite loops are cut by an instruction budget per resume.

use crate::theme::Palette;
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};

/// Instructions a single `continuar`/`passo` may run before giving up.
pub const MAX_STEPS_PER_RESUME: u64 = 200_000;
const MAX_CALL_DEPTH: usize = 48;

// ── values ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    Str(String),
    Null,
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Value::Number(n) => *n != 0.0,
            Value::Bool(b) => *b,
            Value::Str(s) => !s.is_empty(),
            Value::Null => false,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Number(_) => "número",
            Value::Bool(_) => "bool",
            Value::Str(_) => "texto",
            Value::Null => "nulo",
        }
    }

    /// How a value appears in the locals list (strings quoted).
    pub fn inspect(&self) -> String {
        match self {
            Value::Str(s) => format!("{s:?}"),
            other => other.to_string(),
        }
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    write!(f, "{}", *n as i64)
                } else {
                    let s = format!("{n:.6}");
                    write!(f, "{}", s.trim_end_matches('0').trim_end_matches('.'))
                }
            }
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => write!(f, "{s}"),
            Value::Null => write!(f, "null"),
        }
    }
}

// ── program: expressions and instructions ───────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Num(f64),
    Bool(bool),
    Str(String),
    Null,
    Var(String),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Clone, Debug)]
enum Instr {
    Assign {
        line: usize,
        name: String,
        expr: Expr,
    },
    AugAssign {
        line: usize,
        name: String,
        op: BinOp,
        expr: Expr,
    },
    CallStmt {
        line: usize,
        name: String,
        args: Vec<Expr>,
        dest: Option<String>,
    },
    Print {
        line: usize,
        args: Vec<Expr>,
    },
    JumpIfFalse {
        line: usize,
        cond: Expr,
        target: usize,
    },
    Jump {
        target: usize,
    },
    Return {
        line: usize,
        value: Option<Expr>,
    },
    Pass {
        line: usize,
    },
}

impl Instr {
    /// The source line this instruction belongs to, when it is a statement
    /// boundary (a place where stepping and breakpoints can pause).
    fn line(&self) -> Option<usize> {
        match self {
            Instr::Assign { line, .. }
            | Instr::AugAssign { line, .. }
            | Instr::CallStmt { line, .. }
            | Instr::Print { line, .. }
            | Instr::JumpIfFalse { line, .. }
            | Instr::Return { line, .. }
            | Instr::Pass { line } => Some(*line),
            Instr::Jump { .. } => None,
        }
    }

    fn is_line_start(&self) -> bool {
        !matches!(self, Instr::Jump { .. })
    }
}

#[derive(Clone, Debug, Default)]
struct Chunk {
    name: String,
    params: Vec<String>,
    instrs: Vec<Instr>,
}

#[derive(Clone, Debug, Default)]
struct Program {
    chunks: Vec<Chunk>,
    functions: BTreeMap<String, usize>,
}

// ── tokens and expressions ──────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Op(String),
}

fn tokenize(src: &str, line: usize) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' {
            break;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            let n: f64 = s
                .parse()
                .map_err(|_| format!("linha {line}: número inválido '{s}'"))?;
            out.push(Tok::Num(n));
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    i += 1;
                    let e = chars[i];
                    s.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        '\\' => '\\',
                        '"' => '"',
                        '\'' => '\'',
                        '0' => '\0',
                        other => other,
                    });
                    i += 1;
                    continue;
                }
                if ch == quote {
                    closed = true;
                    i += 1;
                    break;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err(format!("linha {line}: texto sem fechamento"));
            }
            out.push(Tok::Str(s));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        let two: Option<&str> = if i + 1 < chars.len() {
            match (c, chars[i + 1]) {
                ('=', '=') => Some("=="),
                ('!', '=') => Some("!="),
                ('<', '=') => Some("<="),
                ('>', '=') => Some(">="),
                ('+', '=') => Some("+="),
                ('-', '=') => Some("-="),
                ('*', '=') => Some("*="),
                ('/', '=') => Some("/="),
                ('&', '&') => Some("and"),
                ('|', '|') => Some("or"),
                (':', '=') => Some(":="),
                _ => None,
            }
        } else {
            None
        };
        if let Some(op) = two {
            if op == "and" || op == "or" {
                out.push(Tok::Ident(op.to_string()));
            } else {
                out.push(Tok::Op(op.to_string()));
            }
            i += 2;
            continue;
        }
        if "+-*/%<>=!(),:".contains(c) {
            out.push(Tok::Op(c.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("linha {line}: caractere inesperado '{c}'"));
    }
    Ok(out)
}

struct ExprParser<'a> {
    toks: &'a [Tok],
    pos: usize,
    line: usize,
}

impl<'a> ExprParser<'a> {
    fn new(toks: &'a [Tok], line: usize) -> Self {
        ExprParser { toks, pos: 0, line }
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, String> {
        Err(format!("linha {}: {}", self.line, msg.into()))
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == kw) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Op(s)) if s == op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_op(&mut self, op: &str) -> Result<(), String> {
        if self.eat_op(op) {
            Ok(())
        } else {
            self.err(format!("esperava '{op}'"))
        }
    }

    fn parse(&mut self) -> Result<Expr, String> {
        if self.toks.is_empty() {
            return self.err("expressão vazia");
        }
        let e = self.parse_or()?;
        if let Some(t) = self.peek() {
            return self.err(format!("sobrou {t:?} na expressão"));
        }
        Ok(e)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_and()?;
        while self.eat_kw("or") {
            let r = self.parse_and()?;
            l = Expr::Binary(BinOp::Or, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_not()?;
        while self.eat_kw("and") {
            let r = self.parse_not()?;
            l = Expr::Binary(BinOp::And, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_not(&mut self) -> Result<Expr, String> {
        if self.eat_kw("not") {
            let e = self.parse_not()?;
            return Ok(Expr::Unary(UnOp::Not, Box::new(e)));
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let l = self.parse_add()?;
        let op = match self.peek() {
            Some(Tok::Op(o)) => match o.as_str() {
                "==" => Some(BinOp::Eq),
                "!=" => Some(BinOp::Ne),
                "<" => Some(BinOp::Lt),
                "<=" => Some(BinOp::Le),
                ">" => Some(BinOp::Gt),
                ">=" => Some(BinOp::Ge),
                _ => None,
            },
            _ => None,
        };
        if let Some(op) = op {
            self.pos += 1;
            let r = self.parse_add()?;
            Ok(Expr::Binary(op, Box::new(l), Box::new(r)))
        } else {
            Ok(l)
        }
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(o)) if o == "+" => BinOp::Add,
                Some(Tok::Op(o)) if o == "-" => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let r = self.parse_mul()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(o)) if o == "*" => BinOp::Mul,
                Some(Tok::Op(o)) if o == "/" => BinOp::Div,
                Some(Tok::Op(o)) if o == "%" => BinOp::Rem,
                _ => break,
            };
            self.pos += 1;
            let r = self.parse_unary()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.eat_op("-") {
            let e = self.parse_unary()?;
            return Ok(Expr::Unary(UnOp::Neg, Box::new(e)));
        }
        if self.eat_op("!") {
            let e = self.parse_unary()?;
            return Ok(Expr::Unary(UnOp::Not, Box::new(e)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let Some(tok) = self.next() else {
            return self.err("expressão incompleta");
        };
        match tok {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Op(op) if op == "(" => {
                let e = self.parse_or()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Tok::Ident(name) => {
                match name.as_str() {
                    "true" | "True" => return Ok(Expr::Bool(true)),
                    "false" | "False" => return Ok(Expr::Bool(false)),
                    "null" | "None" => return Ok(Expr::Null),
                    _ => {}
                }
                if self.eat_op("(") {
                    let mut args = Vec::new();
                    if !self.eat_op(")") {
                        loop {
                            args.push(self.parse_or()?);
                            if self.eat_op(")") {
                                break;
                            }
                            self.expect_op(",")?;
                            if self.eat_op(")") {
                                break;
                            }
                        }
                    }
                    Ok(Expr::Call(name, args))
                } else {
                    Ok(Expr::Var(name))
                }
            }
            other => self.err(format!("expressão inválida perto de {other:?}")),
        }
    }
}

fn parse_expr_str(src: &str, line: usize) -> Result<Expr, String> {
    let toks = tokenize(src, line)?;
    ExprParser::new(&toks, line).parse()
}

// ── compiler: lines to instructions ─────────────────────────────────────

#[derive(Clone, Debug)]
struct SrcLine {
    num: usize,
    indent: usize,
    text: String,
}

fn strip_comment(raw: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in raw.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '#' {
            return &raw[..i];
        }
    }
    raw
}

fn indent_of(text: &str) -> usize {
    let mut col = 0;
    for c in text.chars() {
        match c {
            ' ' => col += 1,
            '\t' => col += 4 - (col % 4),
            _ => break,
        }
    }
    col
}

fn clean_lines(source: &str) -> Vec<SrcLine> {
    let mut out = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        let raw = raw.trim_end_matches('\r');
        let text = strip_comment(raw).trim_end().to_string();
        if text.trim().is_empty() {
            continue;
        }
        out.push(SrcLine {
            num: i + 1,
            indent: indent_of(&text),
            text: text.trim_start().to_string(),
        });
    }
    out
}

fn header_tail<'a>(text: &'a str, kw: &str, num: usize) -> Result<&'a str, String> {
    let t = text.trim();
    let rest = t
        .strip_prefix(kw)
        .ok_or_else(|| format!("linha {num}: esperava '{kw}'"))?;
    let rest = rest.trim_end();
    let rest = rest
        .strip_suffix(':')
        .ok_or_else(|| format!("linha {num}: faltou ':' no fim de '{t}'"))?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(format!("linha {num}: condição vazia"));
    }
    Ok(rest)
}

fn parse_func_header(text: &str, num: usize) -> Result<(String, Vec<String>), String> {
    let t = text.trim();
    if !t.ends_with(':') {
        return Err(format!("linha {num}: faltou ':' no fim da função"));
    }
    let rest = t
        .strip_prefix("func")
        .ok_or_else(|| format!("linha {num}: esperava 'func'"))?
        .trim();
    let open = rest
        .find('(')
        .ok_or_else(|| format!("linha {num}: função sem '('"))?;
    let name = rest[..open].trim().to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("linha {num}: nome de função inválido"));
    }
    let close = rest
        .rfind(')')
        .ok_or_else(|| format!("linha {num}: função sem ')'"))?;
    if close < open {
        return Err(format!("linha {num}: parênteses inválidos"));
    }
    let inner = &rest[open + 1..close];
    let mut params = Vec::new();
    for part in inner.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let p = p
            .split(':')
            .next()
            .unwrap_or("")
            .split('=')
            .next()
            .unwrap_or("")
            .trim();
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("linha {num}: parâmetro inválido '{part}'"));
        }
        params.push(p.to_string());
    }
    Ok((name, params))
}

fn is_elif_or_else(text: &str) -> bool {
    let t = text.trim();
    t.starts_with("elif ") || t == "else:" || t.starts_with("else:") || t.starts_with("else #")
}

fn is_ignored_top(text: &str) -> bool {
    let t = text.trim();
    t == "extends"
        || t.starts_with("extends ")
        || t.starts_with("class_name ")
        || t.starts_with("signal ")
        || t.starts_with('@')
}

struct LoopCtx {
    breaks: Vec<usize>,
    continue_target: usize,
}

struct Compiler {
    lines: Vec<SrcLine>,
    pos: usize,
    chunks: Vec<Chunk>,
    functions: BTreeMap<String, usize>,
}

fn compile(source: &str) -> Result<Program, String> {
    let mut c = Compiler {
        lines: clean_lines(source),
        pos: 0,
        chunks: vec![Chunk {
            name: "main".into(),
            params: Vec::new(),
            instrs: Vec::new(),
        }],
        functions: BTreeMap::new(),
    };
    c.compile_top()?;
    Ok(Program {
        chunks: c.chunks,
        functions: c.functions,
    })
}

impl Compiler {
    fn emit(&mut self, chunk: usize, instr: Instr) -> usize {
        let v = &mut self.chunks[chunk].instrs;
        v.push(instr);
        v.len() - 1
    }

    fn patch_target(&mut self, chunk: usize, idx: usize, target: usize) {
        match &mut self.chunks[chunk].instrs[idx] {
            Instr::Jump { target: t } | Instr::JumpIfFalse { target: t, .. } => *t = target,
            _ => {}
        }
    }

    fn compile_top(&mut self) -> Result<(), String> {
        let mut loops: Vec<LoopCtx> = Vec::new();
        while self.pos < self.lines.len() {
            let line = self.lines[self.pos].clone();
            if line.indent != 0 {
                return Err(format!("linha {}: indentação inesperada", line.num));
            }
            let text = line.text.trim().to_string();
            if is_ignored_top(&text) {
                self.pos += 1;
                continue;
            }
            if text.starts_with("func ") {
                self.pos += 1;
                let (name, params) = parse_func_header(&text, line.num)?;
                if self.functions.contains_key(&name) || name == "main" {
                    return Err(format!("linha {}: função '{name}' repetida", line.num));
                }
                let idx = self.chunks.len();
                self.chunks.push(Chunk {
                    name: name.clone(),
                    params,
                    instrs: Vec::new(),
                });
                self.functions.insert(name, idx);
                let child = self.expect_child(0, line.num, "func")?;
                let mut inner = Vec::new();
                self.compile_block(child, idx, &mut inner)?;
                continue;
            }
            if is_elif_or_else(&text) || text.starts_with("elif") {
                return Err(format!("linha {}: else/elif sem if", line.num));
            }
            self.compile_statement(0, 0, &mut loops)?;
        }
        Ok(())
    }

    fn compile_block(
        &mut self,
        indent: usize,
        chunk: usize,
        loops: &mut Vec<LoopCtx>,
    ) -> Result<(), String> {
        while self.pos < self.lines.len() {
            let line = &self.lines[self.pos];
            if line.indent < indent {
                break;
            }
            if line.indent > indent {
                return Err(format!("linha {}: indentação inesperada", line.num));
            }
            let text = line.text.trim().to_string();
            if is_elif_or_else(&text) {
                break;
            }
            if text.starts_with("func ") {
                return Err(format!("linha {}: função dentro de bloco", line.num));
            }
            self.compile_statement(indent, chunk, loops)?;
        }
        Ok(())
    }

    fn expect_child(
        &mut self,
        parent_indent: usize,
        num: usize,
        kw: &str,
    ) -> Result<usize, String> {
        match self.lines.get(self.pos) {
            Some(next) if next.indent > parent_indent => Ok(next.indent),
            _ => Err(format!("linha {num}: '{kw}' sem bloco")),
        }
    }

    fn compile_statement(
        &mut self,
        indent: usize,
        chunk: usize,
        loops: &mut Vec<LoopCtx>,
    ) -> Result<(), String> {
        let line = self.lines[self.pos].clone();
        let text = line.text.trim().to_string();
        let num = line.num;
        if text.starts_with("if ") || text.starts_with("if(") {
            return self.compile_if(indent, chunk, loops);
        }
        if text.starts_with("while ") || text.starts_with("while(") {
            return self.compile_while(indent, chunk, loops);
        }
        self.pos += 1;
        if text == "pass" {
            self.emit(chunk, Instr::Pass { line: num });
            return Ok(());
        }
        if text == "break" {
            let idx = self.emit(chunk, Instr::Jump { target: 0 });
            let Some(lc) = loops.last_mut() else {
                return Err(format!("linha {num}: break fora de laço"));
            };
            lc.breaks.push(idx);
            return Ok(());
        }
        if text == "continue" {
            let Some(target) = loops.last().map(|l| l.continue_target) else {
                return Err(format!("linha {num}: continue fora de laço"));
            };
            self.emit(chunk, Instr::Jump { target });
            return Ok(());
        }
        self.compile_simple(&text, num, chunk)
    }

    fn compile_if(
        &mut self,
        indent: usize,
        chunk: usize,
        loops: &mut Vec<LoopCtx>,
    ) -> Result<(), String> {
        let line = self.lines[self.pos].clone();
        let num = line.num;
        let cond_src = header_tail(&line.text, "if", num)?;
        let cond = parse_expr_str(cond_src, num)?;
        self.pos += 1;
        let child = self.expect_child(indent, num, "if")?;
        let mut prev_false = self.emit(
            chunk,
            Instr::JumpIfFalse {
                line: num,
                cond,
                target: usize::MAX,
            },
        );
        self.compile_block(child, chunk, loops)?;
        let mut end_jumps = Vec::new();
        loop {
            let Some(next) = self.lines.get(self.pos).cloned() else {
                break;
            };
            if next.indent != indent {
                break;
            }
            let t = next.text.trim().to_string();
            if t.starts_with("elif ") {
                let elif_num = next.num;
                let cond_src = header_tail(&t, "elif", elif_num)?;
                let cond = parse_expr_str(cond_src, elif_num)?;
                self.pos += 1;
                let end_jump = self.emit(chunk, Instr::Jump { target: usize::MAX });
                end_jumps.push(end_jump);
                let target = self.chunks[chunk].instrs.len();
                self.patch_target(chunk, prev_false, target);
                prev_false = self.emit(
                    chunk,
                    Instr::JumpIfFalse {
                        line: elif_num,
                        cond,
                        target: usize::MAX,
                    },
                );
                let child = self.expect_child(indent, elif_num, "elif")?;
                self.compile_block(child, chunk, loops)?;
                continue;
            }
            if t == "else:" {
                let else_num = next.num;
                self.pos += 1;
                let end_jump = self.emit(chunk, Instr::Jump { target: usize::MAX });
                end_jumps.push(end_jump);
                let target = self.chunks[chunk].instrs.len();
                self.patch_target(chunk, prev_false, target);
                let child = self.expect_child(indent, else_num, "else")?;
                self.compile_block(child, chunk, loops)?;
                prev_false = usize::MAX;
                break;
            }
            break;
        }
        let end = self.chunks[chunk].instrs.len();
        if prev_false != usize::MAX {
            self.patch_target(chunk, prev_false, end);
        }
        for j in end_jumps {
            self.patch_target(chunk, j, end);
        }
        Ok(())
    }

    fn compile_while(
        &mut self,
        indent: usize,
        chunk: usize,
        loops: &mut Vec<LoopCtx>,
    ) -> Result<(), String> {
        let line = self.lines[self.pos].clone();
        let num = line.num;
        let cond_src = header_tail(&line.text, "while", num)?;
        let cond = parse_expr_str(cond_src, num)?;
        self.pos += 1;
        let start = self.chunks[chunk].instrs.len();
        let jf = self.emit(
            chunk,
            Instr::JumpIfFalse {
                line: num,
                cond,
                target: usize::MAX,
            },
        );
        let child = self.expect_child(indent, num, "while")?;
        loops.push(LoopCtx {
            breaks: Vec::new(),
            continue_target: start,
        });
        let res = self.compile_block(child, chunk, loops);
        let lc = loops.pop().expect("laço empilhado");
        res?;
        self.emit(chunk, Instr::Jump { target: start });
        let end = self.chunks[chunk].instrs.len();
        self.patch_target(chunk, jf, end);
        for b in lc.breaks {
            self.patch_target(chunk, b, end);
        }
        Ok(())
    }

    fn compile_simple(&mut self, text: &str, num: usize, chunk: usize) -> Result<(), String> {
        let toks = tokenize(text, num)?;
        if toks.is_empty() {
            return Ok(());
        }
        let parse_from = |toks: &[Tok], line: usize| -> Result<Expr, String> {
            ExprParser::new(toks, line).parse()
        };
        let Tok::Ident(head) = toks[0].clone() else {
            return Err(format!("linha {num}: comando não suportado: {text}"));
        };
        match head.as_str() {
            "var" | "const" | "let" => {
                let Some(Tok::Ident(name)) = toks.get(1).cloned() else {
                    return Err(format!("linha {num}: declaração sem nome"));
                };
                let mut i = 2;
                let expr = if i >= toks.len() {
                    Expr::Null
                } else if matches!(&toks[i], Tok::Op(o) if o == ":") {
                    i += 1;
                    if matches!(toks.get(i), Some(Tok::Op(o)) if o == "=") {
                        i += 1;
                        parse_from(&toks[i..], num)?
                    } else {
                        // skip a type annotation up to '='
                        while i < toks.len() && !matches!(&toks[i], Tok::Op(o) if o == "=") {
                            i += 1;
                        }
                        if i < toks.len() {
                            i += 1;
                            parse_from(&toks[i..], num)?
                        } else {
                            Expr::Null
                        }
                    }
                } else if matches!(&toks[i], Tok::Op(o) if o == ":=") {
                    i += 1;
                    parse_from(&toks[i..], num)?
                } else if matches!(&toks[i], Tok::Op(o) if o == "=") {
                    i += 1;
                    parse_from(&toks[i..], num)?
                } else {
                    return Err(format!("linha {num}: declaração inválida"));
                };
                match expr {
                    Expr::Call(callee, args) if !is_expr_builtin(&callee) => {
                        if callee == "print" {
                            return Err(format!("linha {num}: print não devolve valor"));
                        }
                        self.emit(
                            chunk,
                            Instr::CallStmt {
                                line: num,
                                name: callee,
                                args,
                                dest: Some(name),
                            },
                        );
                    }
                    other => {
                        self.emit(
                            chunk,
                            Instr::Assign {
                                line: num,
                                name,
                                expr: other,
                            },
                        );
                    }
                }
                Ok(())
            }
            "return" => {
                let value = if toks.len() == 1 {
                    None
                } else {
                    Some(parse_from(&toks[1..], num)?)
                };
                self.emit(chunk, Instr::Return { line: num, value });
                Ok(())
            }
            "print" if matches!(toks.get(1), Some(Tok::Op(o)) if o == "(") => {
                let Expr::Call(callee, args) = parse_from(&toks, num)? else {
                    return Err(format!("linha {num}: print inválido"));
                };
                if callee != "print" {
                    return Err(format!("linha {num}: print inválido"));
                }
                self.emit(chunk, Instr::Print { line: num, args });
                Ok(())
            }
            _ => match toks.get(1) {
                Some(Tok::Op(op)) if op == "=" => {
                    let rhs = parse_from(&toks[2..], num)?;
                    match rhs {
                        Expr::Call(callee, args) if !is_expr_builtin(&callee) => {
                            if callee == "print" {
                                return Err(format!("linha {num}: print não devolve valor"));
                            }
                            self.emit(
                                chunk,
                                Instr::CallStmt {
                                    line: num,
                                    name: callee,
                                    args,
                                    dest: Some(head),
                                },
                            );
                        }
                        other => {
                            self.emit(
                                chunk,
                                Instr::Assign {
                                    line: num,
                                    name: head,
                                    expr: other,
                                },
                            );
                        }
                    }
                    Ok(())
                }
                Some(Tok::Op(op)) if op == "+=" || op == "-=" || op == "*=" || op == "/=" => {
                    let bop = match op.as_str() {
                        "+=" => BinOp::Add,
                        "-=" => BinOp::Sub,
                        "*=" => BinOp::Mul,
                        _ => BinOp::Div,
                    };
                    let rhs = parse_from(&toks[2..], num)?;
                    self.emit(
                        chunk,
                        Instr::AugAssign {
                            line: num,
                            name: head,
                            op: bop,
                            expr: rhs,
                        },
                    );
                    Ok(())
                }
                Some(Tok::Op(op)) if op == ":=" => {
                    let rhs = parse_from(&toks[2..], num)?;
                    self.emit(
                        chunk,
                        Instr::Assign {
                            line: num,
                            name: head,
                            expr: rhs,
                        },
                    );
                    Ok(())
                }
                _ => {
                    let e = parse_from(&toks, num)?;
                    match e {
                        Expr::Call(callee, args) if callee == "print" => {
                            self.emit(chunk, Instr::Print { line: num, args });
                            Ok(())
                        }
                        Expr::Call(callee, args) => {
                            self.emit(
                                chunk,
                                Instr::CallStmt {
                                    line: num,
                                    name: callee,
                                    args,
                                    dest: None,
                                },
                            );
                            Ok(())
                        }
                        _ => Err(format!("linha {num}: comando não suportado: {text}")),
                    }
                }
            },
        }
    }
}

// ── evaluation ──────────────────────────────────────────────────────────

fn lookup<'a>(
    frames: &'a [Frame],
    globals: &'a BTreeMap<String, Value>,
    name: &str,
) -> Option<&'a Value> {
    frames
        .iter()
        .rev()
        .find_map(|f| f.vars.get(name))
        .or_else(|| globals.get(name))
}

fn set_var(frames: &mut [Frame], globals: &mut BTreeMap<String, Value>, name: &str, value: Value) {
    for f in frames.iter_mut().rev() {
        if let Some(slot) = f.vars.get_mut(name) {
            *slot = value;
            return;
        }
    }
    if let Some(slot) = globals.get_mut(name) {
        *slot = value;
        return;
    }
    if let Some(top) = frames.last_mut() {
        top.vars.insert(name.to_string(), value);
    }
}

fn eval(expr: &Expr, frames: &[Frame], globals: &BTreeMap<String, Value>) -> Result<Value, String> {
    match expr {
        Expr::Num(n) => Ok(Value::Number(*n)),
        Expr::Bool(b) => Ok(Value::Bool(*b)),
        Expr::Str(s) => Ok(Value::Str(s.clone())),
        Expr::Null => Ok(Value::Null),
        Expr::Var(name) => lookup(frames, globals, name)
            .cloned()
            .ok_or_else(|| format!("variável '{name}' não definida")),
        Expr::Unary(op, inner) => {
            let v = eval(inner, frames, globals)?;
            match op {
                UnOp::Neg => match v {
                    Value::Number(n) => Ok(Value::Number(-n)),
                    other => Err(format!("não dá para negar {}", other.type_name())),
                },
                UnOp::Not => Ok(Value::Bool(!v.truthy())),
            }
        }
        Expr::Binary(BinOp::And, a, b) => {
            let l = eval(a, frames, globals)?;
            if !l.truthy() {
                Ok(Value::Bool(false))
            } else {
                Ok(Value::Bool(eval(b, frames, globals)?.truthy()))
            }
        }
        Expr::Binary(BinOp::Or, a, b) => {
            let l = eval(a, frames, globals)?;
            if l.truthy() {
                Ok(Value::Bool(true))
            } else {
                Ok(Value::Bool(eval(b, frames, globals)?.truthy()))
            }
        }
        Expr::Binary(op, a, b) => {
            let l = eval(a, frames, globals)?;
            let r = eval(b, frames, globals)?;
            binary(*op, l, r)
        }
        Expr::Call(name, args) => {
            let mut vals = Vec::with_capacity(args.len());
            for a in args {
                vals.push(eval(a, frames, globals)?);
            }
            builtin(name, vals)
        }
    }
}

fn binary(op: BinOp, l: Value, r: Value) -> Result<Value, String> {
    use Value::*;
    match (op, l, r) {
        (BinOp::Add, Number(a), Number(b)) => Ok(Number(a + b)),
        (BinOp::Add, Str(a), Str(b)) => Ok(Str(a + &b)),
        (BinOp::Sub, Number(a), Number(b)) => Ok(Number(a - b)),
        (BinOp::Mul, Number(a), Number(b)) => Ok(Number(a * b)),
        (BinOp::Div, Number(a), Number(b)) => {
            if b == 0.0 {
                Err("divisão por zero".into())
            } else {
                Ok(Number(a / b))
            }
        }
        (BinOp::Rem, Number(a), Number(b)) => {
            if b == 0.0 {
                Err("divisão por zero".into())
            } else {
                Ok(Number(a % b))
            }
        }
        (BinOp::Eq, a, b) => Ok(Bool(a == b)),
        (BinOp::Ne, a, b) => Ok(Bool(a != b)),
        (BinOp::Lt, Number(a), Number(b)) => Ok(Bool(a < b)),
        (BinOp::Le, Number(a), Number(b)) => Ok(Bool(a <= b)),
        (BinOp::Gt, Number(a), Number(b)) => Ok(Bool(a > b)),
        (BinOp::Ge, Number(a), Number(b)) => Ok(Bool(a >= b)),
        (op, l, r) => Err(format!(
            "operação inválida: {} {op:?} {}",
            l.inspect(),
            r.inspect()
        )),
    }
}

/// Pure expression functions evaluated inside `eval`; any other call is a
/// statement (`CallStmt`) that pushes a frame so the debugger can step into it.
fn is_expr_builtin(name: &str) -> bool {
    matches!(
        name,
        "str" | "int" | "float" | "abs" | "min" | "max" | "len" | "bool"
    )
}

fn builtin(name: &str, args: Vec<Value>) -> Result<Value, String> {
    let expect = |n: usize| -> Result<(), String> {
        if args.len() == n {
            Ok(())
        } else {
            Err(format!(
                "{name} espera {n} argumento(s), recebeu {}",
                args.len()
            ))
        }
    };
    match name {
        "str" => {
            expect(1)?;
            Ok(Value::Str(args[0].to_string()))
        }
        "int" => {
            expect(1)?;
            match &args[0] {
                Value::Number(n) => Ok(Value::Number(n.trunc())),
                Value::Bool(b) => Ok(Value::Number(if *b { 1.0 } else { 0.0 })),
                Value::Str(s) => s
                    .trim()
                    .parse::<f64>()
                    .map(|v| Value::Number(v.trunc()))
                    .map_err(|_| format!("int inválido: {s}")),
                Value::Null => Ok(Value::Number(0.0)),
            }
        }
        "float" => {
            expect(1)?;
            match &args[0] {
                Value::Number(n) => Ok(Value::Number(*n)),
                Value::Bool(b) => Ok(Value::Number(if *b { 1.0 } else { 0.0 })),
                Value::Str(s) => s
                    .trim()
                    .parse::<f64>()
                    .map(Value::Number)
                    .map_err(|_| format!("número inválido: {s}")),
                Value::Null => Ok(Value::Number(0.0)),
            }
        }
        "abs" => {
            expect(1)?;
            match &args[0] {
                Value::Number(n) => Ok(Value::Number(n.abs())),
                _ => Err("abs espera um número".into()),
            }
        }
        "min" | "max" => {
            expect(2)?;
            match (&args[0], &args[1]) {
                (Value::Number(a), Value::Number(b)) => Ok(Value::Number(if name == "min" {
                    a.min(*b)
                } else {
                    a.max(*b)
                })),
                _ => Err(format!("{name} espera dois números")),
            }
        }
        "len" => {
            expect(1)?;
            match &args[0] {
                Value::Str(s) => Ok(Value::Number(s.chars().count() as f64)),
                _ => Err("len espera um texto".into()),
            }
        }
        "bool" => {
            expect(1)?;
            Ok(Value::Bool(args[0].truthy()))
        }
        "print" => Err("'print' só pode ser usado como comando".into()),
        _ => Err(format!("função '{name}' desconhecida em expressão")),
    }
}

// ── the debugger ────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugState {
    Idle,
    Paused,
    Halted,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopReason {
    None,
    Entry,
    Breakpoint(usize),
    Step,
    Halted,
    Error(String),
}

#[derive(Clone, Debug)]
struct Frame {
    chunk: usize,
    ip: usize,
    vars: BTreeMap<String, Value>,
    /// Where the caller stores this call's return value, when it asked for it.
    expect: Option<String>,
}

enum Outcome {
    Continue,
    Halted,
    Error(String),
}

/// The line debugger state. Cheap to keep inside the dev studio: it does
/// nothing until `load` is called.
#[derive(Clone, Debug)]
pub struct Debugger {
    pub script: String,
    pub source: String,
    pub breakpoints: BTreeSet<usize>,
    program: Option<Program>,
    frames: Vec<Frame>,
    /// Top-level variables of the script, initialized before `_ready`.
    globals: BTreeMap<String, Value>,
    pub state: DebugState,
    pub stop: StopReason,
    pub output: String,
    pub steps: u64,
    last_line: Option<usize>,
    /// Vars of the last frame returned (used to seed globals on load).
    finished_vars: BTreeMap<String, Value>,
}

impl Default for Debugger {
    fn default() -> Self {
        Debugger {
            script: String::new(),
            source: String::new(),
            breakpoints: BTreeSet::new(),
            program: None,
            frames: Vec::new(),
            globals: BTreeMap::new(),
            state: DebugState::Idle,
            stop: StopReason::None,
            output: String::new(),
            steps: 0,
            last_line: None,
            finished_vars: BTreeMap::new(),
        }
    }
}

impl Debugger {
    /// Compiles `source` and pauses at the entry (`_ready` or top-level).
    pub fn load(&mut self, script: &str, source: &str) -> Result<(), String> {
        self.script = script.to_string();
        self.source = source.to_string();
        self.output.clear();
        self.steps = 0;
        self.last_line = None;
        self.frames.clear();
        self.globals.clear();
        self.finished_vars.clear();
        match compile(source) {
            Ok(prog) => {
                let ready = prog.functions.get("_ready").copied();
                let root = ready.unwrap_or(0);
                // Top-level statements initialize globals before `_ready` runs.
                if ready.is_some() && !prog.chunks[0].instrs.is_empty() {
                    self.frames = vec![Frame {
                        chunk: 0,
                        ip: 0,
                        vars: BTreeMap::new(),
                        expect: None,
                    }];
                    loop {
                        match self.tick_with(&prog) {
                            Outcome::Continue => {}
                            Outcome::Halted => break,
                            Outcome::Error(e) => {
                                self.program = None;
                                self.frames.clear();
                                return Err(e);
                            }
                        }
                    }
                    let vars = self.finished_vars.clone();
                    self.frames.clear();
                    self.steps = 0;
                    self.output.clear();
                    self.globals = vars;
                }
                let first_line = prog.chunks[root].instrs.first().and_then(|i| i.line());
                self.program = Some(prog);
                self.last_line = first_line;
                if first_line.is_none() {
                    self.state = DebugState::Halted;
                    self.stop = StopReason::Halted;
                } else {
                    self.frames = vec![Frame {
                        chunk: root,
                        ip: 0,
                        vars: BTreeMap::new(),
                        expect: None,
                    }];
                    self.state = DebugState::Paused;
                    self.stop = StopReason::Entry;
                }
                Ok(())
            }
            Err(e) => {
                self.program = None;
                self.state = DebugState::Error(e.clone());
                self.stop = StopReason::Error(e.clone());
                Err(e)
            }
        }
    }

    /// Reloads the stored source and pauses at the entry again.
    #[allow(dead_code)]
    pub fn restart(&mut self) -> Result<(), String> {
        let (script, source) = (self.script.clone(), self.source.clone());
        self.load(&script, &source)
    }

    /// Stops debugging; the source and breakpoints stay for the next run.
    pub fn stop(&mut self) {
        self.frames.clear();
        self.globals.clear();
        self.program = None;
        self.state = DebugState::Idle;
        self.stop = StopReason::None;
        self.last_line = None;
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.state, DebugState::Paused)
    }

    pub fn toggle_breakpoint(&mut self, line: usize) -> bool {
        if !self.breakpoints.remove(&line) {
            self.breakpoints.insert(line);
            true
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub fn set_breakpoint(&mut self, line: usize, on: bool) {
        if on {
            self.breakpoints.insert(line);
        } else {
            self.breakpoints.remove(&line);
        }
    }

    #[allow(dead_code)]
    pub fn has_breakpoint(&self, line: usize) -> bool {
        self.breakpoints.contains(&line)
    }

    /// The line the debugger is paused at (or the last line it ran).
    pub fn current_line(&self) -> Option<usize> {
        if matches!(self.state, DebugState::Paused) {
            if let (Some(prog), Some(f)) = (&self.program, self.frames.last()) {
                if let Some(line) = prog.chunks[f.chunk].instrs.get(f.ip).and_then(|i| i.line()) {
                    return Some(line);
                }
            }
        }
        self.last_line
    }

    #[allow(dead_code)]
    pub fn current_function(&self) -> String {
        match (&self.program, self.frames.last()) {
            (Some(prog), Some(f)) => prog.chunks[f.chunk].name.clone(),
            _ => "—".into(),
        }
    }

    /// Variables of the innermost frame, sorted by name.
    pub fn locals(&self) -> Vec<(String, Value)> {
        self.frames
            .last()
            .map(|f| f.vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }

    /// Top-level variables of the script.
    pub fn globals(&self) -> Vec<(String, Value)> {
        self.globals
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    #[allow(dead_code)]
    pub fn get_var(&self, name: &str) -> Option<Value> {
        lookup(&self.frames, &self.globals, name).cloned()
    }

    /// Call stack from bottom to top: function name and current line.
    pub fn stack(&self) -> Vec<(String, Option<usize>)> {
        let Some(prog) = &self.program else {
            return Vec::new();
        };
        self.frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let chunk = &prog.chunks[f.chunk];
                let line = chunk.instrs.get(f.ip).and_then(|ins| ins.line());
                let line = if i + 1 == self.frames.len() {
                    line.or(self.last_line)
                } else {
                    line
                };
                (chunk.name.clone(), line)
            })
            .collect()
    }

    pub fn status_text(&self) -> String {
        match &self.state {
            DebugState::Idle => "parado · inicie para depurar".into(),
            DebugState::Paused => match &self.stop {
                StopReason::Breakpoint(l) => format!("pausado no breakpoint · linha {l}"),
                StopReason::Entry => match self.current_line() {
                    Some(l) => format!("pausado na entrada · linha {l}"),
                    None => "pausado na entrada".into(),
                },
                _ => match self.current_line() {
                    Some(l) => format!("pausado · linha {l}"),
                    None => "pausado".into(),
                },
            },
            DebugState::Halted => "terminou".into(),
            DebugState::Error(e) => format!("erro: {e}"),
        }
    }

    fn at_line_start(&self, prog: &Program) -> bool {
        match self.frames.last() {
            Some(f) => prog.chunks[f.chunk]
                .instrs
                .get(f.ip)
                .map(|i| i.is_line_start())
                .unwrap_or(true),
            None => true,
        }
    }

    fn do_return(&mut self, value: Value) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        self.finished_vars = frame.vars.clone();
        if let Some(caller) = self.frames.last_mut() {
            if let Some(name) = frame.expect {
                caller.vars.insert(name, value);
            }
        }
    }

    /// Implicit `return null` for every frame that reached the end of its chunk.
    fn finish_returns(&mut self, prog: &Program) {
        loop {
            let Some(frame) = self.frames.last() else {
                break;
            };
            if frame.ip < prog.chunks[frame.chunk].instrs.len() {
                break;
            }
            self.do_return(Value::Null);
        }
    }

    fn fail(&mut self, msg: String) -> Outcome {
        self.state = DebugState::Error(msg.clone());
        self.stop = StopReason::Error(msg.clone());
        Outcome::Error(msg)
    }

    fn tick_with(&mut self, prog: &Program) -> Outcome {
        self.steps += 1;
        let Some(frame) = self.frames.last() else {
            self.state = DebugState::Halted;
            self.stop = StopReason::Halted;
            return Outcome::Halted;
        };
        let chunk_idx = frame.chunk;
        let ip = frame.ip;
        let chunk = &prog.chunks[chunk_idx];
        if ip >= chunk.instrs.len() {
            self.do_return(Value::Null);
        } else {
            let instr = &chunk.instrs[ip];
            self.frames.last_mut().expect("frame no topo").ip = ip + 1;
            let outcome: Result<(), String> = (|| match instr {
                Instr::Assign { line, name, expr } => {
                    self.last_line = Some(*line);
                    let v = eval(expr, &self.frames, &self.globals)?;
                    set_var(&mut self.frames, &mut self.globals, name, v);
                    Ok(())
                }
                Instr::AugAssign {
                    line,
                    name,
                    op,
                    expr,
                } => {
                    self.last_line = Some(*line);
                    let cur = lookup(&self.frames, &self.globals, name)
                        .cloned()
                        .ok_or_else(|| format!("variável '{name}' não definida"))?;
                    let rhs = eval(expr, &self.frames, &self.globals)?;
                    let v = binary(*op, cur, rhs)?;
                    set_var(&mut self.frames, &mut self.globals, name, v);
                    Ok(())
                }
                Instr::CallStmt {
                    line,
                    name,
                    args,
                    dest,
                } => {
                    self.last_line = Some(*line);
                    let mut vals = Vec::with_capacity(args.len());
                    for a in args {
                        vals.push(eval(a, &self.frames, &self.globals)?);
                    }
                    let Some(&ci) = prog.functions.get(name) else {
                        return Err(format!("função '{name}' não existe"));
                    };
                    let callee = &prog.chunks[ci];
                    if vals.len() != callee.params.len() {
                        return Err(format!(
                            "função '{name}' espera {} argumento(s), recebeu {}",
                            callee.params.len(),
                            vals.len()
                        ));
                    }
                    if self.frames.len() >= MAX_CALL_DEPTH {
                        return Err(format!("pilha muito funda chamando '{name}'"));
                    }
                    let mut vars = BTreeMap::new();
                    for (p, v) in callee.params.iter().zip(vals) {
                        vars.insert(p.clone(), v);
                    }
                    self.frames.push(Frame {
                        chunk: ci,
                        ip: 0,
                        vars,
                        expect: dest.clone(),
                    });
                    Ok(())
                }
                Instr::Print { line, args } => {
                    self.last_line = Some(*line);
                    let mut parts = Vec::with_capacity(args.len());
                    for a in args {
                        parts.push(eval(a, &self.frames, &self.globals)?.to_string());
                    }
                    if self.output.len() < 64_000 {
                        self.output.push_str(&parts.join(" "));
                        self.output.push('\n');
                    }
                    Ok(())
                }
                Instr::JumpIfFalse { line, cond, target } => {
                    self.last_line = Some(*line);
                    let v = eval(cond, &self.frames, &self.globals)?;
                    if !v.truthy() {
                        self.frames.last_mut().expect("frame no topo").ip = *target;
                    }
                    Ok(())
                }
                Instr::Jump { target } => {
                    self.frames.last_mut().expect("frame no topo").ip = *target;
                    Ok(())
                }
                Instr::Return { line, value } => {
                    self.last_line = Some(*line);
                    let v = match value {
                        Some(e) => eval(e, &self.frames, &self.globals)?,
                        None => Value::Null,
                    };
                    self.do_return(v);
                    Ok(())
                }
                Instr::Pass { line } => {
                    self.last_line = Some(*line);
                    Ok(())
                }
            })();
            if let Err(msg) = outcome {
                return self.fail(msg);
            }
            self.finish_returns(prog);
        }
        if self.frames.is_empty() {
            self.state = DebugState::Halted;
            self.stop = StopReason::Halted;
            Outcome::Halted
        } else {
            Outcome::Continue
        }
    }

    fn limit(&mut self) -> StopReason {
        let msg = format!("limite de {MAX_STEPS_PER_RESUME} instruções atingido (laço infinito?)");
        self.state = DebugState::Error(msg.clone());
        self.stop = StopReason::Error(msg.clone());
        StopReason::Error(msg)
    }

    /// Executes one source line and pauses before the next statement,
    /// stepping into a called function.
    pub fn step(&mut self) -> StopReason {
        if !matches!(self.state, DebugState::Paused) {
            return self.stop.clone();
        }
        let Some(prog) = self.program.take() else {
            return StopReason::None;
        };
        let mut budget = MAX_STEPS_PER_RESUME;
        let mut first = true;
        let reason = loop {
            if self.frames.is_empty() {
                self.state = DebugState::Halted;
                self.stop = StopReason::Halted;
                break StopReason::Halted;
            }
            if !first && self.at_line_start(&prog) {
                self.state = DebugState::Paused;
                self.stop = StopReason::Step;
                break StopReason::Step;
            }
            if budget == 0 {
                break self.limit();
            }
            budget -= 1;
            first = false;
            match self.tick_with(&prog) {
                Outcome::Continue => {}
                Outcome::Halted => break StopReason::Halted,
                Outcome::Error(m) => break StopReason::Error(m),
            }
        };
        self.program = Some(prog);
        reason
    }

    /// Runs until a line breakpoint is reached, the program halts or fails.
    pub fn run_until_breakpoint(&mut self) -> StopReason {
        if !matches!(self.state, DebugState::Paused) {
            return self.stop.clone();
        }
        let Some(prog) = self.program.take() else {
            return StopReason::None;
        };
        let mut budget = MAX_STEPS_PER_RESUME;
        let mut first = true;
        let reason = loop {
            if self.frames.is_empty() {
                self.state = DebugState::Halted;
                self.stop = StopReason::Halted;
                break StopReason::Halted;
            }
            if !first && self.at_line_start(&prog) {
                if let Some(line) = self.current_line_with(&prog) {
                    if self.breakpoints.contains(&line) {
                        self.state = DebugState::Paused;
                        self.stop = StopReason::Breakpoint(line);
                        break StopReason::Breakpoint(line);
                    }
                }
            }
            if budget == 0 {
                break self.limit();
            }
            budget -= 1;
            first = false;
            match self.tick_with(&prog) {
                Outcome::Continue => {}
                Outcome::Halted => break StopReason::Halted,
                Outcome::Error(m) => break StopReason::Error(m),
            }
        };
        self.program = Some(prog);
        reason
    }

    /// Alias for [`Debugger::run_until_breakpoint`], the "continuar" button.
    #[allow(dead_code)]
    pub fn continue_run(&mut self) -> StopReason {
        self.run_until_breakpoint()
    }

    fn current_line_with(&self, prog: &Program) -> Option<usize> {
        let f = self.frames.last()?;
        prog.chunks[f.chunk]
            .instrs
            .get(f.ip)
            .and_then(|i| i.line())
            .or(self.last_line)
    }
}

// ── panel for the depuração tab ─────────────────────────────────────────

/// Draws the debugger controls inside the game's debug panel: breakpoint
/// gutter on the script lines, iniciar/continuar/passo/parar, locals, stack
/// and the script output. `source` is the current script text (from the open
/// buffer or the file); `script` is its label.
pub fn debug_panel(
    ui: &mut egui::Ui,
    dbg: &mut Debugger,
    script: &str,
    source: Option<&str>,
    p: Palette,
) {
    #[derive(Clone, Copy, PartialEq)]
    enum Action {
        None,
        Load,
        Continue,
        Step,
        Stop,
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("depurador")
                .font(crate::kit::medium(10.5))
                .color(p.accent_strong),
        );
        let label = if script.is_empty() {
            "sem script"
        } else {
            script
        };
        ui.label(
            egui::RichText::new(label)
                .monospace()
                .size(9.5)
                .color(p.muted),
        );
    });
    let mut action = Action::None;
    ui.horizontal(|ui| {
        let can_load = source.is_some();
        let paused = dbg.is_paused();
        let active = !matches!(dbg.state, DebugState::Idle);
        if ui
            .add_enabled(
                can_load,
                egui::Button::new(egui::RichText::new("iniciar").size(10.0)),
            )
            .clicked()
        {
            action = Action::Load;
        }
        if ui
            .add_enabled(
                paused,
                egui::Button::new(egui::RichText::new("continuar").size(10.0)),
            )
            .clicked()
        {
            action = Action::Continue;
        }
        if ui
            .add_enabled(
                paused,
                egui::Button::new(egui::RichText::new("passo").size(10.0)),
            )
            .clicked()
        {
            action = Action::Step;
        }
        if ui
            .add_enabled(
                active,
                egui::Button::new(egui::RichText::new("parar").size(10.0)),
            )
            .clicked()
        {
            action = Action::Stop;
        }
        ui.label(
            egui::RichText::new(format!("{} passos", dbg.steps))
                .monospace()
                .size(9.0)
                .color(p.faint),
        );
    });
    match action {
        Action::Load => {
            if let Some(src) = source {
                let _ = dbg.load(script, src);
            }
        }
        Action::Continue => {
            dbg.run_until_breakpoint();
        }
        Action::Step => {
            dbg.step();
        }
        Action::Stop => dbg.stop(),
        Action::None => {}
    }
    let status = dbg.status_text();
    let status_color = match &dbg.state {
        DebugState::Error(_) => p.error,
        DebugState::Paused => p.accent_strong,
        _ => p.muted,
    };
    ui.label(
        egui::RichText::new(status)
            .monospace()
            .size(9.5)
            .color(status_color),
    );
    if source.is_none() && dbg.source.is_empty() {
        ui.label(
            egui::RichText::new(
                "o nó selecionado não tem script; crie um no inspetor para depurar.",
            )
            .size(10.0)
            .color(p.faint),
        );
        return;
    }
    let listing: String = if !dbg.source.is_empty() && dbg.script == script {
        dbg.source.clone()
    } else {
        source.unwrap_or("").to_string()
    };
    let lines: Vec<String> = listing.lines().map(|l| l.to_string()).collect();
    if !lines.is_empty() {
        let current = dbg.current_line();
        let height = (lines.len() as f32 * 15.0).clamp(30.0, 120.0);
        let mut toggle: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("dev-game-debug-src")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (i, text) in lines.iter().enumerate() {
                    let n = i + 1;
                    let has_bp = dbg.breakpoints.contains(&n);
                    let here = current == Some(n);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let mark = if has_bp { "●" } else { "○" };
                        let mark_color = if has_bp { p.error } else { p.faint };
                        let resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new(mark).size(10.0).color(mark_color),
                            )
                            .frame(false)
                            .small(),
                        );
                        if resp.on_hover_text("alternar breakpoint").clicked() {
                            toggle = Some(n);
                        }
                        let num_color = if here { p.accent_strong } else { p.faint };
                        ui.label(
                            egui::RichText::new(format!("{n:>3}"))
                                .monospace()
                                .size(9.5)
                                .color(num_color),
                        );
                        let code_color = if here { p.text } else { p.muted };
                        ui.label(
                            egui::RichText::new(text)
                                .monospace()
                                .size(9.5)
                                .color(code_color),
                        );
                    });
                }
            });
        if let Some(n) = toggle {
            dbg.toggle_breakpoint(n);
        }
    }
    let format_vars = |vars: &[(String, Value)]| -> String {
        vars.iter()
            .map(|(k, v)| format!("{k} = {}", v.inspect()))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let locals = dbg.locals();
    if !locals.is_empty() {
        ui.label(
            egui::RichText::new(format!("locais: {}", format_vars(&locals)))
                .monospace()
                .size(9.5)
                .color(p.text),
        );
    }
    let globals = dbg.globals();
    if !globals.is_empty() {
        ui.label(
            egui::RichText::new(format!("globais: {}", format_vars(&globals)))
                .monospace()
                .size(9.5)
                .color(p.muted),
        );
    }
    let stack = dbg.stack();
    if stack.len() > 1 {
        let text = stack
            .iter()
            .map(|(name, line)| match line {
                Some(l) => format!("{name}:{l}"),
                None => format!("{name}:?"),
            })
            .collect::<Vec<_>>()
            .join(" › ");
        ui.label(
            egui::RichText::new(format!("pilha: {text}"))
                .monospace()
                .size(9.5)
                .color(p.accent),
        );
    }
    if !dbg.output.is_empty() {
        let tail: Vec<&str> = dbg.output.lines().rev().take(4).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        ui.label(
            egui::RichText::new(format!("saída do script:\n{}", tail.join("\n")))
                .monospace()
                .size(9.5)
                .color(p.text),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "\
extends Sprite2D

var total = 0

func soma(a, b: int) -> int:
\tvar r = a + b
\treturn r

func _ready() -> void:
\tvar x = 2
\tvar y = 3
\tvar z = soma(x, y)
\tif z > 4:
\t\tprint(\"z = \" + str(z))
\telse:
\t\tprint(\"pequeno\")
\tvar i = 0
\twhile i < 3:
\t\ti += 1
\tprint(\"fim\", i)
";

    fn locals(dbg: &Debugger) -> BTreeMap<String, Value> {
        dbg.locals().into_iter().collect()
    }

    #[test]
    fn para_na_entrada_e_passo_a_passo_inspeciona_locais() {
        let mut dbg = Debugger::default();
        dbg.load("player.gd", SCRIPT).expect("compila");
        assert_eq!(dbg.state, DebugState::Paused);
        assert_eq!(dbg.stop, StopReason::Entry);
        assert_eq!(dbg.current_line(), Some(10), "entra em _ready");
        assert_eq!(dbg.current_function(), "_ready");
        assert!(dbg.locals().is_empty());

        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(11));
        assert_eq!(locals(&dbg).get("x"), Some(&Value::Number(2.0)));

        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(12));
        let l = locals(&dbg);
        assert_eq!(l.get("x"), Some(&Value::Number(2.0)));
        assert_eq!(l.get("y"), Some(&Value::Number(3.0)));
        assert!(l.get("z").is_none(), "z só existe depois da chamada");
    }

    #[test]
    fn breakpoint_para_antes_da_linha_e_continuar_passa_por_ele() {
        let mut dbg = Debugger::default();
        dbg.load("player.gd", SCRIPT).unwrap();
        dbg.set_breakpoint(12, true);
        assert!(dbg.has_breakpoint(12));
        // line 11 is not a breakpoint: continue runs 10 and 11 and stops at 12
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(12));
        assert_eq!(dbg.state, DebugState::Paused);
        assert_eq!(dbg.current_line(), Some(12));
        assert_eq!(dbg.status_text(), "pausado no breakpoint · linha 12");
        let l = locals(&dbg);
        assert_eq!(l.get("x"), Some(&Value::Number(2.0)));
        assert_eq!(l.get("y"), Some(&Value::Number(3.0)));
        assert!(l.get("z").is_none());
        // stepping executes the call and stops inside soma
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_function(), "soma");
        assert_eq!(dbg.current_line(), Some(6));
        let stack: Vec<String> = dbg.stack().into_iter().map(|(n, _)| n).collect();
        assert_eq!(stack, vec!["_ready".to_string(), "soma".to_string()]);
        let l = locals(&dbg);
        assert_eq!(l.get("a"), Some(&Value::Number(2.0)));
        assert_eq!(l.get("b"), Some(&Value::Number(3.0)));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(7));
        assert_eq!(locals(&dbg).get("r"), Some(&Value::Number(5.0)));
        // return assigns z in the caller and pauses at the if
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_function(), "_ready");
        assert_eq!(dbg.current_line(), Some(13));
        assert_eq!(locals(&dbg).get("z"), Some(&Value::Number(5.0)));
        assert_eq!(dbg.stack().len(), 1);
        // continue: the breakpoint on 12 is not hit again (loop is past it)
        assert_eq!(dbg.continue_run(), StopReason::Halted);
        assert_eq!(dbg.output, "z = 5\nfim 3\n");
        assert_eq!(dbg.current_line(), Some(20));
        assert_eq!(dbg.state, DebugState::Halted);
        // running a halted program does nothing
        assert_eq!(dbg.continue_run(), StopReason::Halted);
    }

    #[test]
    fn breakpoint_dentro_do_laco_para_em_cada_iteracao() {
        let mut dbg = Debugger::default();
        dbg.load("player.gd", SCRIPT).unwrap();
        dbg.set_breakpoint(19, true); // i += 1
        dbg.set_breakpoint(20, false);
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(19));
        assert_eq!(locals(&dbg).get("i"), Some(&Value::Number(0.0)));
        assert_eq!(dbg.output, "z = 5\n");
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(19));
        assert_eq!(locals(&dbg).get("i"), Some(&Value::Number(1.0)));
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(19));
        assert_eq!(locals(&dbg).get("i"), Some(&Value::Number(2.0)));
        assert_eq!(dbg.continue_run(), StopReason::Halted);
        assert_eq!(locals(&dbg).get("i"), None, "halted esvaziou a pilha");
        assert_eq!(dbg.output, "z = 5\nfim 3\n");
    }

    #[test]
    fn ramificacao_else_e_globais() {
        let src = "var total = 0\nfunc inc():\n\ttotal += 1\nfunc _ready():\n\tvar a = 1\n\tif a > 5:\n\t\tprint(\"maior\")\n\telif a == 1:\n\t\tprint(\"um\")\n\telse:\n\t\tprint(\"outro\")\n\tinc()\n\tprint(\"total\", total)\n";
        let mut dbg = Debugger::default();
        dbg.load("ramo.gd", src).unwrap();
        assert_eq!(dbg.current_line(), Some(5));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(6));
        // if false jumps to the elif condition (line 8), which is true
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(8));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(9));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(12));
        assert_eq!(dbg.output, "um\n");
        // step into inc()
        dbg.set_breakpoint(3, true);
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(3));
        assert_eq!(dbg.current_function(), "inc");
        assert_eq!(
            dbg.globals()
                .iter()
                .find(|(k, _)| k == "total")
                .map(|(_, v)| v.clone()),
            Some(Value::Number(0.0))
        );
        assert_eq!(dbg.step(), StopReason::Step);
        // back in _ready, total updated in the global frame
        assert_eq!(dbg.current_function(), "_ready");
        assert_eq!(
            dbg.globals()
                .iter()
                .find(|(k, _)| k == "total")
                .map(|(_, v)| v.clone()),
            Some(Value::Number(1.0))
        );
        assert_eq!(dbg.continue_run(), StopReason::Halted);
        assert_eq!(dbg.output, "um\ntotal 1\n");
    }

    #[test]
    fn else_e_executado_quando_o_if_e_falso() {
        let src =
            "var a = 1\nif a > 5:\n\tprint(\"maior\")\nelse:\n\tprint(\"menor\")\nprint(\"ok\")\n";
        let mut dbg = Debugger::default();
        dbg.load("else.gd", src).unwrap();
        assert_eq!(dbg.current_line(), Some(1));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(2));
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(5), "pulou direto para o else");
        assert_eq!(dbg.step(), StopReason::Step);
        assert_eq!(dbg.current_line(), Some(6));
        assert_eq!(dbg.output, "menor\n");
        assert_eq!(dbg.step(), StopReason::Halted);
        assert_eq!(dbg.output, "menor\nok\n");
    }

    #[test]
    fn funcoes_devolvem_valor_e_expressoes_funcionam() {
        let src = "func dobro(n):\n\treturn n * 2\nfunc soma(a, b):\n\treturn a + b\nfunc _ready():\n\tvar x = dobro(21)\n\tvar y = soma(x, 8)\n\tprint(x, y, abs(-3), min(4, 2), len(\"abc\"), int(\"7\"), not false)\n\tprint(1 + 2 * 3, (1 + 2) * 3, 7 % 4, 7 / 2, 1 < 2 and 2 <= 2, 3 == 3, \"a\" + \"b\")\n";
        let mut dbg = Debugger::default();
        dbg.load("fn.gd", src).unwrap();
        assert_eq!(dbg.continue_run(), StopReason::Halted);
        assert_eq!(dbg.output, "42 50 3 2 3 7 true\n7 9 3 3.5 true true ab\n");
    }

    #[test]
    fn erros_de_compilacao_aparecem_no_estado() {
        // missing colon
        let mut dbg = Debugger::default();
        let err = dbg
            .load("ruim.gd", "var x = 1\nif x > 0\n\tprint(x)\n")
            .unwrap_err();
        assert!(err.contains("linha 2"), "{err}");
        assert!(matches!(dbg.state, DebugState::Error(_)));
        assert_eq!(dbg.step(), StopReason::Error(err));

        // unknown statement
        let err = dbg.load("ruim.gd", "var x = 1\nx++\n").unwrap_err();
        assert!(err.contains("linha 2"), "{err}");

        // unclosed string
        let err = dbg.load("ruim.gd", "print(\"oi)\n").unwrap_err();
        assert!(err.contains("linha 1"), "{err}");

        // function body without indentation
        let err = dbg.load("ruim.gd", "func f():\npass\n").unwrap_err();
        assert!(err.contains("bloco"), "{err}");
    }

    #[test]
    fn variavel_nao_definida_e_erro_de_execucao() {
        let mut dbg = Debugger::default();
        dbg.load("ruim.gd", "var a = 1\nprint(nao_existe)\n")
            .unwrap();
        let reason = dbg.continue_run();
        assert!(
            matches!(reason, StopReason::Error(ref m) if m.contains("não definida")),
            "{reason:?}"
        );
        assert_eq!(locals(&dbg).get("a"), Some(&Value::Number(1.0)));
    }

    #[test]
    fn erro_de_execucao_para_e_conserva_os_locais() {
        let mut dbg = Debugger::default();
        dbg.load("erro.gd", "var a = 10\nvar b = a / 0\nprint(\"nunca\")\n")
            .unwrap();
        let reason = dbg.continue_run();
        assert!(
            matches!(reason, StopReason::Error(ref m) if m.contains("divisão por zero")),
            "{reason:?}"
        );
        assert!(matches!(dbg.state, DebugState::Error(_)));
        assert_eq!(dbg.current_line(), Some(2));
        assert_eq!(locals(&dbg).get("a"), Some(&Value::Number(10.0)));
        assert_eq!(dbg.output, "");
        // a failing program does not advance on continue
        assert_eq!(dbg.continue_run(), reason);
    }

    #[test]
    fn laco_infinito_e_cortado_pelo_limite_de_passos() {
        let mut dbg = Debugger::default();
        dbg.load("inf.gd", "var i = 0\nwhile true:\n\ti += 1\n")
            .unwrap();
        let reason = dbg.continue_run();
        assert!(
            matches!(reason, StopReason::Error(ref m) if m.contains("limite")),
            "{reason:?}"
        );
        assert!(dbg.steps >= MAX_STEPS_PER_RESUME);
        let i = locals(&dbg).get("i").cloned();
        assert!(
            matches!(i, Some(Value::Number(n)) if n > 1000.0),
            "i = {i:?}"
        );
    }

    #[test]
    fn parar_volta_ao_inicio_e_mantem_breakpoints() {
        let mut dbg = Debugger::default();
        dbg.load("player.gd", SCRIPT).unwrap();
        dbg.toggle_breakpoint(12);
        assert!(dbg.has_breakpoint(12));
        dbg.step();
        dbg.stop();
        assert_eq!(dbg.state, DebugState::Idle);
        assert_eq!(dbg.current_line(), None);
        assert!(dbg.locals().is_empty());
        assert!(dbg.stack().is_empty());
        assert_eq!(dbg.step(), StopReason::None, "parado não executa");
        // restarting keeps the breakpoint
        dbg.restart().unwrap();
        assert_eq!(dbg.current_line(), Some(10));
        assert_eq!(dbg.continue_run(), StopReason::Breakpoint(12));
        assert!(dbg.toggle_breakpoint(12) == false);
        assert!(!dbg.has_breakpoint(12));
    }

    #[test]
    fn o_stub_gerado_pelo_techne_compila_e_termina() {
        let stub = "extends Sprite2D\n\n# player — gerado pelo techne dev\n\nfunc _ready() -> void:\n\tpass\n\nfunc _process(delta: float) -> void:\n\tpass\n";
        let mut dbg = Debugger::default();
        dbg.load("Dev/jogo/scripts/player.gd", stub).unwrap();
        assert_eq!(dbg.current_function(), "_ready");
        assert_eq!(dbg.current_line(), Some(6));
        assert_eq!(dbg.step(), StopReason::Halted);
        assert_eq!(dbg.output, "");
    }

    #[test]
    fn programa_vazio_termina_na_hora() {
        let mut dbg = Debugger::default();
        dbg.load("vazio.gd", "# só comentário\nextends Node2D\n")
            .unwrap();
        assert_eq!(dbg.state, DebugState::Halted);
        assert_eq!(dbg.continue_run(), StopReason::Halted);
    }

    #[test]
    fn valores_e_operacoes() {
        assert_eq!(Value::Number(3.0).to_string(), "3");
        assert_eq!(Value::Number(3.5).to_string(), "3.5");
        assert_eq!(Value::Str("oi".into()).to_string(), "oi");
        assert_eq!(Value::Str("oi".into()).inspect(), "\"oi\"");
        assert_eq!(Value::Null.to_string(), "null");
        assert!(Value::Number(1.0).truthy());
        assert!(!Value::Number(0.0).truthy());
        assert!(Value::Str("x".into()).truthy());
        assert!(!Value::Null.truthy());
        assert_eq!(
            binary(BinOp::Add, Value::Str("a".into()), Value::Str("b".into())),
            Ok(Value::Str("ab".into()))
        );
        assert!(binary(BinOp::Sub, Value::Number(1.0), Value::Str("a".into())).is_err());
        assert!(binary(BinOp::Rem, Value::Number(1.0), Value::Number(0.0)).is_err());
    }
}
