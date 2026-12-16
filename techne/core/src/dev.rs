//! Dev: a DC circuit solver and a small PCB layout with SVG/Gerber output.
//!
//! The solver is plain modified nodal analysis: resistors stamp their
//! conductance, voltage sources add one current unknown each. It is enough
//! for the circuits a writer of the studio draws by hand, and it is all
//! testable without a window.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// A part of the circuit. Node 0 is ground.
///
/// `Corrente` flows from `a` to `b` through the source (out of node `a`,
/// the same convention as a SPICE `I` element). `FonteControlada` is a VCVS
/// (V(a,b) = gain * V(ca,cb)); `FonteCorrenteControlada` is a VCCS
/// (I(a->b) = gm * V(ca,cb)).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Part {
    Resistor { a: usize, b: usize, ohms: f64 },
    Fonte { a: usize, b: usize, volts: f64 },
    Corrente { a: usize, b: usize, amps: f64 },
    Capacitor { a: usize, b: usize, farads: f64 },
    Indutor { a: usize, b: usize, henrys: f64 },
    FonteControlada { a: usize, b: usize, volts_per_volt: f64, ca: usize, cb: usize },
    FonteCorrenteControlada { a: usize, b: usize, siemens: f64, ca: usize, cb: usize },
}

impl Part {
    pub fn nodes(&self) -> (usize, usize) {
        match self {
            Part::Resistor { a, b, .. }
            | Part::Fonte { a, b, .. }
            | Part::Corrente { a, b, .. }
            | Part::Capacitor { a, b, .. }
            | Part::Indutor { a, b, .. }
            | Part::FonteControlada { a, b, .. }
            | Part::FonteCorrenteControlada { a, b, .. } => (*a, *b),
        }
    }

    /// Control nodes (ca, cb) of a dependent source.
    pub fn control(&self) -> Option<(usize, usize)> {
        match self {
            Part::FonteControlada { ca, cb, .. }
            | Part::FonteCorrenteControlada { ca, cb, .. } => Some((*ca, *cb)),
            _ => None,
        }
    }

    pub fn value(&self) -> f64 {
        match self {
            Part::Resistor { ohms, .. } => *ohms,
            Part::Fonte { volts, .. } => *volts,
            Part::Corrente { amps, .. } => *amps,
            Part::Capacitor { farads, .. } => *farads,
            Part::Indutor { henrys, .. } => *henrys,
            Part::FonteControlada { volts_per_volt, .. } => *volts_per_volt,
            Part::FonteCorrenteControlada { siemens, .. } => *siemens,
        }
    }

    pub fn set_value(&mut self, v: f64) {
        match self {
            Part::Resistor { ohms, .. } => *ohms = v,
            Part::Fonte { volts, .. } => *volts = v,
            Part::Corrente { amps, .. } => *amps = v,
            Part::Capacitor { farads, .. } => *farads = v,
            Part::Indutor { henrys, .. } => *henrys = v,
            Part::FonteControlada { volts_per_volt, .. } => *volts_per_volt = v,
            Part::FonteCorrenteControlada { siemens, .. } => *siemens = v,
        }
    }

    pub fn set_nodes(&mut self, na: usize, nb: usize) {
        match self {
            Part::Resistor { a, b, .. }
            | Part::Fonte { a, b, .. }
            | Part::Corrente { a, b, .. }
            | Part::Capacitor { a, b, .. }
            | Part::Indutor { a, b, .. }
            | Part::FonteControlada { a, b, .. }
            | Part::FonteCorrenteControlada { a, b, .. } => {
                *a = na;
                *b = nb;
            }
        }
    }

    pub fn set_control(&mut self, na: usize, nb: usize) {
        match self {
            Part::FonteControlada { ca, cb, .. } | Part::FonteCorrenteControlada { ca, cb, .. } => {
                *ca = na;
                *cb = nb;
            }
            _ => {}
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Part::Resistor { .. } => "resistor",
            Part::Fonte { .. } => "fonte",
            Part::Corrente { .. } => "corrente",
            Part::Capacitor { .. } => "capacitor",
            Part::Indutor { .. } => "indutor",
            Part::FonteControlada { .. } => "fonte controlada",
            Part::FonteCorrenteControlada { .. } => "fonte corrente controlada",
        }
    }

