// Port of KiCad 10.0.8 common/text_eval/text_eval.lemon, with the parser tables that thirdparty/lemon/lemon.c generates from it.

use super::parser::{Doc, Node};
use super::tokenizer::{Token, Tokenizer};
use super::value::Op;
use crate::lemon::{Grammar, Tables};

#[derive(Default)]
pub(super) enum Minor {
    #[default]
    Empty,
    Token(Token),
    Node(Node),
    Doc(Doc),
    Args(Vec<Node>),
}

pub(super) fn major(token: &Token) -> u8 {
    match token {
        Token::Ends => 0,
        Token::Lt => 1,
        Token::Gt => 2,
        Token::Le => 3,
        Token::Ge => 4,
        Token::Eq => 5,
        Token::Ne => 6,
        Token::Plus => 7,
        Token::Minus => 8,
        Token::Multiply => 9,
        Token::Divide => 10,
        Token::Modulo => 11,
        Token::Power => 13,
        Token::Comma => 14,
        Token::Text(_) => 15,
        Token::AtOpen => 16,
        Token::CloseBrace => 17,
        Token::LParen => 18,
        Token::RParen => 19,
        Token::Number(_) => 20,
        Token::Str(_) => 21,
        Token::Identifier(_) => 22,
        Token::DollarOpen => 23,
    }
}

pub(super) struct Document<'e> {
    pub(super) tokenizer: Tokenizer<'e>,
    pub(super) document: Option<Doc>,
}

fn take(minor: &mut Minor) -> Minor {
    std::mem::take(minor)
}

fn node(minor: &mut Minor) -> Node {
    match take(minor) {
        Minor::Node(node) => node,
        _ => unreachable!("an expression symbol holds a node"),
    }
}

fn text(minor: &mut Minor) -> String {
    match take(minor) {
        Minor::Token(Token::Text(text) | Token::Str(text) | Token::Identifier(text)) => text,
        _ => unreachable!("the terminal holds its text"),
    }
}

fn binary(rhs: &mut [Minor], op: Op) -> Minor {
    Minor::Node(Node::BinOp(Box::new(node(&mut rhs[0])), op, Box::new(node(&mut rhs[2]))))
}

