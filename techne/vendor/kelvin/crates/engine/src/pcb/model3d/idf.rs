// Port of KiCad 10.0.8 plugins/3d/idf/s3d_plugin_idf.cpp: `Load` of a component outline file (`loadIDFOutline`) with
// getColor, addOutline, getOutlineModel, addSegment and vrmlToSG.

use std::collections::HashMap;
use std::path::Path;

use super::idf_board::{read_board, IdfBoard};
use super::idf_outlines::{read_component_outline, CompOutline};
use super::sg::{calc_tri_norm, sg_vector, Appearance, FaceSet, Link, Scene, Shape, Transform};
use crate::pcb::export::idf_common::{IdfOutline, IdfSegment};
use crate::pcb::export::vrml::vrml_layer::VrmlLayer;

const NCOLORS: i32 = 6;

const PALETTE: [([f32; 3], [f32; 3]); NCOLORS as usize] = [
    ([0.8, 0.0, 0.8], [0.6, 0.0, 0.6]),
    ([0.69, 0.14, 0.14], [0.69, 0.14, 0.14]),
    ([1.0, 0.44, 0.0], [1.0, 0.44, 0.0]),
    ([0.93, 0.94, 0.16], [0.93, 0.94, 0.16]),
    ([0.1, 0.11, 0.88], [0.1, 0.11, 0.88]),
    ([0.32, 0.07, 0.64], [0.32, 0.07, 0.64]),
];

fn get_color(index: i32, next: &mut i32) -> Appearance {
    let chosen = if index == -1 { *next } else { index };
    let (specular, diffuse) = match chosen {
        0 => ([0.13, 0.81, 0.22], [0.13, 0.81, 0.22]),
        1..=NCOLORS => PALETTE[(chosen - 1) as usize],
        _ => ([0.32, 0.07, 0.64], [0.32, 0.07, 0.64]),
    };
    if index == -1 {
        *next += 1;
        if *next > NCOLORS {
            *next = 1;
        }
    }
    Appearance { specular, diffuse, shininess: 0.3, ..Appearance::default() }
}

fn add_segment(model: &mut VrmlLayer, seg: &IdfSegment, icont: usize, iseg: usize) -> bool {
    if seg.angle != 0.0 {
        if seg.is_circle() {
            if iseg != 0 {
                return false;
            }
            model.append_circle(seg.center.x, seg.center.y, seg.radius, icont, false);
            return true;
        }
        model.append_arc(seg.center.x, seg.center.y, seg.radius, seg.offset_angle, seg.angle, icont);
        return true;
    }
    model.add_vertex(icont, seg.start_point.x, seg.start_point.y);
    true
}

fn get_outline_model(model: &mut VrmlLayer, items: &[IdfOutline]) -> bool {
    if items.is_empty() {
        return false;
    }
    for contour in items {
        let nvcont = model.new_contour(false);
        if contour.outline.is_empty() {
            return false;
        }
        for (iseg, seg) in contour.outline.iter().enumerate() {
            if !add_segment(model, seg, nvcont, iseg) {
                return false;
            }
        }
    }
    true
}

fn vrml_to_sg(vpcb: &mut VrmlLayer, color_index: i32, next_color: &mut i32, top: f64, bottom: f64) -> Option<Scene> {
    vpcb.tesselate(None, false);
    let (top, bottom) = if top < bottom { (bottom, top) } else { (top, bottom) };
    let triangles = vpcb.get_3d_triangles(None, top, bottom)?;
    if triangles.plane.len() % 3 != 0 || triangles.side.len() % 3 != 0 {
        return None;
    }
    let vlist: Vec<[f64; 3]> = triangles.vertices.chunks_exact(3).map(|v| [v[0], v[1], v[2]]).collect();
    let half = vlist.len() / 2;
    let plane_normals: Vec<[f64; 3]> = std::iter::repeat_n([0.0, 0.0, 1.0], half).chain(std::iter::repeat_n([0.0, 0.0, -1.0], half)).collect();
    let mut side_coords = Vec::with_capacity(triangles.side.len());
    let mut side_normals = Vec::with_capacity(triangles.side.len());
    for triangle in triangles.side.chunks_exact(3) {
        let [p1, p2, p3] = [0, 1, 2].map(|k| vlist[triangle[k] as usize]);
        side_coords.extend([p1, p2, p3]);
        side_normals.extend([calc_tri_norm(p1, p2, p3); 3]);
    }
    let side_index: Vec<i32> = (0..side_coords.len() as i32).collect();
    let appearance = get_color(color_index, next_color);
    Some(Scene {
        transforms: vec![Transform { shapes: vec![Link::Child(0), Link::Child(1)], ..Transform::default() }],
        shapes: vec![
            Shape { appearance: Some(Link::Child(0)), face_set: Some(Link::Child(0)) },
            Shape { appearance: Some(Link::Ref(0)), face_set: Some(Link::Child(1)) },
        ],
        appearances: vec![appearance],
        face_sets: vec![
            FaceSet { coords: Some(Link::Child(0)), coord_index: Some(0), normals: Some(Link::Child(0)), colors: None },
            FaceSet { coords: Some(Link::Child(1)), coord_index: Some(1), normals: Some(Link::Child(1)), colors: None },
        ],
        coords: vec![vlist, side_coords],
        coord_indices: vec![triangles.plane, side_index],
        normals: vec![plane_normals, side_normals],
        colors: Vec::new(),
    })
}