    pub fn unit(&self) -> &'static str {
        match self {
            Part::Resistor { .. } => "Ω",
            Part::Fonte { .. } => "V",
            Part::Corrente { .. } => "A",
            Part::Capacitor { .. } => "F",
            Part::Indutor { .. } => "H",
            Part::FonteControlada { .. } => "V/V",
            Part::FonteCorrenteControlada { .. } => "A/V",
        }
    }

    /// SPICE designator letter.
    pub fn spice_prefix(&self) -> &'static str {
        match self {
            Part::Resistor { .. } => "R",
            Part::Fonte { .. } => "V",
            Part::Corrente { .. } => "I",
            Part::Capacitor { .. } => "C",
            Part::Indutor { .. } => "L",
            Part::FonteControlada { .. } => "E",
            Part::FonteCorrenteControlada { .. } => "G",
        }
    }

    /// Builds a default part of the given kind for the editor.
    pub fn from_kind(kind: &str, a: usize, b: usize) -> Option<Part> {
        Some(match kind {
            "resistor" => Part::Resistor { a, b, ohms: 1000.0 },
            "fonte" => Part::Fonte { a, b, volts: 5.0 },
            "corrente" => Part::Corrente { a, b, amps: 0.001 },
            "capacitor" => Part::Capacitor { a, b, farads: 1e-6 },
            "indutor" => Part::Indutor { a, b, henrys: 1e-3 },
            "fonte controlada" => Part::FonteControlada { a, b, volts_per_volt: 10.0, ca: a, cb: 0 },
            "fonte corrente controlada" => Part::FonteCorrenteControlada { a, b, siemens: 0.01, ca: a, cb: 0 },
            _ => return None,
        })
    }

    pub fn kinds() -> &'static [&'static str] {
        &[
            "resistor",
            "fonte",
            "corrente",
            "capacitor",
            "indutor",
            "fonte controlada",
            "fonte corrente controlada",
        ]
    }
}

/// A circuit to solve, with node 0 as the reference.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Circuit {
    pub nodes: usize,
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// What the solver found.
#[derive(Clone, Debug, Default)]
pub struct Solution {
    /// Voltage of every node, ground first.
    pub volts: Vec<f64>,
    /// Current through every part, from `a` to `b` (amperes).
    pub amps: Vec<f64>,
    /// Power of every part (watts; negative means delivering).
    pub watts: Vec<f64>,
}

impl Solution {
    pub fn max_volts(&self) -> f64 {
        self.volts.iter().fold(0.0f64, |m, v| m.max(v.abs()))
    }
}

/// Previous-step memory for a transient step (backward Euler).
struct History {
    dt: f64,
    cap_v: Vec<f64>,
    ind_i: Vec<f64>,
}

fn branch_unknowns(parts: &[Part]) -> usize {
    parts
        .iter()
        .filter(|p| matches!(p, Part::Fonte { .. } | Part::FonteControlada { .. } | Part::Indutor { .. }))
        .count()
}

