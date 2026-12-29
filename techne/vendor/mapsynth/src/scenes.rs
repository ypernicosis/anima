// SPDX-License-Identifier: MPL-2.0
//! Scenes from scripture, drawn for windows and walls.
use crate::people::{Beard, Dress, Gaze, Hair, Hands, Head, angel, curl, kneeling, ring, standing};
use crate::sketch::{Sketch, hue, path};

/// A sheet of heads.
pub fn heads() -> Sketch {
    let mut s = Sketch::new([80.0, 48.0], 1);
    s.lead = 0.34;
    s.glass("M 0 0 H 80 V 48 H 0 Z", hue::BLUE);
    let b = Head::default();
    let all = [
        Head { hair: Hair::Veil(hue::WHITE), gaze: Gaze::Down, halo: Some(hue::GOLD), ..b },
        Head { hair: Hair::Long(hue::BROWN), beard: Beard::Short(hue::BROWN), halo: Some(hue::LEMON), ..b },
        Head { hair: Hair::Ring(hue::GREY), beard: Beard::Full(hue::PEARL), old: true, gaze: Gaze::Up, halo: Some(hue::RUBY), ..b },
        Head { hair: Hair::Curls(hue::GOLD), halo: Some(hue::GREEN), ..b },
        Head { hair: Hair::Short(hue::TAN), ..b },
        Head { hair: Hair::Short(hue::GREY), beard: Beard::Full(hue::GREY), old: true, gaze: Gaze::Down, ..b },
        Head { hair: Hair::Curls(hue::AMBER), gaze: Gaze::Up, ..b },
        Head { hair: Hair::Veil(hue::AZURE), gaze: Gaze::Ahead, ..b },
    ];
    for (i, h) in all.iter().enumerate() {
        s.at([11.0 + 19.5 * (i % 4) as f32, 12.0 + 24.0 * (i / 4) as f32], [1.25, 1.25], 0.0, |s| h.draw(s));
    }
    s
}

/// A sheet of figures.
pub fn figures() -> Sketch {
    let mut s = Sketch::new([200.0, 96.0], 1);
    s.lead = 0.7;
    s.glass("M 0 0 H 200 V 96 H 0 Z", hue::BLUE);
    let b = Head::default();
    let joseph = Dress { tunic: hue::VIOLET, mantle: hue::AMBER, lining: hue::GREEN, hem: hue::LEMON };
    let mary = Dress { tunic: hue::RUBY, mantle: hue::AZURE, lining: hue::WHITE, hem: hue::GOLD };
    s.at([24.0, 14.0], [1.0, 1.0], 0.0, |s| {
        standing(s, &Head { hair: Hair::Ring(hue::GREY), beard: Beard::Full(hue::PEARL), old: true, halo: Some(hue::GOLD), ..b }, &joseph, Hands::Staff, |s| {
            s.glass("M -1 -30 L 1 -30 L 1 44 L -1 44 Z", hue::TAN);
        })
    });
    s.at([86.0, 26.0], [1.0, 1.0], 0.0, |s| kneeling(s, &Head { hair: Hair::Veil(hue::WHITE), gaze: Gaze::Down, halo: Some(hue::GOLD), ..b }, &mary, Hands::Pray, |_| {}));
    s.at([184.0, 22.0], [1.0, 1.0], 0.0, |s| {
        angel(s, &Head { hair: Hair::Curls(hue::GOLD), halo: Some(hue::LEMON), ..b }, &Dress { tunic: hue::WHITE, mantle: hue::ROSE, lining: hue::GREEN, hem: hue::GOLD }, [hue::GREEN, hue::TEAL, hue::GOLD], Hands::Pray, |_| {})
    });
    s
}

