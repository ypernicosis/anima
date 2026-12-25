// Port of KiCad 10.0.8 common/dialogs/panel_setup_netclasses.cpp (loadNetclasses, TransferDataFromWindow, Validate)
// with the reader and writer of common/project/net_settings.cpp.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::libeval::units::{EdaDataType, EdaUnits, PCB_IU_SCALE};
use crate::pcb::netclass;
use crate::pcb::units::mm_to_iu;
use crate::project::project_file::{NetClass, NetClassPattern, NetSettings, ProjectFile};
use crate::properties::units::string_from_value;
use crate::sch::connectivity::graph::wx_cmp;
use crate::sch::connectivity::netclass::for_each_bus_member;
use crate::settings::color4d::Color4d;

use super::super::args::Args;
use super::super::commit::Commit;
use super::super::CommandError;
use super::{fold_millimetres, refuse_unknown};

pub const LINE_STYLES: [&str; 5] = ["Solid", "Dashed", "Dotted", "Dash-Dot", "Dash-Dot-Dot"];

const MAXIMUM_CLEARANCE: i64 = 500_000_000;
const NM_PER_SCH_IU: i64 = 100;
const SCH_IU_PER_MIL: f64 = 254.0;

const CLASS_MM: [(&str, &str); 6] = [
    ("clearance", "clearance_mm"),
    ("track_width", "track_mm"),
    ("via_diameter", "via_mm"),
    ("via_drill", "via_drill_mm"),
    ("diff_pair_width", "diff_width_mm"),
    ("diff_pair_gap", "diff_gap_mm"),
];
const MERGE_INTEGERS: [&str; 10] =
    ["priority", "clearance", "track_width", "diff_pair_width", "diff_pair_gap", "diff_pair_via_gap", "via_diameter", "via_drill", "wire_width", "bus_width"];
