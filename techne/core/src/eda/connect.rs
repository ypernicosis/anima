//! Conectividade real da placa: ilhas de cobre por rede, ratsnest entre
//! ilhas ainda não ligadas e distâncias exatas entre pads/trilhas/vias.
//!
//! O ratsnest antigo só olhava os pads de cada rede e nunca sumia; aqui a
//! união é feita pelo cobre efetivamente colocado (pads, trilhas e vias do
//! mesmo net que se tocam).

use super::*;

/// Tolerance for copper touching another copper item, in mm.
pub(crate) const EPS: f32 = 0.02;

/// A pad's world rectangle: centre, size and absolute rotation (deg).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PadBox {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
}

impl PadBox {
    pub(crate) fn new(f: &Footprint, p: &Pad) -> PadBox {
        let (cx, cy) = f.pad_world(p);
        PadBox {
            cx,
            cy,
            w: p.w,
            h: p.h,
            rot: (f.rotation as f32 + p.rotation).rem_euclid(360.0),
        }
    }

    pub(crate) fn corners(&self) -> [(f32, f32); 4] {
        let (hw, hh) = (self.w / 2.0, self.h / 2.0);
        let r = self.rot.to_radians();
        let (s, c) = (r.sin(), r.cos());
        let pt = |x: f32, y: f32| (self.cx + x * c - y * s, self.cy + x * s + y * c);
        [pt(-hw, -hh), pt(hw, -hh), pt(hw, hh), pt(-hw, hh)]
    }

    /// Transform a world point into the pad's local (unrotated) frame.
    pub(crate) fn local(&self, p: (f32, f32)) -> (f32, f32) {
        let r = (-self.rot).to_radians();
        let (s, c) = (r.sin(), r.cos());
        let dx = p.0 - self.cx;
        let dy = p.1 - self.cy;
        (dx * c - dy * s, dx * s + dy * c)
    }

    /// Whether a point is inside the rectangle (inclusive) with margin.
    #[allow(dead_code)]
    pub(crate) fn contains(&self, p: (f32, f32), margin: f32) -> bool {
        let (x, y) = self.local(p);
        x >= -self.w / 2.0 - margin
            && x <= self.w / 2.0 + margin
            && y >= -self.h / 2.0 - margin
            && y <= self.h / 2.0 + margin
    }
}

pub(crate) fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub(crate) fn seg_point(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let l = ab.0 * ab.0 + ab.1 * ab.1;
    if l < 1e-9 {
        return dist(p, a);
    }
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / l).clamp(0.0, 1.0);
    dist(p, (a.0 + ab.0 * t, a.1 + ab.1 * t))
}

fn orient(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn on_seg(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    c.0 >= a.0.min(b.0) - 1e-5
        && c.0 <= a.0.max(b.0) + 1e-5
        && c.1 >= a.1.min(b.1) - 1e-5
        && c.1 <= a.1.max(b.1) + 1e-5
}

fn segments_intersect(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0))
        && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0))
    {
        return true;
    }
    (o1.abs() < 1e-6 && on_seg(a, b, c))
        || (o2.abs() < 1e-6 && on_seg(a, b, d))
        || (o3.abs() < 1e-6 && on_seg(c, d, a))
        || (o4.abs() < 1e-6 && on_seg(c, d, b))
}

/// Exact distance between two segments (0 when they cross).
pub(crate) fn seg_seg(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> f32 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    seg_point(a, c, d)
        .min(seg_point(b, c, d))
        .min(seg_point(c, a, b))
        .min(seg_point(d, a, b))
}

