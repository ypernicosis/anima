mod common;

use common::{assert_valid_png, fixture};
use std::fs;
use std::process::{Command, Output};
use techne_eda_library::{FootprintMeta, LibPalette, SymbolMeta, SymbolTheme};
use techne_teda::{sha256_hex, TedaProject};

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_techne-lib-render"))
        .args(args)
        .output()
        .expect("executar techne-lib-render")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn cli_footprint_json_e_arquivo_png() {
    let dir = tempfile::tempdir().unwrap();
    let out_png = dir.path().join("sub/pegada.png");
    let input = fixture("sample.kicad_mod");
    let output = run_cli(&[
        "footprint",
        input.to_str().unwrap(),
        "-o",
        out_png.to_str().unwrap(),
        "--width",
        "192",
        "--height",
        "160",
        "--palette",
        "kelvin",
        "--json",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let meta: FootprintMeta = serde_json::from_str(&stdout(&output)).expect("meta JSON");
    assert_eq!((meta.width, meta.height), (192, 160));
    assert_eq!(meta.palette, LibPalette::Kelvin);
    assert_eq!(meta.pads, 2);
    assert_eq!(meta.footprint.as_deref(), Some("R_0603_1608Metric_DNP_R4"));
    assert_eq!(meta.backend, "kelvin-wgpu/library");
    let png = fs::read(&out_png).unwrap();
    assert_valid_png(&png, 192, 160);
    assert_eq!(meta.png_bytes, png.len());
    assert_eq!(meta.png_sha256, sha256_hex(&png));
}

#[test]
fn cli_symbol_json_e_resumo_humano() {
    let dir = tempfile::tempdir().unwrap();
    let out_png = dir.path().join("simbolo.png");
    let input = fixture("sample.kicad_sym");
    let output = run_cli(&[
        "symbol",
        input.to_str().unwrap(),
        "-o",
        out_png.to_str().unwrap(),
        "--width",
        "160",
        "--height",
        "192",
        "--theme",
        "kelvin-light",
        "--unit",
        "1",
        "--body-style",
        "1",
        "--symbol",
        "Reference_lm25017_wson8_flybuck",
        "--json",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let meta: SymbolMeta = serde_json::from_str(&stdout(&output)).expect("meta JSON");
    assert_eq!((meta.width, meta.height), (160, 192));
    assert_eq!(meta.theme, SymbolTheme::KelvinLight);
    assert_eq!(meta.symbol, "Reference_lm25017_wson8_flybuck");
    assert_eq!(meta.unit, 1);
    assert_eq!(meta.body_style, 1);
    assert_eq!(meta.pins, 9);
    let png = fs::read(&out_png).unwrap();
    assert_valid_png(&png, 160, 192);
    assert_eq!(meta.png_sha256, sha256_hex(&png));

    let human_png = dir.path().join("simbolo-humano.png");
    let output = run_cli(&[
        "symbol",
        input.to_str().unwrap(),
        "-o",
        human_png.to_str().unwrap(),
        "--width",
        "160",
        "--height",
        "192",
        "--theme",
        "kelvin-light",
        "--symbol",
        "Reference_lm25017_wson8_flybuck",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Reference_lm25017_wson8_flybuck"), "{text}");
    assert!(text.contains("kelvin-light"), "{text}");
    assert!(text.contains("sha256"), "{text}");
    assert!(text.contains("PNG"), "{text}");
    assert_eq!(fs::read(&human_png).unwrap(), png);
}

#[test]
fn cli_teda_com_name_e_json() {
    let dir = tempfile::tempdir().unwrap();
    let mut proj = TedaProject::new("cli-teste", "tests");
    let fp = fs::read(fixture("sample.kicad_mod")).unwrap();
    proj.add_source_rel("footprints/lib.pretty/R_0603.kicad_mod", fp)
        .unwrap();
    let sym = fs::read(fixture("sample.kicad_sym")).unwrap();
    proj.add_source_rel("symbols/lib.kicad_sym", sym).unwrap();
    let teda = dir.path().join("cli.teda");
    proj.save_atomic(&teda).unwrap();

    let out_png = dir.path().join("teda-fp.png");
    let output = run_cli(&[
        "footprint",
        teda.to_str().unwrap(),
        "-o",
        out_png.to_str().unwrap(),
        "--name",
        "R_0603.kicad_mod",
        "--width",
        "128",
        "--height",
        "128",
        "--json",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let meta: FootprintMeta = serde_json::from_str(&stdout(&output)).expect("meta JSON");
    assert_eq!(
        meta.source,
        format!(
            "{}#source/footprints/lib.pretty/R_0603.kicad_mod",
            teda.display()
        )
    );
    assert_eq!(meta.backend, "kelvin-wgpu/library/teda");
    assert_valid_png(&fs::read(&out_png).unwrap(), 128, 128);

    let out_sym = dir.path().join("teda-sym.png");
    let output = run_cli(&[
        "symbol",
        teda.to_str().unwrap(),
        "-o",
        out_sym.to_str().unwrap(),
        "--name",
        "lib:Reference_lm25017_wson8_flybuck",
        "--width",
        "128",
        "--height",
        "128",
        "--json",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let meta: SymbolMeta = serde_json::from_str(&stdout(&output)).expect("meta JSON");
    assert_eq!(meta.symbol, "Reference_lm25017_wson8_flybuck");
    assert_eq!(meta.pins, 9);
    assert_eq!(
        meta.source,
        format!("{}#source/symbols/lib.kicad_sym", teda.display())
    );
    assert_valid_png(&fs::read(&out_sym).unwrap(), 128, 128);
}

#[test]
fn cli_codigos_de_saida() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("sample.kicad_mod");
    let out = dir.path().join("saida.png");

    // uso inválido: sem argumentos, modo desconhecido, sem -o, opção inválida
    let output = run_cli(&[]);
    assert_eq!(output.status.code(), Some(2), "sem args");
    assert!(stderr(&output).contains("Uso:"));

    let output = run_cli(&["pcb", "x.kicad_pcb", "-o", "x.png"]);
    assert_eq!(output.status.code(), Some(2), "modo desconhecido");

    let output = run_cli(&["footprint", input.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2), "sem -o");

    let output = run_cli(&[
        "footprint",
        input.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--width",
        "15",
    ]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "largura fora do intervalo: {}",
        stderr(&output)
    );

    let output = run_cli(&[
        "symbol",
        fixture("sample.kicad_sym").to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--palette",
        "kelvin",
    ]);
    assert_eq!(output.status.code(), Some(2), "paleta em símbolo");

    let output = run_cli(&[
        "footprint",
        input.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--name",
        "R_0603",
    ]);
    assert_eq!(output.status.code(), Some(2), "--name sem .teda");

    // ajuda sai com 0
    let output = run_cli(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("techne-lib-render footprint"));

    // erros de execução saem com 1
    let missing = dir.path().join("nao-existe.kicad_mod");
    let output = run_cli(&[
        "footprint",
        missing.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1), "arquivo inexistente");
    assert!(stderr(&output).contains("erro:"));

    let output = run_cli(&[
        "symbol",
        fixture("sample.kicad_sym").to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--symbol",
        "NaoExiste",
    ]);
    assert_eq!(output.status.code(), Some(1), "símbolo inexistente");
    let err = stderr(&output);
    assert!(err.contains("NaoExiste"), "{err}");
    assert!(err.contains("Reference_lm25017_wson8_flybuck"), "{err}");

    let bad = dir.path().join("ruim.kicad_mod");
    fs::write(&bad, "lixo").unwrap();
    let output = run_cli(&[
        "footprint",
        bad.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1), "arquivo inválido");
    assert!(!out.exists(), "não deveria gravar PNG em erro");
}
