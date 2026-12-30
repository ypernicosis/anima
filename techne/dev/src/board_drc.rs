//! Regras de DRC configuráveis do modo placa: persistência em
//! `Dev/drc-regras.json` e relatório agrupado por regra.

use std::path::Path;
use techne_core::eda::{DrcReport, DrcRules, Pcb};

pub const RULES_REL: &str = "Dev/drc-regras.json";

/// Loads the project's rules; missing or broken file falls back to defaults.
pub fn load(root: &Path) -> DrcRules {
    DrcRules::load(root, RULES_REL).unwrap_or_default()
}

pub fn save(root: &Path, rules: &DrcRules) -> Result<(), String> {
    rules.save(root, RULES_REL)
}

/// Runs the DRC with the configured rules.
pub fn run(pcb: &Pcb, rules: &DrcRules) -> DrcReport {
    pcb.drc_report(rules)
}

/// One line per rule with at least one violation, sorted by rule id.
/// Labels come from the single source in `techne_core::eda::checks`.
#[allow(dead_code)]
pub fn report_lines(report: &DrcReport) -> Vec<String> {
    report
        .by_rule
        .iter()
        .map(|(rule, n)| format!("{n} × {}", techne_core::eda::checks::rule_label(rule)))
        .collect()
}

/// One coherent health summary for the top bar, board summary and preflight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardHealth {
    pub errors: usize,
    pub warnings: usize,
    /// Open connections counted by the DRC rule (respects severity/exclusions).
    pub open_connections: usize,
    pub stale: bool,
    pub sch_dirty: bool,
    pub empty: bool,
}

impl BoardHealth {
    /// Clean enough to fabricate: fresh checks, no errors, no open rule findings
    /// and at least one footprint.
    pub fn clean(&self) -> bool {
        self.errors == 0 && self.open_connections == 0 && !self.stale && !self.empty
    }

    /// Top-bar state line.
    pub fn chip_label(&self) -> String {
        if self.stale {
            "verificação desatualizada".into()
        } else if self.errors > 0 {
            format!(
                "{} erro{} · {} aviso{}",
                self.errors,
                if self.errors == 1 { "" } else { "s" },
                self.warnings,
                if self.warnings == 1 { "" } else { "s" }
            )
        } else if self.warnings > 0 {
            format!(
                "0 erros · {} aviso{}",
                self.warnings,
                if self.warnings == 1 { "" } else { "s" }
            )
        } else {
            "sem problemas".into()
        }
    }
}

/// Source of truth for PCB health: merges ERC, DRC and parity reports with
/// the stale and schematic-dirty flags. `open_connections` always comes from
/// the DRC rule `conexoes_abertas` so exclusions and `off` severity agree
/// across the chip, summary and preflight.
pub fn board_health(
    pcb: &Pcb,
    erc: &DrcReport,
    drc: &DrcReport,
    parity: &DrcReport,
    stale: bool,
    sch_dirty: bool,
) -> BoardHealth {
    let e = erc.errors() + drc.errors() + parity.errors();
    let w = erc.warnings() + drc.warnings() + parity.warnings();
    BoardHealth {
        errors: e,
        warnings: w,
        open_connections: drc.count("conexoes_abertas"),
        stale,
        sch_dirty,
        empty: pcb.footprints.is_empty(),
    }
}

/// Short summary of the active rules for the panel header.
#[allow(dead_code)]
pub fn rules_summary(rules: &DrcRules) -> String {
    format!(
        "clearance {:.2} · trilha {:.2} · via {:.2}/{:.2} · pad {:.2} · borda {:.2} · furos {:.2} mm",
        rules.clearance,
        rules.min_track_width,
        rules.min_via_size,
        rules.min_via_drill,
        rules.min_pad_size,
        rules.edge_clearance,
        rules.min_hole_clearance
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use techne_core::eda::{DrcReport, Layer, Pcb, Track};

    #[test]
    fn as_regras_persistem_em_json_e_o_padrao_volta_quando_falta() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), DrcRules::default());
        let mut rules = DrcRules::default();
        rules.clearance = 0.35;
        rules.min_track_width = 0.3;
        rules.edge_clearance = 0.5;
        save(d.path(), &rules).unwrap();
        assert!(d.path().join(RULES_REL).is_file());
        let text = std::fs::read_to_string(d.path().join(RULES_REL)).unwrap();
        assert!(text.contains("\"clearance\": 0.35"), "{text}");
        assert_eq!(load(d.path()), rules);
        // partial JSON fills the missing fields with defaults
        std::fs::write(d.path().join(RULES_REL), r#"{"clearance": 0.4}"#).unwrap();
        let partial = load(d.path());
        assert_eq!(partial.clearance, 0.4);
        assert_eq!(partial.min_track_width, DrcRules::default().min_track_width);
    }

    #[test]
    fn o_relatorio_agrupa_por_regra() {
        let mut pcb = Pcb::new("t", 50.0, 50.0);
        pcb.tracks.push(Track {
            a: (10.0, 10.0),
            b: (20.0, 10.0),
            width: 0.1,
            layer: Layer::Top,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.25;
        let report = run(&pcb, &rules);
        assert_eq!(report.count("largura_trilha"), 1);
        let lines = report_lines(&report);
        assert!(
            lines.iter().any(|l| l.contains("largura mínima de trilha")),
            "{lines:?}"
        );
        assert!(rules_summary(&rules).contains("trilha 0.25"));
        assert_eq!(
            techne_core::eda::checks::rule_label("desconhecida"),
            "outra regra"
        );
        assert_eq!(report.errors(), 1);
    }

    #[test]
    fn saude_da_placa_usa_regra_e_coerencia_de_relatorios() {
        let mut pcb = Pcb::new("t", 50.0, 50.0);
        pcb.footprints.push(techne_core::eda::Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                techne_core::eda::Pad::smd("1", "A", -2.0, 0.0, 1.2, 1.2, false),
                techne_core::eda::Pad::smd("2", "A", 2.0, 0.0, 1.2, 1.2, false),
            ],
        });
        let mut rules = DrcRules::default();
        let drc = run(&pcb, &rules);
        let empty = DrcReport::default();
        let h = board_health(&pcb, &empty, &drc, &empty, false, false);
        assert_eq!(h.open_connections, 1);
        assert!(!h.clean());
        assert_eq!(h.chip_label(), "0 erros · 1 aviso");
        rules.severity.insert(
            "conexoes_abertas".into(),
            techne_core::eda::RuleSeverity::Off,
        );
        let drc_off = run(&pcb, &rules);
        let h_off = board_health(&pcb, &empty, &drc_off, &empty, false, false);
        assert_eq!(h_off.open_connections, 0);
        assert!(h_off.clean());
        let h_stale = board_health(&pcb, &empty, &drc_off, &empty, true, false);
        assert!(!h_stale.clean());
        assert_eq!(h_stale.chip_label(), "verificação desatualizada");
    }
}
