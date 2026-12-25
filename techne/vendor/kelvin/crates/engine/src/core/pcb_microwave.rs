// Port of KiCad 10.0.8 pcbnew/microwave/microwave_tool.cpp, microwave_footprint.cpp, microwave_polygon.cpp and microwave_inductor.cpp
// (the footprints that the Microwave tools create; the dialogs become arguments and the placement is the `at` point).

use crate::core::FileArg;
use crate::geom::V2;
use crate::geom::util::ki_round;
use crate::pcb::footprint::{FP_EXCLUDE_FROM_BOM, FP_EXCLUDE_FROM_POS_FILES, Footprint};
use crate::pcb::footprint_editor::{DefaultTextItem, EditorDesignSettings, create_new_footprint};
use crate::pcb::item::Drawing;
use crate::pcb::layer::{F_CU, F_FAB, F_SILKS, Lset};
use crate::pcb::pad::{Pad, PadAttrib};
use crate::pcb::padstack::{PadShape, Primitive};
use crate::pcb::polyline::{LineChain, arc_to_segment_count};
use crate::pcb::shape::{ARC_HIGH_DEF, FillType, LineStyle, Shape, ShapeType, Stroke};
use crate::pcb::text::FieldId;
use crate::pcb::trigo::{ANGLE_90, EdaAngle, rotate_point, rotate_point_about};
use crate::pcb::units::mm_to_iu;
use crate::project::Project;

use super::args::{ArgDef, ArgKind, Args};
use super::commands::CommandDef;
use super::commit::Commit;
use super::design::{DocId, Item};
use super::pcb_item::{BoardItem, move_footprint};
use super::pcb_text::graphics_defaults;
use super::CommandError;

const TRACK_WIDTH: ArgDef = ArgDef::new("track_width", ArgKind::Integer, "The pad width in nanometres. Omit for the current track width of the router, or the default net class width when the router follows the net class (0.2 mm if it sets none).");

pub(super) const ADD_GAP: CommandDef = CommandDef {
    name: "board.add_microwave_gap",
    effects: &[],
    title: "Add microwave gap",
    description: "Adds the footprint `muwave_gap` that Draw Microwave Gaps places: two square pads with the gap between them, \
                  centred on `at`. The `size` of the gap is the current track width of the router when it is not given.",
    args: &[
        ArgDef::new("at", ArgKind::Point, "The position of the footprint centre, [x, y] in nanometres; omit for [0, 0].").default("[0, 0]"),
        ArgDef::new("size", ArgKind::Integer, "The distance between the two pads in nanometres. Omit to use the track width."),
        TRACK_WIDTH,
    ],
    kicad_actions: &["pcbnew.MicrowaveTool.createGap"],
    run: add_gap,
};

pub(super) const ADD_STUB: CommandDef = CommandDef {
    name: "board.add_microwave_stub",
    effects: &[],
    title: "Add microwave stub",
    description: "Adds the footprint `muwave_stub` that Draw Microwave Stubs places: a square pad and a pad of the stub `size` \
                  beside it, on `at`.",
    args: &[
        ArgDef::new("at", ArgKind::Point, "The position of the footprint centre, [x, y] in nanometres; omit for [0, 0].").default("[0, 0]"),
        ArgDef::new("size", ArgKind::Integer, "The height of the stub pad in nanometres. Omit to use the track width."),
        TRACK_WIDTH,
    ],
    kicad_actions: &["pcbnew.MicrowaveTool.createStub"],
    run: add_stub,
};

pub(super) const ADD_STUB_ARC: CommandDef = CommandDef {
    name: "board.add_microwave_stub_arc",
    effects: &[],
    title: "Add microwave arc stub",
    description: "Adds the footprint `muwave_arcstub` that Draw Microwave Arc Stubs places: one custom pad with a fan of the given \
                  `radius` and `angle` in degrees (a negative angle counts as its absolute value, an angle over 180 as 180).",
    args: &[
        ArgDef::new("at", ArgKind::Point, "The position of the footprint, [x, y] in nanometres; omit for [0, 0].").default("[0, 0]"),
        ArgDef::new("radius", ArgKind::Integer, "The radius of the arc stub in nanometres. Omit to use the track width."),
        ArgDef::new("angle", ArgKind::Number, "The angle of the fan in degrees; its absolute value is used, at most 180.").default("0"),
        TRACK_WIDTH,
    ],
    kicad_actions: &["pcbnew.MicrowaveTool.createStubArc"],
    run: add_stub_arc,
};

