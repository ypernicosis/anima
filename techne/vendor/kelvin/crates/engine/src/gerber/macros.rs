// Port of KiCad 10.0.8 gerbview/am_param.cpp, gerbview/evaluate.cpp, gerbview/am_primitive.cpp, gerbview/aperture_macro.cpp and ReadApertureMacro of gerbview/rs274x.cpp.

use std::collections::BTreeMap;

use super::cursor::Cursor;
use super::math::{kiround, rotate_point, scale_to_iu};
use crate::geom::V2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Operator {
    Add,
    Sub,
    Mul,
    Div,
    Open,
    Close,
}

impl Operator {
    fn priority(self) -> i32 {
        match self {
            Operator::Add | Operator::Sub => 1,
            Operator::Mul | Operator::Div => 2,
            Operator::Open | Operator::Close => 3,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Item {
    Value(f64),
    Param(i32),
    Op(Operator),
}

#[derive(Clone, Debug)]
pub struct Param {
    index: i32,
    items: Vec<Item>,
}

enum Eval {
    Value(f64),
    Op(Operator),
}

impl Param {
    fn new() -> Param {
        Param { index: -1, items: Vec::new() }
    }

    fn value(&self, state: Option<&EvalState>) -> f64 {
        let mut ops = Vec::new();
        let mut current = 0.0;
        for item in &self.items {
            match *item {
                Item::Op(op) => ops.push(Eval::Op(op)),
                Item::Param(index) => {
                    if let Some(state) = state {
                        current = state.values.get(&index).copied().unwrap_or(0.0);
                    }
                    ops.push(Eval::Value(current));
                }
                Item::Value(value) => {
                    current = value;
                    ops.push(Eval::Value(value));
                }
            }
        }
        evaluate(&ops)
    }

    fn read_from_definition(&mut self, cursor: &mut Cursor) -> bool {
        let mut found = false;
        let mut end = false;
        while !end {
            match cursor.peek() {
                b',' => {
                    cursor.advance();
                    if found {
                        end = true;
                    }
                }
                b'\n' | b'\r' | 0 | b'*' => end = true,
                b' ' => cursor.advance(),
                b'$' => {
                    cursor.advance();
                    let index = cursor.read_int(false);
                    if self.index < 1 {
                        self.index = index;
                    }
                    self.items.push(Item::Param(index));
                    found = true;
                }
                b'/' => {
                    self.items.push(Item::Op(Operator::Div));
                    cursor.advance();
                }
                b'(' => {
                    self.items.push(Item::Op(Operator::Open));
                    cursor.advance();
                }
                b')' => {
                    self.items.push(Item::Op(Operator::Close));
                    cursor.advance();
                }
                b'x' | b'X' => {
                    self.items.push(Item::Op(Operator::Mul));
                    cursor.advance();
                }
                sign @ (b'-' | b'+') => {
                    let after_operand = matches!(self.items.last(), Some(item) if !matches!(item, Item::Op(Operator::Add | Operator::Sub | Operator::Mul | Operator::Div)));
                    if after_operand {
                        self.items.push(Item::Op(if sign == b'+' { Operator::Add } else { Operator::Sub }));
                        cursor.advance();
                    } else {
                        let value = cursor.read_double(false);
                        self.items.push(Item::Value(value));
                        found = true;
                    }
                }
                b'=' => {
                    cursor.advance();
                    self.items.clear();
                    found = false;
                }
                _ => {
                    let before = cursor.rest().len();
                    let value = cursor.read_double(false);
                    self.items.push(Item::Value(value));
                    found = true;
                    if cursor.rest().len() == before {
                        cursor.advance();
                    }
                }
            }
        }
        found
    }
}

fn evaluate(expression: &[Eval]) -> f64 {
    struct Pending {
        op: Operator,
        priority: i32,
    }
    let mut values: Vec<f64> = Vec::new();
    let mut ops: Vec<Pending> = Vec::new();
    let mut extra_priority = 0;
    for item in expression {
        match item {
            Eval::Op(Operator::Open) => extra_priority += Operator::Open.priority(),
            Eval::Op(Operator::Close) => extra_priority -= Operator::Close.priority(),
            Eval::Op(op) => ops.push(Pending { op: *op, priority: op.priority() + extra_priority }),
            Eval::Value(value) => {
                values.push(*value);
                if ops.len() < 2 {
                    continue;
                }
                let previous_priority = ops[ops.len() - 2].priority;
                let last = ops.last().expect("two operators are present");
                if last.priority > previous_priority {
                    let right = values.pop().unwrap_or(0.0);
                    let left = values.pop().unwrap_or(0.0);
                    match last.op {
                        Operator::Add => values.push(left + right),
                        Operator::Sub => values.push(left - right),
                        Operator::Mul => values.push(left * right),
                        Operator::Div => values.push(left / right),
                        Operator::Open | Operator::Close => {}
                    }
                    ops.pop();
                }
            }
        }
    }
    let mut result = 0.0;
    let leading_value = values.len() > ops.len();
    for (index, value) in values.iter().enumerate() {
        let op = if leading_value {
            if index == 0 { None } else { ops.get(index - 1).map(|pending| pending.op) }
        } else {
            ops.get(index).map(|pending| pending.op)
        };
        match op {
            None => result = *value,
            Some(Operator::Add) => result += value,
            Some(Operator::Sub) => result -= value,
            Some(Operator::Mul) => result *= value,
            Some(Operator::Div) => result /= value,
            Some(Operator::Open | Operator::Close) => {}
        }
    }
    result
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PrimitiveId {
    Circle,
    Line,
    LineCenter,
    LineLowerLeft,
    Outline,
    Polygon,
    Moire,
    Thermal,
}

#[derive(Clone, Debug)]
struct Primitive {
    id: PrimitiveId,
    params: Vec<Param>,
    metric: bool,
    local_level: usize,
}

#[derive(Clone, Debug)]
pub enum Part {
    Polygon(Vec<V2>),
    Disc { center: V2, radius: i32 },
    Annulus { center: V2, inner: i32, outer: i32 },
}

#[derive(Clone, Debug)]
pub struct MacroPart {
    pub exposure: bool,
    pub shape: Part,
}

#[derive(Clone, Debug)]
pub struct Macro {
    pub name: String,
    primitives: Vec<Primitive>,
    local_stack: Vec<Param>,
}

struct EvalState<'a> {
    owner: &'a Macro,
    values: BTreeMap<i32, f64>,
    level: usize,
}

impl EvalState<'_> {
    fn eval_local_params(&mut self, primitive: &Primitive) {
        while self.level < primitive.local_level {
            let param = &self.owner.local_stack[self.level];
            let value = param.value(Some(self));
            self.values.insert(param.index, value);
            self.level += 1;
        }
    }
}

impl Primitive {
    fn p(&self, index: usize, state: &EvalState) -> f64 {
        self.params.get(index).map_or(0.0, |param| param.value(Some(state)))
    }

    fn iu(&self, index: usize, state: &EvalState) -> i32 {
        scale_to_iu(self.p(index, state), self.metric)
    }

    fn map_point(&self, x: usize, y: usize, state: &EvalState) -> V2 {
        V2::new(self.iu(x, state), self.iu(y, state))
    }

    fn exposure_on(&self, state: &EvalState) -> bool {
        match self.id {
            PrimitiveId::Circle | PrimitiveId::Line | PrimitiveId::LineCenter | PrimitiveId::LineLowerLeft | PrimitiveId::Outline | PrimitiveId::Polygon => self.p(0, state) != 0.0,
            PrimitiveId::Thermal | PrimitiveId::Moire => true,
        }
    }

    fn convert_basic_shape(&self, state: &mut EvalState, parts: &mut Vec<Part>) {
        state.eval_local_params(self);
        let state = &*state;
        let mut buffer: Vec<V2> = Vec::new();
        match self.id {
            PrimitiveId::Circle => {
                self.shape_polygon(state, &mut buffer);
                if self.params.len() >= 5 {
                    let rotation = self.p(4, state);
                    if rotation != 0.0 {
                        for point in &mut buffer {
                            *point = rotate_point(*point, -rotation);
                        }
                    }
                }
            }
            PrimitiveId::Line => {
                self.shape_polygon(state, &mut buffer);
                self.rotate_all(&mut buffer, self.p(6, state));
            }
            PrimitiveId::LineCenter | PrimitiveId::LineLowerLeft => {
                self.shape_polygon(state, &mut buffer);
                self.rotate_all(&mut buffer, self.p(5, state));
            }
            PrimitiveId::Thermal => {
                let center = self.map_point(0, 1, state);
                let mut quarter = Vec::new();
                self.shape_polygon(state, &mut quarter);
                let rotation = self.p(5, state);
                for quadrant in 0..4 {
                    let mut polygon: Vec<V2> = quarter.iter().map(|point| rotate_point(*point, -(90.0 * quadrant as f64))).collect();
                    for point in &mut polygon {
                        let moved = V2::new(point.x.wrapping_add(center.x), point.y.wrapping_add(center.y));
                        *point = rotate_point(moved, -rotation);
                    }
                    parts.push(Part::Polygon(polygon));
                }
            }
            PrimitiveId::Moire => {
                let mut outer_diameter = self.iu(2, state);
                let pen_thickness = self.iu(3, state);
                let gap = self.iu(4, state);
                let circle_count = kiround(self.p(5, state));
                let center = self.map_point(0, 1, state);
                let rotation = self.p(8, state);
                let diameter_adjust = (gap + pen_thickness) * 2;
                let mut index = 0;
                while index < circle_count {
                    if outer_diameter <= 0 {
                        break;
                    }
                    let circle_center = rotate_point(center, -rotation);
                    if outer_diameter <= pen_thickness {
                        parts.push(Part::Disc { center: circle_center, radius: outer_diameter / 2 });
                    } else {
                        let radius = (outer_diameter - pen_thickness) / 2;
                        let inner = radius - pen_thickness / 2;
                        if inner <= 0 {
                            parts.push(Part::Disc { center: circle_center, radius: radius + pen_thickness / 2 });
                        } else {
                            parts.push(Part::Annulus { center: circle_center, inner, outer: inner + pen_thickness });
                        }
                    }
                    index += 1;
                    outer_diameter -= diameter_adjust;
                }
                self.shape_polygon(state, &mut buffer);
                for point in &mut buffer {
                    let moved = V2::new(point.x.wrapping_add(center.x), point.y.wrapping_add(center.y));
                    *point = rotate_point(moved, -rotation);
                }
            }
            PrimitiveId::Outline => {
                let corner_count = self.p(1, state) as i32;
                let last = self.params.len().saturating_sub(1);
                let rotation = self.p(last, state);
                let mut index = 2;
                for _ in 0..=corner_count {
                    let x = scale_to_iu(self.p(index, state), self.metric);
                    index += 1;
                    let y = scale_to_iu(self.p(index, state), self.metric);
                    index += 1;
                    buffer.push(V2::new(x, y));
                    if index >= last {
                        break;
                    }
                }
                for point in &mut buffer {
                    *point = rotate_point(*point, -rotation);
                }
            }
            PrimitiveId::Polygon => {
                let position = self.map_point(2, 3, state);
                self.shape_polygon(state, &mut buffer);
                let rotation = self.p(5, state);
                for point in &mut buffer {
                    let moved = V2::new(point.x.wrapping_add(position.x), point.y.wrapping_add(position.y));
                    *point = rotate_point(moved, -rotation);
                }
            }
        }
        if buffer.len() > 1 {
            parts.push(Part::Polygon(buffer));
        }
    }

    fn rotate_all(&self, buffer: &mut [V2], rotation: f64) {
        if rotation != 0.0 {
            for point in buffer {
                *point = rotate_point(*point, -rotation);
            }
        }
    }

    fn shape_polygon(&self, state: &EvalState, buffer: &mut Vec<V2>) {
        match self.id {
            PrimitiveId::Circle => {
                let radius = self.iu(1, state) / 2;
                if radius <= 0 {
                    return;
                }
                let center = self.map_point(2, 3, state);
                let delta = 360.0 / 64.0;
                let mut angle = 0.0;
                while angle < 360.0 {
                    let corner = rotate_point(V2::new(radius, 0), angle);
                    buffer.push(V2::new(corner.x.wrapping_add(center.x), corner.y.wrapping_add(center.y)));
                    angle += delta;
                }
            }
            PrimitiveId::Line => {
                let width = self.iu(1, state);
                let start = self.map_point(2, 3, state);
                let end = self.map_point(4, 5, state);
                let delta = V2::new(end.x.wrapping_sub(start.x), end.y.wrapping_sub(start.y));
                let length = super::math::euclidean_norm(delta);
                let mut current = V2::new(0, width / 2);
                buffer.push(current);
                current.x = length;
                buffer.push(current);
                current.y -= width;
                buffer.push(current);
                current.x = 0;
                buffer.push(current);
                let angle = super::math::angle_of(delta.x as f64, delta.y as f64);
                for point in buffer.iter_mut() {
                    let rotated = rotate_point(*point, -angle);
                    *point = V2::new(rotated.x.wrapping_add(start.x), rotated.y.wrapping_add(start.y));
                }
            }
            PrimitiveId::LineCenter => {
                let size = self.map_point(1, 2, state);
                let mut position = self.map_point(3, 4, state);
                position.x -= size.x / 2;
                position.y -= size.y / 2;
                buffer.push(position);
                position.y += size.y;
                buffer.push(position);
                position.x += size.x;
                buffer.push(position);
                position.y -= size.y;
                buffer.push(position);
            }
            PrimitiveId::LineLowerLeft => {
                let size = self.map_point(1, 2, state);
                let mut lower_left = self.map_point(3, 4, state);
                buffer.push(lower_left);
                lower_left.y += size.y;
                buffer.push(lower_left);
                lower_left.x += size.x;
                buffer.push(lower_left);
                lower_left.y -= size.y;
                buffer.push(lower_left);
            }
            PrimitiveId::Thermal => {
                let outer_radius = (self.iu(2, state) / 2).max(1);
                let inner_radius = (self.iu(3, state) / 2).max(1);
                let half_thickness = self.iu(4, state) / 2;
                let to_degrees = |radians: f64| radians / (std::f64::consts::PI / 180.0);
                let mut angle_start = to_degrees((half_thickness as f64 / inner_radius as f64).asin());
                let start_position = V2::new(inner_radius, 0);
                let mut angle_end = 90.0 - angle_start;
                let mut angle = angle_start;
                while angle < angle_end {
                    buffer.push(rotate_point(start_position, angle));
                    angle += 10.0;
                }
                buffer.push(rotate_point(start_position, angle_end));
                let start_position = V2::new(outer_radius, 0);
                angle_start = to_degrees((half_thickness as f64 / outer_radius as f64).asin());
                angle_end = 90.0 - angle_start;
                let mut angle = angle_end;
                while angle > angle_start {
                    buffer.push(rotate_point(start_position, angle));
                    angle -= 10.0;
                }
                buffer.push(rotate_point(start_position, angle_start));
                buffer.push(buffer[0]);
            }
            PrimitiveId::Moire => {
                let thickness = self.iu(6, state);
                let length = self.iu(7, state);
                let mut position = V2::new(thickness / 2, length / 2);
                buffer.push(position);
                position.y = thickness / 2;
                buffer.push(position);
                position.x = -length / 2;
                buffer.push(position);
                position.y = -thickness / 2;
                buffer.push(position);
                for turn in 1..=3 {
                    for index in 0..4 {
                        buffer.push(rotate_point(buffer[index], 90.0 * turn as f64));
                    }
                }
            }
            PrimitiveId::Outline => {}
            PrimitiveId::Polygon => {
                let vertex_count = kiround(self.p(1, state)).clamp(3, 10);
                let radius = self.iu(4, state) / 2;
                for index in 0..=vertex_count {
                    buffer.push(rotate_point(V2::new(radius, 0), 360.0 * index as f64 / vertex_count as f64));
                }
            }
        }
    }
}

impl Macro {
    pub fn shape(&self, dcode_params: &[f64]) -> Vec<MacroPart> {
        let mut state = EvalState { owner: self, values: BTreeMap::new(), level: 0 };
        for (index, value) in dcode_params.iter().enumerate() {
            state.values.insert(index as i32 + 1, *value);
        }
        let mut result = Vec::new();
        for primitive in &self.primitives {
            let exposure = primitive.exposure_on(&state);
            let mut parts = Vec::new();
            primitive.convert_basic_shape(&mut state, &mut parts);
            result.extend(parts.into_iter().map(|shape| MacroPart { exposure, shape }));
        }
        result
    }

    pub fn read(cursor: &mut Cursor, metric: bool, messages: &mut Vec<String>) -> Option<Macro> {
        let mut name = Vec::new();
        while cursor.peek() != 0 {
            if cursor.peek() == b'*' {
                cursor.advance();
                break;
            }
            name.push(cursor.take());
        }
        let mut current = Macro { name: String::from_utf8_lossy(&name).into_owned(), primitives: Vec::new(), local_stack: Vec::new() };
        loop {
            if cursor.peek() == b'*' {
                cursor.advance();
            }
            if !cursor.next_line() {
                return None;
            }
            if cursor.peek() == b'*' {
                cursor.advance();
            }
            if cursor.peek() == b'%' {
                break;
            }
            let primitive_code;
            if cursor.peek() == b'$' {
                current.local_stack.push(Param::new());
                if !cursor.next_line() {
                    return None;
                }
                let mut param = Param::new();
                param.read_from_definition(cursor);
                *current.local_stack.last_mut().expect("a local parameter was just pushed") = param;
                continue;
            } else if !cursor.peek().is_ascii_digit() {
                messages.push(format!("RS274X: Aperture Macro \"{}\": ill. symbol, line: \"{}\"", current.name, String::from_utf8_lossy(cursor.rest()).trim_end()));
                primitive_code = 0;
            } else {
                primitive_code = cursor.read_int(true);
            }
            let (id, minimum_params) = match primitive_code {
                0 => {
                    cursor.end_of_block();
                    continue;
                }
                1 => (PrimitiveId::Circle, 4),
                2 | 20 => (PrimitiveId::Line, 7),
                21 => (PrimitiveId::LineCenter, 6),
                22 => (PrimitiveId::LineLowerLeft, 6),
                4 => (PrimitiveId::Outline, 4),
                5 => (PrimitiveId::Polygon, 6),
                6 => (PrimitiveId::Moire, 9),
                7 => (PrimitiveId::Thermal, 6),
                other => {
                    messages.push(format!("RS274X: Aperture Macro \"{}\": Invalid primitive id code {}, line {}", current.name, other, cursor.line_number));
                    return None;
                }
            };
            let mut primitive = Primitive { id, params: Vec::new(), metric, local_level: 0 };
            let mut read = 0;
            while read < minimum_params && cursor.peek() != 0 && cursor.peek() != b'*' {
                if !cursor.next_line() {
                    return None;
                }
                let mut param = Param::new();
                param.read_from_definition(cursor);
                primitive.params.push(param);
                read += 1;
            }
            if read < minimum_params {
                messages.push(format!("RS274X: read macro descr type {}: read {} parameters, insufficient parameters\n", primitive_code, read));
            }
            if id == PrimitiveId::Outline {
                let count = primitive.params.get(1).map_or(0.0, |param| param.value(None)) as i32;
                let extra = count.wrapping_mul(2).wrapping_add(1);
                let mut index = 0;
                while index < extra && cursor.peek() != b'*' {
                    if !cursor.next_line() {
                        return None;
                    }
                    let mut param = Param::new();
                    param.read_from_definition(cursor);
                    primitive.params.push(param);
                    index += 1;
                }
            }
            if id == PrimitiveId::Circle && cursor.peek() != b'*' {
                let mut param = Param::new();
                param.read_from_definition(cursor);
                primitive.params.push(param);
            }
            primitive.local_level = current.local_stack.len();
            current.primitives.push(primitive);
        }
        Some(current)
    }
}