fn point_in_poly(p: (f32, f32), poly: &[(f32, f32); 4]) -> bool {
    let mut inside = false;
    let mut j = 3;
    for i in 0..4 {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let hit =
            ((yi > p.1) != (yj > p.1)) && (p.0 < (xj - xi) * (p.1 - yi) / (yj - yi + 1e-12) + xi);
        if hit {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Distance from a segment to an axis-aligned rectangle centred at origin.
fn seg_aabb_distance(a: (f32, f32), b: (f32, f32), hw: f32, hh: f32) -> f32 {
    let inside = |p: (f32, f32)| p.0 >= -hw && p.0 <= hw && p.1 >= -hh && p.1 <= hh;
    if inside(a) || inside(b) {
        return 0.0;
    }
    let c0 = (-hw, -hh);
    let c1 = (hw, -hh);
    let c2 = (hw, hh);
    let c3 = (-hw, hh);
    seg_seg(a, b, c0, c1)
        .min(seg_seg(a, b, c1, c2))
        .min(seg_seg(a, b, c2, c3))
        .min(seg_seg(a, b, c3, c0))
}

/// Exact distance between a pad (rotated rectangle) and a segment.
pub(crate) fn pad_seg_distance(pad: &PadBox, a: (f32, f32), b: (f32, f32)) -> f32 {
    let la = pad.local(a);
    let lb = pad.local(b);
    seg_aabb_distance(la, lb, pad.w / 2.0, pad.h / 2.0)
}

/// Distance between two pads (rotated rectangles, 0 when they overlap).
pub(crate) fn pad_pad_distance(a: &PadBox, b: &PadBox) -> f32 {
    let ca = a.corners();
    let cb = b.corners();
    if ca.iter().any(|p| point_in_poly(*p, &cb)) || cb.iter().any(|p| point_in_poly(*p, &ca)) {
        return 0.0;
    }
    let mut best = f32::MAX;
    for i in 0..4 {
        for j in 0..4 {
            let d = seg_seg(ca[i], ca[(i + 1) % 4], cb[j], cb[(j + 1) % 4]);
            if d < best {
                best = d;
            }
        }
    }
    best
}

/// Distance from a point (via centre) to a pad.
pub(crate) fn point_pad_distance(p: (f32, f32), pad: &PadBox) -> f32 {
    let (x, y) = pad.local(p);
    let dx = (x.abs() - pad.w / 2.0).max(0.0);
    let dy = (y.abs() - pad.h / 2.0).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn new(n: usize) -> Self {
        Dsu((0..n).collect())
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[b] = a;
        }
    }
}

enum Item<'a> {
    Pad(PadBox),
    Track(&'a Track),
    Via(&'a Via),
}

impl Item<'_> {
    fn pos(&self) -> (f32, f32) {
        match self {
            Item::Pad(b) => (b.cx, b.cy),
            Item::Track(t) => ((t.a.0 + t.b.0) / 2.0, (t.a.1 + t.b.1) / 2.0),
            Item::Via(v) => (v.x, v.y),
        }
    }
}

/// Islands of one net: DSU components of pads that contain at least one pad.
/// Each island lists the pad indices (index into `pads` of the board).
fn net_islands(pcb: &Pcb, net: &str) -> Vec<Vec<(f32, f32)>> {
    let mut items: Vec<Item> = Vec::new();
    for f in &pcb.footprints {
        for p in &f.pads {
            if p.net == net {
                items.push(Item::Pad(PadBox::new(f, p)));
            }
        }
    }
    if items.len() < 2 {
        return if items.is_empty() {
            Vec::new()
        } else {
            vec![items.iter().map(|i| i.pos()).collect()]
        };
    }
    for t in &pcb.tracks {
        if t.net == net {
            items.push(Item::Track(t));
        }
    }
    for v in &pcb.vias {
        if v.net == net {
            items.push(Item::Via(v));
        }
    }
    let n = items.len();
    let mut dsu = Dsu::new(n);
    for i in 0..n {
        for j in (i + 1)..n {
            let touches = match (&items[i], &items[j]) {
                (Item::Pad(a), Item::Pad(b)) => pad_pad_distance(a, b) <= EPS,
                (Item::Pad(pad), Item::Track(t)) | (Item::Track(t), Item::Pad(pad)) => {
                    pad_seg_distance(pad, t.a, t.b) <= t.width / 2.0 + EPS
                }
                (Item::Pad(pad), Item::Via(v)) | (Item::Via(v), Item::Pad(pad)) => {
                    point_pad_distance((v.x, v.y), pad) <= v.size / 2.0 + EPS
                }
                (Item::Track(a), Item::Track(b)) => {
                    a.layer == b.layer
                        && seg_seg(a.a, a.b, b.a, b.b) <= (a.width + b.width) / 2.0 + EPS
                }
                (Item::Track(t), Item::Via(v)) | (Item::Via(v), Item::Track(t)) => {
                    seg_point((v.x, v.y), t.a, t.b) <= v.size / 2.0 + t.width / 2.0 + EPS
                }
                (Item::Via(a), Item::Via(b)) => {
                    dist((a.x, a.y), (b.x, b.y)) <= (a.size + b.size) / 2.0 + EPS
                }
            };
            if touches {
                dsu.union(i, j);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<(f32, f32)>> = HashMap::new();
    for i in 0..n {
        if let Item::Pad(b) = &items[i] {
            let root = dsu.find(i);
            groups.entry(root).or_default().push((b.cx, b.cy));
        }
    }
    groups.into_values().collect()
}

/// Airwires between islands of each net that copper has not joined yet.
pub fn ratsnest(pcb: &Pcb) -> Vec<((f32, f32), (f32, f32), String)> {
    let mut nets: Vec<String> = Vec::new();
    for f in &pcb.footprints {
        for p in &f.pads {
            if !p.net.is_empty() && !nets.contains(&p.net) {
                nets.push(p.net.clone());
            }
        }
    }
    nets.sort();
    let mut out = Vec::new();
    for net in nets {
        let islands = net_islands(pcb, &net);
        if islands.len() < 2 {
            continue;
        }
        // nearest pair of pads between two islands
        let nearest = |a: &Vec<(f32, f32)>, b: &Vec<(f32, f32)>| -> ((f32, f32), (f32, f32), f32) {
            let mut best = ((a[0]), (b[0]), f32::MAX);
            for &pa in a {
                for &pb in b {
                    let d = dist(pa, pb);
                    if d < best.2 {
                        best = (pa, pb, d);
                    }
                }
            }
            best
        };
        let mut used = vec![islands[0].clone()];
        let mut rest: Vec<Vec<(f32, f32)>> = islands[1..].to_vec();
        while !rest.is_empty() {
            let mut best: Option<(usize, usize, (f32, f32), (f32, f32), f32)> = None;
            for (ui, u) in used.iter().enumerate() {
                for (ri, r) in rest.iter().enumerate() {
                    let (pa, pb, d) = nearest(u, r);
                    if best.is_none_or(|b| d < b.4) {
                        best = Some((ui, ri, pa, pb, d));
                    }
                }
            }
            if let Some((_, ri, pa, pb, _)) = best {
                out.push((pa, pb, net.clone()));
                used.push(rest.remove(ri));
            } else {
                break;
            }
        }
    }
    out
}

/// Number of islands (copper components with at least one pad) for a net.
pub fn net_island_count(pcb: &Pcb, net: &str) -> usize {
    net_islands(pcb, net).len()
}

/// Total routed track length for a net, in mm.
pub fn net_length(pcb: &Pcb, net: &str) -> f32 {
    pcb.tracks
        .iter()
        .filter(|t| t.net == net)
        .map(|t| dist(t.a, t.b))
        .sum()
}

/// Whether two pads are connected by copper of their shared net.
pub fn pads_connected(pcb: &Pcb, a: (&str, &str), b: (&str, &str)) -> bool {
    let find = |r: &str, n: &str| -> Option<(String, (f32, f32))> {
        for f in &pcb.footprints {
            if f.reference == r {
                for p in &f.pads {
                    if p.number == n {
                        return Some((p.net.clone(), f.pad_world(p)));
                    }
                }
            }
        }
        None
    };
    let (Some((na, pa)), Some((nb, pb))) = (find(a.0, a.1), find(b.0, b.1)) else {
        return false;
    };
    if na.is_empty() || na != nb {
        return false;
    }
    // two pads of the same net are connected when they fall in the same island
    for islands in [net_islands(pcb, &na)] {
        for group in islands {
            let ma = group.iter().any(|q| dist(*q, pa) < 1e-3);
            let mb = group.iter().any(|q| dist(*q, pb) < 1e-3);
            if ma && mb {
                return true;
            }
        }
    }
    false
}

/// List of nets in board order (first pad occurrence) with their pad count.
pub fn board_nets(pcb: &Pcb) -> Vec<(String, usize)> {
    let mut names: Vec<String> = Vec::new();
    for f in &pcb.footprints {
        for p in &f.pads {
            if !p.net.is_empty() && !names.contains(&p.net) {
                names.push(p.net.clone());
            }
        }
    }
    names
        .into_iter()
        .map(|n| {
            let count = pcb
                .footprints
                .iter()
                .flat_map(|f| f.pads.iter())
                .filter(|p| p.net == n)
                .count();
            (n, count)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Pcb {
        let mut p = Pcb::new("r", 50.0, 50.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -2.0, 0.0, 1.2, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.2, 1.2, false),
            ],
        });
        p.footprints.push(Footprint {
            reference: "R2".into(),
            value: "1k".into(),
            x: 30.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -2.0, 0.0, 1.2, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.2, 1.2, false),
            ],
        });
        p
    }

    #[test]
    fn ratsnest_some_quando_a_trilha_liga_os_pads() {
        let mut p = board();
        assert_eq!(p.ratsnest().len(), 2, "A e B ainda abertos");
        p.tracks.push(Track {
            a: (8.0, 10.0),
            b: (28.0, 10.0),
            width: 0.25,
            layer: Layer::Top,
            net: "A".into(),
        });
        let air = p.ratsnest();
        assert_eq!(air.len(), 1, "{air:?}");
        assert_eq!(air[0].2, "B");
        assert!(pads_connected(&p, ("R1", "1"), ("R2", "1")));
        assert!(!pads_connected(&p, ("R1", "1"), ("R2", "2")));
        p.tracks.push(Track {
            a: (12.0, 10.0),
            b: (32.0, 10.0),
            width: 0.25,
            layer: Layer::Top,
            net: "B".into(),
        });
        assert!(p.ratsnest().is_empty(), "{:?}", p.ratsnest());
        assert_eq!(net_island_count(&p, "A"), 1);
        assert!((net_length(&p, "A") - 20.0).abs() < 1e-4);
    }

    #[test]
    fn via_em_outra_camada_conecta_a_ilha() {
        let mut p = board();
        // R1.1 (8,10) -> via (20,10) na F.Cu; via -> R2.1 (28,10) na B.Cu
        p.tracks.push(Track {
            a: (8.0, 10.0),
            b: (20.0, 10.0),
            width: 0.25,
            layer: Layer::Top,
            net: "A".into(),
        });
        p.tracks.push(Track {
            a: (20.0, 10.0),
            b: (28.0, 10.0),
            width: 0.25,
            layer: Layer::Bottom,
            net: "A".into(),
        });
        assert!(!pads_connected(&p, ("R1", "1"), ("R2", "1")));
        p.vias.push(Via {
            x: 20.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        assert!(pads_connected(&p, ("R1", "1"), ("R2", "1")));
        assert_eq!(p.ratsnest().iter().filter(|e| e.2 == "A").count(), 0);
    }

    #[test]
    fn distancia_exata_de_pad_girado() {
        let f = Footprint {
            reference: "R".into(),
            value: String::new(),
            x: 0.0,
            y: 0.0,
            rotation: 90,
            pads: vec![Pad::smd("1", "A", 4.0, 0.0, 1.0, 3.0, false)],
        };
        // pad rotated 90: centre at (0,4), world size 3 wide x 1 tall
        let b = PadBox::new(&f, &f.pads[0]);
        assert!((b.cx - 0.0).abs() < 1e-5 && (b.cy - 4.0).abs() < 1e-5);
        assert!((pad_seg_distance(&b, (10.0, 4.0), (20.0, 4.0)) - 8.5).abs() < 1e-4);
        assert!((pad_seg_distance(&b, (0.0, 6.0), (10.0, 6.0)) - 1.5).abs() < 1e-4);
    }
}
