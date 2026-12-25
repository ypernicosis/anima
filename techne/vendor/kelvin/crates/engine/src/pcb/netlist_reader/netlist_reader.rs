// Port of KiCad 10.0.8 pcbnew/netlist_reader/netlist_reader.cpp (GuessNetlistFileType, GetNetlistReader) and the
// reading part of pcbnew/netlist_reader/netlist.cpp (PCB_EDIT_FRAME::ReadNetlistFromFile).

use std::path::Path;

use regex::Regex;

use super::{Netlist, NetlistError, kicad_netlist_reader, legacy_netlist_reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetlistFileType {
    Unknown,
    Orcad,
    Legacy,
    Kicad,
}

pub fn guess_netlist_file_type(text: &str) -> NetlistFileType {
    let orcad = Regex::new(r"(?i)[ ]*\([ \t]+\{+").expect("a valid pattern");
    let legacy = Regex::new(r"(?i)#[ \t]+EESchema[ \t]+Netlist[ \t]+").expect("a valid pattern");
    let kicad = Regex::new(r"[ ]*\(export(\s+\(version)?").expect("a valid pattern");
    for line in text.split_inclusive('\n') {
        if legacy.is_match(line) {
            return NetlistFileType::Legacy;
        } else if kicad.is_match(line) {
            return NetlistFileType::Kicad;
        } else if orcad.is_match(line) {
            return NetlistFileType::Orcad;
        }
    }
    NetlistFileType::Unknown
}

pub fn read_netlist_file(file: &Path) -> Result<Netlist, NetlistError> {
    let bytes = std::fs::read(file).map_err(|_| NetlistError(format!("Cannot open netlist file '{}'.", file.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    match guess_netlist_file_type(&text) {
        NetlistFileType::Legacy | NetlistFileType::Orcad => legacy_netlist_reader::load_netlist(&text),
        NetlistFileType::Kicad => kicad_netlist_reader::parse_netlist(&text),
        NetlistFileType::Unknown => Err(NetlistError(format!("Cannot open netlist file '{}'.", file.display()))),
    }
}
