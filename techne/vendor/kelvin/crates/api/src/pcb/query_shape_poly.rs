// Port of KiCad 10.0.8 libs/kimath/src/geometry/shape_poly_set.cpp: the polygon set queries that the Python package pcbnew sends as KelvinQuery.

use kelvin_engine::geom::corner_strategy::CornerStrategy;
use kelvin_engine::geom::shape_line_chain::ShapeLineChain;
use kelvin_engine::geom::shape_poly_set::ShapePolySet;
use kelvin_engine::geom::V2;
use serde_json::{json, Value};

use super::query_shape::{arc_value, box_value, chain_from_value, chain_value, collision, plain, point_value, seg_value, Args, Failure, Outcome};
use crate::server::bad_request;

pub(super) fn strategy(code: i32) -> CornerStrategy {
    match code {
        0 => CornerStrategy::AllowAcuteCorners,
        1 => CornerStrategy::ChamferAcuteCorners,
        2 => CornerStrategy::RoundAcuteCorners,
        3 => CornerStrategy::ChamferAllCorners,
        _ => CornerStrategy::RoundAllCorners,
    }
}

pub(super) fn poly_to_value(poly: &ShapePolySet) -> Value {
    Value::Array(poly.cpolygons().iter().map(|polygon| Value::Array(polygon.iter().map(chain_value).collect())).collect())
}

pub(super) fn poly_from_value(value: &Value) -> Result<ShapePolySet, Failure> {
    let polygons = value.as_array().ok_or_else(|| bad_request("a polygon set is a list of polygons"))?;
    let mut poly = ShapePolySet::new();
    for polygon in polygons {
        let chains = polygon.as_array().ok_or_else(|| bad_request("a polygon is a list of chains"))?;
        let chains = chains.iter().map(chain_from_value).collect::<Result<Vec<ShapeLineChain>, _>>()?;
        poly.add_polygon(&chains);
    }
    Ok(poly)
}

fn mutated(poly: &ShapePolySet, result: Value) -> Outcome {
    Ok((Some(poly_to_value(poly)), result))
}

fn polygon_value(poly: &ShapePolySet, index: i32) -> Value {
    Value::Array(poly.cpolygon(index).iter().map(chain_value).collect())
}

