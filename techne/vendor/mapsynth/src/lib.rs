//! MapSynth: materials grown from math.
//!
//! Like a physically modelled synth fakes an instrument by simulating the string and body
//! instead of playing back recordings, MapSynth fakes photo scans by simulating how a surface
//! formed (bark splitting as the trunk widens, leaves falling and rotting, rock jointing and
//! weathering) and baking the result into the layers a scan ships: albedo, normal, roughness,
//! height. A material is a seed plus a few dozen numbers instead of megabytes of images, and it
//! bakes at any resolution. `ab` judges each one against a reference scan, PMS-style.
pub mod bark;
pub mod bas;
pub mod bvh;
pub mod earth;
pub mod events;
pub mod field;
pub mod ground;
pub mod hall;
pub mod lost;
pub mod marks;
pub mod masonry;
pub mod horizon;
#[cfg(feature = "gpu")]
pub mod horizon_gpu;
pub mod light;
pub mod material;
pub mod mesh;
pub mod micromesh;
pub mod mural;
pub mod noise;
pub mod object;
pub mod rng;
pub mod relief_proof;
pub mod rock;
pub mod snow;
pub mod solid;
pub mod tomb;
pub mod stack;
pub mod trace;
#[cfg(feature = "gpu")]
pub mod trace_gpu;
pub mod ab;
pub mod calib;
pub mod cards;
pub mod carpet;
pub mod cartoon;
pub mod carve;
pub mod cloth;
pub mod pile;
pub mod hide;
pub mod holo;
pub mod crystal;
pub mod grist_bridge;
pub mod holo_fit;
pub mod micro_stats;
pub mod optics;
pub mod pcb;
pub mod terrain_micro;
pub mod weave_micro;
pub mod knit;
pub mod strand;
pub mod ceiling;
pub mod chamber;
/// The dressed halls of the adventure in the Great Pyramid.
pub mod passage;
/// The other walls of the hidden hall: what the machine does.
pub mod clock;
pub mod fit;
pub mod people;
pub mod preset;
pub mod presets;
pub mod scenes;
pub mod script;
pub mod signs;
pub mod sketch;

/// A material MapSynth can grow, and the scan it is judged against.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// Short name.
    pub name: &'static str,
    /// Poly Haven scan it replaces (file stem).
    pub scan: &'static str,
    /// Rotate the scan so its grain runs along y before judging (bark scans are shot tilted).
    pub align_grain: bool,
}

/// Every material, in Flora's texture-array order.
pub const MATERIALS: &[Entry] = &[
    Entry { name: "forest_floor", scan: "forrest_ground_01", align_grain: false },
    Entry { name: "bark", scan: "bark_willow", align_grain: true },
    Entry { name: "rock_face", scan: "rock_face_04", align_grain: false },
    Entry { name: "mud_leaves", scan: "brown_mud_leaves_01", align_grain: false },
];

/// Grow a material by name at `n x n` (uncalibrated).
pub fn grow_raw(name: &str, n: usize, seed: u64) -> Option<material::Material> {
    Some(match name {
        "bark" => bark::grow(&bark::BarkParams { seed, ..Default::default() }, n),
        "forest_floor" => ground::grow(&ground::forest_floor(seed), n),
        "mud_leaves" => ground::grow(&ground::mud_leaves(seed), n),
        "rock_face" => rock::grow(&rock::rock_face(seed), n),
        _ => return None,
    })
}

/// Fitted calibration shipped with the crate, if any (compiled in: under a kilobyte each).
pub fn shipped_calib(name: &str) -> Option<calib::Calib> {
    let text = match name {
        "forest_floor" => include_str!("../fits/forest_floor.calib"),
        "bark" => include_str!("../fits/bark.calib"),
        "rock_face" => include_str!("../fits/rock_face.calib"),
        "mud_leaves" => include_str!("../fits/mud_leaves.calib"),
        _ => return None,
    };
    calib::Calib::from_text(text)
}

/// Grow a material and apply its fitted calibration.
pub fn grow(name: &str, n: usize, seed: u64) -> Option<material::Material> {
    let mut m = grow_raw(name, n, seed)?;
    if let Some(c) = shipped_calib(name) {
        c.apply(&mut m);
    }
    Some(m)
}

/// The four surfaces Flora samples, in its texture-array order (forest ground, bark, rock face,
/// leaf litter), each as (sRGB albedo with linear roughness in alpha, OpenGL normal) RGBA8.
/// Drop-in for the Poly Haven scans; grown in parallel, ~1 s at 1024 on 4 cores.
pub fn flora_layers(n: usize, seed: u64) -> Vec<(Vec<u8>, Vec<u8>)> {
    let names = ["forest_floor", "bark", "rock_face", "mud_leaves"];
    std::thread::scope(|s| {
        let hs: Vec<_> = names.iter().map(|&nm| s.spawn(move || {
            let m = grow(nm, n, seed).expect("known material");
            let nor = m.normals();
            let mut a = Vec::with_capacity(n * n * 4);
            let mut b = Vec::with_capacity(n * n * 4);
            for i in 0..n * n {
                let c = m.albedo[i];
                a.extend_from_slice(&[0, 1, 2].map(|k| (material::to_srgb(c[k]) * 255.0 + 0.5) as u8));
                a.push((m.rough.d[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                let v = nor[i];
                b.extend_from_slice(&[0, 1, 2].map(|k| ((v[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8));
                b.push(255);
            }
            (a, b)
        })).collect();
        hs.into_iter().map(|h| h.join().expect("grow thread")).collect()
    })
}
