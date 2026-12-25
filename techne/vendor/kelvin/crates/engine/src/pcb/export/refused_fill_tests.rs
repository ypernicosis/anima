use std::fs;
use std::path::Path;

use super::jobs::{JobOutcome, OK};
use crate::jobs::{ExportPcbGerbers, ExportPcbOdb, ExportPcbSvg, Job, PcbDrc};

const BROKEN_RULES: &str = "(version 1)\n(rule \"broken\" (constraint clearance (min";

const BOARD: &str = "(kicad_pcb (version 20260206) (generator \"pcbnew\") (generator_version \"10.0\") (general (thickness 1.6)) (paper \"A4\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (setup (pad_to_mask_clearance 0)) (net 0 \"\") (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) (zone (net 0) (net_name \"\") (layer \"F.Cu\") (uuid \"eeeeeeee-0000-4000-8000-0000000000a1\") (hatch edge 0.5) (connect_pads (clearance 0.5)) (min_thickness 0.25) (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts (xy 2 2) (xy 10 2) (xy 10 10) (xy 2 10)))))";

fn messages(outcome: &JobOutcome) -> String {
    outcome.reporter.messages.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("")
}

fn files_under(directory: &Path) -> usize {
    fs::read_dir(directory).map_or(0, |entries| entries.flatten().map(|entry| if entry.path().is_dir() { files_under(&entry.path()) } else { 1 }).sum())
}

fn refuses_before_any_output(name: &str, run: impl Fn(&Path, &Path) -> JobOutcome) {
    let dir = crate::test_ref::scratch(name);
    let board = dir.join("b.kicad_pcb");
    fs::write(&board, BOARD).unwrap();
    let output = dir.join("out").join("result");
    let control = run(&board, &output);
    assert!(!messages(&control).contains("custom rules do not compile"), "{name}: {}", messages(&control));
    assert!(files_under(&dir.join("out")) > 0 || output.is_file(), "{name}: with rules that compile the job writes its output");
    fs::remove_dir_all(dir.join("out")).unwrap();
    fs::write(&board, BOARD).unwrap();
    fs::write(dir.join("b.kicad_dru"), BROKEN_RULES).unwrap();
    let refused = run(&board, &output);
    assert_ne!(refused.code, OK, "{name}");
    assert!(messages(&refused).contains("custom rules do not compile"), "{name}: {}", messages(&refused));
    assert_eq!(files_under(&dir.join("out")), 0, "{name}: nothing is written to the output");
    assert_eq!(fs::read_to_string(&board).unwrap(), BOARD, "{name}: the board file is as it was");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_drc_job_that_cannot_refill_zones_stops_before_its_report_and_its_saved_board() {
    refuses_before_any_output("refused-drc", |board, output| {
        let mut job = PcbDrc::default();
        job.rc.filename = board.to_string_lossy().into_owned();
        job.base.output_path = output.to_string_lossy().into_owned();
        job.parity = false;
        job.refill_zones = true;
        job.save_board = true;
        crate::pcb::drc::job::run(&Job::PcbDrc(job)).expect("the job runs here")
    });
}

#[test]
fn a_plot_job_that_cannot_refill_zones_stops_before_it_plots() {
    refuses_before_any_output("refused-svg", |board, output| {
        let mut job = ExportPcbSvg::default();
        job.plot.filename = board.to_string_lossy().into_owned();
        job.plot.arg_layers = Some("F.Cu".to_string());
        job.plot.check_zones_before_plot = true;
        job.base.output_path = format!("{}.svg", output.to_string_lossy());
        let outcome = crate::pcb::plot::jobs::run(&Job::ExportPcbSvg(job)).expect("the job runs here");
        let _ = fs::rename(format!("{}.svg", output.to_string_lossy()), output);
        outcome
    });
    refuses_before_any_output("refused-gerbers", |board, output| {
        let mut job = ExportPcbGerbers::default();
        job.plot.filename = board.to_string_lossy().into_owned();
        job.plot.arg_layers = Some("F.Cu".to_string());
        job.plot.check_zones_before_plot = true;
        job.base.output_path = output.to_string_lossy().into_owned();
        crate::pcb::plot::jobs::run(&Job::ExportPcbGerbers(job)).expect("the job runs here")
    });
}

#[test]
fn an_odb_export_that_cannot_refill_zones_stops_before_it_exports() {
    refuses_before_any_output("refused-odb", |board, output| {
        let mut job = ExportPcbOdb::default();
        job.filename = board.to_string_lossy().into_owned();
        job.check_zones_before_export = true;
        job.base.output_path = format!("{}.zip", output.to_string_lossy());
        let outcome = super::jobs::run(&Job::ExportPcbOdb(job)).expect("the job runs here");
        let _ = fs::rename(format!("{}.zip", output.to_string_lossy()), output);
        outcome
    });
}
