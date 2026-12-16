//! A small KiCad-inspired EDA: schematic, netlist, footprints, PCB, DRC and
//! KiCad/Gerber export. Everything in millimetres, serde-friendly and pure
//! Rust. It is an original implementation of the same ideas, not KiCad code.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Symbol {
    #[default]
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Led,
    Source,
    Ground,
    Ic,
    Transistor,
    Pnp,
    Crystal,
    Connector,
}

impl Symbol {
    pub fn label(self) -> &'static str {
        match self {
            Symbol::Resistor => "R",
            Symbol::Capacitor => "C",
            Symbol::Inductor => "L",
            Symbol::Diode => "D",
            Symbol::Led => "LED",
            Symbol::Source => "V",
            Symbol::Ground => "GND",
            Symbol::Ic => "U",
            Symbol::Transistor => "Q",
            Symbol::Pnp => "Q",
            Symbol::Crystal => "Y",
            Symbol::Connector => "J",
        }
    }

    /// Pin local positions in mm, before the component rotation.
    pub fn pins(self) -> &'static [(u8, f32, f32)] {
        match self {
            Symbol::Resistor | Symbol::Capacitor | Symbol::Inductor | Symbol::Diode | Symbol::Led | Symbol::Crystal | Symbol::Connector => &[(1, -5.0, 0.0), (2, 5.0, 0.0)],
            Symbol::Source => &[(1, 0.0, -6.0), (2, 0.0, 6.0)],
            Symbol::Ground => &[(1, 0.0, 0.0)],
            Symbol::Ic => &[(1, -10.0, -5.0), (2, -10.0, 5.0), (3, 10.0, -5.0), (4, 10.0, 5.0)],
            Symbol::Transistor | Symbol::Pnp => &[(1, 0.0, -6.0), (2, -6.0, 0.0), (3, 0.0, 6.0)],
        }
    }

    pub fn two_pin(self) -> bool {
        matches!(self, Symbol::Resistor | Symbol::Capacitor | Symbol::Inductor | Symbol::Diode | Symbol::Led | Symbol::Source | Symbol::Crystal | Symbol::Connector)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comp {
    pub reference: String,
    pub value: String,
    pub symbol: Symbol,
    pub x: f32,
    pub y: f32,
    /// 0, 90, 180 or 270 degrees.
    #[serde(default)]
    pub rotation: i32,
}

impl Comp {
    pub fn pin_world(&self, dx: f32, dy: f32) -> (f32, f32) {
        let (dx, dy) = rotate(dx, dy, self.rotation);
        (self.x + dx, self.y + dy)
    }

    pub fn pins(&self) -> Vec<(u8, f32, f32)> {
        self.symbol.pins().iter().map(|(n, x, y)| { let (x, y) = self.pin_world(*x, *y); (*n, x, y) }).collect()
    }
}

fn rotate(x: f32, y: f32, deg: i32) -> (f32, f32) {
    match ((deg % 360) + 360) % 360 {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub a: (f32, f32),
    pub b: (f32, f32),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Label {
    pub text: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Schematic {
    pub comps: Vec<Comp>,
    pub wires: Vec<Wire>,
    pub labels: Vec<Label>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub name: String,
    /// (reference, pin)
    pub pins: Vec<(String, u8)>,
}

#[derive(Clone, Debug, Default)]
pub struct Netlist {
    pub nets: Vec<Net>,
}

impl Schematic {
    pub fn add(&mut self, symbol: Symbol, x: f32, y: f32) -> usize {
        // same prefix shares the numbering: NPN and PNP are both Q1, Q2...
        let label = symbol.label();
        let n = self.comps.iter().filter(|c| c.symbol.label() == label).count() + 1;
        let reference = format!("{label}{n}");
        self.comps.push(Comp { reference, value: default_value(symbol).into(), symbol, x, y, rotation: 0 });
        self.comps.len() - 1
    }

    pub fn add_demo() -> Schematic {
        let mut s = Schematic::default();
        let v = s.add(Symbol::Source, 30.0, 30.0);
        s.comps[v].value = "9V".into();
        s.comps[v].rotation = 90;
        let r1 = s.add(Symbol::Resistor, 55.0, 20.0);
        s.comps[r1].value = "1k".into();
        s.comps[r1].rotation = 90;
        let r2 = s.add(Symbol::Resistor, 55.0, 45.0);
        s.comps[r2].value = "2k".into();
        s.comps[r2].rotation = 90;
        let g = s.add(Symbol::Ground, 55.0, 58.0);
        let vp = s.comps[v].pins();
        let r1p = s.comps[r1].pins();
        let r2p = s.comps[r2].pins();
        let gp = s.comps[g].pins();
        s.wires.push(Wire { a: (vp[0].1, vp[0].2), b: (r1p[0].1, r1p[0].2) });
        s.wires.push(Wire { a: (r1p[1].1, r1p[1].2), b: (r2p[0].1, r2p[0].2) });
        s.wires.push(Wire { a: (vp[1].1, vp[1].2), b: (r2p[1].1, r2p[1].2) });
        s.wires.push(Wire { a: (r2p[1].1, r2p[1].2), b: (gp[0].1, gp[0].2) });
        s.labels.push(Label { text: "GND".into(), x: gp[0].1, y: gp[0].2 });
        s
    }

    /// The electrical nets: wires and pins that touch share a net.
    pub fn netlist(&self) -> Netlist {
        let mut uf = Union::default();
        let mut points: Vec<(f32, f32)> = Vec::new();
        for w in &self.wires { points.push(w.a); points.push(w.b); }
        for c in &self.comps { for (_, x, y) in c.pins() { points.push((x, y)); } }
        for l in &self.labels { points.push((l.x, l.y)); }
        for p in &points { uf.add(key(*p)); }
        for w in &self.wires {
            let a = key(w.a);
            let b = key(w.b);
            uf.union(a, b);
            // a pin or label that lands on the wire belongs to the same net
            for p in &points {
                if on_segment(*p, w.a, w.b, 0.15) {
                    uf.union(a, key(*p));
                }
            }
        }
        // labels name the net at their point
        let mut names: HashMap<Key, String> = HashMap::new();
        for l in &self.labels { names.insert(uf.find(key((l.x, l.y))), l.text.clone()); }
        let mut groups: BTreeMap<Key, Vec<(String, u8)>> = BTreeMap::new();
        for c in &self.comps {
            for (pin, x, y) in c.pins() {
                groups.entry(uf.find(key((x, y)))).or_default().push((c.reference.clone(), pin));
            }
        }
        let mut nets: Vec<Net> = Vec::new();
        let mut n = 1;
        for (root, pins) in groups {
            let name = names.get(&root).cloned().unwrap_or_else(|| {
                let this = format!("Net-{n}");
                n += 1;
                this
            });
            nets.push(Net { name, pins });
        }
        nets.sort_by(|a, b| a.name.cmp(&b.name));
        Netlist { nets }
    }

    /// A plain CSV netlist for Altium, Proteus, spreadsheets.
    pub fn to_csv(&self) -> String {
        let mut out = String::from("net,reference,pin\n");
        for net in self.netlist().nets {
            for (r, pin) in net.pins {
                let _ = writeln!(out, "{},{},{}", net.name, r, pin);
            }
        }
        out
    }

    /// A SPICE netlist for simulation in Proteus, ngspice, LTspice…
    pub fn to_spice(&self) -> String {
        let nets = self.netlist().nets;
        let pin_nets = self.pin_nets();
        let mut ids: HashMap<String, usize> = HashMap::new();
        ids.insert("GND".to_string(), 0);
        let mut n = 1;
        for net in &nets {
            if net.name != "GND" {
                ids.entry(net.name.clone()).or_insert_with(|| { let x = n; n += 1; x });
            }
        }
        let node = |c: &Comp, pin: u8| -> usize {
            pin_nets.get(&(c.reference.clone(), pin)).and_then(|name| ids.get(name)).copied().unwrap_or(0)
        };
        let mut out = String::from("* techne schematic\n");
        let mut has_npn = false;
        let mut has_pnp = false;
        for c in &self.comps {
            match c.symbol {
                Symbol::Resistor => { let _ = writeln!(out, "R{} {} {} {}", c.reference, node(c, 1), node(c, 2), c.value); }
                Symbol::Capacitor => { let _ = writeln!(out, "C{} {} {} {}", c.reference, node(c, 1), node(c, 2), c.value); }
                Symbol::Inductor => { let _ = writeln!(out, "L{} {} {} {}", c.reference, node(c, 1), node(c, 2), c.value); }
                Symbol::Diode => { let _ = writeln!(out, "D{} {} {} DMOD", c.reference, node(c, 1), node(c, 2)); }
                Symbol::Led => { let _ = writeln!(out, "D{} {} {} LED", c.reference, node(c, 1), node(c, 2)); }
                Symbol::Source => { let _ = writeln!(out, "V{} {} {} {}", c.reference, node(c, 1), node(c, 2), c.value); }
                Symbol::Transistor => {
                    has_npn = true;
                    let _ = writeln!(out, "Q{} {} {} {} QNPN", c.reference, node(c, 1), node(c, 2), node(c, 3));
                }
                Symbol::Pnp => {
                    has_pnp = true;
                    let _ = writeln!(out, "Q{} {} {} {} QPNP", c.reference, node(c, 1), node(c, 2), node(c, 3));
                }
                Symbol::Ground | Symbol::Ic => {}
                Symbol::Crystal => { let _ = writeln!(out, "* {} cristal (subcircuito xtal nao embutido)", c.reference); }
                Symbol::Connector => { let _ = writeln!(out, "* {} conector (sem modelo eletrico)", c.reference); }
            }
        }
        out.push_str(".model DMOD D\n.model LED D\n");
        if has_npn { out.push_str(".model QNPN NPN\n"); }
        if has_pnp { out.push_str(".model QPNP PNP\n"); }
        out.push_str(".end\n");
        out
    }

    /// Pin → net name.
    pub fn pin_nets(&self) -> HashMap<(String, u8), String> {
        let mut m = HashMap::new();
        for net in self.netlist().nets {
            for (r, p) in net.pins { m.insert((r, p), net.name.clone()); }
        }
        m
    }
}

fn default_value(s: Symbol) -> &'static str {
    match s {
        Symbol::Resistor => "10k",
        Symbol::Capacitor => "100n",
        Symbol::Inductor => "10u",
        Symbol::Diode => "1N4148",
        Symbol::Led => "LED",
        Symbol::Source => "5V",
        Symbol::Ground => "GND",
        Symbol::Ic => "IC",
        Symbol::Transistor => "BC547",
        Symbol::Pnp => "BC557",
        Symbol::Crystal => "16MHz",
        Symbol::Connector => "2P",
    }
}

type Key = (i64, i64);
fn key(p: (f32, f32)) -> Key {
    ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64)
}

fn on_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let len2 = ab.0 * ab.0 + ab.1 * ab.1;
    if len2 < 1e-9 { return dist(p, a) <= tol; }
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + ab.0 * t, a.1 + ab.1 * t)) <= tol
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[derive(Default)]
struct Union {
    parent: HashMap<Key, Key>,
}
impl Union {
    fn add(&mut self, k: Key) { self.parent.entry(k).or_insert(k); }
    fn find(&mut self, k: Key) -> Key {
        let p = *self.parent.get(&k).unwrap_or(&k);
        if p == k { k } else { let r = self.find(p); self.parent.insert(k, r); r }
    }
    fn union(&mut self, a: Key, b: Key) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb { self.parent.insert(rb, ra); }
    }
}

