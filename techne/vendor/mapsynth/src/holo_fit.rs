// SPDX-License-Identifier: MPL-2.0
//! Closed-loop `.mstat 1` automatic parameter fitter for holographic materials.
//!
//! Zero external dependencies, deterministic multi-scale coordinate search scored
//! strictly by [`crate::micro_stats::distance_resolution_invariant`]. Rejects non-finite targets and
//! invalid grid/tile arguments explicitly with `Err(String)`.

use crate::crystal::{self, CrystalKind, CrystalParams};
use crate::holo::MicroStats;
use crate::micro_stats::{analyze_material, distance_resolution_invariant as fit_distance};
use crate::pcb::{self, PcbParams};
use crate::terrain_micro::{self, TerrainMicroKind, TerrainMicroParams};
use crate::weave_micro::{self, WeaveParams, WeavePattern};

/// Result of a closed-loop parameter fit against a target [`MicroStats`] fingerprint.
#[derive(Debug, Clone)]
pub struct FitResult<P> {
    /// Best physical parameters found.
    pub params: P,
    /// Distance from the clamped starting parameters to `target`.
    pub initial_dist: f32,
    /// Distance from `params` to `target` (guaranteed `<= initial_dist`).
    pub final_dist: f32,
    /// Total number of material evaluations performed (including the initial evaluation).
    pub evals: usize,
    /// Micro-statistics achieved by `params`.
    pub achieved: MicroStats,
}

/// Physical bounds for crystal fitting.
const CRYSTAL_GRAIN_MIN: f32 = 0.004;
const CRYSTAL_GRAIN_MAX_FLOOR: f32 = 0.12;
const CRYSTAL_GRAIN_MAX_CEIL: f32 = 2.0;
const CRYSTAL_REF_TILE_M: f32 = 0.16;
const CRYSTAL_RELIEF_MIN: f32 = 0.001;
const CRYSTAL_RELIEF_MAX: f32 = 0.06;

/// Tile-aware physical grain-scale bounds `(min_m, max_m)` for crystal fitting.
///
/// Preserves `[0.004, 0.12]` on small tiles (`tile_m <= 0.25 m`) and scales the upper bound
/// to `(tile_m * 0.45).clamp(0.12, 2.0)` on macro tiles so coordinate search never collapses
/// against a frozen `0.12 m` ceiling. When `tile_m > 1.0 m`, raises `min_m` to
/// `tile_m * 0.008` so candidate grains stay safely above the fit grid's Nyquist floor.
#[inline]
pub fn crystal_grain_bounds(tile_m: f32) -> (f32, f32) {
    let safe_tile = if tile_m.is_finite() && tile_m > 0.0 {
        tile_m
    } else {
        CRYSTAL_REF_TILE_M
    };
    let max_grain = (safe_tile * 0.45).clamp(CRYSTAL_GRAIN_MAX_FLOOR, CRYSTAL_GRAIN_MAX_CEIL);
    let min_grain = if safe_tile > 1.0 {
        (safe_tile * 0.008).max(CRYSTAL_GRAIN_MIN)
    } else {
        CRYSTAL_GRAIN_MIN
    }
    .min(max_grain * 0.5);
    (min_grain, max_grain)
}

/// Physical bounds for weave fitting.
const WEAVE_PITCH_MIN: f32 = 0.0005;
const WEAVE_PITCH_MAX: f32 = 0.04;
const WEAVE_TWIST_MIN: f32 = 20.0;
const WEAVE_TWIST_MAX: f32 = 600.0;

/// Physical bounds for PCB fitting.
const PCB_PITCH_MIN: f32 = 0.0005;
const PCB_PITCH_MAX: f32 = 0.015;
const PCB_TRACE_MIN: f32 = 0.00005;
const PCB_TRACE_MAX_RATIO: f32 = 0.30;

/// Maximum consecutive greedy extension steps along a single improving coordinate direction.
const MAX_LINE_STEPS: usize = 3;

#[derive(Debug, Clone, Copy)]
struct AxisSpec {
    min: f32,
    max: f32,
    step: f32,
    log_scale: bool,
}

impl AxisSpec {
    #[inline]
    fn clamp(self, v: f32) -> f32 {
        v.clamp(self.min, self.max)
    }

    #[inline]
    fn step_value(self, v: f32, dir: f32, scale: f32) -> f32 {
        let delta = self.step * scale * dir;
        let next = if self.log_scale {
            v * delta.exp()
        } else {
            v + delta
        };
        self.clamp(next)
    }
}

