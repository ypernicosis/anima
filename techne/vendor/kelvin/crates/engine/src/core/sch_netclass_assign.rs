// Port of KiCad 10.0.8 eeschema/tools/sch_editor_control.cpp (AssignNetclass, getNetNamePattern), common/dialogs/dialog_assign_netclass.cpp
// (GetNetclassPatternForSet, onPatternText), and eeschema/schematic.cpp (GetNetClassAssignmentCandidates).

use crate::core::ReadScope;
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::sch::connectivity::connection::{parse_bus_group, parse_bus_vector};
use crate::sch::connectivity::design::Design as Resolver;
use crate::sch::connectivity::graph::{ConnectionGraph, Priority};
use crate::sch::connectivity::items::ItemId;
use crate::sch::connectivity::netclass::{DEFAULT, Matcher};
use crate::sch::lib_symbol::str_num_cmp_ignore_case;
use crate::sch::screen::SchItem;

use super::args::{ArgDef, ArgKind, Args};
use super::queries::QueryDef;
use super::sch_connection::{Node, recalculate, resolve, sheet_of};
use super::{CommandError, Engine};

pub(super) const NETCLASS_ASSIGNMENT: QueryDef = QueryDef {
    name: "schematic.netclass_assignment",
    effects: &[],
    scope: ReadScope::Schematic,
    title: "Assign Netclass",
    description: "Returns the data of KiCad's Assign Netclass dialog. With ids (the selection: wires, buses, labels, junctions, \
                  symbol pins, and sheet pins of one sheet) it returns the net name patterns of the selection and the pattern \
                  that the dialog proposes for them; it refuses a selection with no connection and a selection with a net that \
                  has no label or power pin. It always returns the netclasses that the project offers (Default first), \
                  the nets that a netclass may be assigned to (candidates), and those that match the pattern (the given \
                  pattern, else the proposed one). The command netclass.assign makes the assignment.",
    args: &[
        ArgDef::new("ids", ArgKind::Ids, "Uuids of wires, buses, labels, junctions, symbol pins and sheet pins of one sheet. Omitted: no proposed pattern; the netclasses and candidate nets are still returned."),
        ArgDef::new("page", ArgKind::Text, "Page number or sheet path (/uuid/uuid) of the sheet, when several sheets use the document's file. Omitted: the first sheet path."),
        ArgDef::new("pattern", ArgKind::Text, "Pattern to match against the net names, e.g. \"/DATA*\". Omitted: the proposed pattern of ids."),
    ],
    run: netclass_assignment,
};

fn netclass_assignment(engine: &Engine, args: &Args) -> Result<Value, CommandError> {
    let design = engine.design();
    let schematic = design.schematic();
    let resolver = Resolver::new(schematic, Vec::new(), design.text_vars.clone());
    let graph = recalculate(design, &resolver);
    let mut proposed = String::new();
    let mut patterns = BTreeSet::new();
    if let Some(ids) = args.opt_ids("ids").filter(|ids| !ids.is_empty()) {
        let (doc, selection) = resolve(design, ids)?;
        let super::design::DocId::Screen(screen_index) = doc else { unreachable!("resolve returns a screen") };
        let sheet = sheet_of(design, screen_index, args.opt_text("page"))?;
        let mut connected = false;
        for node in selection {
            let Some(id) = graph_id(&graph, design.screen(doc), screen_index, node) else { continue };
            let Some(conn) = graph.connection(id, sheet) else { continue };
            connected = true;
            let Some(pattern) = net_name_pattern(&graph, conn) else {
                return Err(CommandError::Refused("All selected nets must be labeled to assign a netclass.".to_string()));
            };
            patterns.insert(pattern);
        }
        if !connected {
            return Err(CommandError::Refused("No nets selected.".to_string()));
        }
        proposed = pattern_for_set(&patterns);
    }
    Ok(assignment_answer(engine, args, patterns, proposed, candidates(&graph)))
}