fn ox(s: &mut Sketch) {
    s.wash = 0.22;
    s.group();
    s.glass("M -8 -8 C -18 -11 -30 -8 -38 -2 C -52 -8 -72 -4 -80 8 C -88 24 -86 50 -78 66 L 6 74 C 10 60 4 44 0 34 C 2 28 3 20 2 13 Z", hue::AMBER);
    s.shade("M -80 20 C -84 40 -80 56 -74 66", 14.0, 0.7);
    s.shade("M -34 4 C -42 18 -40 40 -30 56", 10.0, 0.55);
    s.shade("M 0 14 C 0 30 6 50 4 72", 9.0, 0.7);
    s.folds("M -10 -5 C -14 8 -14 22 -8 34", "M -28 -3 C -34 12 -32 30 -22 46", 5, 0.8, 1.0);
    s.locks("M -8 -8 C -18 -10 -28 -8 -36 -3", "M -6 -3 C -18 -6 -28 -4 -34 2", 7, 0.6);
    s.cut("M -38 -2 C -46 16 -46 44 -36 72");
    s.group();
    s.glass("M 3 -9 C -1 -15 1 -22 9 -25 C 6 -20 7 -14 9 -8 Z", hue::WHITE);
    s.glass("M -6 -9 C -11 -14 -12 -22 -5 -27 C -7 -21 -4 -15 0 -10 Z", hue::WHITE);
    s.glass("M -7 -7 C -13 -13 -21 -11 -23 -6 C -18 -2 -12 -1 -7 -3 Z", hue::AMBER);
    s.line("M -9 -5 C -13 -8 -17 -8 -20 -6", 0.6);
    s.glass("M -9 -8 C -4 -13 6 -12 10 -7 C 14 0 18 7 21 13 C 23 19 18 23 12 21 C 5 19 0 13 -5 9 C -11 5 -13 -3 -9 -8 Z", hue::AMBER);
    s.shade("M -9 -2 C -6 8 2 15 12 20", 4.5, 0.7);
    s.shade("M 7 -4 C 11 2 15 9 18 14", 2.6, 0.5);
    s.dab("M 11 9 C 14 7 18 8 20 11 C 23 16 20 21 15 21 C 10 20 8 14 11 9 Z", hue::ROSE);
    s.line("M 11 19 C 14 18 18 18 21.5 16", 0.7);
    s.line("M 17.4 10.6 C 19.4 11 20 12.6 19 13.6 M 13 11.4 C 14.6 12 14.8 13.6 13.8 14.4", 0.8);
    s.at([4.6, -1.5], [2.3, 2.3], 0.5, beast_eye);
    s.locks("M -2 -11 C -1 -8 1 -6 3 -4", "M 5 -11 C 6 -8 7 -6 7 -4", 5, 0.5);
}

fn beast_eye(s: &mut Sketch) {
    s.stain(&ring([0.0, 0.0], 0.55, 16), [0.04, 0.03, 0.02]);
    s.stain(&ring([-0.18, -0.2], 0.14, 10), hue::WHITE);
    s.line("M -1.1 0.1 C -0.6 -0.8 0.6 -0.8 1.1 0.1", 0.28);
    s.line("M -0.9 0.3 C -0.4 0.8 0.4 0.8 0.9 0.3", 0.14);
    s.line("M -1.1 -0.7 C -0.5 -1.4 0.6 -1.4 1.1 -0.6", 0.14);
}

fn donkey(s: &mut Sketch) {
    s.wash = 0.22;
    s.group();
    s.glass("M -5 -9 C -14 -13 -28 -6 -36 4 C -46 2 -60 6 -64 18 L -66 90 L 0 90 C -2 60 -10 36 -3 10 Z", hue::GREY);
    s.shade("M -4 12 C -10 34 -4 60 -2 90", 10.0, 0.7);
    s.shade("M -36 6 C -30 30 -30 60 -34 90", 9.0, 0.5);
    s.cut("M -36 4 C -30 30 -30 60 -34 90");
    s.locks("M -5 -10 C -13 -11 -22 -5 -29 3", "M -4 -5 C -11 -6 -18 0 -25 9", 12, 0.6);
    s.group();
    s.glass("M -7 -7 C -15 -14 -18 -25 -14 -32 C -7 -27 -3 -18 -2 -9 Z", hue::GREY);
    s.glass("M 1 -9 C -3 -19 -1 -29 5 -34 C 9 -27 9 -17 7 -8 Z", hue::GREY);
    s.shade("M 3 -11 C 1 -19 2 -25 4 -30", 2.6, 0.8);
    s.shade("M -6 -10 C -11 -16 -13 -23 -13 -28", 2.4, 0.8);
    s.glass("M -7 -8 C -3 -12 5 -12 8 -7 C 11 1 15 10 18 17 C 20 22 16 26 11 24 C 5 21 1 14 -4 9 C -9 4 -10 -4 -7 -8 Z", hue::GREY);
    s.shade("M -7 -2 C -4 8 3 17 10 23", 4.2, 0.7);
    s.dab("M 9 13 C 12 11 16 12 18 16 C 20 21 17 25 12.6 24 C 8 22 7 17 9 13 Z", hue::WHITE);
    s.line("M 10 22 C 13 21.4 16 21 18.6 19.4", 0.6);
    s.line("M 15 14.6 C 16.6 15 17 16.6 16 17.4", 0.8);
    s.at([3.6, -0.5], [2.1, 2.1], 0.6, beast_eye);
    s.locks("M -2 -11 C -1 -8 0 -5 1 -2", "M 4 -11 C 5 -8 5 -5 5 -3", 5, 0.5);
}