pub(super) const ADD_POLYGON: CommandDef = CommandDef {
    name: "board.add_microwave_polygon",
    effects: &[],
    title: "Add microwave polygonal shape",
    description: "Adds the footprint `muwave_polygon` that Draw Microwave Polygonal Shapes places, from a shape description file \
                  (`Unit=`, `XScale=`, `YScale=` and the normalised points between `$COORD` and `$ENDCOORD`). The size of the \
                  shape comes from the scales of the file, as in KiCad, whose size fields do not take part.",
    args: &[
        ArgDef::new("at", ArgKind::Point, "The position of the footprint; the origin when it is not given.").default("[0, 0]"),
        ArgDef::new("file", ArgKind::Text, "The path of the shape description file.").file(FileArg::Path).required(),
        ArgDef::new("shape", ArgKind::Text, "Normal, symmetrical or mirrored.").default("\"normal\"").values(&["normal", "symmetrical", "mirrored"]),
        TRACK_WIDTH,
    ],
    kicad_actions: &["pcbnew.MicrowaveTool.createFunctionShape"],
    run: add_polygon,
};

pub(super) const ADD_INDUCTOR: CommandDef = CommandDef {
    name: "board.add_microwave_inductor",
    effects: &[],
    title: "Add microwave inductor",
    description: "Adds the footprint `mw_inductor` that Draw Microwave Lines builds between two points: an S-shaped coil of track \
                  segments of the given `length`, with a pad at each end. The length is the distance of the two points when it is \
                  not given.",
    args: &[
        ArgDef::new("start", ArgKind::Point, "The first end of the coil (pad 2), [x, y] in nanometres.").required(),
        ArgDef::new("end", ArgKind::Point, "The second end of the coil (pad 1), [x, y] in nanometres.").required(),
        ArgDef::new("length", ArgKind::Integer, "The length of the coil track in nanometres, not less than the distance from start to end. Omit for that straight distance."),
        ArgDef::new("name", ArgKind::Text, "The component value, which is also the name of the footprint.").default("\"L\""),
        TRACK_WIDTH,
    ],
    kicad_actions: &["pcbnew.MicrowaveTool.createLine"],
    run: add_inductor,
};

fn add_gap(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let width = track_width(commit, args);
    let gap = args.opt_int("size").map(to_i32).transpose()?.unwrap_or(width);
    let mut footprint = base_footprint(commit, "muwave_gap", width, 2, width);
    let offset_x = -(gap + pad_size(&footprint.pads[0]).x) / 2;
    footprint.pads[0].pos.x += offset_x;
    let second_width = pad_size(&footprint.pads[1]).x;
    footprint.pads[1].pos.x += offset_x + gap + second_width;
    place(commit, footprint, args)
}

fn add_stub(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let width = track_width(commit, args);
    let gap = args.opt_int("size").map(to_i32).transpose()?.unwrap_or(width);
    let mut footprint = base_footprint(commit, "muwave_stub", width, 2, width);
    footprint.pads[0].number = "1".to_string();
    let offset_y = -(gap + pad_size(&footprint.pads[0]).y) / 2;
    let second = &mut footprint.pads[1];
    let size_x = pad_size(second).x;
    second.padstack.set_size(V2::new(size_x, gap), F_CU);
    second.pos.y += offset_y;
    place(commit, footprint, args)
}