impl Grammar for Document<'_> {
    type Minor = Minor;

    const TABLES: Tables = Tables {
        action: &[92, 11, 10, 9, 8, 7, 6, 5, 4, 11, 10, 9, 8, 7, 6, 5, 4, 16, 17, 80, 22, 24, 38, 119, 120, 63, 91, 19, 3, 85, 81, 82, 34, 33, 11, 10, 9, 8, 7, 6, 5, 4, 16, 17, 23, 24, 38, 119, 120, 25, 35, 119, 120, 3, 89, 81, 82, 34, 33, 20, 24, 38, 119, 120, 107, 24, 38, 119, 120, 106, 24, 38, 119, 120, 26, 24, 38, 119, 120, 36, 119, 120, 27, 24, 38, 119, 120, 28, 24, 38, 119, 120, 29, 24, 38, 119, 120, 30, 24, 38, 119, 120, 31, 24, 38, 119, 120, 21, 24, 38, 119, 120, 111, 38, 119, 120, 110, 38, 119, 120, 109, 38, 119, 120, 93, 37, 119, 120, 95, 97, 15, 14, 13, 98, 5, 4, 2, 32, 1, 60, 12, 86, 18, 92, 92, 92, 92, 33],
        lookahead: &[34, 1, 2, 3, 4, 5, 6, 7, 8, 1, 2, 3, 4, 5, 6, 7, 8, 7, 8, 19, 28, 29, 30, 31, 32, 17, 24, 25, 18, 19, 20, 21, 22, 23, 1, 2, 3, 4, 5, 6, 7, 8, 7, 8, 28, 29, 30, 31, 32, 33, 30, 31, 32, 18, 17, 20, 21, 22, 23, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 28, 29, 30, 31, 32, 29, 30, 31, 32, 29, 30, 31, 32, 29, 30, 31, 32, 0, 30, 31, 32, 26, 27, 9, 10, 11, 31, 7, 8, 14, 22, 18, 15, 16, 19, 13, 34, 34, 34, 34, 23, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 24, 24, 24, 24, 24],
        shift_ofst: &[148, 10, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 124, 0, 8, 33, 33, 121, 122, 127, 127, 127, 127, 127, 127, 37, 115, 120, 129, 129, 129, 129],
        reduce_ofst: &[2, 16, -8, 31, 36, 41, 46, 54, 59, 64, 69, 74, 79, 83, 87, 91, 20, 49, 95, 102],
        default: &[94, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 124, 123, 108, 90, 105, 104, 103, 102, 101, 100, 90, 90, 90, 115, 114, 113, 112],
        rule_lhs: &[24, 25, 25, 26, 26, 26, 27, 28, 28, 28, 28, 28, 28, 28, 28, 28, 29, 29, 29, 29, 30, 30, 30, 30, 30, 30, 30, 30, 32, 32, 33, 33, 31],
        rule_nrhs: &[-1, 0, -2, -1, -1, -1, -3, -3, -3, -3, -3, -3, -3, -3, -3, -1, -3, -3, -3, -1, -3, -2, -2, -3, -1, -1, -1, -1, -3, -4, -1, -3, -3],
        max_shift: 38,
        min_shiftreduce: 57,
        max_shiftreduce: 89,
        accept_action: 91,
        min_reduce: 93,
    };

    fn reduce(&mut self, rule: usize, rhs: &mut [Minor]) -> Minor {
        match rule {
            0 => {
                if let Minor::Doc(doc) = take(&mut rhs[0]) {
                    self.document = Some(doc);
                }
                Minor::Empty
            }
            1 => Minor::Doc(Doc::default()),
            2 => {
                let item = node(&mut rhs[1]);
                let mut list = take(&mut rhs[0]);
                if let Minor::Doc(doc) = &mut list {
                    doc.nodes.push(item);
                }
                list
            }
            3 => Minor::Node(Node::Text(text(&mut rhs[0]))),
            5 => Minor::Node(Node::Calc(Box::new(node(&mut rhs[0])))),
            6 => Minor::Node(Node::Calc(Box::new(node(&mut rhs[1])))),
            7 => binary(rhs, Op::Lt),
            8 => binary(rhs, Op::Gt),
            9 => binary(rhs, Op::Le),
            10 => binary(rhs, Op::Ge),
            11 => binary(rhs, Op::Eq),
            12 => binary(rhs, Op::Ne),
            13 => binary(rhs, Op::Add),
            14 => binary(rhs, Op::Sub),
            16 => binary(rhs, Op::Mul),
            17 => binary(rhs, Op::Div),
            18 => binary(rhs, Op::Mod),
            20 => binary(rhs, Op::Pow),
            21 => Minor::Node(Node::BinOp(Box::new(Node::Number(0.0)), Op::Sub, Box::new(node(&mut rhs[1])))),
            22 => take(&mut rhs[1]),
            23 => take(&mut rhs[1]),
            24 => match take(&mut rhs[0]) {
                Minor::Token(Token::Number(value)) => Minor::Node(Node::Number(value)),
                _ => unreachable!("NUMBER holds its value"),
            },
            25 => Minor::Node(Node::Str(text(&mut rhs[0]))),
            28 => Minor::Node(Node::Function(text(&mut rhs[0]), Vec::new())),
            29 => match take(&mut rhs[2]) {
                Minor::Args(args) => Minor::Node(Node::Function(text(&mut rhs[0]), args)),
                _ => unreachable!("arg_list holds its arguments"),
            },
            30 => Minor::Args(vec![node(&mut rhs[0])]),
            31 => {
                let argument = node(&mut rhs[2]);
                let mut list = take(&mut rhs[0]);
                if let Minor::Args(args) = &mut list {
                    args.push(argument);
                }
                list
            }
            32 => Minor::Node(Node::Var(text(&mut rhs[1]))),
            _ => take(&mut rhs[0]),
        }
    }

    fn syntax_error(&mut self) {
        self.tokenizer.errors.push("Syntax error in calculation expression".to_string());
    }

    fn parse_failed(&mut self) {
        self.tokenizer.errors.push("Parser failed to parse input".to_string());
    }
}