/// A sheep lying down, head to the right.
fn sheep(s: &mut Sketch, wool: [f32; 3]) {
    s.group();
    s.glass("M 13 -9 C 17 -6 18 0 16 5 L 10 14 L -20 14 C -26 14 -27 7 -24 4 C -28 -1 -23 -7 -18 -6 C -16 -12 -8 -12 -5 -8 C -1 -13 9 -14 13 -9 Z", wool);
    for (x, y, r) in [(-19.0, 0.0, 3.0), (-12.0, -5.0, 3.0), (-4.0, -4.0, 3.0), (4.0, -6.0, 3.0), (-16.0, 7.0, 3.0), (-8.0, 3.0, 3.0), (0.0, 4.0, 3.0), (8.0, 2.0, 3.0), (-9.0, 10.0, 2.6), (3.0, 10.0, 2.6), (11.0, -5.0, 2.6)] {
        curl(s, [x, y], r);
    }
    s.glass("M 11 -13 C 14 -16 19 -15 21 -11 C 24 -8 27 -5 27 -2 C 26 1 22 1 19 -1 C 14 -2 10 -7 11 -13 Z", hue::TAN);
    s.glass("M 12 -12 C 8 -14 5 -12 4 -9 C 7 -7 11 -8 13 -10 Z", hue::TAN);
    s.shade("M 12 -8 C 15 -3 20 -1 25 0", 2.0, 0.7);
    s.line("M 22 -1.4 C 24 -1.6 25.6 -2.2 26.6 -3.2", 0.5);
    s.at([18.4, -9.0], [1.4, 1.4], 0.5, beast_eye);
}

/// The Child in the manger, head to the right.
fn manger(s: &mut Sketch) {
    let lead = s.lead;
    // light round him
    s.group();
    for (r, c) in [(47.0, hue::AMBER), (37.0, hue::GOLD), (26.0, hue::LEMON)] {
        let burst: Vec<[f32; 2]> = (0..48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                let k = r * if i % 2 == 0 { 1.0 } else { 0.78 };
                [6.0 + k * a.cos(), -8.0 + k * 0.86 * a.sin()]
            })
            .collect();
        s.pane(&burst, c);
    }
    // legs, trough
    for d in ["M -34 36 L -27 36 L 27 0 L 20 -2 Z", "M 34 36 L 27 36 L -27 0 L -20 -2 Z"] {
        s.group();
        s.glass(d, hue::BROWN);
        s.shade("M -30 36 L 24 0", 3.0, 0.5);
    }
    s.group();
    s.glass("M -39 2 L 39 2 L 32 24 L -32 24 Z", hue::TAN);
    s.cut("M -36 12 L 36 12");
    for (y, a, b) in [(5.5f32, -36.0f32, 36.0f32), (9.0, -35.0, 34.0), (15.5, -33.0, 33.0), (19.5, -32.0, 31.0)] {
        s.brush(&[[a, y], [a * 0.3, y + 1.0], [b * 0.3, y - 0.8], [b, y + 0.3]], 0.5, |_| 1.0, 0.85);
    }
    // straw
    s.group();
    s.glass("M -42 4 C -40 -3 -34 -6 -28 -5 C -10 -9 20 -12 34 -8 C 42 -6 44 0 41 5 C 28 8 -28 8 -42 4 Z", hue::LEMON);
    for i in 0..46 {
        let (x, y, a) = (-38.0 + 1.7 * i as f32, s.roll(-4.0, 6.0), s.roll(-0.9, 0.9));
        s.brush(&[[x, y], [x + 7.0 * a.cos(), y + 7.0 * a.sin() * 0.7]], 0.5, |t| 1.0 - 0.6 * t, 0.9);
    }
    for i in 0..13 {
        let x = -38.0 + 6.2 * i as f32;
        let a = s.roll(-0.5, 0.5);
        s.lead = 0.35;
        s.pane(&[[x, 3.0], [x + 1.6, 3.4], [x + 1.0 + 9.0 * a, 12.0], [x + 0.3 + 9.0 * a, 11.6]], hue::LEMON);
        s.lead = lead;
    }
    // swaddled body and one arm raised
    s.group();
    s.glass("M 14 -14 C 4 -19 -14 -14 -26 -6 C -31 -3 -31 2 -26 3 C -12 6 6 6 15 1 C 20 -3 20 -11 14 -14 Z", hue::WHITE);
    for x in [-22.0f32, -16.0, -9.5, -2.5, 4.5] {
        s.at([x, 0.0], [1.0, 1.0], 0.0, |s| s.fold("M 4 -13 C -1 -9 -3 -3 -1 4", 0.7, 1.0));
        s.at([x + 2.0, 0.0], [1.0, 1.0], 0.0, |s| s.fold("M -4 -8 C 0 -4 3 0 5 4", 0.55, -1.0));
    }
    s.group();
    s.glass("M 8 -13 C 3 -17 -1 -23 -3 -29 C -5 -31 -4 -34 -1 -34 C 1 -35 3 -32 2 -29 C 5 -24 10 -19 14 -15 Z", hue::FLESH);
    s.line("M -2.4 -30 C -0.6 -29 1 -29.4 2 -30", 0.4);
    s.shade("M 9 -13 C 4 -17 0 -23 -2 -28", 2.4, 0.6);
    let child = Head { hair: Hair::Curls(hue::GOLD), halo: Some(hue::LEMON), ..Head::default() };
    s.at([22.0, -17.0], [-1.45, 1.45], 0.42, |s| child.draw(s));
}

