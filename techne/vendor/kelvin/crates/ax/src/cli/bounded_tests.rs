use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kelvin_engine::core::job::Job as RunJob;
use kelvin_engine::core::{Call, Engine};
use kelvin_engine::project::backup::sha256_hex;
use kelvin_plugins::Level;
use serde_json::{Value, json};

use super::{publish, run};

const BOARD: &str = r#"(kicad_pcb
	(version 20260206)
	(generator "pcbnew")
	(generator_version "10.0")
	(general (thickness 1.6))
	(paper "A4")
	(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
	(net 0 "")
	(net 1 "A")
	(gr_rect (start 100 100) (end 140 130) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts") (uuid "11111111-1111-1111-1111-111111111111"))
	(footprint "R" (layer "F.Cu") (uuid "44444444-4444-4444-4444-444444444444") (at 110 110)
		(property "Reference" "R1" (at 0 0 0) (layer "F.SilkS") (uuid "55555555-5555-5555-5555-555555555555") (effects (font (size 1 1))))
		(property "Value" "10k" (at 0 1 0) (layer "F.Fab") (uuid "66666666-6666-6666-6666-666666666666") (effects (font (size 1 1))))
		(pad "1" thru_hole circle (at -2.54 0) (size 1.8 1.8) (drill 0.8) (layers "F.Cu" "B.Cu") (net 1 "A") (uuid "77777777-7777-7777-7777-777777777777"))
		(pad "2" thru_hole circle (at 2.54 0) (size 1.8 1.8) (drill 0.8) (layers "F.Cu" "B.Cu") (net 1 "A") (uuid "88888888-8888-8888-8888-888888888888"))
	)
)
"#;

const SCHEMATIC: &str = "(kicad_sch (version 20260306) (generator \"eeschema\") (generator_version \"10.0\") (uuid \"22222222-2222-2222-2222-222222222222\") (paper \"A4\") (lib_symbols) (sheet_instances (path \"/\" (page \"1\"))))";

struct Project {
    base: PathBuf,
    dir: PathBuf,
}

impl Project {
    fn new(settings: &str) -> Project {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!("kelvin-job-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let dir = base.join("proj");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.kicad_pcb"), BOARD).unwrap();
        std::fs::write(dir.join("t.kicad_sch"), SCHEMATIC).unwrap();
        std::fs::write(dir.join("t.kicad_pro"), settings).unwrap();
        Project { base, dir }
    }

    fn open(&self) -> Engine {
        Engine::open(&self.dir.join("t.kicad_pro")).unwrap()
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.base.clone()];
        while let Some(next) = pending.pop() {
            for entry in std::fs::read_dir(next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files.insert(path.clone(), Vec::new());
                    pending.push(path);
                } else {
                    files.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }
        files
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.base) {
            eprintln!("{}: {error}", self.base.display());
        }
    }
}

