//! Coarse mask selectors for `MagicSelect`, `SkyAuto`, and `SkinAuto` local adjustment layers.

use super::{
    local_masks::{GuideGrid, OklabColor, smoothstep, usize_to_f32},
    local_masks_gpu::{for_each_row_indexed_mut, run_geodesic_sweeps},
};
use crate::recipe::LocalAdjustmentLayer;

const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;
const FULL_CIRCLE_DEG: f32 = 360.0;
const HALF_CIRCLE_DEG: f32 = 180.0;
const SKY_SEED_TOP_FRAC: f32 = 0.10;
const SKIN_CENTER_HUE_DEG: f32 = 40.0;
const SKIN_HALF_WIDTH_DEG: f32 = 34.0;
const MAX_SKY_SEED_CLUSTERS: usize = 16;
const SKY_SEED_MIN_OKLAB_DIST: f32 = 0.03;
const SKY_SEED_MIN_OKLAB_DIST_SQ: f32 = SKY_SEED_MIN_OKLAB_DIST * SKY_SEED_MIN_OKLAB_DIST;

#[derive(Clone, Copy)]
struct SampledSeed {
    grid_x: usize,
    grid_y: usize,
    lab: OklabColor,
}

#[inline]
pub(super) fn f32_to_usize_clamped(val: f32, min: usize, max: usize) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative float fits cleanly in usize"
    )]
    {
        (val.max(0.0).round() as usize).clamp(min, max)
    }
}

fn sample_seed_lab(grid: &GuideGrid, norm_x: f32, norm_y: f32) -> SampledSeed {
    let gw = grid.dims.width_usize();
    let gh = grid.dims.height_usize();
    let cx = f32_to_usize_clamped(norm_x.clamp(0.0, 1.0) * usize_to_f32(gw - 1), 0, gw - 1);
    let cy = f32_to_usize_clamped(norm_y.clamp(0.0, 1.0) * usize_to_f32(gh - 1), 0, gh - 1);
    let mut sum_l = 0.0_f32;
    let mut sum_a = 0.0_f32;
    let mut sum_b = 0.0_f32;
    let mut count = 0.0_f32;
    for y in cy.saturating_sub(1)..=(cy + 1).min(gh - 1) {
        for x in cx.saturating_sub(1)..=(cx + 1).min(gw - 1) {
            let cell = grid.lab[y * gw + x];
            sum_l += cell.l;
            sum_a += cell.a;
            sum_b += cell.b;
            count += 1.0;
        }
    }
    let inv = 1.0 / count.max(1.0);
    SampledSeed {
        grid_x: cx,
        grid_y: cy,
        lab: OklabColor {
            l: sum_l * inv,
            a: sum_a * inv,
            b: sum_b * inv,
        },
    }
}

pub(super) fn build_magic_select_coarse(
    grid: &GuideGrid,
    layer: &LocalAdjustmentLayer,
) -> Vec<f32> {
    let gw = grid.dims.width_usize();
    let gh = grid.dims.height_usize();
    let total = grid.dims.cell_count();
    let mut pos_seeds = Vec::new();
    let mut neg_seeds = Vec::new();
    for seed in &layer.seeds {
        let sampled = sample_seed_lab(grid, seed.x, seed.y);
        if seed.is_positive {
            pos_seeds.push(sampled);
        } else {
            neg_seeds.push(sampled);
        }
    }
    if pos_seeds.is_empty() {
        return vec![0.0; total];
    }

    let tightness = layer.selectivity.clamp(0.05, 1.0);
    let color_tol = 0.42 - 0.30 * tightness;
    let edge_w = 0.20 + 1.40 * tightness;
    let step_cost = 0.35 / usize_to_f32(gw.max(gh));

    let mut geo_pos = vec![10.0_f32; total];
    for seed in &pos_seeds {
        geo_pos[seed.grid_y * gw + seed.grid_x] = 0.0;
    }
    run_geodesic_sweeps(&mut geo_pos, &grid.lab, grid.dims, step_cost, edge_w);

    let mut mask = vec![0.0_f32; total];
    for idx in 0..total {
        let cell = grid.lab[idx];
        let min_pos_c = pos_seeds
            .iter()
            .map(|seed| cell.distance(seed.lab))
            .fold(f32::INFINITY, f32::min);
        let color_aff = 1.0 - smoothstep(color_tol * 0.45, color_tol * 1.45, min_pos_c);
        let geo_aff = 1.0 - smoothstep(color_tol * 0.60, color_tol * 2.10, geo_pos[idx]);
        let mut weight = color_aff * (0.35 + 0.65 * geo_aff);

        if !neg_seeds.is_empty() {
            let min_neg_c = neg_seeds
                .iter()
                .map(|seed| cell.distance(seed.lab))
                .fold(f32::INFINITY, f32::min);
            if min_neg_c < min_pos_c * 1.08 {
                let suppress = smoothstep(min_neg_c * 0.7, min_pos_c * 1.15 + 0.02, min_pos_c);
                weight *= 1.0 - suppress;
            }
        }
        mask[idx] = weight.clamp(0.0, 1.0);
    }
    mask
}

fn dedup_sky_seed_clusters(seeds: &[OklabColor]) -> Vec<OklabColor> {
    let mut reps: Vec<OklabColor> = Vec::with_capacity(seeds.len().min(MAX_SKY_SEED_CLUSTERS));
    let n = seeds.len();
    let stride = (n / MAX_SKY_SEED_CLUSTERS).max(1);
    for phase in 0..stride {
        let mut idx = phase;
        while idx < n && reps.len() < MAX_SKY_SEED_CLUSTERS {
            let cand = seeds[idx];
            let distinct = reps.iter().all(|rep| {
                let dl = cand.l - rep.l;
                let da = cand.a - rep.a;
                let db = cand.b - rep.b;
                dl * dl + da * da + db * db >= SKY_SEED_MIN_OKLAB_DIST_SQ
            });
            if distinct {
                reps.push(cand);
            }
            idx += stride;
        }
        if reps.len() >= MAX_SKY_SEED_CLUSTERS {
            break;
        }
    }
    reps
}