/// A tower or house: `w` wide and `h` high, standing on 0, 0.
fn house(s: &mut Sketch, x: f32, y: f32, w: f32, h: f32, wall: [f32; 3], roof: [f32; 3], peak: f32) {
    s.at([x, y], [1.0, 1.0], 0.0, |s| {
        s.group();
        s.pane(&[[0.0, 0.0], [w, 0.0], [w, -h], [0.0, -h]], wall);
        for r in 1..(h / 3.0) as i32 {
            s.brush(&[[0.3, -3.0 * r as f32], [w - 0.3, -3.0 * r as f32]], 0.25, |_| 1.0, 0.6);
        }
        s.stain(&[[w * 0.36, -h * 0.40], [w * 0.36, -h * 0.70], [w * 0.5, -h * 0.80], [w * 0.64, -h * 0.70], [w * 0.64, -h * 0.40]], hue::GOLD);
        s.pen(&format!("M {} {} V {} L {} {} L {} {} V {} Z", w * 0.36, -h * 0.40, -h * 0.70, w * 0.5, -h * 0.80, w * 0.64, -h * 0.70, -h * 0.40), 0.5);
        s.mist(&[[w, 0.0], [w, -h]], w * 0.45, 0.6, 0.0);
        s.pane(&[[-1.0, -h], [w * 0.5, -h - peak], [w + 1.0, -h]], roof);
    });
}

