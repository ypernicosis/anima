// Port of KiCad 10.0.8 include/text_eval/text_eval_parser.h (the NODE and DOC types).

use super::value::Op;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Text(String),
    Calc(Box<Node>),
    Var(String),
    Number(f64),
    Str(String),
    BinOp(Box<Node>, Op, Box<Node>),
    Function(String, Vec<Node>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub nodes: Vec<Node>,
}

impl Drop for Node {
    fn drop(&mut self) {
        let Node::BinOp(left, _, _) = self else { return };
        let mut next = std::mem::replace(left.as_mut(), Node::Number(0.0));
        while let Node::BinOp(left, _, _) = &mut next {
            next = std::mem::replace(left.as_mut(), Node::Number(0.0));
        }
    }
}