fn job(engine: &Engine, argv: &[&str]) -> Result<Value, String> {
    run(Some(engine), Level::Project, &json!({ "args": { "argv": argv } }))
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn contract_every_offered_job_leaves_exactly_the_named_file_and_its_true_digest() {
    let project = Project::new("{}");
    let engine = project.open();
    let cases: [(&[&str], &str, &str); 14] = [
        (&["pcb", "export", "ipcd356"], "t.kicad_pcb", "a.d356"),
        (&["pcb", "export", "ipc2581"], "t.kicad_pcb", "a.xml"),
        (&["pcb", "export", "ipc2581", "--compress"], "t.kicad_pcb", "a.zip"),
        (&["pcb", "export", "gencad"], "t.kicad_pcb", "a.cad"),
        (&["pcb", "export", "pos", "--side", "front", "--format", "gerber"], "t.kicad_pcb", "a.gbr"),
        (&["pcb", "export", "pos", "--format", "csv"], "t.kicad_pcb", "a.csv"),
        (&["pcb", "export", "stats", "--format", "json"], "t.kicad_pcb", "a.json"),
        (&["sch", "export", "netlist"], "t.kicad_sch", "a.net"),
        (&["sch", "export", "bom"], "t.kicad_sch", "a.txt"),
        (&["sch", "export", "python-bom"], "t.kicad_sch", "b.xml"),
        (&["sch", "export", "pdf"], "t.kicad_sch", "a.pdf"),
        (&["pcb", "export", "step", "--board-only"], "t.kicad_pcb", "a.step"),
        (&["pcb", "export", "odb"], "t.kicad_pcb", "a.zip"),
        (&["pcb", "export", "odb", "--compression", "tgz"], "t.kicad_pcb", "a.tgz"),
    ];
    for (at, (words, input, name)) in cases.into_iter().enumerate() {
        let folder = format!("out{at}");
        let output = format!("{folder}/{name}");
        let mut argv = words.to_vec();
        argv.extend(["-o", output.as_str(), input]);
        let reply = job(&engine, &argv).unwrap_or_else(|error| panic!("{argv:?}: {error}"));
        assert_eq!(names_in(&project.dir.join(&folder)), [name], "{argv:?}: {reply}");
        let written = std::fs::read(project.dir.join(&output)).unwrap();
        assert!(!written.is_empty(), "{argv:?}");
        assert_eq!(reply["written"][0]["sha256"], json!(sha256_hex(&written)), "{argv:?}: {reply}");
        assert_eq!(reply["written"][0]["bytes"], json!(written.len()), "{argv:?}: {reply}");
        assert_eq!(reply["source"]["sha256"], json!(sha256_hex(&std::fs::read(project.dir.join(input)).unwrap())), "{argv:?}: {reply}");
    }
    let netlist = std::fs::read_to_string(project.dir.join("out7/a.net")).unwrap();
    assert!(netlist.starts_with("(export"), "{netlist}");
    assert!(std::fs::read(project.dir.join("out10/a.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(std::fs::read_to_string(project.dir.join("out0/a.d356")).unwrap().contains("R1"));
    assert!(std::fs::read(project.dir.join("out11/a.step")).unwrap().starts_with(b"ISO-10303-21;"));
    assert!(std::fs::read(project.dir.join("out12/a.zip")).unwrap().starts_with(b"PK"));
    assert!(std::fs::read(project.dir.join("out13/a.tgz")).unwrap().starts_with(&[0x1f, 0x8b]));
}

#[test]
fn contract_a_step_job_takes_no_component_model_from_disk() {
    let project = Project::new("{}");
    let model = project.base.join("outside.step").to_string_lossy().replace('\\', "/");
    let board = BOARD.replacen("(pad \"1\"", &format!("(model \"{model}\") (pad \"1\""), 1);
    std::fs::write(project.dir.join("t.kicad_pcb"), board).unwrap();
    let engine = project.open();
    let refused = job(&engine, &["pcb", "export", "step", "-o", "a.step", "t.kicad_pcb"]).unwrap_err();
    assert!(refused.contains("--board-only"), "{refused}");
    assert!(!project.dir.join("a.step").exists());
    let reply = job(&engine, &["pcb", "export", "step", "--board-only", "-o", "a.step", "t.kicad_pcb"]).unwrap();
    assert!(!reply["log"].to_string().contains("3D model"), "{reply}");
    assert!(reply["note"].as_str().unwrap().contains("bare board"), "{reply}");
}

#[test]
fn contract_a_stopped_or_overdue_call_publishes_nothing() {
    let project = Project::new("{}");
    std::fs::write(project.dir.join("t.kicad_prl"), "{}").unwrap();
    let mut engine = project.open();
    let before = project.files();
    let stopped = Arc::new(RunJob::default());
    stopped.discard();
    let overdue = Arc::new(RunJob::default());
    overdue.bound(Duration::ZERO);
    for run_job in [stopped, overdue] {
        engine.set_run_job(run_job);
        let refused = job(&engine, &["pcb", "export", "ipcd356", "-o", "out/a.d356", "t.kicad_pcb"]).unwrap_err();
        assert!(refused.contains("no output was published"), "{refused}");
        assert_eq!(project.files(), before);
    }
}

#[test]
fn contract_a_job_never_replaces_a_file() {
    let project = Project::new("{}");
    let engine = project.open();
    let target = project.dir.join("a.d356");
    std::fs::write(&target, "the user's own file").unwrap();
    let refused = job(&engine, &["pcb", "export", "ipcd356", "-o", "a.d356", "t.kicad_pcb"]).unwrap_err();
    assert!(refused.contains("already exists"), "{refused}");
    let staged = project.base.join("staged");
    std::fs::write(&staged, "new bytes").unwrap();
    publish(&staged, &target).unwrap_err();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "the user's own file");
}

#[test]
fn contract_a_job_path_cannot_leave_the_project() {
    let project = Project::new("{}");
    let outside = project.base.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("t.kicad_pcb"), BOARD).unwrap();
    std::fs::write(project.dir.join("other.kicad_pcb"), BOARD).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, project.dir.join("link")).unwrap();
    let engine = project.open();
    let absolute = outside.join("x.d356").to_string_lossy().into_owned();
    let mut outputs = vec!["../x.d356", absolute.as_str(), ".kelvin/x.d356", ".git/x.d356", "${HOME}/x.d356", "~/x.d356", "a/../../x.d356"];
    if cfg!(unix) {
        outputs.push("link/x.d356");
    }
    let before = project.files();
    for output in outputs {
        job(&engine, &["pcb", "export", "ipcd356", "-o", output, "t.kicad_pcb"]).unwrap_err();
        assert_eq!(project.files(), before, "{output}");
    }
    let elsewhere = outside.join("t.kicad_pcb").to_string_lossy().into_owned();
    for input in [elsewhere.as_str(), "other.kicad_pcb"] {
        job(&engine, &["pcb", "export", "ipcd356", "-o", "x.d356", input]).unwrap_err();
        assert_eq!(project.files(), before, "{input}");
    }
}

#[test]
fn contract_only_the_listed_jobs_and_options_run() {
    let project = Project::new("{}");
    let engine = project.open();
    let before = project.files();
    let cases: [&[&str]; 15] = [
        &["pcb", "export", "step", "-o", "a.step", "t.kicad_pcb"],
        &["pcb", "export", "step", "--board-only", "--subst-models", "-o", "a.step", "t.kicad_pcb"],
        &["pcb", "export", "step", "--board-only", "--force", "-o", "a.step", "t.kicad_pcb"],
        &["pcb", "export", "glb", "--board-only", "-o", "a.glb", "t.kicad_pcb"],
        &["pcb", "export", "odb", "--compression", "none", "-o", "odb", "t.kicad_pcb"],
        &["pcb", "export", "odb", "--check-zones", "-o", "a.zip", "t.kicad_pcb"],
        &["jobset", "run", "-f", "t.kicad_jobset", "t.kicad_pro"],
        &["pcb", "export", "ipc2581", "--define-var", "A=B", "-o", "a.xml", "t.kicad_pcb"],
        &["pcb", "export", "ipc2581", "--drawing-sheet", "a.kicad_wks", "-o", "a.xml", "t.kicad_pcb"],
        &["pcb", "export", "ipc2581", "--compress", "-o", "a.xml", "t.kicad_pcb"],
        &["pcb", "export", "ipcd356", "--output=a.d356", "t.kicad_pcb"],
        &["pcb", "export", "ipcd356", "-o", "new.kicad_dru", "t.kicad_pcb"],
        &["pcb", "export", "ipcd356", "t.kicad_pcb"],
        &["sch", "export", "netlist", "--format", "spice", "-o", "a.cir", "t.kicad_sch"],
        &["sch", "export", "bom", "-o", "fp-lib-table", "t.kicad_sch"],
    ];
    for argv in cases {
        job(&engine, argv).unwrap_err();
        assert_eq!(project.files(), before, "{argv:?}");
    }
}

#[test]
fn contract_a_job_does_not_export_a_design_that_differs_from_the_disk() {
    let argv = ["pcb", "export", "ipcd356", "-o", "a.d356", "t.kicad_pcb"];
    let project = Project::new("{}");
    let mut engine = project.open();
    engine.apply_batch(&[Call { command: "board.set_page_settings".to_owned(), args: json!({ "title": "agent" }) }]).unwrap();
    let refused = job(&engine, &argv).unwrap_err();
    assert!(refused.contains("unsaved"), "{refused}");
    let engine = project.open();
    std::fs::write(project.dir.join("t.kicad_pcb"), BOARD.replace("10k", "22k")).unwrap();
    let refused = job(&engine, &argv).unwrap_err();
    assert!(refused.contains("changed on disk"), "{refused}");
    assert!(!project.dir.join("a.d356").exists());
}

#[test]
fn contract_a_preflight_passes_an_unsaved_design_writes_nothing_and_still_refuses_an_existing_output() {
    let project = Project::new("{}");
    let mut engine = project.open();
    engine.apply_batch(&[Call { command: "board.set_page_settings".to_owned(), args: json!({ "title": "agent" }) }]).unwrap();
    let request = json!({ "args": { "argv": ["pcb", "export", "ipcd356", "-o", "out/a.d356", "t.kicad_pcb"] }, "preflight": true });
    let before = project.files();
    let checked = run(Some(&engine), Level::Project, &request).unwrap();
    assert!(checked["would_write"][0].as_str().unwrap().ends_with("a.d356"), "{checked}");
    assert_eq!(project.files(), before);
    std::fs::create_dir(project.dir.join("out")).unwrap();
    std::fs::write(project.dir.join("out/a.d356"), "the user's own file").unwrap();
    let refused = run(Some(&engine), Level::Project, &request).unwrap_err();
    assert!(refused.contains("already exists"), "{refused}");
}

#[test]
fn contract_a_job_needs_level_project_and_a_check_writes_nothing() {
    let project = Project::new("{}");
    let engine = project.open();
    let request = json!({ "args": { "argv": ["pcb", "export", "ipcd356", "-o", "out/a.d356", "t.kicad_pcb"] }, "check": true });
    let before = project.files();
    let refused = run(Some(&engine), Level::Design, &request).unwrap_err();
    assert!(refused.contains("needs level project"), "{refused}");
    let checked = run(Some(&engine), Level::Project, &request).unwrap();
    assert!(checked["would_write"][0].as_str().unwrap().ends_with("a.d356"), "{checked}");
    assert_eq!(project.files(), before);
}

#[test]
fn contract_a_project_drawing_sheet_outside_the_folder_stops_the_pdf() {
    let project = Project::new(r#"{"schematic":{"page_layout_descr_file":"../secret.kicad_wks"}}"#);
    let engine = project.open();
    let refused = job(&engine, &["sch", "export", "pdf", "-o", "a.pdf", "t.kicad_sch"]).unwrap_err();
    assert!(refused.contains("drawing sheet"), "{refused}");
    assert!(!project.dir.join("a.pdf").exists());
}