/// The birth of Christ, for a window of four lights seen as one picture 360 wide and 480 high (cm).
/// Shepherds come from the left and three kings from the right.
pub fn nativity(seed: u64) -> Sketch {
    let mut s = Sketch::new([360.0, 480.0], seed);
    s.lead = 1.15;
    let b = Head::default();
    // night sky, light over the hills
    s.group();
    s.mosaic(&[[0.0, 0.0], [360.0, 0.0], [360.0, 330.0], [0.0, 330.0]], [21.0, 15.0], &[hue::DEEP, hue::DEEP, hue::BLUE, hue::BLUE, hue::AZURE, hue::VIOLET, hue::ROSE]);
    for _ in 0..46 {
        let (x, y, r) = (s.roll(8.0, 352.0), s.roll(96.0, 200.0), s.roll(0.9, 2.2));
        let star: Vec<[f32; 2]> = (0..10)
            .map(|i| {
                let a = i as f32 * std::f32::consts::PI / 5.0;
                let k = if i % 2 == 0 { r } else { r * 0.4 };
                [x + k * a.sin(), y - k * a.cos()]
            })
            .collect();
        s.stain(&star, hue::LEMON);
    }
    // the star and its beam
    s.group();
    s.glass("M 223 140 L 229 140 L 252 215 L 200 215 Z", hue::SKY);
    s.glass("M 224.6 140 L 227.4 140 L 238 215 L 214 215 Z", hue::LEMON);
    s.pane(&ring([226.0, 136.0], 26.0, 40), hue::AZURE);
    for i in 0..16 {
        let a = i as f32 * std::f32::consts::TAU / 16.0;
        let (l, w) = if i % 4 == 0 {
            (35.0, 5.2)
        } else if i % 2 == 0 {
            (24.0, 4.2)
        } else {
            (16.0, 3.0)
        };
        s.at([226.0, 136.0], [1.0, 1.0], a, |s| s.pane(&[[0.0, -l], [w, -8.0], [0.0, 0.0], [-w, -8.0]], if i % 2 == 0 { hue::LEMON } else { hue::GOLD }));
    }
    s.pane(&ring([226.0, 136.0], 7.0, 24), hue::WHITE);
    // hills
    s.group();
    s.mosaic(&path("M 0 262 C 20 246 50 238 78 246 C 104 252 120 268 140 274 L 140 420 L 0 420 Z"), [24.0, 15.0], &[hue::TEAL, hue::GREEN, hue::GREEN, hue::OLIVE]);
    s.mosaic(&path("M 220 280 C 244 256 262 226 300 218 C 326 212 344 216 360 222 L 360 420 L 220 420 Z"), [24.0, 15.0], &[hue::TEAL, hue::GREEN, hue::OLIVE, hue::OLIVE]);
    // Bethlehem on its hill
    for (x, y, w, h, wall, roof, peak) in [
        (286.0, 222.0, 14.0, 20.0, hue::PEARL, hue::RUBY, 12.0),
        (344.0, 220.0, 14.0, 24.0, hue::TAN, hue::PLUM, 11.0),
        (300.0, 220.0, 12.0, 38.0, hue::WHITE, hue::VIOLET, 19.0),
        (328.0, 219.0, 18.0, 18.0, hue::PEARL, hue::AMBER, 11.0),
        (312.0, 222.0, 17.0, 25.0, hue::TAN, hue::RUBY, 13.0),
    ] {
        house(&mut s, x, y, w, h, wall, roof, peak);
    }
    // ground
    s.group();
    s.mosaic(&path("M 0 362 C 60 350 120 366 180 360 C 240 354 300 366 360 356 L 360 424 L 0 424 Z"), [26.0, 13.0], &[hue::OLIVE, hue::GREEN, hue::GREEN]);
    // stable: dark within, posts, beam and thatch
    s.group();
    s.mosaic(&path("M 99 200 L 266 200 L 266 366 L 99 366 Z"), [22.0, 12.0], &[hue::DEEP, hue::VIOLET, hue::PLUM, hue::PLUM]);
    for d in ["M 93 196 L 103 196 L 103 376 L 92 376 Z", "M 257 196 L 267 196 L 268 376 L 257 376 Z", "M 84 199 L 276 199 L 276 209 L 84 209 Z", "M 103 236 L 109 236 L 134 209 L 124 209 Z", "M 257 236 L 251 236 L 226 209 L 236 209 Z"] {
        s.group();
        s.glass(d, hue::BROWN);
    }
    s.group();
    s.pen("M 96 214 C 98 260 95 320 98 372 M 100 230 C 99 270 101 330 99 372", 0.7);
    s.group();
    s.glass("M 180 150 L 292 206 L 280 217 L 180 168 L 80 217 L 68 206 Z", hue::GOLD);
    for (a, c) in [("M 180 151 L 291 206", "M 180 167 L 280 216"), ("M 180 151 L 69 206", "M 180 167 L 80 216")] {
        let (a, c) = (crate::sketch::even(&path(a), 34), crate::sketch::even(&path(c), 34));
        for i in 0..33 {
            s.brush(&[a[i], [0, 1].map(|k| 0.5 * (a[i][k] + c[i][k]) + if k == 0 { 1.2 } else { 0.0 }), c[i]], 0.9, |t| 0.4 + 0.6 * t, 0.9);
        }
        for i in [5usize, 11, 17, 23, 28] {
            s.cut(&format!("M {} {} L {} {}", a[i][0], a[i][1], c[i][0], c[i][1]));
        }
    }
    // beasts behind the manger
    s.at([232.0, 270.0], [-1.0, 1.0], -0.12, donkey);
    s.at([206.0, 292.0], [1.0, 1.0], 0.12, ox);
    s.wash = 0.0;
    // shepherds
    let staff = |s: &mut Sketch| {
        s.glass("M -0.9 -40 C -1 -46 5 -47 5 -42 C 5 -39 2.4 -38.6 2.2 -40.4 L 3.4 -41 C 3.2 -43.6 0.8 -43.4 0.9 -40 L 0.9 45 L -0.9 45 Z", hue::TAN);
    };
    s.at([33.0, 262.0], [1.9, 1.9], 0.0, |s| {
        standing(s, &Head { hair: Hair::Short(hue::BROWN), beard: Beard::Short(hue::BROWN), skin: hue::TAN, ..b }, &Dress { tunic: hue::OLIVE, mantle: hue::RUBY, lining: hue::GOLD, hem: hue::AMBER }, Hands::Staff, staff);
    });
    s.at([42.0, 318.0], [1.62, 1.62], 0.0, |s| {
        kneeling(s, &Head { hair: Hair::Curls(hue::AMBER), gaze: Gaze::Ahead, ..b }, &Dress { tunic: hue::TEAL, mantle: hue::TAN, lining: hue::WHITE, hem: hue::GOLD }, Hands::Cross, |_| {});
    });
    // Joseph and Mary
    s.at([118.0, 254.0], [1.95, 1.95], 0.0, |s| {
        standing(
            s,
            &Head { hair: Hair::Ring(hue::GREY), beard: Beard::Full(hue::PEARL), old: true, gaze: Gaze::Down, halo: Some(hue::GOLD), ..b },
            &Dress { tunic: hue::VIOLET, mantle: hue::AMBER, lining: hue::GREEN, hem: hue::LEMON },
            Hands::Staff,
            |s| s.glass("M -1 -34 L 1 -34 L 1 43 L -1 43 Z", hue::TAN),
        );
    });
    s.at([148.0, 306.0], [1.9, 1.9], 0.05, |s| {
        kneeling(s, &Head { hair: Hair::Veil(hue::WHITE), gaze: Gaze::Down, halo: Some(hue::GOLD), ..b }, &Dress { tunic: hue::RUBY, mantle: hue::AZURE, lining: hue::WHITE, hem: hue::GOLD }, Hands::Pray, |_| {});
    });
    s.at([225.0, 366.0], [1.0, 1.0], 0.0, manger);
    // kings
    let gift = |c: [f32; 3]| {
        move |s: &mut Sketch| {
            s.group();
            s.glass("M -2 1 L 7 1 L 8.6 -7 L -3.6 -7 Z", c);
            s.glass("M -4 -7 C -2 -12 7 -12 9 -7 Z", c);
            s.pane(&ring([2.5, -12.4], 1.3, 14), hue::RUBY);
            s.line("M -3 -4 C 0 -3 5 -3 8 -4", 0.4);
            for x in [-0.6f32, 2.5, 5.6] {
                s.stain(&ring([x, -1.4], 0.8, 12), hue::RUBY);
            }
        }
    };
    s.at([316.0, 250.0], [-1.8, 1.8], 0.0, |s| {
        standing(
            s,
            &Head { hair: Hair::Short([0.03, 0.02, 0.015]), beard: Beard::Short([0.05, 0.03, 0.02]), skin: [0.27, 0.125, 0.060], crown: Some(hue::GOLD), ..b },
            &Dress { tunic: hue::GREEN, mantle: hue::WHITE, lining: hue::RUBY, hem: hue::GOLD },
            Hands::Offer,
            gift(hue::LEMON),
        );
    });
    s.at([341.0, 270.0], [-1.85, 1.85], 0.0, |s| {
        standing(s, &Head { hair: Hair::Long(hue::BROWN), beard: Beard::Short(hue::BROWN), crown: Some(hue::LEMON), ..b }, &Dress { tunic: hue::GOLD, mantle: hue::BLUE, lining: hue::VIOLET, hem: hue::WHITE }, Hands::Offer, gift(hue::GOLD));
    });
    s.at([303.0, 318.0], [-1.72, 1.72], 0.0, |s| {
        kneeling(
            s,
            &Head { hair: Hair::Long(hue::PEARL), beard: Beard::Full(hue::WHITE), old: true, gaze: Gaze::Down, crown: Some(hue::GOLD), ..b },
            &Dress { tunic: hue::PLUM, mantle: hue::RUBY, lining: hue::WHITE, hem: hue::LEMON },
            Hands::Offer,
            gift(hue::GOLD),
        );
    });
    s.at([26.0, 402.0], [0.95, 0.95], 0.0, |s| sheep(s, hue::WHITE));
    s.at([66.0, 410.0], [-0.72, 0.72], 0.0, |s| sheep(s, hue::PEARL));
    // angels
    let wing = [hue::GREEN, hue::TEAL, hue::GOLD];
    s.at([59.0, 142.0], [1.05, 1.05], 0.10, |s| {
        angel(s, &Head { hair: Hair::Curls(hue::GOLD), halo: Some(hue::LEMON), gaze: Gaze::Down, ..b }, &Dress { tunic: hue::WHITE, mantle: hue::ROSE, lining: hue::GREEN, hem: hue::GOLD }, wing, Hands::Pray, |_| {})
    });
    s.at([301.0, 140.0], [-1.05, 1.05], -0.10, |s| {
        angel(s, &Head { hair: Hair::Curls(hue::AMBER), halo: Some(hue::LEMON), ..b }, &Dress { tunic: hue::LEMON, mantle: hue::RUBY, lining: hue::GREEN, hem: hue::WHITE }, [hue::ROSE, hue::RUBY, hue::GOLD], Hands::Cross, |_| {})
    });
    for i in 0..4 {
        s.at([41.5 + 92.5 * i as f32, 0.0], [1.0, 1.0], 0.0, |s| canopy(s, 46.0, if i % 2 == 0 { hue::RUBY } else { hue::GREEN }));
    }
    base(&mut s, 424.0);
    s
}