/// Modified nodal analysis for DC (`hist = None`) or one backward-Euler step.
/// Returns (voltages, currents, powers).
fn analyze(parts: &[Part], nodes: usize, hist: Option<&History>) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>), String> {
    let mut n = nodes.max(2);
    for p in parts {
        let (a, b) = p.nodes();
        n = n.max(a + 1).max(b + 1);
        if let Some((ca, cb)) = p.control() {
            n = n.max(ca + 1).max(cb + 1);
        }
    }
    let m = branch_unknowns(parts);
    let size = (n - 1) + m;
    if size == 0 || parts.is_empty() {
        return Ok((vec![0.0; n], vec![0.0; parts.len()], vec![0.0; parts.len()]));
    }
    let mut a = vec![vec![0.0f64; size]; size];
    let mut z = vec![0.0f64; size];
    let mut aux = 0usize;
    // stamp a conductance g between nodes na and nb (ground is node 0)
    let stamp_g = |a: &mut Vec<Vec<f64>>, na: usize, nb: usize, g: f64| {
        if na > 0 {
            a[na - 1][na - 1] += g;
        }
        if nb > 0 {
            a[nb - 1][nb - 1] += g;
        }
        if na > 0 && nb > 0 {
            a[na - 1][nb - 1] -= g;
            a[nb - 1][na - 1] -= g;
        }
    };
    for (idx, p) in parts.iter().enumerate() {
        let (na, nb) = p.nodes();
        if na >= n || nb >= n {
            return Err(format!("componente em nó inexistente ({na}–{nb})"));
        }
        match p {
            Part::Resistor { ohms, .. } => {
                if *ohms <= 0.0 {
                    return Err("um resistor precisa de resistência maior que zero".into());
                }
                stamp_g(&mut a, na, nb, 1.0 / *ohms);
            }
            Part::Fonte { volts, .. } => {
                let k = (n - 1) + aux;
                aux += 1;
                if na > 0 {
                    a[na - 1][k] += 1.0;
                    a[k][na - 1] += 1.0;
                }
                if nb > 0 {
                    a[nb - 1][k] -= 1.0;
                    a[k][nb - 1] -= 1.0;
                }
                z[k] += *volts;
            }
            Part::Corrente { amps, .. } => {
                // current a -> b through the source leaves node a, enters node b
                if na > 0 {
                    z[na - 1] -= *amps;
                }
                if nb > 0 {
                    z[nb - 1] += *amps;
                }
            }
            Part::Capacitor { farads, .. } => {
                if *farads <= 0.0 {
                    return Err("um capacitor precisa de capacitância maior que zero".into());
                }
                if let Some(h) = hist {
                    if h.dt <= 0.0 {
                        return Err("o passo de tempo precisa ser maior que zero".into());
                    }
                    let g = *farads / h.dt;
                    stamp_g(&mut a, na, nb, g);
                    let ieq = g * h.cap_v[idx];
                    if na > 0 {
                        z[na - 1] += ieq;
                    }
                    if nb > 0 {
                        z[nb - 1] -= ieq;
                    }
                }
                // DC: open circuit
            }
            Part::Indutor { henrys, .. } => {
                if *henrys <= 0.0 {
                    return Err("um indutor precisa de indutância maior que zero".into());
                }
                let k = (n - 1) + aux;
                aux += 1;
                if na > 0 {
                    a[na - 1][k] += 1.0;
                    a[k][na - 1] += 1.0;
                }
                if nb > 0 {
                    a[nb - 1][k] -= 1.0;
                    a[k][nb - 1] -= 1.0;
                }
                if let Some(h) = hist {
                    if h.dt <= 0.0 {
                        return Err("o passo de tempo precisa ser maior que zero".into());
                    }
                    let r = *henrys / h.dt;
                    a[k][k] -= r;
                    z[k] -= r * h.ind_i[idx];
                }
                // DC: ideal short (0 V source)
            }
            Part::FonteControlada { volts_per_volt, ca, cb, .. } => {
                if *ca >= n || *cb >= n {
                    return Err(format!("fonte controlada em nó de controle inexistente ({ca}–{cb})"));
                }
                let k = (n - 1) + aux;
                aux += 1;
                if na > 0 {
                    a[na - 1][k] += 1.0;
                    a[k][na - 1] += 1.0;
                }
                if nb > 0 {
                    a[nb - 1][k] -= 1.0;
                    a[k][nb - 1] -= 1.0;
                }
                // V(na) - V(nb) - gain * (V(ca) - V(cb)) = 0
                if *ca > 0 {
                    a[k][ca - 1] -= *volts_per_volt;
                }
                if *cb > 0 {
                    a[k][cb - 1] += *volts_per_volt;
                }
            }
            Part::FonteCorrenteControlada { siemens, ca, cb, .. } => {
                if *ca >= n || *cb >= n {
                    return Err(format!("fonte controlada em nó de controle inexistente ({ca}–{cb})"));
                }
                // current na -> nb = gm * (V(ca) - V(cb))
                let gm = *siemens;
                if na > 0 && *ca > 0 {
                    a[na - 1][ca - 1] += gm;
                }
                if na > 0 && *cb > 0 {
                    a[na - 1][cb - 1] -= gm;
                }
                if nb > 0 && *ca > 0 {
                    a[nb - 1][ca - 1] -= gm;
                }
                if nb > 0 && *cb > 0 {
                    a[nb - 1][cb - 1] += gm;
                }
            }
        }
    }
    let x = gauss(a, z).ok_or_else(|| {
        "o circuito não fecha: confira o terra, um caminho aberto ou uma fonte em curto".to_string()
    })?;
    let mut volts = vec![0.0f64; n];
    volts[1..].copy_from_slice(&x[..n - 1]);
    let mut amps = Vec::with_capacity(parts.len());
    let mut watts = Vec::with_capacity(parts.len());
    let mut aux = 0usize;
    for (idx, p) in parts.iter().enumerate() {
        let (na, nb) = p.nodes();
        let vab = volts[na] - volts[nb];
        match p {
            Part::Resistor { ohms, .. } => {
                let i = vab / *ohms;
                amps.push(i);
                watts.push(i * i * *ohms);
            }
            Part::Fonte { .. } => {
                let i = x[(n - 1) + aux];
                aux += 1;
                amps.push(i);
                watts.push(vab * i);
            }
            Part::Corrente { amps: value, .. } => {
                let i = *value;
                amps.push(i);
                watts.push(vab * i);
            }
            Part::Capacitor { farads, .. } => {
                let i = match hist {
                    Some(h) => (*farads / h.dt) * (vab - h.cap_v[idx]),
                    None => 0.0,
                };
                amps.push(i);
                watts.push(vab * i);
            }
            Part::Indutor { .. } => {
                let i = x[(n - 1) + aux];
                aux += 1;
                amps.push(i);
                watts.push(vab * i);
            }
            Part::FonteControlada { .. } => {
                let i = x[(n - 1) + aux];
                aux += 1;
                amps.push(i);
                watts.push(vab * i);
            }
            Part::FonteCorrenteControlada { siemens, ca, cb, .. } => {
                let i = *siemens * (volts[*ca] - volts[*cb]);
                amps.push(i);
                watts.push(vab * i);
            }
        }
    }
    Ok((volts, amps, watts))
}

