// Port of KiCad 10.0.8 pcbnew/netlist_reader/kicad_netlist_reader.cpp (KICAD_NETLIST_PARSER) on the token stream of
// common/dsnlexer.cpp with the keywords of common/netlist.keywords.

use std::collections::{BTreeMap, BTreeSet};

use crate::kiid::Kiid;
use crate::sch::common::{KiidPath, kiid_from_string};
use crate::sch::netlist::xnode::XNode;
use crate::sexpr::{self, Node};

use super::super::footprint::LibId;
use super::{Component, ComponentNet, ComponentVariant, Netlist, NetlistGroup, UnitInfo, ordered_insert};

#[derive(Debug, Clone, PartialEq)]
pub struct NetlistError(pub String);

impl std::fmt::Display for NetlistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetlistError {}

const KEYWORDS: &[&str] = &[
    "class", "code", "comp", "components", "component_classes", "datasheet", "date", "description", "design", "docs",
    "duplicate_pin_numbers_are_jumpers", "export", "field", "fields", "footprint", "footprints", "fp", "group", "groups",
    "jumper_pin_groups", "lib", "lib_id", "libpart", "libparts", "libraries", "library", "libsource", "member", "members",
    "name", "names", "net", "nets", "node", "num", "part", "pin", "pins", "pinfunction", "pintype", "property", "ref",
    "sheetpath", "source", "tool", "tstamp", "tstamps", "uri", "uuid", "value", "variant", "variants", "version",
    "aliases", "alias", "unit", "units",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    Left,
    Right,
    Eof,
    Keyword(&'static str),
    Symbol,
    String,
}

fn is_symbol(token: Tok) -> bool {
    matches!(token, Tok::Symbol | Tok::String | Tok::Keyword(_))
}

fn flatten(node: &Node, tokens: &mut Vec<(Tok, String)>) {
    match node {
        Node::List(list) => {
            tokens.push((Tok::Left, String::new()));
            for item in &list.items {
                flatten(item, tokens);
            }
            tokens.push((Tok::Right, String::new()));
        }
        Node::Atom(atom) => {
            let text = atom.text().into_owned();
            let token = if atom.quoted {
                Tok::String
            } else {
                KEYWORDS.iter().find(|keyword| **keyword == text).map_or(Tok::Symbol, |keyword| Tok::Keyword(keyword))
            };
            tokens.push((token, text));
        }
    }
}

pub fn parse_netlist(text: &str) -> Result<Netlist, NetlistError> {
    let root = sexpr::parse(text).map_err(|error| NetlistError(error.to_string()))?;
    let mut tokens = Vec::new();
    flatten(&Node::List(root), &mut tokens);
    let mut parser = Parser { tokens, at: 0, netlist: Netlist::default() };
    parser.parse()?;
    Ok(parser.netlist)
}

pub fn read_netlist(root: XNode) -> Result<Netlist, NetlistError> {
    parse_netlist(&root.to_sexpr())
}

struct Parser {
    tokens: Vec<(Tok, String)>,
    at: usize,
    netlist: Netlist,
}

impl Parser {
    fn next_tok(&mut self) -> Tok {
        let token = self.tokens.get(self.at).map_or(Tok::Eof, |(token, _)| *token);
        if self.at < self.tokens.len() {
            self.at += 1;
        }
        token
    }

    fn cur_text(&self) -> String {
        self.at.checked_sub(1).and_then(|at| self.tokens.get(at)).map(|(_, text)| text.clone()).unwrap_or_default()
    }

    fn expecting(&self, what: &str) -> NetlistError {
        NetlistError(format!("Expecting '{what}'"))
    }

    fn need_symbol_or_number(&mut self) -> Result<String, NetlistError> {
        if !is_symbol(self.next_tok()) {
            return Err(self.expecting("a symbol or number"));
        }
        Ok(self.cur_text())
    }

    fn need_right(&mut self) -> Result<(), NetlistError> {
        if self.next_tok() != Tok::Right {
            return Err(self.expecting(")"));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<String, NetlistError> {
        let text = self.need_symbol_or_number()?;
        self.need_right()?;
        Ok(text)
    }

    fn entry(&mut self) -> Option<Tok> {
        match self.next_tok() {
            Tok::Right | Tok::Eof => None,
            Tok::Left => Some(self.next_tok()),
            token => Some(token),
        }
    }

    fn skip_current(&mut self) {
        let mut level = 0;
        loop {
            match self.next_tok() {
                Tok::Eof => return,
                Tok::Left => level -= 1,
                Tok::Right => {
                    level += 1;
                    if level > 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    fn section(&mut self, name: &'static str, element: fn(&mut Parser) -> Result<(), NetlistError>) -> Result<(), NetlistError> {
        while let Some(token) = self.entry() {
            if token == Tok::Keyword(name) {
                element(self)?;
            }
        }
        Ok(())
    }

    fn parse(&mut self) -> Result<(), NetlistError> {
        loop {
            let mut token = self.next_tok();
            if token == Tok::Eof {
                break;
            }
            if token == Tok::Left {
                token = self.next_tok();
            }
            match token {
                Tok::Keyword("export") | Tok::Right => {}
                Tok::Keyword("version") => {
                    self.next_tok();
                    self.need_right()?;
                }
                Tok::Keyword("components") => self.section("comp", Parser::parse_component)?,
                Tok::Keyword("groups") => self.section("group", Parser::parse_group)?,
                Tok::Keyword("variants") => self.section("variant", Parser::parse_variant)?,
                Tok::Keyword("nets") => self.section("net", Parser::parse_net)?,
                Tok::Keyword("libparts") => self.section("libpart", Parser::parse_lib_part_list)?,
                _ => self.skip_current(),
            }
        }
        self.netlist.apply_group_membership();
        Ok(())
    }

    fn parse_net(&mut self) -> Result<(), NetlistError> {
        let (mut code, mut name, mut reference, mut pin_number) = (String::new(), String::new(), String::new(), String::new());
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("code") => code = self.value()?,
                Tok::Keyword("name") => name = self.value()?,
                Tok::Keyword("node") => {
                    let (mut pin_function, mut pin_type) = (String::new(), String::new());
                    while let Some(token) = self.entry() {
                        match token {
                            Tok::Keyword("ref") => reference = self.value()?,
                            Tok::Keyword("pin") => pin_number = self.value()?,
                            Tok::Keyword("pinfunction") => pin_function = self.value()?,
                            Tok::Keyword("pintype") => pin_type = self.value()?,
                            _ => self.skip_current(),
                        }
                    }
                    if let Some(index) = self.netlist.component_index_by_reference(&reference)
                        && strtol(&code) >= 1
                    {
                        if name.is_empty() {
                            name = format!("N-00000{code}");
                        }
                        let net = ComponentNet { pin_name: pin_number.clone(), net_name: name.clone(), pin_function, pin_type };
                        self.netlist.components[index].nets.push(net);
                    }
                }
                _ => self.skip_current(),
            }
        }
        Ok(())
    }

    fn parse_component(&mut self) -> Result<(), NetlistError> {
        let (mut footprint, mut reference, mut value, mut library, mut name, mut human_sheet_path) =
            (String::new(), String::new(), String::new(), String::new(), String::new(), String::new());
        let mut path = KiidPath::default();
        let mut uuids: Vec<Kiid> = Vec::new();
        let mut properties: BTreeMap<String, String> = BTreeMap::new();
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut component_classes: BTreeSet<String> = BTreeSet::new();
        let mut duplicate_pins_are_jumpers = false;
        let mut jumper_pin_groups: Vec<BTreeSet<String>> = Vec::new();
        let mut parsed_units: Vec<UnitInfo> = Vec::new();
        let mut parsed_variants: Vec<ComponentVariant> = Vec::new();
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("ref") => reference = self.value()?,
                Tok::Keyword("value") => value = self.value()?,
                Tok::Keyword("footprint") => footprint = self.value()?,
                Tok::Keyword("libsource") => {
                    while let Some(token) = self.entry() {
                        match token {
                            Tok::Keyword("lib") => library = self.value()?,
                            Tok::Keyword("part") => name = self.value()?,
                            Tok::Keyword("description") => {
                                self.value()?;
                            }
                            _ => return Err(self.expecting("part, lib or description")),
                        }
                    }
                }
                Tok::Keyword("property") => {
                    let (prop_name, prop_value) = self.name_value()?;
                    if !prop_name.is_empty() {
                        properties.insert(prop_name, prop_value.unwrap_or_default());
                    }
                }
                Tok::Keyword("fields") => self.fields(&mut fields, false)?,
                Tok::Keyword("sheetpath") => {
                    loop {
                        match self.next_tok() {
                            Tok::Eof => break,
                            Tok::Keyword("names") => human_sheet_path = self.value()?,
                            Tok::Keyword("tstamps") => {
                                path = KiidPath::parse(&self.value()?);
                                break;
                            }
                            _ => {}
                        }
                    }
                    self.need_right()?;
                }
                Tok::Keyword("tstamps") => loop {
                    match self.next_tok() {
                        Tok::Eof | Tok::Right => break,
                        _ => uuids.push(kiid_from_string(&self.cur_text())),
                    }
                },
                Tok::Keyword("units") => {
                    while let Some(token) = self.entry() {
                        if token == Tok::Keyword("unit") {
                            parsed_units.push(self.unit()?);
                        } else {
                            self.skip_current();
                        }
                    }
                }
                Tok::Keyword("component_classes") => loop {
                    match self.next_tok() {
                        Tok::Right | Tok::Eof => break,
                        Tok::Left => {}
                        _ => return Err(self.expecting("(")),
                    }
                    if self.next_tok() != Tok::Keyword("class") {
                        return Err(self.expecting("class"));
                    }
                    component_classes.insert(self.value()?);
                },
                Tok::Keyword("duplicate_pin_numbers_are_jumpers") => duplicate_pins_are_jumpers = self.value()? == "1",
                Tok::Keyword("jumper_pin_groups") => {
                    let mut current: Option<usize> = None;
                    loop {
                        let mut token = self.next_tok();
                        if (current.is_none() && token == Tok::Right) || token == Tok::Eof {
                            break;
                        }
                        if token == Tok::Left {
                            token = self.next_tok();
                        }
                        match token {
                            Tok::Keyword("group") => {
                                jumper_pin_groups.push(BTreeSet::new());
                                current = Some(jumper_pin_groups.len() - 1);
                            }
                            Tok::Keyword("pin") => {
                                let pad_name = self.value()?;
                                if let Some(group) = current {
                                    jumper_pin_groups[group].insert(pad_name);
                                }
                            }
                            Tok::Right => current = None,
                            _ => return Err(self.expecting("group or pin")),
                        }
                    }
                }
                Tok::Keyword("variants") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("variant") {
                            self.skip_current();
                            continue;
                        }
                        let variant = self.component_variant()?;
                        if !variant.name.is_empty() {
                            parsed_variants.push(variant);
                        }
                    }
                }
                _ => self.skip_current(),
            }
        }
        let fpid = if footprint.is_empty() { LibId::default() } else { LibId::parse(&footprint) };
        let mut component = Component::new(fpid, reference, value, path, uuids);
        component.name = name;
        component.library = library;
        component.properties = properties;
        component.fields = fields;
        component.human_readable_path = human_sheet_path;
        component.component_class_names = component_classes;
        component.duplicate_pad_numbers_are_jumpers = duplicate_pins_are_jumpers;
        component.jumper_pad_groups = jumper_pin_groups;
        component.units = parsed_units;
        for variant in parsed_variants {
            component.add_variant(variant);
        }
        self.netlist.components.push(component);
        Ok(())
    }

    fn unit(&mut self) -> Result<UnitInfo, NetlistError> {
        let mut info = UnitInfo::default();
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("name") => info.unit_name = self.value()?,
                Tok::Keyword("pins") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("pin") {
                            self.skip_current();
                            continue;
                        }
                        let mut pin_num = String::new();
                        while let Some(token) = self.entry() {
                            if token == Tok::Keyword("num") {
                                pin_num = self.value()?;
                            }
                        }
                        if !pin_num.is_empty() {
                            info.pins.push(pin_num);
                        }
                    }
                }
                _ => self.skip_current(),
            }
        }
        Ok(info)
    }

    fn name_value(&mut self) -> Result<(String, Option<String>), NetlistError> {
        let (mut name, mut value) = (String::new(), None);
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("name") => name = self.value()?,
                Tok::Keyword("value") => value = Some(self.value()?),
                _ => return Err(self.expecting("name or value")),
            }
        }
        Ok((name, value))
    }

    fn fields(&mut self, fields: &mut Vec<(String, String)>, with_value: bool) -> Result<(), NetlistError> {
        while let Some(token) = self.entry() {
            if token != Tok::Keyword("field") {
                return Err(self.expecting("field"));
            }
            let (mut field_name, mut field_value) = (String::new(), String::new());
            while let Some(token) = self.entry() {
                match token {
                    Tok::Keyword("name") => field_name = self.value()?,
                    Tok::Keyword("value") if with_value => field_value = self.value()?,
                    Tok::String => field_value = self.cur_text(),
                    _ => {}
                }
            }
            if !field_name.is_empty() {
                ordered_insert(fields, &field_name, field_value);
            }
        }
        Ok(())
    }

    fn component_variant(&mut self) -> Result<ComponentVariant, NetlistError> {
        let mut variant = ComponentVariant::default();
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("name") => variant.name = self.value()?,
                Tok::Keyword("property") => {
                    let (prop_name, prop_value) = self.name_value()?;
                    if prop_name.is_empty() {
                        continue;
                    }
                    let prop_bool = match prop_value {
                        None => true,
                        Some(value) => match value.to_lowercase().as_str() {
                            "0" | "false" => false,
                            "1" | "true" => true,
                            _ => !value.is_empty(),
                        },
                    };
                    match prop_name.to_lowercase().as_str() {
                        "dnp" => (variant.dnp, variant.has_dnp) = (prop_bool, true),
                        "exclude_from_bom" => (variant.excluded_from_bom, variant.has_excluded_from_bom) = (prop_bool, true),
                        "exclude_from_sim" => (variant.excluded_from_sim, variant.has_excluded_from_sim) = (prop_bool, true),
                        "exclude_from_pos_files" => {
                            (variant.excluded_from_pos_files, variant.has_excluded_from_pos_files) = (prop_bool, true)
                        }
                        _ => {}
                    }
                }
                Tok::Keyword("fields") => self.fields(&mut variant.fields, true)?,
                _ => self.skip_current(),
            }
        }
        Ok(variant)
    }

    fn parse_group(&mut self) -> Result<(), NetlistError> {
        let (mut name, mut uuid, mut lib_id) = (String::new(), Kiid::NIL, String::new());
        let mut members: Vec<KiidPath> = Vec::new();
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("name") => name = self.value()?,
                Tok::Keyword("uuid") => {
                    let text = self.value()?;
                    uuid = if text.starts_with('/') { Kiid::from_name(&KiidPath::parse(&text).as_string()) } else { kiid_from_string(&text) };
                }
                Tok::Keyword("lib_id") => lib_id = self.value()?,
                Tok::Keyword("members") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("member") {
                            return Err(self.expecting("member"));
                        }
                        let mut member_uuid = String::new();
                        while let Some(token) = self.entry() {
                            if token != Tok::Keyword("uuid") {
                                return Err(self.expecting("uuid"));
                            }
                            member_uuid = self.value()?;
                        }
                        members.push(KiidPath::parse(&member_uuid));
                    }
                }
                _ => self.skip_current(),
            }
        }
        let lib_id = if lib_id.is_empty() { LibId::default() } else { LibId::parse(&lib_id) };
        self.netlist.groups.push(NetlistGroup { name, uuid, lib_id, members });
        Ok(())
    }

    fn parse_variant(&mut self) -> Result<(), NetlistError> {
        let (mut name, mut description) = (String::new(), String::new());
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("name") => name = self.value()?,
                Tok::Keyword("description") => description = self.value()?,
                _ => self.skip_current(),
            }
        }
        if !name.is_empty() {
            self.netlist.add_variant(&name, &description);
        }
        Ok(())
    }

    fn parse_lib_part_list(&mut self) -> Result<(), NetlistError> {
        let (mut lib_name, mut lib_part_name) = (String::new(), String::new());
        let (mut footprint_filters, mut aliases) = (Vec::new(), Vec::new());
        let mut pin_count = 0;
        while let Some(token) = self.entry() {
            match token {
                Tok::Keyword("lib") => lib_name = self.value()?,
                Tok::Keyword("part") => lib_part_name = self.value()?,
                Tok::Keyword("footprints") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("fp") {
                            return Err(self.expecting("fp"));
                        }
                        let token = self.next_tok();
                        if token == Tok::Right {
                            continue;
                        }
                        if !is_symbol(token) {
                            return Err(self.expecting("footprint ID"));
                        }
                        footprint_filters.push(self.cur_text());
                        self.need_right()?;
                    }
                }
                Tok::Keyword("aliases") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("alias") {
                            return Err(self.expecting("alias"));
                        }
                        aliases.push(self.value()?);
                    }
                }
                Tok::Keyword("pins") => {
                    while let Some(token) = self.entry() {
                        if token != Tok::Keyword("pin") {
                            return Err(self.expecting("pin"));
                        }
                        pin_count += 1;
                        self.skip_current();
                    }
                }
                _ => self.skip_current(),
            }
        }
        for component in &mut self.netlist.components {
            if component.is_lib_source(&lib_name, &lib_part_name) {
                component.footprint_filters = footprint_filters.clone();
                component.pin_count = pin_count;
            }
            for alias in &aliases {
                if component.is_lib_source(&lib_name, alias) {
                    component.footprint_filters = footprint_filters.clone();
                    component.pin_count = pin_count;
                }
            }
        }
        Ok(())
    }
}

fn strtol(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    sign * digits[..end].parse::<i64>().unwrap_or(0)
}