/// Verify every numeric field of `target` is finite and `size_m > 0`.
fn validate_target(target: &MicroStats) -> Result<(), String> {
    if !target.size_m.is_finite() || target.size_m <= 0.0 {
        return Err(format!("invalid target MicroStats: size_m={}", target.size_m));
    }
    let scalars = [
        ("slope_mean", target.slope_mean),
        ("slope_std", target.slope_std),
        ("slope_skew", target.slope_skew),
        ("slope_kurtosis", target.slope_kurtosis),
        ("rough_mean", target.rough_mean),
        ("rough_std", target.rough_std),
    ];
    for (name, val) in scalars {
        if !val.is_finite() {
            return Err(format!("invalid target MicroStats: non-finite {name}"));
        }
    }
    if target.azimuth_hist.iter().any(|v| !v.is_finite()) {
        return Err("invalid target MicroStats: non-finite azimuth_hist".to_string());
    }
    if target.tilt_hist.iter().any(|v| !v.is_finite()) {
        return Err("invalid target MicroStats: non-finite tilt_hist".to_string());
    }
    if target.relief_quantiles.iter().any(|v| !v.is_finite()) {
        return Err("invalid target MicroStats: non-finite relief_quantiles".to_string());
    }
    if target.octave_slope_var.iter().any(|v| !v.is_finite()) {
        return Err("invalid target MicroStats: non-finite octave_slope_var".to_string());
    }
    for (i, m) in target.minkowski.iter().enumerate() {
        if !m.threshold.is_finite()
            || !m.area.is_finite()
            || !m.perimeter.is_finite()
            || !m.euler.is_finite()
        {
            return Err(format!(
                "invalid target MicroStats: non-finite minkowski[{i}]"
            ));
        }
    }
    Ok(())
}

fn validate_grid(size: usize, tile_m: f32) -> Result<(), String> {
    if size < 2 {
        return Err(format!("invalid fit grid size {size}: must be >= 2"));
    }
    if !tile_m.is_finite() || tile_m <= 0.0 {
        return Err(format!("invalid fit tile_m {tile_m}: must be finite and > 0"));
    }
    Ok(())
}

fn ensure_finite(name: &str, v: f32) -> Result<f32, String> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("invalid start parameter: non-finite {name}"))
    }
}

fn clamp_crystal(p: CrystalParams, tile_m: f32) -> Result<CrystalParams, String> {
    let (grain_min, grain_max) = crystal_grain_bounds(tile_m);
    Ok(CrystalParams {
        grain_scale_m: ensure_finite("grain_scale_m", p.grain_scale_m)?
            .clamp(grain_min, grain_max),
        relief_m: ensure_finite("relief_m", p.relief_m)?
            .clamp(CRYSTAL_RELIEF_MIN, CRYSTAL_RELIEF_MAX),
        crack_density: ensure_finite("crack_density", p.crack_density)?.clamp(0.0, 1.0),
        wet: ensure_finite("wet", p.wet)?.clamp(0.0, 1.0),
        wear: ensure_finite("wear", p.wear)?.clamp(0.0, 1.0),
        seed: p.seed,
    })
}

fn clamp_weave(p: WeaveParams) -> Result<WeaveParams, String> {
    let twist = ensure_finite("twist_turns_per_m", p.twist_turns_per_m)?;
    let sign = if twist < 0.0 { -1.0 } else { 1.0 };
    let twist_mag = twist.abs().clamp(WEAVE_TWIST_MIN, WEAVE_TWIST_MAX);
    Ok(WeaveParams {
        yarn_pitch_m: ensure_finite("yarn_pitch_m", p.yarn_pitch_m)?
            .clamp(WEAVE_PITCH_MIN, WEAVE_PITCH_MAX),
        ply_count: p.ply_count.clamp(1, 6),
        twist_turns_per_m: sign * twist_mag,
        wear: ensure_finite("wear", p.wear)?.clamp(0.0, 1.0),
        wet: ensure_finite("wet", p.wet)?.clamp(0.0, 1.0),
        fuzz: ensure_finite("fuzz", p.fuzz)?.clamp(0.0, 1.0),
        seed: p.seed,
    })
}

#[inline]
fn pcb_trace_max(pitch_m: f32) -> f32 {
    (pitch_m * PCB_TRACE_MAX_RATIO).max(PCB_TRACE_MIN)
}