fn add_stub_arc(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let width = track_width(commit, args);
    let radius = args.opt_int("radius").map(to_i32).transpose()?.unwrap_or(width);
    let mut angle = args.number("angle");
    if angle < 0.0 {
        angle = -angle;
    }
    if angle > 180.0 {
        angle = 180.0;
    }
    let mut footprint = base_footprint(commit, "muwave_arcstub", 0, 1, width);
    let layer = footprint.pads[0].padstack.copper_layer_mut(F_CU);
    layer.shape.shape = PadShape::Custom;
    layer.shape.anchor_shape = PadShape::Rectangle;
    let points = (angle / 5.0) as i32 + 3;
    let mut outline = vec![V2::ZERO];
    let mut theta = EdaAngle(-angle / 2.0);
    for _ in 1..points - 1 {
        outline.push(rotate_point(V2::new(0, -radius), theta));
        theta = EdaAngle(theta.0 + 5.0);
        if theta.0 > angle / 2.0 {
            theta = EdaAngle(angle / 2.0);
        }
    }
    outline.push(outline[0]);
    layer.custom_shapes.push(Primitive { shape: filled_polygon(&outline, F_CU, 0), proxy: false });
    place(commit, footprint, args)
}

fn add_polygon(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let description = std::fs::read_to_string(args.text("file")).map_err(|_| CommandError::Refused("File not found".to_string()))?;
    let mut shape = read_shape_description(&description);
    let mirrored = args.text("shape") == "mirrored";
    if mirrored {
        shape.scale_y = -shape.scale_y;
    }
    let size = V2::new(ki_round(shape.scale_x), ki_round(shape.scale_y));
    if size.x == 0 || size.y == 0 {
        return Err(CommandError::Refused("Shape has a null size.".to_string()));
    }
    if shape.edges.is_empty() {
        return Err(CommandError::Refused("Shape has no points.".to_string()));
    }
    let width = track_width(commit, args);
    let mut footprint = base_footprint(commit, "muwave_polygon", 0, 2, width);
    let offset = V2::new(-size.x / 2, 0);
    footprint.pads[0].pos.x = offset.x;
    footprint.pads[1].pos.x = offset.x + size.x;
    let mut points = vec![V2::new(offset.x, 0)];
    let mut last = V2::ZERO;
    for &(x, y) in &shape.edges {
        last = V2::new(ki_round(x * shape.scale_x), -ki_round(y * shape.scale_y)) + offset;
        points.push(last);
    }
    if last.y != 0 {
        points.push(V2::new(last.x, 0));
    }
    if args.text("shape") == "symmetrical" {
        for index in (0..points.len()).rev() {
            let point = points[index];
            points.push(V2::new(point.x, -point.y));
        }
    }
    footprint.drawings.push(Drawing::Shape(filled_polygon(&points, F_CU, 0)));
    place(commit, footprint, args)
}

