// Port of KiCad 10.0.8 3d-viewer/3d_canvas: the board as the 3D viewer builds it.

pub mod board_adapter;
pub mod board_item_ref;
pub mod brd_items;
pub mod layer_items;
pub mod object_2d;
mod outer_polygons;
mod post_machining;

#[derive(Debug, Clone, PartialEq)]
pub struct ViewerError {
    pub message: String,
}

impl ViewerError {
    pub fn unported(what: &str) -> ViewerError {
        ViewerError { message: format!("{what} is not ported to Kelvin's 3D viewer") }
    }
}
