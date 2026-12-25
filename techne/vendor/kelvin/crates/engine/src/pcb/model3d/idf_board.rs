// Port of KiCad 10.0.8 utils/idftools/idf_parser.cpp (IDF3_BOARD::ReadFile, readBoardFile, readBrdHeader, readBrdSection,
// readBrdDrills, readLibFile, readLibHeader, readLibSection, IDF3_COMP_OUTLINE_DATA::readPlaceData), idf_outlines.cpp
// (BOARD_OUTLINE::readData and OTHER_OUTLINE::readData) and idf_common.cpp (IDF_DRILL_DATA::read). The sections that the
// 3D plugin does not draw (route and place outlines, keepouts, regions, notes) are skipped up to their end line.

use std::collections::BTreeMap;

use super::idf_outlines::{get_idf_string, invalid, read_data, read_outlines, stream_double, CompOutline, IdfError, Lines};
use crate::pcb::export::idf_common::{compare_token, IdfOutline, IdfUnit, IDF_MIN_DIA_MM, IDF_THOU_TO_MM};

const IDF_MIN_DIA_THOU: f64 = 0.00039;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    V2,
    V3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    Unplaced,
    Placed,
    Mcad,
    Ecad,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrillHole {
    pub diameter: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub bottom: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub uid: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub angle: f64,
}

#[derive(Debug)]
pub struct Component {
    pub drills: Vec<DrillHole>,
    pub position: Option<Position>,
    placement: Placement,
    pub outlines: Vec<Placed>,
}

#[derive(Debug)]
pub struct OtherOutline {
    pub thickness: f64,
    pub bottom: bool,
    pub outlines: Vec<IdfOutline>,
}

#[derive(Debug)]
pub struct IdfBoard {
    pub thickness: f64,
    pub outline: Vec<IdfOutline>,
    pub drills: Vec<DrillHole>,
    pub components: BTreeMap<String, Component>,
    pub others: BTreeMap<String, OtherOutline>,
    pub library: BTreeMap<String, CompOutline>,
}

struct Reader<'a> {
    lines: Lines<'a>,
    version: Version,
    unit: IdfUnit,
}

fn error(message: &str) -> IdfError {
    IdfError(message.to_owned())
}

fn token_at(line: &str, index: &mut usize) -> Option<(String, bool)> {
    let (mut token, mut quoted) = (String::new(), false);
    get_idf_string(line, &mut token, &mut quoted, index).then_some((token, quoted))
}

fn parse_version(token: &str) -> Result<Version, IdfError> {
    match token {
        "3.0" | "3." | "3" => Ok(Version::V3),
        "2.0" | "2." | "2" => Ok(Version::V2),
        _ => Err(IdfError(format!("unsupported IDF version\n* Expecting version to be a variant of '3.0', '2.0' (value: '{token}')\n"))),
    }
}

fn header(lines: &mut Lines, file_type: &str) -> Result<Version, IdfError> {
    let first = lines.fetch().ok_or_else(|| error("problems reading header"))?;
    if first.comment || !compare_token(".HEADER", &first.text) {
        return Err(error("invalid IDF file\n* Violation of specification: first line must be .HEADER"));
    }
    let record = lines.fetch().ok_or_else(|| error("problems reading header, RECORD 2"))?;
    if record.comment {
        return Err(error("invalid IDF file\n* Violation of specification: comment within .HEADER section"));
    }
    let mut at = 0;
    let (kind, quoted) = token_at(&record.text, &mut at).ok_or_else(|| error("no file type"))?;
    if quoted || !compare_token(file_type, &kind) {
        return Err(IdfError(format!("invalid IDF file\n* Expecting string: {file_type}")));
    }
    let (version, quoted) = token_at(&record.text, &mut at).ok_or_else(|| error("HEADER section, RECORD 2: no FIELD 2"))?;
    if quoted {
        return Err(error("IDF Version must not be in quotes"));
    }
    let version = parse_version(&version)?;
    for what in ["Source System", "Date", "Board File Version"] {
        token_at(&record.text, &mut at).ok_or_else(|| IdfError(format!("HEADER section, RECORD 2: no {what} string")))?;
    }
    Ok(version)
}

fn end_header(lines: &mut Lines) -> Result<(), IdfError> {
    let line = lines.fetch().ok_or_else(|| error("problems reading header"))?;
    if line.comment || !compare_token(".END_HEADER", &line.text) {
        return Err(IdfError(format!("invalid IDF file\n* Violation of specification: expected .END_HEADER\n* line: '{}'", line.text)));
    }
    Ok(())
}

