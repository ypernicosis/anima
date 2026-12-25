//! A small KiCad-inspired EDA: schematic, netlist, footprints, PCB, DRC and
//! KiCad/Gerber export. Everything in millimetres, serde-friendly and pure
//! Rust. It is an original implementation of the same ideas, not KiCad code.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

pub mod checks;
pub mod connect;
pub mod fab;
pub mod gerber;
pub mod kicad;
pub mod sim;
pub mod sync;

pub use checks::{CheckSummary, ErcReport};
pub use sync::{FootprintTemplate, PadTemplate, SyncChange, SyncKind, SyncReport};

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
            Symbol::Resistor
            | Symbol::Capacitor
            | Symbol::Inductor
            | Symbol::Diode
            | Symbol::Led
            | Symbol::Crystal
            | Symbol::Connector => &[(1, -5.0, 0.0), (2, 5.0, 0.0)],
            Symbol::Source => &[(1, 0.0, -6.0), (2, 0.0, 6.0)],
            Symbol::Ground => &[(1, 0.0, 0.0)],
            Symbol::Ic => &[
                (1, -10.0, -5.0),
                (2, -10.0, 5.0),
                (3, 10.0, -5.0),
                (4, 10.0, 5.0),
            ],
            Symbol::Transistor | Symbol::Pnp => &[(1, 0.0, -6.0), (2, -6.0, 0.0), (3, 0.0, 6.0)],
        }
    }

    pub fn two_pin(self) -> bool {
        matches!(
            self,
            Symbol::Resistor
                | Symbol::Capacitor
                | Symbol::Inductor
                | Symbol::Diode
                | Symbol::Led
                | Symbol::Source
                | Symbol::Crystal
                | Symbol::Connector
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comp {
    pub reference: String,
    pub value: String,
    pub symbol: Symbol,
    pub x: f32,
    pub y: f32,
    /// 0, 90, 180 or 270 degrees.
    #[serde(default)]
    pub rotation: i32,
    /// Footprint assigned in the library (name, e.g. "0805", "DIP-8"). Empty
    /// means the schematic pin layout creates a generic footprint.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub footprint: String,
}

impl Default for Comp {
    fn default() -> Self {
        Comp {
            reference: String::new(),
            value: String::new(),
            symbol: Symbol::Resistor,
            x: 0.0,
            y: 0.0,
            rotation: 0,
            footprint: String::new(),
        }
    }
}

impl Comp {
    pub fn pin_world(&self, dx: f32, dy: f32) -> (f32, f32) {
        let (dx, dy) = rotate(dx, dy, self.rotation);
        (self.x + dx, self.y + dy)
    }

    pub fn pins(&self) -> Vec<(u8, f32, f32)> {
        self.symbol
            .pins()
            .iter()
            .map(|(n, x, y)| {
                let (x, y) = self.pin_world(*x, *y);
                (*n, x, y)
            })
            .collect()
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub a: (f32, f32),
    pub b: (f32, f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub text: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Schematic {
    pub comps: Vec<Comp>,
    pub wires: Vec<Wire>,
    pub labels: Vec<Label>,
    /// Unknown JSON fields are kept so newer files survive an older reader.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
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
        // pick the smallest free number so deleting R2 and adding another
        // resistor does not create a second R2.
        let label = symbol.label();
        let mut n = 1;
        let reference = loop {
            let candidate = format!("{label}{n}");
            if !self.comps.iter().any(|c| c.reference == candidate) {
                break candidate;
            }
            n += 1;
        };
        self.comps.push(Comp {
            reference,
            value: default_value(symbol).into(),
            symbol,
            x,
            y,
            rotation: 0,
            footprint: String::new(),
        });
        self.comps.len() - 1
    }

    /// Removes a component by index.
    pub fn remove(&mut self, index: usize) -> Option<Comp> {
        if index < self.comps.len() {
            Some(self.comps.remove(index))
        } else {
            None
        }
    }

    /// The display name of a footprint assignment, if any.
    pub fn footprint_of(&self, reference: &str) -> Option<&str> {
        self.comps
            .iter()
            .find(|c| c.reference == reference)
            .map(|c| c.footprint.as_str())
            .filter(|f| !f.is_empty())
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
        s.wires.push(Wire {
            a: (vp[0].1, vp[0].2),
            b: (r1p[0].1, r1p[0].2),
        });
        s.wires.push(Wire {
            a: (r1p[1].1, r1p[1].2),
            b: (r2p[0].1, r2p[0].2),
        });
        s.wires.push(Wire {
            a: (vp[1].1, vp[1].2),
            b: (r2p[1].1, r2p[1].2),
        });
        s.wires.push(Wire {
            a: (r2p[1].1, r2p[1].2),
            b: (gp[0].1, gp[0].2),
        });
        s.labels.push(Label {
            text: "GND".into(),
            x: gp[0].1,
            y: gp[0].2,
        });
        s
    }

    /// The electrical nets: wires and pins that touch share a net.
    pub fn netlist(&self) -> Netlist {
        let mut uf = Union::default();
        let mut points: Vec<(f32, f32)> = Vec::new();
        for w in &self.wires {
            points.push(w.a);
            points.push(w.b);
        }
        for c in &self.comps {
            for (_, x, y) in c.pins() {
                points.push((x, y));
            }
        }
        for l in &self.labels {
            points.push((l.x, l.y));
        }
        for p in &points {
            uf.add(key(*p));
        }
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
        // Labels with the same text are one net, wherever they sit (KiCad's
        // rule for local labels). Two separate "GND" labels must join, not
        // create two different nets with the same name.
        {
            let mut by_text: HashMap<&str, Key> = HashMap::new();
            for l in &self.labels {
                let k = key((l.x, l.y));
                if let Some(&first) = by_text.get(l.text.as_str()) {
                    uf.union(first, k);
                } else {
                    by_text.insert(l.text.as_str(), k);
                }
            }
        }
        // labels name the net at their point
        let mut names: HashMap<Key, String> = HashMap::new();
        for l in &self.labels {
            names.insert(uf.find(key((l.x, l.y))), l.text.clone());
        }
        let mut groups: BTreeMap<Key, Vec<(String, u8)>> = BTreeMap::new();
        for c in &self.comps {
            for (pin, x, y) in c.pins() {
                groups
                    .entry(uf.find(key((x, y))))
                    .or_default()
                    .push((c.reference.clone(), pin));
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
                ids.entry(net.name.clone()).or_insert_with(|| {
                    let x = n;
                    n += 1;
                    x
                });
            }
        }
        let node = |c: &Comp, pin: u8| -> usize {
            pin_nets
                .get(&(c.reference.clone(), pin))
                .and_then(|name| ids.get(name))
                .copied()
                .unwrap_or(0)
        };
        let mut out = String::from("* techne schematic\n");
        let mut has_npn = false;
        let mut has_pnp = false;
        for c in &self.comps {
            match c.symbol {
                Symbol::Resistor => {
                    let _ = writeln!(
                        out,
                        "R{} {} {} {}",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        c.value
                    );
                }
                Symbol::Capacitor => {
                    let _ = writeln!(
                        out,
                        "C{} {} {} {}",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        c.value
                    );
                }
                Symbol::Inductor => {
                    let _ = writeln!(
                        out,
                        "L{} {} {} {}",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        c.value
                    );
                }
                Symbol::Diode => {
                    let _ = writeln!(out, "D{} {} {} DMOD", c.reference, node(c, 1), node(c, 2));
                }
                Symbol::Led => {
                    let _ = writeln!(out, "D{} {} {} LED", c.reference, node(c, 1), node(c, 2));
                }
                Symbol::Source => {
                    let _ = writeln!(
                        out,
                        "V{} {} {} {}",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        c.value
                    );
                }
                Symbol::Transistor => {
                    has_npn = true;
                    let _ = writeln!(
                        out,
                        "Q{} {} {} {} QNPN",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        node(c, 3)
                    );
                }
                Symbol::Pnp => {
                    has_pnp = true;
                    let _ = writeln!(
                        out,
                        "Q{} {} {} {} QPNP",
                        c.reference,
                        node(c, 1),
                        node(c, 2),
                        node(c, 3)
                    );
                }
                Symbol::Ground | Symbol::Ic => {}
                Symbol::Crystal => {
                    let _ = writeln!(
                        out,
                        "* {} cristal (subcircuito xtal nao embutido)",
                        c.reference
                    );
                }
                Symbol::Connector => {
                    let _ = writeln!(out, "* {} conector (sem modelo eletrico)", c.reference);
                }
            }
        }
        out.push_str(".model DMOD D\n.model LED D\n");
        if has_npn {
            out.push_str(".model QNPN NPN\n");
        }
        if has_pnp {
            out.push_str(".model QPNP PNP\n");
        }
        out.push_str(".end\n");
        out
    }

    /// Pin → net name.
    pub fn pin_nets(&self) -> HashMap<(String, u8), String> {
        let mut m = HashMap::new();
        for net in self.netlist().nets {
            for (r, p) in net.pins {
                m.insert((r, p), net.name.clone());
            }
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
    if len2 < 1e-9 {
        return dist(p, a) <= tol;
    }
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
    fn add(&mut self, k: Key) {
        self.parent.entry(k).or_insert(k);
    }
    fn find(&mut self, k: Key) -> Key {
        let p = *self.parent.get(&k).unwrap_or(&k);
        if p == k {
            k
        } else {
            let r = self.find(p);
            self.parent.insert(k, r);
            r
        }
    }
    fn union(&mut self, a: Key, b: Key) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent.insert(rb, ra);
        }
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
        match self {
            Layer::Top => "F.Cu",
            Layer::Bottom => "B.Cu",
        }
    }
}

/// How a pad is made on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PadKind {
    #[default]
    Smd,
    ThruHole,
    NpThruHole,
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
    /// Pad rotation in degrees relative to the footprint (KiCad stores it in
    /// the pad's own frame).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub rotation: f32,
    #[serde(default, skip_serializing_if = "is_smd")]
    pub kind: PadKind,
    /// Drill diameter for through-hole pads, in mm.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub drill: f32,
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}
fn is_smd(k: &PadKind) -> bool {
    *k == PadKind::Smd
}
fn pad_size() -> f32 {
    1.8
}

impl Default for Pad {
    fn default() -> Self {
        Pad {
            number: String::new(),
            net: String::new(),
            x: 0.0,
            y: 0.0,
            w: pad_size(),
            h: pad_size(),
            round: false,
            rotation: 0.0,
            kind: PadKind::Smd,
            drill: 0.0,
        }
    }
}

impl Pad {
    /// A surface-mount pad with the usual defaults.
    #[allow(clippy::too_many_arguments)]
    pub fn smd(number: &str, net: &str, x: f32, y: f32, w: f32, h: f32, round: bool) -> Pad {
        Pad {
            number: number.into(),
            net: net.into(),
            x,
            y,
            w,
            h,
            round,
            ..Pad::default()
        }
    }
}

/// Extra per-footprint data kept beside the original KiCad model so a board
/// imported from KiCad can be inspected and exported without pretending the
/// anima edits silk, courtyards or 3D models yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FpMeta {
    /// Which side of the board the footprint sits on (Top = F.Cu).
    #[serde(default)]
    pub side: Layer,
    /// Original library id (e.g. "Resistor_SMD:R_0805").
    #[serde(default)]
    pub library_id: String,
    /// "esquema" (generated from the schematic), "placa" (placed or library
    /// footprint) or "importada" (came from a KiCad board).
    #[serde(default)]
    pub origin: String,
    /// Raw S-expression nodes from KiCad (silk, fab, courtyard, model, texts)
    /// re-emitted on export while the footprint exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uuid: String,
}

impl Default for FpMeta {
    fn default() -> Self {
        FpMeta {
            side: Layer::Top,
            library_id: String::new(),
            origin: "placa".into(),
            preserved: Vec::new(),
            uuid: String::new(),
        }
    }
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
fn via_size() -> f32 {
    0.8
}
fn via_drill() -> f32 {
    0.4
}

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
    /// Board-space origin of the imported file (mm). The model works in
    /// `[0..width] × [0..height]`; export adds the origin back.
    #[serde(default, skip_serializing_if = "is_zero_pt")]
    pub origin: (f32, f32),
    /// Closed board outline in model coordinates. Empty means the rectangle
    /// `(0,0)..(width,height)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<(f32, f32)>,
    /// Side, library id, origin and preserved KiCad nodes per footprint ref.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub meta: BTreeMap<String, FpMeta>,
    /// Raw KiCad nodes kept verbatim (zones, graphics, texts, dimensions,
    /// groups, setup) and re-emitted when the board is exported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved: Vec<String>,
    /// Which KiCad board version the imported data came from (0 if native).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub kicad_version: u32,
    /// Path of the original imported file (informational, untouched).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin_path: String,
    /// Unknown JSON fields are kept for forward compatibility.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn is_zero_pt(v: &(f32, f32)) -> bool {
    v.0 == 0.0 && v.1 == 0.0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

impl Default for Pcb {
    fn default() -> Self {
        Pcb::new("placa", 100.0, 80.0)
    }
}

impl Pcb {
    pub fn new(name: &str, w: f32, h: f32) -> Pcb {
        Pcb {
            name: name.into(),
            width: w.max(10.0),
            height: h.max(10.0),
            footprints: Vec::new(),
            tracks: Vec::new(),
            vias: Vec::new(),
            origin: (0.0, 0.0),
            outline: Vec::new(),
            meta: BTreeMap::new(),
            preserved: Vec::new(),
            kicad_version: 0,
            origin_path: String::new(),
            extra: BTreeMap::new(),
        }
    }

    /// Side of a footprint in the board (default Top).
    pub fn footprint_side(&self, reference: &str) -> Layer {
        self.meta
            .get(reference)
            .map(|m| m.side)
            .unwrap_or(Layer::Top)
    }

    /// Origin tag of a footprint ("esquema", "placa" or "importada").
    pub fn footprint_origin(&self, reference: &str) -> &str {
        self.meta
            .get(reference)
            .map(|m| m.origin.as_str())
            .unwrap_or("placa")
    }

    /// Sets a footprint's side, creating its meta record if needed.
    pub fn set_footprint_side(&mut self, reference: &str, side: Layer) {
        self.meta.entry(reference.to_string()).or_default().side = side;
    }

    /// Marks a footprint as placed/owned by the board (survives sync).
    pub fn mark_board_footprint(&mut self, reference: &str, origin: &str) {
        self.meta.entry(reference.to_string()).or_default().origin = origin.to_string();
    }

    /// Closed outline polygon in board coordinates (falls back to the
    /// rectangle when no explicit outline was imported).
    pub fn outline_points(&self) -> Vec<(f32, f32)> {
        if self.outline.len() >= 3 {
            return self.outline.clone();
        }
        vec![
            (0.0, 0.0),
            (self.width, 0.0),
            (self.width, self.height),
            (0.0, self.height),
        ]
    }

    /// Creates/updates footprints from the schematic, preserving positions and
    /// board-only footprints. Kept for callers that do not pass a library;
    /// `sync_from_schematic` is the full version with footprint assignments.
    pub fn update_from_schematic(&mut self, s: &Schematic) {
        let _ = self.sync_from_schematic(s, &BTreeMap::new());
    }

    pub fn pad_worlds(&self) -> Vec<(f32, f32, &Pad, &Footprint)> {
        let mut out = Vec::new();
        for f in &self.footprints {
            for p in &f.pads {
                let (x, y) = f.pad_world(p);
                out.push((x, y, p, f));
            }
        }
        out
    }

    /// Airwires between copper islands that are not yet connected by tracks,
    /// vias or pads of the same net. Empty for a fully routed board.
    pub fn ratsnest(&self) -> Vec<((f32, f32), (f32, f32), String)> {
        connect::ratsnest(self)
    }

    /// Runs the DRC with the default rules (clearance 0.2 mm etc.).
    pub fn drc(&self) -> Vec<DrcError> {
        self.drc_with(&DrcRules::default())
    }

    /// Runs the DRC with the given rules.
    pub fn drc_with(&self, rules: &DrcRules) -> Vec<DrcError> {
        checks::drc(self, rules)
    }

    /// Runs the DRC and groups the violations by rule id.
    pub fn drc_report(&self, rules: &DrcRules) -> DrcReport {
        DrcReport::from_violations(self.drc_with(rules))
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

    /// A KiCad 10-compatible board (footprints, pads, segments, vias,
    /// outline, preserved nodes). KiCad can open it and finish manufacturing.
    pub fn to_kicad_pcb(&self) -> String {
        kicad::export_pcb(self)
    }

    /// A Gerber X2 file for one copper layer (top or bottom).
    pub fn to_gerber(&self, layer: Layer) -> String {
        fab::gerber_layer(self, layer)
    }

    /// An SVG preview of the board (top and bottom copper, pads, vias, refs).
    pub fn to_svg(&self) -> String {
        fab::svg(self)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct DrcError {
    pub error: bool,
    pub text: String,
    /// Machine-readable rule id (e.g. "clearance_trilha_trilha", "borda").
    pub rule: String,
    /// Anchor on the canvas, in mm (0,0 when the finding has no place).
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    /// References involved (first one is selected when jumping to the issue).
    #[serde(default)]
    pub refs: Vec<String>,
    #[serde(default)]
    pub net: String,
    #[serde(default)]
    pub layer: String,
    /// "placa", "esquema" or "paridade".
    #[serde(default)]
    pub side: String,
    /// Safe automatic fix when the check knows one exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<DrcFix>,
}

/// Structured safe fix attached to a finding (indices into the live Pcb).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DrcFix {
    TrackWidth {
        track: usize,
        width: f32,
    },
    ViaSize {
        via: usize,
        size: f32,
    },
    ViaDrill {
        via: usize,
        drill: f32,
    },
    PadSize {
        footprint: usize,
        pad: usize,
        w: f32,
        h: f32,
    },
}

/// A deliberate, documented exception to one or more findings. Empty fields
/// are wildcards; at least one criterion is required so a blank entry can
/// never hide the whole report.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrcExclusion {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rule: String,
    /// "placa", "esquema" or "paridade"; empty = any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub side: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub net: String,
    /// Every listed reference must be involved in the finding.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// Substring of the finding text (case-insensitive); empty = any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Why this finding is accepted; persisted with the exclusion.
    pub comment: String,
}

impl DrcExclusion {
    pub fn matches(&self, e: &DrcError) -> bool {
        let mut constrained = false;
        if !self.rule.is_empty() {
            constrained = true;
            if self.rule != e.rule {
                return false;
            }
        }
        if !self.side.is_empty() {
            constrained = true;
            if self.side != e.side {
                return false;
            }
        }
        if !self.net.is_empty() {
            constrained = true;
            if self.net != e.net {
                return false;
            }
        }
        if !self.refs.is_empty() {
            constrained = true;
            if !self.refs.iter().all(|r| e.refs.iter().any(|x| x == r)) {
                return false;
            }
        }
        if !self.text.is_empty() {
            constrained = true;
            let hay = e.text.to_lowercase();
            if !hay.contains(&self.text.to_lowercase()) {
                return false;
            }
        }
        constrained
    }

    /// Short human description used by the inspector and the report.
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.rule.is_empty() {
            parts.push(format!("regra {}", self.rule));
        }
        if !self.side.is_empty() {
            parts.push(format!("lado {}", self.side));
        }
        if !self.net.is_empty() {
            parts.push(format!("rede {}", self.net));
        }
        if !self.refs.is_empty() {
            parts.push(format!("refs {}", self.refs.join(",")));
        }
        if !self.text.is_empty() {
            parts.push(format!("texto \"{}\"", self.text));
        }
        if parts.is_empty() {
            "exclusão vazia".into()
        } else {
            parts.join(" · ")
        }
    }
}

/// Configurable DRC rules, persisted as JSON in the project
/// (`Dev/drc-regras.json`). All distances are millimetres.
/// Severity of a rule in DRC/ERC/parity. Absent from `DrcRules.severity`
/// means the rule's built-in default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuleSeverity {
    #[default]
    Error,
    Warning,
    Off,
}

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
    /// Minimum clearance between drilled holes (via/pad), edge to edge.
    #[serde(default = "default_hole_clearance")]
    pub min_hole_clearance: f32,
    /// Per-rule overrides (`erro`, `aviso`, `off`). Empty = defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub severity: BTreeMap<String, RuleSeverity>,
    /// Documented exclusions with comment; matching findings are hidden
    /// from the active report and listed in the exported report.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclusions: Vec<DrcExclusion>,
}

fn default_hole_clearance() -> f32 {
    0.25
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
            min_hole_clearance: 0.25,
            severity: BTreeMap::new(),
            exclusions: Vec::new(),
        }
    }
}