fn clamp_pcb(p: PcbParams) -> Result<PcbParams, String> {
    let pitch = ensure_finite("pitch_m", p.pitch_m)?.clamp(PCB_PITCH_MIN, PCB_PITCH_MAX);
    let max_trace = pcb_trace_max(pitch);
    Ok(PcbParams {
        pitch_m: pitch,
        trace_width_m: ensure_finite("trace_width_m", p.trace_width_m)?
            .clamp(PCB_TRACE_MIN, max_trace),
        mask: p.mask,
        finish: p.finish,
        defect_rate: ensure_finite("defect_rate", p.defect_rate)?.clamp(0.0, 1.0),
        wear: ensure_finite("wear", p.wear)?.clamp(0.0, 1.0),
        wet: ensure_finite("wet", p.wet)?.clamp(0.0, 1.0),
        seed: p.seed,
    })
}

/// Deterministic multi-scale coordinate search with bounded greedy line extension.
///
/// Always starts from the already-evaluated `(best_params, best_stats, best_dist)` so
/// callers (e.g. template selection in [`fit_crystal_kind`]) avoid redundant bakes.
/// Accepts candidates strictly when `cand_dist < best_dist`, guaranteeing monotone
/// non-increasing distance and exact determinism.
fn coordinate_search<P, F, G, S>(
    target: &MicroStats,
    mut best_params: P,
    mut best_stats: MicroStats,
    initial_dist: f32,
    axes: &[AxisSpec],
    passes: usize,
    eval_fn: &mut F,
    get: G,
    set: S,
) -> FitResult<P>
where
    P: Copy,
    F: FnMut(&P) -> MicroStats,
    G: Fn(&P, usize) -> f32,
    S: Fn(&P, usize, f32) -> P,
{
    let mut best_dist = initial_dist;
    let mut evals = 1usize;

    for pass in 0..passes {
        let scale = 0.5_f32.powi(pass as i32);
        let mut improved_in_pass = false;

        for (axis_idx, &spec) in axes.iter().enumerate() {
            let cur_val = get(&best_params, axis_idx);
            let mut chosen_dir = 0.0_f32;

            for &dir in &[1.0_f32, -1.0_f32] {
                let next_val = spec.step_value(cur_val, dir, scale);
                let cand = set(&best_params, axis_idx, next_val);
                if (get(&cand, axis_idx) - cur_val).abs() <= 1e-7 {
                    continue;
                }
                let cand_stats = eval_fn(&cand);
                let cand_dist = fit_distance(target, &cand_stats);
                evals += 1;

                if cand_dist.is_finite() && cand_dist < best_dist {
                    best_params = cand;
                    best_stats = cand_stats;
                    best_dist = cand_dist;
                    chosen_dir = dir;
                    improved_in_pass = true;
                    break;
                }
            }

            // Greedy line extension along the winning direction so far-off starts converge fast.
            if chosen_dir != 0.0 {
                for _ in 0..MAX_LINE_STEPS {
                    let prev_val = get(&best_params, axis_idx);
                    let next_val = spec.step_value(prev_val, chosen_dir, scale);
                    let cand = set(&best_params, axis_idx, next_val);
                    if (get(&cand, axis_idx) - prev_val).abs() <= 1e-7 {
                        break;
                    }
                    let cand_stats = eval_fn(&cand);
                    let cand_dist = fit_distance(target, &cand_stats);
                    evals += 1;

                    if cand_dist.is_finite() && cand_dist < best_dist {
                        best_params = cand;
                        best_stats = cand_stats;
                        best_dist = cand_dist;
                    } else {
                        break;
                    }
                }
            }
        }

        if !improved_in_pass {
            break;
        }
    }

    debug_assert!(best_dist <= initial_dist);

    FitResult {
        params: best_params,
        initial_dist,
        final_dist: best_dist,
        evals,
        achieved: best_stats,
    }
}

#[inline]
fn eval_crystal(
    kind: CrystalKind,
    params: &CrystalParams,
    size: usize,
    tile_m: f32,
) -> MicroStats {
    let mat = crystal::bake_tile(kind, size, tile_m, params);
    analyze_material(&mat, tile_m, kind.name())
}

#[inline]
fn eval_weave(
    pattern: WeavePattern,
    params: &WeaveParams,
    size: usize,
    tile_m: f32,
) -> MicroStats {
    let mat = weave_micro::bake(pattern, size, tile_m, params);
    analyze_material(&mat, tile_m, "weave")
}