// ── PCB ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    #[default]
    Top,
    Bottom,
}

impl Layer {
    pub fn kicad(self) -> &'static str {
        match self { Layer::Top => "F.Cu", Layer::Bottom => "B.Cu" }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub number: String,
    pub net: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "pad_size")]
    pub w: f32,
    #[serde(default = "pad_size")]
    pub h: f32,
    #[serde(default)]
    pub round: bool,
}

fn pad_size() -> f32 {
    1.8
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Footprint {
    pub reference: String,
    #[serde(default)]
    pub value: String,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub rotation: i32,
    #[serde(default)]
    pub pads: Vec<Pad>,
}

impl Footprint {
    pub fn pad_world(&self, p: &Pad) -> (f32, f32) {
        let (dx, dy) = rotate(p.x, p.y, self.rotation);
        (self.x + dx, self.y + dy)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub a: (f32, f32),
    pub b: (f32, f32),
    #[serde(default = "track_width")]
    pub width: f32,
    #[serde(default)]
    pub layer: Layer,
    #[serde(default)]
    pub net: String,
}

fn track_width() -> f32 {
    0.25
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Via {
    pub x: f32,
    pub y: f32,
    #[serde(default = "via_size")]
    pub size: f32,
    #[serde(default = "via_drill")]
    pub drill: f32,
    #[serde(default)]
    pub net: String,
}
fn via_size() -> f32 { 0.8 }
fn via_drill() -> f32 { 0.4 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pcb {
    pub name: String,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub footprints: Vec<Footprint>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub vias: Vec<Via>,
}

impl Default for Pcb {
    fn default() -> Self {
        Pcb { name: "placa".into(), width: 100.0, height: 80.0, footprints: Vec::new(), tracks: Vec::new(), vias: Vec::new() }
    }
}

impl Pcb {
    pub fn new(name: &str, w: f32, h: f32) -> Pcb {
        Pcb { name: name.into(), width: w.max(10.0), height: h.max(10.0), footprints: Vec::new(), tracks: Vec::new(), vias: Vec::new() }
    }

    /// Creates/updates footprints from the schematic, preserving positions.
    pub fn update_from_schematic(&mut self, s: &Schematic) {
        let nets = s.pin_nets();
        let mut keep: HashSet<String> = HashSet::new();
        for c in &s.comps {
            keep.insert(c.reference.clone());
            let existing = self.footprints.iter().position(|f| f.reference == c.reference);
            let pos = existing.map(|i| (self.footprints[i].x, self.footprints[i].y)).unwrap_or((c.x, c.y));
            let mut pads = Vec::new();
            for (pin, _, _) in c.symbol.pins() {
                let net = nets.get(&(c.reference.clone(), *pin)).cloned().unwrap_or_default();
                let (x, y) = if c.symbol.two_pin() {
                    if *pin == 1 { (-3.75, 0.0) } else { (3.75, 0.0) }
                } else if c.symbol == Symbol::Ground {
                    (0.0, 0.0)
                } else {
                    let (_, px, py) = c.symbol.pins().iter().find(|(n, _, _)| n == pin).copied().unwrap_or((0, 0.0, 0.0));
                    (px, py)
                };
                pads.push(Pad { number: pin.to_string(), net, x, y, w: if c.symbol == Symbol::Ground { 2.4 } else { 1.8 }, h: if c.symbol == Symbol::Ground { 2.4 } else { 1.8 }, round: c.symbol == Symbol::Ground });
            }
            let fp = Footprint { reference: c.reference.clone(), value: c.value.clone(), x: pos.0, y: pos.1, rotation: c.rotation, pads };
            if let Some(i) = existing { self.footprints[i] = fp; } else { self.footprints.push(fp); }
        }
        self.footprints.retain(|f| keep.contains(&f.reference));
    }

    pub fn pad_worlds(&self) -> Vec<(f32, f32, &Pad, &Footprint)> {
        let mut out = Vec::new();
        for f in &self.footprints { for p in &f.pads { let (x, y) = f.pad_world(p); out.push((x, y, p, f)); } }
        out
    }

    /// Airwires for each net with more than one pad.
    pub fn ratsnest(&self) -> Vec<((f32, f32), (f32, f32), String)> {
        let pads = self.pad_worlds();
        let mut by_net: HashMap<String, Vec<(f32, f32)>> = HashMap::new();
        for (x, y, p, _) in &pads { if !p.net.is_empty() { by_net.entry(p.net.clone()).or_default().push((*x, *y)); } }
        let mut out = Vec::new();
        for (net, mut pts) in by_net {
            if pts.len() < 2 { continue; }
            // a small Prim tree, enough to show what still needs a track
            let mut used = vec![pts.remove(0)];
            while !pts.is_empty() {
                let mut best = (0usize, 0usize, f32::MAX);
                for (ui, u) in used.iter().enumerate() {
                    for (pi, p) in pts.iter().enumerate() {
                        let d = dist(*u, *p);
                        if d < best.2 { best = (ui, pi, d); }
                    }
                }
                if best.1 < pts.len() {
                    out.push((used[best.0], pts[best.1], net.clone()));
                    used.push(pts.remove(best.1));
                }
            }
        }
        out
    }

    /// Runs the DRC with the default rules (clearance 0.2 mm etc.).
    pub fn drc(&self) -> Vec<DrcError> {
        self.drc_with(&DrcRules::default())
    }

    /// Runs the DRC with the given rules.
    pub fn drc_with(&self, rules: &DrcRules) -> Vec<DrcError> {
        self.drc_report(rules).violations
    }

    /// Runs the DRC and groups the violations by rule id.
    pub fn drc_report(&self, rules: &DrcRules) -> DrcReport {
        let mut e = Vec::new();
        let pads = self.pad_worlds();
        let clearance = rules.clearance.max(0.0);
        let edge = rules.edge_clearance.max(0.0);
        let push = |e: &mut Vec<DrcError>, rule: &'static str, error: bool, text: String| {
            e.push(DrcError { error, text, rule });
        };
        for (x, y, p, f) in &pads {
            if *x < 0.0 || *y < 0.0 || *x > self.width || *y > self.height {
                push(&mut e, "fora_da_placa", true, format!("{}: pad {} fora da placa", f.reference, p.number));
            }
            let (hw, hh) = pad_half_extents(p, f.rotation);
            if p.w.min(p.h) < rules.min_pad_size {
                push(&mut e, "pad_tamanho", true, format!("{}: pad {} menor que o mínimo ({:.2} mm < {:.2} mm)", f.reference, p.number, p.w.min(p.h), rules.min_pad_size));
            }
            if edge > 0.0 && *x >= 0.0 && *y >= 0.0 && *x <= self.width && *y <= self.height {
                let d = (x - hw).min(self.width - (x + hw)).min(y - hh).min(self.height - (y + hh));
                if d < edge {
                    push(&mut e, "borda", true, format!("{}: pad {} a {:.2} mm da borda (mínimo {:.2} mm)", f.reference, p.number, d.max(0.0), edge));
                }
            }
        }
        // pad-pad clearance between pads of different nets
        for i in 0..pads.len() {
            for j in i + 1..pads.len() {
                let (xa, ya, pa, fa) = &pads[i];
                let (xb, yb, pb, fb) = &pads[j];
                if !pa.net.is_empty() && pa.net == pb.net {
                    continue;
                }
                if pa.net.is_empty() && pb.net.is_empty() {
                    continue;
                }
                let (hwa, hha) = pad_half_extents(pa, fa.rotation);
                let (hwb, hhb) = pad_half_extents(pb, fb.rotation);
                let dx = ((xa - xb).abs() - (hwa + hwb)).max(0.0);
                let dy = ((ya - yb).abs() - (hha + hhb)).max(0.0);
                let d = (dx * dx + dy * dy).sqrt();
                if d < clearance {
                    push(&mut e, "clearance_pad_pad", true, format!("pads {} de {} e {} de {} perto demais ({d:.2} mm)", pa.number, fa.reference, pb.number, fb.reference));
                }
            }
        }
        for (i, a) in self.tracks.iter().enumerate() {
            if a.width < rules.min_track_width {
                push(&mut e, "largura_trilha", true, format!("trilha {} mais estreita que o mínimo ({:.2} mm < {:.2} mm)", i + 1, a.width, rules.min_track_width));
            }
            for (j, b) in self.tracks.iter().enumerate().skip(i + 1) {
                if a.layer != b.layer || (!a.net.is_empty() && a.net == b.net) {
                    continue;
                }
                let d = seg_seg(a.a, a.b, b.a, b.b);
                if d < (a.width + b.width) / 2.0 + clearance {
                    push(&mut e, "clearance_trilha_trilha", true, format!("trilhas {} e {} perto demais ({d:.2} mm)", i + 1, j + 1));
                }
            }
            for (x, y, p, f) in &pads {
                if !a.net.is_empty() && a.net == p.net {
                    continue;
                }
                let d = seg_point(a.a, a.b, (*x, *y));
                let r = a.width / 2.0 + p.w.max(p.h) / 2.0 + clearance;
                if d < r {
                    push(&mut e, "clearance_trilha_pad", true, format!("trilha {} perto do pad {} de {} ({d:.2} mm)", i + 1, p.number, f.reference));
                }
            }
            if a.a.0 < 0.0 || a.a.1 < 0.0 || a.b.0 < 0.0 || a.b.1 < 0.0 || a.a.0 > self.width || a.a.1 > self.height || a.b.0 > self.width || a.b.1 > self.height {
                push(&mut e, "fora_da_placa", true, format!("trilha {} fora da placa", i + 1));
            } else if edge > 0.0 {
                let d = a.a.0.min(a.a.1).min(a.b.0).min(a.b.1)
                    .min(self.width - a.a.0).min(self.width - a.b.0)
                    .min(self.height - a.a.1).min(self.height - a.b.1)
                    - a.width / 2.0;
                if d < edge {
                    push(&mut e, "borda", true, format!("trilha {} a {:.2} mm da borda (mínimo {:.2} mm)", i + 1, d.max(0.0), edge));
                }
            }
        }
        for (i, v) in self.vias.iter().enumerate() {
            if v.x < 0.0 || v.y < 0.0 || v.x > self.width || v.y > self.height {
                push(&mut e, "fora_da_placa", true, format!("via {} fora da placa", i + 1));
            }
            if v.size < rules.min_via_size {
                push(&mut e, "via_tamanho", true, format!("via {} menor que o mínimo ({:.2} mm < {:.2} mm)", i + 1, v.size, rules.min_via_size));
            }
            if v.drill < rules.min_via_drill {
                push(&mut e, "via_furo", true, format!("via {} com furo menor que o mínimo ({:.2} mm < {:.2} mm)", i + 1, v.drill, rules.min_via_drill));
            }
            let ring = (v.size - v.drill) / 2.0;
            if ring < rules.min_annular_ring || v.drill >= v.size {
                push(&mut e, "via_anel", true, format!("via {} com anel insuficiente ({:.2} mm < {:.2} mm)", i + 1, ring.max(0.0), rules.min_annular_ring));
            }
            if edge > 0.0 && v.x >= 0.0 && v.y >= 0.0 && v.x <= self.width && v.y <= self.height {
                let d = (v.x - v.size / 2.0).min(self.width - v.x - v.size / 2.0)
                    .min(v.y - v.size / 2.0).min(self.height - v.y - v.size / 2.0);
                if d < edge {
                    push(&mut e, "borda", true, format!("via {} a {:.2} mm da borda (mínimo {:.2} mm)", i + 1, d.max(0.0), edge));
                }
            }
        }
        let air = self.ratsnest();
        if !air.is_empty() {
            push(&mut e, "ratsnest", false, format!("{} conexões ainda sem trilha (ratsnest)", air.len()));
        }
        DrcReport::from_violations(e)
    }

    pub fn rel(name: &str) -> String {
        format!("Dev/placas/{}.pcb.json", crate::techne::slug(name))
    }

    pub fn load(root: &std::path::Path, rel: &str) -> Result<Pcb, String> {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))
    }

    pub fn save(&self, root: &std::path::Path, rel: &str) -> Result<(), String> {
        let p = root.join(rel);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // tempfile + rename in the same folder: a save that dies halfway
        // leaves the old board intact (bug b6).
        crate::vault::write_atomic(&p, &text).map_err(|e| e.to_string())
    }

    /// A KiCad 8-compatible board: footprints, pads, segments, vias and the
    /// Edge.Cuts rectangle. KiCad can open it and finish the manufacturing.
    pub fn to_kicad_pcb(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "(kicad_pcb (version 20240108) (generator techne) (generator_version \"8.0\")");
        let _ = writeln!(s, "  (general (thickness 1.6)) (paper \"A4\")");
        let _ = writeln!(s, "  (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (36 \"B.Mask\" user) (37 \"F.Mask\" user) (38 \"B.SilkS\" user) (39 \"F.SilkS\" user) (44 \"Edge.Cuts\" user))");
        let _ = writeln!(s, "  (setup (pad_to_mask_clearance 0))");
        let mut nets: Vec<String> = Vec::new();
        for f in &self.footprints { for p in &f.pads { if !p.net.is_empty() && !nets.contains(&p.net) { nets.push(p.net.clone()); } } }
        for t in &self.tracks { if !t.net.is_empty() && !nets.contains(&t.net) { nets.push(t.net.clone()); } }
        nets.sort();
        let _ = writeln!(s, "  (net 0 \"\")");
        for (i, n) in nets.iter().enumerate() { let _ = writeln!(s, "  (net {} \"{}\")", i + 1, n); }
        let net_id = |n: &str| nets.iter().position(|x| x == n).map(|i| i + 1).unwrap_or(0);
        let mut uid = 1u64;
        for f in &self.footprints {
            let _ = writeln!(s, "  (footprint \"techne:{}\" (layer \"F.Cu\") (at {} {} {}) (uuid \"techne-fp-{}\" )", f.reference, f.x, f.y, f.rotation, uid);
            let _ = writeln!(s, "    (fp_text reference \"{}\" (at 0 -3) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.15))))", f.reference);
            let _ = writeln!(s, "    (fp_text value \"{}\" (at 0 3) (layer \"F.Fab\") hide (effects (font (size 1 1) (thickness 0.15))))", f.value);
            for p in &f.pads {
                let shape = if p.round { "circle" } else { "roundrect" };
                let _ = writeln!(s, "    (pad \"{}\" smd {} (at {} {} 0) (size {} {}) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\") (net {} \"{}\") (uuid \"techne-pad-{}\"))", p.number, shape, p.x, p.y, p.w, p.h, net_id(&p.net), p.net, uid);
                uid += 1;
            }
            let _ = writeln!(s, "  )");
        }
        for t in &self.tracks {
            let _ = writeln!(s, "  (segment (start {} {}) (end {} {}) (width {}) (layer \"{}\") (net {}))", t.a.0, t.a.1, t.b.0, t.b.1, t.width, t.layer.kicad(), net_id(&t.net));
        }
        for v in &self.vias {
            let _ = writeln!(s, "  (via (at {} {}) (size {}) (drill {}) (layers \"F.Cu\" \"B.Cu\") (net {}))", v.x, v.y, v.size, v.drill, net_id(&v.net));
        }
        let _ = writeln!(s, "  (gr_rect (start 0 0) (end {} {}) (stroke (width 0.1) (type solid)) (fill none) (layer \"Edge.Cuts\") (uuid \"techne-edge\"))", self.width, self.height);
        let _ = writeln!(s, ")");
        s
    }

    /// A two-layer Gerber pair: (top, bottom).
    pub fn to_gerber(&self, layer: Layer) -> String {
        #[derive(Clone, PartialEq)]
        enum Ap { Circle(f32), Rect(f32, f32) }
        let mut aps: Vec<Ap> = Vec::new();
        let mut pads: Vec<(f32, f32, Ap)> = Vec::new();
        for f in &self.footprints {
            for p in &f.pads {
                let (x, y) = f.pad_world(p);
                let ap = if p.round || (p.w - p.h).abs() < 1e-6 { Ap::Circle(p.w) } else { Ap::Rect(p.w, p.h) };
                pads.push((x, y, ap));
            }
        }
        let mut tracks: Vec<(f32, f32, f32, f32, f32)> = Vec::new();
        for t in &self.tracks {
            if t.layer == layer { tracks.push((t.a.0, t.a.1, t.b.0, t.b.1, t.width)); }
        }
        for (_, _, ap) in &pads { if !aps.contains(ap) { aps.push(ap.clone()); } }
        for (_, _, _, _, w) in &tracks { let ap = Ap::Circle(*w); if !aps.contains(&ap) { aps.push(ap); } }
        for v in &self.vias { let ap = Ap::Circle(v.size); if !aps.contains(&ap) { aps.push(ap); } }
        let mut s = String::new();
        s.push_str("G04 techne PCB*\n%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n");
        for (i, ap) in aps.iter().enumerate() {
            let code = 10 + i;
            match ap {
                Ap::Circle(d) => { let _ = writeln!(s, "%ADD{code}C,{d:.4}*%"); }
                Ap::Rect(w, h) => { let _ = writeln!(s, "%ADD{code}R,{w:.4}X{h:.4}*%"); }
            }
        }
        s.push_str("G01*\n");
        let gx = |v: f32| (v * 1_000_000.0).round() as i64;
        for (x, y, ap) in &pads {
            let Some(i) = aps.iter().position(|a| a == ap) else { continue };
            let _ = writeln!(s, "D{:02}*\nX{}Y{}D03*", 10 + i, gx(*x), gx(*y));
        }
        for (x1, y1, x2, y2, w) in &tracks {
            let ap = Ap::Circle(*w);
            let Some(i) = aps.iter().position(|a| a == &ap) else { continue };
            let _ = writeln!(s, "D{:02}*\nX{}Y{}D02*\nX{}Y{}D01*", 10 + i, gx(*x1), gx(*y1), gx(*x2), gx(*y2));
        }
        for v in &self.vias {
            let ap = Ap::Circle(v.size);
            if let Some(i) = aps.iter().position(|a| a == &ap) {
                let _ = writeln!(s, "D{:02}*\nX{}Y{}D03*", 10 + i, gx(v.x), gx(v.y));
            }
        }
        s.push_str("M02*\n");
        s
    }

    pub fn to_svg(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">", self.width, self.height, self.width, self.height);
        let _ = writeln!(s, "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#0f3d2e\" stroke=\"#9BD3EA\" stroke-width=\"0.2\"/>", self.width, self.height);
        for f in &self.footprints { for p in &f.pads { let (x, y) = f.pad_world(p); let _ = writeln!(s, "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"#d9d4c5\" stroke=\"#18181C\" stroke-width=\"0.1\"/>", x - p.w / 2.0, y - p.h / 2.0, p.w, p.h, p.w.min(p.h) * 0.25); } }
        for t in &self.tracks { let _ = writeln!(s, "<line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" stroke=\"#c9a227\" stroke-width=\"{:.3}\" stroke-linecap=\"round\"/>", t.a.0, t.a.1, t.b.0, t.b.1, t.width); }
        for f in &self.footprints { let _ = writeln!(s, "<text x=\"{:.3}\" y=\"{:.3}\" font-size=\"2\" fill=\"#F4F2EC\" font-family=\"monospace\">{}</text>", f.x, f.y, f.reference); }
        s.push_str("</svg>\n");
        s
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrcError {
    pub error: bool,
    pub text: String,
    /// Machine-readable rule id (e.g. "clearance_trilha_trilha", "borda").
    pub rule: &'static str,
}

/// Configurable DRC rules, persisted as JSON in the project
/// (`Dev/drc-regras.json`). All distances are millimetres.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DrcRules {
    /// Minimum copper clearance between tracks, pad-to-pad and track-to-pad.
    pub clearance: f32,
    /// Minimum track width.
    pub min_track_width: f32,
    /// Minimum via outer diameter.
    pub min_via_size: f32,
    /// Minimum via drill diameter.
    pub min_via_drill: f32,
    /// Minimum annular ring ((size - drill) / 2).
    pub min_annular_ring: f32,
    /// Minimum pad side (the smaller of width and height).
    pub min_pad_size: f32,
    /// Minimum distance from copper to the board edge (0 disables the rule).
    pub edge_clearance: f32,
}

impl Default for DrcRules {
    fn default() -> Self {
        DrcRules {
            clearance: 0.2,
            min_track_width: 0.1,
            min_via_size: 0.6,
            min_via_drill: 0.3,
            min_annular_ring: 0.15,
            min_pad_size: 0.5,
            edge_clearance: 0.0,
        }
    }
}

impl DrcRules {
    pub fn rel() -> &'static str {
        "Dev/drc-regras.json"
    }

    pub fn load(root: &std::path::Path, rel: &str) -> Result<DrcRules, String> {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))
    }

    /// Loads the project rules; a missing or broken file falls back to defaults.
    pub fn load_or_default(root: &std::path::Path) -> DrcRules {
        Self::load(root, Self::rel()).unwrap_or_default()
    }

    pub fn save(&self, root: &std::path::Path, rel: &str) -> Result<(), String> {
        let path = root.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::vault::write_atomic(&path, &text).map_err(|e| e.to_string())
    }
}

