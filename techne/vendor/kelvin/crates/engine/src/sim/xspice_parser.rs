// Port of KiCad 10.0.8 eeschema/sim/sim_xspice_parser.h.

use super::peg::{Matched, Node, ParseError, Peg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    NodeName,
    SquareBracketO,
    SquareBracketC,
    InvertionDigital,
    PortModifierDigital,
    PortModifiersSingle,
    PortModifiersDifferential,
}

type P<'a> = Peg<'a, Rule>;

fn seq(p: &mut P, rule: impl FnOnce(&mut P) -> Matched) -> Matched {
    p.attempt(rule)
}

fn node_name(p: &mut P) -> Matched {
    p.node(Rule::NodeName, |p| p.one(b"?"))
}

fn square_bracket_o(p: &mut P) -> Matched {
    p.node(Rule::SquareBracketO, |p| p.one(b"["))
}

fn square_bracket_c(p: &mut P) -> Matched {
    p.node(Rule::SquareBracketC, |p| p.one(b"]"))
}

fn sep(p: &mut P) -> Matched {
    p.opt(|p| p.plus(|p| Ok(p.space()? || p.one(b"()")?)))
}

fn invertion_separated(p: &mut P) -> Matched {
    seq(p, |p| Ok(sep(p)? && p.node(Rule::InvertionDigital, |p| p.one(b"~"))? && sep(p)?))
}

fn port_inversion_double(p: &mut P) -> Matched {
    seq(p, |p| {
        if !invertion_separated(p)? {
            return Ok(false);
        }
        p.must(|p| p.not_at(invertion_separated), "'~~' is not supported.")
    })
}

fn port_inversion_vector(p: &mut P) -> Matched {
    seq(p, |p| {
        if !port_inversion_double(p)? {
            return Ok(false);
        }
        p.must(|p| p.not_at(|p| p.one(b"[")), "'~[' not supported.")
    })
}

fn port_inversion(p: &mut P) -> Matched {
    seq(p, |p| {
        if !port_inversion_vector(p)? {
            return Ok(false);
        }
        p.must(|p| p.not_at(|p| p.one(b"%")), "'~ %%d' not supported, consider changing to '%%d ~'.")
    })
}

fn single_names(p: &mut P) -> Matched {
    Ok(p.istring("vnam")? || p.string("v")? || p.istring("i")? || p.istring("g")? || p.istring("h")? || p.istring("d")?)
}

fn differential_names(p: &mut P) -> Matched {
    Ok(p.istring("vd")? || p.istring("id")? || p.istring("gd")? || p.istring("hd")?)
}

fn port_modifier_digital(p: &mut P) -> Matched {
    p.node(Rule::PortModifierDigital, |p| Ok(p.one(b"%")? && sep(p)? && p.istring("d")?))
}

fn port_modifiers_single(p: &mut P) -> Matched {
    p.node(Rule::PortModifiersSingle, |p| Ok(p.one(b"%")? && sep(p)? && single_names(p)?))
}

fn port_modifiers_differential(p: &mut P) -> Matched {
    p.node(Rule::PortModifiersDifferential, |p| Ok(p.one(b"%")? && sep(p)? && differential_names(p)?))
}

fn valid_port_types(p: &mut P) -> Matched {
    p.until(|p| {
        seq(p, |p| {
            if !p.one(b"%")? {
                return Ok(false);
            }
            sep(p)?;
            p.must(
                |p| Ok(p.attempt(differential_names)? || p.attempt(single_names)? || p.istring("d")?),
                "Port type is invalid. '%%' needs to be followed by a valid name.",
            )
        })
    })
}

fn node_name_separated(p: &mut P) -> Matched {
    seq(p, |p| Ok(sep(p)? && node_name(p)? && sep(p)?))
}

fn node_digital(p: &mut P) -> Matched {
    seq(p, |p| Ok(sep(p)? && p.opt(port_modifier_digital)? && p.opt(port_inversion)? && p.rep_min(1, node_name_separated)?))
}

fn node_single(p: &mut P) -> Matched {
    seq(p, |p| {
        sep(p)?;
        if !port_modifiers_single(p)? {
            return Ok(false);
        }
        sep(p)?;
        p.must(|p| p.rep_min(1, node_name_separated), "Port type is invalid. '%%' needs to be followed by a valid name and a '?'.")
    })
}

fn node_differential(p: &mut P) -> Matched {
    seq(p, |p| {
        sep(p)?;
        if !port_modifiers_differential(p)? {
            return Ok(false);
        }
        sep(p)?;
        p.must(
            |p| p.rep_min(2, node_name_separated),
            "Differential ports need two nodes, and '~' is not supported for those nodes. Also check if port modifier name is valid.",
        )
    })
}

fn node_sequence(p: &mut P) -> Matched {
    Ok(p.attempt(node_differential)? || p.attempt(node_digital)? || p.attempt(node_single)?)
}

fn vector_pattern(p: &mut P) -> Matched {
    seq(p, |p| {
        if !square_bracket_o(p)? {
            return Ok(false);
        }
        p.must(|p| p.until_with(square_bracket_c, node_sequence), "Vectors [ must be closed ] and not nested.")
    })
}

fn vector_expr(p: &mut P) -> Matched {
    seq(p, |p| {
        Ok(p.opt(port_modifier_digital)?
            && p.opt(port_modifiers_differential)?
            && p.opt(port_modifiers_single)?
            && sep(p)?
            && vector_pattern(p)?)
    })
}

pub fn parse_node_sequence(input: &str) -> Result<Vec<Node<Rule>>, ParseError> {
    let mut p = Peg::new(input, "Sim.NodesFormat field");
    p.at(|p| p.star(valid_port_types))?;
    sep(&mut p)?;
    p.must(|p| p.plus(|p| Ok(p.attempt(vector_expr)? || p.attempt(node_sequence)?)), "Expected at least one '?', are all modifiers and vectors correct?")?;
    p.must(|p| p.not_at(square_bracket_c), "Vector is either empty, open or nested.")?;
    Ok(p.into_nodes())
}
