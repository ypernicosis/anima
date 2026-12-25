//! Derives a linear circuit from a schematic for the `dev`/`spice` solver.
//!
//! The schematic is electrical (wires, labels, pins); the solver in `dev.rs`
//! works on a numbered node graph. This bridge maps nets to dense nodes
//! (node 0 = ground), parses component values with friendly engineering
//! suffixes and reports what the linear DC/transient solver cannot handle.

use super::*;
use crate::dev::{Circuit, Part};
use std::collections::{HashMap, HashSet};

/// Parses a component value with engineering suffixes.
///
/// Unlike SPICE (`M` = milli), the animation/studio convention is friendly:
/// uppercase `M` (and `Meg`/`meg`) means mega, lowercase `m` means milli:
/// `k`/`K` = 1e3, `M`/`Meg`/`meg` = 1e6, `m` = 1e-3, `u`/`µ`/`μ` = 1e-6,
/// `n` = 1e-9, `p` = 1e-12. Units (`V`, `A`, `H`, `F`, `R`, `Ω`, `ohm`,
/// `ohms`) are accepted and ignored; empty or malformed input returns `None`.
/// The function only parses: callers validate positivity for R/L/C.
pub fn parse_eng(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let bytes = t.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut digits = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits = true;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let save = i;
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > start {
            i = j;
        } else {
            i = save;
        }
    }
    let num: f64 = t[..i].parse().ok()?;
    if !num.is_finite() {
        return None;
    }
    let rest = t[i..].trim();
    if rest.is_empty() {
        return Some(num);
    }
    let lower = rest.to_ascii_lowercase();
    let (mult, unit) = if lower.starts_with("meg") {
        (1e6, &rest[3..])
    } else if let Some(u) = rest.strip_prefix('k').or_else(|| rest.strip_prefix('K')) {
        (1e3, u)
    } else if let Some(u) = rest.strip_prefix('M') {
        (1e6, u)
    } else if let Some(u) = rest.strip_prefix('m') {
        (1e-3, u)
    } else if let Some(u) = rest
        .strip_prefix('u')
        .or_else(|| rest.strip_prefix('µ'))
        .or_else(|| rest.strip_prefix('μ'))
    {
        (1e-6, u)
    } else if let Some(u) = rest.strip_prefix('n') {
        (1e-9, u)
    } else if let Some(u) = rest.strip_prefix('p') {
        (1e-12, u)
    } else {
        (1.0, rest)
    };
    let unit_lower = unit.to_ascii_lowercase();
    let unit_ok = unit.is_empty()
        || unit == "Ω"
        || unit == "Ω"
        || matches!(
            unit_lower.as_str(),
            "v" | "a" | "h" | "f" | "r" | "ohm" | "ohms"
        );
    if !unit_ok {
        return None;
    }
    let v = num * mult;
    v.is_finite().then_some(v)
}

/// A component that was left out of the derived circuit.
#[derive(Clone, Debug, Default)]
pub struct Unsupported {
    pub reference: String,
    pub value: String,
    pub symbol: String,
    pub reason: String,
}

/// The circuit derived from a schematic plus diagnostics for the UI.
#[derive(Clone, Debug, Default)]
pub struct Derived {
    pub circuit: Circuit,
    pub supported: Vec<String>,
    pub unsupported: Vec<Unsupported>,
    pub warnings: Vec<String>,
    /// Node index → display name; node 0 is "GND".
    pub node_names: Vec<String>,
}

impl Derived {
    pub fn node_label(&self, n: usize) -> &str {
        self.node_names.get(n).map(String::as_str).unwrap_or("?")
    }
}

fn is_ground_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_uppercase().as_str(),
        "GND" | "0" | "TERRA" | "VSS" | "GNDA" | "GNDD" | "AGND" | "DGND"
    )
}

