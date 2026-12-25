use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use kelvin_engine::core::job::Job as RunJob;
use kelvin_engine::core::{DocId, Engine};
use kelvin_engine::jobs::{Export3dFormat, Job, OdbCompression, PosFormat, SchNetlistFormat, SchPlotFormat, StatsFormat};
use kelvin_engine::project::backup::sha256_hex;
use kelvin_plugins::{Failure, Level};
use serde_json::{Value, json};

use super::argparse::is_positional;
use super::{Outcome, PROGRAM_NAME, execute_to_job, finish};

pub const NAME: &str = "job.run";

const LOG_LINES: usize = 20;
const LOG_LINE_BYTES: usize = 300;
const BARE_BOARD: &str = "bare board: component 3D models are not in this file";

struct Export {
    words: [&'static str; 3],
    board: bool,
    valued: &'static [&'static str],
    flags: &'static [&'static str],
}

const EXPORTS: &[Export] = &[
    Export {
        words: ["pcb", "export", "ipc2581"],
        board: true,
        valued: &["--precision", "--version", "--units", "--bom-col-int-id", "--bom-col-mfg-pn", "--bom-col-mfg", "--bom-col-dist-pn", "--bom-col-dist", "--bom-rev"],
        flags: &["--compress"],
    },
    Export { words: ["pcb", "export", "ipcd356"], board: true, valued: &[], flags: &[] },
    Export { words: ["pcb", "export", "odb"], board: true, valued: &["--precision", "--compression", "--units", "--variant"], flags: &[] },
    Export {
        words: ["pcb", "export", "step"],
        board: true,
        valued: &["--user-origin", "--min-distance", "--net-filter"],
        flags: &["--board-only", "--grid-origin", "--drill-origin", "--no-board-body", "--cut-vias-in-body", "--include-tracks", "--include-pads", "--include-zones", "--include-inner-copper", "--include-silkscreen", "--include-soldermask", "--fuse-shapes", "--fill-all-vias", "--no-extra-pad-thickness", "--no-optimize-step"],
    },
    Export { words: ["pcb", "export", "gencad"], board: true, valued: &[], flags: &["-f", "--flip-bottom-pads", "--unique-pins", "--unique-footprints", "--use-drill-origin", "--store-origin-coord"] },
    Export {
        words: ["pcb", "export", "pos"],
        board: true,
        valued: &["--side", "--format", "--units", "--variant"],
        flags: &["--bottom-negate-x", "--use-drill-file-origin", "--smd-only", "--exclude-fp-th", "--exclude-dnp", "--gerber-board-edge"],
    },
    Export { words: ["pcb", "export", "stats"], board: true, valued: &["--format", "--units"], flags: &["--exclude-footprints-without-pads", "--subtract-holes-from-board", "--subtract-holes-from-copper"] },
    Export { words: ["sch", "export", "netlist"], board: false, valued: &["--format", "--variant"], flags: &[] },
    Export {
        words: ["sch", "export", "bom"],
        board: false,
        valued: &["--variant", "--preset", "--format-preset", "--fields", "--labels", "--group-by", "--sort-field", "--sort-asc", "--filter", "--field-delimiter", "--string-delimiter", "--ref-delimiter", "--ref-range-delimiter"],
        flags: &["--keep-tabs", "--keep-line-breaks", "--exclude-dnp"],
    },
    Export { words: ["sch", "export", "python-bom"], board: false, valued: &[], flags: &[] },
    Export {
        words: ["sch", "export", "pdf"],
        board: false,
        valued: &["--variant", "-t", "--theme", "--default-font", "--pages"],
        flags: &["-b", "--black-and-white", "-e", "--exclude-drawing-sheet", "--draw-hop-over", "--exclude-pdf-property-popups", "--exclude-pdf-hierarchical-links", "--exclude-pdf-metadata", "-n", "--no-background-color"],
    },
];

fn refused(cause: impl Into<String>, hint: &str) -> String {
    Failure::new("job refused", NAME, cause.into(), hint).to_string()
}