pub(super) fn build_sky_auto_coarse(grid: &GuideGrid, layer: &LocalAdjustmentLayer) -> Vec<f32> {
    let gw = grid.dims.width_usize();
    let gh = grid.dims.height_usize();
    let total = grid.dims.cell_count();
    let top_rows = f32_to_usize_clamped(usize_to_f32(gh) * SKY_SEED_TOP_FRAC, 2, 16);
    let mut seed_labs = Vec::new();
    let mut geo = vec![10.0_f32; total];

    let mut top_lumas: Vec<f32> = (0..top_rows.min(gh))
        .flat_map(|y| (0..gw).map(move |x| grid.lab[y * gw + x].l))
        .collect();
    let mid_idx = top_lumas.len() / 2;
    let median_top_l = if top_lumas.is_empty() {
        0.35
    } else {
        *top_lumas.select_nth_unstable_by(mid_idx, f32::total_cmp).1
    }
    .max(0.26);

    for y in 0..top_rows.min(gh) {
        for x in 0..gw {
            let idx = y * gw + x;
            let cell = grid.lab[idx];
            let is_cool_or_neutral = cell.b <= 0.045;
            if cell.l >= median_top_l * 0.85 && is_cool_or_neutral && grid.grad[idx] < 0.11 {
                geo[idx] = 0.0;
                if x % 6 == 0 && y % 3 == 0 {
                    seed_labs.push(cell);
                }
            }
        }
    }
    if seed_labs.is_empty() {
        for x in 0..gw {
            if grid.lab[x].l >= median_top_l {
                geo[x] = 0.0;
                seed_labs.push(grid.lab[x]);
            }
        }
    }
    if seed_labs.is_empty() {
        return vec![0.0; total];
    }
    let seed_labs = dedup_sky_seed_clusters(&seed_labs);

    let tightness = layer.selectivity.clamp(0.05, 1.0);
    let edge_w = 2.80 + 5.50 * tightness;
    let step_cost = 0.28 / usize_to_f32(gh.max(1));
    run_geodesic_sweeps(&mut geo, &grid.lab, grid.dims, step_cost, edge_w);

    let color_tol = 0.34 - 0.16 * tightness;
    let inv_gh = 1.0 / usize_to_f32(gh.saturating_sub(1).max(1));
    let mut mask = vec![0.0_f32; total];
    let eval_row = |(y, mask_row): (usize, &mut [f32])| {
        let vertical_prior = 1.0 - smoothstep(0.56, 0.90, usize_to_f32(y) * inv_gh);
        let row_off = y * gw;
        for (x, dst_cell) in mask_row.iter_mut().enumerate() {
            let idx = row_off + x;
            let cell = grid.lab[idx];
            let cool_cell = cell.b <= 0.04;
            let mut min_sq = f32::INFINITY;
            for &s in &seed_labs {
                let dl = if cool_cell && cell.l > s.l {
                    (cell.l - s.l) * 0.35
                } else {
                    (cell.l - s.l) * 1.35
                };
                let da = (cell.a - s.a) * 2.4;
                let db = (cell.b - s.b) * 2.4;
                let sq = dl * dl + da * da + db * db;
                if sq < min_sq {
                    min_sq = sq;
                }
            }
            let c_w = 1.0 - smoothstep(color_tol * 0.45, color_tol * 1.35, min_sq.sqrt());
            let g_w = 1.0 - smoothstep(0.18, 0.56 - 0.22 * tightness, geo[idx]);
            *dst_cell = (c_w * g_w * vertical_prior).clamp(0.0, 1.0);
        }
    };
    for_each_row_indexed_mut(&mut mask, gw, eval_row);
    mask
}

pub(super) fn build_skin_auto_coarse(grid: &GuideGrid, layer: &LocalAdjustmentLayer) -> Vec<f32> {
    let total = grid.dims.cell_count();
    let tightness = layer.selectivity.clamp(0.05, 1.0);
    let half_w = SKIN_HALF_WIDTH_DEG * (1.30 - 0.55 * tightness);
    let mut mask = vec![0.0_f32; total];

    for idx in 0..total {
        let lab = grid.lab[idx];
        let chroma = lab.a.hypot(lab.b);
        if chroma <= 0.012 || lab.l <= 0.12 || lab.l >= 0.95 {
            continue;
        }
        let hue_deg = (lab.b.atan2(lab.a) * RAD_TO_DEG).rem_euclid(FULL_CIRCLE_DEG);
        let d_hue = ((hue_deg - SKIN_CENTER_HUE_DEG + HALF_CIRCLE_DEG).rem_euclid(FULL_CIRCLE_DEG)
            - HALF_CIRCLE_DEG)
            .abs();
        if d_hue >= half_w {
            continue;
        }
        let w_hue = f32::midpoint(1.0, (std::f32::consts::PI * d_hue / half_w).cos());
        let w_chroma = smoothstep(0.014, 0.036, chroma) * (1.0 - smoothstep(0.16, 0.25, chroma));
        let w_luma = smoothstep(0.14, 0.26, lab.l) * (1.0 - smoothstep(0.86, 0.95, lab.l));
        mask[idx] = (w_hue * w_chroma * w_luma).clamp(0.0, 1.0);
    }
    mask
}
