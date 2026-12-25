// Port of KiCad 10.0.8 pcbnew/pcb_io/cadstar/cadstar_pcb_archive_parser.cpp (the library section).

use std::collections::BTreeMap;

use super::archive::*;
use super::archive_items::*;
use super::archive_parser::*;
use super::pcb_dimension::Dimension;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PadSide {
    Minimum,
    Maximum,
    #[default]
    ThroughHole,
}

pub fn get_pad_side(value: &str) -> PadSide {
    match value {
        "THRU" => PadSide::ThroughHole,
        "BOTTOM" => PadSide::Maximum,
        "TOP" => PadSide::Minimum,
        _ => PadSide::ThroughHole,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ComponentCopper {
    pub copper_code_id: String,
    pub layer_id: String,
    pub shape: Shape,
    pub swap_rule: SwapRule,
    pub associated_pad_ids: Vec<i64>,
}

impl ComponentCopper {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.copper_code_id = attr(node, 0)?;
        self.layer_id = attr(node, 1)?;
        let location = "COMPCOPPER";
        if node.children.is_empty() {
            return Err(missing_node("Shape", location));
        }
        let mut shape_is_initialised = false;
        for c in &node.children {
            if !shape_is_initialised && Shape::is_shape(c) {
                self.shape.parse(c, ctx)?;
                shape_is_initialised = true;
                continue;
            }
            match c.name.as_str() {
                "SWAPRULE" => self.swap_rule = parse_swap_rule(c, ctx)?,
                "ASSOCPIN" => {
                    for value in &c.attrs {
                        self.associated_pad_ids.push(to_long(value).ok_or_else(|| parsing_error("ASSOCPIN", location))?);
                    }
                    check_no_child_nodes(c, &mut ctx.log);
                }
                _ => ctx.log.warn_unknown_node(&c.name, location),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ComponentArea {
    pub id: String,
    pub line_code_id: String,
    pub layer_id: String,
    pub shape: Shape,
    pub swap_rule: SwapRule,
    pub no_tracks: bool,
    pub no_vias: bool,
}

impl ComponentArea {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.id = attr(node, 0)?;
        self.line_code_id = attr(node, 1)?;
        self.layer_id = attr(node, 3)?;
        let location = format!("COMPAREA {}", self.id);
        if node.children.is_empty() {
            return Err(missing_node("Shape", &location));
        }
        let mut shape_is_initialised = false;
        for c in &node.children {
            if !shape_is_initialised && Shape::is_shape(c) {
                self.shape.parse(c, ctx)?;
                shape_is_initialised = true;
                continue;
            }
            match c.name.as_str() {
                "SWAPRULE" => self.swap_rule = parse_swap_rule(c, ctx)?,
                "USAGE" => {
                    for value in &c.attrs {
                        match value.as_str() {
                            "NO_TRACKS" => self.no_tracks = true,
                            "NO_VIAS" => self.no_vias = true,
                            _ => ctx.log.warn_unknown_parameter(value, &location),
                        }
                    }
                    check_no_child_nodes(c, &mut ctx.log);
                }
                _ => ctx.log.warn_unknown_node(&c.name, &location),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PadExits {
    pub free_angle: bool,
    pub north: bool,
    pub north_east: bool,
    pub east: bool,
    pub south_east: bool,
    pub south: bool,
    pub south_west: bool,
    pub west: bool,
    pub north_west: bool,
}

impl PadExits {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        for value in &node.attrs {
            match value.as_str() {
                "FREE" => self.free_angle = true,
                "N" => self.north = true,
                "S" => self.south = true,
                "E" => self.east = true,
                "W" => self.west = true,
                "NE" => self.north_east = true,
                "NW" => self.north_west = true,
                "SE" => self.south_east = true,
                "SW" => self.south_west = true,
                _ => ctx.log.warn_unknown_parameter(value, "EXITS"),
            }
        }
        check_no_child_nodes(node, &mut ctx.log);
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ComponentPad {
    pub id: i64,
    pub position: Point,
    pub pad_code_id: String,
    pub side: PadSide,
    pub orient_angle: i64,
    pub exits: PadExits,
    pub identifier: String,
    pub first_pad: bool,
    pub pcb_only_pad: bool,
}

impl ComponentPad {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.id = attr_long(node, 0)?;
        self.pad_code_id = attr(node, 2)?;
        self.side = get_pad_side(&attr(node, 3)?);
        let location = format!("PAD {}", self.id);
        if node.children.is_empty() {
            return Err(missing_node("PT", &location));
        }
        for c in &node.children {
            match c.name.as_str() {
                "ORIENT" => self.orient_angle = attr_long(c, 0)?,
                "FIRSTPAD" => self.first_pad = true,
                "EXITS" => self.exits.parse(c, ctx)?,
                "PADIDENTIFIER" => self.identifier = attr(c, 0)?,
                "PCBONLYPAD" => self.pcb_only_pad = true,
                "PT" => self.position.parse(c)?,
                _ => ctx.log.warn_unknown_node(&c.name, &location),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct SymdefPcb {
    pub base: Symdef,
    pub type_: SymdefType,
    pub sym_height: i64,
    pub component_coppers: Vec<ComponentCopper>,
    pub component_areas: BTreeMap<String, ComponentArea>,
    pub component_pads: BTreeMap<i64, ComponentPad>,
    pub dimensions: BTreeMap<String, Dimension>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SymdefType {
    #[default]
    Component,
    Jumper,
    Starpoint,
    Testpoint,
}

impl SymdefPcb {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.base.parse_identifiers(node)?;
        let reference = &self.base.reference_name;
        self.type_ = if reference.starts_with("JUMPERNF") {
            SymdefType::Jumper
        } else if reference.starts_with("STARPOINTNF") {
            SymdefType::Starpoint
        } else if reference == "TESTPOINT" {
            SymdefType::Testpoint
        } else {
            SymdefType::Component
        };
        for c in &node.children {
            if self.base.parse_sub_node(c, ctx)? {
                continue;
            }
            match c.name.as_str() {
                "SYMHEIGHT" => self.sym_height = attr_long(c, 0)?,
                "COMPCOPPER" => {
                    let mut copper = ComponentCopper::default();
                    copper.parse(c, ctx)?;
                    self.component_coppers.push(copper);
                }
                "COMPAREA" => {
                    let mut area = ComponentArea::default();
                    area.parse(c, ctx)?;
                    insert_first(&mut self.component_areas, area.id.clone(), area);
                }
                "PAD" => {
                    let mut pad = ComponentPad::default();
                    pad.parse(c, ctx)?;
                    insert_first(&mut self.component_pads, pad.id, pad);
                }
                "DIMENSIONS" => {
                    for d in &c.children {
                        if Dimension::is_dimension(d) {
                            let dim = Dimension::parse(d, ctx)?;
                            insert_first(&mut self.dimensions, dim.id.clone(), dim);
                        } else {
                            ctx.log.warn_unknown_node(&d.name, &c.name);
                        }
                    }
                }
                _ => ctx.log.warn_unknown_node(&c.name, &node.name),
            }
        }
        if !self.base.stub && (self.base.origin.x == UNDEFINED_VALUE as i32 || self.base.origin.y == UNDEFINED_VALUE as i32) {
            return Err(missing_parameter("PT", &node.name));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    pub component_definitions: BTreeMap<String, SymdefPcb>,
}

impl Library {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        for c in &node.children {
            match c.name.as_str() {
                "SYMDEF" => {
                    let mut symdef = SymdefPcb::default();
                    symdef.parse(c, ctx)?;
                    insert_first(&mut self.component_definitions, symdef.base.id.clone(), symdef);
                }
                "HIERARCHY" => {}
                _ => ctx.log.warn_unknown_node(&c.name, &node.name),
            }
        }
        Ok(())
    }
}
