// Port of KiCad 10.0.8 pcbnew/pcb_point.cpp, with parsePCB_POINT from pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp and format( const PCB_POINT* ) of pcb_io_kicad_sexpr.cpp.

use crate::geom::V2;
use crate::kiid::Kiid;

use super::layer::{PcbLayerId, F_CU};
use super::lexer::{Result, Tok};
use super::out::{iu, xy, Out};
use super::parser::Parser;
use super::units::mm_to_iu;

#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub pos: V2,
    pub size: i32,
    pub layer: PcbLayerId,
    pub locked: bool,
    pub uuid: Kiid,
}

pub fn cmp_points(a: &&Point, b: &&Point) -> bool {
    (a.layer, a.pos.x, a.pos.y, a.size, a.uuid) < (b.layer, b.pos.x, b.pos.y, b.size, b.uuid)
}

impl Parser<'_> {
    pub fn parse_point(&mut self) -> Result<Point> {
        let mut point = Point { pos: V2::default(), size: mm_to_iu(1.0), layer: F_CU, locked: false, uuid: Kiid::random() };
        while self.next()? != Tok::Right {
            if self.lx.cur_tok() == Tok::Left {
                self.next()?;
            }
            if self.is("at") {
                point.pos = V2 { x: self.parse_board_units("point x position")?, y: self.parse_board_units("point y position")? };
                self.need_right()?;
            } else if self.is("size") {
                point.size = self.parse_board_units("point size")?;
                self.need_right()?;
            } else if self.is("layer") {
                point.layer = self.parse_board_item_layer()?;
                self.need_right()?;
            } else if self.is("uuid") {
                point.uuid = self.parse_uuid()?;
            } else {
                return Err(self.lx.expecting("at, size, layer or uuid"));
            }
        }
        Ok(point)
    }
}

impl Out<'_> {
    pub fn format_point(&mut self, point: &Point) {
        self.print(&format!("(point (at {}) (size {})", xy(point.pos), iu(point.size)));
        self.format_layer(point.layer, false);
        self.format_uuid(&point.uuid);
        self.print(")");
    }
}