fn add_inductor(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let width = track_width(commit, args);
    let [start_x, start_y] = args.point("start");
    let [end_x, end_y] = args.point("end");
    let (start, end) = (V2::new(to_i32(start_x)?, to_i32(start_y)?), V2::new(to_i32(end_x)?, to_i32(end_y)?));
    let min_length = ki_round(f64::from(end.x - start.x).hypot(f64::from(end.y - start.y)));
    let length = args.opt_int("length").map(to_i32).transpose()?.unwrap_or(min_length);
    if length < min_length {
        return Err(CommandError::Refused("Requested length < minimum length".to_string()));
    }
    if start == end && length > 0 {
        return Err(CommandError::Refused("The inductor's start and end are the same point.".to_string()));
    }
    let corners = match build_corners_list_s_shape(start, end, length, width) {
        Ok(corners) => corners,
        Err(SShapeFailure::TooLong) => return Err(CommandError::Refused("Requested length too large".to_string())),
        Err(SShapeFailure::TooShort) => return Err(CommandError::Refused("Requested length too small".to_string())),
        Err(SShapeFailure::NoRepresentation) => return Err(CommandError::Refused("Requested length can't be represented.".to_string())),
    };
    let name = args.text("name");
    if name.is_empty() {
        return Err(CommandError::Refused("The component value is empty.".to_string()));
    }
    let mut footprint = create_footprint(commit, name);
    footprint.fpid.library.clear();
    footprint.fpid.item = "mw_inductor".to_string();
    footprint.attributes = FP_EXCLUDE_FROM_POS_FILES | FP_EXCLUDE_FROM_BOM;
    move_footprint(&mut footprint, end);
    for pair in corners.windows(2) {
        let mut segment = Shape::new(ShapeType::Segment);
        segment.base.start = pair[0];
        segment.base.end = pair[1];
        segment.base.stroke = Stroke::new(width, LineStyle::Solid);
        segment.set_layer(footprint.layer);
        footprint.drawings.push(Drawing::Shape(segment));
    }
    let copper_layers = commit.design().pcb().copper_layer_count;
    let mut pad = Pad::new(footprint.pos, copper_layers);
    pad.number = "1".to_string();
    pad.pos = end;
    pad.padstack.set_size(V2::new(width, width), F_CU);
    pad.padstack.layer_set = Lset::of(&[footprint.layer]);
    pad.set_attribute(PadAttrib::Smd);
    pad.padstack.copper_layer_mut(F_CU).shape.shape = PadShape::Circle;
    let mut second = pad.clone();
    second.uuid = crate::kiid::Kiid::random();
    second.number = "2".to_string();
    second.pos = start;
    footprint.pads.push(pad);
    footprint.pads.push(second);
    let middle = V2::new((start.x + end.x) / 2, (start.y + end.y) / 2);
    for (id, direction) in [(FieldId::Reference, -1), (FieldId::Value, 1)] {
        if let Some(field) = footprint.fields.iter_mut().find(|field| field.id == id) {
            field.text.base.pos = V2::new(middle.x, middle.y + direction * field.text.base.size.y);
        }
    }
    commit.add(DocId::Board, Item::Board(BoardItem::Footprint(footprint)))
}

fn pad_size(pad: &Pad) -> V2 {
    pad.padstack.copper_layer(F_CU).shape.size
}

fn to_i32(value: i64) -> Result<i32, CommandError> {
    i32::try_from(value).map_err(|_| CommandError::Refused("A value is out of range.".to_string()))
}

fn track_width(commit: &Commit, args: &Args) -> i32 {
    if let Some(width) = args.opt_int("track_width").and_then(|width| i32::try_from(width).ok()) {
        return width;
    }
    if let Some(width) = commit.current_track_width() {
        return width;
    }
    let default = commit.design().net_settings.as_ref().and_then(|settings| settings.classes.iter().find(|class| class.is_default())).and_then(|class| class.track_width);
    mm_to_iu(default.unwrap_or(0.2))
}

fn place(commit: &mut Commit, mut footprint: Footprint, args: &Args) -> Result<(), CommandError> {
    let [x, y] = args.point("at");
    move_footprint(&mut footprint, V2::new(to_i32(x)?, to_i32(y)?));
    commit.add(DocId::Board, Item::Board(BoardItem::Footprint(footprint)))
}

fn board_settings(project: Option<&Project>) -> EditorDesignSettings {
    let defaults = graphics_defaults(project);
    EditorDesignSettings {
        line_thickness: defaults.each_ref().map(|each| each.line_thickness),
        text_size: defaults.each_ref().map(|each| each.text_size),
        text_thickness: defaults.each_ref().map(|each| each.text_thickness),
        text_italic: defaults.each_ref().map(|each| each.text_italic),
        text_upright: defaults.each_ref().map(|each| each.text_upright),
        default_text_items: vec![
            DefaultTextItem { text: "REF**".to_string(), visible: true, layer: F_SILKS },
            DefaultTextItem { text: String::new(), visible: true, layer: F_FAB },
            DefaultTextItem { text: "${REFERENCE}".to_string(), visible: true, layer: F_FAB },
        ],
        user_layer_count: 4,
        user_layer_names: Default::default(),
    }
}

fn create_footprint(commit: &Commit, name: &str) -> Footprint {
    create_new_footprint(name, 0, &board_settings(commit.project()))
}