/// Solves the DC operating point. A floating node, a shorted source or a
/// missing ground comes back as an error instead of NaN. Capacitors are open
/// and inductors are ideal shorts in DC.
pub fn solve(c: &Circuit) -> Result<Solution, String> {
    let (volts, amps, watts) = analyze(&c.parts, c.nodes, None)?;
    Ok(Solution { volts, amps, watts })
}

/// Options for the transient analysis (backward Euler, zero initial state).
#[derive(Clone, Debug, PartialEq)]
pub struct TransientOptions {
    pub dt: f64,
    pub steps: usize,
}

impl Default for TransientOptions {
    fn default() -> Self {
        TransientOptions { dt: 1e-5, steps: 500 }
    }
}

/// Samples of a transient run. `times[0] = dt`; sample `k` holds the state at
/// `t = (k + 1) * dt`, starting from an uncharged capacitor / zero inductor
/// current.
#[derive(Clone, Debug, Default)]
pub struct TransientResult {
    pub times: Vec<f64>,
    pub volts: Vec<Vec<f64>>,
    pub amps: Vec<Vec<f64>>,
}

/// Steps the circuit in time from a zero initial state (uncharged capacitor,
/// zero inductor current). Independent sources hold their DC value.
pub fn transient(c: &Circuit, opts: &TransientOptions) -> Result<TransientResult, String> {
    if opts.dt <= 0.0 || !opts.dt.is_finite() {
        return Err("o passo de tempo precisa ser maior que zero".into());
    }
    if opts.steps == 0 || opts.steps > 200_000 {
        return Err("número de passos inválido (use de 1 a 200000)".into());
    }
    let mut cap_v = vec![0.0; c.parts.len()];
    let mut ind_i = vec![0.0; c.parts.len()];
    let mut out = TransientResult::default();
    for step in 1..=opts.steps {
        let hist = History { dt: opts.dt, cap_v: cap_v.clone(), ind_i: ind_i.clone() };
        let (volts, amps, _) = analyze(&c.parts, c.nodes, Some(&hist))?;
        for (i, p) in c.parts.iter().enumerate() {
            match p {
                Part::Capacitor { a, b, .. } => cap_v[i] = volts[*a] - volts[*b],
                Part::Indutor { .. } => ind_i[i] = amps[i],
                _ => {}
            }
        }
        out.times.push(step as f64 * opts.dt);
        out.volts.push(volts);
        out.amps.push(amps);
    }
    Ok(out)
}

