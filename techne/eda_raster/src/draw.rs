//! tiny-skia drawing backend for `render_board_cpu`.

use std::f64::consts::{PI, TAU};

use kelvin_engine::geom::V2;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::footprint::Footprint;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::layer::{
    copper_stack, Lset, PcbLayerId, B_CU, B_MASK, B_PASTE, F_CU, F_MASK, F_PASTE,
};
use kelvin_engine::pcb::pad::{Pad, PadAttrib};
use kelvin_engine::pcb::padstack::{DrillShape, PadShape, ShapeProps};
use kelvin_engine::pcb::shape::{EdaShape, FillType, Shape, ShapeType};
use kelvin_engine::pcb::text::Text;
use kelvin_engine::pcb::text_polygons::draw_rotation;
use kelvin_engine::pcb::text_vars::{field_shown_text, shown_text};
use kelvin_engine::pcb::track::{BoardTrack, Track, Via, ViaType};
use kelvin_engine::pcb::trigo::{calc_arc_center_f64, rotate_point, EdaAngle};
use kelvin_engine::pcb::zone::Zone;
use kelvin_engine::settings::color4d::Color4d;
use kelvin_engine::settings::layer_ids::{
    LAYER_NON_PLATEDHOLES, LAYER_PAD_HOLEWALLS, LAYER_PAD_PLATEDHOLES, LAYER_VIA_HOLES,
    LAYER_VIA_HOLEWALLS,
};
use kelvin_render::pcb::layers::{rendering_order, zone_layer_for};
use kelvin_render::pcb::{ItemClass, Paint, RenderSettings};
use kelvin_render::Camera;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::CpuRenderOptions;

const HOLE_WALL_THICKNESS_NM: f64 = 30_000.0; // 0.02 mm * 1.5 (Kelvin)
const DEFAULT_LINE_NM: f64 = 100_000.0; // 0.1 mm
const MIN_STROKE_PX: f32 = 0.15;

pub(crate) struct Rasterized {
    pub pixmap: Pixmap,
    pub primitives: usize,
}

#[derive(Clone, Copy)]
struct Projector {
    width: f64,
    height: f64,
    cx: f64,
    cy: f64,
    ppn: f64,
}

impl Projector {
    fn new(camera: &Camera, width: u32, height: u32) -> Self {
        Projector {
            width: f64::from(width),
            height: f64::from(height),
            cx: camera.center[0],
            cy: camera.center[1],
            ppn: camera.pixels_per_nm,
        }
    }

    fn xy_world(&self, x: f64, y: f64) -> (f32, f32) {
        (
            (self.width / 2.0 + (x - self.cx) * self.ppn) as f32,
            (self.height / 2.0 + (y - self.cy) * self.ppn) as f32,
        )
    }

    fn xy(&self, point: V2) -> (f32, f32) {
        self.xy_world(f64::from(point.x), f64::from(point.y))
    }

    fn px(&self, world_nm: f64) -> f32 {
        (world_nm * self.ppn).max(0.0) as f32
    }
}