fn base_footprint(commit: &Commit, name: &str, text_size: i32, pad_count: usize, width: i32) -> Footprint {
    let mut footprint = create_footprint(commit, name);
    footprint.attributes = FP_EXCLUDE_FROM_POS_FILES | FP_EXCLUDE_FROM_BOM;
    if text_size > 0 {
        for field in footprint.fields.iter_mut().filter(|field| matches!(field.id, FieldId::Reference | FieldId::Value)) {
            field.text.base.size = V2::new(text_size, text_size);
            field.text.base.stroke_width = text_size / 5;
        }
    }
    let copper_layers: i32 = commit.design().pcb().copper_layer_count;
    for number in 1..=pad_count {
        let mut pad = Pad::new(footprint.pos, copper_layers);
        pad.padstack.set_size(V2::new(width, width), F_CU);
        pad.pos = footprint.pos;
        pad.padstack.copper_layer_mut(F_CU).shape.shape = PadShape::Rectangle;
        pad.set_attribute(PadAttrib::Smd);
        pad.padstack.layer_set = Lset::of(&[F_CU]);
        pad.number = number.to_string();
        footprint.pads.push(pad);
    }
    footprint
}

fn filled_polygon(points: &[V2], layer: crate::pcb::layer::PcbLayerId, thickness: i32) -> Shape {
    let mut shape = Shape::new(ShapeType::Poly);
    shape.base.fill = FillType::FilledShape;
    shape.set_layer(layer);
    let mut chain = LineChain::default();
    points.iter().for_each(|&point| chain.append(point));
    chain.closed = true;
    shape.base.poly = vec![vec![chain]];
    shape.base.stroke = Stroke::new(thickness, LineStyle::Solid);
    shape
}

struct ShapeDescription {
    edges: Vec<(f64, f64)>,
    scale_x: f64,
    scale_y: f64,
}

fn read_shape_description(text: &str) -> ShapeDescription {
    let mut unit = f64::from(mm_to_iu(1.0));
    let (mut scale_x, mut scale_y) = (1.0, 1.0);
    let mut edges = Vec::new();
    let number = |token: Option<&str>| token.map(c_double).unwrap_or(0.0);
    let mut lines = text.lines().map(|line| line.trim_end_matches('\r')).filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
    while let Some(line) = lines.next() {
        let mut first = line.split([' ', '=', '\n', '\r']).filter(|token| !token.is_empty());
        let (name, value) = (first.next().unwrap_or(""), first.next());
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("unit") {
            let value = value.unwrap_or("").to_ascii_lowercase();
            if value.starts_with("inch") {
                unit = 1000.0 * f64::from(crate::pcb::units::mils_to_iu(1.0));
            }
            if value.starts_with("mm") {
                unit = f64::from(mm_to_iu(1.0));
            }
        }
        if lower.starts_with("$endcoord") {
            break;
        }
        if lower.starts_with("$coord") {
            for line in lines.by_ref() {
                let mut tokens = line.split([' ', '\t', '\n', '\r']).filter(|token| !token.is_empty());
                let first = tokens.next().unwrap_or("");
                if first.to_ascii_lowercase().starts_with("$endcoord") {
                    break;
                }
                edges.push((c_double(first), number(tokens.next())));
            }
            continue;
        }
        if lower.starts_with("xscale") {
            scale_x = number(value);
        }
        if lower.starts_with("yscale") {
            scale_y = number(value);
        }
    }
    ShapeDescription { edges, scale_x: scale_x * unit, scale_y: scale_y * unit }
}

fn c_double(token: &str) -> f64 {
    let end = token
        .char_indices()
        .take_while(|&(at, character)| character.is_ascii_digit() || matches!(character, '.' | 'e' | 'E') || (matches!(character, '+' | '-') && (at == 0 || matches!(token.as_bytes()[at - 1], b'e' | b'E'))))
        .last()
        .map_or(0, |(at, character)| at + character.len_utf8());
    (0..=end).rev().find_map(|cut| token[..cut].parse::<f64>().ok()).unwrap_or(0.0)
}

enum SShapeFailure {
    TooLong,
    TooShort,
    NoRepresentation,
}