/// Samples of a DC sweep of one part's value.
#[derive(Clone, Debug, Default)]
pub struct SweepResult {
    pub values: Vec<f64>,
    pub solutions: Vec<Solution>,
}

/// Sweeps one part's value (a source's volts or a resistor's ohms) from
/// `from` to `to` in steps of `step`.
pub fn sweep(c: &Circuit, part: usize, from: f64, to: f64, step: f64) -> Result<SweepResult, String> {
    if step <= 0.0 || !step.is_finite() {
        return Err("o passo da varredura precisa ser maior que zero".into());
    }
    if from > to {
        return Err("o início da varredura é maior que o fim".into());
    }
    if part >= c.parts.len() {
        return Err(format!("componente {part} não existe no circuito"));
    }
    if (to - from) / step > 10_000.0 {
        return Err("varredura longa demais (mais de 10000 pontos)".into());
    }
    let mut work = c.clone();
    let mut out = SweepResult::default();
    let mut k = 0u32;
    loop {
        let v = from + step * k as f64;
        if v > to + step * 1e-6 {
            break;
        }
        work.parts[part].set_value(v);
        out.values.push(v);
        out.solutions.push(solve(&work)?);
        k += 1;
    }
    Ok(out)
}

fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let (mut best, mut bestv) = (col, a[col][col].abs());
        for r in col + 1..n {
            if a[r][col].abs() > bestv {
                best = r;
                bestv = a[r][col].abs();
            }
        }
        if bestv < 1e-12 {
            return None;
        }
        a.swap(col, best);
        b.swap(col, best);
        let pivot = a[col][col];
        for r in col + 1..n {
            let f = a[r][col] / pivot;
            if f == 0.0 {
                continue;
            }
            for c in col..n {
                a[r][c] -= f * a[col][c];
            }
            b[r] -= f * b[col];
        }
    }
    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut s = b[r];
        for c in r + 1..n {
            s -= a[r][c] * x[c];
        }
        x[r] = s / a[r][r];
    }
    if x.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(x)
}

// ── PCB ──────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pad {
    /// Centre, in millimetres.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trace {
    /// Millimetres, at least two points.
    pub points: Vec<(f64, f64)>,
    pub width: f64,
}

/// A single-layer board: pads, traces and its outline.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    pub name: String,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub pads: Vec<Pad>,
    #[serde(default)]
    pub traces: Vec<Trace>,
}

impl Default for Board {
    fn default() -> Self {
        Board { name: "placa".into(), width: 80.0, height: 60.0, pads: Vec::new(), traces: Vec::new() }
    }
}

impl Board {
    pub fn new(name: &str, width: f64, height: f64) -> Board {
        Board { name: name.into(), width: width.max(5.0), height: height.max(5.0), pads: Vec::new(), traces: Vec::new() }
    }

    pub fn rel(name: &str) -> String {
        format!("Dev/placas/{}.pcb.json", crate::techne::slug(name))
    }

