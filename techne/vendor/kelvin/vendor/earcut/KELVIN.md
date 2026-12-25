# earcut 0.4.12, patched

Copy of earcut 0.4.12 (MIT OR Apache-2.0, ISC for the parts from mapbox/earcut) from crates.io. The workspace `Cargo.toml` patches `earcut` to this directory.

One change, in `src/lib.rs`: `is_ear_hashed` asks a uniform grid of the ring's nodes (`Grid`, at the end of the file) for the nodes that can block an ear, instead of walking the z-order list over the whole z range of the triangle's box. The grid tests the same nodes with the same test, less the nodes that provably fail it (the proof is in the comment above `Grid`), so the triangles and their order are the same. It falls back to the walk for a thin triangle, a wide box, a ring under 1,024 nodes or coordinates that are not integers under 2^31 in magnitude.

Measured on the largest zone fills of the bench boards (fractured polygons without holes, one thread): vme-wren 159,766 points 1,373 to 1,623 ms before, 120 to 194 ms after; jetson 77,389 points 414 to 442 ms before, 53 to 55 ms after. The walk visited about 1,260 nodes for each ear test on these polygons; the grid visits about 40.

Dev-dependencies, benches, examples and the `Cargo.toml.orig` are not copied.

Rule: no second change in this directory without a measured gain or a gate that needs it. Proof of the change: the scene digests of the bench boards and of every board of `xtask pcb-scene-compare` are equal before and after (`docs/progress/speed-scene-build-2.md`).
