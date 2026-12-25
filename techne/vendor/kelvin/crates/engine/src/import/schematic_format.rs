// Port of KiCad 10.0.8 eeschema/files-io.cpp (SCH_EDIT_FRAME::OnImportProject: the search for the plugin that CanReadSchematicFile) and eeschema/sch_io/sch_io.cpp (SCH_IO::CanReadSchematicFile).

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchematicFileType {
    Kicad,
    Legacy,
    Altium,
    CadstarArchive,
    Eagle,
    Easyeda,
    EasyedaPro,
    Geda,
    Ltspice,
    Pads,
}

impl SchematicFileType {
    pub fn name(self) -> &'static str {
        match self {
            SchematicFileType::Kicad => "kicad",
            SchematicFileType::Legacy => "legacy",
            SchematicFileType::Altium => "altium",
            SchematicFileType::CadstarArchive => "cadstar",
            SchematicFileType::Eagle => "eagle",
            SchematicFileType::Easyeda => "easyeda",
            SchematicFileType::EasyedaPro => "easyedapro",
            SchematicFileType::Geda => "geda",
            SchematicFileType::Ltspice => "ltspice",
            SchematicFileType::Pads => "pads",
        }
    }
}

impl SchematicFileType {
    pub fn title(self) -> &'static str {
        match self {
            SchematicFileType::Kicad | SchematicFileType::Legacy => "KiCad",
            SchematicFileType::Altium => "Altium",
            SchematicFileType::CadstarArchive => "CADSTAR",
            SchematicFileType::Eagle => "Eagle",
            SchematicFileType::Easyeda => "EasyEDA",
            SchematicFileType::EasyedaPro => "EasyEDA Pro",
            SchematicFileType::Geda => "gEDA",
            SchematicFileType::Ltspice => "LTspice",
            SchematicFileType::Pads => "PADS Logic",
        }
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

fn starts_with_eeschema(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    String::from_utf8_lossy(&bytes).lines().map(str::trim_start).find(|line| !line.is_empty()).is_some_and(|line| line.starts_with("EESchema"))
}

fn geda(path: &Path) -> bool {
    if !has_extension(path, "sch") {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else { return false };
    let text = String::from_utf8_lossy(&bytes);
    let Some(first) = text.lines().next().map(str::trim_start).filter(|line| line.starts_with("v ")) else { return false };
    first.split_whitespace().nth(1).is_some_and(|date| date.len() == 8 && date.parse::<i64>().is_ok_and(|value| value >= 19_700_101))
}

pub fn guess_schematic_file_type(path: &Path) -> Option<SchematicFileType> {
    use super::altium::sch_lib::check_file_header as altium_header;
    use super::eagle::sch_io_eagle::can_read_schematic_file as eagle;
    use super::easyeda::sch::can_read_schematic_file as easyeda;
    use super::easyedapro::pcb::can_read_board as easyeda_pro;
    use super::pads::sch_io::can_read_schematic_file as pads;

    if has_extension(path, "kicad_sch") {
        return Some(SchematicFileType::Kicad);
    }
    if has_extension(path, "sch") && starts_with_eeschema(path) {
        return Some(SchematicFileType::Legacy);
    }
    if has_extension(path, "schdoc") && altium_header(path) {
        return Some(SchematicFileType::Altium);
    }
    if has_extension(path, "csa") {
        return Some(SchematicFileType::CadstarArchive);
    }
    if eagle(path) {
        return Some(SchematicFileType::Eagle);
    }
    if easyeda(path) {
        return Some(SchematicFileType::Easyeda);
    }
    if easyeda_pro(path) {
        return Some(SchematicFileType::EasyedaPro);
    }
    if geda(path) {
        return Some(SchematicFileType::Geda);
    }
    if has_extension(path, "asc") {
        return Some(SchematicFileType::Ltspice);
    }
    if pads(path) {
        return Some(SchematicFileType::Pads);
    }
    None
}
