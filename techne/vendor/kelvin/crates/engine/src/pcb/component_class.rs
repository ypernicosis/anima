// Port of KiCad 10.0.8 common/project/component_class_settings.cpp and pcbnew/component_classes/
// component_class_manager.cpp (assignment data, its rule source, the sheet classes, and the names of effective
// classes), pcbnew/component_classes/component_class_assignment_rule.cpp (Matches).

use std::collections::BTreeSet;

use serde_json::Value;

use crate::libeval::drc_rule::{ComponentClassAssignmentRule, Reporter, Severity};
use crate::libeval::drc_rules_parser::DrcRulesParser;
use crate::project::project_file::ProjectFile;
use crate::sch::connectivity::graph::wx_cmp;

use super::expr::item::ItemId;
use super::expr::{evaluate_for, ExprBoard, PcbExpr, PcbExprHost};
use super::footprint::Footprint;
use super::shared::Shared;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionType {
    Reference,
    Footprint,
    Side,
    Rotation,
    FootprintField,
    Custom,
    SheetName,
}

impl ConditionType {
    fn from_name(name: &str) -> ConditionType {
        ConditionType::from_known_name(name).unwrap_or(ConditionType::Reference)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub ty: ConditionType,
    pub primary: String,
    pub secondary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentClassAssignment {
    pub component_class: String,
    pub match_all: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentClassSettings {
    pub enable_sheet_component_classes: bool,
    pub assignments: Vec<ComponentClassAssignment>,
}

impl ComponentClassSettings {
    pub fn load(project: Option<&ProjectFile>) -> ComponentClassSettings {
        let mut settings = ComponentClassSettings::default();
        let Some(json) = project.and_then(|p| p.get("component_class_settings")) else { return settings };
        if let Some(enabled) = json.get("sheet_component_classes").and_then(|s| s.get("enabled")) {
            settings.enable_sheet_component_classes = enabled.as_bool().unwrap_or(false);
        }
        if let Some(Value::Array(entries)) = json.get("assignments") {
            settings.assignments = entries.iter().map(load_assignment).collect();
        }
        settings
    }

    pub fn custom_conditions(&self) -> Vec<String> {
        self.assignments.iter().flat_map(|assignment| &assignment.conditions).filter(|condition| condition.ty == ConditionType::Custom).map(|condition| condition.primary.clone()).collect()
    }

    pub fn all_assignments(&self, footprints: &[Shared<Footprint>]) -> Vec<ComponentClassAssignment> {
        let mut all = self.assignments.clone();
        if self.enable_sheet_component_classes {
            let sheet_names: BTreeSet<&str> = footprints.iter().map(|fp| fp.sheetname.as_str()).collect();
            for sheet_name in sheet_names {
                if sheet_name.is_empty() || sheet_name == "/" {
                    continue;
                }
                let sheet_name = sheet_name.replace(['"', '\''], "");
                all.push(ComponentClassAssignment {
                    component_class: sheet_name.clone(),
                    match_all: true,
                    conditions: vec![Condition { ty: ConditionType::SheetName, primary: sheet_name, secondary: String::new() }],
                });
            }
        }
        all
    }
}

fn load_assignment(json: &Value) -> ComponentClassAssignment {
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_string();
    let mut conditions = Vec::new();
    if let Some(Value::Object(entries)) = json.get("conditions") {
        let mut keys: Vec<&String> = entries.keys().collect();
        keys.sort();
        for key in keys {
            let data = &entries[key];
            let type_name = key.split('-').next().unwrap_or_default();
            conditions.push(Condition {
                ty: ConditionType::from_name(type_name),
                primary: text(data.get("primary")),
                secondary: text(data.get("secondary")),
            });
        }
    }
    ComponentClassAssignment {
        component_class: text(json.get("component_class")),
        match_all: json.get("conditions_operator").and_then(Value::as_str) == Some("ALL"),
        conditions,
    }
}

fn wx_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n', '\x0b', '\x0c'])
}

pub fn wx_split(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut previous = '\0';
    for ch in text.chars() {
        if ch == separator {
            if previous == '\\' {
                current.pop();
                current.push(separator);
            } else {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
        previous = ch;
    }
    if !text.is_empty() {
        parts.push(current);
    }
    parts
}

impl ConditionType {
    pub const ALL: [ConditionType; 7] = [
        ConditionType::Reference,
        ConditionType::Footprint,
        ConditionType::Side,
        ConditionType::Rotation,
        ConditionType::FootprintField,
        ConditionType::Custom,
        ConditionType::SheetName,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ConditionType::Reference => "REFERENCE",
            ConditionType::Footprint => "FOOTPRINT",
            ConditionType::Side => "SIDE",
            ConditionType::Rotation => "ROTATION",
            ConditionType::FootprintField => "FOOTPRINT_FIELD",
            ConditionType::Custom => "CUSTOM",
            ConditionType::SheetName => "SHEET_NAME",
        }
    }

    pub fn from_known_name(name: &str) -> Option<ConditionType> {
        ConditionType::ALL.into_iter().find(|ty| ty.name() == name)
    }
}

impl ComponentClassAssignment {
    pub fn save(&self) -> Value {
        let mut conditions = serde_json::Map::new();
        for condition in &self.conditions {
            let mut data = serde_json::Map::new();
            if !condition.primary.is_empty() {
                data.insert("primary".into(), Value::String(condition.primary.clone()));
            }
            if !condition.secondary.is_empty() {
                data.insert("secondary".into(), Value::String(condition.secondary.clone()));
            }
            let name = condition.ty.name();
            let mut unique = name.to_string();
            let mut suffix = 1;
            while conditions.contains_key(&unique) {
                unique = format!("{name}-{suffix}");
                suffix += 1;
            }
            conditions.insert(unique, if data.is_empty() { Value::Null } else { Value::Object(data) });
        }
        serde_json::json!({
            "component_class": self.component_class,
            "conditions_operator": if self.match_all { "ALL" } else { "ANY" },
            "conditions": if conditions.is_empty() { Value::Null } else { Value::Object(conditions) },
        })
    }

    pub fn compiles(&self) -> bool {
        compile_assignment_rule(self).is_some()
    }

    pub fn assignment_in_drc_language(&self) -> String {
        if self.component_class.is_empty() {
            return String::new();
        }
        let unconditional = format!("(version 1) (assign_component_class \"{}\")", self.component_class);
        let expressions: Vec<String> = self.conditions.iter().filter_map(condition_expression).collect();
        if expressions.is_empty() {
            return unconditional;
        }
        let operator = if self.match_all { " && " } else { " || " };
        format!(
            "(version 1) (assign_component_class \"{}\" (condition \"{}\" ) )",
            self.component_class,
            expressions.join(operator)
        )
    }
}

fn condition_expression(condition: &Condition) -> Option<String> {
    let primary = &condition.primary;
    let expression = match condition.ty {
        ConditionType::Reference => {
            let refs = wx_split(wx_trim(primary), ',');
            if refs.is_empty() {
                return None;
            }
            let refs: Vec<String> = refs.iter().map(|r| format!("A.Reference == '{r}'")).collect();
            format!("( {} )", refs.join(" || "))
        }
        ConditionType::Footprint => {
            let footprint = wx_trim(primary);
            if footprint.is_empty() {
                return None;
            }
            format!("( A.Library_Link == '{footprint}' )")
        }
        ConditionType::Side => {
            if primary == "Any" {
                return None;
            }
            format!("( A.Layer == '{}' )", if primary == "Front" { "F.Cu" } else { "B.Cu" })
        }
        ConditionType::Rotation => {
            let rotation = wx_trim(primary);
            if rotation.is_empty() || rotation == "Any" || rotation.parse::<i32>().is_err() {
                return None;
            }
            format!("( A.Orientation == {rotation} deg )")
        }
        ConditionType::FootprintField => {
            let (name, value) = (wx_trim(primary), wx_trim(&condition.secondary));
            if name.is_empty() || value.is_empty() {
                return None;
            }
            format!("( A.getField('{name}') == '{value}' )")
        }
        ConditionType::Custom => {
            let custom = wx_trim(primary);
            if custom.is_empty() {
                return None;
            }
            format!("( {custom} )")
        }
        ConditionType::SheetName => {
            let sheet = wx_trim(primary);
            if sheet.is_empty() {
                return None;
            }
            format!("( A.memberOfSheet('{sheet}') )")
        }
    };
    Some(expression)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentClass {
    constituents: Vec<String>,
}

impl ComponentClass {
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> ComponentClass {
        let mut constituents: Vec<String> = names.into_iter().collect::<BTreeSet<_>>().into_iter().map(String::from).collect();
        constituents.sort_by(|a, b| wx_cmp(a, b));
        ComponentClass { constituents }
    }

    pub fn constituents(&self) -> &[String] {
        &self.constituents
    }

    pub fn name(&self) -> String {
        self.constituents.join(",")
    }

    pub fn is_empty(&self) -> bool {
        self.constituents.is_empty()
    }

    pub fn contains_class_name(&self, name: &str) -> bool {
        self.constituents.iter().any(|c| c == name)
    }
}

fn compile_assignment_rule(assignment: &ComponentClassAssignment) -> Option<ComponentClassAssignmentRule<PcbExpr>> {
    let source = assignment.assignment_in_drc_language();
    if source.is_empty() {
        return None;
    }
    let reporter = Reporter::default();
    let mut parsed = DrcRulesParser::new(&source, "Component class assignment rule", &PcbExprHost)
        .parse_component_class_assignment_rules(Some(&reporter))
        .ok()?;
    if reporter.messages().iter().any(|(severity, _)| *severity == Severity::Error) || parsed.len() != 1 {
        return None;
    }
    parsed.pop().flatten()
}

pub fn combined_component_classes(board: &ExprBoard, settings: &ComponentClassSettings) -> Vec<ComponentClass> {
    let rules: Vec<_> = settings.all_assignments(&board.board.footprints).iter().filter_map(compile_assignment_rule).collect();
    (0..board.board.footprints.len())
        .map(|index| {
            let item = ItemId::Footprint(index as u32);
            let side = board.board.footprints[index].side();
            let static_class = board.component_class(index);
            let mut names: BTreeSet<&str> = static_class.constituents().iter().map(String::as_str).collect();
            for rule in &rules {
                let matches = rule
                    .condition
                    .as_ref()
                    .is_none_or(|condition| evaluate_for(condition, board, Some(item), None, 0, side, None));
                if matches {
                    names.insert(&rule.component_class);
                }
            }
            ComponentClass::of(names)
        })
        .collect()
}
