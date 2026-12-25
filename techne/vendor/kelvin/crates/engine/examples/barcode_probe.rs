use kelvin_engine::geom::shape_line_chain::ShapeLineChain;
use kelvin_engine::geom::shape_poly_set::ShapePolySet;
use kelvin_engine::geom::V2;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::parse_board;

fn regions(set: &ShapePolySet) -> Vec<Vec<(i32, i32)>> {
    (0..set.outline_count()).map(|i| { let o = set.coutline(i); (0..o.point_count()).map(|k| (o.cpoint(k).x, o.cpoint(k).y)).collect() }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let board = parse_board(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let kicad: Vec<Vec<(i32, i32)>> = std::fs::read_to_string(&args[2]).unwrap().lines().map(|l| {
        l.trim_matches(|c| c == '[' || c == ']').split("), (").map(|p| { let p = p.trim_matches(|c| c == '(' || c == ')'); let (x, y) = p.split_once(", ").unwrap(); (x.parse().unwrap(), y.parse().unwrap()) }).collect()
    }).collect();
    let barcode = board.drawings.iter().find_map(|d| if let Drawing::Barcode(b) = d { Some(b) } else { None }).unwrap();
    let shape = barcode.assemble(&board, None);
    let sym = &shape.symbol_poly;
    let matches = |name: &str, set: &ShapePolySet| {
        let r = regions(set);
        let eq = r.iter().zip(&kicad).filter(|(a, b)| a == b).count();
        println!("{name}: {} polys, {} equal of {} kicad", r.len(), eq, kicad.len());
    };
    matches("assembled", &shape.poly);
    let outlines: Vec<ShapeLineChain> = (0..sym.outline_count()).map(|i| sym.coutline(i).clone()).collect();
    let build = |list: Vec<ShapeLineChain>| { let mut s = ShapePolySet::new(); for c in &list { s.add_outline(c); } s.fracture(true); s };
    matches("same order", &build(outlines.clone()));
    let mut rev = outlines.clone(); rev.reverse();
    matches("reversed order", &build(rev));
    let _ = V2::new(0, 0);
}
