//! Fluxo ponta a ponta do PCB sem janela: esquema → placa (com pegadas
//! atribuídas) → conectividade/verificação → simulação derivada → fabricação
//! → volta pelo importador KiCad.

use std::collections::BTreeMap;
use techne_core::dev::Circuit;
use techne_core::eda::fab;
use techne_core::eda::kicad;
use techne_core::eda::sim;
use techne_core::eda::{
    checks, connect, DrcRules, Layer, PadKind, PadTemplate, Pcb, Schematic, Symbol, Track,
};

fn resistor_0805() -> Vec<PadTemplate> {
    vec![
        PadTemplate {
            number: "1".into(),
            x: -1.0,
            y: 0.0,
            w: 1.0,
            h: 1.05,
            round: false,
            rotation: 0.0,
            kind: PadKind::Smd,
            drill: 0.0,
        },
        PadTemplate {
            number: "2".into(),
            x: 1.0,
            y: 0.0,
            w: 1.0,
            h: 1.05,
            round: false,
            rotation: 0.0,
            kind: PadKind::Smd,
            drill: 0.0,
        },
    ]
}

#[test]
fn fluxo_completo_do_esquema_ate_a_fabricacao() {
    // 1. esquema demo (V1 9 V, R1 1k, R2 2k, GND) com pegadas atribuídas
    let mut s = Schematic::add_demo();
    for c in &mut s.comps {
        if c.symbol == Symbol::Resistor {
            c.footprint = "0805".into();
        }
    }
    let mut templates: BTreeMap<String, Vec<PadTemplate>> = BTreeMap::new();
    templates.insert("0805".into(), resistor_0805());

    // 2. esquema → placa: sync com revisão e depois aplicação
    let mut pcb = Pcb::new("fluxo", 60.0, 50.0);
    let (planned, report) = pcb.plan_sync(&s, &templates);
    assert_eq!(report.added.len(), s.comps.len());
    assert!(
        report.no_footprint.len() >= 2,
        "V1 e GND1 sem pegada: {:?}",
        report.no_footprint
    );
    assert!(
        pcb.footprints.is_empty(),
        "o plano não altera a placa antes de aplicar"
    );
    pcb = planned;
    let r1 = pcb.footprints.iter().find(|f| f.reference == "R1").unwrap();
    assert_eq!(r1.pads.len(), 2);
    let pins = s.pin_nets();
    assert_eq!(r1.pads[0].net, pins[&("R1".to_string(), 1)]);
    assert_eq!(r1.pads[1].net, pins[&("R1".to_string(), 2)]);
    assert!(!r1.pads[0].net.is_empty() && r1.pads[0].net != r1.pads[1].net);

    // 3. paridade e ERC
    let erc = s.erc_report();
    assert_eq!(erc.errors(), 0, "{:?}", erc.violations);
    let parity = pcb.parity_report(&s);
    assert_eq!(
        parity.errors(),
        0,
        "sem erros de paridade: {:?}",
        parity.violations
    );

    // 4. conectividade: todos os pads de cada rede ligados por trilhas
    let rules = DrcRules::default();
    assert!(
        pcb.ratsnest().len() >= 2,
        "a placa nova tem conexões abertas"
    );
    let mut by_net: BTreeMap<String, Vec<(f32, f32)>> = BTreeMap::new();
    for (x, y, pad, _) in pcb.pad_worlds() {
        if !pad.net.is_empty() {
            by_net.entry(pad.net.clone()).or_default().push((x, y));
        }
    }
    for (net, pts) in &by_net {
        if pts.len() < 2 {
            continue;
        }
        for pair in pts.windows(2) {
            pcb.tracks.push(Track {
                a: pair[0],
                b: pair[1],
                width: 0.25,
                layer: Layer::Bottom, // trilhas longas fora do clearance padrão no topo
                net: net.clone(),
            });
        }
    }
    assert!(
        pcb.ratsnest().is_empty(),
        "conectividade real deve zerar os airwires"
    );
    let drc = pcb.drc_report(&rules);
    assert_eq!(drc.count("conexoes_abertas"), 0, "{:?}", drc.violations);
    for net in by_net.keys() {
        assert_eq!(connect::net_island_count(&pcb, net), 1, "rede {net}");
        assert!(connect::net_length(&pcb, net) > 0.0);
    }
    // cada achado de DRC tem âncora e lado
    for e in &drc.violations {
        assert_eq!(e.side, "placa");
        assert!(!e.rule.is_empty());
    }
    // as duas fórmulas de resumo concordam
    let sum = checks::CheckSummary::from_report(&drc);
    assert_eq!(sum.errors + sum.warnings, sum.total);

    // 5. simulação derivada do mesmo esquema
    let derived = sim::derive_circuit(&s);
    assert_eq!(derived.unsupported.len(), 0, "{:?}", derived.unsupported);
    assert_eq!(derived.circuit.parts.len(), 3);
    let dc =
        techne_core::spice::simulate(&derived.circuit, &techne_core::spice::Analysis::Dc).unwrap();
    match dc {
        techne_core::spice::AnalysisResult::Dc(sol) => {
            let v: Vec<f64> = sol.volts.clone();
            assert!((v[1] - 9.0).abs() < 1e-6, "{v:?}");
            assert!((v[2] - 6.0).abs() < 1e-6, "{v:?}");
        }
        _ => panic!("esperava dc"),
    }
    // o circuito manual continua sendo outro tipo
    let manual = Circuit {
        nodes: 2,
        parts: vec![],
    };
    assert_eq!(manual.parts.len(), 0);

    // 6. fabricação: pacote completo em diretório temporário
    let dir = tempfile::tempdir().unwrap();
    let air = pcb.ratsnest().len();
    let rep = fab::write_fab_package(dir.path(), &pcb, "fluxo", drc.errors(), air).unwrap();
    assert_eq!(rep.dir, "Dev/fabricacao/fluxo");
    for name in [
        "F_Cu.gbr",
        "B_Cu.gbr",
        "F_Mask.gbr",
        "B_Mask.gbr",
        "Edge_Cuts.gbr",
        "furos.drl",
        "fluxo.kicad_pcb",
        "fluxo.svg",
        "bom.csv",
        "posicao.csv",
        "manifest.json",
        "FABRICACAO.md",
    ] {
        let p = dir.path().join("Dev/fabricacao/fluxo").join(name);
        assert!(p.is_file(), "falta {name}");
        assert!(std::fs::metadata(&p).unwrap().len() > 0, "vazio {name}");
    }
    let cu = std::fs::read_to_string(dir.path().join("Dev/fabricacao/fluxo/F_Cu.gbr")).unwrap();
    assert!(cu.contains("%TF.FileFunction,Copper,L1,Top*%"), "{cu}");
    assert!(cu.contains("%TF.GenerationSoftware,techne"), "{cu}");
    let manifest =
        std::fs::read_to_string(dir.path().join("Dev/fabricacao/fluxo/manifest.json")).unwrap();
    assert!(manifest.contains("sha256"), "{manifest}");
    let pre = fab::preflight(&pcb, drc.errors());
    assert!(pre[0].ok || drc.errors() > 0);

    // 7. o .kicad_pcb exportado volta pelo importador sem perder itens
    let text =
        std::fs::read_to_string(dir.path().join("Dev/fabricacao/fluxo/fluxo.kicad_pcb")).unwrap();
    assert!(
        text.contains("(version 20260206)"),
        "{}",
        &text[..120.min(text.len())]
    );
    let (back, report) = kicad::import_pcb(&text, "fluxo", None).unwrap();
    assert_eq!(
        back.footprints.len(),
        pcb.footprints.len(),
        "{}",
        report.summary()
    );
    assert_eq!(back.tracks.len(), pcb.tracks.len(), "{}", report.summary());
    assert_eq!(back.vias.len(), pcb.vias.len());
    assert_eq!(back.meta.len(), pcb.footprints.len());
}