pub(crate) fn doc() -> kelvin_engine::ax::Doc {
    kelvin_engine::ax::Doc {
        name: NAME.to_owned(),
        via: "plan",
        about: format!("Export one file from the saved design in a do plan, alone or after code or setup with save: true. Use a new project-relative output path. Supported jobs: {}. step needs --board-only (no component models); odb writes one .zip or .tgz.", offered()),
        args: vec![kelvin_engine::ax::DocArg {
            name: "argv".into(),
            need: "required",
            kind: "string[]".into(),
            about: r#"Example: ["sch","export","pdf","-o","out/review.pdf","board.kicad_sch"]. Preview checks paths without writing."#.into(),
        }],
    }
}

pub(crate) fn example(query: &str) -> Option<String> {
    let lower = query.to_ascii_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |word| words.contains(&word);
    let action = words.iter().find(|w| matches!(**w, "import" | "check" | "inspect" | "review" | "export" | "generate" | "output" | "write" | "produce" | "save"));
    if !matches!(action, Some(&("export" | "generate" | "output" | "write" | "produce" | "save"))) {
        return None;
    }
    let joined = words.join(" ");
    let ipc_netlist = has("ipcd356") || joined.contains("ipc d 356") || joined.contains("ipc d356");
    let mut choices = EXPORTS.iter().filter(|export| {
        let specific = match export.words[2] {
            "ipc2581" => joined.contains("ipc 2581"),
            "ipcd356" => ipc_netlist,
            "netlist" if ipc_netlist => return false,
            "pos" => (has("placement") && (has("file") || has("csv") || has("export"))) || joined.contains("pick and place"),
            "stats" => has("statistics"),
            "bom" => !has("python") && (has("bom") || joined.contains("bill of materials")),
            "python-bom" => has("python") && has("bom"),
            _ => false,
        };
        specific || (export.words[2] != "bom" && has(export.words[2]))
    });
    let job = choices.next()?;
    if choices.next().is_some() || (!job.board && (has("board") || has("pcb"))) || (job.board && (has("sch") || has("schematic"))) {
        return None;
    }
    let mut argv = job.words.to_vec();
    let file = match job.words[2] {
        "step" => { argv.push("--board-only"); "out/board.step" }
        "odb" => "out/board.zip",
        "ipc2581" => "out/board.xml",
        "ipcd356" => "out/board.d356",
        "gencad" => "out/board.cad",
        "pos" => { argv.extend(["--format", "csv"]); "out/positions.csv" }
        "stats" => { argv.extend(["--format", "json"]); "out/stats.json" }
        "netlist" => "out/design.net",
        "pdf" => "out/design.pdf",
        "bom" => "out/bom.csv",
        "python-bom" => "out/bom.xml",
        _ => return None,
    };
    argv.extend(["-o", file, if job.board { "design.kicad_pcb" } else { "design.kicad_sch" }]);
    let args = json!({"argv":argv});
    let note = if job.words[2] == "step" { " Board only, without component models." } else { "" };
    Some(format!(r#"Saved standalone design, new output path. Substitute your filename in do {{plan:[{{command:"job.run",args:{args}}}]}}.{note}"#))
}

fn offered() -> String {
    EXPORTS.iter().map(|export| export.words.join(" ")).collect::<Vec<_>>().join(", ")
}

struct Request {
    export: &'static Export,
    options: Vec<String>,
    input: String,
    output: String,
}

fn request(args: &Value) -> Result<Request, String> {
    let shape = || refused("args is {argv: [text, ...]} and nothing else", "example: {argv: [\"pcb\", \"export\", \"ipcd356\", \"-o\", \"out/board.d356\", \"board.kicad_pcb\"]}");
    let map = args.as_object().filter(|map| map.len() == 1).ok_or_else(shape)?;
    let argv: Vec<&str> = map.get("argv").and_then(Value::as_array).ok_or_else(shape)?.iter().map(Value::as_str).collect::<Option<_>>().ok_or_else(shape)?;
    let export = EXPORTS
        .iter()
        .find(|export| argv.get(..3).is_some_and(|words| words == export.words))
        .ok_or_else(|| refused("this job is not offered in a plan", &format!("offered: {}. Fabrication files are kelvin.export; anything else is the kelvin command line", offered())))?;
    let (mut options, mut input, mut output) = (Vec::new(), None, None);
    let mut rest = argv[3..].iter().copied();
    while let Some(word) = rest.next() {
        let mut value = || rest.next().filter(|value| is_positional(value)).ok_or_else(|| refused(format!("{word} takes a value"), "give the value as the next item"));
        if matches!(word, "-o" | "--output") {
            if output.replace(value()?.to_owned()).is_some() {
                return Err(refused("the output is given twice", "give -o once"));
            }
        } else if export.valued.contains(&word) {
            options.extend([word.to_owned(), value()?.to_owned()]);
        } else if export.flags.contains(&word) {
            options.push(word.to_owned());
        } else if is_positional(word) {
            if input.replace(word.to_owned()).is_some() {
                return Err(refused("a job takes one input file", "remove the extra item"));
            }
        } else {
            let allowed: Vec<&str> = export.valued.iter().chain(export.flags).copied().collect();
            return Err(refused(format!("the option {word} is not allowed in a plan"), &format!("allowed beside -o: {}", if allowed.is_empty() { "none".to_owned() } else { allowed.join(" ") })));
        }
    }
    let input = input.ok_or_else(|| refused("no input file", "name the open board or root schematic"))?;
    let output = output.ok_or_else(|| refused("no output file", "give -o with a new file inside the project folder"))?;
    Ok(Request { export, options, input, output })
}

pub(crate) fn output_of(args: &Value) -> Result<String, String> {
    request(args).map(|request| request.output)
}

fn confine(root: &Path, given: &str) -> Result<PathBuf, String> {
    let text = given.replace('\\', "/");
    let inside = "name a file inside the project folder, relative to it";
    if text.is_empty() || text.contains(['$', '%', '{']) || text.starts_with('~') {
        return Err(refused(format!("{given:?} is empty or holds a variable"), inside));
    }
    let path = Path::new(&text);
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(refused(format!("{given} holds '..'"), inside));
    }
    let joined = root.join(path);
    let outside = || refused(format!("{given} is outside the project folder"), inside);
    let real_root = fs::canonicalize(root).map_err(|error| refused(format!("the project folder cannot be read: {error}"), inside))?;
    let existing = joined.ancestors().find(|ancestor| ancestor.symlink_metadata().is_ok()).ok_or_else(outside)?;
    let real = fs::canonicalize(existing).map_err(|_| outside())?;
    let below = real.strip_prefix(&real_root).map_err(|_| outside())?;
    let rest = joined.strip_prefix(existing).map_err(|_| outside())?;
    for part in below.components().chain(rest.components()) {
        let name = part.as_os_str().to_string_lossy().to_lowercase();
        let name = name.trim_end_matches(['.', ' ']);
        if matches!(name, ".git" | ".kelvin") || name.contains(':') {
            return Err(refused(format!("{given} names {name}, which a job does not write"), inside));
        }
    }
    Ok(joined)
}

fn project_root(engine: &Engine) -> Result<PathBuf, String> {
    let dir = &engine.design().dir;
    let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
    std::path::absolute(dir).map_err(|error| refused(format!("the project folder has no absolute path: {error}"), "open the project by its full path"))
}

fn open_input(engine: &Engine, root: &Path, export: &Export, given: &str) -> Result<PathBuf, String> {
    let design = engine.design();
    let open = if export.board {
        design.board.as_ref().map(|(path, _)| path.clone())
    } else {
        design.schematic.as_ref().map(|_| design.file(DocId::Screen(0)).to_path_buf())
    };
    let kind = if export.board { "board" } else { "root schematic" };
    let open = open.ok_or_else(|| refused(format!("the open design has no {kind}"), "open a project that has one"))?;
    let input = confine(root, given)?;
    let (asked, held) = (fs::canonicalize(&input), fs::canonicalize(&open));
    match (asked, held) {
        (Ok(asked), Ok(held)) if asked == held => Ok(input),
        _ => Err(refused(format!("{given} is not the {kind} of the open design"), &format!("the input is {}", open.display()))),
    }
}

fn saved(engine: &Engine) -> Result<(), String> {
    if !engine.modified().is_empty() || engine.project_modified() || engine.drc_rules_modified() {
        return Err(refused("the design has unsaved changes and a job reads the saved files", "save in its own do call, then run the job"));
    }
    if let Some(changed) = engine.disk_changes().first() {
        return Err(refused(format!("{} changed on disk since it was opened", changed.display()), "open the project again, then run the job"));
    }
    Ok(())
}

fn drawing_sheet_inside(root: &Path, input: &Path) -> Result<(), String> {
    let project = input.with_extension("kicad_pro");
    let text = match fs::read_to_string(&project) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(refused(format!("{}: {error}", project.display()), "the project file names the drawing sheet")),
    };
    let settings: Value = serde_json::from_str(&text).map_err(|error| refused(format!("{}: {error}", project.display()), "the project file names the drawing sheet"))?;
    match settings["schematic"]["page_layout_descr_file"].as_str() {
        None | Some("") => Ok(()),
        Some(name) if name.starts_with("kicad-embed://") => Ok(()),
        Some(name) => confine(root, name).map(|_| ()).map_err(|_| refused(format!("the project's drawing sheet {name} is outside the project folder or holds a variable"), "copy the sheet into the project, or use the kelvin command line")),
    }
}