/// DRC result grouped by rule id for the report panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrcReport {
    pub violations: Vec<DrcError>,
    pub by_rule: BTreeMap<String, usize>,
}

impl DrcReport {
    pub fn from_violations(violations: Vec<DrcError>) -> DrcReport {
        let mut by_rule: BTreeMap<String, usize> = BTreeMap::new();
        for v in &violations {
            *by_rule.entry(v.rule.to_string()).or_insert(0) += 1;
        }
        DrcReport { violations, by_rule }
    }

    pub fn errors(&self) -> usize {
        self.violations.iter().filter(|v| v.error).count()
    }

    pub fn warnings(&self) -> usize {
        self.violations.len() - self.errors()
    }

    pub fn count(&self, rule: &str) -> usize {
        self.by_rule.get(rule).copied().unwrap_or(0)
    }
}

fn pad_half_extents(p: &Pad, rotation: i32) -> (f32, f32) {
    match ((rotation % 360) + 360) % 360 {
        90 | 270 => (p.h / 2.0, p.w / 2.0),
        _ => (p.w / 2.0, p.h / 2.0),
    }
}

fn seg_point(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let l = ab.0 * ab.0 + ab.1 * ab.1;
    if l < 1e-9 { return dist(p, a); }
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / l).clamp(0.0, 1.0);
    dist(p, (a.0 + ab.0 * t, a.1 + ab.1 * t))
}

