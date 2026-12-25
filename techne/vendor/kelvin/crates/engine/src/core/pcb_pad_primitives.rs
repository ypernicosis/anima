// Port of KiCad 10.0.8 pcbnew/dialogs/dialog_pad_properties.cpp (the custom shape primitives of a pad: the shapes of the primitive list, without the transform tools and without Bezier curves).

use serde_json::Value as Json;

use crate::geom::V2;
use crate::pcb::padstack::Primitive;
use crate::pcb::polyline::LineChain;
use crate::pcb::shape::{FillType, Shape, ShapeType};

use super::CommandError;

fn bad(reason: &str) -> CommandError {
    CommandError::argument("primitives", reason.to_string())
}

fn point(value: Option<&Json>, name: &str) -> Result<V2, CommandError> {
    let pair = value.and_then(Json::as_array).filter(|pair| pair.len() == 2);
    let invalid = || bad(&format!("`{name}` is a point [x, y] in nanometres"));
    match pair.map(|pair| (pair[0].as_i64(), pair[1].as_i64())) {
        Some((Some(x), Some(y))) => Ok(V2 { x: i32::try_from(x).map_err(|_| invalid())?, y: i32::try_from(y).map_err(|_| invalid())? }),
        _ => Err(invalid()),
    }
}

pub(super) fn build(primitives: &[Json]) -> Result<Vec<Primitive>, CommandError> {
    primitives.iter().map(primitive).collect()
}

fn primitive(entry: &Json) -> Result<Primitive, CommandError> {
    let kind = entry.get("type").and_then(Json::as_str).ok_or_else(|| bad("each primitive has a `type`"))?;
    let width = entry.get("width").and_then(Json::as_i64).unwrap_or(0);
    if !(0..=i64::from(i32::MAX)).contains(&width) {
        return Err(bad("the width is not negative"));
    }
    let filled = entry.get("filled").and_then(Json::as_bool).unwrap_or(false);
    let at = |name: &str| point(entry.get(name), name);
    let mut shape = match kind {
        "segment" => {
            let mut shape = Shape::new(ShapeType::Segment);
            shape.base.start = at("start")?;
            shape.base.end = at("end")?;
            shape
        }
        "rectangle" => {
            let mut shape = Shape::new(ShapeType::Rectangle);
            shape.base.start = at("start")?;
            shape.base.end = at("end")?;
            shape
        }
        "circle" => {
            let mut shape = Shape::new(ShapeType::Circle);
            shape.base.start = at("center")?;
            shape.base.end = at("end")?;
            shape
        }
        "arc" => {
            let mut shape = Shape::new(ShapeType::Arc);
            shape.base.set_arc_geometry(at("start")?, at("mid")?, at("end")?);
            shape
        }
        "polygon" => {
            let corners = entry.get("points").and_then(Json::as_array).ok_or_else(|| bad("a polygon has `points`"))?;
            if corners.len() < 3 {
                return Err(bad("a polygon has at least three points"));
            }
            let mut chain = LineChain::default();
            for corner in corners {
                chain.append(point(Some(corner), "points")?);
            }
            chain.set_closed(true);
            let mut shape = Shape::new(ShapeType::Poly);
            shape.base.poly = vec![vec![chain]];
            shape
        }
        _ => return Err(bad("the type is segment, rectangle, circle, arc or polygon")),
    };
    shape.base.stroke.width = width as i32;
    shape.base.fill = if filled && kind != "segment" && kind != "arc" { FillType::FilledShape } else { FillType::NoFill };
    Ok(Primitive { shape, proxy: false })
}
