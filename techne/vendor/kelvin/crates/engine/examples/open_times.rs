use std::path::Path;
use std::time::Instant;

use kelvin_engine::core::Engine;
use kelvin_engine::pcb::connectivity::algo::cache_zone_triangulations;
use kelvin_engine::pcb::connectivity::ConnectivityData;

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn stages(project: &Path) {
    let pcb = project.with_extension("kicad_pcb");
    let started = Instant::now();
    let bytes = std::fs::read(&pcb).expect("the board reads");
    let mut board = kelvin_engine::pcb::parse_board(&String::from_utf8_lossy(&bytes)).expect("the board parses");
    let parse = ms(started);
    let started = Instant::now();
    cache_zone_triangulations(&board);
    let triangulation = ms(started);
    let started = Instant::now();
    kelvin_engine::cache::finish_writes();
    let cache_write = ms(started);
    let started = Instant::now();
    let mut data = ConnectivityData::default();
    data.algo.build(&board);
    let items = ms(started);
    let started = Instant::now();
    data.algo.search_connections(&mut board);
    let search = ms(started);
    let started = Instant::now();
    data.propagate_nets(&mut board);
    let propagate = ms(started);
    let started = Instant::now();
    data.rebuild_ratsnest(&mut board);
    let ratsnest = ms(started);
    let started = Instant::now();
    let schematic = kelvin_engine::sch::eeschema_helpers::load_schematic(&project.with_extension("kicad_sch")).map(|loaded| loaded.schematic.screens.len());
    let sch = ms(started);
    let started = Instant::now();
    let opened = kelvin_engine::project::Project::open(project).expect("the project opens");
    let project_ms = ms(started);
    let started = Instant::now();
    let libraries = kelvin_engine::library::manager::LibraryManager::for_project(&opened);
    let libraries_ms = ms(started);
    drop(libraries);
    println!(
        "stages parse {parse:.0} triangulation {triangulation:.0} (cache write {cache_write:.0}) items {items:.0} search {search:.0} propagate {propagate:.0} ratsnest {ratsnest:.0} | schematic {sch:.0} ({:?} screens) project {project_ms:.0} libraries {libraries_ms:.0}",
        schematic.ok()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = Path::new(&args[1]);
    kelvin_engine::cache::hold_writes();
    let runs: usize = args.get(2).and_then(|runs| runs.parse().ok()).unwrap_or(3);
    for _ in 0..runs {
        match args[0].as_str() {
            "open" => {
                let started = Instant::now();
                let engine = Engine::open(project).expect("the project opens");
                let open = ms(started);
                let ratsnest = engine.design().connectivity().map(|data| data.unconnected_count(false));
                let ready = ms(started);
                let started = Instant::now();
                drop(engine);
                println!("open {open:.0} connectivity ready {ready:.0} ({ratsnest:?} unconnected) drop {:.0}", ms(started));
            }
            "conn" => {
                let pcb = project.with_extension("kicad_pcb");
                let mut board = kelvin_engine::pcb::parse_board(&String::from_utf8_lossy(&std::fs::read(&pcb).expect("the board reads"))).expect("the board parses");
                let started = Instant::now();
                let (data, _) = ConnectivityData::build_before_ratsnest(&mut board);
                println!("connectivity with triangulation, before the ratsnest {:.0} ({} items)", ms(started), data.algo.list.size());
            }
            _ => stages(project),
        }
    }
}