fn generate_arc(buffer: &mut Vec<V2>, start: V2, centre: V2, arc_angle: EdaAngle) {
    let first = (f64::from(start.x - centre.x), f64::from(start.y - centre.y));
    let radius = first.0.hypot(first.1);
    let count = arc_to_segment_count(radius as i32, ARC_HIGH_DEF, arc_angle);
    let increment = arc_angle.degrees().to_radians() / f64::from(count);
    for index in 1..=count {
        let rotation = increment * f64::from(index);
        let (cos, sin) = (rotation.cos(), rotation.sin());
        let point = V2::new(ki_round(first.0 * cos + first.1 * sin), ki_round(first.1 * cos - first.0 * sin));
        buffer.push(centre + point);
    }
}

fn build_corners_list_s_shape(start: V2, end: V2, length: i32, width: i32) -> Result<Vec<V2>, SShapeFailure> {
    const ADJUST_SIZE: f64 = 0.988;
    let mut buffer = Vec::new();
    let delta = end - start;
    let angle = EdaAngle::from_vector(f64::from(delta.x), f64::from(delta.y));
    let min_len = ki_round(f64::from(delta.x).hypot(f64::from(delta.y)));
    let angle = EdaAngle(-angle.0);
    let size = V2::new(min_len / 2, min_len);
    let mut radius = (width * 5).min(size.x / 4);
    let mut segment_count = 0;
    let (mut stubs_len, mut segment_len, mut full_len);
    loop {
        stubs_len = (size.y - radius * 2 * (segment_count + 2)) / 2;
        if stubs_len < size.y / 10 {
            stubs_len = size.y / 10;
            radius = (size.y - 2 * stubs_len) / (2 * (segment_count + 2));
            if radius < width {
                return Err(SShapeFailure::TooLong);
            }
        }
        segment_len = size.x - radius * 2;
        full_len = 2 * stubs_len;
        full_len += segment_len * segment_count;
        full_len += ki_round(f64::from(segment_count + 2) * std::f64::consts::PI * ADJUST_SIZE * f64::from(radius));
        full_len += segment_len - 2 * radius;
        if full_len >= length {
            break;
        }
        if segment_len <= 0 && radius <= 0 {
            return Err(SShapeFailure::TooLong);
        }
        segment_count += 1;
    }
    let delta_size = full_len - length;
    segment_len -= delta_size / (segment_count + 1);
    let min_total_length = (f64::from(2 * stubs_len) + 2.0 * std::f64::consts::PI * ADJUST_SIZE * f64::from(radius)) as i32;
    if min_total_length > length {
        return Err(SShapeFailure::TooShort);
    }
    if segment_len - 2 * radius < 0 {
        return Err(SShapeFailure::NoRepresentation);
    }
    let mut point = start;
    buffer.push(point);
    point.y += stubs_len;
    buffer.push(point);
    let mut centre = point;
    centre.x -= radius;
    generate_arc(&mut buffer, point, centre, EdaAngle(-90.0));
    point = *buffer.last().expect("an arc has points");
    let half_size_segment_len = segment_len / 2 - radius;
    if half_size_segment_len != 0 {
        point.x -= half_size_segment_len;
        buffer.push(point);
    }
    let mut sign = 1;
    segment_count += 1;
    for index in 0..segment_count {
        sign = if index & 1 == 1 { -1 } else { 1 };
        centre = point;
        centre.y += radius;
        generate_arc(&mut buffer, point, centre, EdaAngle(180.0 * f64::from(sign)));
        point = *buffer.last().expect("an arc has points");
        point.x += segment_len * sign;
        buffer.push(point);
    }
    sign = -sign;
    buffer.last_mut().expect("the coil has points").x = start.x + radius * sign;
    point = *buffer.last().expect("the coil has points");
    centre = point;
    centre.y += radius;
    generate_arc(&mut buffer, point, centre, EdaAngle(90.0 * f64::from(sign)));
    let turn = EdaAngle(angle.0 + ANGLE_90.0);
    for corner in &mut buffer {
        *corner = rotate_point_about(*corner, start, turn);
    }
    buffer.push(end);
    Ok(buffer)
}
