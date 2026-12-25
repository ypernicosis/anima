// Port of KiCad 10.0.8 eeschema/sch_io/cadstar/cadstar_sch_archive_parser.cpp (root, assignments, library and sheets).

use std::collections::BTreeMap;

use super::archive::*;
use super::archive_items::*;
use super::archive_parser::*;
use super::archive_parts::Parts;
use super::sch_schematic::CadstarSchematic;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TerminalShapeType {
    Annulus,
    Box,
    Bullet,
    Circle,
    Cross,
    Diamond,
    Finger,
    Octagon,
    Plus,
    Pointer,
    Rectangle,
    RoundedRect,
    Square,
    Star,
    Triangle,
    #[default]
    Undefined,
}

pub fn parse_term_shape_type(shape_str: &str) -> TerminalShapeType {
    match shape_str {
        "ANNULUS" => TerminalShapeType::Annulus,
        "BOX" => TerminalShapeType::Box,
        "BULLET" => TerminalShapeType::Bullet,
        "ROUND" => TerminalShapeType::Circle,
        "CROSS" => TerminalShapeType::Cross,
        "DIAMOND" => TerminalShapeType::Diamond,
        "FINGER" => TerminalShapeType::Finger,
        "OCTAGON" => TerminalShapeType::Octagon,
        "PLUS" => TerminalShapeType::Plus,
        "POINTER" => TerminalShapeType::Pointer,
        "RECTANGLE" => TerminalShapeType::Rectangle,
        "ROUNDED" => TerminalShapeType::RoundedRect,
        "SQUARE" => TerminalShapeType::Square,
        "STAR" => TerminalShapeType::Star,
        "TRIANGLE" => TerminalShapeType::Triangle,
        _ => TerminalShapeType::Undefined,
    }
}

#[derive(Debug, Clone)]
pub struct TerminalShape {
    pub shape_type: TerminalShapeType,
    pub size: i64,
    pub left_length: i64,
    pub right_length: i64,
    pub internal_feature: i64,
    pub orient_angle: i64,
}

impl Default for TerminalShape {
    fn default() -> TerminalShape {
        TerminalShape {
            shape_type: TerminalShapeType::Undefined,
            size: UNDEFINED_VALUE,
            left_length: UNDEFINED_VALUE,
            right_length: UNDEFINED_VALUE,
            internal_feature: UNDEFINED_VALUE,
            orient_angle: 0,
        }
    }
}

