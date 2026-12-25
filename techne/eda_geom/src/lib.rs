//! Geometria inteira em nanômetros e índice espacial para o motor EDA.
//!
//! O motor Kelvin/KiCad usa coordenadas inteiras em nm; este crate oferece os
//! tipos básicos (ponto, caixa, segmento) e um grid espacial determinístico
//! para substituir as varreduras O(n²) do DRC/conectividade atuais.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const NM_PER_MM: i64 = 1_000_000;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Pt {
    pub x: i64,
    pub y: i64,
}

impl Pt {
    pub const fn new(x: i64, y: i64) -> Self {
        Pt { x, y }
    }
    pub fn from_mm(x: f64, y: f64) -> Self {
        Pt {
            x: (x * 1e6).round() as i64,
            y: (y * 1e6).round() as i64,
        }
    }
    pub fn to_mm(self) -> (f64, f64) {
        (self.x as f64 / 1e6, self.y as f64 / 1e6)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BBox {
    pub min: Pt,
    pub max: Pt,
}

impl BBox {
    pub fn new(a: Pt, b: Pt) -> Self {
        BBox {
            min: Pt::new(a.x.min(b.x), a.y.min(b.y)),
            max: Pt::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }
    pub fn from_center_half(c: Pt, hw: i64, hh: i64) -> Self {
        BBox {
            min: Pt::new(c.x - hw, c.y - hh),
            max: Pt::new(c.x + hw, c.y + hh),
        }
    }
    pub fn expand(self, d: i64) -> Self {
        BBox {
            min: Pt::new(self.min.x - d, self.min.y - d),
            max: Pt::new(self.max.x + d, self.max.y + d),
        }
    }
    pub fn union(self, o: BBox) -> BBox {
        BBox {
            min: Pt::new(self.min.x.min(o.min.x), self.min.y.min(o.min.y)),
            max: Pt::new(self.max.x.max(o.max.x), self.max.y.max(o.max.y)),
        }
    }
    pub fn intersects(self, o: BBox) -> bool {
        self.min.x <= o.max.x
            && self.max.x >= o.min.x
            && self.min.y <= o.max.y
            && self.max.y >= o.min.y
    }
    pub fn contains_pt(self, p: Pt) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn contains(self, o: BBox) -> bool {
        self.contains_pt(o.min) && self.contains_pt(o.max)
    }
    pub fn width(self) -> i64 {
        self.max.x - self.min.x
    }
    pub fn height(self) -> i64 {
        self.max.y - self.min.y
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub a: Pt,
    pub b: Pt,
}

impl Segment {
    pub fn bbox(self) -> BBox {
        BBox::new(self.a, self.b)
    }
}

/// Distância ao quadrado de um ponto a um segmento, em i128 para não estourar.
pub fn dist_sq_point_seg(p: Pt, a: Pt, b: Pt) -> i128 {
    let abx = (b.x - a.x) as i128;
    let aby = (b.y - a.y) as i128;
    let apx = (p.x - a.x) as i128;
    let apy = (p.y - a.y) as i128;
    let len2 = abx * abx + aby * aby;
    if len2 == 0 {
        return apx * apx + apy * apy;
    }
    let t = ((apx * abx + apy * aby) as f64 / len2 as f64).clamp(0.0, 1.0);
    let dx = abx as f64 - (apx as f64 - abx as f64 * t) - abx as f64 * t;
    // projeção direta em i128/f64 evita perda: calcula ponto mais próximo
    let px = a.x as f64 + abx as f64 * t;
    let py = a.y as f64 + aby as f64 * t;
    let _ = dx;
    let ddx = p.x as f64 - px;
    let ddy = p.y as f64 - py;
    (ddx * ddx + ddy * ddy).round() as i128
}

/// Distância ao quadrado entre dois segmentos (0 se cruzam/tocam).
pub fn dist_sq_seg_seg(s: Segment, t: Segment) -> i128 {
    if segs_intersect(s, t) {
        return 0;
    }
    dist_sq_point_seg(s.a, t.a, t.b)
        .min(dist_sq_point_seg(s.b, t.a, t.b))
        .min(dist_sq_point_seg(t.a, s.a, s.b))
        .min(dist_sq_point_seg(t.b, s.a, s.b))
}

fn orient(a: Pt, b: Pt, c: Pt) -> i128 {
    (b.x - a.x) as i128 * (c.y - a.y) as i128 - (b.y - a.y) as i128 * (c.x - a.x) as i128
}
fn on_seg(a: Pt, b: Pt, c: Pt) -> bool {
    c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
}
pub fn segs_intersect(s: Segment, t: Segment) -> bool {
    let o1 = orient(s.a, s.b, t.a);
    let o2 = orient(s.a, s.b, t.b);
    let o3 = orient(t.a, t.b, s.a);
    let o4 = orient(t.a, t.b, s.b);
    if ((o1 > 0 && o2 < 0) || (o1 < 0 && o2 > 0)) && ((o3 > 0 && o4 < 0) || (o3 < 0 && o4 > 0)) {
        return true;
    }
    (o1 == 0 && on_seg(s.a, s.b, t.a))
        || (o2 == 0 && on_seg(s.a, s.b, t.b))
        || (o3 == 0 && on_seg(t.a, t.b, s.a))
        || (o4 == 0 && on_seg(t.a, t.b, s.b))
}

/// Item inserido no índice espacial (bbox já expandida pela clearance, se for o caso).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpatialItem {
    pub id: u32,
    pub layer: i32,
    pub bbox: BBox,
}

/// Grid espacial determinístico (BTreeMap): ideal para broad-phase de DRC,
/// hit-test e consultas por região sem varrer a placa inteira.
#[derive(Clone, Debug)]
pub struct SpatialGrid {
    cell: i64,
    cells: BTreeMap<(i32, i32), Vec<usize>>,
    items: Vec<SpatialItem>,
}

impl SpatialGrid {
    pub fn new(cell_nm: i64) -> Self {
        SpatialGrid {
            cell: cell_nm.max(1),
            cells: BTreeMap::new(),
            items: Vec::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn insert(&mut self, item: SpatialItem) {
        let idx = self.items.len();
        let (x0, y0, x1, y1) = self.cell_range(item.bbox);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                self.cells.entry((cx, cy)).or_default().push(idx);
            }
        }
        self.items.push(item);
    }
    fn cell_coord(&self, v: i64) -> i32 {
        v.div_euclid(self.cell) as i32
    }
    fn cell_range(&self, b: BBox) -> (i32, i32, i32, i32) {
        (
            self.cell_coord(b.min.x),
            self.cell_coord(b.min.y),
            self.cell_coord(b.max.x),
            self.cell_coord(b.max.y),
        )
    }
    /// Candidatos cuja bbox intersecta a consulta, ordenados por id de item.
    pub fn query(&self, area: BBox) -> Vec<usize> {
        let mut seen = BTreeSet::new();
        let (x0, y0, x1, y1) = self.cell_range(area);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                if let Some(list) = self.cells.get(&(cx, cy)) {
                    for &i in list {
                        if self.items[i].bbox.intersects(area) {
                            seen.insert(i);
                        }
                    }
                }
            }
        }
        seen.into_iter().collect()
    }
    /// IDs lógicos (`SpatialItem::id`) dos candidatos que tocam a área e a camada.
    pub fn query_ids(&self, area: BBox, layer: i32) -> Vec<u32> {
        self.query(area)
            .into_iter()
            .filter(|&i| self.items[i].layer == layer)
            .map(|i| self.items[i].id)
            .collect()
    }
    /// Pares de itens na mesma camada com bbox intersectando (broad-phase),
    /// sem repetir e em ordem determinística.
    pub fn overlapping_pairs(&self) -> Vec<(usize, usize)> {
        let mut pairs = BTreeSet::new();
        for (_, list) in &self.cells {
            for a in 0..list.len() {
                for b in a + 1..list.len() {
                    let (i, j) = (list[a].min(list[b]), list[a].max(list[b]));
                    if i != j
                        && self.items[i].layer == self.items[j].layer
                        && self.items[i].bbox.intersects(self.items[j].bbox)
                    {
                        pairs.insert((i, j));
                    }
                }
            }
        }
        pairs.into_iter().collect()
    }
    pub fn item(&self, index: usize) -> Option<&SpatialItem> {
        self.items.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed >> 33
    }

    #[test]
    fn caixa_e_distancias_inteiras() {
        let b = BBox::new(Pt::new(10, 20), Pt::new(0, 0));
        assert_eq!(b.min, Pt::new(0, 0));
        assert!(b.contains_pt(Pt::new(5, 5)));
        assert!(b.intersects(BBox::new(Pt::new(9, 9), Pt::new(20, 20))));
        assert!(!b.intersects(BBox::new(Pt::new(11, 11), Pt::new(20, 20))));
        assert_eq!(
            dist_sq_point_seg(Pt::new(5, 5), Pt::new(0, 0), Pt::new(10, 0)),
            25
        );
        assert_eq!(
            dist_sq_point_seg(Pt::new(-3, 4), Pt::new(0, 0), Pt::new(10, 0)),
            25
        );
        let a = Segment {
            a: Pt::new(0, 0),
            b: Pt::new(10, 0),
        };
        let c = Segment {
            a: Pt::new(5, -5),
            b: Pt::new(5, 5),
        };
        assert_eq!(dist_sq_seg_seg(a, c), 0);
        let d = Segment {
            a: Pt::new(0, 3),
            b: Pt::new(10, 3),
        };
        assert_eq!(dist_sq_seg_seg(a, d), 9);
    }

    #[test]
    fn grid_consulta_igual_a_forca_bruta() {
        let mut rng = 12345u64;
        let mut items = Vec::new();
        for id in 0..200u32 {
            let x = (lcg(&mut rng) % 100_000_000) as i64;
            let y = (lcg(&mut rng) % 100_000_000) as i64;
            let w = (lcg(&mut rng) % 2_000_000) as i64;
            let h = (lcg(&mut rng) % 2_000_000) as i64;
            items.push(SpatialItem {
                id,
                layer: (id % 4) as i32,
                bbox: BBox::new(Pt::new(x, y), Pt::new(x + w, y + h)),
            });
        }
        let mut grid = SpatialGrid::new(NM_PER_MM);
        for it in &items {
            grid.insert(it.clone());
        }
        let mut rng2 = 999u64;
        for _ in 0..100 {
            let x = (lcg(&mut rng2) % 100_000_000) as i64;
            let y = (lcg(&mut rng2) % 100_000_000) as i64;
            let q = BBox::new(Pt::new(x, y), Pt::new(x + 3_000_000, y + 3_000_000));
            let got: Vec<usize> = grid.query(q);
            let want: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.bbox.intersects(q))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(got, want);
            let ids = grid.query_ids(q, 1);
            let mut want_ids: Vec<u32> = items
                .iter()
                .filter(|it| it.layer == 1 && it.bbox.intersects(q))
                .map(|it| it.id)
                .collect();
            want_ids.sort();
            assert_eq!(ids, want_ids);
        }
        // broad-phase pares == força bruta
        let got = grid.overlapping_pairs();
        let mut brute = Vec::new();
        for i in 0..items.len() {
            for j in i + 1..items.len() {
                if items[i].layer == items[j].layer && items[i].bbox.intersects(items[j].bbox) {
                    brute.push((i, j));
                }
            }
        }
        assert_eq!(got, brute);
    }

    #[test]
    fn grid_dezesseis_mil_itens_broad_phase_rapido() {
        // 16k itens em grade espaçada: cada um só olha vizinhos da sua célula.
        let mut grid = SpatialGrid::new(NM_PER_MM);
        for i in 0..16_000u32 {
            let x = (i % 160) as i64 * 2_000_000;
            let y = (i / 160) as i64 * 2_000_000;
            grid.insert(SpatialItem {
                id: i,
                layer: 0,
                bbox: BBox::from_center_half(Pt::new(x, y), 200_000, 200_000),
            });
        }
        let t = std::time::Instant::now();
        let pairs = grid.overlapping_pairs();
        let elapsed = t.elapsed();
        assert!(pairs.is_empty());
        assert!(elapsed.as_millis() < 2000, "broad-phase lento: {elapsed:?}");
    }
}