fn to_sk_color(color: &Color4d) -> Color {
    let channel = |v: f64| {
        if v.is_finite() {
            v.clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    };
    let alpha = if color.a.is_finite() {
        color.a.clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    Color::from_rgba(channel(color.r), channel(color.g), channel(color.b), alpha)
        .unwrap_or(Color::BLACK)
}

/// Rotation matching Kelvin's `trigo::get_rotated` (positive angle rotates
/// counter-clockwise in KiCad's y-down coordinate system).
fn rot_xy(x: f64, y: f64, degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() || degrees == 0.0 {
        return (x, y);
    }
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    (x * cos + y * sin, y * cos - x * sin)
}

fn world_point(origin: V2, x: f64, y: f64, degrees: f64) -> (f64, f64) {
    let (rx, ry) = rot_xy(x, y, degrees);
    (f64::from(origin.x) + rx, f64::from(origin.y) + ry)
}

fn arc_segment_count(radius_px: f64, sweep: f64) -> usize {
    if !radius_px.is_finite() || radius_px <= 0.5 {
        return 4;
    }
    let error = 0.2_f64;
    let ratio = (error / radius_px).clamp(0.0, 0.95);
    let step = (2.0 * (1.0 - ratio).acos()).max(1.0e-4);
    let count = (sweep.abs() / step).ceil();
    if !count.is_finite() {
        return 16;
    }
    (count as usize).clamp(2, 2048)
}

fn fill_is_solid(fill: FillType) -> bool {
    matches!(
        fill,
        FillType::FilledShape
            | FillType::FilledWithColor
            | FillType::FilledWithBgBodyColor
            | FillType::Hatch
            | FillType::ReverseHatch
            | FillType::CrossHatch
    )
}

fn rounded_rect_points(
    cx: f64,
    cy: f64,
    width: f64,
    height: f64,
    radius: f64,
    rotation_deg: f64,
) -> Vec<(f64, f64)> {
    if width <= 0.0 || height <= 0.0 || !width.is_finite() || !height.is_finite() {
        return Vec::new();
    }
    let hx = width / 2.0;
    let hy = height / 2.0;
    let r = if radius.is_finite() {
        radius.clamp(0.0, hx.min(hy))
    } else {
        0.0
    };
    let mut local = Vec::new();
    if r <= 1.0e-6 {
        local.extend_from_slice(&[(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]);
    } else {
        let corners = [
            (hx - r, -hy + r, -PI / 2.0, 0.0),
            (hx - r, hy - r, 0.0, PI / 2.0),
            (-hx + r, hy - r, PI / 2.0, PI),
            (-hx + r, -hy + r, PI, 3.0 * PI / 2.0),
        ];
        for (ox, oy, a0, a1) in corners {
            let steps = 8;
            for i in 0..=steps {
                let a = a0 + (a1 - a0) * f64::from(i) / f64::from(steps);
                local.push((ox + r * a.cos(), oy + r * a.sin()));
            }
        }
    }
    local
        .into_iter()
        .map(|(x, y)| {
            let (rx, ry) = rot_xy(x, y, rotation_deg);
            (cx + rx, cy + ry)
        })
        .collect()
}

fn arc_world_samples(start: V2, mid: V2, end: V2, ppn: f64) -> Vec<(f64, f64)> {
    let s = (f64::from(start.x), f64::from(start.y));
    let m = (f64::from(mid.x), f64::from(mid.y));
    let e = (f64::from(end.x), f64::from(end.y));
    let (cx, cy) = calc_arc_center_f64(s, m, e);
    if !cx.is_finite() || !cy.is_finite() {
        return vec![s, m, e];
    }
    let (r, a0) = ((s.0 - cx).hypot(s.1 - cy), (s.1 - cy).atan2(s.0 - cx));
    let am = (m.1 - cy).atan2(m.0 - cx);
    let a1 = (e.1 - cy).atan2(e.0 - cx);
    let norm = |a: f64| a.rem_euclid(TAU);
    let sweep = if start == end {
        TAU
    } else {
        let ccw = norm(a1 - a0);
        if norm(am - a0) <= ccw {
            ccw
        } else {
            ccw - TAU
        }
    };
    if !r.is_finite() || r <= 1.0e-6 || !sweep.is_finite() || sweep.abs() <= 1.0e-12 {
        return vec![s, m, e];
    }
    let r_px = r * ppn;
    let steps = arc_segment_count(r_px, sweep);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let angle = a0 + sweep * t;
        points.push((cx + r * angle.cos(), cy + r * angle.sin()));
    }
    points[0] = s;
    if let Some(last) = points.last_mut() {
        *last = e;
    }
    points
}

fn cubic_world_samples(start: V2, c1: V2, c2: V2, end: V2) -> Vec<(f64, f64)> {
    let p = |v: V2| (f64::from(v.x), f64::from(v.y));
    let p0 = p(start);
    let p1 = p(c1);
    let p2 = p(c2);
    let p3 = p(end);
    let steps = 32;
    (0..=steps)
        .map(|i| {
            let t = f64::from(i) / f64::from(steps);
            let u = 1.0 - t;
            let x = u * u * u * p0.0
                + 3.0 * u * u * t * p1.0
                + 3.0 * u * t * t * p2.0
                + t * t * t * p3.0;
            let y = u * u * u * p0.1
                + 3.0 * u * u * t * p1.1
                + 3.0 * u * t * t * p2.1
                + t * t * t * p3.1;
            (x, y)
        })
        .collect()
}

struct Raster {
    pixmap: Pixmap,
    settings: RenderSettings,
    proj: Projector,
    mask: Lset,
    enabled: Lset,
    cache_primitives: usize,
    max_error: i32,
}

impl Raster {
    fn new(
        board: &Board,
        mask: Lset,
        opts: &CpuRenderOptions,
        camera: &Camera,
    ) -> Result<Self, String> {
        let settings = RenderSettings::new(opts.palette.kelvin());
        let background = to_sk_color(&settings.background);
        let mut pixmap = Pixmap::new(opts.width, opts.height).ok_or_else(|| {
            format!(
                "não foi possível alocar bitmap {}x{}",
                opts.width, opts.height
            )
        })?;
        pixmap.fill(background);
        Ok(Raster {
            pixmap,
            settings,
            proj: Projector::new(camera, opts.width, opts.height),
            mask,
            enabled: board.enabled_layers,
            cache_primitives: 0,
            max_error: board.design.max_error.max(1),
        })
    }

    fn color(&self, layer: i32, class: ItemClass) -> Color {
        let color = self.settings.get_color(Paint {
            layer,
            class,
            inactive: false,
            opaque: false,
            net_color: 0,
            transparency: 0,
            tint: 0,
        });
        to_sk_color(&color)
    }

    fn layer_color(&self, layer: PcbLayerId, class: ItemClass) -> Color {
        self.color(layer.0, class)
    }

    fn apply_fill(&mut self, path: &Path, color: Color, rule: FillRule, count: usize) {
        let bounds = path.bounds();
        if bounds.width() <= 0.0 && bounds.height() <= 0.0 {
            return;
        }
        let mut paint = tiny_skia::Paint::default();
        paint.anti_alias = true;
        paint.set_color(color);
        self.pixmap
            .fill_path(path, &paint, rule, Transform::identity(), None);
        self.cache_primitives += count.max(1);
    }

    fn apply_stroke(
        &mut self,
        path: &Path,
        color: Color,
        width_px: f32,
        cap: LineCap,
        join: LineJoin,
        count: usize,
    ) {
        let width = if width_px.is_finite() {
            width_px.max(MIN_STROKE_PX)
        } else {
            0.5
        };
        let mut paint = tiny_skia::Paint::default();
        paint.anti_alias = true;
        paint.set_color(color);
        let stroke = Stroke {
            width,
            line_cap: cap,
            line_join: join,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(path, &paint, &stroke, Transform::identity(), None);
        self.cache_primitives += count.max(1);
    }

    fn path_from_pixels(points: &[(f32, f32)], closed: bool) -> Option<Path> {
        if points.is_empty() {
            return None;
        }
        let mut builder = PathBuilder::new();
        builder.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            builder.line_to(x, y);
        }
        if closed {
            builder.close();
        }
        builder.finish()
    }

    fn fill_polygon_px(&mut self, points: &[(f32, f32)], color: Color, rule: FillRule) {
        if points.len() < 3 {
            return;
        }
        if let Some(path) = Self::path_from_pixels(points, true) {
            self.apply_fill(&path, color, rule, 1);
        }
    }

    fn stroke_polyline_px(
        &mut self,
        points: &[(f32, f32)],
        closed: bool,
        width_px: f32,
        color: Color,
        cap: LineCap,
    ) {
        if points.is_empty() {
            return;
        }
        if points.len() == 1 {
            let r = (width_px * 0.5).max(0.25);
            self.fill_circle_px(points[0], r, color);
            return;
        }
        if let Some(path) = Self::path_from_pixels(points, closed) {
            self.apply_stroke(&path, color, width_px, cap, LineJoin::Round, 1);
        }
    }

    fn fill_circle_px(&mut self, center: (f32, f32), radius_px: f32, color: Color) {
        if !radius_px.is_finite() || radius_px <= 0.01 {
            return;
        }
        if let Some(path) = PathBuilder::from_circle(center.0, center.1, radius_px) {
            self.apply_fill(&path, color, FillRule::Winding, 1);
        }
    }

    fn fill_circle_world(&mut self, center: V2, radius_nm: f64, color: Color) {
        if !(radius_nm.is_finite() && radius_nm > 0.0) {
            return;
        }
        let center_px = self.proj.xy(center);
        self.fill_circle_px(center_px, self.proj.px(radius_nm), color);
    }

    fn fill_circle_xy(&mut self, x: f64, y: f64, radius_nm: f64, color: Color) {
        if !(radius_nm.is_finite() && radius_nm > 0.0) {
            return;
        }
        let center_px = self.proj.xy_world(x, y);
        self.fill_circle_px(center_px, self.proj.px(radius_nm), color);
    }

    fn stroke_circle_xy(&mut self, x: f64, y: f64, radius_nm: f64, width_nm: f64, color: Color) {
        if !(radius_nm.is_finite() && radius_nm > 0.0) {
            return;
        }
        let center_px = self.proj.xy_world(x, y);
        let radius_px = self.proj.px(radius_nm);
        let width_px = self.proj.px(width_nm.max(1.0));
        if let Some(path) = PathBuilder::from_circle(center_px.0, center_px.1, radius_px) {
            self.apply_stroke(&path, color, width_px, LineCap::Round, LineJoin::Round, 1);
        }
    }

    fn stroke_segment_world(&mut self, a: V2, b: V2, width_nm: f64, color: Color) {
        let pa = self.proj.xy(a);
        let pb = self.proj.xy(b);
        let width_px = self.proj.px(width_nm.max(1.0));
        self.stroke_polyline_px(&[pa, pb], false, width_px, color, LineCap::Round);
    }

    fn stroke_line_xy(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, width_nm: f64, color: Color) {
        let a = self.proj.xy_world(x0, y0);
        let b = self.proj.xy_world(x1, y1);
        let width_px = self.proj.px(width_nm.max(1.0));
        self.stroke_polyline_px(&[a, b], false, width_px, color, LineCap::Round);
    }

    fn fill_world_points(&mut self, points: &[(f64, f64)], color: Color, rule: FillRule) {
        if points.len() < 3 {
            return;
        }
        let pixels: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| self.proj.xy_world(x, y))
            .collect();
        self.fill_polygon_px(&pixels, color, rule);
    }

    fn stroke_world_points(
        &mut self,
        points: &[(f64, f64)],
        closed: bool,
        width_nm: f64,
        color: Color,
    ) {
        if points.is_empty() {
            return;
        }
        let pixels: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| self.proj.xy_world(x, y))
            .collect();
        let width_px = self.proj.px(width_nm.max(1.0));
        self.stroke_polyline_px(&pixels, closed, width_px, color, LineCap::Round);
    }

    fn fill_capsule_world(
        &mut self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        width_nm: f64,
        color: Color,
    ) {
        if !(width_nm.is_finite() && width_nm > 0.0) {
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        if dx.hypot(dy) <= 1.0e-6 {
            self.fill_circle_xy(x0, y0, width_nm / 2.0, color);
            return;
        }
        self.stroke_line_xy(x0, y0, x1, y1, width_nm, color);
    }

    fn fill_or_stroke_rect_xy(
        &mut self,
        cx: f64,
        cy: f64,
        width: f64,
        height: f64,
        radius: f64,
        rotation_deg: f64,
        fill: Option<Color>,
        stroke: Option<(Color, f64)>,
    ) {
        let points = rounded_rect_points(cx, cy, width, height, radius, rotation_deg);
        if points.len() < 3 {
            return;
        }
        let pixels: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| self.proj.xy_world(x, y))
            .collect();
        if let Some(color) = fill {
            self.fill_polygon_px(&pixels, color, FillRule::Winding);
        }
        if let Some((color, width_nm)) = stroke {
            let width_px = self.proj.px(width_nm.max(1.0));
            self.stroke_polyline_px(&pixels, true, width_px, color, LineCap::Round);
        }
    }

    fn arc_pixels(&self, start: V2, mid: V2, end: V2) -> Vec<(f32, f32)> {
        arc_world_samples(start, mid, end, self.proj.ppn)
            .into_iter()
            .map(|(x, y)| self.proj.xy_world(x, y))
            .collect()
    }

    fn draw_eda_shape(&mut self, shape: &EdaShape, color: Color) {
        let solid = fill_is_solid(shape.fill);
        let raw_stroke = f64::from(shape.stroke.width.max(0));
        let should_stroke = raw_stroke > 0.0 || !solid;
        let stroke_nm = if raw_stroke > 0.0 {
            raw_stroke
        } else {
            DEFAULT_LINE_NM
        };
        match shape.shape {
            ShapeType::Segment => {
                if should_stroke {
                    self.stroke_segment_world(shape.start, shape.end, stroke_nm, color);
                }
            }
            ShapeType::Rectangle => {
                let x0 = f64::from(shape.start.x.min(shape.end.x));
                let x1 = f64::from(shape.start.x.max(shape.end.x));
                let y0 = f64::from(shape.start.y.min(shape.end.y));
                let y1 = f64::from(shape.start.y.max(shape.end.y));
                let cx = (x0 + x1) / 2.0;
                let cy = (y0 + y1) / 2.0;
                let width = (x1 - x0).max(0.0);
                let height = (y1 - y0).max(0.0);
                if width <= 0.0 && height <= 0.0 {
                    return;
                }
                if width <= 0.0 || height <= 0.0 {
                    if should_stroke {
                        let a = V2::new(x0 as i32, y0 as i32);
                        let b = V2::new(x1 as i32, y1 as i32);
                        self.stroke_segment_world(a, b, stroke_nm, color);
                    }
                    return;
                }
                let radius = f64::from(shape.corner_radius.max(0));
                self.fill_or_stroke_rect_xy(
                    cx,
                    cy,
                    width,
                    height,
                    radius,
                    0.0,
                    solid.then_some(color),
                    should_stroke.then_some((color, stroke_nm)),
                );
            }
            ShapeType::Circle => {
                let cx = f64::from(shape.start.x);
                let cy = f64::from(shape.start.y);
                let dx = f64::from(shape.end.x) - cx;
                let dy = f64::from(shape.end.y) - cy;
                let radius = dx.hypot(dy);
                if solid {
                    self.fill_circle_xy(cx, cy, radius, color);
                }
                if should_stroke {
                    self.stroke_circle_xy(cx, cy, radius, stroke_nm, color);
                }
            }
            ShapeType::Arc => {
                if should_stroke {
                    let mid = shape.arc_mid();
                    let pts = self.arc_pixels(shape.start, mid, shape.end);
                    let width_px = self.proj.px(stroke_nm);
                    self.stroke_polyline_px(&pts, false, width_px, color, LineCap::Round);
                }
            }
            ShapeType::Poly => {
                if shape.poly.is_empty() {
                    return;
                }
                if solid {
                    // Each poly set may carry an outline plus holes; even-odd
                    // keeps nested contours open.
                    for set in &shape.poly {
                        let mut builder = PathBuilder::new();
                        let mut chains = 0usize;
                        for chain in set {
                            if chain.points.len() < 3 {
                                continue;
                            }
                            let first = self.proj.xy(chain.points[0]);
                            builder.move_to(first.0, first.1);
                            for &point in &chain.points[1..] {
                                let p = self.proj.xy(point);
                                builder.line_to(p.0, p.1);
                            }
                            builder.close();
                            chains += 1;
                        }
                        if chains > 0 {
                            if let Some(path) = builder.finish() {
                                self.apply_fill(&path, color, FillRule::EvenOdd, chains);
                            }
                        }
                    }
                }
                if should_stroke {
                    let width_px = self.proj.px(stroke_nm);
                    for set in &shape.poly {
                        for chain in set {
                            if chain.points.len() < 2 {
                                continue;
                            }
                            let pixels: Vec<(f32, f32)> =
                                chain.points.iter().map(|&p| self.proj.xy(p)).collect();
                            self.stroke_polyline_px(
                                &pixels,
                                chain.closed || chain.points.len() > 2,
                                width_px,
                                color,
                                LineCap::Round,
                            );
                        }
                    }
                }
            }
            ShapeType::Bezier => {
                let points =
                    cubic_world_samples(shape.start, shape.bezier_c1, shape.bezier_c2, shape.end);
                if solid {
                    self.fill_world_points(&points, color, FillRule::Winding);
                }
                if should_stroke {
                    self.stroke_world_points(&points, false, stroke_nm, color);
                }
            }
        }
    }

    fn shape_class(shape: &Shape, layer: PcbLayerId) -> ItemClass {
        if shape.base.is_any_fill() {
            ItemClass::FilledShape
        } else if layer.is_copper() {
            ItemClass::CopperShape
        } else {
            ItemClass::Other
        }
    }

    fn draw_text_with_shown(
        &mut self,
        text: &Text,
        shown: &str,
        footprint: Option<&Footprint>,
        color: Color,
    ) {
        if shown.is_empty() {
            return;
        }
        let mut rendered = text.clone();
        rendered.base.text = shown.to_string();
        if footprint.is_some() {
            rendered.base.angle = draw_rotation(&rendered.base, true);
        }
        let (lines, width_nm) = kelvin_render::pcb::paint::text_polylines(&rendered);
        let width_px = self.proj.px(f64::from(width_nm.max(1))).max(0.35);
        for line in lines {
            if line.is_empty() {
                continue;
            }
            if line.len() == 1 {
                let point = self.proj.xy(line[0]);
                self.fill_circle_px(point, (width_px * 0.5).max(0.25), color);
                continue;
            }
            let pixels: Vec<(f32, f32)> = line.iter().map(|&p| self.proj.xy(p)).collect();
            let closed = line.len() > 2 && line.first() == line.last();
            self.stroke_polyline_px(&pixels, closed, width_px, color, LineCap::Round);
        }
    }

    fn draw_drawing_on_layer(
        &mut self,
        board: &Board,
        drawing: &Drawing,
        layer: PcbLayerId,
        footprint: Option<&Footprint>,
    ) {
        match drawing {
            Drawing::Shape(shape) => {
                if shape.layer != layer {
                    return;
                }
                let color = self.layer_color(layer, Self::shape_class(shape, layer));
                self.draw_eda_shape(&shape.base, color);
            }
            Drawing::Text(text) => {
                if text.layer != layer || !text.base.visible {
                    return;
                }
                let shown = shown_text(board, footprint, text, 0);
                if shown.is_empty() {
                    return;
                }
                let class = if footprint.is_some() {
                    ItemClass::Text
                } else {
                    ItemClass::Text
                };
                let color = self.layer_color(layer, class);
                self.draw_text_with_shown(text, &shown, footprint, color);
            }
            Drawing::Target(target) => {
                if target.layer != layer {
                    return;
                }
                let color = self.layer_color(layer, ItemClass::Other);
                let s = f64::from(target.size);
                let width_nm = f64::from(target.width.max(1));
                let (x, y) = (f64::from(target.pos.x), f64::from(target.pos.y));
                if target.is_x {
                    let d = s / 2.0;
                    self.stroke_line_xy(x - d, y - d, x + d, y + d, width_nm, color);
                    self.stroke_line_xy(x - d, y + d, x + d, y - d, width_nm, color);
                } else {
                    let d = s / 2.0;
                    self.stroke_line_xy(x - d, y, x + d, y, width_nm, color);
                    self.stroke_line_xy(x, y - d, x, y + d, width_nm, color);
                }
                let radius = if target.is_x { s / 3.0 } else { s / 4.0 };
                self.stroke_circle_xy(x, y, radius, width_nm, color);
            }
            Drawing::TextBox(textbox) => {
                if textbox.layer != layer {
                    return;
                }
                if textbox.border_enabled {
                    let color = self.layer_color(layer, ItemClass::Other);
                    self.draw_eda_shape(&textbox.shape, color);
                }
            }
            Drawing::Dimension(_)
            | Drawing::Table(_)
            | Drawing::Barcode(_)
            | Drawing::ReferenceImage(_) => {}
        }
    }

    fn draw_board_drawings_on_layer(&mut self, board: &Board, layer: PcbLayerId) {
        for drawing in board.drawings.iter() {
            self.draw_drawing_on_layer(board, drawing, layer, None);
        }
    }

    fn draw_footprint_items_on_layer(
        &mut self,
        board: &Board,
        footprint: &Footprint,
        layer: PcbLayerId,
    ) {
        if !self.mask.contains(layer) {
            return;
        }
        for drawing in &footprint.drawings {
            self.draw_drawing_on_layer(board, drawing, layer, Some(footprint));
        }
        for field in &footprint.fields {
            let text = &field.text;
            if text.layer != layer || !text.base.visible {
                continue;
            }
            let shown = field_shown_text(board, footprint, field, 0);
            if shown.is_empty() {
                continue;
            }
            let class = if matches!(
                field.id,
                kelvin_engine::pcb::text::FieldId::Reference
                    | kelvin_engine::pcb::text::FieldId::Value
            ) {
                ItemClass::Field
            } else {
                ItemClass::Text
            };
            let color = self.layer_color(layer, class);
            self.draw_text_with_shown(text, &shown, Some(footprint), color);
        }
    }

    fn draw_track_geometry(&mut self, track: &Track, width_nm: f64, color: Color) {
        if !(width_nm.is_finite() && width_nm > 0.0) {
            return;
        }
        match track.mid {
            Some(mid) => {
                let pts = self.arc_pixels(track.start, mid, track.end);
                let width_px = self.proj.px(width_nm);
                self.stroke_polyline_px(&pts, false, width_px, color, LineCap::Round);
            }
            None => {
                if track.start == track.end {
                    self.fill_circle_world(track.start, width_nm / 2.0, color);
                } else {
                    self.stroke_segment_world(track.start, track.end, width_nm, color);
                }
            }
        }
    }

    fn draw_tracks_on_layer(&mut self, board: &Board, layer: PcbLayerId) {
        for track in board.tracks.iter() {
            let BoardTrack::Track(track) = track else {
                continue;
            };
            if !self.mask.contains(layer) {
                continue;
            }
            if track.layer == layer {
                let color = self.layer_color(layer, ItemClass::Track);
                self.draw_track_geometry(track, f64::from(track.width), color);
            }
            if track.has_solder_mask && track.layer.is_external_copper() {
                let mask_layer = if track.layer == F_CU { F_MASK } else { B_MASK };
                if layer == mask_layer && self.enabled.contains(mask_layer) {
                    let margin = track
                        .local_solder_mask_margin
                        .unwrap_or(board.design.solder_mask_expansion);
                    let mut expansion = f64::from(margin);
                    if expansion < 0.0 {
                        expansion = expansion.max(-f64::from(track.width) / 2.0);
                    }
                    let color = self.layer_color(layer, ItemClass::Track);
                    self.draw_track_geometry(
                        track,
                        f64::from(track.width) + 2.0 * expansion,
                        color,
                    );
                }
            }
        }
    }

    fn pad_expansion(
        &self,
        board: &Board,
        footprint: &Footprint,
        pad: &Pad,
        layer: PcbLayerId,
    ) -> (f64, f64) {
        let ps = &pad.padstack;
        if layer == F_MASK || layer == B_MASK {
            if !ps.layer_set.copper_only().any() {
                return (0.0, 0.0);
            }
            let cu = if layer == F_MASK { F_CU } else { B_CU };
            let margin = ps
                .solder_mask_margin
                .or(footprint.solder_mask_margin)
                .unwrap_or(board.design.solder_mask_expansion);
            let size = ps.copper_layer(cu).shape.size;
            let mut expansion = f64::from(margin);
            if expansion < 0.0 {
                let min = -f64::from(size.x.min(size.y)) / 2.0;
                if expansion < min {
                    expansion = min;
                }
            }
            (expansion, expansion)
        } else if layer == F_PASTE || layer == B_PASTE {
            if !ps.layer_set.copper_only().any() {
                return (0.0, 0.0);
            }
            let cu = if layer == F_PASTE { F_CU } else { B_CU };
            let margin = ps
                .solder_paste_margin
                .or(footprint.solder_paste_margin)
                .unwrap_or(board.design.solder_paste_margin);
            let ratio = ps
                .solder_paste_margin_ratio
                .or(footprint.solder_paste_margin_ratio)
                .unwrap_or(board.design.solder_paste_margin_ratio);
            let size = ps.copper_layer(cu).shape.size;
            let mut mx = f64::from(margin) + (f64::from(size.x) * ratio).round();
            let mut my = f64::from(margin) + (f64::from(size.y) * ratio).round();
            mx = mx.max(-f64::from(size.x) / 2.0);
            my = my.max(-f64::from(size.y) / 2.0);
            (mx, my)
        } else {
            (0.0, 0.0)
        }
    }

    fn pad_has_annular_ring(pad: &Pad, props: &ShapeProps) -> bool {
        if pad.attribute != PadAttrib::Npth {
            return true;
        }
        let drill = pad.padstack.drill.size;
        match props.shape {
            PadShape::Circle => !(props.offset == V2::ZERO && drill.x >= props.size.x),
            PadShape::Oval => {
                !(props.offset == V2::ZERO && drill.x >= props.size.x && drill.y >= props.size.y)
            }
            _ => true,
        }
    }

    fn draw_pad_shape(
        &mut self,
        board: &Board,
        footprint: &Footprint,
        pad: &Pad,
        layer: PcbLayerId,
        color: Color,
    ) {
        let (margin_x, margin_y) = self.pad_expansion(board, footprint, pad, layer);
        let (props, pos) = if layer.is_copper() {
            let props = &pad.padstack.copper_layer(layer).shape;
            (
                props,
                pad.pos + rotate_point(props.offset, pad.padstack.orientation),
            )
        } else {
            let props = &pad.padstack.copper_layer(F_CU).shape;
            (
                props,
                pad.pos + rotate_point(props.offset, pad.padstack.orientation),
            )
        };
        let angle = pad.padstack.orientation.0;
        let x = f64::from(pos.x);
        let y = f64::from(pos.y);
        let w = f64::from(props.size.x) + 2.0 * margin_x;
        let h = f64::from(props.size.y) + 2.0 * margin_y;
        if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
            return;
        }
        let anchor = if props.shape == PadShape::Custom {
            props.anchor_shape
        } else {
            props.shape
        };
        match anchor {
            PadShape::Circle => {
                let radius = (w.min(h) / 2.0).max(0.0);
                if radius > 0.0 {
                    self.fill_circle_xy(x, y, radius, color);
                }
            }
            PadShape::Oval => {
                if (w - h).abs() <= 1.0e-3 {
                    self.fill_circle_xy(x, y, w / 2.0, color);
                } else if w > h {
                    let half_len = (w - h) / 2.0;
                    let (dx, dy) = rot_xy(half_len, 0.0, angle);
                    self.fill_capsule_world(x - dx, y - dy, x + dx, y + dy, h, color);
                } else {
                    let half_len = (h - w) / 2.0;
                    let (dx, dy) = rot_xy(0.0, half_len, angle);
                    self.fill_capsule_world(x - dx, y - dy, x + dx, y + dy, w, color);
                }
            }
            PadShape::Rectangle | PadShape::Trapezoid => {
                let hx = w / 2.0;
                let hy = h / 2.0;
                let (trap_x, trap_y) = if anchor == PadShape::Trapezoid {
                    (
                        f64::from(props.trapezoid_delta_size.x) / 2.0,
                        f64::from(props.trapezoid_delta_size.y) / 2.0,
                    )
                } else {
                    (0.0, 0.0)
                };
                let local = [
                    (-hx - trap_y, hy + trap_x),
                    (hx + trap_y, hy - trap_x),
                    (hx - trap_y, -hy + trap_x),
                    (-hx + trap_y, -hy - trap_x),
                ];
                let points: Vec<(f64, f64)> = local
                    .iter()
                    .map(|&(px, py)| world_point(pos, px, py, angle))
                    .collect();
                self.fill_world_points(&points, color, FillRule::Winding);
            }
            PadShape::RoundRect => {
                let base_radius =
                    f64::from(props.size.x.min(props.size.y)) * props.round_rect_radius_ratio;
                let radius = (base_radius + margin_x.max(margin_y)).max(0.0);
                self.fill_or_stroke_rect_xy(x, y, w, h, radius, angle, Some(color), None);
            }
            PadShape::ChamferedRect => {
                // Approximation: draw as a rectangle (chamfers ignored).
                self.fill_or_stroke_rect_xy(x, y, w, h, 0.0, angle, Some(color), None);
            }
            PadShape::Custom => {
                self.fill_circle_xy(x, y, w.min(h) / 2.0, color);
            }
        }
        if props.shape == PadShape::Custom && layer.is_copper() {
            let custom_shapes = &pad.padstack.copper_layer(layer).custom_shapes;
            for primitive in custom_shapes.iter().filter(|p| !p.proxy) {
                let mut shape = primitive.shape.clone();
                shape.base.rotate(
                    V2::default(),
                    EdaAngle(pad.padstack.orientation.0),
                    self.max_error,
                );
                shape.base.move_by(pos);
                self.draw_eda_shape(&shape.base, color);
            }
        }
    }

    fn pad_layer_visible(&self, board: &Board, pad: &Pad, layer: PcbLayerId) -> bool {
        if !self.mask.contains(layer) || !board.enabled_layers.contains(layer) {
            return false;
        }
        if !pad.padstack.layer_set.contains(layer) {
            return false;
        }
        if layer.is_copper() {
            let props = &pad.padstack.copper_layer(layer).shape;
            if !Self::pad_has_annular_ring(pad, props) {
                return false;
            }
        }
        true
    }

    fn pad_visible_anywhere(&self, board: &Board, pad: &Pad) -> bool {
        pad.padstack
            .layer_set
            .and(self.mask)
            .and(board.enabled_layers)
            .any()
    }

    fn draw_pads_on_layer(&mut self, board: &Board, layer: PcbLayerId) {
        if !self.mask.contains(layer) {
            return;
        }
        for footprint in board.footprints.iter() {
            for pad in &footprint.pads {
                if !self.pad_layer_visible(board, pad, layer) {
                    continue;
                }
                let color = self.layer_color(layer, ItemClass::Pad);
                self.draw_pad_shape(board, footprint, pad, layer, color);
            }
        }
    }

    fn via_layer_set(board: &Board, via: &Via) -> Lset {
        let drill = &via.padstack.drill;
        if drill.start.0 < 0 {
            return Lset::EMPTY;
        }
        let mut layers = if via.via_type == ViaType::Through {
            Lset::all_cu_mask(board.copper_layer_count)
        } else {
            let stack = copper_stack(board.copper_layer_count);
            let mut set = Lset::EMPTY;
            let start = stack.iter().position(|&l| l == drill.start);
            let end = stack.iter().position(|&l| l == drill.end);
            match (start, end) {
                (Some(a), Some(b)) => {
                    for layer in &stack[a.min(b)..=a.max(b)] {
                        set.set(*layer);
                    }
                }
                _ => {
                    if drill.start.is_copper() {
                        set.set(drill.start);
                    }
                    if drill.end.is_copper() {
                        set.set(drill.end);
                    }
                }
            }
            set
        };
        if !via
            .padstack
            .front_mask
            .unwrap_or(board.design.tent_vias_front)
            && layers.contains(F_CU)
        {
            layers.set(F_MASK);
        }
        if !via
            .padstack
            .back_mask
            .unwrap_or(board.design.tent_vias_back)
            && layers.contains(B_CU)
        {
            layers.set(B_MASK);
        }
        layers
    }

    fn via_drill_nm(via: &Via) -> f64 {
        let drill = via.padstack.drill.size.x;
        if drill > 0 {
            f64::from(drill)
        } else if via.via_type == ViaType::Micro {
            100_000.0
        } else {
            300_000.0
        }
    }

    fn draw_vias_on_layer(&mut self, board: &Board, layer: PcbLayerId) {
        if !self.mask.contains(layer) || !board.enabled_layers.contains(layer) {
            return;
        }
        for track in board.tracks.iter() {
            let BoardTrack::Via(via) = track else {
                continue;
            };
            let via_layers = Self::via_layer_set(board, via);
            if !via_layers.contains(layer) {
                continue;
            }
            if layer.is_copper() {
                let size = via.padstack.copper_layer(layer).shape.size;
                let radius = f64::from(size.x.max(size.y)) / 2.0;
                if radius > 0.0 {
                    let color = self.layer_color(layer, ItemClass::Via);
                    self.fill_circle_world(via.pos, radius, color);
                }
            } else if layer == F_MASK || layer == B_MASK {
                let cu = if layer == F_MASK { F_CU } else { B_CU };
                let size = via.padstack.copper_layer(cu).shape.size;
                let expansion = f64::from(board.design.solder_mask_expansion);
                let radius = f64::from(size.x.max(size.y)) / 2.0 + expansion;
                if radius > 0.0 {
                    let color = self.layer_color(layer, ItemClass::Via);
                    self.fill_circle_world(via.pos, radius, color);
                }
            }
        }
    }

    fn draw_zone_on_layer(&mut self, zone: &Zone, layer: PcbLayerId) {
        if !zone.layers.contains(layer) || !self.mask.contains(layer) {
            return;
        }
        if zone.is_rule_area {
            if !zone.outline.is_empty() {
                let color = self.layer_color(layer, ItemClass::Zone);
                for chain in &zone.outline {
                    if chain.points.len() < 2 {
                        continue;
                    }
                    let pts: Vec<(f32, f32)> =
                        chain.points.iter().map(|&p| self.proj.xy(p)).collect();
                    self.stroke_polyline_px(
                        &pts,
                        true,
                        self.proj.px(100_000.0).max(0.6),
                        color,
                        LineCap::Round,
                    );
                }
            }
            return;
        }
        let Some(fill) = zone.fills.get(&layer) else {
            // Unfilled zone: approximate with its outline when available.
            if !zone.outline.is_empty() {
                let color = self.layer_color(layer, ItemClass::Zone);
                for chain in &zone.outline {
                    if chain.points.len() < 2 {
                        continue;
                    }
                    let pts: Vec<(f32, f32)> =
                        chain.points.iter().map(|&p| self.proj.xy(p)).collect();
                    self.stroke_polyline_px(
                        &pts,
                        true,
                        self.proj.px(100_000.0).max(0.5),
                        color,
                        LineCap::Round,
                    );
                }
            }
            return;
        };
        if fill.outlines.is_empty() {
            return;
        }
        let color = self.color(zone_layer_for(layer.0), ItemClass::Zone);
        let mut builder = PathBuilder::new();
        let mut chains = 0usize;
        for chain in &fill.outlines {
            if chain.points.len() < 3 {
                continue;
            }
            let first = self.proj.xy(chain.points[0]);
            builder.move_to(first.0, first.1);
            for &point in &chain.points[1..] {
                let p = self.proj.xy(point);
                builder.line_to(p.0, p.1);
            }
            builder.close();
            chains += 1;
        }
        if chains > 0 {
            if let Some(path) = builder.finish() {
                self.apply_fill(&path, color, FillRule::EvenOdd, chains);
            }
        }
    }

    fn draw_zones_on_layer(&mut self, board: &Board, layer: PcbLayerId) {
        for zone in &board.zones {
            self.draw_zone_on_layer(zone, layer);
        }
        for footprint in board.footprints.iter() {
            for zone in &footprint.zones {
                self.draw_zone_on_layer(zone, layer);
            }
        }
    }

    fn draw_pad_holes(&mut self, board: &Board, pad: &Pad) {
        let drill = pad.padstack.drill;
        let size_x = f64::from(drill.size.x);
        let size_y = f64::from(drill.size.y);
        if size_x <= 0.0 || size_y <= 0.0 {
            return;
        }
        let (half_w, half_len_x, half_len_y) =
            if matches!(drill.shape, DrillShape::Circle | DrillShape::Undefined) {
                (size_x / 2.0, 0.0, 0.0)
            } else {
                let w = size_x.min(size_y) / 2.0;
                (w, size_x / 2.0 - w, size_y / 2.0 - w)
            };
        let (mut dx, mut dy) = rot_xy(half_len_x, half_len_y, pad.padstack.orientation.0);
        if half_len_x == 0.0 && half_len_y == 0.0 {
            dx = 0.0;
            dy = 0.0;
        }
        let x = f64::from(pad.pos.x);
        let y = f64::from(pad.pos.y);
        let draw_shape = |raster: &mut Raster, width_nm: f64, color: Color| {
            if dx == 0.0 && dy == 0.0 {
                raster.fill_circle_xy(x, y, width_nm / 2.0, color);
            } else {
                raster.fill_capsule_world(x - dx, y - dy, x + dx, y + dy, width_nm, color);
            }
        };
        match pad.attribute {
            PadAttrib::Pth => {
                let wall = self.color(LAYER_PAD_HOLEWALLS, ItemClass::Pad);
                let hole = self.color(LAYER_PAD_PLATEDHOLES, ItemClass::Pad);
                let props_size = pad.padstack.copper_layer(F_CU).shape.size;
                let wall_thickness = HOLE_WALL_THICKNESS_NM
                    .min(f64::from(props_size.x.min(props_size.y)) / 2.0)
                    .max(0.0);
                if wall_thickness > 0.0 {
                    draw_shape(self, 2.0 * half_w + 2.0 * wall_thickness, wall);
                }
                draw_shape(self, 2.0 * half_w, hole);
            }
            PadAttrib::Npth => {
                let hole = self.color(LAYER_NON_PLATEDHOLES, ItemClass::Pad);
                draw_shape(self, 2.0 * half_w, hole);
            }
            PadAttrib::Smd | PadAttrib::Conn => {}
        }
        let _ = board;
    }

    fn draw_via_hole(&mut self, via: &Via) {
        let drill = Self::via_drill_nm(via);
        if drill <= 0.0 {
            return;
        }
        let wall = self.color(LAYER_VIA_HOLEWALLS, ItemClass::Via);
        let hole = self.color(LAYER_VIA_HOLES, ItemClass::Via);
        let wall_thickness = HOLE_WALL_THICKNESS_NM.min(drill / 2.0);
        self.fill_circle_world(via.pos, drill / 2.0 + wall_thickness, wall);
        self.fill_circle_world(via.pos, drill / 2.0, hole);
    }

    fn draw_all_holes(&mut self, board: &Board) {
        for footprint in board.footprints.iter() {
            for pad in &footprint.pads {
                if self.pad_visible_anywhere(board, pad) {
                    self.draw_pad_holes(board, pad);
                }
            }
        }
        for track in board.tracks.iter() {
            let BoardTrack::Via(via) = track else {
                continue;
            };
            let via_layers = Self::via_layer_set(board, via);
            if via_layers.and(self.mask).and(board.enabled_layers).any() {
                self.draw_via_hole(via);
            }
        }
    }

    fn draw_points(&mut self, points: &[kelvin_engine::pcb::point::Point], layer: PcbLayerId) {
        if !self.mask.contains(layer) {
            return;
        }
        let color = self.layer_color(layer, ItemClass::Other);
        for point in points {
            if point.layer != layer {
                continue;
            }
            let half = f64::from(point.size) / 2.0;
            let x = f64::from(point.pos.x);
            let y = f64::from(point.pos.y);
            self.stroke_line_xy(x - half, y - half, x + half, y + half, 100_000.0, color);
            self.stroke_line_xy(x - half, y + half, x + half, y - half, 100_000.0, color);
            self.stroke_circle_xy(x, y, half / 2.0, 100_000.0, color);
        }
    }

    fn layer_order(&self) -> Vec<PcbLayerId> {
        let ranks = rendering_order(F_CU.0);
        let mut layers = self.mask.ui_order();
        layers.sort_by_key(|layer| {
            let rank = ranks.get(&layer.0).copied().unwrap_or(i32::MAX / 2);
            // Kelvin draws smaller rendering_order values on top; we paint
            // bottom-to-top, so larger values first.
            (std::cmp::Reverse(rank), layer.0)
        });
        layers
    }
}

pub(crate) fn rasterize(
    board: &Board,
    mask: Lset,
    opts: &CpuRenderOptions,
    camera: &Camera,
) -> Result<Rasterized, String> {
    let mut raster = Raster::new(board, mask, opts, camera)?;
    let layers = raster.layer_order();
    for layer in layers {
        raster.draw_zones_on_layer(board, layer);
        raster.draw_board_drawings_on_layer(board, layer);
        for footprint in board.footprints.iter() {
            raster.draw_footprint_items_on_layer(board, footprint, layer);
        }
        raster.draw_tracks_on_layer(board, layer);
        raster.draw_pads_on_layer(board, layer);
        raster.draw_vias_on_layer(board, layer);
        raster.draw_points(&board.points, layer);
        for footprint in board.footprints.iter() {
            raster.draw_points(&footprint.points, layer);
        }
    }
    raster.draw_all_holes(board);
    Ok(Rasterized {
        pixmap: raster.pixmap,
        primitives: raster.cache_primitives,
    })
}