impl DrcRules {
    pub fn rel() -> &'static str {
        "Dev/drc-regras.json"
    }

    /// True when a documented exclusion hides this finding.
    pub fn is_excluded(&self, e: &DrcError) -> bool {
        self.exclusions.iter().any(|x| x.matches(e))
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
#[derive(Clone, Debug, Default, PartialEq)]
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
        DrcReport {
            violations,
            by_rule,
        }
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
        let pad = p
            .pad_worlds()
            .iter()
            .find(|(_, _, p, _)| !p.net.is_empty())
            .map(|(x, y, _, _)| (*x, *y))
            .unwrap();
        p.tracks.push(Track {
            a: pad,
            b: (pad.0 + 5.0, pad.1),
            width: 0.25,
            layer: Layer::Top,
            net: "GND".into(),
        });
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
        p.tracks.push(Track {
            a: (10.0, 10.0),
            b: (10.0, 70.0),
            width: 0.25,
            layer: Layer::Top,
            net: "X".into(),
        });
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
                Pad::smd("1", "A", -2.0, 0.0, 1.2, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.2, 1.2, false),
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
        p.tracks.push(Track {
            a: (5.0, 40.0),
            b: (40.0, 40.0),
            width: 0.3,
            layer: Layer::Top,
            net: "A".into(),
        });
        p.tracks.push(Track {
            a: (5.0, 40.5),
            b: (40.0, 40.5),
            width: 0.3,
            layer: Layer::Top,
            net: "B".into(),
        });
        let mut rules = DrcRules::default();
        rules.clearance = 0.1;
        assert_eq!(p.drc_report(&rules).count("clearance_trilha_trilha"), 0);
        rules.clearance = 0.3;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("clearance_trilha_trilha"), 1);
        assert!(report
            .violations
            .iter()
            .any(|v| v.text.contains("perto demais")));
        // same net is not a violation even when touching
        p.tracks[1].net = "A".into();
        assert_eq!(p.drc_report(&rules).count("clearance_trilha_trilha"), 0);
    }

    #[test]
    fn a_regra_de_clearance_trilha_pad_aceita_e_reprova() {
        let mut p = pad_board();
        p.tracks.push(Track {
            a: (18.0, 22.0),
            b: (19.5, 22.0),
            width: 0.3,
            layer: Layer::Top,
            net: "C".into(),
        });
        assert_eq!(
            p.drc_report(&DrcRules::default())
                .count("clearance_trilha_pad"),
            0
        );
        p.tracks[0].a = (18.0, 20.9);
        p.tracks[0].b = (19.5, 20.9);
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("clearance_trilha_pad"),
            1,
            "{:?}",
            report.violations
        );
        // same net is skipped
        p.tracks[0].net = "A".into();
        assert_eq!(
            p.drc_report(&DrcRules::default())
                .count("clearance_trilha_pad"),
            0
        );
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
                Pad::smd("1", "A", -0.45, 0.0, 0.6, 0.6, false),
                Pad::smd("2", "B", 0.45, 0.0, 0.6, 0.6, false),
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
        p.tracks.push(Track {
            a: (5.0, 40.0),
            b: (40.0, 40.0),
            width: 0.15,
            layer: Layer::Top,
            net: "A".into(),
        });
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
        p.vias.push(Via {
            x: 30.0,
            y: 30.0,
            size: 0.6,
            drill: 0.4,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_via_size = 0.5;
        rules.min_via_drill = 0.2;
        rules.min_annular_ring = 0.04;
        assert!(
            p.drc_report(&rules).violations.is_empty(),
            "{:?}",
            p.drc_report(&rules).violations
        );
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
        p.tracks.push(Track {
            a: (20.0, 0.5),
            b: (40.0, 0.5),
            width: 0.3,
            layer: Layer::Top,
            net: "A".into(),
        });
        assert_eq!(p.drc_report(&rules).count("borda"), 1);
        p.tracks[0].a.1 = 5.0;
        p.tracks[0].b.1 = 5.0;
        assert_eq!(p.drc_report(&rules).count("borda"), 0);
        // via near the right edge
        p.vias.push(Via {
            x: 59.6,
            y: 30.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        let report = p.drc_report(&rules);
        assert_eq!(report.count("borda"), 1, "{:?}", report.violations);
        // edge rule disabled by default (0)
        assert_eq!(p.drc_report(&DrcRules::default()).count("borda"), 0);
    }

    #[test]
    fn o_drc_agrupa_por_regra_e_as_regras_persistem_em_json() {
        let mut p = pad_board();
        p.tracks.push(Track {
            a: (5.0, 40.0),
            b: (40.0, 40.0),
            width: 0.05,
            layer: Layer::Top,
            net: "A".into(),
        });
        p.tracks.push(Track {
            a: (5.0, 40.3),
            b: (40.0, 40.3),
            width: 0.05,
            layer: Layer::Top,
            net: "B".into(),
        });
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
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -3.0, 0.0, 1.8, 1.8, false),
                Pad::smd("2", "B", 3.0, 0.0, 1.8, 1.8, false),
            ],
        });
        p.footprints.push(Footprint {
            reference: "R2".into(),
            value: "1k".into(),
            x: 30.0,
            y: 10.0,
            rotation: 0,
            pads: vec![Pad::smd("1", "A", -3.0, 0.0, 1.8, 1.8, false)],
        });
        let r = p.ratsnest();
        assert_eq!(r.len(), 1, "{r:?}");
    }
}

// ── KiCad PCB import ────────────────────────────────────────────────────────

/// Reads footprints, pads, tracks, vias, nets, outline and preserved nodes
/// from a KiCad 6–10 PCB. See `kicad::import_pcb` for the detailed report.
pub fn from_kicad_pcb(text: &str, name: &str) -> Result<Pcb, String> {
    kicad::import_pcb(text, name, None).map(|(pcb, _)| pcb)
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