/// Converts a schematic into a solver circuit, collecting diagnostics.
pub fn derive_circuit(s: &Schematic) -> Derived {
    let mut d = Derived::default();
    let netlist = s.netlist();
    let pin_nets = s.pin_nets();

    let ground_refs: HashSet<&str> = s
        .comps
        .iter()
        .filter(|c| matches!(c.symbol, Symbol::Ground))
        .map(|c| c.reference.as_str())
        .collect();

    let mut ground_nets: HashSet<String> = HashSet::new();
    for net in &netlist.nets {
        let by_name = is_ground_name(&net.name);
        let by_symbol = net
            .pins
            .iter()
            .any(|(r, _)| ground_refs.contains(r.as_str()));
        if by_name || by_symbol {
            ground_nets.insert(net.name.clone());
        }
    }
    let has_ground = !ground_nets.is_empty();
    if !has_ground {
        d.warnings
            .push("sem terra (GND): ponha um símbolo terra ou rótulo GND".into());
    }

    let mut net_node: HashMap<String, usize> = HashMap::new();
    d.node_names.push("GND".into());
    for net in &netlist.nets {
        if ground_nets.contains(&net.name) {
            net_node.insert(net.name.clone(), 0);
        } else {
            let id = d.node_names.len();
            net_node.insert(net.name.clone(), id);
            d.node_names.push(net.name.clone());
        }
    }
    d.circuit.nodes = d.node_names.len();

    for c in &s.comps {
        if matches!(c.symbol, Symbol::Ground) {
            continue;
        }
        match c.symbol {
            Symbol::Resistor | Symbol::Capacitor | Symbol::Inductor | Symbol::Source => {}
            _ => {
                d.unsupported.push(Unsupported {
                    reference: c.reference.clone(),
                    value: c.value.clone(),
                    symbol: c.symbol.label().into(),
                    reason: "não suportado pelo simulador linear".into(),
                });
                continue;
            }
        }

        let pin_net = |pin: u8| -> Option<&str> {
            pin_nets
                .get(&(c.reference.clone(), pin))
                .map(String::as_str)
                .filter(|n| !n.is_empty())
        };
        let (Some(n1), Some(n2)) = (pin_net(1), pin_net(2)) else {
            d.warnings.push(format!(
                "{}: pino sem conexão — componente ignorado",
                c.reference
            ));
            d.unsupported.push(Unsupported {
                reference: c.reference.clone(),
                value: c.value.clone(),
                symbol: c.symbol.label().into(),
                reason: "pino sem conexão".into(),
            });
            continue;
        };
        let (Some(&a), Some(&b)) = (net_node.get(n1), net_node.get(n2)) else {
            d.warnings.push(format!(
                "{}: pino sem conexão — componente ignorado",
                c.reference
            ));
            d.unsupported.push(Unsupported {
                reference: c.reference.clone(),
                value: c.value.clone(),
                symbol: c.symbol.label().into(),
                reason: "pino sem conexão".into(),
            });
            continue;
        };

        let parsed = parse_eng(&c.value);
        let valid = match c.symbol {
            Symbol::Source => parsed.is_some(),
            _ => parsed.is_some_and(|v| v.is_finite() && v > 0.0),
        };
        if !valid {
            d.warnings
                .push(format!("{}: valor inválido «{}»", c.reference, c.value));
            d.unsupported.push(Unsupported {
                reference: c.reference.clone(),
                value: c.value.clone(),
                symbol: c.symbol.label().into(),
                reason: format!("valor inválido: «{}»", c.value),
            });
            continue;
        }
        let v = parsed.unwrap();
        let part = match c.symbol {
            Symbol::Resistor => Part::Resistor { a, b, ohms: v },
            Symbol::Capacitor => Part::Capacitor { a, b, farads: v },
            Symbol::Inductor => Part::Indutor { a, b, henrys: v },
            Symbol::Source => Part::Fonte { a, b, volts: v },
            _ => unreachable!(),
        };
        d.circuit.parts.push(part);
        d.supported.push(c.reference.clone());
    }

    if d.circuit.parts.is_empty() {
        d.warnings
            .push("nenhum componente simulado pelo simulador linear".into());
    }

    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spice::{simulate, Analysis, AnalysisResult};

    fn approx(got: f64, want: f64) {
        assert!(
            (got - want).abs() <= want.abs() * 1e-9 + 1e-18,
            "got {got:e}, want {want:e}"
        );
    }

    fn pin_xy(s: &Schematic, comp: usize, pin: u8) -> (f32, f32) {
        let p = s.comps[comp]
            .pins()
            .into_iter()
            .find(|(n, _, _)| *n == pin)
            .unwrap();
        (p.1, p.2)
    }

    fn connect(s: &mut Schematic, (ci, pi): (usize, u8), (cj, pj): (usize, u8)) {
        let a = pin_xy(s, ci, pi);
        let b = pin_xy(s, cj, pj);
        s.wires.push(Wire { a, b });
    }

    #[test]
    fn parse_eng_sufixos_de_engenharia() {
        let cases: &[(&str, f64)] = &[
            ("1k", 1e3),
            ("2.2k", 2.2e3),
            ("10kΩ", 1e4),
            ("100n", 1e-7),
            ("4.7u", 4.7e-6),
            ("10u", 1e-5),
            ("1m", 1e-3),
            ("1M", 1e6),
            ("1meg", 1e6),
            ("1Meg", 1e6),
            ("5V", 5.0),
            ("1000", 1000.0),
            ("1e-6", 1e-6),
            ("4.7µF", 4.7e-6),
            ("4.7μF", 4.7e-6),
            ("10ohm", 10.0),
            ("10ohms", 10.0),
            ("1kR", 1e3),
            ("1MΩ", 1e6),
            ("10mH", 0.01),
            ("1F", 1.0),
            ("3.3K", 3.3e3),
            ("2.2M", 2.2e6),
            ("10p", 1e-11),
        ];
        for (text, want) in cases {
            let got = parse_eng(text).unwrap_or_else(|| panic!("não parseou {text}"));
            approx(got, *want);
        }
        assert_eq!(parse_eng("lixo"), None);
        assert_eq!(parse_eng(""), None);
        assert_eq!(parse_eng("   "), None);
        assert_eq!(parse_eng("10xyz"), None);
        assert_eq!(parse_eng("abc"), None);
        assert_eq!(parse_eng("1k2"), None);
        assert_eq!(parse_eng("1e"), None);
    }

    #[test]
    fn demo_deriva_o_divisor_e_resolve_9v_e_6v() {
        let s = Schematic::add_demo();
        let d = derive_circuit(&s);
        assert_eq!(d.circuit.nodes, 3);
        assert_eq!(d.circuit.parts.len(), 3);
        assert_eq!(d.supported, vec!["V1", "R1", "R2"]);
        assert!(d.unsupported.is_empty(), "{:?}", d.unsupported);
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        assert_eq!(d.node_label(0), "GND");
        assert_eq!(d.node_label(1), "Net-1");
        assert_eq!(d.node_label(2), "Net-2");
        assert_eq!(d.node_label(99), "?");

        match &d.circuit.parts[0] {
            Part::Fonte { a, b, volts } => {
                assert_eq!((*a, *b), (1, 0));
                approx(*volts, 9.0);
            }
            other => panic!("esperava fonte, veio {other:?}"),
        }
        match &d.circuit.parts[1] {
            Part::Resistor { a, b, ohms } => {
                assert_eq!((*a, *b), (1, 2));
                approx(*ohms, 1000.0);
            }
            other => panic!("esperava resistor, veio {other:?}"),
        }
        match &d.circuit.parts[2] {
            Part::Resistor { a, b, ohms } => {
                assert_eq!((*a, *b), (2, 0));
                approx(*ohms, 2000.0);
            }
            other => panic!("esperava resistor, veio {other:?}"),
        }

        let sol = crate::dev::solve(&d.circuit).unwrap();
        assert!((sol.volts[1] - 9.0).abs() < 1e-6, "{:?}", sol.volts);
        assert!((sol.volts[2] - 6.0).abs() < 1e-6, "{:?}", sol.volts);

        match simulate(&d.circuit, &Analysis::Dc).unwrap() {
            AnalysisResult::Dc(sol) => {
                assert!((sol.volts[1] - 9.0).abs() < 1e-6);
                assert!((sol.volts[2] - 6.0).abs() < 1e-6);
            }
            _ => panic!("esperava análise DC"),
        }
    }

    #[test]
    fn diodo_em_serie_e_ignorado_mas_os_lineares_ficam() {
        let mut s = Schematic::default();
        let v = s.add(Symbol::Source, 0.0, 0.0);
        s.comps[v].value = "5V".into();
        let dio = s.add(Symbol::Diode, 20.0, 0.0);
        s.comps[dio].value = "1N4148".into();
        let r = s.add(Symbol::Resistor, 40.0, 0.0);
        s.comps[r].value = "1k".into();

        connect(&mut s, (v, 1), (dio, 1));
        connect(&mut s, (dio, 2), (r, 1));
        connect(&mut s, (r, 2), (v, 2));
        let gnd_pt = pin_xy(&s, v, 2);
        s.labels.push(Label {
            text: "GND".into(),
            x: gnd_pt.0,
            y: gnd_pt.1,
        });

        let d = derive_circuit(&s);
        assert_eq!(d.supported, vec!["V1", "R1"]);
        assert_eq!(d.circuit.parts.len(), 2);
        let u = d
            .unsupported
            .iter()
            .find(|u| u.reference == "D1")
            .unwrap_or_else(|| panic!("D1 deveria estar em unsupported: {:?}", d.unsupported));
        assert_eq!(u.value, "1N4148");
        assert_eq!(u.reason, "não suportado pelo simulador linear");
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    }

    #[test]
    fn valor_invalido_em_r2_gera_unsupported_e_warning() {
        let mut s = Schematic::add_demo();
        for c in &mut s.comps {
            if c.reference == "R2" {
                c.value = "abc".into();
            }
        }
        let d = derive_circuit(&s);
        assert_eq!(d.supported, vec!["V1", "R1"]);
        let u = d
            .unsupported
            .iter()
            .find(|u| u.reference == "R2")
            .unwrap_or_else(|| panic!("R2 deveria estar em unsupported: {:?}", d.unsupported));
        assert!(u.reason.contains("valor inválido"), "{}", u.reason);
        assert!(u.reason.contains("abc"), "{}", u.reason);
        assert!(
            d.warnings.iter().any(|w| w.contains("R2")),
            "{:?}",
            d.warnings
        );

        // zero/negativo também é inválido para resistores
        let mut s = Schematic::add_demo();
        for c in &mut s.comps {
            if c.reference == "R1" {
                c.value = "0".into();
            }
            if c.reference == "R2" {
                c.value = "-1k".into();
            }
        }
        let d = derive_circuit(&s);
        assert_eq!(d.supported, vec!["V1"]);
        assert_eq!(d.unsupported.len(), 2);
    }

    #[test]
    fn pino_sem_conexao_gera_unsupported_e_warning() {
        let mut s = Schematic::default();
        let v = s.add(Symbol::Source, 0.0, 0.0);
        s.comps[v].value = "5V".into();
        // um rótulo vazio deixa o pino sem nome de rede
        let p2 = pin_xy(&s, v, 2);
        s.labels.push(Label {
            text: String::new(),
            x: p2.0,
            y: p2.1,
        });
        let d = derive_circuit(&s);
        assert!(d.circuit.parts.is_empty(), "{:?}", d.circuit.parts);
        assert_eq!(d.supported.len(), 0);
        let u = d
            .unsupported
            .iter()
            .find(|u| u.reference == "V1")
            .unwrap_or_else(|| panic!("V1 deveria estar em unsupported: {:?}", d.unsupported));
        assert_eq!(u.reason, "pino sem conexão");
        assert!(
            d.warnings.iter().any(|w| w.contains("pino sem conexão")),
            "{:?}",
            d.warnings
        );
        assert!(
            d.warnings
                .iter()
                .any(|w| w.contains("nenhum componente simulado")),
            "{:?}",
            d.warnings
        );
    }

    #[test]
    fn sem_terra_avisa_e_deixa_no_zero_isolado() {
        let mut s = Schematic::add_demo();
        s.comps.retain(|c| !matches!(c.symbol, Symbol::Ground));
        s.labels.clear();
        let d = derive_circuit(&s);
        assert!(
            d.warnings
                .iter()
                .any(|w| w.contains("sem terra") && w.contains("GND")),
            "{:?}",
            d.warnings
        );
        assert_eq!(d.supported, vec!["V1", "R1", "R2"]);
        // nó 0 isolado + as 3 redes do divisor (sem terra, todas contam)
        assert_eq!(d.circuit.nodes, 4);
        assert_eq!(d.node_label(0), "GND");
        assert_eq!(d.node_names.len(), 4);
        assert!(d.circuit.parts.iter().all(|p| {
            let (a, b) = p.nodes();
            a > 0 && b > 0
        }));
    }

    #[test]
    fn terra_por_simbolo_sem_fio_e_por_rotulo_viram_no_zero() {
        let mut s = Schematic::add_demo();
        // remove o símbolo de terra ligado: resta o rótulo GND na rede
        s.comps.retain(|c| !matches!(c.symbol, Symbol::Ground));
        // símbolo de terra isolado, sem fio nenhum
        let g2 = s.add(Symbol::Ground, 200.0, 200.0);
        assert!(s.comps[g2].pins().len() == 1);

        let d = derive_circuit(&s);
        assert_eq!(d.supported, vec!["V1", "R1", "R2"]);
        assert!(d.unsupported.is_empty());
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        // GND (rótulo) e a rede do terra flutuante são ambos nó 0
        assert_eq!(d.circuit.nodes, 3);
        assert_eq!(d.node_label(0), "GND");
        assert_eq!(d.node_names.iter().filter(|n| *n == "GND").count(), 1);
        match &d.circuit.parts[0] {
            Part::Fonte { a, b, volts } => {
                assert_eq!((*a, *b), (1, 0));
                approx(*volts, 9.0);
            }
            other => panic!("esperava fonte, veio {other:?}"),
        }
        match &d.circuit.parts[2] {
            Part::Resistor { a, b, .. } => assert_eq!((*a, *b), (2, 0)),
            other => panic!("esperava resistor, veio {other:?}"),
        }

        // alias " terra " com espaços e minúsculas também é terra
        let mut s2 = Schematic::default();
        let v = s2.add(Symbol::Source, 0.0, 0.0);
        s2.comps[v].value = "5V".into();
        let r = s2.add(Symbol::Resistor, 30.0, 0.0);
        s2.comps[r].value = "1k".into();
        connect(&mut s2, (v, 1), (r, 1));
        connect(&mut s2, (v, 2), (r, 2));
        let p = pin_xy(&s2, v, 2);
        s2.labels.push(Label {
            text: " terra ".into(),
            x: p.0,
            y: p.1,
        });
        let d2 = derive_circuit(&s2);
        assert!(d2.warnings.is_empty(), "{:?}", d2.warnings);
        assert_eq!(d2.circuit.nodes, 2);
        match &d2.circuit.parts[0] {
            Part::Fonte { b, .. } => assert_eq!(*b, 0),
            other => panic!("esperava fonte, veio {other:?}"),
        }
    }
}
