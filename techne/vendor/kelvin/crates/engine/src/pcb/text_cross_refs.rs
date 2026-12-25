// Port of KiCad 10.0.8 pcbnew/board.cpp (BOARD::ConvertCrossReferencesToKIIDs, BOARD::ConvertKIIDsToCrossReferences).

use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::text_vars::footprint_resolve;

fn copy_escaped(chars: &[char], at: usize, out: &mut String) -> usize {
    out.extend(&chars[at..at + 3]);
    let mut i = at + 3;
    let mut depth = 1;
    while i < chars.len() && depth > 0 {
        match chars[i] {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        out.push(chars[i]);
        i += 1;
    }
    i - 1
}

fn is_escaped_expression(chars: &[char], at: usize) -> bool {
    chars[at] == '\\' && at + 2 < chars.len() && chars[at + 2] == '{' && matches!(chars[at + 1], '$' | '@')
}

fn convert(board: &Board, source: &str, resolve: impl Fn(&Board, &str, &str) -> Option<String>) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        if is_escaped_expression(&chars, i) {
            i = copy_escaped(&chars, i, &mut out) + 1;
            continue;
        }
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
            let mut token = String::new();
            let mut is_cross_ref = false;
            i += 2;
            while i < chars.len() {
                if chars[i] == '}' {
                    break;
                }
                if chars[i] == ':' {
                    is_cross_ref = true;
                }
                token.push(chars[i]);
                i += 1;
            }
            if is_cross_ref {
                let (reference, remainder) = token.split_once(':').unwrap_or((token.as_str(), ""));
                if let Some(converted) = resolve(board, reference, remainder) {
                    token = converted;
                }
            }
            out.push_str("${");
            out.push_str(&token);
            out.push('}');
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

pub fn convert_cross_references_to_kiids(board: &Board, source: &str) -> String {
    convert(board, source, |board, reference, remainder| {
        let footprint = board.footprints.iter().find(|footprint| footprint.reference().to_lowercase() == reference.to_lowercase())?;
        footprint_resolve(board, footprint, &mut remainder.to_string(), 0).then(|| format!("{}:{remainder}", footprint.uuid))
    })
}

pub fn convert_kiids_to_cross_references(board: &Board, source: &str) -> String {
    convert(board, source, |board, reference, remainder| {
        let id = Kiid::parse(reference)?;
        let footprint = board.footprints.iter().find(|footprint| footprint.uuid == id)?;
        Some(format!("{}:{remainder}", footprint.reference()))
    })
}