const MERGE_TEXTS: [&str; 4] = ["name", "tuning_profile", "pcb_color", "schematic_color"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetClassRow {
    pub name: String,
    pub clearance: Option<i64>,
    pub track_width: Option<i64>,
    pub via_diameter: Option<i64>,
    pub via_drill: Option<i64>,
    pub microvia_diameter: Option<i64>,
    pub microvia_drill: Option<i64>,
    pub diff_pair_width: Option<i64>,
    pub diff_pair_gap: Option<i64>,
    pub tuning_profile: String,
    pub pcb_color: String,
    pub wire_width: Option<i64>,
    pub bus_width: Option<i64>,
    pub schematic_color: String,
    pub line_style: Option<i64>,
}

impl NetClassRow {
    pub fn is_default(&self) -> bool {
        self.name == netclass::DEFAULT
    }
}

fn unspecified() -> String {
    Color4d::new(0.0, 0.0, 0.0, 0.0).to_css_string()
}

fn css(text: &str) -> String {
    let mut color = Color4d::new(0.0, 0.0, 0.0, 0.0);
    if color.set_from_wx_string(text) { color.to_css_string() } else { unspecified() }
}

fn from_mm(mm: Option<f64>) -> Option<i64> {
    mm.map(|mm| i64::from(mm_to_iu(mm)))
}

fn from_mils(mils: Option<f64>) -> Option<i64> {
    mils.map(|mils| ((mils as i64) as f64 * SCH_IU_PER_MIL).round() as i64 * NM_PER_SCH_IU)
}

fn to_mm(iu: Option<i64>) -> Option<f64> {
    iu.map(|iu| iu as f64 / 1e6)
}

fn to_mils(nm: Option<i64>) -> Option<f64> {
    nm.map(|nm| ((nm as f64 / NM_PER_SCH_IU as f64).round() / SCH_IU_PER_MIL).round())
}

fn row_of(class: &NetClass) -> NetClassRow {
    NetClassRow {
        name: class.name.clone(),
        clearance: from_mm(class.clearance),
        track_width: from_mm(class.track_width),
        via_diameter: from_mm(class.via_diameter),
        via_drill: from_mm(class.via_drill),
        microvia_diameter: from_mm(class.microvia_diameter),
        microvia_drill: from_mm(class.microvia_drill),
        diff_pair_width: from_mm(class.diff_pair_width),
        diff_pair_gap: from_mm(class.diff_pair_gap),
        tuning_profile: class.tuning_profile.clone().unwrap_or_default(),
        pcb_color: class.pcb_color.as_deref().map_or_else(unspecified, css),
        wire_width: from_mils(class.wire_width),
        bus_width: from_mils(class.bus_width),
        schematic_color: class.schematic_color.as_deref().map_or_else(unspecified, css),
        line_style: class.line_style,
    }
}

fn built_in_default() -> NetClass {
    let mut defaults = netclass::NetClass::new(netclass::DEFAULT, true);
    defaults.priority = i32::MAX;
    project_net_class(&defaults)
}

pub(in crate::core) fn project_net_class(class: &netclass::NetClass) -> NetClass {
    let mm = |param: &netclass::Param| to_mm(param.value.map(i64::from));
    let mils = |param: &netclass::Param| param.value.map(|iu| (f64::from(iu) / SCH_IU_PER_MIL).round());
    NetClass {
        name: class.name(),
        priority: Some(i64::from(class.priority)),
        schematic_color: Some(class.schematic_color.to_css_string()),
        pcb_color: Some(class.pcb_color.to_css_string()),
        tuning_profile: Some(class.tuning_profile.clone()),
        wire_width: mils(&class.wire_width),
        bus_width: mils(&class.bus_width),
        line_style: class.line_style.value.map(i64::from),
        clearance: mm(&class.clearance),
        track_width: mm(&class.track_width),
        via_diameter: mm(&class.via_diameter),
        via_drill: mm(&class.via_drill),
        microvia_diameter: mm(&class.uvia_diameter),
        microvia_drill: mm(&class.uvia_drill),
        diff_pair_width: mm(&class.diff_pair_width),
        diff_pair_gap: mm(&class.diff_pair_gap),
        diff_pair_via_gap: mm(&class.diff_pair_via_gap),
        extra: Default::default(),
    }
}

fn rows_of(settings: &NetSettings) -> Vec<NetClassRow> {
    let mut others: Vec<&NetClass> = settings.classes.iter().filter(|class| !class.is_default()).collect();
    others.sort_by(|a, b| a.name.cmp(&b.name));
    others.sort_by_key(|class| class.priority.unwrap_or(-1));
    let default = settings.classes.iter().find(|class| class.is_default()).cloned().unwrap_or_else(built_in_default);
    others.into_iter().map(row_of).chain(std::iter::once(row_of(&default))).collect()
}

pub fn read(file: &ProjectFile) -> Value {
    let settings = file.net_settings();
    json!({ "classes": rows_of(&settings), "patterns": settings.netclass_patterns })
}

pub fn check_net_classes(rows: &[NetClassRow], units: EdaUnits) -> Result<(), (usize, &'static str, String)> {
    for (row, class) in rows.iter().enumerate() {
        let name = class.name.trim();
        if name.is_empty() {
            return Err((row, "name", "Netclass must have a name.".to_string()));
        }
        let taken = rows.iter().enumerate().find(|(other, c)| *other != row && c.name.to_lowercase() == name.to_lowercase());
        if let Some((other, _)) = taken {
            return Err((other, "name", "Netclass name already in use.".to_string()));
        }
        if class.clearance.is_some_and(|clearance| clearance > MAXIMUM_CLEARANCE) {
            let most = string_from_value(&PCB_IU_SCALE, units, MAXIMUM_CLEARANCE as f64, true, EdaDataType::Distance);
            return Err((row, "clearance", format!("Clearance was too large.  It has been clipped to {most}.")));
        }
    }
    Ok(())
}

fn apply_row(class: &mut NetClass, row: &NetClassRow, priority: i64) {
    let default = class.is_default();
    class.priority = Some(priority);
    class.name = row.name.clone();
    class.tuning_profile = Some(row.tuning_profile.clone());
    class.wire_width = to_mils(row.wire_width);
    class.bus_width = to_mils(row.bus_width);
    class.line_style = row.line_style;
    class.clearance = to_mm(row.clearance);
    class.track_width = to_mm(row.track_width);
    class.via_diameter = to_mm(row.via_diameter);
    class.via_drill = to_mm(row.via_drill);
    class.microvia_diameter = to_mm(row.microvia_diameter);
    class.microvia_drill = to_mm(row.microvia_drill);
    class.diff_pair_width = to_mm(row.diff_pair_width);
    class.diff_pair_gap = to_mm(row.diff_pair_gap);
    class.schematic_color = Some(class.schematic_color.as_deref().map_or_else(unspecified, css));
    class.pcb_color = Some(class.pcb_color.as_deref().map_or_else(unspecified, css));
    if !default {
        class.pcb_color = Some(css(&row.pcb_color));
        class.schematic_color = Some(css(&row.schematic_color));
    }
}

pub(super) fn net_classes_set(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let preserve = args.opt_bool("preserve").unwrap_or(false);
    let mut classes = args.json("classes").clone();
    for (row, class) in classes.as_array_mut().into_iter().flatten().enumerate() {
        fold_millimetres(class, &CLASS_MM, &format!("classes[{row}]"))?;
    }
    let mut given: Vec<NetClassRow> = serde_json::from_value(classes).map_err(|error| CommandError::argument("classes", error.to_string()))?;
    let asked = args.opt_json("patterns");
    for (i, pattern) in asked.and_then(Value::as_array).into_iter().flatten().enumerate() {
        refuse_unknown(pattern, &["pattern", "netclass"], &format!("patterns[{i}]"))?;
    }
    let mut patterns: Vec<NetClassPattern> = match asked {
        Some(list) => serde_json::from_value(list.clone()).map_err(|error| CommandError::argument("patterns", error.to_string()))?,
        None => Vec::new(),
    };
    if preserve {
        let held = commit.project_file()?.net_settings();
        for old in rows_of(&held) {
            if !given.iter().any(|row| row.name == old.name) {
                given.push(old);
            }
        }
        if asked.is_none() {
            patterns = held.netclass_patterns;
        }
    }
    if given.iter().filter(|row| row.is_default()).count() != 1 {
        return Err(CommandError::argument("classes", format!("the list holds the class {} once; net_classes.set replaces every class: list them all, or use net_classes.merge to change some, or preserve: true to keep the ones left out", netclass::DEFAULT)));
    }
    if let Some(style) = given.iter().filter_map(|row| row.line_style).find(|style| !(0..LINE_STYLES.len() as i64).contains(style)) {
        return Err(CommandError::argument("classes", format!("line style {style} is not between 0 and {}", LINE_STYLES.len() - 1)));
    }
    let mut rows: Vec<NetClassRow> = given.iter().filter(|row| !row.is_default()).cloned().collect();
    rows.extend(given.iter().find(|row| row.is_default()).cloned());
    check_net_classes(&rows, EdaUnits::Mm)
        .map_err(|(row, column, message)| CommandError::argument(&format!("classes[{row}].{column}"), message))?;
    commit.edit_project(|file| {
        let settings = file.net_settings();
        if rows == rows_of(&settings) && patterns == settings.netclass_patterns {
            return Ok(());
        }
        if preserve && settings.classes.iter().any(|old| !rows.iter().any(|row| row.name == old.name)) {
            return Err(CommandError::argument("classes", "preserve needs every current class".into()));
        }
        let mut default = settings.classes.iter().find(|class| class.is_default()).cloned().unwrap_or_else(built_in_default);
        let (default_row, others) = rows.split_last().expect("the default class is in the rows");
        apply_row(&mut default, default_row, i64::from(i32::MAX));
        let mut classes: Vec<NetClass> = others
            .iter()
            .enumerate()
            .map(|(priority, row)| {
                let name = row.name.trim().to_lowercase();
                let mut matching = settings.classes.iter().filter(|class| class.name.trim().to_lowercase() == name);
                let previous = matching.next();
                if matching.next().is_some() {
                    return Err(CommandError::argument("classes", format!("More than one existing class matches {}. Resolve the duplicate first.", row.name)));
                }
                let mut class = NetClass {
                    diff_pair_via_gap: previous.and_then(|class| class.diff_pair_via_gap),
                    extra: previous.map(|class| class.extra.clone()).unwrap_or_default(),
                    ..NetClass::default()
                };
                apply_row(&mut class, row, priority as i64);
                Ok(class)
            })
            .collect::<Result<_, CommandError>>()?;
        if !preserve {
            classes.sort_by(|a, b| a.name.cmp(&b.name));
        }
        let mut assigned: Vec<NetClassPattern> = Vec::new();
        for given in &patterns {
            for_each_bus_member(&given.pattern, &mut |member: &str| {
                if !assigned.iter().any(|p| p.pattern == member && p.netclass == given.netclass) {
                    assigned.push(NetClassPattern { pattern: member.to_string(), netclass: given.netclass.clone() });
                }
            });
        }
        let mut classes: Vec<Value> = std::iter::once(default).chain(classes).map(|class| json!(class)).collect();
        if preserve && let Some(Value::Array(saved)) = file.get("net_settings.classes") {
            let mut next = saved.clone();
            let mut last = settings.classes.iter().filter(|c| !c.is_default()).filter_map(|c| c.priority).max().unwrap_or(-1);
            for mut class in classes {
                let Some(original) = next.iter_mut().find(|old| old["name"] == class["name"]) else {
                    if class["name"] != netclass::DEFAULT {
                        last = last.checked_add(1).filter(|p| *p < i64::from(i32::MAX)).ok_or_else(|| {
                            CommandError::Refused("No priority remains before Default. Review the class order before adding a class.".into())
                        })?;
                        class["priority"] = json!(last);
                    }
                    next.push(class);
                    continue;
                };
                let Some(old) = settings.classes.iter().find(|old| class["name"] == old.name) else {
                    return Err(CommandError::Refused("Cannot patch an unreadable class. Inspect net_settings.classes.".into()));
                };
                let prior = json!(row_of(old));
                let wanted = json!(rows.iter().find(|row| row.name == old.name).expect("retained class"));
                for (key, value) in prior.as_object().expect("a net class row is an object") {
                    if wanted[key] != *value {
                        if let Some(new) = class.get(key) {
                            original[key] = new.clone();
                        } else if let Some(row) = original.as_object_mut() {
                            row.remove(key);
                        }
                    }
                }
            }
            classes = next;
        }
        file.set("net_settings.classes", Value::Array(classes));
        if !preserve || patterns != settings.netclass_patterns {
            file.set("net_settings.netclass_patterns", serde_json::to_value(assigned).expect("patterns are JSON"));
        }
        Ok(())
    })
}

fn merge_fields(row: usize, entry: &Value) -> Result<Value, CommandError> {
    let at = format!("classes[{row}]");
    let mut entry = entry.clone();
    fold_millimetres(&mut entry, &CLASS_MM, &at)?;
    let known: Vec<&str> = MERGE_TEXTS.iter().chain(&MERGE_INTEGERS).copied().collect();
    refuse_unknown(&entry, &known, &at)?;
    let wrong = |key: &str, what: &str| CommandError::argument(&format!("{at}.{key}"), what.to_string());
    if let Some(key) = MERGE_INTEGERS.iter().find(|key| entry.get(**key).is_some_and(|value| !value.is_null() && value.as_i64().is_none())) {
        return Err(wrong(key, "the value is an integer: nanometres for a board length, schematic units for wire_width and bus_width"));
    }
    if let Some(key) = MERGE_TEXTS.iter().find(|key| entry.get(**key).is_some_and(|value| !value.is_null() && !value.is_string())) {
        return Err(wrong(key, "the value is a text"));
    }
    if entry.get("name").and_then(Value::as_str).is_none_or(str::is_empty) {
        return Err(wrong("name", "Netclass must have a name."));
    }
    Ok(entry)
}

fn merge_entry(class: &mut NetClass, entry: &Value) {
    let integer = |key: &str| entry.get(key).and_then(Value::as_i64);
    let text = |key: &str| entry.get(key).and_then(Value::as_str);
    if let Some(priority) = integer("priority") {
        class.priority = Some(priority);
    }
    let mm = [
        ("clearance", &mut class.clearance),
        ("track_width", &mut class.track_width),
        ("diff_pair_width", &mut class.diff_pair_width),
        ("diff_pair_gap", &mut class.diff_pair_gap),
        ("diff_pair_via_gap", &mut class.diff_pair_via_gap),
        ("via_diameter", &mut class.via_diameter),
        ("via_drill", &mut class.via_drill),
    ];
    for (key, field) in mm {
        if let Some(value) = integer(key).filter(|&value| from_mm(*field) != Some(value)) {
            *field = to_mm(Some(value));
        }
    }
    let mils = [("wire_width", &mut class.wire_width), ("bus_width", &mut class.bus_width)];
    for (key, field) in mils {
        if let Some(value) = integer(key).map(|value| (value as f64 / SCH_IU_PER_MIL).round())
            && field.map(f64::round) != Some(value)
        {
            *field = Some(value);
        }
    }
    let colors = [("pcb_color", &mut class.pcb_color), ("schematic_color", &mut class.schematic_color)];
    for (key, field) in colors {
        if let Some(color) = text(key).map(css)
            && color != css(field.as_deref().unwrap_or_default())
        {
            *field = Some(color);
        }
    }
    if let Some(profile) = text("tuning_profile")
        && profile != class.tuning_profile.as_deref().unwrap_or_default()
    {
        class.tuning_profile = Some(profile.to_string());
    }
}

pub(super) fn net_classes_merge(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let given: Vec<Value> = serde_json::from_value(args.json("classes").clone()).map_err(|error| CommandError::argument("classes", error.to_string()))?;
    let given = given.iter().enumerate().map(|(row, entry)| merge_fields(row, entry)).collect::<Result<Vec<_>, _>>()?;
    let replace = args.opt_bool("replace").unwrap_or(false);
    commit.edit_project(|file| {
        let mut classes = file.net_settings().classes;
        let mut default = classes.iter().position(NetClass::is_default).map(|at| classes.remove(at)).unwrap_or_else(built_in_default);
        classes.sort_by(|a, b| wx_cmp(&a.name, &b.name));
        let before = (default.clone(), classes.clone());
        if replace {
            classes.clear();
        }
        for (row, entry) in given.iter().enumerate() {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or_default();
            let caseless = name.trim().to_lowercase();
            let mut taken = std::iter::once(&default).chain(&classes).map(|class| class.name.as_str());
            if !classes.iter().any(|class| class.name == name)
                && name != netclass::DEFAULT
                && let Some(old) = taken.find(|old| old.trim().to_lowercase() == caseless)
            {
                let said = format!("the net class {old:?} exists, and {name:?} differs from it only in case; use the name {old:?} to change it");
                return Err(CommandError::argument(&format!("classes[{row}].name"), said));
            }
            if name == netclass::DEFAULT {
                merge_entry(&mut default, entry);
                continue;
            }
            let at = match classes.iter().position(|class| class.name == name) {
                Some(at) => at,
                None => {
                    classes.push(NetClass {
                        name: name.to_string(),
                        priority: Some(0),
                        tuning_profile: Some(String::new()),
                        pcb_color: Some(unspecified()),
                        schematic_color: Some(unspecified()),
                        ..NetClass::default()
                    });
                    classes.len() - 1
                }
            };
            merge_entry(&mut classes[at], entry);
        }
        classes.sort_by(|a, b| wx_cmp(&a.name, &b.name));
        if (&default, &classes) == (&before.0, &before.1) {
            return Ok(());
        }
        let classes: Vec<Value> = std::iter::once(default).chain(classes).map(|class| serde_json::to_value(class).expect("a net class is JSON")).collect();
        file.set("net_settings.classes", Value::Array(classes));
        Ok(())
    })
}

pub(super) fn netclass_assign(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let class = args.text("netclass").to_string();
    commit.edit_project(|file| {
        let mut settings = file.net_settings();
        if class != "Default" && !settings.classes.iter().any(|known| known.name == class) {
            return Err(CommandError::argument("netclass", format!("the project has no net class {class:?}")));
        }
        for pattern in args.texts("patterns") {
            for_each_bus_member(pattern, &mut |member| {
                if !settings.netclass_patterns.iter().any(|known| known.pattern == member && known.netclass == class) {
                    settings.netclass_patterns.push(NetClassPattern { pattern: member.to_string(), netclass: class.clone() });
                }
            });
        }
        file.set_net_settings(&settings);
        Ok(())
    })
}