impl TerminalShape {
    pub fn is_term_shape(node: &XNode) -> bool {
        parse_term_shape_type(&node.name) != TerminalShapeType::Undefined
    }

    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.shape_type = parse_term_shape_type(&node.name);
        self.size = attr_long(node, 0)?;
        match self.shape_type {
            TerminalShapeType::Annulus
            | TerminalShapeType::Box
            | TerminalShapeType::Cross
            | TerminalShapeType::Plus
            | TerminalShapeType::Star => self.internal_feature = attr_long(node, 1)?,
            TerminalShapeType::RoundedRect
            | TerminalShapeType::Bullet
            | TerminalShapeType::Finger
            | TerminalShapeType::Pointer
            | TerminalShapeType::Rectangle
            | TerminalShapeType::Triangle => {
                if self.shape_type == TerminalShapeType::RoundedRect {
                    self.internal_feature = attr_long(node, 3)?;
                }
                self.right_length = get_xml_attribute_id_long(node, 2, false)?;
                self.left_length = attr_long(node, 1)?;
            }
            TerminalShapeType::Circle
            | TerminalShapeType::Diamond
            | TerminalShapeType::Octagon
            | TerminalShapeType::Square
            | TerminalShapeType::Undefined => {}
        }
        if let Some(first) = node.children.first() {
            if first.name == "ORIENT" {
                self.orient_angle = attr_long(first, 0)?;
            } else {
                ctx.log.warn_unknown_node(&first.name, &node.name);
            }
            check_no_next_nodes(node, 0, &mut ctx.log);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct TerminalCode {
    pub id: String,
    pub name: String,
    pub shape: TerminalShape,
    pub filled: bool,
}

impl TerminalCode {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.id = attr(node, 0)?;
        self.name = attr(node, 1)?;
        let location = format!("TERMINALCODE -> {}", self.name);
        for c in &node.children {
            if TerminalShape::is_term_shape(c) {
                self.shape.parse(c, ctx)?;
            } else if c.name == "FILLED" {
                self.filled = true;
            } else {
                ctx.log.warn_unknown_node(&c.name, &location);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct CodeDefsScm {
    pub base: CodeDefs,
    pub terminal_codes: BTreeMap<String, TerminalCode>,
}

impl CodeDefsScm {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        for c in &node.children {
            if self.base.parse_sub_node(c, ctx)? {
                continue;
            }
            if c.name == "TERMINALCODE" {
                let mut code = TerminalCode::default();
                code.parse(c, ctx)?;
                insert_first(&mut self.terminal_codes, code.id.clone(), code);
            } else {
                ctx.log.warn_unknown_node(&c.name, &node.name);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct AssignmentsScm {
    pub codedefs: CodeDefsScm,
    pub grids: Grids,
    pub settings: Settings,
    pub netclass_edit_attribute_settings: bool,
    pub spacingclass_edit_attribute_settings: bool,
}

impl AssignmentsScm {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        let mut settings_parsed = false;
        for c in &node.children {
            match c.name.as_str() {
                "CODEDEFS" => self.codedefs.parse(c, ctx)?,
                "SETTINGS" => {
                    settings_parsed = true;
                    self.settings.parse(c, ctx)?;
                }
                "GRIDS" => self.grids.parse(c, ctx)?,
                "NETCLASSEDITATTRIBSETTINGS" => self.netclass_edit_attribute_settings = true,
                "SPCCLASSEDITATTRIBSETTINGS" => self.spacingclass_edit_attribute_settings = true,
                _ => ctx.log.warn_unknown_node(&c.name, &node.name),
            }
        }
        if !settings_parsed {
            return Err(missing_node("SETTINGS", "ASSIGNMENTS"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Terminal {
    pub id: i64,
    pub terminal_code_id: String,
    pub position: Point,
    pub orient_angle: i64,
}

impl Terminal {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.id = attr_long(node, 0)?;
        self.terminal_code_id = attr(node, 1)?;
        let location = format!("TERMINAL {}", self.id);
        if node.children.is_empty() {
            return Err(missing_node("PT", &location));
        }
        for c in &node.children {
            match c.name.as_str() {
                "ORIENT" => self.orient_angle = attr_long(c, 0)?,
                "PT" => self.position.parse(c)?,
                _ => ctx.log.warn_unknown_node(&c.name, &location),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct PinNumLabelLoc {
    pub base: AttributeLocation,
    pub terminal_id: i64,
}

impl PinNumLabelLoc {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.terminal_id = attr_long(node, 0)?;
        self.base.text_code_id = attr(node, 1)?;
        for c in &node.children {
            if !self.base.parse_sub_node(c, ctx)? {
                ctx.log.warn_unknown_node(&c.name, &node.name);
            }
        }
        if self.base.position.x == UNDEFINED_VALUE as i32 || self.base.position.y == UNDEFINED_VALUE as i32 {
            return Err(missing_node("PT", &node.name));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct SymdefScm {
    pub base: Symdef,
    pub terminals: BTreeMap<i64, Terminal>,
    pub pin_label_locations: BTreeMap<i64, PinNumLabelLoc>,
    pub pin_number_locations: BTreeMap<i64, PinNumLabelLoc>,
}

impl SymdefScm {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.base.parse_identifiers(node)?;
        for c in &node.children {
            if self.base.parse_sub_node(c, ctx)? {
                continue;
            }
            match c.name.as_str() {
                "TERMINAL" => {
                    let mut term = Terminal::default();
                    term.parse(c, ctx)?;
                    insert_first(&mut self.terminals, term.id, term);
                }
                "PINLABELLOC" => {
                    let mut loc = PinNumLabelLoc::default();
                    loc.parse(c, ctx)?;
                    insert_first(&mut self.pin_label_locations, loc.terminal_id, loc);
                }
                "PINNUMNAMELOC" => {
                    let mut loc = PinNumLabelLoc::default();
                    loc.parse(c, ctx)?;
                    insert_first(&mut self.pin_number_locations, loc.terminal_id, loc);
                }
                _ => ctx.log.warn_unknown_node(&c.name, &node.name),
            }
        }
        let origin = self.base.origin;
        if !self.base.stub && (origin.x == UNDEFINED_VALUE as i32 || origin.y == UNDEFINED_VALUE as i32) {
            return Err(missing_parameter("PT", &node.name));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct LibraryScm {
    pub symbol_definitions: BTreeMap<String, SymdefScm>,
}

impl LibraryScm {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        for c in &node.children {
            match c.name.as_str() {
                "SYMDEF" => {
                    let mut symdef = SymdefScm::default();
                    symdef.parse(c, ctx)?;
                    insert_first(&mut self.symbol_definitions, symdef.base.id.clone(), symdef);
                }
                "HIERARCHY" => {}
                _ => ctx.log.warn_unknown_node(&c.name, &node.name),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Sheets {
    pub sheet_names: BTreeMap<String, String>,
    pub sheet_order: Vec<String>,
}

impl Sheets {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        for c in &node.children {
            if c.name == "SHEET" {
                let id = attr(c, 0)?;
                let name = attr(c, 1)?;
                insert_first(&mut self.sheet_names, id.clone(), name);
                self.sheet_order.push(id);
            } else {
                ctx.log.warn_unknown_node(&c.name, &node.name);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct CadstarSchArchive {
    pub header: Header,
    pub assignments: AssignmentsScm,
    pub library: LibraryScm,
    pub parts: Parts,
    pub sheets: Sheets,
    pub schematic: CadstarSchematic,
    pub attr_colors: AttrColors,
    pub symbol_part_name_color: PartNameCol,
    pub kicad_unit_divider: i32,
    pub context: ParserContext,
}

impl CadstarSchArchive {
    pub fn parse(bytes: &[u8]) -> Result<CadstarSchArchive> {
        let root = load_archive_file(&decode_windows_1252(bytes), "CADSTARSCM")?;
        let mut archive = CadstarSchArchive { kicad_unit_divider: 10, ..Default::default() };
        let ctx = &mut archive.context;
        if root.children.is_empty() {
            return Err(missing_node("HEADER", "CADSTARSCM"));
        }
        for c in &root.children {
            match c.name.as_str() {
                "HEADER" => {
                    archive.header.parse(c, ctx)?;
                    match archive.header.resolution {
                        Resolution::HundredthMicron => {
                            archive.kicad_unit_divider = (1e5 as i64 / crate::sch::format::IU_PER_MM as i64) as i32;
                        }
                    }
                }
                "ASSIGNMENTS" => archive.assignments.parse(c, ctx)?,
                "LIBRARY" => archive.library.parse(c, ctx)?,
                "DEFAULTS" => {}
                "PARTS" => archive.parts.parse(c, ctx)?,
                "SHEETS" => archive.sheets.parse(c, ctx)?,
                "SCHEMATIC" => archive.schematic.parse(c, ctx)?,
                "DISPLAY" => {
                    for sub in &c.children {
                        match sub.name.as_str() {
                            "ATTRCOLORS" => archive.attr_colors.parse(sub, ctx)?,
                            "SCMITEMCOLORS" => {
                                for symcol in sub.children.iter().filter(|n| n.name == "SYMCOL") {
                                    for partnamecol in symcol.children.iter().filter(|n| n.name == "PARTNAMECOL") {
                                        archive.symbol_part_name_color.parse(partnamecol, ctx)?;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => ctx.log.warn_unknown_node(&c.name, "[root]"),
            }
        }
        Ok(archive)
    }
}