fn seg_seg(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> f32 {
    let mut m = seg_point(a, b, c).min(seg_point(a, b, d)).min(seg_point(c, d, a)).min(seg_point(c, d, b));
    if intersect(a, b, c, d) { m = 0.0; }
    m
}

fn intersect(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    let d1 = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let d2 = (b.0 - a.0) * (d.1 - a.1) - (b.1 - a.1) * (d.0 - a.0);
    let d3 = (d.0 - c.0) * (a.1 - c.1) - (d.1 - c.1) * (a.0 - c.0);
    let d4 = (d.0 - c.0) * (b.1 - c.1) - (d.1 - c.1) * (b.0 - c.0);
    ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_esquema_de_demo_tem_uma_malha_e_tres_nos() {
        let s = Schematic::add_demo();
        let n = s.netlist();
        assert!(n.nets.len() >= 2, "{:?}", n.nets);
        assert!(n.nets.iter().any(|n| n.name == "GND"));
        assert!(n.nets.iter().any(|n| n.pins.len() >= 2));
    }

    #[test]
    fn a_placa_recebe_pegadas_e_rede() {
        let s = Schematic::add_demo();
        let mut p = Pcb::new("demo", 100.0, 80.0);
        p.update_from_schematic(&s);
        let pad = p.pad_worlds().iter().find(|(_, _, p, _)| !p.net.is_empty()).map(|(x, y, _, _)| (*x, *y)).unwrap();
        p.tracks.push(Track { a: pad, b: (pad.0 + 5.0, pad.1), width: 0.25, layer: Layer::Top, net: "GND".into() });
        assert_eq!(p.footprints.len(), s.comps.len());
        assert!(p.pad_worlds().iter().any(|(_, _, pad, _)| pad.net == "GND"));
        let k = p.to_kicad_pcb();
        assert!(k.contains("(kicad_pcb"), "{k}");
        assert!(k.contains("(footprint"), "{k}");
        assert!(k.contains("Edge.Cuts"), "{k}");
        assert!(k.contains("(segment"), "{}", k);
        assert!(k.contains("(net 1"), "{k}");
        let g = p.to_gerber(Layer::Top);
        assert!(g.contains("%ADD"), "{g}");
        assert!(g.contains("D03*"), "{g}");
        assert!(g.contains("D01*"), "{g}");
        assert!(g.contains("M02*"), "{g}");
    }

    #[test]
    fn o_spice_sai_com_os_componentes() {
        let s = Schematic::add_demo();
        let spice = s.to_spice();
        assert!(spice.contains("R1"), "{spice}");
        assert!(spice.contains("V1"), "{spice}");
        assert!(spice.contains(".end"), "{spice}");
    }

    #[test]
    fn o_drc_acha_uma_trilha_fora_da_placa() {
        let mut p = Pcb::new("d", 50.0, 50.0);
        p.tracks.push(Track { a: (10.0, 10.0), b: (10.0, 70.0), width: 0.25, layer: Layer::Top, net: "X".into() });
        let e = p.drc();
        assert!(e.iter().any(|x| x.text.contains("fora da placa")), "{e:?}");
    }

    fn pad_board() -> Pcb {
        let mut p = Pcb::new("regras", 60.0, 60.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 20.0,
            y: 20.0,
            rotation: 0,
            pads: vec![
                Pad { number: "1".into(), net: "A".into(), x: -2.0, y: 0.0, w: 1.2, h: 1.2, round: false },
                Pad { number: "2".into(), net: "B".into(), x: 2.0, y: 0.0, w: 1.2, h: 1.2, round: false },
            ],
        });
        p
    }

    #[test]
    fn a_placa_limpa_passa_em_todas_as_regras() {
        let p = pad_board();
        let report = p.drc_report(&DrcRules::default());
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.errors(), 0);
        assert_eq!(report.warnings(), 0);
        assert_eq!(report.count("walrus"), 0);
    }

    #[test]
    fn a_regra_de_clearance_entre_trilhas_aceita_e_reprova() {
        let mut p = pad_board();
        p.tracks.push(Track { a: (5.0, 40.0), b: (40.0, 40.0), width: 0.3, layer: Layer::Top, net: "A".into() });
        p.tracks.push(Track { a: (5.0, 40.5), b: (40.0, 40.5), width: 0.3, layer: Layer::Top, net: "B".into() });
        let mut rules = DrcRules::default();
        rules.clearance = 0.1;
        assert_eq!(p.drc_report(&rules).count("clearance_trilha_trilha"), 0);
        rules.clearance = 0.3;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("clearance_trilha_trilha"), 1);
        assert!(report.violations.iter().any(|v| v.text.contains("perto demais")));
        // same net is not a violation even when touching
        p.tracks[1].net = "A".into();
        assert_eq!(p.drc_report(&rules).count("clearance_trilha_trilha"), 0);
    }

    #[test]
    fn a_regra_de_clearance_trilha_pad_aceita_e_reprova() {
        let mut p = pad_board();
        p.tracks.push(Track { a: (18.0, 22.0), b: (19.5, 22.0), width: 0.3, layer: Layer::Top, net: "C".into() });
        assert_eq!(p.drc_report(&DrcRules::default()).count("clearance_trilha_pad"), 0);
        p.tracks[0].a = (18.0, 20.9);
        p.tracks[0].b = (19.5, 20.9);
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(report.count("clearance_trilha_pad"), 1, "{:?}", report.violations);
        // same net is skipped
        p.tracks[0].net = "A".into();
        assert_eq!(p.drc_report(&DrcRules::default()).count("clearance_trilha_pad"), 0);
    }

    #[test]
    fn a_regra_de_clearance_pad_pad_aceita_e_reprova() {
        let mut p = Pcb::new("pads", 60.0, 60.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 20.0,
            y: 20.0,
            rotation: 0,
            pads: vec![
                Pad { number: "1".into(), net: "A".into(), x: -0.45, y: 0.0, w: 0.6, h: 0.6, round: false },
                Pad { number: "2".into(), net: "B".into(), x: 0.45, y: 0.0, w: 0.6, h: 0.6, round: false },
            ],
        });
        let mut rules = DrcRules::default();
        rules.clearance = 0.1;
        assert_eq!(p.drc_report(&rules).count("clearance_pad_pad"), 0);
        rules.clearance = 0.5;
        assert_eq!(p.drc_report(&rules).count("clearance_pad_pad"), 1);
        // pads without net (a fresh library footprint) do not trigger it
        p.footprints[0].pads[0].net.clear();
        p.footprints[0].pads[1].net.clear();
        assert_eq!(p.drc_report(&rules).count("clearance_pad_pad"), 0);
    }

    #[test]
    fn a_regra_de_largura_minima_de_trilha_aceita_e_reprova() {
        let mut p = pad_board();
        p.tracks.push(Track { a: (5.0, 40.0), b: (40.0, 40.0), width: 0.15, layer: Layer::Top, net: "A".into() });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.1;
        assert_eq!(p.drc_report(&rules).count("largura_trilha"), 0);
        rules.min_track_width = 0.2;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("largura_trilha"), 1);
        assert!(report.violations[0].text.contains("mais estreita"));
    }

    #[test]
    fn as_regras_de_via_reprovam_tamanho_furo_e_anel() {
        let mut p = pad_board();
        p.vias.push(Via { x: 30.0, y: 30.0, size: 0.6, drill: 0.4, net: "A".into() });
        let mut rules = DrcRules::default();
        rules.min_via_size = 0.5;
        rules.min_via_drill = 0.2;
        rules.min_annular_ring = 0.04;
        assert!(p.drc_report(&rules).violations.is_empty(), "{:?}", p.drc_report(&rules).violations);
        // too small outer diameter
        p.vias[0].size = 0.45;
        p.vias[0].drill = 0.35;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("via_tamanho"), 1);
        assert_eq!(report.count("via_furo"), 0);
        assert_eq!(report.count("via_anel"), 0);
        // drill too small
        p.vias[0].size = 0.8;
        p.vias[0].drill = 0.1;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("via_furo"), 1);
        assert_eq!(report.count("via_tamanho"), 0);
        // annular ring too thin
        rules.min_annular_ring = 0.2;
        p.vias[0].size = 0.8;
        p.vias[0].drill = 0.5;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("via_anel"), 1, "{:?}", report.violations);
        assert_eq!(report.count("via_tamanho"), 0);
        assert_eq!(report.count("via_furo"), 0);
    }

    #[test]
    fn a_regra_de_pad_minimo_aceita_e_reprova() {
        let mut p = pad_board();
        p.footprints[0].pads[0].w = 0.4;
        let mut rules = DrcRules::default();
        rules.min_pad_size = 0.3;
        assert_eq!(p.drc_report(&rules).count("pad_tamanho"), 0);
        rules.min_pad_size = 0.5;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("pad_tamanho"), 1);
        assert!(report.violations[0].text.contains("R1"));
    }

    #[test]
    fn a_regra_de_borda_aceita_e_reprova_pad_trilha_e_via() {
        let mut p = pad_board();
        let mut rules = DrcRules::default();
        rules.edge_clearance = 0.5;
        assert!(p.drc_report(&rules).violations.is_empty());
        // footprint at x=2.7 puts the left pad centre at 0.7 (edge at 0.1 < 0.5)
        p.footprints[0].x = 2.7;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("borda"), 1, "{:?}", report.violations);
        p.footprints[0].x = 20.0;
        // track close to the bottom edge
        p.tracks.push(Track { a: (20.0, 0.5), b: (40.0, 0.5), width: 0.3, layer: Layer::Top, net: "A".into() });
        assert_eq!(p.drc_report(&rules).count("borda"), 1);
        p.tracks[0].a.1 = 5.0;
        p.tracks[0].b.1 = 5.0;
        assert_eq!(p.drc_report(&rules).count("borda"), 0);
        // via near the right edge
        p.vias.push(Via { x: 59.6, y: 30.0, size: 0.8, drill: 0.4, net: "A".into() });
        let report = p.drc_report(&rules);
        assert_eq!(report.count("borda"), 1, "{:?}", report.violations);
        // edge rule disabled by default (0)
        assert_eq!(p.drc_report(&DrcRules::default()).count("borda"), 0);
    }

    #[test]
    fn o_drc_agrupa_por_regra_e_as_regras_persistem_em_json() {
        let mut p = pad_board();
        p.tracks.push(Track { a: (5.0, 40.0), b: (40.0, 40.0), width: 0.05, layer: Layer::Top, net: "A".into() });
        p.tracks.push(Track { a: (5.0, 40.3), b: (40.0, 40.3), width: 0.05, layer: Layer::Top, net: "B".into() });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.1;
        rules.clearance = 0.5;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("largura_trilha"), 2);
        assert_eq!(report.count("clearance_trilha_trilha"), 1);
        assert_eq!(report.errors(), 3);
        assert_eq!(report.warnings(), 0);
        assert_eq!(p.drc_with(&rules), report.violations);
        assert_eq!(p.drc(), p.drc_with(&DrcRules::default()));

        let d = tempfile::tempdir().unwrap();
        let mut custom = DrcRules::default();
        custom.clearance = 0.33;
        custom.edge_clearance = 0.75;
        custom.min_pad_size = 0.4;
        custom.save(d.path(), DrcRules::rel()).unwrap();
        assert!(d.path().join("Dev/drc-regras.json").is_file());
        assert_eq!(DrcRules::load(d.path(), DrcRules::rel()).unwrap(), custom);
        let text = std::fs::read_to_string(d.path().join("Dev/drc-regras.json")).unwrap();
        assert!(text.contains("\"clearance\": 0.33"), "{text}");
        // partial JSON keeps defaults for missing fields
        std::fs::write(d.path().join(DrcRules::rel()), r#"{"min_via_size": 0.7}"#).unwrap();
        let partial = DrcRules::load(d.path(), DrcRules::rel()).unwrap();
        assert_eq!(partial.min_via_size, 0.7);
        assert_eq!(partial.clearance, DrcRules::default().clearance);
        assert_eq!(DrcRules::load_or_default(d.path()), partial);
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(DrcRules::load_or_default(empty.path()), DrcRules::default());
    }

    #[test]
    fn os_simbolos_novos_numeram_e_saem_no_spice() {
        let mut s = Schematic::default();
        let n = s.add(Symbol::Transistor, 10.0, 10.0);
        let p = s.add(Symbol::Pnp, 30.0, 10.0);
        let y = s.add(Symbol::Crystal, 50.0, 10.0);
        let j = s.add(Symbol::Connector, 70.0, 10.0);
        assert_eq!(s.comps[n].reference, "Q1");
        assert_eq!(s.comps[p].reference, "Q2");
        assert_eq!(s.comps[y].reference, "Y1");
        assert_eq!(s.comps[j].reference, "J1");
        assert_eq!(s.comps[p].value, "BC557");
        assert_eq!(s.comps[y].value, "16MHz");
        assert_eq!(s.comps[j].value, "2P");
        assert_eq!(s.comps[y].symbol.pins().len(), 2);
        assert_eq!(s.comps[j].symbol.pins().len(), 2);
        assert_eq!(s.comps[p].symbol.pins().len(), 3);
        assert!(s.comps[y].symbol.two_pin());
        assert!(s.comps[j].symbol.two_pin());
        assert!(!s.comps[p].symbol.two_pin());
        let spice = s.to_spice();
        assert!(spice.contains("QNPN"), "{spice}");
        assert!(spice.contains("QPNP"), "{spice}");
        assert!(spice.contains(".model QNPN NPN"), "{spice}");
        assert!(spice.contains(".model QPNP PNP"), "{spice}");
        assert!(spice.contains("cristal"), "{spice}");
        assert!(spice.contains("conector"), "{spice}");
        let json = serde_json::to_string(&s).unwrap();
        let back: Schematic = serde_json::from_str(&json).unwrap();
        assert_eq!(back.comps.len(), 4);
        assert_eq!(back.comps[p].symbol, Symbol::Pnp);
    }

    #[test]
    fn o_ratsnest_liga_dois_pads_do_mesmo_no() {
        let mut p = Pcb::new("r", 50.0, 50.0);
        p.footprints.push(Footprint { reference: "R1".into(), value: "1k".into(), x: 10.0, y: 10.0, rotation: 0, pads: vec![Pad { number: "1".into(), net: "A".into(), x: -3.0, y: 0.0, w: 1.8, h: 1.8, round: false }, Pad { number: "2".into(), net: "B".into(), x: 3.0, y: 0.0, w: 1.8, h: 1.8, round: false }] });
        p.footprints.push(Footprint { reference: "R2".into(), value: "1k".into(), x: 30.0, y: 10.0, rotation: 0, pads: vec![Pad { number: "1".into(), net: "A".into(), x: -3.0, y: 0.0, w: 1.8, h: 1.8, round: false }] });
        let r = p.ratsnest();
        assert_eq!(r.len(), 1, "{r:?}");
    }
}