/// The foot of the window: pointed arches crossing each other over ruby and blue, between beads.
fn base(s: &mut Sketch, top: f32) {
    let [w, h] = s.size;
    s.group();
    s.pane(&[[0.0, top], [w, top], [w, h], [0.0, h]], hue::BLUE);
    let n = 16;
    let d = w / n as f32;
    let (a, z) = (top + 9.0, h - 9.0);
    for i in 0..n {
        let x = d * i as f32;
        s.pane(&[[x, a], [x + d, a], [x + d, z], [x, z]], if i % 2 == 0 { hue::RUBY } else { hue::BLUE });
        s.pane(&[[x + d * 0.5, z - 20.0], [x + d * 0.72, z - 10.0], [x + d * 0.5, z], [x + d * 0.28, z - 10.0]], if i % 2 == 0 { hue::GOLD } else { hue::GREEN });
    }
    // each arch spans two bays, so every one crosses its neighbours
    for i in -1..n {
        let x = d * i as f32;
        let arch = |r: f32| -> Vec<[f32; 2]> {
            let (l, m, t) = (x + d - r, x + d, a + 2.0 + (d - r));
            let mut p = path(&format!("M {l} {z} L {l} {} Q {l} {} {m} {t}", a + 26.0, a + 11.0));
            let q: Vec<[f32; 2]> = p.iter().rev().map(|q| [2.0 * m - q[0], q[1]]).collect();
            p.extend(q);
            p
        };
        let (out, within) = (arch(d), arch(d - 3.4));
        let k = out.len() / 2;
        for r in [0..k, k..out.len()] {
            let band: Vec<[f32; 2]> = out[r.clone()].iter().copied().chain(within[r].iter().rev().copied()).collect();
            s.pane(&band, if i % 2 == 0 { hue::WHITE } else { hue::LEMON });
        }
    }
    for (y, c) in [(top, [hue::WHITE, hue::RUBY]), (h - 9.0, [hue::GOLD, hue::AZURE])] {
        let m = 40;
        for i in 0..m {
            let x = w / m as f32 * i as f32;
            s.pane(&[[x, y], [x + w / m as f32, y], [x + w / m as f32, y + 9.0], [x, y + 9.0]], c[i % 2]);
            if i % 2 == 0 {
                s.stain(&ring([x + w / m as f32 * 0.5, y + 4.5], 2.2, 14), hue::GOLD);
            }
        }
    }
}