fn extensions(job: &Job) -> Result<&'static [&'static str], &'static str> {
    Ok(match job {
        Job::ExportPcbIpc2581(job) if job.compress => &["zip"],
        Job::ExportPcbIpc2581(_) => &["xml"],
        Job::ExportPcbIpcd356(_) => &["d356", "ipc"],
        Job::ExportPcbOdb(job) => match job.compression_mode {
            OdbCompression::Zip => &["zip"],
            OdbCompression::Tgz => &["tgz"],
            OdbCompression::None => return Err("--compression is zip or tgz; a job does not write a folder"),
        },
        Job::ExportPcb3d(job) if job.format == Export3dFormat::Step && job.board_only => &["step", "stp"],
        Job::ExportPcb3d(_) => return Err("give --board-only: component models are files anywhere on disk; use the kelvin command line for them"),
        Job::ExportPcbGencad(_) => &["cad"],
        Job::ExportPcbPos(job) => match job.format {
            PosFormat::Ascii => &["pos"],
            PosFormat::Csv => &["csv"],
            PosFormat::Gerber => &["gbr"],
        },
        Job::ExportPcbStats(job) if job.format == StatsFormat::Json => &["json"],
        Job::ExportPcbStats(_) => &["rpt", "txt"],
        Job::ExportSchNetlist(job) => match job.format {
            SchNetlistFormat::KicadSexpr | SchNetlistFormat::OrcadPcb2 => &["net"],
            SchNetlistFormat::KicadXml => &["xml"],
            SchNetlistFormat::Cadstar => &["frp"],
            SchNetlistFormat::Pads => &["asc"],
            SchNetlistFormat::Allegro => &["txt"],
            SchNetlistFormat::Spice | SchNetlistFormat::SpiceModel => return Err("this format reads files outside the design; use the kelvin command line"),
        },
        Job::ExportSchBom(_) => &["csv", "tsv", "txt"],
        Job::ExportSchPythonBom(_) => &["xml"],
        Job::ExportSchPlot(job) if job.plot.plot_format == SchPlotFormat::Pdf => &["pdf"],
        _ => return Err("use the kelvin command line"),
    })
}