// ── KiCad PCB import (a small S-expression subset) ────────────────────────

#[derive(Clone, Debug)]
enum Sexp {
    Atom(String),
    Str(String),
    List(Vec<Sexp>),
}

fn parse_sexp(text: &str) -> Result<Sexp, String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' | ')' => tokens.push(c.to_string()),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    if c == '\\' { if let Some(n) = chars.next() { s.push(n); } }
                    else if c == '"' { break; }
                    else { s.push(c); }
                }
                tokens.push(format!("\u{1}{s}"));
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = c.to_string();
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '(' || n == ')' || n == '"' { break; }
                    s.push(n);
                    chars.next();
                }
                tokens.push(s);
            }
        }
    }
    let mut at = 0;
    fn one(tokens: &[String], at: &mut usize) -> Result<Sexp, String> {
        if *at >= tokens.len() { return Err("fim inesperado".into()); }
        let t = tokens[*at].clone();
        *at += 1;
        if t == "(" {
            let mut out = Vec::new();
            while *at < tokens.len() && tokens[*at] != ")" {
                out.push(one(tokens, at)?);
            }
            if *at >= tokens.len() { return Err("falta )".into()); }
            *at += 1;
            Ok(Sexp::List(out))
        } else if t == ")" {
            Err(") inesperado".into())
        } else if let Some(s) = t.strip_prefix('\u{1}') {
            Ok(Sexp::Str(s.into()))
        } else {
            Ok(Sexp::Atom(t))
        }
    }
    one(&tokens, &mut at)
}

