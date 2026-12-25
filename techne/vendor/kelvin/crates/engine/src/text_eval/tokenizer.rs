// Port of KiCad 10.0.8 common/text_eval/text_eval_wrapper.cpp (KIEVAL_TEXT_TOKENIZER, CHARACTER_CLASSIFIER,
// SI_PREFIX_HANDLER) and include/text_eval/text_eval_parser.h (TOKEN_TYPE).

use crate::libeval::units::EdaUnits;

use super::units;
use super::value::parse_double;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    Plus,
    Minus,
    Multiply,
    Divide,
    Modulo,
    Power,
    Comma,
    Text(String),
    AtOpen,
    CloseBrace,
    LParen,
    RParen,
    Number(f64),
    Str(String),
    Identifier(String),
    DollarOpen,
    Ends,
}

fn token_text(value: String) -> String {
    let mut end = value.find('\0').unwrap_or(value.len()).min(255);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t'
            | '\r'
            | '\n'
            | '\x0c'
            | '\x0b'
            | '\u{a0}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn is_alpha(c: char) -> bool {
    c.is_ascii_alphabetic() || (c as u32 >= 0x80 && c != '\u{fffd}')
}

fn is_alnum(c: char) -> bool {
    is_alpha(c) || is_digit(c)
}

fn si_multiplier(c: char) -> Option<f64> {
    Some(match c {
        'a' => 1e-18,
        'f' => 1e-15,
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' => 1e-6,
        'm' => 1e-3,
        'R' | 'F' => 1.0,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        'T' => 1e12,
        'P' => 1e15,
        'E' => 1e18,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Text,
    Expression,
}

pub struct Tokenizer<'e> {
    text: Vec<char>,
    pos: usize,
    line: usize,
    column: usize,
    context: Context,
    brace_nesting_level: i32,
    pub(super) errors: &'e mut Vec<String>,
    default_units: EdaUnits,
}

impl<'e> Tokenizer<'e> {
    pub fn new(input: &str, errors: &'e mut Vec<String>, default_units: EdaUnits) -> Tokenizer<'e> {
        Tokenizer {
            text: input.chars().collect(),
            pos: 0,
            line: 1,
            column: 1,
            context: Context::Text,
            brace_nesting_level: 0,
            errors,
            default_units,
        }
    }

    fn current_char(&self) -> char {
        self.text.get(self.pos).copied().unwrap_or('\0')
    }

    fn peek_char(&self, offset: usize) -> char {
        self.text.get(self.pos + offset).copied().unwrap_or('\0')
    }

    fn at_exponent(&self) -> bool {
        if !matches!(self.current_char(), 'e' | 'E') {
            return false;
        }
        let mut offset = 1;
        if matches!(self.peek_char(offset), '+' | '-') {
            offset += 1;
        }
        is_digit(self.peek_char(offset))
    }

    fn advance_position(&mut self, count: usize) {
        for _ in 0..count {
            if self.pos >= self.text.len() {
                break;
            }
            if self.text[self.pos] == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
            self.pos += 1;
        }
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.text.len() && is_whitespace(self.current_char()) {
            self.advance_position(1);
        }
    }

    fn add_error(&mut self, message: &str) {
        self.errors.push(format!("Line {}, Column {}: {message}", self.line, self.column));
    }

    pub fn has_more_tokens(&self) -> bool {
        self.pos < self.text.len()
    }

    fn parse_string_literal(&mut self, quote: char) -> Token {
        self.advance_position(1);
        let mut content = String::new();
        while self.pos < self.text.len() && self.current_char() != quote {
            let c = self.current_char();
            if c == '\\' && self.pos + 1 < self.text.len() {
                let escaped = self.peek_char(1);
                self.advance_position(2);
                match escaped {
                    'n' => content.push('\n'),
                    't' => content.push('\t'),
                    'r' => content.push('\r'),
                    '\\' => content.push('\\'),
                    '"' => content.push('"'),
                    '\'' => content.push('\''),
                    '0' => content.push('\0'),
                    'x' => {
                        let mut hex = String::new();
                        for _ in 0..2 {
                            if self.pos >= self.text.len() || !self.current_char().is_ascii_hexdigit() {
                                break;
                            }
                            hex.push(self.current_char());
                            self.advance_position(1);
                        }
                        if hex.is_empty() {
                            content.push_str("\\x");
                        } else {
                            let value = u32::from_str_radix(&hex, 16).expect("hexadecimal digits");
                            content.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                        }
                    }
                    other => {
                        content.push('\\');
                        content.push(other);
                    }
                }
            } else if c == '\n' {
                self.add_error("Unterminated string literal");
                break;
            } else {
                content.push(c);
                self.advance_position(1);
            }
        }
        if self.pos < self.text.len() && self.current_char() == quote {
            self.advance_position(1);
        } else {
            self.add_error("Missing closing quote in string literal");
        }
        Token::Str(token_text(content))
    }

    fn potential_unit(&self) -> String {
        self.text[self.pos..].iter().take_while(|c| is_alpha(**c) || matches!(c, '"' | '\'')).collect()
    }

    fn can_consume_prefix(&self, prefix: char) -> bool {
        if si_multiplier(prefix).is_none() {
            return false;
        }
        if matches!(prefix, 'R' | 'F') {
            let next = self.peek_char(1);
            return !is_alpha(next) && next != '_';
        }
        true
    }

    fn parse_number(&mut self) -> Token {
        let mut number_text = String::new();
        let mut multiplier = 1.0;
        let mut has_prefix = false;

        let consume_prefix = |this: &mut Tokenizer, prefix: char, multiplier: &mut f64, has_prefix: &mut bool| {
            *multiplier = si_multiplier(prefix).expect("an SI prefix");
            *has_prefix = true;
            this.advance_position(1);
        };

        while self.pos < self.text.len() && is_digit(self.current_char()) {
            number_text.push(self.current_char());
            self.advance_position(1);
        }

        if self.pos < self.text.len() {
            let c = self.current_char();
            if c == '.' || (c == ',' && self.context != Context::Expression) {
                number_text.push('.');
                self.advance_position(1);
            } else if self.at_exponent() {
            } else if self.context == Context::Expression && is_alpha(c) {
                if units::parse_unit(&self.potential_unit()).is_none() && self.can_consume_prefix(c) {
                    consume_prefix(self, c, &mut multiplier, &mut has_prefix);
                }
            } else if self.can_consume_prefix(c) {
                consume_prefix(self, c, &mut multiplier, &mut has_prefix);
            }

            if has_prefix && self.pos < self.text.len() && is_digit(self.current_char()) {
                number_text.push('.');
            }
        }

        while self.pos < self.text.len() && is_digit(self.current_char()) {
            number_text.push(self.current_char());
            self.advance_position(1);
        }

        if self.at_exponent() {
            number_text.push(self.current_char());
            self.advance_position(1);
            if self.pos < self.text.len() && matches!(self.current_char(), '+' | '-') {
                number_text.push(self.current_char());
                self.advance_position(1);
            }
            if self.pos < self.text.len() && is_digit(self.current_char()) {
                while self.pos < self.text.len() && is_digit(self.current_char()) {
                    number_text.push(self.current_char());
                    self.advance_position(1);
                }
            } else {
                self.add_error("Invalid scientific notation: missing exponent digits");
            }
        }

        if self.pos < self.text.len() && !has_prefix {
            let c = self.current_char();
            if self.context == Context::Expression && is_alpha(c) {
                if units::parse_unit(&self.potential_unit()).is_none() && self.can_consume_prefix(c) {
                    consume_prefix(self, c, &mut multiplier, &mut has_prefix);
                }
            } else if self.can_consume_prefix(c) {
                consume_prefix(self, c, &mut multiplier, &mut has_prefix);
            }
        }

        let mut value = match parse_double(&number_text) {
            Some(parsed) => parsed * multiplier,
            None => {
                self.add_error(&format!("Invalid number format: Cannot convert '{number_text}' to number"));
                0.0
            }
        };
        if !value.is_finite() {
            self.add_error("Number out of range");
            value = 0.0;
        }

        if self.pos < self.text.len() && self.context == Context::Expression {
            let whitespace_start = self.pos;
            while self.pos < self.text.len() && is_whitespace(self.current_char()) {
                self.advance_position(1);
            }
            let unit_text = self.potential_unit();
            self.advance_position(unit_text.chars().count());
            if units::parse_unit(&unit_text).is_some() {
                value = units::convert_to_eda_units(value, &unit_text, self.default_units);
            } else {
                self.pos = whitespace_start;
            }
        }

        Token::Number(value)
    }

    fn parse_identifier(&mut self) -> Token {
        let mut identifier = String::new();
        while self.pos < self.text.len() && (is_alnum(self.current_char()) || self.current_char() == '_') {
            identifier.push(self.current_char());
            self.advance_position(1);
        }
        Token::Identifier(token_text(identifier))
    }

    fn parse_text_content(&mut self) -> String {
        let mut text = String::new();
        while self.pos < self.text.len() {
            let (current, next) = (self.current_char(), self.peek_char(1));
            if matches!(current, '@' | '$') && next == '{' {
                break;
            }
            text.push(current);
            self.advance_position(1);
        }
        token_text(text)
    }

    pub fn next_token(&mut self) -> Token {
        if self.pos >= self.text.len() {
            return Token::Ends;
        }
        if self.context == Context::Expression {
            self.skip_whitespace();
            if self.pos >= self.text.len() {
                return Token::Ends;
            }
        }

        let current = self.current_char();
        let next = self.peek_char(1);

        if matches!(current, '@' | '$') && next == '{' {
            self.advance_position(2);
            self.context = Context::Expression;
            self.brace_nesting_level += 1;
            return if current == '@' { Token::AtOpen } else { Token::DollarOpen };
        }

        if current == '}' {
            self.advance_position(1);
            self.brace_nesting_level -= 1;
            if self.brace_nesting_level <= 0 {
                self.brace_nesting_level = 0;
                self.context = Context::Text;
            }
            return Token::CloseBrace;
        }

        let two = match (current, next) {
            ('<', '=') => Some(Token::Le),
            ('>', '=') => Some(Token::Ge),
            ('=', '=') => Some(Token::Eq),
            ('!', '=') => Some(Token::Ne),
            _ => None,
        };
        if let Some(token) = two {
            self.advance_position(2);
            return token;
        }

        if self.context == Context::Expression {
            let single = match current {
                '(' => Some(Token::LParen),
                ')' => Some(Token::RParen),
                '+' => Some(Token::Plus),
                '-' => Some(Token::Minus),
                '*' => Some(Token::Multiply),
                '/' => Some(Token::Divide),
                '%' => Some(Token::Modulo),
                '^' => Some(Token::Power),
                ',' => Some(Token::Comma),
                '<' => Some(Token::Lt),
                '>' => Some(Token::Gt),
                _ => None,
            };
            if let Some(token) = single {
                self.advance_position(1);
                return token;
            }
        }

        if matches!(current, '"' | '\'') {
            return self.parse_string_literal(current);
        }

        if is_digit(current) || (current == '.' && is_digit(next)) {
            return self.parse_number();
        }

        if is_alpha(current) || current == '_' {
            if self.context == Context::Expression {
                return self.parse_identifier();
            }
            return Token::Text(self.parse_text_content());
        }

        let text = self.parse_text_content();
        if text.is_empty() { Token::Ends } else { Token::Text(text) }
    }
}
