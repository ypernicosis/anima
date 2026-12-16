//! SPICE netlist export/parser and analysis runner for the small dev circuit
//! solver in `dev.rs`. Pure Rust, no external simulator: it reads a useful
//! subset (R, C, L, V, I, E, G, `.tran`, `.dc`) and writes the same subset.

use crate::dev::{
    solve, sweep, transient, Circuit, Part, Solution, SweepResult, TransientOptions,
    TransientResult,
};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Analysis command parsed from a netlist (`.tran`, `.dc`).
#[derive(Clone, Debug, PartialEq)]
pub enum Directive {
    Tran {
        dt: f64,
        steps: usize,
    },
    Dc {
        source: String,
        from: f64,
        to: f64,
        step: f64,
    },
}

/// A parsed netlist: title, circuit and analysis directives.
#[derive(Clone, Debug, Default)]
pub struct ParsedNetlist {
    pub title: String,
    pub circuit: Circuit,
    pub directives: Vec<Directive>,
}

/// One analysis to run on a circuit.
#[derive(Clone, Debug, PartialEq)]
pub enum Analysis {
    Dc,
    Tran(TransientOptions),
    Sweep {
        part: usize,
        from: f64,
        to: f64,
        step: f64,
    },
}

/// Result of an analysis.
#[derive(Clone, Debug)]
pub enum AnalysisResult {
    Dc(Solution),
    Tran(TransientResult),
    Sweep(SweepResult),
}

/// Runs the chosen analysis on the circuit.
pub fn simulate(circuit: &Circuit, analysis: &Analysis) -> Result<AnalysisResult, String> {
    match analysis {
        Analysis::Dc => solve(circuit).map(AnalysisResult::Dc),
        Analysis::Tran(opts) => transient(circuit, opts).map(AnalysisResult::Tran),
        Analysis::Sweep {
            part,
            from,
            to,
            step,
        } => sweep(circuit, *part, *from, *to, *step).map(AnalysisResult::Sweep),
    }
}

/// The SPICE designators of every part, in order: R1, R2, V1, E1...
pub fn part_names(c: &Circuit) -> Vec<String> {
    let mut counts = [0usize; 7];
    let mut names = Vec::with_capacity(c.parts.len());
    for p in &c.parts {
        let slot = match p {
            Part::Resistor { .. } => 0,
            Part::Fonte { .. } => 1,
            Part::Corrente { .. } => 2,
            Part::Capacitor { .. } => 3,
            Part::Indutor { .. } => 4,
            Part::FonteControlada { .. } => 5,
            Part::FonteCorrenteControlada { .. } => 6,
        };
        counts[slot] += 1;
        names.push(format!("{}{}", p.spice_prefix(), counts[slot]));
    }
    names
}

/// Index of an independent voltage source by designator (e.g. "V1").
pub fn source_index(c: &Circuit, source: &str) -> Option<usize> {
    part_names(c)
        .iter()
        .position(|n| n.eq_ignore_ascii_case(source))
        .filter(|i| matches!(c.parts.get(*i), Some(Part::Fonte { .. })))
}

fn num_str(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if (1e-9..1e12).contains(&a) {
        let s = format!("{v:.12}");
        let t = s.trim_end_matches('0').trim_end_matches('.');
        if t.is_empty() || t == "-0" {
            "0".into()
        } else {
            t.to_string()
        }
    } else {
        format!("{v:e}")
    }
}

/// Exports the circuit as a SPICE netlist.
pub fn export_netlist(c: &Circuit, title: &str) -> String {
    export_netlist_with(c, title, &[])
}

