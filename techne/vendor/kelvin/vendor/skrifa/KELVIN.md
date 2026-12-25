# skrifa 0.44.0, patched

Copy of skrifa 0.44.0 (MIT OR Apache-2.0) from crates.io. The workspace `Cargo.toml` patches `skrifa` to this directory.

One change, in `src/outline/glyf/hint/instance.rs` (`setup`): the control value table is scaled as FreeType 2.13.3 does in `tt_size_run_prep` (`FT_MulFix( cvt / 64, scale )` with the full 16.16 scale). skrifa 0.44.0 and 0.50.0 scale the 26.6 value by `scale >> 6`, which gives other low bits. Without the change, Lato at 358 ppem hints one 26.6 unit away from `kicad-cli` (jetson-agx-thor-baseboard User_Eco1 and User_Eco2).

Dev-dependencies and the `Cargo.toml.orig`, `scripts` and `tests` folders are not copied.

## Source of the change

- FreeType file and function: `src/truetype/ttobjs.c`, `tt_size_run_prep` (the loop `size->cvt[i] = FT_MulFix( face->cvt[i] / 64, size->ttmetrics.scale );`, line 996 of 2.13.3, source in `D:/kelvin/ref/freetype/freetype-VER-2-13-3`). The comment there says that the integer division by 64 must be applied to the first argument.
- Read and measured. The agent read the FreeType source, and measured both interpreters: a FreeType 2.13.3 build with a trace in `TT_RunIns`, and a copy of skrifa with the same trace, on Lato Regular "S" at 358 ppem. The first divergence is the `RCVT` in the `prep` program (11788 in FreeType, 11787 in skrifa). `kicad-cli` was the oracle for the end result (`render-cache-compare`, `board-plot-compare`).
- Rule: no second change in this directory without a gate number that needs it.
- Upstream pull request: https://github.com/googlefonts/fontations/pull/2478. Drop this directory when a release contains the fix.
