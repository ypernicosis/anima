// Port of KiCad 10.0.8 common/bitmap_base.cpp (BITMAP_BASE::updatePPI): the size and the resolution of a PNG, as wxImage gives them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngHeader {
    pub width: u32,
    pub height: u32,
    pub ppi: u32,
}

const DEFAULT_PPI: u32 = 300;

impl PngHeader {
    pub fn read(data: &[u8]) -> Option<PngHeader> {
        let header = crate::sch::wx_image::header(data)?;
        let resolution = header.resolution;
        let ppi = if resolution.x > 1 {
            if resolution.unit == crate::sch::wx_image::RESOLUTION_CM { (f64::from(resolution.x) * 2.54).round() as u32 } else { resolution.x as u32 }
        } else {
            DEFAULT_PPI
        };
        Some(PngHeader { width: header.width, height: header.height, ppi })
    }
}
