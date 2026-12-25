// Port of KiCad 10.0.8 common/libeval_compiler/grammar.lemon, with the parser tables that thirdparty/lemon/lemon.c generates from it.

use super::{CompilationStage, Compiler, TR_ARG_LIST, TR_IDENTIFIER, TR_NULL, TR_NUMBER, TR_STRING, TR_STRUCT_REF, TR_UNIT, Tok, Token};
use crate::lemon::{Grammar, Tables};
use crate::libeval::vm::{
    EnvFamily, TR_OP_ADD, TR_OP_BOOL_AND, TR_OP_BOOL_NOT, TR_OP_BOOL_OR, TR_OP_DIV, TR_OP_EQUAL, TR_OP_FUNC_CALL, TR_OP_GREATER,
    TR_OP_GREATER_EQUAL, TR_OP_LESS, TR_OP_LESS_EQUAL, TR_OP_MUL, TR_OP_NOT_EQUAL, TR_OP_SUB,
};

#[derive(Default)]
pub enum Minor {
    #[default]
    Empty,
    Token(Token),
    Node(usize),
}

pub(super) fn major(tok: Tok) -> u8 {
    match tok {
        Tok::Identifier => 1,
        Tok::Semcol => 3,
        Tok::Comma => 4,
        Tok::BoolAnd => 5,
        Tok::BoolOr => 6,
        Tok::LessThan => 8,
        Tok::GreaterThan => 9,
        Tok::LessEqual => 10,
        Tok::GreaterEqual => 11,
        Tok::Equal => 12,
        Tok::NotEqual => 13,
        Tok::BoolNot => 14,
        Tok::Plus => 15,
        Tok::Minus => 16,
        Tok::Divide => 17,
        Tok::Mult => 18,
        Tok::StructRef => 19,
        Tok::Unit => 20,
        Tok::Ends => 21,
        Tok::Value => 22,
        Tok::Str => 23,
        Tok::ParenL => 24,
        Tok::ParenR => 25,
    }
}

fn token(minor: &mut Minor) -> Token {
    match std::mem::take(minor) {
        Minor::Token(token) => token,
        _ => unreachable!("a terminal holds its token"),
    }
}

fn node(minor: &mut Minor) -> usize {
    match std::mem::take(minor) {
        Minor::Node(node) => node,
        _ => unreachable!("nt holds a node"),
    }
}

impl<F: EnvFamily> Compiler<F> {
    fn token_node(&mut self, op: i32, token: Token) -> usize {
        self.new_node(op, token.text, 0.0, token.idx)
    }

    fn binary(&mut self, op: i32, rhs: &mut [Minor]) -> Minor {
        let left = node(&mut rhs[0]);
        let right = node(&mut rhs[2]);
        Minor::Node(self.new_op(op, Some(left), Some(right)))
    }

    fn func_call(&mut self, name: Token, args: Option<usize>) -> Minor {
        let call = self.new_node(TR_OP_FUNC_CALL, None, 0.0, 0);
        let callee = self.token_node(TR_IDENTIFIER, name);
        let args = match args {
            Some(args) => args,
            None => self.new_node(TR_NULL, None, 0.0, 0),
        };
        self.nodes[call].leaf = [Some(callee), Some(args)];
        Minor::Node(call)
    }
}

impl<F: EnvFamily> Grammar for Compiler<F> {
    type Minor = Minor;