/// Exports the circuit as a SPICE netlist, appending the directives.
pub fn export_netlist_with(c: &Circuit, title: &str, directives: &[Directive]) -> String {
    let mut out = String::new();
    let title = title.trim();
    let title = if title.is_empty() {
        "techne circuit"
    } else {
        title
    };
    let _ = writeln!(out, "* {title}");
    let names = part_names(c);
    for (name, p) in names.iter().zip(&c.parts) {
        let (a, b) = p.nodes();
        match p {
            Part::Resistor { ohms, .. } => {
                let _ = writeln!(out, "{name} {a} {b} {}", num_str(*ohms));
            }
            Part::Fonte { volts, .. } => {
                let _ = writeln!(out, "{name} {a} {b} {}", num_str(*volts));
            }
            Part::Corrente { amps, .. } => {
                let _ = writeln!(out, "{name} {a} {b} {}", num_str(*amps));
            }
            Part::Capacitor { farads, .. } => {
                let _ = writeln!(out, "{name} {a} {b} {}", num_str(*farads));
            }
            Part::Indutor { henrys, .. } => {
                let _ = writeln!(out, "{name} {a} {b} {}", num_str(*henrys));
            }
            Part::FonteControlada {
                volts_per_volt,
                ca,
                cb,
                ..
            } => {
                let _ = writeln!(out, "{name} {a} {b} {ca} {cb} {}", num_str(*volts_per_volt));
            }
            Part::FonteCorrenteControlada {
                siemens, ca, cb, ..
            } => {
                let _ = writeln!(out, "{name} {a} {b} {ca} {cb} {}", num_str(*siemens));
            }
        }
    }
    for d in directives {
        match d {
            Directive::Tran { dt, steps } => {
                let _ = writeln!(
                    out,
                    ".tran {} {}",
                    num_str(*dt),
                    num_str(dt * *steps as f64)
                );
            }
            Directive::Dc {
                source,
                from,
                to,
                step,
            } => {
                let _ = writeln!(
                    out,
                    ".dc {source} {} {} {}",
                    num_str(*from),
                    num_str(*to),
                    num_str(*step)
                );
            }
        }
    }
    out.push_str(".end\n");
    out
}

/// Parses an engineering value with SI suffix: 1k, 4.7k, 100n, 2.2u, 1meg,
/// 10m, 5p, 1f, 3.3g, 1t, 10mil, and plain numbers with exponent.
pub fn parse_eng(text: &str) -> Result<f64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("valor vazio".into());
    }
    if let Ok(v) = t.parse::<f64>() {
        if v.is_finite() {
            return Ok(v);
        }
    }
    let lower = t.to_ascii_lowercase();
    let bytes = lower.as_bytes();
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
        return Err(format!("valor inválido: {text}"));
    }
    if i < bytes.len() && bytes[i] == b'e' {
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
    let num: f64 = lower[..i]
        .parse()
        .map_err(|_| format!("valor inválido: {text}"))?;
    let rest = &lower[i..];
    if rest.is_empty() {
        return Ok(num);
    }
    let mult = if rest.starts_with("meg") {
        1e6
    } else if rest.starts_with("mil") {
        25.4e-6
    } else if rest.starts_with('µ') {
        1e-6
    } else {
        match rest.as_bytes()[0] {
            b'f' => 1e-15,
            b'p' => 1e-12,
            b'n' => 1e-9,
            b'u' => 1e-6,
            b'm' => 1e-3,
            b'k' => 1e3,
            b'g' => 1e9,
            b't' => 1e12,
            _ => return Err(format!("sufixo desconhecido em {text}")),
        }
    };
    Ok(num * mult)
}

const NAMED_BASE: usize = 1_000_000;

fn parse_node(tok: &str, line: usize, names: &mut HashMap<String, usize>) -> Result<usize, String> {
    let t = tok.trim();
    if t.eq_ignore_ascii_case("gnd") || t.eq_ignore_ascii_case("gnd!") || t == "0" {
        return Ok(0);
    }
    if let Ok(n) = t.parse::<usize>() {
        return Ok(n);
    }
    // named nodes: letters, digits, _ - . + ; assigned after the numeric ones
    if !t.chars().next().is_some_and(|c| c.is_alphabetic())
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
    {
        return Err(format!("linha {line}: nó inválido '{tok}'"));
    }
    let key = t.to_ascii_lowercase();
    let id = match names.get(&key) {
        Some(&id) => id,
        None => {
            let id = names.len();
            names.insert(key, id);
            id
        }
    };
    Ok(NAMED_BASE + id)
}

