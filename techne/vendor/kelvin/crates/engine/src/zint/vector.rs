// Port of zint 2.15.0.9 backend/vector.c (plot_vector: the rectangle rows of a symbol without whitespace, text, or guard bars, then
// vector_reduce_rectangles and vector_scale at the default scale of 1).

use super::common::Symbol;
use super::{error, ZintError};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn large_bar_height(symbol: &mut Symbol) -> f32 {
    let mut fixed_height = 0.0f32;
    let mut zero_count = 0;
    for i in 0..symbol.rows {
        let height = symbol.row_height_at(i);
        if height != 0.0 {
            fixed_height += height;
        } else {
            zero_count += 1;
        }
    }
    if zero_count == 0 {
        return 0.0;
    }
    let large_bar_height = (symbol.height - fixed_height) / zero_count as f32;
    symbol.height = large_bar_height * zero_count as f32 + fixed_height;
    large_bar_height
}

fn reduce_rectangles(rects: &mut Vec<Rect>) {
    let mut i = 0;
    while i < rects.len() {
        let mut j = i + 1;
        while j < rects.len() {
            let (rect, target) = (rects[i], rects[j]);
            if rect.x == target.x && rect.width == target.width && rect.y + rect.height == target.y {
                rects[i].height += target.height;
                rects.remove(j);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

pub fn plot_vector(symbol: &mut Symbol) -> Result<Vec<Rect>, ZintError> {
    if symbol.rows == 0 {
        return Err(error(697, "No rows"));
    }
    let large_bar_height = large_bar_height(symbol);
    let mut rects = Vec::new();
    let mut yposn = 0.0f32;
    for r in 0..symbol.rows {
        let row_height = if symbol.row_height_at(r) != 0.0 { symbol.row_height_at(r) } else { large_bar_height };
        let mut i = 0;
        while i < symbol.width {
            let fill = symbol.module_is_set(r, i);
            let mut block_width = 1;
            while i + block_width < symbol.width && symbol.module_is_set(r, i + block_width) == fill {
                block_width += 1;
            }
            if fill {
                rects.push(Rect { x: i as f32, y: yposn, width: block_width as f32, height: row_height });
            }
            i += block_width;
        }
        yposn += row_height;
    }
    reduce_rectangles(&mut rects);
    for rect in &mut rects {
        rect.x *= 2.0;
        rect.y *= 2.0;
        rect.width *= 2.0;
        rect.height *= 2.0;
    }
    Ok(rects)
}
