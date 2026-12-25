use std::path::PathBuf;

use kelvin_engine::gerber::{self, Bounds, Viewport};

const LONG_SIDE: f64 = 3000.0;

fn main() {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    assert!(args.len() % 2 == 0, "usage: gerber_compare SOURCE PLOT [SOURCE PLOT]...");
    let mut failed = 0;
    for pair in args.chunks(2) {
        let [a, b] = [&pair[0], &pair[1]].map(|p| gerber::read_file(p).expect("readable plot file").1.scene());
        let (ba, bb) = (a.bounds(), b.bounds());
        let bounds = Bounds { min_x: ba.min_x.min(bb.min_x), min_y: ba.min_y.min(bb.min_y), max_x: ba.max_x.max(bb.max_x), max_y: ba.max_y.max(bb.max_y) };
        let pitch = ((bounds.max_x - bounds.min_x).max(bounds.max_y - bounds.min_y) / LONG_SIDE).max(1.0);
        let view = Viewport::covering(&bounds, pitch);
        let (ra, rb) = (a.render(&view), b.render(&view));
        let at = |x: i64, y: i64| x >= 0 && y >= 0 && x < i64::from(view.width) && y < i64::from(view.height) && ra.get(x as u32, y as u32);
        let (mut differ, mut far) = (0u64, 0u64);
        for y in 0..view.height {
            for x in 0..view.width {
                let want = ra.get(x, y);
                if rb.get(x, y) == want {
                    continue;
                }
                differ += 1;
                let near_edge = (-1..=1).any(|dy| (-1..=1).any(|dx| at(i64::from(x) + dx, i64::from(y) + dy) != want));
                far += u64::from(!near_edge);
            }
        }
        failed += usize::from(far > 0);
        println!("{} -> {}: {differ} pixels differ at edges, {far} pixels differ more than 1 px from an edge", pair[0].display(), pair[1].display());
    }
    println!("EXIT {failed}");
}
