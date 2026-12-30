//! Simulação SPICE do modo placa: configuração da análise (DC, transiente e
//! varredura), resumo para a UI e importação/exportação de netlist `.cir`.

use std::path::Path;
use techne_core::dev::{Circuit, TransientOptions};
use techne_core::spice::{self, Analysis, AnalysisResult, Directive, ParsedNetlist};

/// Netlist file written/read in the project.
pub const CIRCUIT_REL: &str = "Dev/circuito.cir";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SimMode {
    #[default]
    Dc,
    Tran,
    Sweep,
}

impl SimMode {
    pub fn label(self) -> &'static str {
        match self {
            SimMode::Dc => "dc",
            SimMode::Tran => "transiente",
            SimMode::Sweep => "varredura",
        }
    }

    pub fn all() -> [SimMode; 3] {
        [SimMode::Dc, SimMode::Tran, SimMode::Sweep]
    }
}

/// Fields of the simulation panel.
#[derive(Clone, Debug)]
pub struct SimSetup {
    pub mode: SimMode,
    /// Transient step (seconds).
    pub dt: f64,
    /// Transient number of steps.
    pub steps: usize,
    /// Part index swept by the DC sweep.
    pub part: usize,
    pub from: f64,
    pub to: f64,
    pub step: f64,
}

impl Default for SimSetup {
    fn default() -> Self {
        SimSetup {
            mode: SimMode::Dc,
            dt: 1e-4,
            steps: 200,
            part: 0,
            from: 0.0,
            to: 5.0,
            step: 1.0,
        }
    }
}

impl SimSetup {
    pub fn analysis(&self) -> Analysis {
        match self.mode {
            SimMode::Dc => Analysis::Dc,
            SimMode::Tran => Analysis::Tran(TransientOptions {
                dt: self.dt,
                steps: self.steps,
            }),
            SimMode::Sweep => Analysis::Sweep {
                part: self.part,
                from: self.from,
                to: self.to,
                step: self.step,
            },
        }
    }
}

/// Runs the analysis chosen in the panel.
pub fn run(circuit: &Circuit, setup: &SimSetup) -> Result<AnalysisResult, String> {
    spice::simulate(circuit, &setup.analysis())
}

/// Formats an analysis result as lines for the simulation panel.
pub fn summary_lines(outcome: &AnalysisResult) -> Vec<String> {
    match outcome {
        AnalysisResult::Dc(sol) => sol
            .volts
            .iter()
            .enumerate()
            .map(|(i, v)| format!("nó {i}: {v:.4} V"))
            .collect(),
        AnalysisResult::Tran(tr) => {
            let mut lines = Vec::new();
            let Some(last_v) = tr.volts.last() else {
                return vec!["transiente sem amostras".into()];
            };
            let t_end = tr.times.last().copied().unwrap_or(0.0);
            lines.push(format!(
                "{} amostras · t final {:.6} s · passo {:.6} s",
                tr.times.len(),
                t_end,
                if tr.times.len() > 1 {
                    tr.times[1] - tr.times[0]
                } else {
                    t_end
                }
            ));
            for node in 0..last_v.len() {
                let peak = tr
                    .volts
                    .iter()
                    .map(|v| v.get(node).copied().unwrap_or(0.0))
                    .fold(0.0f64, |m, v| m.max(v.abs()));
                lines.push(format!(
                    "nó {node}: {:.4} V no fim · pico {peak:.4} V",
                    last_v[node]
                ));
            }
            lines
        }
        AnalysisResult::Sweep(sw) => {
            let mut lines = Vec::new();
            if let (Some(a), Some(b)) = (sw.values.first(), sw.values.last()) {
                lines.push(format!("{} pontos · {a:.4} até {b:.4}", sw.values.len()));
            }
            for (v, sol) in sw.values.iter().zip(&sw.solutions).take(40) {
                let nodes = sol
                    .volts
                    .iter()
                    .skip(1)
                    .enumerate()
                    .map(|(i, x)| format!("nó {}: {x:.4} V", i + 1))
                    .collect::<Vec<_>>()
                    .join(" · ");
                lines.push(format!("{v:.4} → {nodes}"));
            }
            if sw.values.len() > 40 {
                lines.push(format!("… e mais {} pontos", sw.values.len() - 40));
            }
            lines
        }
    }
}