fn atom(v: &Sexp) -> Option<&str> {
    match v { Sexp::Atom(s) | Sexp::Str(s) => Some(s), _ => None }
}

fn child<'a>(v: &'a Sexp, name: &str) -> Option<&'a Vec<Sexp>> {
    if let Sexp::List(l) = v {
        for c in l {
            if let Sexp::List(inner) = c {
                if inner.first().and_then(atom) == Some(name) { return Some(inner); }
            }
        }
    }
    None
}

fn num(v: Option<&Sexp>) -> f32 {
    v.and_then(atom).and_then(|s| s.parse().ok()).unwrap_or(0.0)
}

fn at_xy(v: &Sexp) -> (f32, f32) {
    if let Sexp::List(l) = v { (num(l.get(1)), num(l.get(2))) } else { (0.0, 0.0) }
}

/// Reads footprints, pads, tracks, vias and nets from a KiCad 6+ PCB.
pub fn from_kicad_pcb(text: &str, name: &str) -> Result<Pcb, String> {
    let root = parse_sexp(text)?;
    if root.child_is("kicad_pcb").is_none() { return Err("não é um .kicad_pcb".into()); }
    let mut pcb = Pcb::new(name, 100.0, 80.0);
    let mut nets: HashMap<u64, String> = HashMap::new();
    if let Sexp::List(l) = &root {
        for node in l {
            if let Sexp::List(inner) = node {
                match inner.first().and_then(atom) {
                    Some("net") => {
                        let id = inner.get(1).and_then(atom).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let n = inner.get(2).and_then(atom).unwrap_or("").to_string();
                        nets.insert(id, n);
                    }
                    Some("gr_rect") => {
                        if let (Some(a), Some(b)) = (child(node, "start"), child(node, "end")) {
                            let (x0, y0) = at_xy(&Sexp::List(a.clone()));
                            let (x1, y1) = at_xy(&Sexp::List(b.clone()));
                            pcb.width = (x1 - x0).abs().max(10.0);
                            pcb.height = (y1 - y0).abs().max(10.0);
                        }
                    }
                    Some("footprint") => {
                        let lib = inner.get(1).and_then(atom).unwrap_or("footprint");
                        let (x, y, rot) = if let Some(a) = child(node, "at") { (num(a.get(1)), num(a.get(2)), num(a.get(3))) } else { (0.0, 0.0, 0.0) };
                        let mut reference = lib.rsplit(':').next().unwrap_or(lib).to_string();
                        let mut value = String::new();
                        let mut pads = Vec::new();
                        if let Sexp::List(children) = node {
                            for c in children {
                                if let Sexp::List(cc) = c {
                                    match cc.first().and_then(atom) {
                                        Some("fp_text") => {
                                            if cc.get(1).and_then(atom) == Some("reference") { reference = cc.get(2).and_then(atom).unwrap_or("").to_string(); }
                                            if cc.get(1).and_then(atom) == Some("value") { value = cc.get(2).and_then(atom).unwrap_or("").to_string(); }
                                        }
                                        Some("property") => {
                                            if cc.get(1).and_then(atom) == Some("Reference") { reference = cc.get(2).and_then(atom).unwrap_or("").to_string(); }
                                            if cc.get(1).and_then(atom) == Some("Value") { value = cc.get(2).and_then(atom).unwrap_or("").to_string(); }
                                        }
                                        Some("pad") => {
                                            let number = cc.get(1).and_then(atom).unwrap_or("1").to_string();
                                            let (px, py) = child(c, "at").map(|a| (num(a.get(1)), num(a.get(2)))).unwrap_or((0.0, 0.0));
                                            let (w, h) = child(c, "size").map(|s| (num(s.get(1)), num(s.get(2)))).unwrap_or((1.8, 1.8));
                                            let net = child(c, "net").and_then(|n| n.get(1)).and_then(atom).and_then(|id| id.parse().ok()).and_then(|id| nets.get(&id).cloned()).unwrap_or_default();
                                            pads.push(Pad { number, net, x: px, y: py, w, h, round: false });
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        pcb.footprints.push(Footprint { reference, value, x, y, rotation: rot as i32, pads });
                    }
                    Some("segment") => {
                        let a = child(node, "start").map(|s| (num(s.get(1)), num(s.get(2)))).unwrap_or((0.0, 0.0));
                        let b = child(node, "end").map(|s| (num(s.get(1)), num(s.get(2)))).unwrap_or((0.0, 0.0));
                        let width = child(node, "width").and_then(|w| w.get(1)).and_then(atom).and_then(|s| s.parse().ok()).unwrap_or(0.25);
                        let layer = match child(node, "layer").and_then(|l| l.get(1)).and_then(atom) {
                            Some("B.Cu") => Layer::Bottom,
                            _ => Layer::Top,
                        };
                        let net = child(node, "net").and_then(|n| n.get(1)).and_then(atom).and_then(|id| id.parse().ok()).and_then(|id| nets.get(&id).cloned()).unwrap_or_default();
                        pcb.tracks.push(Track { a, b, width, layer, net });
                    }
                    Some("via") => {
                        let (x, y) = child(node, "at").map(|a| (num(a.get(1)), num(a.get(2)))).unwrap_or((0.0, 0.0));
                        let size = child(node, "size").and_then(|s| s.get(1)).and_then(atom).and_then(|v| v.parse().ok()).unwrap_or(0.8);
                        let drill = child(node, "drill").and_then(|s| s.get(1)).and_then(atom).and_then(|v| v.parse().ok()).unwrap_or(0.4);
                        let net = child(node, "net").and_then(|n| n.get(1)).and_then(atom).and_then(|id| id.parse().ok()).and_then(|id| nets.get(&id).cloned()).unwrap_or_default();
                        pcb.vias.push(Via { x, y, size, drill, net });
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(pcb)
}

impl Sexp {
    fn child_is(&self, name: &str) -> Option<&Vec<Sexp>> {
        match self { Sexp::List(l) => l.first().and_then(atom).filter(|n| *n == name).map(|_| l), _ => None }
    }
}

#[cfg(test)]
mod kicad_import_tests {
    use super::*;

    #[test]
    fn le_um_kicad_pcb_minimo() {
        let text = r#"(kicad_pcb (version 20240108)
          (net 0 "") (net 1 "GND") (net 2 "VCC")
          (gr_rect (start 0 0) (end 50 40))
          (footprint "Resistor_SMD:R_0805" (at 10 10 0)
            (fp_text reference "R1" (at 0 -2))
            (pad "1" smd roundrect (at -2 0) (size 1.5 1.5) (net 1 "GND"))
            (pad "2" smd roundrect (at 2 0) (size 1.5 1.5) (net 2 "VCC")))
          (segment (start 8 10) (end 12 10) (width 0.3) (layer "F.Cu") (net 1))
          (via (at 20 20) (size 0.8) (drill 0.4) (net 2))
        )"#;
        let p = from_kicad_pcb(text, "importada").unwrap();
        assert_eq!((p.width, p.height), (50.0, 40.0));
        assert_eq!(p.footprints.len(), 1);
        assert_eq!(p.footprints[0].reference, "R1");
        assert_eq!(p.footprints[0].pads.len(), 2);
        assert_eq!(p.footprints[0].pads[0].net, "GND");
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].net, "GND");
        assert_eq!(p.vias.len(), 1);
    }
}