#[test]
fn severidade_por_regra_rebaixa_desliga_e_persiste() {
    use techne_core::eda::checks::{default_severity, CheckSummary};
    use techne_core::eda::RuleSeverity;

    let mut pcb = Pcb::new("sev", 50.0, 40.0);
    pcb.tracks.push(Track {
        a: (5.0, 10.0),
        b: (20.0, 10.0),
        width: 0.05,
        layer: Layer::Top,
        net: "A".into(),
    });
    let mut rules = DrcRules::default();
    let base = pcb.drc_with(&rules);
    assert!(base.iter().any(|e| e.rule == "largura_trilha" && e.error));

    rules
        .severity
        .insert("largura_trilha".into(), RuleSeverity::Warning);
    let warn = pcb.drc_with(&rules);
    let w = warn.iter().find(|e| e.rule == "largura_trilha").unwrap();
    assert!(!w.error, "aviso rebaixa o erro");
    assert!(CheckSummary::from_errors(&warn).warnings > 0);

    rules
        .severity
        .insert("largura_trilha".into(), RuleSeverity::Off);
    let off = pcb.drc_with(&rules);
    assert!(
        !off.iter().any(|e| e.rule == "largura_trilha"),
        "off some da lista"
    );

    // excessão: erro pode virar erro mesmo se o padrão é aviso
    let pad_board = Pcb::new("vazia", 50.0, 40.0);
    let default_rules = DrcRules::default();
    let mut up = default_rules.clone();
    up.severity
        .insert("conexoes_abertas".into(), RuleSeverity::Error);
    let mut b = pad_board.clone();
    b.footprints.push(techne_core::eda::Footprint {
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
    let d = b.drc_with(&up);
    let open = d.iter().find(|e| e.rule == "conexoes_abertas").unwrap();
    assert!(open.error, "override para erro sobe a severidade");

    // persiste no JSON de regras e campos ausentes continuam com default
    let tmp = tempfile::tempdir().unwrap();
    rules.save(tmp.path(), DrcRules::rel()).unwrap();
    assert_eq!(DrcRules::load(tmp.path(), DrcRules::rel()).unwrap(), rules);
    std::fs::write(
        tmp.path().join(DrcRules::rel()),
        r#"{"clearance": 0.4, "severity": {"borda": "off"}}"#,
    )
    .unwrap();
    let back = DrcRules::load(tmp.path(), DrcRules::rel()).unwrap();
    assert_eq!(back.clearance, 0.4);
    assert_eq!(back.severity.get("borda"), Some(&RuleSeverity::Off));
    assert_eq!(back.min_track_width, DrcRules::default().min_track_width);
    assert_eq!(default_severity("conexoes_abertas"), RuleSeverity::Warning);
    assert_eq!(default_severity("largura_trilha"), RuleSeverity::Error);
}