pub(super) fn poly_answer(method: &str, state: &Value, args: &Args) -> Outcome {
    let mut poly = poly_from_value(state)?;
    match method {
        "OutlineCount" => plain(json!(poly.outline_count())),
        "HoleCount" => plain(json!(poly.hole_count(args.int(0)?))),
        "VertexCount" => plain(json!(poly.vertex_count(args.int(0)?, args.int(1)?))),
        "FullPointCount" => plain(json!(poly.full_point_count())),
        "TotalVertices" => plain(json!(poly.total_vertices())),
        "ArcCount" => plain(json!(poly.arc_count())),
        "IsEmpty" => plain(json!(poly.is_empty())),
        "HasHoles" => plain(json!(poly.has_holes())),
        "HasTouchingHoles" => plain(json!(poly.has_touching_holes())),
        "IsSelfIntersecting" => plain(json!(poly.is_self_intersecting())),
        "IsPolygonSelfIntersecting" => plain(json!(poly.is_polygon_self_intersecting(args.int(0)?))),
        "Area" => plain(json!(poly.area())),
        "BBox" => plain(box_value(&poly.bbox(args.int(0)?))),
        "Outline" => plain(chain_value(poly.coutline(args.int(0)?))),
        "Hole" => plain(chain_value(poly.chole(args.int(0)?, args.int(1)?))),
        "Polygon" => plain(polygon_value(&poly, args.int(0)?)),
        "CVertex" => plain(point_value(poly.cvertex(args.int(0)?, args.int(1)?, args.int(2)?))),
        "CVertexGlobal" => match poly.cvertex_global(args.int(0)?) {
            Ok(point) => plain(point_value(point)),
            Err(_) => Err(bad_request("the vertex index is out of range")),
        },
        "Format" => plain(json!(poly.format())),
        "GetArcs" => {
            let mut arcs = Vec::new();
            poly.get_arcs(&mut arcs);
            plain(Value::Array(arcs.iter().map(arc_value).collect()))
        }
        "IsVertexInHole" => plain(json!(poly.is_vertex_in_hole(args.int(0)?))),
        "GetNeighbourIndexes" => plain(json!(poly.get_neighbour_indexes(args.int(0)?).map(|pair| [pair.0, pair.1]))),
        "UnitSet" => plain(poly_to_value(&poly.unit_set(args.int(0)?))),
        "Subset" => plain(poly_to_value(&poly.subset(args.int(0)?, args.int(1)?))),
        "NewOutline" => {
            let index = poly.new_outline();
            mutated(&poly, json!(index))
        }
        "NewHole" => {
            let index = poly.new_hole(args.int(0)?);
            mutated(&poly, json!(index))
        }
        "Append" => {
            let index = poly.append_xy(args.int(0)?, args.int(1)?, args.int(2)?, args.int(3)?, args.flag(4)?);
            mutated(&poly, json!(index))
        }
        "AppendPoint" => {
            poly.append(args.point(0)?, args.int(1)?, args.int(2)?);
            mutated(&poly, Value::Null)
        }
        "AppendArc" => {
            let maximum_error = args.present(3).then(|| args.int(3)).transpose()?;
            let index = poly.append_arc(&args.arc(0)?, args.int(1)?, args.int(2)?, maximum_error);
            mutated(&poly, json!(index))
        }
        "AppendSet" => {
            poly.append_set(&args.poly(0)?);
            mutated(&poly, Value::Null)
        }
        "InsertVertex" => match poly.insert_vertex(args.int(0)?, args.point(1)?) {
            Ok(()) => mutated(&poly, Value::Null),
            Err(_) => Err(bad_request("the vertex index is out of range")),
        },
        "AddOutline" => {
            let index = poly.add_outline(&args.chain(0)?);
            mutated(&poly, json!(index))
        }
        "AddHole" => {
            let index = poly.add_hole(&args.chain(0)?, args.int(1)?);
            mutated(&poly, json!(index))
        }
        "RemoveAllContours" => {
            poly.remove_all_contours();
            mutated(&poly, Value::Null)
        }
        "RemoveContour" => {
            poly.remove_contour(args.int(0)?, args.int(1)?);
            mutated(&poly, Value::Null)
        }
        "RemoveOutline" => {
            poly.remove_outline(args.int(0)?);
            mutated(&poly, Value::Null)
        }
        "RemoveNullSegments" => {
            let count = poly.remove_null_segments();
            mutated(&poly, json!(count))
        }
        "DeletePolygon" => {
            poly.delete_polygon(args.int(0)?);
            mutated(&poly, Value::Null)
        }
        "RemoveVertex" => match poly.remove_vertex_global(args.int(0)?) {
            Ok(()) => mutated(&poly, Value::Null),
            Err(_) => Err(bad_request("the vertex index is out of range")),
        },
        "SetVertex" => match poly.set_vertex_global(args.int(0)?, args.point(1)?) {
            Ok(()) => mutated(&poly, Value::Null),
            Err(_) => Err(bad_request("the vertex index is out of range")),
        },
        "ClearArcs" => {
            poly.clear_arcs();
            mutated(&poly, Value::Null)
        }
        "SimplifyOutlines" => {
            poly.simplify_outlines(args.int(0)?);
            mutated(&poly, Value::Null)
        }
        "Simplify" => {
            poly.simplify();
            mutated(&poly, Value::Null)
        }
        "Fracture" => {
            poly.fracture(args.flag(0)?);
            mutated(&poly, Value::Null)
        }
        "Unfracture" => {
            poly.unfracture();
            mutated(&poly, Value::Null)
        }
        "NormalizeAreaOutlines" => {
            let count = poly.normalize_area_outlines();
            mutated(&poly, json!(count))
        }
        "BooleanAdd" => {
            poly.boolean_add(&args.poly(0)?);
            mutated(&poly, Value::Null)
        }
        "BooleanSubtract" => {
            poly.boolean_subtract(&args.poly(0)?);
            mutated(&poly, Value::Null)
        }
        "BooleanIntersection" => {
            poly.boolean_intersection(&args.poly(0)?);
            mutated(&poly, Value::Null)
        }
        "BooleanXor" => {
            poly.boolean_xor(&args.poly(0)?);
            mutated(&poly, Value::Null)
        }
        "BooleanAddFrom" => {
            poly.boolean_add_from(&args.poly(0)?, &args.poly(1)?);
            mutated(&poly, Value::Null)
        }
        "BooleanSubtractFrom" => {
            poly.boolean_subtract_from(&args.poly(0)?, &args.poly(1)?);
            mutated(&poly, Value::Null)
        }
        "BooleanIntersectionFrom" => {
            poly.boolean_intersection_from(&args.poly(0)?, &args.poly(1)?);
            mutated(&poly, Value::Null)
        }
        "BooleanXorFrom" => {
            poly.boolean_xor_from(&args.poly(0)?, &args.poly(1)?);
            mutated(&poly, Value::Null)
        }
        "Inflate" => {
            poly.inflate(args.int(0)?, strategy(args.int(1)?), args.int(2)?, args.flag(3)?);
            mutated(&poly, Value::Null)
        }
        "OffsetLineChain" => {
            poly.offset_line_chain(&args.chain(0)?, args.int(1)?, strategy(args.int(2)?), args.int(3)?, args.flag(4)?);
            mutated(&poly, Value::Null)
        }
        "CollideVertex" => plain(json!(poly.collide_vertex(args.point(0)?, None, args.int(1)?))),
        "CollideEdge" => plain(json!(poly.collide_edge(args.point(0)?, None, args.int(1)?))),
        "Deflate" => {
            poly.deflate(args.int(0)?, strategy(args.int(1)?), args.int(2)?);
            mutated(&poly, Value::Null)
        }
        "InflateWithLinkedHoles" => {
            poly.inflate_with_linked_holes(args.int(0)?, strategy(args.int(1)?), args.int(2)?);
            mutated(&poly, Value::Null)
        }
        "Move" => {
            poly.move_by(args.point(0)?);
            mutated(&poly, Value::Null)
        }
        "Rotate" => {
            poly.rotate(args.angle(0)?, args.point(1)?);
            mutated(&poly, Value::Null)
        }
        "Mirror" => {
            poly.mirror(args.point(0)?, args.flip(1)?);
            mutated(&poly, Value::Null)
        }
        "Scale" => {
            poly.scale(args.float(0)?, args.float(1)?, args.point(2)?);
            mutated(&poly, Value::Null)
        }
        "Contains" => plain(json!(poly.contains(args.point(0)?, args.int(1)?, args.int(2)?, args.flag(3)?))),
        "PointInside" => plain(json!(poly.point_inside(args.point(0)?, args.int(1)?, args.flag(2)?))),
        "PointOnEdge" => plain(json!(poly.point_on_edge(args.point(0)?, args.int(1)?))),
        "Distance" => plain(json!(poly.distance(args.point(0)?))),
        "SquaredDistance" => plain(json!(poly.squared_distance(args.point(0)?, args.flag(1)?))),
        "CollidePoint" => {
            let (mut actual, mut location) = (0, V2::ZERO);
            let hit = poly.collide_point(args.point(0)?, args.int(1)?, Some(&mut actual), Some(&mut location));
            plain(collision(hit, actual, location))
        }
        "CollideSeg" => {
            let (mut actual, mut location) = (0, V2::ZERO);
            let hit = poly.collide_seg(&args.seg(0)?, args.int(1)?, Some(&mut actual), Some(&mut location));
            plain(collision(hit, actual, location))
        }
        "TransformToPolygon" => {
            let mut buffer = ShapePolySet::new();
            poly.transform_to_polygon(&mut buffer, args.int(0)?, args.error_loc(1)?);
            plain(poly_to_value(&buffer))
        }
        "Chamfer" => plain(poly_to_value(&poly.chamfer(args.int(0)?))),
        "Fillet" => plain(poly_to_value(&poly.fillet(args.int(0)?, args.int(1)?))),
        "ChamferPolygon" => {
            let polygon = poly.chamfer_polygon(args.long(0)? as u32, args.int(1)?);
            plain(Value::Array(polygon.iter().map(chain_value).collect()))
        }
        "FilletPolygon" => {
            let polygon = poly.fillet_polygon(args.long(0)? as u32, args.int(1)?, args.int(2)?);
            plain(Value::Array(polygon.iter().map(chain_value).collect()))
        }
        "CacheTriangulation" => {
            poly.cache_triangulation(args.flag(0)?, args.flag(1)?);
            plain(json!({ "count": poly.triangulated_poly_count() }))
        }
        "SquaredDistanceToPolygon" => {
            let mut nearest = V2::ZERO;
            let distance = if args.is_seg(0) {
                poly.squared_distance_to_polygon_seg(&args.seg(0)?, args.int(1)?, Some(&mut nearest))
            } else {
                poly.squared_distance_to_polygon(args.point(0)?, args.int(1)?, Some(&mut nearest))
            };
            plain(json!({ "distance": distance, "nearest": point_value(nearest) }))
        }
        "SquaredDistanceToSeg" => {
            let mut nearest = V2::ZERO;
            let distance = poly.squared_distance_to_seg(&args.seg(0)?, Some(&mut nearest));
            plain(json!({ "distance": distance, "nearest": point_value(nearest) }))
        }
        "AddPolygon" => {
            let chains = args.0.first().and_then(Value::as_array).ok_or_else(|| bad_request("a polygon is a list of chains"))?.iter().map(chain_from_value).collect::<Result<Vec<ShapeLineChain>, _>>()?;
            let index = poly.add_polygon(&chains);
            mutated(&poly, json!(index))
        }
        "BuildPolysetFromOrientedPaths" => {
            let chains = args.0.first().and_then(Value::as_array).ok_or_else(|| bad_request("the paths are a list of chains"))?.iter().map(chain_from_value).collect::<Result<Vec<ShapeLineChain>, _>>()?;
            poly.build_polyset_from_oriented_paths(&chains, args.flag(1)?);
            mutated(&poly, Value::Null)
        }
        "RebuildHolesFromContours" => {
            poly.rebuild_holes_from_contours();
            mutated(&poly, Value::Null)
        }
        "HatchLines" => {
            let slopes: Vec<f64> = args.0.first().and_then(Value::as_array).map(|values| values.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
            let lines = poly.generate_hatch_lines(&slopes, args.int(1)?, args.int(2)?);
            plain(Value::Array(lines.iter().map(seg_value).collect()))
        }
        other => Err(bad_request(format!("the polygon set has no method {other}"))),
    }
}