fn read_library(text: &str) -> Result<BTreeMap<String, CompOutline>, IdfError> {
    let mut lines = Lines::new(text);
    header(&mut lines, "LIBRARY_FILE")?;
    end_header(&mut lines)?;
    let mut library = BTreeMap::new();
    while let Some(line) = lines.fetch() {
        if line.comment {
            continue;
        }
        let mut at = 0;
        let Some((token, quoted)) = token_at(&line.text, &mut at) else { continue };
        if quoted || !(compare_token(".ELECTRICAL", &token) || compare_token(".MECHANICAL", &token)) {
            return Err(IdfError(format!("faulty IDF library file\n* Expecting .ELECTRICAL or .MECHANICAL, got '{}'\n", line.text)));
        }
        let outline = read_data(&mut lines, &line.text)?;
        library.entry(outline.uid()).or_insert(outline);
    }
    Ok(library)
}

fn to_mm(unit: IdfUnit, value: f64) -> f64 {
    if unit == IdfUnit::Thou {
        value * IDF_THOU_TO_MM
    } else {
        value
    }
}

fn number(token: Option<(String, bool)>, what: &str) -> Result<f64, IdfError> {
    let (token, quoted) = token.ok_or_else(|| IdfError(format!("missing {what}")))?;
    if quoted {
        return Err(IdfError(format!("{what} must not be in quotes")));
    }
    stream_double(&token).ok_or_else(|| IdfError(format!("{what} is not numeric")))
}