/// A Gothic canopy of carved stone and gold over one light, `half` to each side of x = 0 and 108
/// high: a cusped arch under a gable with crockets, between pinnacles, before a patterned cloth.
fn canopy(s: &mut Sketch, half: f32, cloth: [f32; 3]) {
    let lead = std::mem::replace(&mut s.lead, 0.85);
    let wash = std::mem::replace(&mut s.wash, 0.20);
    let w = half;
    s.group();
    // the cloth behind, in a net of lozenges
    let n = 8;
    let (dx, dy) = (2.0 * w / n as f32, 13.0);
    s.pane(&[[-w, 0.0], [w, 0.0], [w, 74.0], [-w, 74.0]], cloth);
    for j in 0..12 {
        for i in 0..=n {
            let c = [-w + dx * (i as f32 + 0.5 * (j % 2) as f32), dy * 0.5 * j as f32];
            if c[0] - dx * 0.5 < -w - 0.1 || c[0] + dx * 0.5 > w + 0.1 || c[1] > 68.0 {
                continue;
            }
            s.pane(&[[c[0], c[1] - dy * 0.5], [c[0] + dx * 0.5, c[1]], [c[0], c[1] + dy * 0.5], [c[0] - dx * 0.5, c[1]]], if j % 2 == 0 { cloth } else { hue::DEEP });
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_2;
                s.stain(&ring([c[0] + 1.5 * a.cos(), c[1] + 1.5 * a.sin()], 0.95, 10), hue::LEMON);
            }
        }
    }
    // gable
    s.group();
    for e in [-1.0f32, 1.0] {
        s.at([0.0, 0.0], [e, 1.0], 0.0, |s| {
            s.glass(&format!("M 0 14 L 5 24 L {} 82 L {} 88 L 0 30 Z", w - 7.0, w - 12.0), hue::WHITE);
            s.line(&format!("M 1.6 22 L {} 84", w - 9.6), 0.6);
            s.shade(&format!("M 0 30 L {} 88", w - 12.0), 3.0, 0.6);
            for i in 0..6 {
                let t = (i as f32 + 0.7) / 6.4;
                s.at([5.0 + (w - 12.0) * t, 22.0 + 58.0 * t], [1.0, 1.0], 0.15, |s| {
                    s.glass("M -1.6 0.6 C -1 -3 1 -5.6 4.4 -6 C 6.6 -5.8 6.8 -3 5 -2.6 C 4 -2.6 4 -3.6 4.4 -4 C 2.6 -3 2 -0.6 2 2.4 Z", hue::GOLD);
                });
            }
        });
    }
    // wall under the gable with a trefoil in it
    s.glass(&format!("M 0 30 L {} 88 L {} 96 L 0 96 L {} 96 L {} 88 Z", w - 12.0, w - 12.0, 12.0 - w, 12.0 - w), hue::PEARL);
    s.pane(&ring([0.0, 52.0], 9.6, 32), hue::GOLD);
    let foil: Vec<[f32; 2]> = (0..60)
        .map(|i| {
            let a = i as f32 / 60.0 * std::f32::consts::TAU;
            let r = 4.6 + 3.2 * (1.5 * (a + std::f32::consts::FRAC_PI_2)).cos().abs();
            [r * a.cos(), 52.0 + r * a.sin()]
        })
        .collect();
    s.pane(&foil, hue::RUBY);
    s.pane(&ring([0.0, 52.0], 2.2, 14), hue::LEMON);
    // cusped arch
    s.group();
    let arch = |r: f32, top: f32| -> Vec<[f32; 2]> {
        let mut p = path(&format!("M {} 108 L {} 100 C {} 84 {} 72 0 {top}", -r, -r, -r + 1.0, -r * 0.55));
        let q: Vec<[f32; 2]> = p.iter().rev().map(|p| [-p[0], p[1]]).collect();
        p.extend(q);
        p
    };
    let (out, within) = (arch(w - 7.0, 63.0), arch(w - 12.0, 70.0));
    let k = out.len() / 2;
    // the night goes on under it
    s.mosaic(&within, [17.0, 13.0], &[hue::DEEP, hue::BLUE]);
    for r in [0..k, k..out.len()] {
        s.pane(&out[r.clone()].iter().copied().chain(within[r].iter().rev().copied()).collect::<Vec<_>>(), hue::LEMON);
    }
    for e in [-1.0f32, 1.0] {
        s.at([0.0, 0.0], [e, 1.0], 0.0, |s| {
            for (d, c) in [
                (format!("M {} 104 C {} 92 {} 84 {} 88 C {} 92 {} 97 {} 98 C {} 98 {} 101 {} 104 Z", w - 12.0, w - 12.6, w - 18.0, w - 21.0, w - 22.0, w - 19.0, w - 16.0, w - 14.0, w - 13.0, w - 12.0), hue::WHITE),
                (format!("M {} 86 C {} 78 {} 72 0 70 L 0 79 C 4 83 9 83 11 80 C 13 84 {} 88 {} 86 Z", w - 19.0, w - 24.0, w * 0.32, w - 23.0, w - 19.0), hue::WHITE),
            ] {
                s.glass(&d, c);
            }
            // pinnacle at the side
            s.group();
            s.glass(&format!("M {} 40 L {} 40 L {} 112 L {} 112 Z", w - 8.0, w, w, w - 8.0), hue::WHITE);
            s.shade(&format!("M {} 40 V 112", w), 5.0, 0.6);
            for y in [46.0f32, 70.0, 92.0] {
                s.pen(&format!("M {} {} V {} L {} {} L {} {} V {} Z", w - 6.2, y + 15.0, y + 4.0, w - 4.0, y, w - 1.8, y + 4.0, y + 15.0), 0.5);
                s.stain(&path(&format!("M {} {} V {} L {} {} L {} {} V {} Z", w - 5.6, y + 14.4, y + 4.6, w - 4.0, y + 1.4, w - 2.4, y + 4.6, y + 14.4)), hue::GOLD);
            }
            s.glass(&format!("M {} 40 L {} 36 L {} 6 L {} 36 L {} 40 Z", w - 9.4, w - 7.4, w - 4.0, w - 0.6, w), hue::LEMON);
            for y in [14.0f32, 21.0, 28.0] {
                let r = 1.0 + (y - 6.0) * 0.12;
                for q in [-1.0f32, 1.0] {
                    s.pane(&ring([w - 4.0 + q * r, y], 1.5, 12), hue::GOLD);
                }
            }
        });
    }
    // finial
    s.group();
    s.glass("M -1.4 17 L 1.4 17 L 1.2 9 C 5 10 6.6 6 4 4 C 2 3 1.6 4.6 1 5 C 2 2 1 0.6 0 -1 C -1 0.6 -2 2 -1 5 C -1.6 4.6 -2 3 -4 4 C -6.6 6 -5 10 -1.2 9 Z", hue::GOLD);
    (s.lead, s.wash) = (lead, wash);
}