fn add_outline(outline: &CompOutline, next_color: &mut i32) -> Option<Scene> {
    let mut vpcb = VrmlLayer::new();
    if !get_outline_model(&mut vpcb, &outline.outlines) {
        return None;
    }
    vpcb.ensure_winding(0, false);
    let (mut top, mut bot) = (outline.thickness, 0.0);
    if top < bot {
        bot = top;
        top = 0.0;
    }
    vrml_to_sg(&mut vpcb, -1, next_color, top, bot)
}

pub fn load_idf_outline(path: &Path, next_color: &mut i32) -> Option<Scene> {
    let bytes = std::fs::read(path).ok()?;
    let outline = read_component_outline(&String::from_utf8_lossy(&bytes)).ok()?;
    add_outline(&outline, next_color)
}

fn make_board(board: &IdfBoard, next_color: &mut i32) -> Option<Scene> {
    if board.outline.is_empty() {
        return None;
    }
    let mut vpcb = VrmlLayer::new();
    if !get_outline_model(&mut vpcb, &board.outline) {
        return None;
    }
    vpcb.ensure_winding(0, false);
    for contour in (1..board.outline.len()).rev() {
        vpcb.ensure_winding(contour, true);
    }
    for hole in board.drills.iter().chain(board.components.values().flat_map(|component| &component.drills)) {
        vpcb.add_circle(hole.x, hole.y, hole.diameter / 2.0, true, false);
    }
    vrml_to_sg(&mut vpcb, 0, next_color, board.thickness, 0.0)
}

fn make_components(board: &IdfBoard, scene: &mut Scene, next_color: &mut i32) -> bool {
    let mut grafted: HashMap<&str, usize> = HashMap::new();
    let mut count = 0;
    for component in board.components.values() {
        let bottom = component.position.is_some_and(|position| position.bottom);
        let (vx, vy, va) = component.position.map_or((0.0, 0.0, 0.0), |position| (position.x, position.y, position.angle));
        for placed in &component.outlines {
            let Some(outline) = board.library.get(&placed.uid) else { continue };
            if outline.thickness.abs() < 0.001 {
                continue;
            }
            let (tx, ty, ta) = (placed.x + vx, placed.y + vy, placed.angle + va);
            let link = match grafted.get(placed.uid.as_str()) {
                Some(&index) => Link::Ref(index),
                None => {
                    let Some(sub) = add_outline(outline, next_color) else { continue };
                    let index = scene.graft(sub);
                    grafted.insert(placed.uid.as_str(), index);
                    count += 1;
                    Link::Child(index)
                }
            };
            let mut place = Transform { transforms: vec![link], ..Transform::default() };
            if bottom {
                place.translation = [tx, ty, -placed.z];
                let angle = -ta * std::f64::consts::PI / 360.0;
                place.rotation_axis = sg_vector(-angle.sin(), angle.cos(), 0.0);
                place.rotation_angle = std::f64::consts::PI;
            } else {
                place.translation = [tx, ty, placed.z + board.thickness];
                place.rotation_axis = [0.0, 0.0, 1.0];
                place.rotation_angle = ta * std::f64::consts::PI / 180.0;
            }
            let index = scene.transforms.len();
            scene.transforms.push(place);
            scene.transforms[0].transforms.push(Link::Child(index));
        }
    }
    count > 0
}

fn make_other_outlines(board: &IdfBoard, scene: &mut Scene, next_color: &mut i32) -> bool {
    let mut count = 0;
    for other in board.others.values() {
        if other.thickness.abs() < 0.001 {
            continue;
        }
        let mut vpcb = VrmlLayer::new();
        if !get_outline_model(&mut vpcb, &other.outlines) {
            continue;
        }
        vpcb.ensure_winding(0, false);
        for contour in (1..other.outlines.len()).rev() {
            vpcb.ensure_winding(contour, true);
        }
        let (top, bottom) = if other.bottom { (0.0, -other.thickness) } else { (board.thickness + other.thickness, board.thickness) };
        if let Some(sub) = vrml_to_sg(&mut vpcb, -1, next_color, top, bottom) {
            let index = scene.graft(sub);
            scene.transforms[0].transforms.push(Link::Child(index));
            count += 1;
        }
    }
    count > 0
}

pub fn load_idf_board(path: &Path, next_color: &mut i32) -> Option<Scene> {
    let bytes = std::fs::read(path).ok()?;
    let library = ["emp", "EMP"].iter().map(|extension| path.with_extension(extension)).find_map(|library| std::fs::read(library).ok());
    let library = library.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let board = read_board(&String::from_utf8_lossy(&bytes), library.as_deref()).ok()?;
    let mut scene = Scene { transforms: vec![Transform::default()], ..Scene::default() };
    let drawn_board = match make_board(&board, next_color) {
        Some(sub) => {
            let index = scene.graft(sub);
            scene.transforms[0].transforms.push(Link::Child(index));
            true
        }
        None => false,
    };
    let drawn_components = make_components(&board, &mut scene, next_color);
    let drawn_others = make_other_outlines(&board, &mut scene, next_color);
    (drawn_board || drawn_components || drawn_others).then_some(scene)
}
