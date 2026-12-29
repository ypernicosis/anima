# MapSynth

**Photoreal PBR materials grown from math.**

*Formerly Matsynth. Same project, same code, new name: [MatSynth](https://huggingface.co/datasets/gvecchio/MatSynth)
is also a well-known dataset of PBR materials, and the two have nothing to do with each other.*

A physically modelled synth fakes a piano by simulating the string and the soundboard instead
of playing back recordings. MapSynth does the same for textures: instead of shipping megabytes
of photo scans, it simulates how a surface *formed* (bark splitting as a trunk widens, leaves
falling and rotting, rock jointing and weathering) and bakes the result into the same maps a
scan ships: albedo, OpenGL normal, roughness and height.

![Four materials grown by MapSynth: forest floor, willow bark, rock face, mud and leaves](docs/reports/matsynth/grown_albedo.jpg)
![Their normal maps](docs/reports/matsynth/grown_normal.jpg)

<sub>Forest floor, willow bark, rock face, mud and leaves. Every pixel above was grown by the simulation; no photo went in.</sub>

| | Photo scans | MapSynth |
|---|---|---|
| Size for these four surfaces | 11.0 MB (1k JPEGs) | **92 KB** of Rust and fitted curves |
| Resolution | fixed | any (512 to 4k and up), tileable |
| Variations | one per scan | one per seed |
| Time to make all four at 1024² | download | ~2.8 s on 4 CPU cores |

## Scan or synth? In the forest you can't tell

The same frame from the [Foreplay](https://github.com/xirtus/Foreplay) engine's Flora forest,
rendered once with Poly Haven scans and once with MapSynth materials grown at startup. Only the
ground, rock and bark textures change.

| Poly Haven scans | MapSynth |
|---|---|
| ![Glade with scans](docs/reports/matsynth/bench_glade_scan.jpg) | ![Glade with MapSynth](docs/reports/matsynth/bench_glade_synth.jpg) |
| ![Forest floor close-up with scans](docs/reports/matsynth/bench_floor_scan.jpg) | ![Forest floor close-up with MapSynth](docs/reports/matsynth/bench_floor_synth.jpg) |

## Side by side with the scans

Each sheet: **left the photo scan, right MapSynth**. Top row lit by the same low sun using each
side's own normal and roughness maps, middle row albedo, bottom row normal map.

| Willow bark | Rock face |
|---|---|
| ![Bark: scan left, synth right](docs/reports/matsynth/ab_bark.jpg) | ![Rock face: scan left, synth right](docs/reports/matsynth/ab_rock_face.jpg) |
| **Forest floor** | **Mud and leaves** |
| ![Forest floor: scan left, synth right](docs/reports/matsynth/ab_forest_floor.jpg) | ![Mud and leaves: scan left, synth right](docs/reports/matsynth/ab_mud_leaves.jpg) |

How close each one is, measured by `mapsynth ab` (round 1; lower distance is closer, under
about 2 dB the spectra are close):

| Material | Grows | Mean colour scan / synth | Brightness-spectrum distance |
|---|---|---|---|
| `mud_leaves` | mud bed, rotting leaves, clover rosettes colonising in patches | 101 84 51 / 99 85 49 | **1.41 dB** |
| `rock_face` | joint families with T-junctions, blocks, fracture facets, rounding, stains, chips | 85 71 57 / 85 71 57 | **2.06 dB** |
| `bark` | splits from girth-growth strain, interlacing furrows, fibre strips | 66 53 42 / 66 54 44 | **3.22 dB** |
| `forest_floor` | soil bed, leaves, straw and twigs deposited and rotting, grass tufts | 145 135 93 / 141 136 92 | **3.59 dB** |

Honest status: at forest viewing distance the grown materials hold up; at arm's length bark
scales, grass blades and rock joints still read as synthetic. Automatic shape fitting and a
preset library fitted to many more scans are in progress.

The full illustrated report (method, judge, scores, how to add a material) is in
[`docs/reports/matsynth/index.html`](docs/reports/matsynth/index.html); the short rules are in
[`docs/METHOD.md`](docs/METHOD.md).

## Use it

```sh
# grow all four materials, written with Poly Haven file names (bark_willow_diff_1k.png ...)
cargo run --release -- gen --out out/ [--size 2048] [--seed 7] [--mats bark,rock_face]

# judge against reference scans: needs <scan>_{diff,nor_gl,rough}_1k.jpg in DIR
cargo run --release -- ab --refs DIR --out ab/ [--fit]
```

`gen` writes `<scan>_diff`, `_nor_gl`, `_rough` and `_disp` PNGs named like the Poly Haven
scan each material replaces, so an engine swaps a scan for a grown map by path. `ab` writes
`ab_<material>.png` sheets and an `ab.md` score table; `--fit` refits the tone curves in
`fits/` (37 numbers per material).

As a library:

```toml
[dependencies]
mapsynth = { git = "https://github.com/xirtus/mapsynth" }
```

Code written for `matsynth` keeps working: `matsynth = { package = "mapsynth", git = "..." }`. Presets
that begin with `matsynth 1` still load.

```rust
// Grow a 1024² rock face with its fitted tone curve; deterministic per seed, tileable.
let rock = mapsynth::grow("rock_face", 1024, 7).unwrap();
rock.write(std::path::Path::new("out"), "rock_face_04")?;

// Or the four surfaces Flora samples, as RGBA8 (albedo + roughness, normal) pairs.
let layers = mapsynth::flora_layers(1024, 7);
```

## The preset library

`presets/*.preset` holds materials fitted automatically to CC0 Poly Haven scans: 22 barks,
35 rock faces and cliffs, 35 grounds (litter, mud, grass, gravel, sand). A preset is a small
text file: which engine grows it, its shape numbers, a patina layer and the fitted tone
curves. All of them together weigh a few hundred kilobytes; the same scans at 1k are hundreds
of megabytes. They are compiled in, so `mapsynth::presets::get("pine_bark")` needs no files.

```sh
cargo run --release -- list                                   # every preset with its scores
cargo run --release -- preset pine_bark --size 2048 --out out/  # grow one as Poly Haven-named maps

# fit a new preset to a scan: needs <scan>_{diff,nor_gl,rough,disp}_1k.jpg in DIR
cargo run --release -- fit --refs DIR --scan rock_wall_08 --engine rock --size-m 2.0 --out ab/
```

The fitter (`fit.rs`) does what a person tuning a synth patch to a recording would do:

1. **Palette**: k-means of the scan's colours; each engine colour moves toward the scan
   cluster it feeds.
2. **Template**: every starting preset of the engine is grown once; the closest wins.
3. **Measured structure**: rock joint directions come from the scan's edge directions;
   crack width comes from the scan's height map at full size and is matched before the search,
   so cracks are never wider than the real ones.
4. **Shape search**: coordinate search over the engine's shape numbers at 256 px, judged by
   the A/B distance after a tone fit.
5. **Tone**: brightness, white balance and roughness curves at full size.

`size_m` is the scan's real width from Poly Haven's metadata, so a fitted preset has the
right scale in metres.

## Solids: materials that go all the way through

A plank is wood right to its middle. `solid.rs` describes 27 building materials as functions of
the point *inside* a piece, so the good side, the sawn end and the snapped end all show the same
growth rings, stones or flakes, and no two pieces match. Nothing is stored: no maps, no UVs.

![Sixteen of the materials: 30 cm of the good side, the broken end, and the good side after a fire](docs/solid/house.jpg)

```rust
use mapsynth::solid::{At, Face, Matter, look};
// p and n in the piece's own metres: x along the grain, z through it, origin in the middle
let l = look(Matter::Pine, &At { p, n, half, seed, px, face: Face::Broken, burn: 0.4, ..At::default() });
// l.albedo (linear), l.normal, l.rough, l.height (m), l.metal
```

`SOLID_WGSL` is the same thing for a shader: `solid_look(SolidAt)`, no bindings.
`tests/solid_gpu.rs` holds the two together. `px` is the width of a pixel at that point; detail
finer than it fades to its average, so nothing sparkles far away. `burn` runs from scorched to
charred, `wet` from dry to soaked, `wear` from
new to worn out (paint leaves the edges first, floors lose their finish). Draw your own sheet:

```sh
cargo run --release --example solids -- sheet.png [--burn 0.7] [--wet 1] [--wear 0.5] [--flat] [pine brick ...]
```

## Earth: ground with something under it

`earth.rs` does the same for soil. It knows how deep a point lies below the untouched surface,
so a footprint, a trench wall and the heap beside it each show the right layer: thatch, topsoil
with roots, subsoil, the rock below. Six soils: forest, loam, garden bed, clay, sandy, chalk.

![Forest, loam and clay: overgrown to trodden, a puddle drying out, a trench wall, loose spoil](docs/solid/earth.jpg)

```rust
use mapsynth::earth::{Earth, Here, look};
let l = look(Earth::Clay, &Here { p, n, deep, px, loose, sat, film, wear, cover });
```

The state is what Foreplay's shared ground map (`foreplay-ground`) holds: loose soil, water in
the pores and on top, wear, living cover. `EARTH_WGSL` is the shader twin: paste it after
`TOOLS_WGSL` (or after all of `SOLID_WGSL`) and call `earth_look(EarthAt)`. The cover is for
ground seen from standing height or further; up close, draw real blades over it.
`cargo run --release --example earth -- sheet.png [--wide 0.2] [clay ...]` draws a sheet.

## Snow and ice

`snow.rs` takes its colours from what ice was measured to do to light (Warren and Brandt 2008),
grain size and density. Powder comes out white, old wet snow a little darker, a hole in the snow
blue inside, ice with few bubbles blue all through. Relief (loose flakes, wind scales, a groomer's
ribs, lumps) is by eye.

![Powder, wind pack, groomed, slush; lumps, a thin layer over rock, light inside a cut, ice](docs/solid/snow.jpg)

```rust
use mapsynth::snow::{At, look};
let l = look(&At { p, n, px, broken: 0.6, ..At::powder() });
```

`reach` in the answer is how far each colour gets into the snow, for light that comes through a
lip or out of a track. `glint` gives the sparks of single crystals. `SNOW_WGSL` is the shader twin
(`snow_look`, `snow_glint`), pasted after `TOOLS_WGSL`. Sheet: `cargo run --release --example snow -- sheet.png`.

## Murals: paintings grown to fit

`mural.rs` paints ceilings and walls. Give it one panel laid out flat, in metres, and it composes
a painting for exactly that shape: a vine climbs from the foot, every scroll touches the one it
grew from and turns the other way, flowers and birds sit in the middle, leaves take what room is
left. The night sky is a sounding plate: gold dust lies along its still lines, a star in every
field that shakes. Nothing is tiled or stretched, and no two seeds are alike.

![Gilded scrolls on blue, on a rib vault seen from the floor](docs/mural/gilded.jpg)
![Pale plaster with vines and birds, and the night sky](docs/mural/vine-night.jpg)

```rust
use mapsynth::mural::{Style, Web, grow};
let painting = grow(&Web { edge, root, heart, seed, note }, Style::Gilded); // strokes, ~10 ms
let page = painting.paint(0.004); // texels: colour, roughness, gold, relief
```

`cargo run --release --example mural -- sheet.png` draws flat panels, `--example vault -- vault.png
--style night` a painted rib vault.

## Carvings: stone relief for walls

`carve.rs` cuts ornament in the manner of late Gothic Spain. A `Field` is any flat outline in
metres, from 0.4 m to 6 m across, filled with net pattern (pomegranates, shells and flowers in its
openings), vines grown for that outline, or rows of shells. Its relief falls to nothing along the
outline, so it sits in any frame. A `Band` is a moulding whose end meets its beginning: rope, balls,
roses, running vine. The relief is centimetres deep, so displace geometry with it.

![A carved wall: window, shafts, vines and net](docs/carve/wall.jpg)

```rust
use mapsynth::carve::{Band, Field, Ornament};
let stone = Field { edge, seed }.cut(Ornament::Net, 0.004); // height, colour, openness per texel
let frieze = Band::Balls.cut(0.14, 3.0, seed, 0.004); // 14 cm wide, 3 m long
```

`cargo run --release --example wall -- wall.png` cuts a whole bay of a church, and `--example vault
-- wall.png --view wall` stands in front of it.

## Tracing: a scan kept as a drawing

`trace.rs` does to a scanned PBR material what tracing a photo into vector art does to a picture. It
finds every stone of a pavement and keeps its outline (64 distances from the middle), how it lies, two
soft colour meshes, one for the stones and one for the bed, and how strong each stone's grain is. That
is all: a square metre of granite setts weighs 85 KB, where the 4k scan it came from weighs 28 MB.

![One traced pavement from standing height down to its crystals](docs/trace/near-and-far.jpg)

```rust
let (drawing, _) = trace(&Scan::load(dir, "my_setts", 1.0)?, 128); // needs the 4k jpgs
std::fs::write("my_setts.trace", drawing.pack())?;

let press = Press::new(&device);                     // feature `gpu`
let recipe = press.load(&device, &queue, &drawing);
let maps = press.bake(&device, &queue, &recipe, 1024); // BC3 + BC5 + BC1, all mip levels
```

There are three ways to draw it:

1. **Baked.** `bake` makes ordinary compressed textures when a level loads, at any size. Drawing them
   costs what drawing any texture costs. This is the one to use.
2. **Baked with grain.** `Press::grain` makes three small textures of the grain that is finer than a
   texel, and `trace_grain` lays them over the others where a texel is larger than a pixel, so a few steps
   from the camera at most. The edges of the stones are drawn sharp there too. Closer than a hand's
   breadth, `trace_extra` works out what even those have no room for.
3. **Live.** `trace_look` works out every pixel from the drawing, with no textures but the small ones of
   the recipe. Sharpest, lightest in memory and slowest.

Slopes too small for a texel or a pixel become roughness, in the mip levels too, so far ground keeps
its sheen. What a tracing loses: litter, moss tufts and anything else that isn't a stone or the bed. It
needs laid stones, some six to fourteen across the picture; bark or grass have no outlines to trace.

`examples/trace_view.rs` draws a traced scan beside the scan at five distances and times each way.

## Velvet and other pile: light among standing fibres

`pile.rs` is for cloth that has no surface to speak of. `stand` says which way the fibres point at a
place: brushed, pushed about by hands, a little unruly from tuft to tuft. `glance` says what light they
send back: little when one looks down between them, more from their sides. So velvet is dark face on,
pale along its edges, and keeps the mark of a hand. `PILES` has silk velvet, mohair plush, velour,
carpet, and silk thread lying flat, which gives damask its turn from light to dark.

```rust
use mapsynth::pile::{glance, pile, stand};
let c = pile("silk velvet").unwrap();
let s = stand(&c, p, n, brush, seed, px); // way the fibres point, tone, height
let out = glance(&c, dye.map(|d| d * s.tone), s.way, n, to_eye, to_light); // times the light
```

`pile_wgsl()` is the same for a shader; a test holds the two together.

## Leather and seat cloth

`hide.rs` is a skin with a grain: pads with creases between them, finer pads inside, wrinkles where it
has been sat upon. `HIDES` has seat leather, old leather, vinyl and smooth calf, and `skin(&hide, p,
seed, px, wear)` gives tone, height and roughness at a place in the space of the piece, so nothing needs
unwrapping. `hide_wgsl()` is the same for a shader. The coarse hopsack of car seats is the cloth
`"seat cloth"` in `cloth.rs`; set its `dye` to the colour of the car.

## Carpets: tied knot by knot

`carpet.rs` designs a carpet for its size and ties it, one dye to the knot: Persian `Medallion` and
`Blossom`, Turkish `Star` and `Prayer`, each in three colourways. Borders hold a whole number of
repeats and turn their corners, and vines are grown for the field that is left. `look` gives the
wool at any distance: single tufts with their depth up close, whole knots averaged far off, dye
lots that drift, worn paths and a fringe.

![Four carpets](docs/carpet/four.jpg)
![A Persian medallion carpet in window light](docs/carpet/floor.jpg)

```rust
use mapsynth::carpet::{Design, weave};
let carpet = weave(Design::Medallion, [1.7, 2.6], seed); // 1.2 million knots, ~0.1 s
let wool = carpet.look([x, y], px); // colour, roughness, height, cover
let page = carpet.page(0.002); // or all of it as texels
```

`cargo run --release --example carpet -- sheet.png` lays them side by side, `--example carpet_floor
-- floor.png [--view near] [star]` puts one on a floor.

## Drawings: people and scenes, as glass or fresco

`sketch.rs` is a drawing in code. Pieces are closed SVG paths in the drawing's own units, laid over
each other, with brown paint on top: tapering brush lines, soft shade, light wiped out of a wash.
The same drawing becomes either of two things:

- `glaze` leads it. Lead runs wherever two pieces meet, and the colour is the light the glass lets through.
- `fresco` paints it on old plaster, with gold leaf where the drawing is gold.

![The Nativity, drawn for a window of four lights](docs/sketch/nativity.jpg)

`people.rs` draws the people: heads with hair, beards, veils and halos, robes that fall in folds,
hands that pray, offer or hold, and wings. `scenes.rs` puts them together. `ceiling.rs` composes a
ceiling for one panel: angels making music in frames of woven squares and foils, packed from the
largest down, on a ground of stars and crosses. Wide panels hang high, so their pattern is larger.

![A ceiling panel in blue and ruby, and the pale one](docs/sketch/angels.jpg)

```rust
use mapsynth::ceiling::{Ground, compose};
let window = mapsynth::scenes::nativity(1).glaze(3.6, 0.002); // metres wide, metres to the texel
let vault = compose(&web, Ground::Night).paint(0.01);         // `web` as for the murals
```

`cargo run --release --example glass -- nativity.png nativity --wide 1500` shows a window against
the sky, `--example mural -- sheet.png angels day` the ceilings. It all runs on the CPU while a level
is made; the game reads finished texels.

## Picture windows after a cartoon

German workshops of the nineteenth century painted their windows from a *cartoon*, a full-size
drawing in light and shadow. `cartoon.rs` works the same way. For every dot you say how much light
falls there, which piece it belongs to, which way it faces and how far off it is; any renderer can
give that. `leaded` cuts the glass, with the extra leads hidden in the dark of the folds, lays on
the paint in brush strokes and stipple, stains brocade in silver yellow, and joins it all with lead
and iron bars. Nobody leads between fingers, so it does not either.

![Two stations of the cross, painted by `cartoon`](docs/cartoon/stations.jpg)

The people above are Foreplay's own, posed and draped by its `foreplay-tableau` crate.
`script.rs` writes the captions: black letter from strokes of a broad pen, and Roman numerals.

```rust
use mapsynth::cartoon::{Cartoon, Glass, Mark};
let window = Cartoon { size, marks, glass: vec![Glass::default(), ruby], step: 0.0003, bars: vec![0.48], lead: 0.0065 }.leaded();
```

## Painted reliefs: Egypt, and what was there before

`bas.rs` is a wall under a chisel. Closed shapes swell from their edges like bodies, raised from the
ground or sunk into it; then come grooves, pigments with their brushwork, and what the centuries took
away: flakes, dust, cracks and lost plaster. Nothing is an image, so a wall can be carved at any
size.

![A king is led before Osiris](docs/tomb/judgement.jpg)

`signs.rs` holds 87 hieroglyphs with the numbers of Gardiner's list, in our own drawing. Texts are
typed the usual way, `M23-X1:R4-X8-Q1:D4`, and set in lines or columns, with rings round the names of
kings. `tomb.rs` draws people and gods after the old canon of eighteen squares, with crests, borders,
thrones and offering tables.

`lost.rs` is invented: black granite with inlays of gold and lines that shine (`Bas::carve_lit` gives
the light as a page of its own). Its script is a real cipher, so a game can hide words in it: the
break in the ring and the core inside give the letter, and `lost::read` turns them back.

![The engine room of builders nobody remembers](docs/tomb/engine.jpg)

```sh
cargo run --release --example tomb -- judgement wall.png --step 0.001
cargo run --release --example tomb -- engine engine.png
cargo run --release --example tomb -- signs signs.png     # every hieroglyph
cargo run --release --example tomb -- letters letters.png # the alphabet of the invented script
```

`passage.rs` and `clock.rs` dress the invented rooms of the Giza adventure: six painted gates (colour,
number, sign), a king's room that repeats the signs in another order, and a hall whose walls explain a
clock of ages.

![The gate of the jackal](docs/tomb/gate.jpg)
![Six ages, each with the rings that call it](docs/tomb/ages.jpg)

```
cargo run --release --example tomb -- gate gate.png --number 2
cargo run --release --example tomb -- ages ages.png   # also room-end room-long room-back night coming pillar sky
```

## Whole objects: grown and baked (experimental)

`object.rs` grows a material over a whole mesh and bakes lighting-like terms into its UV
atlas, so a cheap shader looks close to a path tracer while the sun still moves:

- per texel, with our own BVH (`bvh.rs`): cosine-weighted sky visibility, bent normal, mean
  curvature, thickness, sun exposure over the year, rain runoff along the mesh;
- a **sun-time map**: the sun only moves along its path, so per texel and season the bake
  stores when it comes out, is hidden and goes in; runtime shadows (cast and contact) need no
  shadow map;
- weathering run as processes in object space: water balance (rain, runoff, soil damp vs sun
  drying), dirt (dust, splash, sediment vs wash), logistic moss growth, edge wear;
- bake out albedo, object-space normal, roughness, visibility (bent normal + V), bounce,
  sun-time and cover maps. Meshes come from OBJ files or `mesh.rs` (boulder, trunk, ground).

```sh
cargo run --release --bin mapsynth_object -- --out out/ [--size 1024] [--spp 512] [--obj rock.obj]
```

It renders each scene three ways (plain tiled, baked, reference path tracer) and writes
luminance RMSE and timings to `results_raw.md`.

## Events: regrow the touched patch

`events.rs` turns a grown ground into a living surface. A game sends what happened (tyre slid,
boot stepped, splash, rain, dig) and MapSynth changes the soil state physically (Bekker
sinkage, ruts whose berms hold the rut's volume, compaction, water storage and runoff,
drying, grass recovery, slumping), then re-bakes only the touched 32-texel tiles:

```rust
use mapsynth::events::{Event, Surface};
let mut s = Surface::new("park_dirt", 1024).unwrap();
s.apply(&Event::TyreSlide { path: vec![[0.2, 1.0], [2.8, 1.4]], width: 0.2, load: 3500.0, slip: 0.6 });
s.advance(3.0 * 3600.0);
for r in s.bake() {
    let (albedo_rough, normal) = s.rgba8(r); // upload just this rectangle
}
```

`cargo run --release --bin mapsynth_events -- --out DIR` runs a scripted demo (car, walker,
splash, rain, a day of drying) and writes lit renders and timings.

## How it works

1. **Name the process.** What physically made this surface? Growth strain, deposition and
   rot, fracture and weathering. One engine per process: `bark.rs`, `ground.rs`, `rock.rs`.
2. **Simulate it.** Grow a tileable height field plus per-texel state (age, wetness, which
   piece lies on top).
3. **Bake the layers** a scan ships: albedo, GL normal, roughness, height.
4. **A/B against the scan** (`ab.rs`): same light on both sides, plus numbers: brightness and
   slope spectra per octave, mean tilt, colour, grain direction.
5. **Fit and iterate** (`calib.rs`): only tone is fitted to the scan. Shape always comes from
   changing the simulation, never from painting the output.

Rules for contributions are in [`docs/METHOD.md`](docs/METHOD.md): every change goes through
`ab`, materials stay tileable and deterministic (`tests/grow.rs`), and component colours are
measured from the scan, not picked by eye.

## The whole stack

Each of these does one thing well. They were made to work together, and they meet in Foreplay.

| | What it makes | |
| --- | --- | --- |
| **[Foreplay](https://github.com/xirtus/Foreplay)** | The game engine where all of these meet | **Start here** for a whole game |
| **[Genny](https://github.com/xirtus/genny)** | People, from bones to skin | The people in your world |
| **[Fauna](https://github.com/xirtus/fauna)** | Animals, from bones to fur and feathers | The animals around them |
| **[Uvea](https://github.com/xirtus/uvea)** | Eyes for people and animals, grown and lit by real optics | Looks back at you |
| **[Flora](https://github.com/xirtus/flora)** | Trees, plants and forests | Where both can hide |
| **[Instinct](https://github.com/xirtus/instinct)** | How bodies move: walking, swimming, flying, faces | Moves people and animals |
| **[Eris](https://github.com/xirtus/eris)** | What people and animals want, and what they decide to do | Makes a lion hunt |
| **[MapSynth](https://github.com/xirtus/mapsynth)** | Materials grown from math, no photo textures | You are here |
| **[Tessera](https://github.com/xirtus/Tessera)** | A million small things, each at the detail you can see | Moss, leaves, stones |
| **[Iguazu](https://github.com/xirtus/iguazu)** | Particles that touch the world and stay where they land | Dust, spray, sparks |
| **[Neptune](https://github.com/xirtus/neptune)** | Water: oceans, rivers and waterfalls | Something to swim in |
| **[RockForge](https://github.com/xirtus/rockforge)** | Rocks that split, weather and crack | Something to climb |
| **[Miss Daisy](https://github.com/xirtus/missdaisy)** | Cars, suspension and driving | Something to drive |

If you want materials, you are in the right place. If you want a world made of them, with people and animals in it, start with [Foreplay](https://github.com/xirtus/Foreplay).

## Credits and licence

MapSynth is licensed under the [Mozilla Public License 2.0](LICENSE). It started as the
`foreplay-matsynth` crate in [Foreplay](https://github.com/xirtus/Foreplay), which uses it for
its Flora forests.

The reference scans in the comparison images are from [Poly Haven](https://polyhaven.com) and
are **CC0** (public domain): `bark_willow`, `forrest_ground_01`, `rock_face_04` and
`brown_mud_leaves_01`. No scan files are stored in this repository; `ab` reads them from a
folder you download yourself.