impl Reader<'_> {
    fn next_line(&mut self, section: &str) -> Result<String, IdfError> {
        let line = self.lines.fetch().ok_or_else(|| IdfError(format!("premature end of {section}")))?;
        if line.comment {
            return Err(IdfError(format!("invalid IDF file\n* Violation of specification: comment within {section}")));
        }
        Ok(line.text)
    }

    fn skip_to(&mut self, end: &str) {
        while let Some(line) = self.lines.fetch() {
            if !line.comment && compare_token(end, &line.text) {
                return;
            }
        }
    }

    fn end_line(&mut self, end: &str) -> Result<(), IdfError> {
        let line = self.next_line(end)?;
        if compare_token(end, &line) {
            Ok(())
        } else {
            Err(invalid(&format!("no {end} found"), &line))
        }
    }

    fn board_outline(&mut self) -> Result<(f64, Vec<IdfOutline>), IdfError> {
        let line = self.next_line("the .BOARD_OUTLINE section")?;
        let mut at = 0;
        let mut thickness = to_mm(self.unit, number(token_at(&line, &mut at), "thickness")?);
        if thickness == 0.0 {
            thickness = 1.6;
        } else if thickness < 0.0 {
            thickness = -thickness;
        }
        let outlines = read_outlines(&mut self.lines, self.unit, false)?;
        self.end_line(".END_BOARD_OUTLINE")?;
        Ok((thickness, outlines))
    }

    fn other_outline(&mut self) -> Result<(String, OtherOutline), IdfError> {
        let line = self.next_line("the .OTHER_OUTLINE section")?;
        let mut at = 0;
        let (identifier, _) = token_at(&line, &mut at).ok_or_else(|| error("no outline identifier"))?;
        let thickness = to_mm(self.unit, number(token_at(&line, &mut at), "thickness")?);
        let bottom = if self.version == Version::V2 {
            false
        } else {
            let (side, _) = token_at(&line, &mut at).ok_or_else(|| error("no board side"))?;
            if compare_token("TOP", &side) {
                false
            } else if compare_token("BOTTOM", &side) {
                true
            } else {
                return Err(IdfError(format!("invalid board side '{side}'")));
            }
        };
        let outlines = read_outlines(&mut self.lines, self.unit, false)?;
        self.end_line(".END_OTHER_OUTLINE")?;
        Ok((identifier, OtherOutline { thickness, bottom, outlines }))
    }

    fn drills(&mut self, board: &mut IdfBoard) -> Result<(), IdfError> {
        loop {
            let line = self.next_line("the .DRILLED_HOLES section")?;
            let mut at = 0;
            let (first, quoted) = token_at(&line, &mut at).ok_or_else(|| error("missing drill diameter"))?;
            if quoted {
                return Err(error("drill diameter must not be in quotes"));
            }
            if compare_token(".END_DRILLED_HOLES", &first) {
                return Ok(());
            }
            let diameter = stream_double(&first).ok_or_else(|| error("drill diameter is not numeric"))?;
            let minimum = if self.unit == IdfUnit::Mm { IDF_MIN_DIA_MM } else { IDF_MIN_DIA_THOU };
            if diameter < minimum {
                return Err(IdfError(format!("Invalid drill diameter (too small): '{first}'")));
            }
            let x = number(token_at(&line, &mut at), "X position")?;
            let y = number(token_at(&line, &mut at), "Y position")?;
            if self.version == Version::V3 {
                let (plating, _) = token_at(&line, &mut at).ok_or_else(|| error("missing PLATING for drilled hole"))?;
                if !compare_token("PTH", &plating) && !compare_token("NPTH", &plating) {
                    return Err(error("invalid PLATING for drilled hole"));
                }
            }
            let (first_token, _) = token_at(&line, &mut at).ok_or_else(|| error("missing REFDES or HOLE TYPE for drilled hole"))?;
            let (second_token, _) = token_at(&line, &mut at).ok_or_else(|| error("missing REFDES or HOLE TYPE for drilled hole"))?;
            let refdes = if self.version == Version::V3 { first_token } else { second_token };
            if self.version == Version::V3 {
                let (owner, _) = token_at(&line, &mut at).ok_or_else(|| error("missing OWNER for drilled hole"))?;
                if !["UNOWNED", "ECAD", "MCAD"].iter().any(|name| compare_token(name, &owner)) {
                    return Err(error("invalid OWNER for drilled hole"));
                }
            }
            let hole = DrillHole { diameter: to_mm(self.unit, diameter), x: to_mm(self.unit, x), y: to_mm(self.unit, y) };
            if compare_token("BOARD", &refdes) || compare_token("PANEL", &refdes) {
                board.drills.push(hole);
            } else {
                board.components.entry(refdes).or_insert_with(Component::new).drills.push(hole);
            }
        }
    }

    fn placements(&mut self, board: &mut IdfBoard) -> Result<(), IdfError> {
        let mut counter = 0;
        loop {
            let first = self.next_line("the .PLACEMENT section")?;
            let mut at = 0;
            let (geometry, quoted) = token_at(&first, &mut at).ok_or_else(|| error("missing geometry name"))?;
            if !quoted && compare_token(".END_PLACEMENT", &geometry) {
                return Ok(());
            }
            let (part, _) = token_at(&first, &mut at).ok_or_else(|| error("missing part name"))?;
            let (refdes, _) = token_at(&first, &mut at).ok_or_else(|| error("missing reference designator"))?;
            let refdes = if compare_token("NOREFDES", &refdes) {
                counter += 1;
                format!("NOREFDESn{}", counter - 1)
            } else if compare_token("BOARD", &refdes) || compare_token("PANEL", &refdes) || refdes.is_empty() {
                return Err(error("unsupported or empty reference designator (a panel file?)"));
            } else {
                refdes
            };
            let second = self.next_line("the .PLACEMENT section")?;
            let mut at = 0;
            let (x, y) = (number(token_at(&second, &mut at), "X offset")?, number(token_at(&second, &mut at), "Y offset")?);
            let z = if self.version == Version::V3 { number(token_at(&second, &mut at), "Z offset")? } else { 0.0 };
            let angle = number(token_at(&second, &mut at), "angle")?;
            let (side, _) = token_at(&second, &mut at).ok_or_else(|| error("missing SIDE"))?;
            let bottom = if compare_token("TOP", &side) {
                false
            } else if compare_token("BOTTOM", &side) {
                true
            } else {
                return Err(IdfError(format!("invalid SIDE value '{side}'")));
            };
            let (state, _) = token_at(&second, &mut at).ok_or_else(|| error("missing PLACEMENT value"))?;
            let placement = if compare_token("PLACED", &state) {
                Placement::Placed
            } else if compare_token("UNPLACED", &state) {
                Placement::Unplaced
            } else if self.version == Version::V3 && compare_token("MCAD", &state) {
                Placement::Mcad
            } else if self.version == Version::V3 && compare_token("ECAD", &state) {
                Placement::Ecad
            } else if self.version == Version::V2 && compare_token("FIXED", &state) {
                Placement::Mcad
            } else {
                return Err(IdfError(format!("invalid PLACEMENT value '{state}'")));
            };
            let (x, y, z) = (to_mm(self.unit, x), to_mm(self.unit, y), to_mm(self.unit, z));
            let (mut x, mut y, mut angle_offset) = (x, y, angle);
            let component = board.components.entry(refdes).or_insert_with(Component::new);
            match component.position {
                Some(position) => {
                    if position.bottom != bottom {
                        return Err(error("inconsistent PLACEMENT data: the SIDE value has changed"));
                    }
                    x -= position.x;
                    y -= position.y;
                    angle_offset -= position.angle;
                    if component.placement != placement {
                        return Err(error("inconsistent PLACEMENT data: the PLACEMENT value has changed"));
                    }
                }
                None => {
                    component.position = Some(Position { x, y, angle, bottom });
                    component.placement = placement;
                    x = 0.0;
                    y = 0.0;
                    angle_offset = 0.0;
                }
            }
            component.outlines.push(Placed { uid: format!("{geometry}_{part}"), x, y, z, angle: angle_offset });
        }
    }
}

