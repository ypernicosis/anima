// Port of KiCad 10.0.8 pcbnew/pcb_marker.cpp: the marker that the IPC API command InjectDrcError puts on a board.

use crate::geom::V2;
use crate::kiid::Kiid;

use super::drc::code::DrcCode;

#[derive(Debug, Clone, PartialEq)]
pub struct PcbMarker {
    pub uuid: Kiid,
    pub code: DrcCode,
    pub message: String,
    pub items: Vec<Kiid>,
    pub position: V2,
    pub layer: i32,
}