    pub fn load(root: &std::path::Path, rel: &str) -> Result<Board, String> {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))
    }

    pub fn save(&self, root: &std::path::Path, rel: &str) -> Result<(), String> {
        let path = root.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    /// The board as an SVG drawing, in millimetres.
    pub fn to_svg(&self) -> String {
        let mut s = String::new();
        let _ = write!(
            s,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">\n",
            self.width, self.height, self.width, self.height
        );
        let _ = write!(s, "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#0f3d2e\" stroke=\"#9BD3EA\" stroke-width=\"0.2\"/>\n", self.width, self.height);
        for t in &self.traces {
            if t.points.len() < 2 {
                continue;
            }
            let d = t.points.iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect::<Vec<_>>().join(" ");
            let _ = write!(s, "<polyline points=\"{d}\" fill=\"none\" stroke=\"#c9a227\" stroke-width=\"{:.3}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n", t.width.max(0.1));
        }
        for p in &self.pads {
            let _ = write!(
                s,
                "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"#d9d4c5\" stroke=\"#18181C\" stroke-width=\"0.12\"/>\n",
                p.x - p.w / 2.0,
                p.y - p.h / 2.0,
                p.w,
                p.h,
                (p.w.min(p.h) * 0.25)
            );
            if !p.label.is_empty() {
                let _ = write!(s, "<text x=\"{:.3}\" y=\"{:.3}\" font-size=\"{:.2}\" fill=\"#18181C\" text-anchor=\"middle\" font-family=\"monospace\">{}</text>\n", p.x, p.y + p.h * 0.2 + 0.9, (p.h * 0.5).clamp(0.8, 2.6), escape(&p.label));
            }
        }
        s.push_str("</svg>\n");
        s
    }

    /// A single-layer RS-274X Gerber: pads flashed, traces drawn.
    pub fn to_gerber(&self) -> String {
        let mut s = String::new();
        s.push_str("G04 techne PCB*\n%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n");
        // apertures: one per distinct pad shape and one per trace width
        let mut apertures: Vec<(String, f64, f64)> = Vec::new(); // (kind w h)
        let mut defs = String::new();
        let mut code = 10;
        let mut pad_code = Vec::new();
        for p in &self.pads {
            let key = if (p.w - p.h).abs() < 1e-6 { ("C", p.w, 0.0) } else { ("R", p.w, p.h) };
            let found = apertures.iter().position(|a| a.0 == key.0 && (a.1 - key.1).abs() < 1e-6 && (a.2 - key.2).abs() < 1e-6);
            let n = match found {
                Some(i) => i,
                None => {
                    apertures.push((key.0.into(), key.1, key.2));
                    let n = apertures.len() - 1;
                    if key.0 == "C" {
                        let _ = writeln!(defs, "%ADD{code}C,{:.4}*%", key.1);
                    } else {
                        let _ = writeln!(defs, "%ADD{code}R,{:.4}X{:.4}*%", key.1, key.2);
                    }
                    code += 1;
                    n
                }
            };
            pad_code.push(n);
        }
        let mut trace_code = Vec::new();
        for t in &self.traces {
            let w = t.width.max(0.1);
            let found = apertures.iter().position(|a| a.0 == "C" && (a.1 - w).abs() < 1e-6 && a.2 == 0.0);
            let n = match found {
                Some(i) => i,
                None => {
                    apertures.push(("C".into(), w, 0.0));
                    let n = apertures.len() - 1;
                    let _ = writeln!(defs, "%ADD{code}C,{w:.4}*%");
                    code += 1;
                    n
                }
            };
            trace_code.push(n);
        }
        s.push_str(&defs);
        s.push_str("G01*\n");
        let gx = |v: f64| (v * 1_000_000.0).round() as i64;
        // flashes
        for (p, n) in self.pads.iter().zip(&pad_code) {
            let _ = writeln!(s, "D{:02}*\nX{}Y{}D03*", 10 + n, gx(p.x), gx(p.y));
        }
        // traces
        for (t, n) in self.traces.iter().zip(&trace_code) {
            let _ = writeln!(s, "D{:02}*", 10 + n);
            for (i, (x, y)) in t.points.iter().enumerate() {
                let op = if i == 0 { "D02" } else { "D01" };
                let _ = writeln!(s, "X{}Y{}{op}*", gx(*x), gx(*y));
            }
        }
        s.push_str("M02*\n");
        s
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divisor_de_tensao() {
        let mut c = Circuit { nodes: 3, parts: Vec::new() };
        c.parts.push(Part::Fonte { a: 1, b: 0, volts: 10.0 });
        c.parts.push(Part::Resistor { a: 1, b: 2, ohms: 1000.0 });
        c.parts.push(Part::Resistor { a: 2, b: 0, ohms: 2000.0 });
        let s = solve(&c).unwrap();
        assert!((s.volts[1] - 10.0).abs() < 1e-9, "{:?}", s.volts);
        assert!((s.volts[2] - 6.6666666667).abs() < 1e-6, "{:?}", s.volts);
        assert!((s.amps[1] - 0.0033333333).abs() < 1e-9, "{:?}", s.amps);
        assert!((s.watts[1] - 0.011111111).abs() < 1e-6, "{:?}", s.watts);
    }

    #[test]
    fn resistores_em_paralelo() {
        let c = Circuit {
            nodes: 2,
            parts: vec![Part::Fonte { a: 1, b: 0, volts: 5.0 }, Part::Resistor { a: 1, b: 0, ohms: 100.0 }, Part::Resistor { a: 1, b: 0, ohms: 100.0 }],
        };
        let s = solve(&c).unwrap();
        // 5 V over 50 ohm = 100 mA, each resistor takes 50 mA
        assert!((s.amps[1] - 0.05).abs() < 1e-9);
        assert!((s.amps[2] - 0.05).abs() < 1e-9);
        assert!((s.amps[0] + 0.1).abs() < 1e-9, "a fonte fornece: {:?}", s.amps);
    }

    #[test]
    fn no_flutuante_nao_inventa_resultado() {
        // o nó 2 não tem nenhum componente: a tensão dele não é determinada
        let c = Circuit {
            nodes: 3,
            parts: vec![Part::Fonte { a: 1, b: 0, volts: 5.0 }, Part::Resistor { a: 1, b: 0, ohms: 100.0 }],
        };
        assert!(solve(&c).is_err());
    }

    #[test]
    fn os_arquivos_da_placa_saem_no_lugar() {
        let d = tempfile::tempdir().unwrap();
        let b = Board::new("placa", 40.0, 30.0);
        b.save(d.path(), "Dev/placas/placa.pcb.json").unwrap();
        std::fs::write(d.path().join("Dev/placas/placa.svg"), b.to_svg()).unwrap();
        std::fs::write(d.path().join("Dev/placas/placa.gbr"), b.to_gerber()).unwrap();
        let back = Board::load(d.path(), "Dev/placas/placa.pcb.json").unwrap();
        assert_eq!(back.width, 40.0);
        assert!(d.path().join("Dev/placas/placa.svg").is_file());
        assert!(d.path().join("Dev/placas/placa.gbr").is_file());
    }

    #[test]
    fn a_placa_sai_em_svg_e_gerber() {
        let mut b = Board::new("teste", 80.0, 60.0);
        b.pads.push(Pad { x: 10.0, y: 10.0, w: 2.0, h: 2.0, label: "R1".into() });
        b.pads.push(Pad { x: 20.0, y: 10.0, w: 1.5, h: 3.0, label: "".into() });
        b.traces.push(Trace { points: vec![(10.0, 10.0), (20.0, 10.0)], width: 0.3 });
        let svg = b.to_svg();
        assert!(svg.contains("viewBox=\"0 0 80 60\""), "{svg}");
        assert!(svg.contains("R1"));
        assert!(svg.contains("<polyline"));
        let g = b.to_gerber();
        assert!(g.contains("%MOMM*%"));
        assert!(g.contains("D03*"), "{g}");
        assert!(g.contains("D01*"), "{g}");
        assert!(g.contains("M02*"));
    }
}
