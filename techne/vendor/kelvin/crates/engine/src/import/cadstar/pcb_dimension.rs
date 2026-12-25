// Port of KiCad 10.0.8 pcbnew/pcb_io/cadstar/cadstar_pcb_archive_parser.cpp (dimensions).

use super::archive::*;
use super::archive_items::*;
use super::archive_parser::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DimensionType {
    #[default]
    LinearDim,
    LeaderDim,
    AngleDim,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DimensionSubtype {
    #[default]
    Orthogonal,
    Direct,
    Angled,
    Diameter,
    Radius,
    Angular,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ArrowStyle {
    #[default]
    Open,
    Closed,
    Clear,
    ClosedFilled,
}

#[derive(Debug, Clone, Default)]
pub struct Arrow {
    pub arrow_style: ArrowStyle,
    pub upper_angle: i64,
    pub lower_angle: i64,
    pub arrow_length: i64,
}

impl Arrow {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        let (mut style_set, mut upper_set, mut lower_set) = (false, false, false);
        self.arrow_length = attr_long(node, 3)?;
        for c in &node.children {
            match c.name.as_str() {
                "ARROWSTYLE" => {
                    let style = attr(c, 0)?;
                    style_set = true;
                    match style.as_str() {
                        "DIMENSION_ARROWOPEN" => self.arrow_style = ArrowStyle::Open,
                        "DIMENSION_ARROWCLOSED" => self.arrow_style = ArrowStyle::Closed,
                        "DIMENSION_ARROWCLEAR" => self.arrow_style = ArrowStyle::Clear,
                        "DIMENSION_ARROWCLOSEDFILLED" => self.arrow_style = ArrowStyle::ClosedFilled,
                        _ => ctx.log.warn_unknown_parameter(&style, &c.name),
                    }
                }
                "ARROWANGLEA" => {
                    self.upper_angle = attr_long(c, 0)?;
                    upper_set = true;
                }
                "ARROWANGLEB" => {
                    self.lower_angle = attr_long(c, 0)?;
                    lower_set = true;
                }
                _ => ctx.log.warn_unknown_parameter(&c.name, "DIMARROW"),
            }
        }
        if !style_set {
            return Err(missing_parameter("ARROWSTYLE", "DIMARROW"));
        }
        if !upper_set {
            return Err(missing_parameter("ARROWANGLEA", "DIMARROW"));
        }
        if !lower_set {
            return Err(missing_parameter("ARROWANGLEB", "DIMARROW"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextFormatStyle {
    #[default]
    Inside,
    Outside,
}

#[derive(Debug, Clone, Default)]
pub struct TextFormat {
    pub style: TextFormatStyle,
    pub text_gap: i64,
    pub text_offset: i64,
}

impl TextFormat {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.text_gap = attr_long(node, 1)?;
        self.text_offset = attr_long(node, 2)?;
        let Some(c) = node.children.first() else {
            ctx.log.warn_unknown_node("(empty)", "DIMTEXT");
            return Ok(());
        };
        if c.name != "TXTSTYLE" {
            ctx.log.warn_unknown_node(&c.name, "DIMTEXT");
            return Ok(());
        }
        let style = attr(c, 0)?;
        match style.as_str() {
            "DIMENSION_INTERNAL" => self.style = TextFormatStyle::Inside,
            "DIMENSION_EXTERNAL" => self.style = TextFormatStyle::Outside,
            _ => ctx.log.warn_unknown_parameter(&style, "TXTSTYLE"),
        }
        if let Some(next) = node.children.get(1) {
            ctx.log.warn_unknown_node(&next.name, &node.name);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExtensionLine {
    pub line_code_id: String,
    pub start: Point,
    pub end: Point,
    pub overshoot: i64,
    pub offset: i64,
    pub suppress_first: bool,
}

impl ExtensionLine {
    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.line_code_id = attr(node, 0)?;
        self.overshoot = attr_long(node, 3)?;
        self.offset = attr_long(node, 4)?;
        let mut no_of_points = 0;
        for c in &node.children {
            if no_of_points < 2 && c.name == "PT" {
                no_of_points += 1;
                if no_of_points == 1 {
                    self.start.parse(c)?;
                } else {
                    self.end.parse(c)?;
                }
            } else if c.name == "SUPPRESSFIRST" {
                self.suppress_first = true;
            } else {
                ctx.log.warn_unknown_node(&c.name, "EXTLINE");
            }
        }
        if no_of_points != 2 {
            return Err(missing_parameter("PT", "EXTLINE"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineType {
    #[default]
    LinearLine,
    LeaderLine,
    AngularLine,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineStyleDim {
    #[default]
    Internal,
    External,
}

#[derive(Debug, Clone)]
pub struct DimLine {
    pub type_: LineType,
    pub line_code_id: String,
    pub style: LineStyleDim,
    pub start: Point,
    pub end: Point,
    pub centre: Point,
    pub leader_angle: i64,
    pub leader_line_length: i64,
    pub leader_line_extension_length: i64,
}

impl Default for DimLine {
    fn default() -> DimLine {
        DimLine {
            type_: LineType::LinearLine,
            line_code_id: String::new(),
            style: LineStyleDim::Internal,
            start: Point::default(),
            end: Point::default(),
            centre: Point::default(),
            leader_angle: UNDEFINED_VALUE,
            leader_line_length: UNDEFINED_VALUE,
            leader_line_extension_length: UNDEFINED_VALUE,
        }
    }
}

impl DimLine {
    pub fn is_line(node: &XNode) -> bool {
        matches!(node.name.as_str(), "LEADERLINE" | "LINEARLINE" | "ANGULARLINE")
    }

    pub fn parse(&mut self, node: &XNode, ctx: &mut ParserContext) -> Result<()> {
        self.type_ = match node.name.as_str() {
            "LINEARLINE" => LineType::LinearLine,
            "LEADERLINE" => LineType::LeaderLine,
            _ => LineType::AngularLine,
        };
        self.line_code_id = attr(node, 0)?;
        if self.type_ == LineType::LeaderLine {
            self.leader_line_length = attr_long(node, 5)?;
            self.leader_line_extension_length = attr_long(node, 6)?;
        }
        let required = if self.type_ == LineType::AngularLine { 3 } else { 2 };
        let mut no_of_points = 0;
        for c in &node.children {
            if c.name == "DIMLINETYPE" {
                let style = attr(c, 0)?;
                match style.as_str() {
                    "DIMENSION_INTERNAL" => self.style = LineStyleDim::Internal,
                    "DIMENSION_EXTERNAL" => self.style = LineStyleDim::External,
                    _ => ctx.log.warn_unknown_parameter(&style, &c.name),
                }
            } else if no_of_points < required && c.name == "PT" {
                no_of_points += 1;
                match no_of_points {
                    1 => self.start.parse(c)?,
                    2 => self.end.parse(c)?,
                    _ => self.centre.parse(c)?,
                }
            } else if self.type_ == LineType::LeaderLine && c.name == "LEADERANG" {
                self.leader_angle = attr_long(c, 0)?;
            } else {
                ctx.log.warn_unknown_node(&c.name, &node.name);
            }
        }
        if no_of_points != required {
            return Err(missing_parameter("PT", &node.name));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Dimension {
    pub type_: DimensionType,
    pub id: String,
    pub layer_id: String,
    pub subtype: DimensionSubtype,
    pub precision: i64,
    pub linear_units: Units,
    pub angular_units: AngUnits,
    pub arrow: Arrow,
    pub text_params: TextFormat,
    pub extension_line_params: ExtensionLine,
    pub line: DimLine,
    pub text: Text,
    pub fixed: bool,
    pub group_id: String,
    pub reuse_block_ref: ReuseBlockRef,
}

impl Dimension {
    pub fn is_dimension(node: &XNode) -> bool {
        matches!(node.name.as_str(), "LINEARDIM" | "LEADERDIM" | "ANGLEDIM")
    }

    pub fn parse(node: &XNode, ctx: &mut ParserContext) -> Result<Dimension> {
        let mut dim = Dimension {
            type_: match node.name.as_str() {
                "LINEARDIM" => DimensionType::LinearDim,
                "LEADERDIM" => DimensionType::LeaderDim,
                _ => DimensionType::AngleDim,
            },
            layer_id: attr(node, 1)?,
            ..Default::default()
        };
        let subtype = attr(node, 2)?;
        dim.subtype = match subtype.as_str() {
            "DIMENSION_ORTHOGONAL" => DimensionSubtype::Orthogonal,
            "DIMENSION_DIRECT" => DimensionSubtype::Direct,
            "DIMENSION_ANGLED" => DimensionSubtype::Angled,
            "DIMENSION_DIAMETER" => DimensionSubtype::Diameter,
            "DIMENSION_RADIUS" => DimensionSubtype::Radius,
            "DIMENSION_ANGULAR" => DimensionSubtype::Angular,
            _ => {
                ctx.log.warn_unknown_parameter(&subtype, &node.name);
                DimensionSubtype::Orthogonal
            }
        };
        dim.precision = attr_long(node, 3)?;
        let (mut id_parsed, mut units_parsed, mut arrow_parsed, mut text_format_parsed) = (false, false, false, false);
        let (mut ext_line_parsed, mut line_parsed, mut text_parsed) = (false, false, false);
        for c in &node.children {
            let name = c.name.as_str();
            if !id_parsed && name == "DIMREF" {
                dim.id = attr(c, 0)?;
                id_parsed = true;
            } else if !units_parsed && name == "UNITS" {
                dim.linear_units = parse_units(c, ctx)?;
                units_parsed = true;
            } else if !units_parsed && name == "ANGUNITS" {
                dim.angular_units = parse_angunits(c, ctx)?;
                units_parsed = true;
            } else if !arrow_parsed && name == "DIMARROW" {
                dim.arrow.parse(c, ctx)?;
                arrow_parsed = true;
            } else if !text_format_parsed && name == "DIMTEXT" {
                dim.text_params.parse(c, ctx)?;
                text_format_parsed = true;
            } else if !ext_line_parsed && name == "EXTLINE" {
                dim.extension_line_params.parse(c, ctx)?;
                ext_line_parsed = true;
            } else if !line_parsed && DimLine::is_line(c) {
                dim.line.parse(c, ctx)?;
                line_parsed = true;
            } else if !text_parsed && name == "TEXT" {
                dim.text.parse(c, ctx, false)?;
                text_parsed = true;
            } else if name == "FIX" {
                dim.fixed = true;
            } else if name == "GROUPREF" {
                dim.group_id = attr(c, 0)?;
            } else if name == "REUSEBLOCKREF" {
                dim.reuse_block_ref.parse(c, ctx)?;
            } else {
                ctx.log.warn_unknown_node(name, &node.name);
            }
        }
        Ok(dim)
    }
}