fn parse_value(tok: &str, line: usize) -> Result<f64, String> {
    parse_eng(tok).map_err(|e| format!("linha {line}: {e}"))
}

fn supported_letter(c: char) -> bool {
    matches!(
        c.to_ascii_uppercase(),
        'R' | 'C' | 'L' | 'V' | 'I' | 'E' | 'G'
    )
}

fn first_token(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

/// Parses a SPICE netlist subset into a circuit and its directives.
///
/// A leading comment line `* title` is taken as the title. A first line that
/// does not look like an element or directive is also taken as the title
/// (standard SPICE). Supported elements: R, C, L, V, I, E (VCVS), G (VCCS).
pub fn parse_netlist(text: &str) -> Result<ParsedNetlist, String> {
    let mut lines = text.lines().enumerate().peekable();
    let mut out = ParsedNetlist::default();
    // skip leading blank lines
    while matches!(lines.peek(), Some((_, l)) if l.trim().is_empty()) {
        lines.next();
    }
    let mut first_skipped = false;
    let mut circuit = Circuit {
        nodes: 2,
        parts: Vec::new(),
    };
    let mut max_node = 0usize;
    let mut names: HashMap<String, usize> = HashMap::new();
    while let Some((idx, raw)) = lines.next() {
        let line_no = idx + 1;
        // strip inline comments starting with ';'
        let raw = raw.split(';').next().unwrap_or("");
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('*') {
            if out.title.is_empty() {
                out.title = rest.trim().to_string();
            }
            first_skipped = true;
            continue;
        }
        if !first_skipped {
            first_skipped = true;
            let ft = first_token(line);
            let looks_element = ft.len() >= 2
                && supported_letter(ft.chars().next().unwrap_or(' '))
                && line.split_whitespace().count() >= 3;
            if !line.starts_with('.') && !looks_element {
                out.title = line.to_string();
                continue;
            }
            if out.title.is_empty() {
                out.title = "netlist".into();
            }
        }
        if line.starts_with('.') {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let cmd = toks[0].to_ascii_lowercase();
            match cmd.as_str() {
                ".end" => break,
                ".tran" => {
                    if toks.len() < 3 {
                        return Err(format!(
                            "linha {line_no}: .tran precisa de passo e tempo final"
                        ));
                    }
                    let dt = parse_value(toks[1], line_no)?;
                    let total = parse_value(toks[2], line_no)?;
                    if dt <= 0.0 || total <= 0.0 {
                        return Err(format!(
                            "linha {line_no}: .tran com passo ou tempo inválido"
                        ));
                    }
                    let steps = ((total / dt).round() as usize).max(1);
                    out.directives.push(Directive::Tran { dt, steps });
                }
                ".dc" => {
                    if toks.len() < 5 {
                        return Err(format!(
                            "linha {line_no}: .dc precisa de fonte, início, fim e passo"
                        ));
                    }
                    let from = parse_value(toks[2], line_no)?;
                    let to = parse_value(toks[3], line_no)?;
                    let step = parse_value(toks[4], line_no)?;
                    if step <= 0.0 || from > to {
                        return Err(format!("linha {line_no}: .dc com faixa inválida"));
                    }
                    out.directives.push(Directive::Dc {
                        source: toks[1].to_string(),
                        from,
                        to,
                        step,
                    });
                }
                ".model" | ".op" | ".options" | ".option" | ".print" | ".plot" | ".probe"
                | ".save" | ".temp" | ".ic" | ".nodeset" | ".title" => {}
                ".subckt" | ".ends" | ".include" | ".lib" => {
                    return Err(format!(
                        "linha {line_no}: comando {} não suportado",
                        toks[0]
                    ));
                }
                _ => {
                    return Err(format!(
                        "linha {line_no}: comando {} não suportado",
                        toks[0]
                    ))
                }
            }
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 4 {
            return Err(format!("linha {line_no}: componente com poucos campos"));
        }
        let name = toks[0];
        let letter = name.chars().next().unwrap_or(' ').to_ascii_uppercase();
        let a = parse_node(toks[1], line_no, &mut names)?;
        let b = parse_node(toks[2], line_no, &mut names)?;
        if a < NAMED_BASE {
            max_node = max_node.max(a);
        }
        if b < NAMED_BASE {
            max_node = max_node.max(b);
        }
        let part = match letter {
            'R' => Part::Resistor {
                a,
                b,
                ohms: parse_value(toks[3], line_no)?,
            },
            'C' => Part::Capacitor {
                a,
                b,
                farads: parse_value(toks[3], line_no)?,
            },
            'L' => Part::Indutor {
                a,
                b,
                henrys: parse_value(toks[3], line_no)?,
            },
            'V' | 'I' => {
                // optional "DC" keyword; waveforms are not supported
                let mut vi = 3;
                if toks[vi].eq_ignore_ascii_case("dc") {
                    vi += 1;
                }
                let Some(tok) = toks.get(vi) else {
                    return Err(format!("linha {line_no}: {} sem valor", name));
                };
                let low = tok.to_ascii_lowercase();
                if ["pulse", "sin", "sine", "pwl", "exp", "sffm", "ac"]
                    .iter()
                    .any(|w| low == *w || low.starts_with(&format!("{w}(")))
                {
                    return Err(format!(
                        "linha {line_no}: forma de onda '{tok}' não suportada"
                    ));
                }
                let value = parse_value(tok, line_no)?;
                if letter == 'V' {
                    Part::Fonte { a, b, volts: value }
                } else {
                    Part::Corrente { a, b, amps: value }
                }
            }
            'E' | 'G' => {
                if toks.len() < 6 {
                    return Err(format!(
                        "linha {line_no}: fonte controlada precisa de 4 nós e ganho"
                    ));
                }
                let ca = parse_node(toks[3], line_no, &mut names)?;
                let cb = parse_node(toks[4], line_no, &mut names)?;
                if ca < NAMED_BASE {
                    max_node = max_node.max(ca);
                }
                if cb < NAMED_BASE {
                    max_node = max_node.max(cb);
                }
                let gain = parse_value(toks[5], line_no)?;
                if letter == 'E' {
                    Part::FonteControlada {
                        a,
                        b,
                        volts_per_volt: gain,
                        ca,
                        cb,
                    }
                } else {
                    Part::FonteCorrenteControlada {
                        a,
                        b,
                        siemens: gain,
                        ca,
                        cb,
                    }
                }
            }
            _ => {
                return Err(format!(
                    "linha {line_no}: componente {} não suportado pelo simulador",
                    name
                ));
            }
        };
        circuit.parts.push(part);
    }
    if circuit.parts.is_empty() {
        return Err("netlist sem componentes".into());
    }
    // named nodes get the numbers right after the highest numeric node
    let base = max_node;
    let remap = |v: usize| {
        if v >= NAMED_BASE {
            base + 1 + (v - NAMED_BASE)
        } else {
            v
        }
    };
    for p in &mut circuit.parts {
        let (a, b) = p.nodes();
        p.set_nodes(remap(a), remap(b));
        if let Some((ca, cb)) = p.control() {
            p.set_control(remap(ca), remap(cb));
        }
    }
    let max_final = if names.is_empty() {
        base.max(1)
    } else {
        base + names.len()
    };
    circuit.nodes = (max_final + 1).max(2);
    out.circuit = circuit;
    if out.title.is_empty() {
        out.title = "netlist".into();
    }
    Ok(out)
}

/// Parses a netlist and runs its first directive (`.tran` or `.dc`), or the
/// DC operating point when it has none.
pub fn run_parsed(parsed: &ParsedNetlist) -> Result<AnalysisResult, String> {
    let Some(d) = parsed.directives.first() else {
        return simulate(&parsed.circuit, &Analysis::Dc);
    };
    match d {
        Directive::Tran { dt, steps } => simulate(
            &parsed.circuit,
            &Analysis::Tran(TransientOptions {
                dt: *dt,
                steps: *steps,
            }),
        ),
        Directive::Dc {
            source,
            from,
            to,
            step,
        } => {
            let part = source_index(&parsed.circuit, source)
                .ok_or_else(|| format!("fonte '{source}' não encontrada para a varredura .dc"))?;
            simulate(
                &parsed.circuit,
                &Analysis::Sweep {
                    part,
                    from: *from,
                    to: *to,
                    step: *step,
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev::{Part, TransientOptions};

    #[test]
    fn valores_de_engenharia_e_sufixos() {
        assert_eq!(parse_eng("1000").unwrap(), 1000.0);
        assert!((parse_eng("1k").unwrap() - 1000.0).abs() < 1e-12);
        assert!((parse_eng("4.7k").unwrap() - 4700.0).abs() < 1e-9);
        assert!((parse_eng("100n").unwrap() - 1e-7).abs() < 1e-15);
        assert!((parse_eng("2.2u").unwrap() - 2.2e-6).abs() < 1e-15);
        assert!((parse_eng("10m").unwrap() - 0.01).abs() < 1e-12);
        assert!((parse_eng("1meg").unwrap() - 1e6).abs() < 1e-6);
        assert!((parse_eng("10mil").unwrap() - 0.000254).abs() < 1e-12);
        assert!((parse_eng("3.3g").unwrap() - 3.3e9).abs() < 1e-3);
        assert!((parse_eng("1e-6").unwrap() - 1e-6).abs() < 1e-15);
        assert!((parse_eng("-2.5").unwrap() + 2.5).abs() < 1e-12);
        assert!(parse_eng("abc").is_err());
        assert!(parse_eng("10xyz").is_err());
        assert!(parse_eng("").is_err());
    }

    #[test]
    fn fonte_de_corrente_e_lei_de_ohm() {
        let c = Circuit {
            nodes: 2,
            parts: vec![
                Part::Corrente {
                    a: 0,
                    b: 1,
                    amps: 0.01,
                },
                Part::Resistor {
                    a: 1,
                    b: 0,
                    ohms: 1000.0,
                },
            ],
        };
        let s = solve(&c).unwrap();
        assert!((s.volts[1] - 10.0).abs() < 1e-9, "{:?}", s.volts);
        assert!((s.amps[0] - 0.01).abs() < 1e-12);
        // a corrente sai de a=0 e entra em b=1: a fonte entrega 0,1 W
        assert!((s.watts[0] + 0.1).abs() < 1e-9, "{:?}", s.watts);
        assert!((s.watts[1] - 0.1).abs() < 1e-9);
    }

    #[test]
    fn fonte_controlada_de_tensao_vcvs() {
        // V(1)=2 V; VCVS com ganho 3 entre o nó 2 e o terra: V2 = 6 V
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 2.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 0,
                    ohms: 1000.0,
                },
                Part::FonteControlada {
                    a: 2,
                    b: 0,
                    volts_per_volt: 3.0,
                    ca: 1,
                    cb: 0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 1000.0,
                },
            ],
        };
        let s = solve(&c).unwrap();
        assert!((s.volts[1] - 2.0).abs() < 1e-9);
        assert!((s.volts[2] - 6.0).abs() < 1e-9, "{:?}", s.volts);
        assert!(
            (s.amps[2] + 0.006).abs() < 1e-9,
            "a VCVS entrega 6 mA: {:?}",
            s.amps
        );
        assert!((s.watts[2] + 0.036).abs() < 1e-9);

        // malha com duas fontes: V1=10 V, VCVS=2*V1 em série com R
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 10.0,
                },
                Part::FonteControlada {
                    a: 2,
                    b: 1,
                    volts_per_volt: 0.5,
                    ca: 1,
                    cb: 0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 500.0,
                },
            ],
        };
        let s = solve(&c).unwrap();
        // V2 = V1 + 0.5*V1 = 15 V
        assert!((s.volts[2] - 15.0).abs() < 1e-9, "{:?}", s.volts);
        assert!((s.amps[2] - 0.03).abs() < 1e-9);
    }

    #[test]
    fn fonte_controlada_de_corrente_vccs() {
        // V1=2 V; G=1 mS tira 2 mA do nó 2 (que só tem R=1k para o terra): V2=-2 V
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 2.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 0,
                    ohms: 1000.0,
                },
                Part::FonteCorrenteControlada {
                    a: 2,
                    b: 0,
                    siemens: 0.001,
                    ca: 1,
                    cb: 0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 1000.0,
                },
            ],
        };
        let s = solve(&c).unwrap();
        assert!((s.volts[2] + 2.0).abs() < 1e-9, "{:?}", s.volts);
        // a corrente vai de a=2 para b=0 (sai do nó 2): +2 mA
        assert!((s.amps[2] - 0.002).abs() < 1e-12, "{:?}", s.amps);
        assert!((s.watts[2] + 0.004).abs() < 1e-9, "{:?}", s.watts);
    }

    #[test]
    fn transiente_rc_aproxima_a_resposta_analitica() {
        // V=5 V, R=1k, C=1u -> tau=1 ms; v(t)=5(1-e^(-t/tau))
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 5.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Capacitor {
                    a: 2,
                    b: 0,
                    farads: 1e-6,
                },
            ],
        };
        let opts = TransientOptions {
            dt: 1e-5,
            steps: 500,
        };
        let tr = transient(&c, &opts).unwrap();
        assert_eq!(tr.times.len(), 500);
        assert!((tr.times[499] - 0.005).abs() < 1e-12);
        let at_1ms = tr.volts[99][2];
        let analytic_1ms = 5.0 * (1.0 - (-1.0f64).exp());
        assert!(
            (at_1ms - analytic_1ms).abs() < 0.02,
            "{at_1ms} vs {analytic_1ms}"
        );
        let final_v = tr.volts[499][2];
        let analytic = 5.0 * (1.0 - (-5.0f64).exp());
        assert!((final_v - analytic).abs() < 0.01, "{final_v} vs {analytic}");
        // BE with h=0.01 tau: 1-(1/1.01)^500
        let expected_be = 5.0 * (1.0 - (1.0f64 / 1.01).powi(500));
        assert!(
            (final_v - expected_be).abs() < 1e-6,
            "{final_v} vs {expected_be}"
        );
        // monotonic charging and KCL: current through R equals C dv/dt
        assert!(tr.volts.windows(2).all(|w| w[1][2] >= w[0][2]));
        let i_r = tr.amps[499][1];
        let expected_i = (5.0 - final_v) / 1000.0;
        assert!((i_r - expected_i).abs() < 1e-9);
    }

    #[test]
    fn transiente_rl_aproxima_a_resposta_analitica() {
        // V=5 V, R=100, L=1mH -> tau=10 us; i(t)=0.05(1-e^(-t/tau))
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 5.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 100.0,
                },
                Part::Indutor {
                    a: 2,
                    b: 0,
                    henrys: 1e-3,
                },
            ],
        };
        let opts = TransientOptions {
            dt: 1e-7,
            steps: 500,
        };
        let tr = transient(&c, &opts).unwrap();
        let final_i = tr.amps[499][2];
        let analytic = 0.05 * (1.0 - (-5.0f64).exp());
        assert!(
            (final_i - analytic).abs() < 0.001,
            "{final_i} vs {analytic}"
        );
        assert!(tr.amps.windows(2).all(|w| w[1][2] >= w[0][2]));
        // no fim de 5 tau a tensão no indutor já é pequena
        assert!(tr.volts[499][2].abs() < 0.1, "{}", tr.volts[499][2]);
        assert!((tr.amps[99][2] - 0.05 * (1.0 - (-1.0f64).exp())).abs() < 0.002);
    }

    #[test]
    fn transiente_recusa_opcoes_invalidas() {
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 5.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Capacitor {
                    a: 2,
                    b: 0,
                    farads: 1e-6,
                },
            ],
        };
        assert!(transient(&c, &TransientOptions { dt: 0.0, steps: 10 }).is_err());
        assert!(transient(&c, &TransientOptions { dt: 1e-5, steps: 0 }).is_err());
        assert!(transient(
            &c,
            &TransientOptions {
                dt: -1e-5,
                steps: 10
            }
        )
        .is_err());
    }

    #[test]
    fn varredura_dc_do_divisor() {
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 10.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 2000.0,
                },
            ],
        };
        let sw = sweep(&c, 0, 0.0, 10.0, 2.0).unwrap();
        assert_eq!(sw.values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(sw.solutions.len(), 6);
        for (v, sol) in sw.values.iter().zip(&sw.solutions) {
            let expected = v * 2.0 / 3.0;
            assert!(
                (sol.volts[2] - expected).abs() < 1e-9,
                "{v} -> {:?}",
                sol.volts
            );
        }
        // a fonte original não é alterada
        assert_eq!(c.parts[0].value(), 10.0);
        assert!(sweep(&c, 0, 0.0, 10.0, 0.0).is_err());
        assert!(sweep(&c, 0, 10.0, 0.0, 1.0).is_err());
        assert!(sweep(&c, 99, 0.0, 1.0, 1.0).is_err());
        // varredura de um resistor também funciona
        let sw = sweep(&c, 2, 1000.0, 2000.0, 500.0).unwrap();
        assert_eq!(sw.values.len(), 3);
        assert!((sw.solutions[0].volts[2] - 5.0).abs() < 1e-9);
        assert!((sw.solutions[2].volts[2] - 20.0 / 3.0).abs() < 1e-9);
    }

    fn full_circuit() -> Circuit {
        Circuit {
            nodes: 5,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 10.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 2000.0,
                },
                Part::Corrente {
                    a: 0,
                    b: 2,
                    amps: 0.001,
                },
                Part::Capacitor {
                    a: 2,
                    b: 0,
                    farads: 1e-6,
                },
                Part::Indutor {
                    a: 3,
                    b: 0,
                    henrys: 1e-3,
                },
                Part::FonteControlada {
                    a: 4,
                    b: 0,
                    volts_per_volt: 0.5,
                    ca: 2,
                    cb: 0,
                },
                Part::FonteCorrenteControlada {
                    a: 4,
                    b: 0,
                    siemens: 0.0001,
                    ca: 2,
                    cb: 0,
                },
                Part::Resistor {
                    a: 4,
                    b: 0,
                    ohms: 2000.0,
                },
            ],
        }
    }

    #[test]
    fn exporta_e_le_a_mesma_malha_com_todas_as_diretivas() {
        let c = full_circuit();
        let directives = vec![
            Directive::Tran {
                dt: 1e-4,
                steps: 200,
            },
            Directive::Dc {
                source: "V1".into(),
                from: 0.0,
                to: 10.0,
                step: 2.5,
            },
        ];
        let text = export_netlist_with(&c, "malha completa", &directives);
        assert!(text.starts_with("* malha completa"), "{text}");
        assert!(text.contains("R1 1 2 1000"), "{text}");
        assert!(text.contains("V1 1 0 10"), "{text}");
        assert!(text.contains("I1 0 2 0.001"), "{text}");
        assert!(text.contains("C1 2 0 0.000001"), "{text}");
        assert!(text.contains("L1 3 0 0.001"), "{text}");
        assert!(text.contains("E1 4 0 2 0 0.5"), "{text}");
        assert!(text.contains("G1 4 0 2 0 0.0001"), "{text}");
        assert!(text.contains(".tran 0.0001 0.02"), "{text}");
        assert!(text.contains(".dc V1 0 10 2.5"), "{text}");
        assert!(text.ends_with(".end\n"));

        let parsed = parse_netlist(&text).unwrap();
        assert_eq!(parsed.title, "malha completa");
        assert_eq!(parsed.circuit.parts.len(), c.parts.len());
        assert_eq!(parsed.circuit.nodes, c.nodes);
        assert_eq!(parsed.directives.len(), 2);
        assert_eq!(
            parsed.directives[0],
            Directive::Tran {
                dt: 1e-4,
                steps: 200
            }
        );
        assert!(
            matches!(&parsed.directives[1], Directive::Dc { source, from, to, step } if source == "V1" && *from == 0.0 && *to == 10.0 && (*step - 2.5).abs() < 1e-12)
        );

        let a = solve(&c).unwrap();
        let b = solve(&parsed.circuit).unwrap();
        assert_eq!(a.volts.len(), b.volts.len());
        for (x, y) in a.volts.iter().zip(&b.volts) {
            assert!((x - y).abs() < 1e-9, "{x} vs {y}");
        }
        for (x, y) in a.amps.iter().zip(&b.amps) {
            assert!((x - y).abs() < 1e-9, "{x} vs {y}");
        }
        // sanidade dos valores esperados: V2=7,333 V, V4=3,667 V
        assert!((a.volts[2] - 22.0 / 3.0).abs() < 1e-9, "{:?}", a.volts);
        assert!((a.volts[4] - 11.0 / 3.0).abs() < 1e-9, "{:?}", a.volts);
    }

    #[test]
    fn le_netlist_escrita_a_mao_com_titulo_e_gnd() {
        let text = "Divisor de tensao\n* comentario no meio\nV1 in GND DC 12\nR1 in out 2k\nR2 out 0 1k\n.op\n.end\n";
        let parsed = parse_netlist(text).unwrap();
        assert_eq!(parsed.title, "Divisor de tensao");
        assert_eq!(parsed.circuit.parts.len(), 3);
        assert_eq!(parsed.circuit.nodes, 3);
        let s = solve(&parsed.circuit).unwrap();
        assert!((s.volts[1] - 12.0).abs() < 1e-9);
        assert!((s.volts[2] - 4.0).abs() < 1e-9);

        let parsed = parse_netlist("V1 1 0 5\nR1 1 2 1k\nR2 2 0 1k\n.dc V1 0 10 5\n").unwrap();
        let part = source_index(&parsed.circuit, "v1").unwrap();
        assert_eq!(part, 0);
        assert!(source_index(&parsed.circuit, "V9").is_none());
        match run_parsed(&parsed).unwrap() {
            AnalysisResult::Sweep(sw) => {
                assert_eq!(sw.values.len(), 3);
                assert!((sw.solutions[2].volts[2] - 5.0).abs() < 1e-9);
            }
            _ => panic!("esperava varredura"),
        }
    }

    #[test]
    fn netlist_recusa_componentes_e_formas_nao_suportadas() {
        assert!(parse_netlist("* x\nQ1 1 2 3 BC547\n.end\n")
            .unwrap_err()
            .contains("não suportado"));
        assert!(
            parse_netlist("* x\nV1 1 0 PULSE(0 5 0 1n 1n 1m 2m)\nR1 1 0 1k\n.end\n")
                .unwrap_err()
                .contains("forma de onda")
        );
        assert!(parse_netlist("* x\nR1 1 2\n.end\n")
            .unwrap_err()
            .contains("poucos campos"));
        assert!(parse_netlist("* x\nR1 1 @x 1k\n.end\n")
            .unwrap_err()
            .contains("nó inválido"));
        assert!(parse_netlist("* vazio\n.end\n")
            .unwrap_err()
            .contains("sem componentes"));
        assert!(parse_netlist("* x\n.subckt a b c\n.end\n")
            .unwrap_err()
            .contains("não suportado"));
    }

    #[test]
    fn simulate_roda_dc_transiente_e_varredura() {
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 10.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Resistor {
                    a: 2,
                    b: 0,
                    ohms: 1000.0,
                },
            ],
        };
        assert!(matches!(
            simulate(&c, &Analysis::Dc).unwrap(),
            AnalysisResult::Dc(_)
        ));
        assert!(matches!(
            simulate(
                &c,
                &Analysis::Tran(TransientOptions {
                    dt: 1e-4,
                    steps: 10
                })
            )
            .unwrap(),
            AnalysisResult::Tran(_)
        ));
        assert!(matches!(
            simulate(
                &c,
                &Analysis::Sweep {
                    part: 0,
                    from: 0.0,
                    to: 5.0,
                    step: 1.0
                }
            )
            .unwrap(),
            AnalysisResult::Sweep(_)
        ));
        let names = part_names(&c);
        assert_eq!(
            names,
            vec!["V1".to_string(), "R1".to_string(), "R2".to_string()]
        );
    }
}