struct Ready {
    command: String,
    parsed: Outcome,
    input: PathBuf,
    output: PathBuf,
    staging: PathBuf,
}

fn ready(engine: &Engine, args: &Value, reads_disk: bool) -> Result<(Ready, Job), String> {
    let Request { export, options, input, output } = request(args)?;
    if reads_disk {
        saved(engine)?;
    }
    let root = project_root(engine)?;
    let input = open_input(engine, &root, export, &input)?;
    let target = confine(&root, &output)?;
    let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else { return Err(refused(format!("{output} names no file"), "give -o with a file name")) };
    if target.symlink_metadata().is_ok() {
        return Err(refused(format!("{output} already exists"), "a job never overwrites; give a new file name"));
    }
    if parent.ancestors().find(|ancestor| ancestor.symlink_metadata().is_ok()).is_some_and(|ancestor| !ancestor.is_dir()) {
        return Err(refused(format!("a parent of {output} is a file"), "give a folder path"));
    }
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let staging = parent.join(format!(".kelvin-job-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let staged = staging.join(name).to_string_lossy().into_owned();
    if staged.contains(['$', '%', '{']) {
        return Err(refused("the project folder's path holds $, % or {, which a job would expand", "use the kelvin command line"));
    }
    let mut argv = vec![PROGRAM_NAME.to_owned()];
    argv.extend(export.words.map(str::to_owned));
    argv.extend(options);
    argv.extend(["-o".to_owned(), staged, input.to_string_lossy().into_owned()]);
    let (parsed, job) = execute_to_job(&argv);
    let job = job.ok_or_else(|| refused(format!("the arguments were refused with code {}: {}{}", parsed.code, parsed.stderr, parsed.stdout.lines().next().unwrap_or_default()), "check the option values"))?;
    let not_allowed = |hint: &str| refused(format!("{output} is not an allowed output of this job"), hint);
    let allowed = extensions(&job).map_err(not_allowed)?;
    if !target.extension().is_some_and(|extension| allowed.iter().any(|allowed| extension.eq_ignore_ascii_case(allowed))) {
        return Err(not_allowed(&format!("the output ends in .{}", allowed.join(" or ."))));
    }
    if matches!(job, Job::ExportSchPlot(_)) {
        drawing_sheet_inside(&root, &input)?;
    }
    Ok((Ready { command: export.words.join(" "), parsed, input, output: target, staging }, job))
}

fn publish(staged: &Path, target: &Path) -> Result<(), String> {
    let failed = |error: io::Error| refused(format!("{} was not written: {error}", target.display()), "an existing file is never replaced");
    match fs::hard_link(staged, target) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(failed(error)),
        Err(_) => {}
    }
    let mut from = File::open(staged).map_err(failed)?;
    let mut to = OpenOptions::new().write(true).create_new(true).open(target).map_err(failed)?;
    match io::copy(&mut from, &mut to).and_then(|_| to.sync_all()) {
        Ok(()) => Ok(()),
        Err(error) => match fs::remove_file(target) {
            Ok(()) => Err(failed(error)),
            Err(left) => Err(refused(format!("{error}; a partial {} remains: {left}", target.display()), "inspect and delete it")),
        },
    }
}

fn hash_of(path: &Path) -> Result<(String, usize), String> {
    let bytes = fs::read(path).map_err(|error| refused(format!("{}: {error}", path.display()), "the file must be readable"))?;
    Ok((sha256_hex(&bytes), bytes.len()))
}

fn log_of(outcome: &Outcome, staging: &Path, parent: &Path) -> Vec<String> {
    let shown = |path: &Path| path.to_string_lossy().into_owned();
    let (from, to) = (shown(staging), shown(parent));
    outcome
        .stdout
        .lines()
        .chain(outcome.stderr.lines())
        .filter(|line| !line.is_empty())
        .take(LOG_LINES)
        .map(|line| {
            let line = line.replace(&from, &to).replace(&from.replace('/', "\\"), &to);
            line[..line.floor_char_boundary(LOG_LINE_BYTES)].to_owned()
        })
        .collect()
}

fn staged_job(ready: &Ready, job: &Job, run: &RunJob) -> Result<Value, String> {
    let (source, _) = hash_of(&ready.input)?;
    let outcome = finish(ready.parsed.clone(), job);
    let parent = ready.output.parent().unwrap_or(Path::new(""));
    let log = log_of(&outcome, &ready.staging, parent);
    if outcome.code != 0 {
        return Err(refused(format!("{} failed with code {}: {}", ready.command, outcome.code, log.join(" | ")), "no output was published"));
    }
    if hash_of(&ready.input)?.0 != source {
        return Err(refused("the input changed while the job read it", "no output was published; run the job again"));
    }
    let made: Vec<PathBuf> = fs::read_dir(&ready.staging).and_then(|entries| entries.map(|entry| entry.map(|entry| entry.path())).collect::<io::Result<Vec<PathBuf>>>()).map_err(|error| refused(format!("the job's folder cannot be read: {error}"), "no output was published"))?;
    let [staged] = made.as_slice() else { return Err(refused(format!("{} wrote {} files where one was asked: {}", ready.command, made.len(), log.join(" | ")), "no output was published")) };
    if staged.file_name() != ready.output.file_name() || !staged.symlink_metadata().is_ok_and(|data| data.is_file()) {
        return Err(refused(format!("{} did not write the named file", ready.command), "no output was published"));
    }
    let (sha256, bytes) = hash_of(staged)?;
    if run.cancelled() {
        return Err(refused("the call was stopped or passed its limit while the job ran", "no output was published; do takes limit: up to 900"));
    }
    publish(staged, &ready.output)?;
    Ok(json!({
        "job": ready.command,
        "written": [{ "path": ready.output, "bytes": bytes, "sha256": sha256 }],
        "source": { "path": ready.input, "sha256": source },
        "log": log,
    }))
}

fn perform(ready: Ready, job: Job, run: &RunJob) -> Result<Value, String> {
    let parent = ready.output.parent().unwrap_or(Path::new(""));
    let missing: Vec<PathBuf> = parent.ancestors().take_while(|folder| folder.symlink_metadata().is_err()).map(Path::to_path_buf).collect();
    let settings = ready.input.with_extension("kicad_prl");
    let had_settings = settings.symlink_metadata().is_ok();
    let cannot = |error: io::Error| refused(format!("the output folder cannot be made: {error}"), "check the folder's permissions");
    fs::create_dir_all(parent).map_err(cannot)?;
    fs::create_dir(&ready.staging).map_err(cannot)?;
    let mut result = staged_job(&ready, &job, run);
    let mut left = Vec::new();
    if let Err(error) = fs::remove_dir_all(&ready.staging) {
        left.push(format!("the temporary folder {} remains: {error}", ready.staging.display()));
    }
    if result.is_err() {
        for folder in &missing {
            if let Err(error) = fs::remove_dir(folder) {
                left.push(format!("the new folder {} remains: {error}", folder.display()));
                break;
            }
        }
    }
    let new_settings = !had_settings && settings.symlink_metadata().is_ok();
    match &mut result {
        Ok(reply) => {
            if new_settings && let Some(written) = reply["written"].as_array_mut() {
                written.push(json!({ "path": settings, "note": "KiCad's local settings, made by loading the project" }));
            }
            if !left.is_empty() {
                reply["left"] = json!(left);
            }
        }
        Err(error) => {
            if new_settings {
                left.push(format!("loading the project made {}", settings.display()));
            }
            if !left.is_empty() {
                *error = format!("{error} {}", left.join("; "));
            }
        }
    }
    result
}

pub fn run(engine: Option<&Engine>, level: Level, request: &Value) -> Result<Value, String> {
    level.require(Level::Project, NAME).map_err(|failure| failure.to_string())?;
    let engine = engine.ok_or_else(|| refused("no project is open", "open the project first"))?;
    let preflight = request["preflight"] == true;
    let (ready, job) = ready(engine, &request["args"], !preflight)?;
    let bare = matches!(job, Job::ExportPcb3d(_));
    let mut reply = if preflight || request["check"] == true { json!({ "job": ready.command, "would_write": [ready.output], "source": ready.input }) } else { perform(ready, job, &engine.run_job())? };
    if bare {
        reply["note"] = json!(BARE_BOARD);
    }
    Ok(reply)
}

#[cfg(test)]
#[path = "bounded_tests.rs"]
mod tests;