impl Component {
    fn new() -> Component {
        Component { drills: Vec::new(), position: None, placement: Placement::Unplaced, outlines: Vec::new() }
    }
}

const SKIPPED: [(&str, &str); 6] = [
    (".ROUTE_OUTLINE", ".END_ROUTE_OUTLINE"),
    (".PLACE_OUTLINE", ".END_PLACE_OUTLINE"),
    (".ROUTE_KEEPOUT", ".END_ROUTE_KEEPOUT"),
    (".VIA_KEEPOUT", ".END_VIA_KEEPOUT"),
    (".PLACE_KEEPOUT", ".END_PLACE_KEEPOUT"),
    (".PLACE_REGION", ".END_PLACE_REGION"),
];

pub fn read_board(text: &str, library: Option<&str>) -> Result<IdfBoard, IdfError> {
    let library = library.map(read_library).transpose()?.unwrap_or_default();
    let mut lines = Lines::new(text);
    let version = header(&mut lines, "BOARD_FILE")?;
    let name_line = lines.fetch().ok_or_else(|| error("problems reading board header, RECORD 3"))?;
    let mut at = 0;
    token_at(&name_line.text, &mut at).ok_or_else(|| error("HEADER section, RECORD 3, FIELD 1: no Board Name"))?;
    let (unit_token, quoted) = token_at(&name_line.text, &mut at).ok_or_else(|| error("HEADER section, RECORD 3, FIELD 2: no UNIT"))?;
    let unit = if quoted {
        return Err(error("UNIT may not be in quotes"));
    } else if compare_token("MM", &unit_token) {
        IdfUnit::Mm
    } else if compare_token("THOU", &unit_token) {
        IdfUnit::Thou
    } else {
        return Err(IdfError(format!("HEADER section, RECORD 3, FIELD 2: expecting MM or THOU (got '{unit_token}')")));
    };
    end_header(&mut lines)?;
    let mut reader = Reader { lines, version, unit };
    let mut board = IdfBoard { thickness: 1.6, outline: Vec::new(), drills: Vec::new(), components: BTreeMap::new(), others: BTreeMap::new(), library };
    let mut seen_outline = false;
    while let Some(line) = reader.lines.fetch() {
        if line.comment {
            continue;
        }
        let mut at = 0;
        let Some((token, quoted)) = token_at(&line.text, &mut at) else { continue };
        if quoted {
            return Err(error("section names must not be in quotes"));
        }
        if compare_token(".BOARD_OUTLINE", &token) {
            if seen_outline {
                return Err(error("invalid IDF file: more than one .BOARD_OUTLINE"));
            }
            (board.thickness, board.outline) = reader.board_outline()?;
            seen_outline = true;
        } else if compare_token(".PANEL_OUTLINE", &token) {
            return Err(error("a panel file is not supported"));
        } else if !seen_outline {
            continue;
        } else if compare_token(".OTHER_OUTLINE", &token) {
            let (identifier, other) = reader.other_outline()?;
            board.others.entry(identifier).or_insert(other);
        } else if let Some((_, end)) = SKIPPED.iter().find(|(start, _)| compare_token(start, &token)) {
            reader.skip_to(end);
        } else if compare_token(".DRILLED_HOLES", &token) {
            reader.drills(&mut board)?;
        } else if compare_token(".NOTES", &token) {
            if version == Version::V2 {
                return Err(error("invalid IDFv2 file: NOTES section not in specification"));
            }
            reader.skip_to(".END_NOTES");
        } else if compare_token(".PLACEMENT", &token) {
            reader.placements(&mut board)?;
            return Ok(board);
        }
    }
    if seen_outline {
        Ok(board)
    } else {
        Err(error("problems reading board section"))
    }
}