#[inline]
fn eval_pcb(params: &PcbParams, size: usize, tile_m: f32) -> MicroStats {
    let mat = pcb::bake(params, tile_m, size);
    analyze_material(&mat, tile_m, "pcb")
}

fn crystal_axes(tile_m: f32) -> [AxisSpec; 5] {
    let (grain_min, grain_max) = crystal_grain_bounds(tile_m);
    [
        AxisSpec { min: grain_min, max: grain_max, step: 0.65, log_scale: true },
        AxisSpec { min: CRYSTAL_RELIEF_MIN, max: CRYSTAL_RELIEF_MAX, step: 0.55, log_scale: true },
        AxisSpec { min: 0.0, max: 1.0, step: 0.30, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
    ]
}

fn refine_crystal_from(
    target: &MicroStats,
    kind: CrystalKind,
    start: CrystalParams,
    start_stats: MicroStats,
    initial_dist: f32,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> FitResult<CrystalParams> {
    let axes = crystal_axes(tile_m);
    let mut eval = |p: &CrystalParams| eval_crystal(kind, p, size, tile_m);
    coordinate_search(
        target,
        start,
        start_stats,
        initial_dist,
        &axes,
        passes,
        &mut eval,
        |p, i| match i {
            0 => p.grain_scale_m,
            1 => p.relief_m,
            2 => p.crack_density,
            3 => p.wet,
            _ => p.wear,
        },
        |p, i, v| {
            let mut q = *p;
            match i {
                0 => q.grain_scale_m = v,
                1 => q.relief_m = v,
                2 => q.crack_density = v,
                3 => q.wet = v,
                _ => q.wear = v,
            }
            q
        },
    )
}

/// Fit crystal/gravel parameters to match `target` using deterministic multi-scale
/// coordinate search over `grain_scale_m`, `relief_m`, `crack_density`, `wet`, and `wear`.
pub fn fit_crystal(
    target: &MicroStats,
    kind: CrystalKind,
    start: CrystalParams,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<FitResult<CrystalParams>, String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;
    let start = clamp_crystal(start, tile_m)?;
    let start_stats = eval_crystal(kind, &start, size, tile_m);
    let initial_dist = fit_distance(target, &start_stats);
    if !initial_dist.is_finite() {
        return Err("invalid initial crystal distance (non-finite)".to_string());
    }
    Ok(refine_crystal_from(
        target,
        kind,
        start,
        start_stats,
        initial_dist,
        size,
        tile_m,
        passes,
    ))
}

/// Score all four [`CrystalKind`] presets against `target`, then refine the winning archetype.
///
/// Scales each preset's starting `grain_scale_m` proportional to `tile_m` so macro-tile
/// scans begin in the right octave instead of hitting a small-tile seed floor.
pub fn fit_crystal_kind(
    target: &MicroStats,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<(CrystalKind, FitResult<CrystalParams>), String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;

    let seed_scale = tile_m / CRYSTAL_REF_TILE_M;
    let mut best: Option<(CrystalKind, CrystalParams, MicroStats, f32)> = None;
    for kind in CrystalKind::ALL {
        let mut preset = CrystalParams::preset(kind);
        preset.grain_scale_m *= seed_scale;
        let preset = clamp_crystal(preset, tile_m)?;
        let stats = eval_crystal(kind, &preset, size, tile_m);
        let d = fit_distance(target, &stats);
        if !d.is_finite() {
            return Err(format!(
                "invalid preset distance for crystal kind '{}'",
                kind.name()
            ));
        }
        if best.as_ref().is_none_or(|b| d < b.3) {
            best = Some((kind, preset, stats, d));
        }
    }

    let (win_kind, win_params, win_stats, win_dist) = best.expect("CrystalKind::ALL is non-empty");
    let mut result = refine_crystal_from(
        target, win_kind, win_params, win_stats, win_dist, size, tile_m, passes,
    );
    // Include the 3 non-winning preset evaluations in the reported budget.
    result.evals += CrystalKind::ALL.len() - 1;
    Ok((win_kind, result))
}

/// Fit woven textile parameters to match `target` using deterministic multi-scale
/// coordinate search over `yarn_pitch_m`, `twist_turns_per_m`, `wear`, and `fuzz`.
pub fn fit_weave(
    target: &MicroStats,
    pattern: WeavePattern,
    start: WeaveParams,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<FitResult<WeaveParams>, String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;
    let start = clamp_weave(start)?;
    let twist_sign = if start.twist_turns_per_m < 0.0 { -1.0 } else { 1.0 };

    let start_stats = eval_weave(pattern, &start, size, tile_m);
    let initial_dist = fit_distance(target, &start_stats);
    if !initial_dist.is_finite() {
        return Err("invalid initial weave distance (non-finite)".to_string());
    }

    let axes = [
        AxisSpec { min: WEAVE_PITCH_MIN, max: WEAVE_PITCH_MAX, step: 0.60, log_scale: true },
        AxisSpec { min: WEAVE_TWIST_MIN, max: WEAVE_TWIST_MAX, step: 0.50, log_scale: true },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
    ];

    let mut eval = |p: &WeaveParams| eval_weave(pattern, p, size, tile_m);
    let result = coordinate_search(
        target,
        start,
        start_stats,
        initial_dist,
        &axes,
        passes,
        &mut eval,
        |p, i| match i {
            0 => p.yarn_pitch_m,
            1 => p.twist_turns_per_m.abs(),
            2 => p.wear,
            _ => p.fuzz,
        },
        |p, i, v| {
            let mut q = *p;
            match i {
                0 => q.yarn_pitch_m = v,
                1 => q.twist_turns_per_m = twist_sign * v,
                2 => q.wear = v,
                _ => q.fuzz = v,
            }
            q
        },
    );
    Ok(result)
}

/// Fit procedural PCB parameters to match `target` using deterministic multi-scale
/// coordinate search over `pitch_m`, `trace_width_m`, `defect_rate`, and `wear`.
pub fn fit_pcb(
    target: &MicroStats,
    start: PcbParams,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<FitResult<PcbParams>, String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;
    let start = clamp_pcb(start)?;

    let start_stats = eval_pcb(&start, size, tile_m);
    let initial_dist = fit_distance(target, &start_stats);
    if !initial_dist.is_finite() {
        return Err("invalid initial PCB distance (non-finite)".to_string());
    }

    let axes = [
        AxisSpec { min: PCB_PITCH_MIN, max: PCB_PITCH_MAX, step: 0.50, log_scale: true },
        AxisSpec {
            min: PCB_TRACE_MIN,
            max: pcb_trace_max(PCB_PITCH_MAX),
            step: 0.45,
            log_scale: true,
        },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
    ];

    let mut eval = |p: &PcbParams| {
        debug_assert!(
            p.trace_width_m >= PCB_TRACE_MIN && p.trace_width_m <= pcb_trace_max(p.pitch_m),
            "PCB trace_width_m {} out of bounds for pitch_m {}",
            p.trace_width_m,
            p.pitch_m
        );
        eval_pcb(p, size, tile_m)
    };
    let result = coordinate_search(
        target,
        start,
        start_stats,
        initial_dist,
        &axes,
        passes,
        &mut eval,
        |p, i| match i {
            0 => p.pitch_m,
            1 => p.trace_width_m,
            2 => p.defect_rate,
            _ => p.wear,
        },
        |p, i, v| {
            let mut q = *p;
            match i {
                0 => {
                    q.pitch_m = v;
                    q.trace_width_m = q.trace_width_m.clamp(PCB_TRACE_MIN, pcb_trace_max(v));
                }
                1 => {
                    q.trace_width_m = v.clamp(PCB_TRACE_MIN, pcb_trace_max(q.pitch_m));
                }
                2 => q.defect_rate = v,
                _ => q.wear = v,
            }
            q
        },
    );
    Ok(result)
}

/// Fit a [`TerrainMicroParams`] archetype to `target` via deterministic coordinate search.
///
/// Searches `scale_m`, `relief_m`, `crack_density`, `wet`, and `wear`, scaling `scale_m`
/// bounds dynamically with `tile_m` so both close macro tiles and multi-metre field scans fit cleanly.
pub fn fit_terrain(
    target: &MicroStats,
    kind: TerrainMicroKind,
    start: TerrainMicroParams,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<FitResult<TerrainMicroParams>, String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;
    if !start.scale_m.is_finite()
        || !start.relief_m.is_finite()
        || !start.wind_angle_rad.is_finite()
        || !start.crack_density.is_finite()
        || !start.wet.is_finite()
        || !start.wear.is_finite()
    {
        return Err("start terrain params must be finite".to_string());
    }
    let scale_min = (tile_m * 0.02).clamp(0.01, 0.25);
    let scale_max = (tile_m * 0.85).clamp(0.16, 4.0);
    let relief_min = 0.002;
    let relief_max = (tile_m * 0.25).clamp(0.08, 0.60);
    let clamped = TerrainMicroParams {
        scale_m: start.scale_m.clamp(scale_min, scale_max),
        relief_m: start.relief_m.clamp(relief_min, relief_max),
        wind_angle_rad: start.wind_angle_rad,
        crack_density: start.crack_density.clamp(0.0, 1.0),
        wet: start.wet.clamp(0.0, 1.0),
        wear: start.wear.clamp(0.0, 1.0),
        seed: start.seed,
    };
    let axes = [
        AxisSpec { min: scale_min, max: scale_max, step: 1.55, log_scale: true },
        AxisSpec { min: relief_min, max: relief_max, step: 1.65, log_scale: true },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
        AxisSpec { min: 0.0, max: 1.0, step: 0.25, log_scale: false },
    ];
    let mut eval = |p: &TerrainMicroParams| {
        let m = terrain_micro::bake(kind, size, tile_m, p);
        analyze_material(&m, tile_m, kind.name())
    };
    let start_stats = eval(&clamped);
    let initial_dist = fit_distance(target, &start_stats);
    let result = coordinate_search(
        target,
        clamped,
        start_stats,
        initial_dist,
        &axes,
        passes,
        &mut eval,
        |p, i| match i {
            0 => p.scale_m,
            1 => p.relief_m,
            2 => p.crack_density,
            3 => p.wet,
            _ => p.wear,
        },
        |p, i, v| {
            let mut q = *p;
            match i {
                0 => q.scale_m = v.clamp(scale_min, scale_max),
                1 => q.relief_m = v.clamp(relief_min, relief_max),
                2 => q.crack_density = v.clamp(0.0, 1.0),
                3 => q.wet = v.clamp(0.0, 1.0),
                _ => q.wear = v.clamp(0.0, 1.0),
            }
            q
        },
    );
    Ok(result)
}

/// Score all 4 [`TerrainMicroKind`] presets against `target`, then refine the winning archetype.
pub fn fit_terrain_kind(
    target: &MicroStats,
    size: usize,
    tile_m: f32,
    passes: usize,
) -> Result<(TerrainMicroKind, FitResult<TerrainMicroParams>), String> {
    validate_target(target)?;
    validate_grid(size, tile_m)?;
    let mut best_kind = TerrainMicroKind::WindSand;
    let mut best_params = TerrainMicroParams::preset(best_kind);
    let mut best_dist = f32::MAX;
    let mut total_evals = 0usize;
    let scale_factor = (tile_m / 1.0).clamp(0.15, 3.0);
    for kind in TerrainMicroKind::ALL {
        let base = TerrainMicroParams::preset(kind);
        let scaled = TerrainMicroParams {
            scale_m: (base.scale_m * scale_factor).clamp((tile_m * 0.02).clamp(0.01, 0.25), (tile_m * 0.85).clamp(0.16, 4.0)),
            relief_m: (base.relief_m * scale_factor).clamp(0.002, (tile_m * 0.25).clamp(0.08, 0.60)),
            ..base
        };
        let mat = terrain_micro::bake(kind, size, tile_m, &scaled);
        let st = analyze_material(&mat, tile_m, kind.name());
        let d = fit_distance(target, &st);
        total_evals += 1;
        if d < best_dist {
            best_dist = d;
            best_kind = kind;
            best_params = scaled;
        }
    }
    let mut res = fit_terrain(target, best_kind, best_params, size, tile_m, passes)?;
    res.evals += total_evals;
    Ok((best_kind, res))
}

/// Format a concise one-line summary of a closed-loop fit run.
pub fn format_fit_report(
    label: &str,
    initial_dist: f32,
    final_dist: f32,
    evals: usize,
    params_summary: &str,
) -> String {
    let improvement_pct = if initial_dist.is_finite() && initial_dist > 1e-12 && final_dist.is_finite() {
        (1.0 - final_dist / initial_dist) * 100.0
    } else {
        0.0
    };
    format!(
        "[{label}] dist {initial_dist:.4} -> {final_dist:.4} ({improvement_pct:.1}% reduction), evals={evals}, {params_summary}"
    )
}
