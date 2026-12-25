use std::alloc::{GlobalAlloc, Layout, System};
use std::mem::{size_of, take};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::connectivity::build_connectivity;
use kelvin_engine::pcb::footprint::Footprint;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::pad::Pad;
use kelvin_engine::pcb::padstack::{CopperLayerProps, Padstack};
use kelvin_engine::pcb::polyline::LineChain;
use kelvin_engine::pcb::shape::Shape;
use kelvin_engine::pcb::text::{EdaText, Field, Text};
use kelvin_engine::pcb::track::{BoardTrack, Track, Via};
use kelvin_engine::pcb::zone::{Zone, ZoneFill};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);
static COUNTING: AtomicBool = AtomicBool::new(true);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !COUNTING.load(Relaxed) {
            return unsafe { System.alloc(layout) };
        }
        let live = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(live, Relaxed);
        COUNT.fetch_add(1, Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if !COUNTING.load(Relaxed) {
            return unsafe { System.dealloc(ptr, layout) };
        }
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if !COUNTING.load(Relaxed) {
            return unsafe { System.realloc(ptr, layout, new_size) };
        }
        if new_size >= layout.size() {
            let live = LIVE.fetch_add(new_size - layout.size(), Relaxed) + new_size - layout.size();
            PEAK.fetch_max(live, Relaxed);
        } else {
            LIVE.fetch_sub(layout.size() - new_size, Relaxed);
        }
        COUNT.fetch_add(1, Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn mb(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

fn live() -> usize {
    LIVE.load(Relaxed)
}

fn freed<T>(value: T) -> usize {
    let before = live();
    drop(value);
    before - live()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("sizes") {
        for (name, size) in [
            ("Board", size_of::<Board>()),
            ("Footprint", size_of::<Footprint>()),
            ("Pad", size_of::<Pad>()),
            ("Padstack", size_of::<Padstack>()),
            ("CopperLayerProps", size_of::<CopperLayerProps>()),
            ("Field", size_of::<Field>()),
            ("Text", size_of::<Text>()),
            ("EdaText", size_of::<EdaText>()),
            ("Drawing", size_of::<Drawing>()),
            ("Shape", size_of::<Shape>()),
            ("BoardTrack", size_of::<BoardTrack>()),
            ("Track", size_of::<Track>()),
            ("Via", size_of::<Via>()),
            ("Zone", size_of::<Zone>()),
            ("ZoneFill", size_of::<ZoneFill>()),
            ("LineChain", size_of::<LineChain>()),
            ("String", size_of::<String>()),
            ("Dimension", size_of::<kelvin_engine::pcb::dimension::Dimension>()),
            ("Target", size_of::<kelvin_engine::pcb::target::Target>()),
            ("TextBox", size_of::<kelvin_engine::pcb::textbox::TextBox>()),
            ("ReferenceImage", size_of::<kelvin_engine::pcb::image::ReferenceImage>()),
            ("Table", size_of::<kelvin_engine::pcb::table::Table>()),
            ("Barcode", size_of::<kelvin_engine::pcb::barcode::Barcode>()),
        ] {
            println!("| {name} | {size} |");
        }
        return;
    }
    if args.first().map(String::as_str) == Some("ipc") {
        let stage = |stage: &str| {
            println!("{stage}: live {}, peak since last {}", mb(live()), mb(PEAK.load(Relaxed)));
            PEAK.store(live(), Relaxed);
        };
        let mut reporter = kelvin_engine::pcb::export::Reporter::default();
        let (mut board, file) = kelvin_engine::pcb::export::jobs::get_board(&args[1], &mut reporter).expect("a board");
        stage("board");
        let connectivity = build_connectivity(&mut board);
        stage("connectivity");
        let options = kelvin_engine::pcb::export::ipc2581::Ipc2581Options {
            units: kelvin_engine::jobs::Ipc2581Units::Mm,
            precision: 6,
            version: kelvin_engine::jobs::Ipc2581Version::C,
            oem_ref: String::new(),
            mpn: String::new(),
            mfg: String::new(),
            dist: String::new(),
            distpn: String::new(),
            bom_rev: String::new(),
        };
        let now = kelvin_engine::pcb::export::DateTime::now();
        let (xml, _) = kelvin_engine::pcb::export::ipc2581::write_ipc2581(&board, &connectivity, &file.name(), &options, &now);
        drop(connectivity);
        drop(board);
        stage("tree, board dropped");
        let xml = xml.text();
        println!("xml {}", mb(xml.len()));
        stage("end");
        return;
    }
    if args.first().map(String::as_str) == Some("drc") {
        let started = Instant::now();
        let mut drc = kelvin_engine::pcb::drc::job::DrcBoard::load(std::path::Path::new(&args[1])).expect("a board");
        drc.connectivity = build_connectivity(&mut drc.board);
        drc.rebuild_connectivity();
        println!("loaded {:.2} s, live {}", started.elapsed().as_secs_f64(), mb(live()));
        let base = live();
        let done = std::sync::atomic::AtomicBool::new(false);
        let samples = std::thread::scope(|scope| {
            let sampler = scope.spawn(|| {
                let mut samples = Vec::new();
                let started = Instant::now();
                while !done.load(Relaxed) {
                    PEAK.store(live(), Relaxed);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    samples.push((started.elapsed().as_secs_f64(), PEAK.load(Relaxed)));
                }
                samples
            });
            let expr = drc.expr_board();
            let engine = drc.engine(&expr);
            let options = kelvin_engine::pcb::drc::provider::RunOptions { units: kelvin_engine::libeval::units::EdaUnits::Mm, report_all_track_errors: false, test_footprints: false };
            let violations = kelvin_engine::pcb::drc::run::run_tests(&engine, &expr, &drc.state, options, None);
            done.store(true, Relaxed);
            println!("violations {}", violations.len());
            sampler.join().expect("the sampler ends")
        });
        let mut window = 0.0;
        let mut high = 0;
        for (at, peak) in samples {
            high = high.max(peak);
            if at >= window + 0.25 {
                println!("{window:6.2} s .. {at:6.2} s: peak over load {}", mb(high.saturating_sub(base)));
                window = at;
                high = 0;
            }
        }
        return;
    }
    if args.first().map(String::as_str) == Some("time") {
        let text = std::fs::read_to_string(&args[1]).expect("readable board");
        let runs: usize = args.get(2).and_then(|text| text.parse().ok()).unwrap_or(3);
        COUNTING.store(false, Relaxed);
        for _ in 0..runs {
            let started = Instant::now();
            let board = kelvin_engine::pcb::parse_board(&text).expect("a board");
            let parse = started.elapsed().as_secs_f64();
            let started = Instant::now();
            drop(board);
            println!("parse {parse:.3} s, drop {:.3} s", started.elapsed().as_secs_f64());
        }
        return;
    }
    if args.first().map(String::as_str) == Some("lex") {
        let text = std::fs::read_to_string(&args[1]).expect("readable board");
        for _ in 0..3 {
            let started = Instant::now();
            let mut lexer = kelvin_engine::pcb::lexer::Lexer::new(&text);
            let mut tokens = 0usize;
            while lexer.next_tok().expect("a token") != kelvin_engine::pcb::lexer::Tok::Eof {
                tokens += 1;
            }
            println!("lex {:.3} s, {tokens} tokens", started.elapsed().as_secs_f64());
        }
        return;
    }
    if args.first().map(String::as_str) == Some("clone") {
        clone_times(&args[1]);
        return;
    }
    if args.first().map(String::as_str) == Some("undo") {
        undo_memory(&args[1], args.get(2).and_then(|text| text.parse().ok()).unwrap_or(20));
        return;
    }
    let path = &args[0];
    let runs: usize = args.get(1).and_then(|text| text.parse().ok()).unwrap_or(1);
    for run in 0..runs {
        PEAK.store(live(), Relaxed);
        COUNT.store(0, Relaxed);
        let base = live();
        let started = Instant::now();
        let bytes = std::fs::read(path).expect("readable board");
        let read = started.elapsed().as_secs_f64();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        drop(bytes);
        let after_text = live() - base;
        let started = Instant::now();
        let mut board = kelvin_engine::pcb::parse_board(&text).expect("a board");
        let parse = started.elapsed().as_secs_f64();
        let allocations = COUNT.load(Relaxed);
        let parse_peak = PEAK.load(Relaxed) - base;
        drop(text);
        let model = live() - base;
        println!(
            "run {run}: read {read:.3} s, parse {parse:.3} s, text {}, peak during parse {}, model {}, allocations {allocations}",
            mb(after_text),
            mb(parse_peak),
            mb(model)
        );
        if run + 1 < runs {
            continue;
        }
        PEAK.store(live(), Relaxed);
        let started = Instant::now();
        let connectivity = build_connectivity(&mut board);
        println!(
            "connectivity {:.3} s, peak over model {}, connectivity data {}, triangulations {}",
            started.elapsed().as_secs_f64(),
            mb(PEAK.load(Relaxed) - base - model),
            mb(freed(connectivity)),
            mb(freed(take(&mut board.zone_triangulations)))
        );
        report(board);
    }
}

fn report(mut board: Board) {
    let footprints = take(&mut board.footprints);
    let pad_count: usize = footprints.iter().map(|fp| fp.pads.len()).sum();
    let mut fp_rows = [0usize; 8];
    let mut fp_spare = 0;
    let mut detail = [0usize; 5];
    let (mut drawing_count, mut shape_count, mut text_count, mut cached_texts, mut poly_points, mut poly_chains) = (0, 0, 0, 0, 0, 0);
    for mut fp in footprints {
        fp_spare += (fp.pads.capacity() - fp.pads.len()) * size_of::<Pad>() + (fp.drawings.capacity() - fp.drawings.len()) * size_of::<Drawing>() + (fp.fields.capacity() - fp.fields.len()) * size_of::<Field>();
        let mut pads = take(&mut fp.pads);
        for pad in &mut pads {
            fp_rows[0] += freed(take(&mut pad.padstack.copper_props));
            fp_rows[1] += freed(take(&mut pad.number)) + freed(take(&mut pad.pin_function)) + freed(take(&mut pad.pin_type));
        }
        fp_rows[2] += freed(pads);
        for field in &mut fp.fields {
            detail[0] += freed(field.text.base.render_cache.take());
        }
        fp_rows[3] += freed(take(&mut fp.fields));
        for drawing in &fp.drawings {
            drawing_count += 1;
            match drawing {
                Drawing::Shape(shape) => {
                    shape_count += 1;
                    poly_points += shape.base.poly.iter().flatten().map(|chain| chain.points.len()).sum::<usize>();
                    poly_chains += shape.base.poly.iter().map(Vec::len).sum::<usize>();
                }
                Drawing::Text(text) => {
                    text_count += 1;
                    if text.base.render_cache.is_some() {
                        cached_texts += 1;
                    }
                }
                _ => {}
            }
        }
        for drawing in &mut fp.drawings {
            match drawing {
                Drawing::Shape(shape) => detail[1] += freed(take(&mut shape.base.poly)),
                Drawing::Text(text) => detail[2] += freed(text.base.render_cache.take()),
                _ => {}
            }
        }
        fp_rows[4] += freed(take(&mut fp.drawings));
        detail[3] += freed(take(&mut fp.embedded_files));
        detail[4] += freed(take(&mut fp.path)) + freed(take(&mut fp.sheetname)) + freed(take(&mut fp.sheetfile)) + freed(take(&mut fp.lib_description)) + freed(take(&mut fp.keywords)) + freed(take(&mut fp.filters));
        fp_rows[5] += freed(take(&mut fp.models));
        fp_rows[6] += freed(take(&mut fp.zones));
        fp_rows[7] += freed(fp);
    }
    println!("footprints: pad copper_props {}, pad strings {}, pads rest {} ({pad_count} pads), fields {}, drawings {}, models {}, zones {}, footprint rest {}; spare capacity {}",
        mb(fp_rows[0]), mb(fp_rows[1]), mb(fp_rows[2]), mb(fp_rows[3]), mb(fp_rows[4]), mb(fp_rows[5]), mb(fp_rows[6]), mb(fp_rows[7]), mb(fp_spare));
    println!("footprint detail: field render caches {}, drawing polys {}, drawing text render caches {}, embedded files {}, strings {}; {drawing_count} drawings, {shape_count} shapes ({poly_chains} chains, {poly_points} points), {text_count} texts ({cached_texts} with render cache)",
        mb(detail[0]), mb(detail[1]), mb(detail[2]), mb(detail[3]), mb(detail[4]));
    let tracks = take(&mut board.tracks);
    let (segments, vias) = tracks.iter().fold((0, 0), |(s, v), t| if matches!(t, BoardTrack::Via(_)) { (s, v + 1) } else { (s + 1, v) });
    println!(
        "tracks: {segments} segments, {vias} vias, {} (spare {}), as Track/Via alone {}",
        mb(tracks.capacity() * size_of::<BoardTrack>()),
        mb((tracks.capacity() - tracks.len()) * size_of::<BoardTrack>()),
        mb(segments * size_of::<Track>() + vias * size_of::<Via>())
    );
    println!("tracks freed {}", mb(freed(tracks)));
    let mut zones = take(&mut board.zones);
    let mut fills = 0;
    let mut outlines = 0;
    let mut fill_points = 0;
    for zone in &mut zones {
        fill_points += zone.fills.values().flat_map(|fill| fill.outlines.iter()).map(|chain| chain.points.len()).sum::<usize>();
        fills += freed(take(&mut zone.fills));
        outlines += freed(take(&mut zone.outline));
    }
    let zone_count = zones.len();
    println!("zones: {zone_count} zones, fills {} ({fill_points} points), outlines {}, rest {}", mb(fills), mb(outlines), mb(freed(zones)));
    let drawings = take(&mut board.drawings);
    println!("board drawings: {} items, {}", drawings.len(), mb(freed(drawings)));
    let nets = take(&mut board.nets);
    println!("nets: {} nets, {}", nets.len(), mb(freed(nets)));
    println!("groups {}, generators {}", mb(freed(take(&mut board.groups))), mb(freed(take(&mut board.generators))));
    println!("board rest {}", mb(freed(board)));
}

fn timed<T>(runs: usize, mut work: impl FnMut() -> T) -> String {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let started = Instant::now();
            let kept = work();
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            drop(kept);
            elapsed
        })
        .collect();
    times.sort_by(f64::total_cmp);
    format!("min {:.2} ms, median {:.2} ms", times[0], times[runs / 2])
}

fn clone_times(path: &str) {
    let text = std::fs::read_to_string(path).expect("readable board");
    let mut board = kelvin_engine::pcb::parse_board(&text).expect("a board");
    drop(text);
    let connectivity = build_connectivity(&mut board);
    let board = std::sync::Arc::new(board);
    let reference = |fp: &Footprint| fp.fields.first().map(|field| field.text.base.text.clone()).unwrap_or_default();
    let target = board.footprints.iter().position(|fp| reference(fp) == "U21").unwrap_or(0);
    let track = board.tracks.len() / 2;
    let runs = 7;
    let before = live();
    let table = board.zone_triangulations.clone();
    println!("zone triangulations clone holds {} B", live() - before);
    drop(table);
    let before = live();
    let whole = (*board).clone();
    println!("whole board clone holds {} B", live() - before);
    drop(whole);
    println!("whole board: {}", timed(runs, || (*board).clone()));
    println!("footprints ({}): {}", board.footprints.len(), timed(runs, || board.footprints.clone()));
    println!("drawings ({}): {}", board.drawings.len(), timed(runs, || board.drawings.clone()));
    println!("tracks ({}): {}", board.tracks.len(), timed(runs, || board.tracks.clone()));
    println!("zones ({}): {}", board.zones.len(), timed(runs, || board.zones.clone()));
    println!("zone triangulations: {}", timed(runs, || board.zone_triangulations.clone()));
    println!("one footprint (U21, index {target}): {}", timed(runs, || board.footprints[target].clone()));
    println!("edit: move U21: {}", timed(runs, || {
        let mut shared = board.clone();
        std::sync::Arc::make_mut(&mut shared).footprints[target].pos.x += 1;
        shared
    }));
    println!("edit: track width: {}", timed(runs, || {
        let mut shared = board.clone();
        if let BoardTrack::Track(t) = &mut std::sync::Arc::make_mut(&mut shared).tracks[track] {
            t.width += 1;
        }
        shared
    }));
    println!("edit: delete U21: {}", timed(runs, || {
        let mut shared = board.clone();
        std::sync::Arc::make_mut(&mut shared).footprints.remove(target);
        shared
    }));
    drop(connectivity);
}

fn undo_memory(project: &str, edits: usize) {
    let mut engine = kelvin_engine::core::Engine::open(std::path::Path::new(project)).expect("the project opens");
    let footprint = {
        let board = engine.design().pcb();
        board.footprints.iter().find(|fp| fp.reference() == "U21").unwrap_or(&board.footprints[0]).uuid.to_string()
    };
    let opened = live();
    for edit in 0..edits {
        let dx = if edit % 2 == 0 { 1_270_000 } else { -635_000 };
        let call = kelvin_engine::core::Call { command: "item.move".into(), args: serde_json::json!({ "ids": [footprint], "dx": dx, "dy": 0 }) };
        engine.apply_batch(&[call]).expect("the move applies");
    }
    let edited = live();
    println!("undo depth {}, live after open {}, after {edits} edits {}, rise {}", engine.undo_depth(), mb(opened), mb(edited), mb(edited.saturating_sub(opened)));
}
