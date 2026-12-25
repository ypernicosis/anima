// Port of KiCad 10.0.8 pcbnew/drc/rule_editor/drc_re_condition_group_panel.cpp and drc_re_condition_row_panel.cpp: a rule condition as rows of one test each, without the widgets.

use super::enums::ConstraintName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOperator {
    And,
    Or,
    AndNot,
    OrNot,
}

impl BoolOperator {
    pub const ALL: [BoolOperator; 4] = [BoolOperator::And, BoolOperator::Or, BoolOperator::AndNot, BoolOperator::OrNot];

    pub fn label(self) -> &'static str {
        match self {
            BoolOperator::And => "AND",
            BoolOperator::Or => "OR",
            BoolOperator::AndNot => "AND NOT",
            BoolOperator::OrNot => "OR NOT",
        }
    }

    fn joiner(self) -> &'static str {
        match self {
            BoolOperator::And => " && ",
            BoolOperator::Or => " || ",
            BoolOperator::AndNot => " && !",
            BoolOperator::OrNot => " || !",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectTarget {
    ObjectA,
    ObjectB,
}

impl ObjectTarget {
    pub const ALL: [ObjectTarget; 2] = [ObjectTarget::ObjectA, ObjectTarget::ObjectB];

    pub fn label(self) -> &'static str {
        match self {
            ObjectTarget::ObjectA => "Object A",
            ObjectTarget::ObjectB => "Object B",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionType {
    Any,
    Net,
    Netclass,
    WithinArea,
    Custom,
}

impl ConditionType {
    pub const ALL: [ConditionType; 5] = [ConditionType::Any, ConditionType::Net, ConditionType::Netclass, ConditionType::WithinArea, ConditionType::Custom];

    pub fn label(self) -> &'static str {
        match self {
            ConditionType::Any => "Any",
            ConditionType::Net => "Net",
            ConditionType::Netclass => "Netclass",
            ConditionType::WithinArea => "Within Area",
            ConditionType::Custom => "Custom Query",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionRow {
    pub op: BoolOperator,
    pub target: ObjectTarget,
    pub kind: ConditionType,
    pub value: String,
}

impl Default for ConditionRow {
    fn default() -> Self {
        ConditionRow { op: BoolOperator::And, target: ObjectTarget::ObjectA, kind: ConditionType::Any, value: String::new() }
    }
}

pub fn constraint_needs_two_objects(constraint_type: ConstraintName) -> bool {
    matches!(
        constraint_type,
        ConstraintName::MinimumClearance
            | ConstraintName::CreepageDistance
            | ConstraintName::CopperToHoleClearance
            | ConstraintName::PhysicalClearance
            | ConstraintName::HoleToHoleDistance
    )
}

pub fn parse_condition(condition_expr: &str) -> Vec<ConditionRow> {
    if condition_expr.is_empty() {
        return vec![parse_expression("", BoolOperator::And)];
    }
    match tokenize_condition(condition_expr) {
        Some(parts) => parts.into_iter().map(|(op, part)| parse_expression(&part, op)).collect(),
        None => vec![parse_expression(condition_expr, BoolOperator::And)],
    }
}

pub fn build_condition(rows: &[ConditionRow], show_object_selector: bool) -> String {
    let mut result = String::new();
    for row in rows {
        let row_expr = build_expression(row, show_object_selector);
        if row_expr.is_empty() {
            continue;
        }
        if !result.is_empty() {
            result.push_str(row.op.joiner());
        }
        result.push_str(&row_expr);
    }
    result
}

fn parse_expression(expr: &str, op: BoolOperator) -> ConditionRow {
    let mut row = ConditionRow { op, ..ConditionRow::default() };
    if expr.is_empty() {
        return row;
    }
    let rest = if let Some(rest) = expr.strip_prefix("A.") {
        rest
    } else if let Some(rest) = expr.strip_prefix("B.") {
        row.target = ObjectTarget::ObjectB;
        rest
    } else {
        expr
    };
    let matched = quoted_after(rest, &["NetName", "=="])
        .map(|value| (ConditionType::Net, value))
        .or_else(|| quoted_call(rest, &["hasNetclass"]).map(|value| (ConditionType::Netclass, value)))
        .or_else(|| quoted_after(rest, &["NetClass", "=="]).map(|value| (ConditionType::Netclass, value)))
        .or_else(|| quoted_call(rest, &["enclosedByArea", "intersectsArea"]).map(|value| (ConditionType::WithinArea, value)));
    match matched {
        Some((kind, value)) => {
            row.kind = kind;
            row.value = value.to_string();
        }
        None => {
            row.kind = ConditionType::Custom;
            row.value = expr.to_string();
        }
    }
    row
}

fn build_expression(row: &ConditionRow, show_object_selector: bool) -> String {
    let prefix = if show_object_selector && row.target == ObjectTarget::ObjectB { "B" } else { "A" };
    match row.kind {
        ConditionType::Net if !row.value.is_empty() => format!("{prefix}.NetName == '{}'", row.value),
        ConditionType::Netclass if !row.value.is_empty() => format!("{prefix}.hasNetclass('{}')", row.value),
        ConditionType::WithinArea if !row.value.is_empty() => format!("{prefix}.intersectsArea('{}')", row.value),
        ConditionType::Custom => row.value.clone(),
        _ => String::new(),
    }
}

fn skip_ws(text: &str) -> &str {
    text.trim_start_matches(|c: char| c.is_whitespace())
}

fn quoted_after<'a>(text: &'a str, tokens: &[&str; 2]) -> Option<&'a str> {
    let rest = text.strip_prefix(tokens[0])?;
    let rest = skip_ws(rest).strip_prefix(tokens[1])?;
    quoted(skip_ws(rest)).map(|(value, _)| value)
}

fn quoted_call<'a>(text: &'a str, names: &[&str]) -> Option<&'a str> {
    let rest = names.iter().find_map(|name| text.strip_prefix(name))?.strip_prefix('(')?;
    let (value, rest) = quoted(rest)?;
    rest.starts_with(')').then_some(value)
}

fn quoted(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('\'')?;
    let end = rest.find('\'')?;
    Some((&rest[..end], &rest[end + 1..]))
}

fn tokenize_condition(expr: &str) -> Option<Vec<(BoolOperator, String)>> {
    let mut parts = Vec::new();
    let mut remaining = expr;
    let mut next_op = BoolOperator::And;
    let mut first = true;

    loop {
        remaining = skip_ws(remaining);
        if remaining.is_empty() {
            break;
        }
        if !first {
            let (rest, negatable) = if let Some(rest) = remaining.strip_prefix("&&") {
                (rest, (BoolOperator::And, BoolOperator::AndNot))
            } else if let Some(rest) = remaining.strip_prefix("||") {
                (rest, (BoolOperator::Or, BoolOperator::OrNot))
            } else {
                return None;
            };
            remaining = skip_ws(rest);
            next_op = match remaining.strip_prefix('!') {
                Some(rest) => {
                    remaining = skip_ws(rest);
                    negatable.1
                }
                None => negatable.0,
            };
        }

        let bytes = remaining.as_bytes();
        let mut depth = 0i32;
        let mut in_quote = false;
        let mut end = 0;
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i];
            if c == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if c == b'\'' {
                in_quote = !in_quote;
                i += 1;
                continue;
            }
            if !in_quote {
                if c == b'(' {
                    depth += 1;
                }
                if c == b')' {
                    depth -= 1;
                }
                if depth == 0 && i + 1 < bytes.len() && (&bytes[i..i + 2] == b"&&" || &bytes[i..i + 2] == b"||") {
                    end = i;
                    break;
                }
            }
            i += 1;
        }
        if end == 0 {
            end = remaining.len();
        }
        parts.push((next_op, remaining[..end].trim().to_string()));
        remaining = &remaining[end..];
        first = false;
    }

    (!parts.is_empty()).then_some(parts)
}
