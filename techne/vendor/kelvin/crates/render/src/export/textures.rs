use rayon::prelude::*;

use super::board3d::{BoardShape, Face};
use super::raster::{coverage, Grid};

const COPPER_RELIEF_UM: f32 = 35.0;
const MASK_RELIEF_UM: f32 = 18.0;
const SILK_RELIEF_UM: f32 = 14.0;
const SLOPE_STRENGTH: f32 = 0.45;
const COPPER_SHOWS_THROUGH: f32 = 0.14;
const SUBSTRATE: [f32; 3] = [0.40, 0.37, 0.21];
const COVERED_COPPER: [f32; 3] = [0.80, 0.55, 0.30];

pub struct FaceImages {
    pub base_colour: Vec<u8>,
    pub material: Vec<u8>,
    pub normal: Vec<u8>,
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

pub fn encode(rgb: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header into memory");
    writer.write_image_data(rgb).expect("PNG data into memory");
    writer.finish().expect("PNG end into memory");
    out
}

struct Layers {
    copper: Vec<u8>,
    exposed: Vec<u8>,
    openings: Vec<u8>,
    silk: Vec<u8>,
}

struct Pixel {
    metal: f32,
    open: f32,
    ink: f32,
}

impl Layers {
    fn of(face: &Face, grid: &Grid) -> Layers {
        Layers { copper: coverage(&face.copper, grid), exposed: coverage(&face.exposed, grid), openings: coverage(&face.openings, grid), silk: coverage(&face.silk, grid) }
    }

    fn at(&self, i: usize) -> Pixel {
        let share = |layer: &[u8]| f32::from(layer[i]) / 255.0;
        let open = share(&self.openings);
        Pixel { metal: (share(&self.copper) + share(&self.exposed)).min(1.0), open, ink: share(&self.silk) * (1.0 - open) }
    }

    fn relief(&self, i: usize) -> f32 {
        let Pixel { metal, open, ink } = self.at(i);
        COPPER_RELIEF_UM * metal + MASK_RELIEF_UM * (1.0 - open) + SILK_RELIEF_UM * ink
    }
}

pub fn face(shape: &BoardShape, face: &Face, grid: &Grid) -> FaceImages {
    let layers = Layers::of(face, grid);
    let pixels = grid.width * grid.height;
    let mask_rgb = [face.mask_colour[0], face.mask_colour[1], face.mask_colour[2]];
    let mask_alpha = face.mask_colour[3];
    let mut base_colour = vec![0u8; pixels * 3];
    let mut material = vec![0u8; pixels * 3];
    base_colour.par_chunks_mut(3).zip(material.par_chunks_mut(3)).enumerate().for_each(|(i, (colour, surface))| {
        let Pixel { metal, open, ink } = layers.at(i);
        let covered = mix(mix(SUBSTRATE, COVERED_COPPER, metal), mask_rgb, mask_alpha * (1.0 - COPPER_SHOWS_THROUGH * metal));
        let bare = mix(SUBSTRATE, shape.finish_colour, metal);
        let mixed = mix(mix(covered, bare, open), face.silk_colour, ink);
        colour.copy_from_slice(&mixed.map(byte));
        let covered_roughness = 0.46;
        let bare_roughness = 0.80 + (0.34 - 0.80) * metal;
        let roughness = covered_roughness + (bare_roughness - covered_roughness) * open;
        let roughness = roughness + (0.72 - roughness) * ink;
        let metallic = open * metal * (1.0 - ink);
        let coat = (1.0 - open) * (1.0 - ink);
        surface.copy_from_slice(&[byte(coat), byte(roughness), byte(metallic)]);
    });
    FaceImages { base_colour, material, normal: normals(&layers, grid) }
}

pub fn normal_size(grid: &Grid) -> (usize, usize) {
    (grid.width.div_ceil(2), grid.height.div_ceil(2))
}

fn normals(layers: &Layers, grid: &Grid) -> Vec<u8> {
    let (width, tall) = normal_size(grid);
    let at = |x: isize, y: isize| layers.relief(y.clamp(0, grid.height as isize - 1) as usize * grid.width + x.clamp(0, grid.width as isize - 1) as usize);
    let block = |x: isize, y: isize| (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0;
    let step = 2.0 * grid.pixel_size_um();
    let mut out = vec![0u8; width * tall * 3];
    out.par_chunks_mut(3).enumerate().for_each(|(i, pixel)| {
        let (x, y) = ((i % width) as isize * 2, (i / width) as isize * 2);
        let across = (block(x + 2, y) - block(x - 2, y)) / (2.0 * step) * SLOPE_STRENGTH;
        let down = (block(x, y + 2) - block(x, y - 2)) / (2.0 * step) * SLOPE_STRENGTH;
        let length = (across * across + down * down + 1.0).sqrt();
        let normal = [-across / length, down / length, 1.0 / length];
        pixel.copy_from_slice(&normal.map(|v| byte(v * 0.5 + 0.5)));
    });
    out
}