    const TABLES: Tables = Tables {
        action: &[23, 82, 1, 1, 20, 14, 13, 22, 19, 18, 17, 16, 8, 15, 21, 12, 11, 9, 10, 7, 34, 35, 20, 14, 13, 74, 19, 18, 17, 16, 8, 15, 33, 12, 11, 9, 10, 7, 105, 26, 20, 14, 13, 75, 19, 18, 17, 16, 8, 15, 39, 12, 11, 9, 10, 7, 40, 52, 14, 13, 36, 19, 18, 17, 16, 8, 15, 37, 12, 11, 9, 10, 7, 13, 27, 19, 18, 17, 16, 8, 15, 25, 12, 11, 9, 10, 7, 81, 81, 81, 81, 81, 81, 81, 12, 11, 9, 10, 7, 19, 18, 17, 16, 8, 15, 7, 12, 11, 9, 10, 7, 109, 41, 12, 11, 9, 10, 7, 9, 10, 7, 23, 28, 29, 111, 6, 5, 4, 41, 30, 31, 32, 80, 42, 55, 3, 24, 2, 54, 83, 83, 6, 5, 4, 41, 83, 83, 83, 80, 42, 55, 3, 83, 83, 83, 83, 83, 6, 5, 4, 41, 83, 83, 83, 83, 42, 55, 3, 76, 83, 83, 83, 83, 6, 5, 4, 83, 83, 83, 83, 83, 42, 55, 3],
        lookahead: &[26, 27, 28, 29, 4, 5, 6, 26, 8, 9, 10, 11, 12, 13, 26, 15, 16, 17, 18, 19, 26, 26, 4, 5, 6, 25, 8, 9, 10, 11, 12, 13, 26, 15, 16, 17, 18, 19, 26, 26, 4, 5, 6, 25, 8, 9, 10, 11, 12, 13, 26, 15, 16, 17, 18, 19, 26, 21, 5, 6, 26, 8, 9, 10, 11, 12, 13, 26, 15, 16, 17, 18, 19, 6, 26, 8, 9, 10, 11, 12, 13, 26, 15, 16, 17, 18, 19, 8, 9, 10, 11, 12, 13, 19, 15, 16, 17, 18, 19, 8, 9, 10, 11, 12, 13, 19, 15, 16, 17, 18, 19, 0, 1, 15, 16, 17, 18, 19, 17, 18, 19, 26, 26, 26, 29, 14, 15, 16, 1, 26, 26, 26, 21, 22, 23, 24, 26, 24, 20, 30, 30, 14, 15, 16, 1, 30, 30, 30, 21, 22, 23, 24, 30, 30, 30, 30, 30, 14, 15, 16, 1, 30, 30, 30, 30, 22, 23, 24, 25, 30, 30, 30, 30, 14, 15, 16, 30, 30, 30, 30, 30, 22, 23, 24, 30, 30, 30, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26],
        shift_ofst: &[127, 111, 143, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 159, 0, 18, 36, 53, 67, 79, 91, 79, 79, 79, 79, 79, 98, 101, 101, 101, 101, 74, 86, 86, 113, 118],
        reduce_ofst: &[-26, 95, -19, -12, -6, -5, 6, 12, 13, 24, 30, 34, 41, 48, 55, 96, 97, 103, 104, 105, 110],
        default: &[81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 89, 95, 104, 96, 94, 93, 92, 91, 90, 97, 100, 99, 101, 98, 105, 103, 102, 88, 85],
        rule_lhs: &[29, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 27, 28, 28, 29],
        rule_nrhs: &[-2, -1, -2, -1, -1, -3, -3, -3, -3, -3, -3, -3, -3, -2, -3, -2, -2, -3, -3, -3, -3, -3, -3, -4, -3, -1, -1, -2, -1],
        max_shift: 42,
        min_shiftreduce: 52,
        max_shiftreduce: 80,
        accept_action: 82,
        min_reduce: 84,
    };

    fn reduce(&mut self, rule: usize, rhs: &mut [Minor]) -> Minor {
        match rule {
            0 => {
                self.tree = Some(node(&mut rhs[0]));
                Minor::Empty
            }
            1 => {
                let value = token(&mut rhs[0]);
                Minor::Node(self.token_node(TR_NUMBER, value))
            }
            2 => {
                let value = token(&mut rhs[0]);
                let unit = token(&mut rhs[1]);
                let number = self.token_node(TR_NUMBER, value);
                let unit = self.token_node(TR_UNIT, unit);
                self.nodes[number].leaf[0] = Some(unit);
                Minor::Node(number)
            }
            3 => {
                let text = token(&mut rhs[0]);
                Minor::Node(self.token_node(TR_STRING, text))
            }
            4 => {
                let name = token(&mut rhs[0]);
                Minor::Node(self.token_node(TR_IDENTIFIER, name))
            }
            5 => self.binary(TR_ARG_LIST, rhs),
            6 => self.binary(TR_OP_LESS, rhs),
            7 => self.binary(TR_OP_GREATER, rhs),
            8 => self.binary(TR_OP_LESS_EQUAL, rhs),
            9 => self.binary(TR_OP_GREATER_EQUAL, rhs),
            10 => self.binary(TR_OP_NOT_EQUAL, rhs),
            11 => self.binary(TR_OP_BOOL_AND, rhs),
            12 => self.binary(TR_OP_BOOL_OR, rhs),
            13 => {
                let operand = node(&mut rhs[1]);
                Minor::Node(self.new_op(TR_OP_BOOL_NOT, Some(operand), None))
            }
            14 => self.binary(TR_OP_ADD, rhs),
            15 => {
                let operand = node(&mut rhs[1]);
                Minor::Node(self.copy_node(operand))
            }
            16 => {
                let operand = node(&mut rhs[1]);
                let sub = self.new_node(TR_OP_SUB, None, 0.0, 0);
                let zero = self.new_node(TR_NUMBER, None, 0.0, 0);
                self.nodes[sub].leaf = [Some(zero), Some(operand)];
                Minor::Node(sub)
            }
            17 => self.binary(TR_OP_SUB, rhs),
            18 => self.binary(TR_OP_MUL, rhs),
            19 => self.binary(TR_OP_DIV, rhs),
            20 => self.binary(TR_OP_EQUAL, rhs),
            21 => self.binary(TR_STRUCT_REF, rhs),
            22 => {
                let inner = node(&mut rhs[1]);
                Minor::Node(self.copy_node(inner))
            }
            23 => {
                let name = token(&mut rhs[0]);
                let args = node(&mut rhs[2]);
                self.func_call(name, Some(args))
            }
            24 => {
                let name = token(&mut rhs[0]);
                self.func_call(name, None)
            }
            _ => Minor::Empty,
        }
    }

    fn syntax_error(&mut self) {
        self.report_error(CompilationStage::Parse, "Syntax error", None);
    }

    fn accept(&mut self) {
        self.parse_finished = true;
    }
}