/// Writes `Dev/circuito.cir` from the circuit and the current setup.
pub fn export_file(root: &Path, circuit: &Circuit, setup: &SimSetup) -> Result<String, String> {
    let mut directives = Vec::new();
    match setup.mode {
        SimMode::Dc => {}
        SimMode::Tran => directives.push(Directive::Tran {
            dt: setup.dt,
            steps: setup.steps,
        }),
        SimMode::Sweep => {
            // SPICE .dc sweeps a source; a resistor sweep stays UI-only
            if matches!(
                circuit.parts.get(setup.part),
                Some(techne_core::dev::Part::Fonte { .. })
            ) {
                if let Some(name) = spice::part_names(circuit).get(setup.part) {
                    directives.push(Directive::Dc {
                        source: name.clone(),
                        from: setup.from,
                        to: setup.to,
                        step: setup.step,
                    });
                }
            }
        }
    }
    let text = spice::export_netlist_with(circuit, "techne circuito", &directives);
    let path = root.join(CIRCUIT_REL);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    techne_core::vault::write_atomic(&path, &text).map_err(|e| e.to_string())?;
    Ok(CIRCUIT_REL.to_string())
}

/// Reads `Dev/circuito.cir` (if it exists) as a netlist.
#[allow(dead_code)]
pub fn import_file(root: &Path) -> Result<ParsedNetlist, String> {
    let text = std::fs::read_to_string(root.join(CIRCUIT_REL))
        .map_err(|e| format!("{CIRCUIT_REL}: {e}"))?;
    import_text(&text)
}

/// Parses netlist text (SPICE subset) into a circuit and directives.
pub fn import_text(text: &str) -> Result<ParsedNetlist, String> {
    spice::parse_netlist(text)
}

/// Applies parsed directives to the setup: tran/dc change the mode and fields.
pub fn apply_directive(setup: &mut SimSetup, parsed: &ParsedNetlist) {
    if let Some(d) = parsed.directives.first() {
        match d {
            Directive::Tran { dt, steps } => {
                setup.mode = SimMode::Tran;
                setup.dt = *dt;
                setup.steps = *steps;
            }
            Directive::Dc {
                source,
                from,
                to,
                step,
            } => {
                setup.mode = SimMode::Sweep;
                if let Some(i) = spice::source_index(&parsed.circuit, source) {
                    setup.part = i;
                }
                setup.from = *from;
                setup.to = *to;
                setup.step = *step;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use techne_core::dev::Part;

    fn divider() -> Circuit {
        Circuit {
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
        }
    }

    #[test]
    fn a_ui_roda_dc_transiente_e_varredura() {
        let c = divider();
        let mut setup = SimSetup::default();
        let AnalysisResult::Dc(sol) = run(&c, &setup).unwrap() else {
            panic!("esperava dc");
        };
        assert!((sol.volts[2] - 5.0).abs() < 1e-9);
        assert!(summary_lines(&AnalysisResult::Dc(sol))
            .iter()
            .any(|l| l.contains("nó 2: 5.0000 V")));

        setup.mode = SimMode::Tran;
        setup.dt = 1e-5;
        setup.steps = 10;
        let ok = run(&c, &setup).unwrap();
        assert!(matches!(ok, AnalysisResult::Tran(_)));
        assert!(summary_lines(&ok)[0].contains("10 amostras"));

        setup.mode = SimMode::Sweep;
        setup.part = 0;
        setup.from = 0.0;
        setup.to = 10.0;
        setup.step = 2.0;
        let sw = run(&c, &setup).unwrap();
        let lines = summary_lines(&sw);
        assert!(lines[0].contains("6 pontos"), "{lines:?}");
        assert!(lines.last().unwrap().contains("5.0000 V"), "{lines:?}");
    }

    #[test]
    fn exporta_e_reimporta_o_cir_do_projeto() {
        let d = tempfile::tempdir().unwrap();
        let c = divider();
        let mut setup = SimSetup::default();
        setup.mode = SimMode::Tran;
        setup.dt = 1e-3;
        setup.steps = 50;
        let rel = export_file(d.path(), &c, &setup).unwrap();
        assert_eq!(rel, CIRCUIT_REL);
        let parsed = import_file(d.path()).unwrap();
        assert_eq!(parsed.circuit.parts.len(), 3);
        assert_eq!(parsed.directives.len(), 1);
        let mut back = SimSetup::default();
        apply_directive(&mut back, &parsed);
        assert_eq!(back.mode, SimMode::Tran);
        assert_eq!(back.steps, 50);
        let s = match run(&parsed.circuit, &SimSetup::default()).unwrap() {
            AnalysisResult::Dc(s) => s,
            _ => panic!(),
        };
        assert!((s.volts[2] - 5.0).abs() < 1e-9);

        // a hand-written netlist with GND alias and engineering suffixes
        let parsed =
            import_text("* divisor\nV1 1 GND 10\nR1 1 2 1k\nR2 2 0 1k\n.dc V1 0 10 5\n.end\n")
                .unwrap();
        assert_eq!(parsed.circuit.parts.len(), 3);
        assert_eq!(parsed.circuit.nodes, 3);
        let mut sweep_setup = SimSetup::default();
        apply_directive(&mut sweep_setup, &parsed);
        assert_eq!(sweep_setup.mode, SimMode::Sweep);
        assert_eq!(sweep_setup.part, 0);
        assert_eq!(sweep_setup.step, 5.0);
    }
}
