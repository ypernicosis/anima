// Port of KiCad 10.0.8 include/core/typeinfo.h (the KICAD_T order that the writer sorts by).

use crate::kiid::Kiid;

use super::barcode::Barcode;
use super::dimension::Dimension;
use super::image::ReferenceImage;
use super::layer::{Lset, PcbLayerId};
use super::shape::Shape;
use super::table::Table;
use super::target::Target;
use super::text::Text;
use super::textbox::TextBox;

pub const PCB_FOOTPRINT_T: i32 = 0;
pub const PCB_PAD_T: i32 = 1;
pub const PCB_SHAPE_T: i32 = 2;
pub const PCB_REFERENCE_IMAGE_T: i32 = 3;
pub const PCB_FIELD_T: i32 = 4;
pub const PCB_GENERATOR_T: i32 = 5;
pub const PCB_TEXT_T: i32 = 6;
pub const PCB_TEXTBOX_T: i32 = 7;
pub const PCB_TABLE_T: i32 = 8;
pub const PCB_TABLECELL_T: i32 = 9;
pub const PCB_TRACE_T: i32 = 10;
pub const PCB_VIA_T: i32 = 11;
pub const PCB_ARC_T: i32 = 12;
pub const PCB_DIMENSION_T: i32 = 14;
pub const PCB_BARCODE_T: i32 = 15;
pub const PCB_DIM_ALIGNED_T: i32 = 16;
pub const PCB_DIM_LEADER_T: i32 = 17;
pub const PCB_DIM_CENTER_T: i32 = 18;
pub const PCB_DIM_RADIAL_T: i32 = 19;
pub const PCB_DIM_ORTHOGONAL_T: i32 = 20;
pub const PCB_TARGET_T: i32 = 21;
pub const PCB_ZONE_T: i32 = 22;
pub const PCB_GROUP_T: i32 = 25;
pub const PCB_POINT_T: i32 = 27;

#[derive(Debug, Clone, PartialEq)]
pub enum Drawing {
    Shape(Shape),
    Text(Box<Text>),
    Dimension(Box<Dimension>),
    Target(Target),
    TextBox(Box<TextBox>),
    ReferenceImage(ReferenceImage),
    Table(Box<Table>),
    Barcode(Barcode),
}

const _: () = assert!(std::mem::size_of::<Drawing>() <= 112);

impl Drawing {
    pub fn kicad_type(&self) -> i32 {
        match self {
            Drawing::Shape(_) => PCB_SHAPE_T,
            Drawing::Text(_) => PCB_TEXT_T,
            Drawing::Dimension(dimension) => dimension.kicad_type(),
            Drawing::Target(_) => PCB_TARGET_T,
            Drawing::TextBox(_) => PCB_TEXTBOX_T,
            Drawing::ReferenceImage(_) => PCB_REFERENCE_IMAGE_T,
            Drawing::Table(_) => PCB_TABLE_T,
            Drawing::Barcode(_) => PCB_BARCODE_T,
        }
    }

    pub fn layer(&self) -> PcbLayerId {
        match self {
            Drawing::Shape(shape) => shape.layer,
            Drawing::Text(text) => text.layer,
            Drawing::Dimension(dimension) => dimension.text.layer,
            Drawing::Target(target) => target.layer,
            Drawing::TextBox(textbox) => textbox.layer,
            Drawing::ReferenceImage(image) => image.layer,
            Drawing::Table(table) => table.layer,
            Drawing::Barcode(barcode) => barcode.layer,
        }
    }

    pub fn layer_set(&self) -> Lset {
        match self {
            Drawing::Shape(shape) => shape.layer_set(),
            _ => Lset::of(&[self.layer()]),
        }
    }

    pub fn uuid(&self) -> Kiid {
        match self {
            Drawing::Shape(shape) => shape.uuid,
            Drawing::Text(text) => text.uuid,
            Drawing::Dimension(dimension) => dimension.text.uuid,
            Drawing::Target(target) => target.uuid,
            Drawing::TextBox(textbox) => textbox.uuid,
            Drawing::ReferenceImage(image) => image.uuid,
            Drawing::Table(table) => table.uuid,
            Drawing::Barcode(barcode) => barcode.uuid,
        }
    }
}
