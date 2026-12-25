// Port of KiCad 10.0.8 cvpcb/ (the assignment model of cvpcb_mainframe.cpp, auto_associate.cpp, cvpcb_association.h,
// readwrite_dlgs.cpp) with common/netlist_reader/ (the netlist that cvpcb reads) and common/lib_id.cpp.

pub mod associate;
pub mod equ;
pub mod footprints;
pub mod netlist;
pub mod pattern_match;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibId {
    pub library: String,
    pub item: String,
}

const ILLEGAL: [char; 8] = [':', '\t', '\n', '\r', '\\', '<', '>', '"'];

impl LibId {
    pub fn parse(text: &str, fix: bool) -> Result<LibId, usize> {
        let (library, item) = text.split_once(':').map_or(("", text), |(library, item)| (library, item));
        if let Some(at) = library.chars().position(|c| ILLEGAL.contains(&c)) {
            return Err(at);
        }
        let offset = text.len() - item.len();
        let item = if fix {
            item.chars().map(|c| if ILLEGAL.contains(&c) { '_' } else { c }).collect()
        } else if let Some(at) = item.find(ILLEGAL) {
            return Err(offset + at);
        } else {
            item.to_string()
        };
        Ok(LibId { library: library.to_string(), item })
    }

    pub fn format(&self) -> String {
        if self.library.is_empty() { self.item.clone() } else { format!("{}:{}", self.library, self.item) }
    }

    pub fn is_valid(&self) -> bool {
        !self.library.is_empty() && !self.item.is_empty()
    }

    pub fn is_legacy(&self) -> bool {
        self.library.is_empty() && !self.item.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.library.is_empty() && self.item.is_empty()
    }
}