pub(super) fn assignment_answer(engine: &Engine, args: &Args, patterns: BTreeSet<String>, proposed: String, candidates: BTreeSet<String>) -> Value {
    let pattern = args.opt_text("pattern").map(str::to_string).unwrap_or(proposed.clone());
    let matching: Vec<&String> = if pattern.is_empty() {
        Vec::new()
    } else {
        let matcher = Matcher::new(&pattern);
        candidates.iter().filter(|net| matcher.starts_with(net, &net.chars().collect::<Vec<_>>())).collect()
    };
    let mut netclasses = vec![DEFAULT.to_string()];
    if let Some(project) = engine.project.as_ref() {
        let mut named: Vec<String> =
            project.file.net_settings().classes.into_iter().map(|class| class.name).filter(|name| name != DEFAULT).collect();
        named.sort();
        netclasses.extend(named);
    }
    json!({ "patterns": patterns, "pattern": proposed, "netclasses": netclasses, "candidates": candidates, "matching": matching })
}

pub(super) fn graph_id(graph: &ConnectionGraph, screen: &crate::sch::screen::Screen, screen_index: usize, node: Node) -> Option<ItemId> {
    let first = |index: usize| graph.table.first[screen_index][index];
    match node {
        Node::Item(index) if matches!(screen.items[index], SchItem::Symbol(_) | SchItem::Sheet(_)) => None,
        Node::Item(index) => first(index),
        Node::Pin(index, pin) | Node::SheetPin(index, pin) => first(index).map(|id| id + pin),
    }
}

fn net_name_pattern(graph: &ConnectionGraph, conn: usize) -> Option<String> {
    let name = graph.conns.name(conn, false);
    if graph.conns.is_bus(conn) {
        if let Some((prefix, _)) = parse_bus_vector(name) {
            return Some(format!("{prefix}*"));
        }
        if let Some((prefix, _)) = parse_bus_group(name) {
            return Some(format!("{prefix}.*"));
        }
    } else {
        let driver = graph.conns.get(conn).driver;
        if driver.is_none() || graph.driver_priority(driver) < Priority::SheetPin {
            return None;
        }
    }
    Some(name.to_string())
}

fn candidates(graph: &ConnectionGraph) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for ((name, _), subgraphs) in graph.net_map.iter() {
        let first = &graph.subgraphs[subgraphs[0]];
        let driver_connection = first.driver_connection.expect("a net map subgraph has a driver connection");
        if !graph.conns.is_bus(driver_connection) && graph.driver_priority(first.driver) >= Priority::Pin {
            names.insert(name.clone());
        }
    }
    names
}

fn upgrade_glob_star_to_regex(pattern: &str) -> String {
    let mut result = String::new();
    let mut previous = None;
    for c in pattern.chars() {
        if c == '*' && previous != Some('.') {
            result.push_str(".*");
        } else {
            result.push(c);
        }
        previous = Some(c);
    }
    result
}

fn common_prefix(set: &[String]) -> String {
    let Some(first) = set.first() else { return String::new() };
    let mut prefix: Vec<char> = first.chars().collect();
    for text in set {
        let matched = prefix.iter().zip(text.chars()).take_while(|(a, b)| **a == *b).count();
        prefix.truncate(matched);
        if prefix.is_empty() {
            break;
        }
    }
    prefix.into_iter().collect()
}

pub(super) fn pattern_for_set(net_names: &BTreeSet<String>) -> String {
    if net_names.len() <= 1 {
        return net_names.iter().next().cloned().unwrap_or_default();
    }
    let mut names: Vec<String> = net_names.iter().map(|name| upgrade_glob_star_to_regex(name)).collect();
    names.sort_by(|a, b| str_num_cmp_ignore_case(a, b));
    let prefix = common_prefix(&names);
    if !prefix.is_empty() && prefix != "/" {
        let tails: Vec<String> = names.iter().map(|name| name.chars().skip(prefix.chars().count()).collect()).collect();
        return format!("{prefix}({})", tails.join("|"));
    }
    names.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn the_proposed_pattern_joins_the_nets_under_their_common_prefix() {
        assert_eq!(pattern_for_set(&set(&["VCC"])), "VCC");
        assert_eq!(pattern_for_set(&set(&["D1", "D0", "D10"])), "D(0|1|10)");
        assert_eq!(pattern_for_set(&set(&["/a", "/b"])), "/a|/b");
        assert_eq!(pattern_for_set(&set(&["A*", "B"])), "A.*|B");
        assert_eq!(pattern_for_set(&set(&["D.*", "D5"])), "D(.*|5)");
    }
}
