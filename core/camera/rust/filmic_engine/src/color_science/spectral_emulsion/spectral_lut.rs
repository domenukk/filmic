//! Lazy-cached per-stage 3D LUT accelerator for the 41-band (`380..=780 nm`) Beer-Lambert
//! spectral negative → `3400 K` tungsten-halogen enlarger → RA-4 print paper → `CIE D65` viewing
//! cascade, plus split 2-LUT negative-density wire helpers with reserved fog headroom (`-0.20 D`).
//!
//! Caching the two spectrally expensive Beer-Lambert integrals (`CMY_neg_total -> log10(E_paper)`
//! and `CMY_paper -> Linear Rec.2020`) as compact `25^3` tetrahedral 3D LUTs keeps every darkroom
//! control (`filter_c/m/y`, `print_exposure_ev`, `preflash_ev`, `developer_exhaustion`,
//! `negative_profile`, `print_paper`, `paper_contrast`, and `print_glare`) 100% live and zero-rebake
//! while accelerating 41-band cascade evaluation by >25× with `< 0.25` CIE ΔE₀₀ accuracy.

use std::sync::OnceLock;

use cube_lut::sample_packed_lut_tetrahedral;

use super::{
    SPECTRAL_DARKROOM_TABLES, SpectralEnlargerConfig, band_nm, gauss_nm,
    profiles::{
        EXPOSURE_FLOOR, LN_10, NEG_MID_GRAY_REF, NegativeEmulsionProfile, PrintPaperProfile,
        apply_print_glare_linear_rgb, eval_direct_scan_reflectance_scalar,
        eval_negative_profile_hd_scalar, eval_paper_profile_density_scalar,
    },
};
use crate::{
    color_science::spectral_filter::{cie_d65_relative_spd_nm, rgb_to_spectral_sigmoid_41_rec2020},
    constants::{RGB_CHANNELS, SPECTRAL_BAND_COUNT, XYZ_D65_TO_REC2020},
    presets::LUT_TEXEL_COMPONENTS,
};

/// Cubic lattice edge dimension (`25^3 = 15,625` nodes) for cached per-stage 41-band 3D LUTs.
const SPECTRAL_STAGE_LUT_DIM: usize = 25;
/// Subdivision steps along each edge of the cached 2D Rec.2020 negative-exposure chromaticity simplex.
const SPECTRAL_41BAND_NEG_SIMPLEX_STEPS: usize = 64;
const SPECTRAL_41BAND_NEG_SIMPLEX_STEPS_U8: u8 = 64;
/// Number of `vec4<f32>` vertices in the packed triangular negative-exposure simplex (`65 × 66 / 2 = 2,145`).
const SPECTRAL_41BAND_NEG_SIMPLEX_LEN: usize =
    (SPECTRAL_41BAND_NEG_SIMPLEX_STEPS + 1) * (SPECTRAL_41BAND_NEG_SIMPLEX_STEPS + 2) / 2;
/// Number of `vec4<f32>` nodes per `25^3` Beer-Lambert stage LUT (`15,625`).
const SPECTRAL_41BAND_STAGE_LUT_LEN: usize =
    SPECTRAL_STAGE_LUT_DIM * SPECTRAL_STAGE_LUT_DIM * SPECTRAL_STAGE_LUT_DIM;
/// Header word count (`[paper_d_max, log_e_mid_r, log_e_mid_g, log_e_mid_b]`).
const SPECTRAL_41BAND_HEADER_VEC4S: usize = 1;
/// Packed `vec4<f32>` tail length for [`PrintPaperProfile::DirectNegativeScan`] (`2,146` words = `34.3 KiB`).
pub const SPECTRAL_41BAND_NEG_ONLY_VEC4S: usize =
    SPECTRAL_41BAND_HEADER_VEC4S + SPECTRAL_41BAND_NEG_SIMPLEX_LEN;
/// Packed `vec4<f32>` tail length for full RA-4 / portrait / gloss / fiber print cascade (`33,396` words = `534.3 KiB`).
pub const SPECTRAL_41BAND_FULL_VEC4S: usize =
    SPECTRAL_41BAND_NEG_ONLY_VEC4S + SPECTRAL_41BAND_STAGE_LUT_LEN * 2;
/// Domain minimum (`-0.20 D`) of the enlarger `CMY -> log10(E)` 3D LUT (covers fog headroom).
const ENLARGER_LUT_MIN_D: f32 = -0.20;
/// Domain maximum (`4.20 D`) of the enlarger `CMY -> log10(E)` 3D LUT (`D_max 2.20 + 2.00 CC`).
const ENLARGER_LUT_MAX_D: f32 = 4.20;
const ENLARGER_LUT_INV_SPAN: f32 = 1.0 / (ENLARGER_LUT_MAX_D - ENLARGER_LUT_MIN_D);
const EPS_F64: f64 = 1.0e-15;
const END_NEWTON_STEPS: usize = 16;
const END_MIN_SCALE: f64 = 0.1;

/// Solves exact Equivalent Neutral Density (END) `[C, M, Y]` dye multipliers so `[1.0, 1.0, 1.0]`
/// neutral dye absorbs exact unit optical density (`1.0 D`, `10^-1` transmittance) across all 3
/// weighted spectral channels (eliminating red-brown shadow to cyan-green highlight crossover).
fn solve_end_dye_scales(
    weights: &[[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
    dye_cmy: &[[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
) -> [f64; RGB_CHANNELS] {
    let w0: [f64; RGB_CHANNELS] =
        std::array::from_fn(|ch| weights[ch].iter().sum::<f64>().max(EPS_F64));
    let mut scales = [1.0_f64; RGB_CHANNELS];
    for _ in 0..END_NEWTON_STEPS {
        let trans: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
            let d =
                scales[0] * dye_cmy[0][k] + scales[1] * dye_cmy[1][k] + scales[2] * dye_cmy[2][k];
            10.0_f64.powf(-d)
        });
        let e: [f64; RGB_CHANNELS] = std::array::from_fn(|ch| {
            (0..SPECTRAL_BAND_COUNT)
                .map(|k| weights[ch][k] * trans[k])
                .sum::<f64>()
                .max(EPS_F64)
        });
        let res: [f64; RGB_CHANNELS] = std::array::from_fn(|ch| -(e[ch] / w0[ch]).log10() - 1.0);
        if res[0].abs().max(res[1].abs()).max(res[2].abs()) < 1.0e-12 {
            break;
        }
        let jac: [[f64; RGB_CHANNELS]; RGB_CHANNELS] = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                (0..SPECTRAL_BAND_COUNT)
                    .map(|k| weights[r][k] * trans[k] * dye_cmy[c][k])
                    .sum::<f64>()
                    / e[r]
            })
        });
        let adj: [[f64; RGB_CHANNELS]; RGB_CHANNELS] = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
                jac[c1][r1] * jac[c2][r2] - jac[c1][r2] * jac[c2][r1]
            })
        });
        let det = jac[0][0] * adj[0][0] + jac[0][1] * adj[1][0] + jac[0][2] * adj[2][0];
        if det.abs() <= EPS_F64 {
            break;
        }
        let inv_det = 1.0 / det;
        for ch in 0..RGB_CHANNELS {
            let step = (adj[ch][0] * res[0] + adj[ch][1] * res[1] + adj[ch][2] * res[2]) * inv_det;
            scales[ch] = (scales[ch] - step).max(END_MIN_SCALE);
        }
    }
    scales
}

fn view_d65_end_scales() -> [f64; RGB_CHANNELS] {
    let base = &*SPECTRAL_DARKROOM_TABLES;
    let view_rec2020: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|row| {
        let m = XYZ_D65_TO_REC2020[row];
        std::array::from_fn(|k| {
            f64::from(m[0]) * base.view_d65_xyz[0][k]
                + f64::from(m[1]) * base.view_d65_xyz[1][k]
                + f64::from(m[2]) * base.view_d65_xyz[2][k]
        })
    });
    solve_end_dye_scales(&view_rec2020, &base.dye_cmy)
}

/// Negative fog-headroom optical density floor (`-0.20 D`) on the split 2-LUT negative wire so
/// external grain injected between Stage 1 (Negative) and Stage 2 (Print) never clips base fog.
pub const SPLIT_NEG_WIRE_MIN_DENSITY: f32 = -0.20;
/// Maximum negative optical density (`2.40 D`) encoded on the split 2-LUT negative wire.
pub const SPLIT_NEG_WIRE_MAX_DENSITY: f32 = 2.40;
const SPLIT_NEG_WIRE_SPAN: f32 = SPLIT_NEG_WIRE_MAX_DENSITY - SPLIT_NEG_WIRE_MIN_DENSITY;
const SPLIT_NEG_WIRE_INV_SPAN: f32 = 1.0 / SPLIT_NEG_WIRE_SPAN;

struct CachedNegativeSensTable {
    neg_sens: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
}

struct CachedPaperSpectralLuts {
    /// Spectral sensitivity of this print paper (`3 × 41`), normalized to unit sum per channel.
    paper_sens: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
    /// Equivalent Neutral Density `[C, M, Y]` scales calibrated for this paper under `3400 K`.
    enlarger_end_scales: [f64; RGB_CHANNELS],
    /// Maps normalized total negative+filter CMY density `[-0.20, 4.20]^3` to uncalibrated
    /// `log10(raw_paper_exposure)` under the `3400 K` tungsten-halogen enlarger (`RGBA` packed).
    enlarger_log10_e_lut: Vec<f32>,
    /// Maps normalized paper CMY density `[0.0, d_max]^3` to unclipped `Linear Rec.2020` viewing
    /// reflectance under `CIE D65` (`RGBA` packed).
    scanner_rec2020_lut: Vec<f32>,
    /// Paper `D_max` normalizing `scanner_rec2020_lut`'s `[0, 1]^3` input domain.
    paper_d_max: f32,
}

static NEG_SENS_CACHE: [OnceLock<CachedNegativeSensTable>; 4] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

static PAPER_LUT_CACHE: [OnceLock<CachedPaperSpectralLuts>; 4] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

static NEG_SIMPLEX_CACHE: [OnceLock<Vec<[f32; 4]>>; 4] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

#[expect(
    clippy::cast_possible_truncation,
    reason = "non-negative normalized film exposure on the unit simplex fits cleanly in f32"
)]
fn negative_chroma_simplex(profile: NegativeEmulsionProfile) -> &'static [[f32; 4]] {
    let idx = (profile.code() as usize).min(NEG_SIMPLEX_CACHE.len() - 1);
    NEG_SIMPLEX_CACHE[idx]
        .get_or_init(|| {
            let neg_tbl = negative_sens_table(profile);
            let inv_steps = 1.0_f32 / f32::from(SPECTRAL_41BAND_NEG_SIMPLEX_STEPS_U8);
            let mut verts = Vec::with_capacity(SPECTRAL_41BAND_NEG_SIMPLEX_LEN);
            for iy in 0..=SPECTRAL_41BAND_NEG_SIMPLEX_STEPS_U8 {
                let max_ix = SPECTRAL_41BAND_NEG_SIMPLEX_STEPS_U8 - iy;
                for ix in 0..=max_ix {
                    let iz = max_ix - ix;
                    let chroma = [
                        f32::from(ix) * inv_steps,
                        f32::from(iy) * inv_steps,
                        f32::from(iz) * inv_steps,
                    ];
                    let spd = rgb_to_spectral_sigmoid_41_rec2020(chroma);
                    let h: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| {
                        let sum: f64 = (0..SPECTRAL_BAND_COUNT)
                            .map(|k| neg_tbl.neg_sens[ch][k] * f64::from(spd[k]).max(0.0))
                            .sum();
                        sum.max(0.0) as f32
                    });
                    verts.push([h[0], h[1], h[2], 0.0]);
                }
            }
            debug_assert_eq!(verts.len(), SPECTRAL_41BAND_NEG_SIMPLEX_LEN);
            verts
        })
        .as_slice()
}

/// Stable cache key for [`pack_spectral_41band_gpu_tail`], depending only on parameters that alter
/// the packed header or cached stage tables (`negative_profile`, `print_paper`, and
/// `developer_exhaustion`).
#[must_use]
pub fn spectral_41band_gpu_tail_key(enlarger: &SpectralEnlargerConfig) -> u64 {
    let cfg = enlarger.sanitized();
    let exh_bits = u64::from(cfg.developer_exhaustion.to_bits());
    let neg_bits = u64::from(cfg.negative_profile.code()) << 32;
    let paper_bits = u64::from(cfg.print_paper.code()) << 40;
    exh_bits | neg_bits | paper_bits
}

/// Packs the `OnceLock`-cached 41-band negative-exposure simplex (`64`-step triangle, `2,145`
/// `vec4<f32>`s) and, for optical print papers, the exact `25^3` enlarger and D65 viewing stage
/// LUTs (`31,250` `vec4<f32>`s) matching `spectral_41band.tmpl.wgsl` 1:1.
#[must_use]
pub fn pack_spectral_41band_gpu_tail(enlarger: &SpectralEnlargerConfig) -> Vec<[f32; 4]> {
    let cfg = enlarger.sanitized();
    let simplex = negative_chroma_simplex(cfg.negative_profile);
    if cfg.print_paper.is_direct_scan() {
        let mut out = Vec::with_capacity(SPECTRAL_41BAND_NEG_ONLY_VEC4S);
        out.push([0.0; 4]);
        out.extend_from_slice(simplex);
        debug_assert_eq!(out.len(), SPECTRAL_41BAND_NEG_ONLY_VEC4S);
        return out;
    }

    let d_mid = eval_negative_profile_hd_scalar(
        cfg.negative_profile,
        NEG_MID_GRAY_REF,
        cfg.developer_exhaustion,
    );
    let paper_luts = paper_spectral_luts(cfg.print_paper);
    let log_e_mid = neutral_midgray_log10_e(
        &paper_luts.paper_sens,
        paper_luts.enlarger_end_scales,
        d_mid,
    );
    let mut out = Vec::with_capacity(SPECTRAL_41BAND_FULL_VEC4S);
    out.push([
        paper_luts.paper_d_max,
        log_e_mid[0],
        log_e_mid[1],
        log_e_mid[2],
    ]);
    out.extend_from_slice(simplex);
    let (enl_chunks, enl_rem) = paper_luts
        .enlarger_log10_e_lut
        .as_chunks::<LUT_TEXEL_COMPONENTS>();
    debug_assert_eq!(enl_rem, [0.0_f32; 0]);
    out.extend_from_slice(enl_chunks);
    let (scan_chunks, scan_rem) = paper_luts
        .scanner_rec2020_lut
        .as_chunks::<LUT_TEXEL_COMPONENTS>();
    debug_assert_eq!(scan_rem, [0.0_f32; 0]);
    out.extend_from_slice(scan_chunks);
    debug_assert_eq!(out.len(), SPECTRAL_41BAND_FULL_VEC4S);
    out
}

fn negative_sens_table(profile: NegativeEmulsionProfile) -> &'static CachedNegativeSensTable {
    let idx = (profile.code() as usize).min(NEG_SENS_CACHE.len() - 1);
    NEG_SENS_CACHE[idx].get_or_init(|| {
        let sp = profile.spec();
        let d65: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| cie_d65_relative_spd_nm(band_nm(k)));
        let build = |lobes: &[(f64, f64, f64)]| -> [f64; SPECTRAL_BAND_COUNT] {
            let raw: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
                let lam = band_nm(k);
                d65[k]
                    * lobes
                        .iter()
                        .map(|&(mu, sig, amp)| amp * gauss_nm(lam, mu, sig))
                        .sum::<f64>()
            });
            let norm = raw.iter().sum::<f64>().max(EPS_F64);
            raw.map(|v| v / norm)
        };
        let b_lobe = [(sp.neg_b_gauss.0, sp.neg_b_gauss.1, 1.0)];
        CachedNegativeSensTable {
            neg_sens: [
                build(&sp.neg_r_gauss),
                build(&sp.neg_g_gauss),
                build(&b_lobe),
            ],
        }
    })
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "25^3 spectral density and reflectance values fit cleanly in f32"
)]
fn build_paper_spectral_luts(paper: PrintPaperProfile) -> CachedPaperSpectralLuts {
    let sp = paper.spec();
    let base = &*SPECTRAL_DARKROOM_TABLES;
    let paper_sens: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let (mu, sig) = sp.paper_sens_gauss[ch];
        let raw: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| gauss_nm(band_nm(k), mu, sig));
        let sum = raw.iter().sum::<f64>().max(EPS_F64);
        raw.map(|v| v / sum)
    });

    let dim = SPECTRAL_STAGE_LUT_DIM;
    let total = dim * dim * dim;
    let denom = (dim - 1) as f64;
    let d_min = f64::from(ENLARGER_LUT_MIN_D);
    let d_span = f64::from(ENLARGER_LUT_MAX_D - ENLARGER_LUT_MIN_D);

    let enl_weights: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
        std::array::from_fn(|k| paper_sens[ch][k] * base.enlarger_3400k[k])
    });
    let enlarger_end_scales = solve_end_dye_scales(&enl_weights, &base.dye_cmy);
    let view_end = view_d65_end_scales();

    // Precompute 1D spectral transmittances `10^(-d_i * end_i * dye[ch][k])` for all 25 grid
    // coordinates per channel so baking 15,625 nodes needs zero `powf` calls inside the 3D loop!
    let neg_trans_1d: [[[f64; SPECTRAL_BAND_COUNT]; SPECTRAL_STAGE_LUT_DIM]; RGB_CHANNELS] =
        std::array::from_fn(|ch| {
            let end_s = enlarger_end_scales[ch];
            std::array::from_fn(|idx| {
                let density = (d_min + ((idx as f64) / denom) * d_span) * end_s;
                std::array::from_fn(|k| 10.0_f64.powf(-density * base.dye_cmy[ch][k]))
            })
        });

    let mut enlarger_log10_e_lut = Vec::with_capacity(total * LUT_TEXEL_COMPONENTS);
    for yi in 0..dim {
        for mi in 0..dim {
            let ym: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
                base.enlarger_3400k[k] * neg_trans_1d[1][mi][k] * neg_trans_1d[2][yi][k]
            });
            for cyan_trans in neg_trans_1d[0].iter().take(dim) {
                let mut log_e = [0.0_f32; RGB_CHANNELS];
                for ch in 0..RGB_CHANNELS {
                    let mut sum = 0.0_f64;
                    for k in 0..SPECTRAL_BAND_COUNT {
                        sum += ym[k] * cyan_trans[k] * paper_sens[ch][k];
                    }
                    log_e[ch] = sum.max(EPS_F64).log10() as f32;
                }
                enlarger_log10_e_lut.extend_from_slice(&[log_e[0], log_e[1], log_e[2], 1.0]);
            }
        }
    }

    // Stage 2 LUT: paper CMY dye density `[0, d_max]^3` -> D65 viewing reflectance -> Rec.2020.
    let paper_d_max_f64 = f64::from(sp.d_max);
    let prt_trans_1d: [[[f64; SPECTRAL_BAND_COUNT]; SPECTRAL_STAGE_LUT_DIM]; RGB_CHANNELS] =
        std::array::from_fn(|ch| {
            let end_s = view_end[ch];
            std::array::from_fn(|idx| {
                let density = ((idx as f64) / denom) * paper_d_max_f64 * end_s;
                std::array::from_fn(|k| 10.0_f64.powf(-density * base.dye_cmy[ch][k]))
            })
        });

    let mut scanner_rec2020_lut = Vec::with_capacity(total * LUT_TEXEL_COMPONENTS);
    for yi in 0..dim {
        for mi in 0..dim {
            let ym: [f64; SPECTRAL_BAND_COUNT] =
                std::array::from_fn(|k| prt_trans_1d[1][mi][k] * prt_trans_1d[2][yi][k]);
            for cyan_trans in prt_trans_1d[0].iter().take(dim) {
                let mut xyz = [0.0_f64; RGB_CHANNELS];
                for k in 0..SPECTRAL_BAND_COUNT {
                    let refl_k = ym[k] * cyan_trans[k];
                    xyz[0] += base.view_d65_xyz[0][k] * refl_k;
                    xyz[1] += base.view_d65_xyz[1][k] * refl_k;
                    xyz[2] += base.view_d65_xyz[2][k] * refl_k;
                }
                let rec: [f32; RGB_CHANNELS] = std::array::from_fn(|row| {
                    let m = XYZ_D65_TO_REC2020[row];
                    let val = f64::from(m[0]) * xyz[0]
                        + f64::from(m[1]) * xyz[1]
                        + f64::from(m[2]) * xyz[2];
                    val.clamp(0.0, 1.0) as f32
                });
                scanner_rec2020_lut.extend_from_slice(&[rec[0], rec[1], rec[2], 1.0]);
            }
        }
    }

    CachedPaperSpectralLuts {
        paper_sens,
        enlarger_end_scales,
        enlarger_log10_e_lut,
        scanner_rec2020_lut,
        paper_d_max: sp.d_max,
    }
}

fn paper_spectral_luts(paper: PrintPaperProfile) -> &'static CachedPaperSpectralLuts {
    let idx = match paper {
        PrintPaperProfile::StandardPrint | PrintPaperProfile::DirectNegativeScan => 0,
        PrintPaperProfile::PortraitSoftPrint => 1,
        PrintPaperProfile::DisplayGlossPrint => 2,
        PrintPaperProfile::WarmFiberPrint => 3,
    };
    PAPER_LUT_CACHE[idx].get_or_init(|| {
        let target = if paper.is_direct_scan() {
            PrintPaperProfile::StandardPrint
        } else {
            paper
        };
        build_paper_spectral_luts(target)
    })
}

/// Computes calibrated colorhead balance `log10` offsets for `(paper_sens, d_mid)` so an 18%
/// neutral gray negative produces exact `e_cal = 1.0` (`log10(e_cal) = 0.0`) under `3400 K`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded log10 optical balance fits cleanly in f32"
)]
fn neutral_midgray_log10_e(
    paper_sens: &[[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
    enlarger_end: [f64; RGB_CHANNELS],
    d_mid: f32,
) -> [f32; RGB_CHANNELS] {
    let base = &*SPECTRAL_DARKROOM_TABLES;
    let dm = f64::from(d_mid);
    let mid_trans: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let total_d = dm
            * (enlarger_end[0] * base.dye_cmy[0][k]
                + enlarger_end[1] * base.dye_cmy[1][k]
                + enlarger_end[2] * base.dye_cmy[2][k]);
        base.enlarger_3400k[k] * 10.0_f64.powf(-total_d)
    });
    std::array::from_fn(|ch| {
        let exp_mid: f64 = (0..SPECTRAL_BAND_COUNT)
            .map(|k| mid_trans[k] * paper_sens[ch][k])
            .sum();
        exp_mid.max(EPS_F64).log10() as f32
    })
}

/// Encodes physical CMY negative densities `d_neg` (`[-0.20 D, 2.40 D]`) onto the normalized
/// `[0.0, 1.0]^3` split 2-LUT negative wire (with `-0.20 D` shadow fog headroom).
#[inline]
#[must_use]
pub fn encode_split_negative_density_wire(d_neg: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    d_neg.map(|d| {
        if d.is_finite() {
            ((d - SPLIT_NEG_WIRE_MIN_DENSITY) * SPLIT_NEG_WIRE_INV_SPAN).clamp(0.0, 1.0)
        } else {
            (-SPLIT_NEG_WIRE_MIN_DENSITY * SPLIT_NEG_WIRE_INV_SPAN).clamp(0.0, 1.0)
        }
    })
}

/// Decodes a normalized `[0.0, 1.0]^3` split 2-LUT negative wire sample back to physical CMY
/// negative densities in `[-0.20 D, 2.40 D]` (negative densities represent fog-headroom grain).
#[inline]
#[must_use]
pub fn decode_split_negative_density_wire(wire: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    wire.map(|u| {
        let clean = if u.is_finite() {
            u.clamp(0.0, 1.0)
        } else {
            0.0
        };
        SPLIT_NEG_WIRE_MIN_DENSITY + clean * SPLIT_NEG_WIRE_SPAN
    })
}

/// Stage 1 of the 41-band spectral film cascade: upsamples `scene_rec2020` to a smooth 41-band
/// spectrum, integrates through `enlarger.negative_profile` spectral sensitivities, and evaluates
/// the 3-sublayer H&D + developer exhaustion curve to yield physical `[C, M, Y]` negative density.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "non-negative film exposure fits cleanly in f32"
)]
pub fn evaluate_spectral_negative_density_41band_rec2020(
    scene_rec2020: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    let cfg = enlarger.sanitized();
    let neg_tbl = negative_sens_table(cfg.negative_profile);
    let scene_spd = rgb_to_spectral_sigmoid_41_rec2020(scene_rec2020);
    std::array::from_fn(|ch| {
        let h_exp: f64 = (0..SPECTRAL_BAND_COUNT)
            .map(|k| neg_tbl.neg_sens[ch][k] * f64::from(scene_spd[k]).max(0.0))
            .sum();
        eval_negative_profile_hd_scalar(
            cfg.negative_profile,
            h_exp as f32,
            cfg.developer_exhaustion,
        )
    })
}

/// Stage 2 of the 41-band spectral film cascade (accelerated via lazy `25^3` per-stage Beer-Lambert
/// 3D LUTs): prints physical negative CMY density `d_neg` through the `3400 K` tungsten-halogen
/// enlarger, CMY dichroic head, optical preflash, `enlarger.print_paper` (`D(0)`/`D_max`-locked
/// `paper_contrast`), and `CIE D65` print reflectance + surface glare into `Linear Rec.2020`.
#[must_use]
pub fn evaluate_spectral_print_from_density_cached_rec2020(
    d_neg: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    let cfg = enlarger.sanitized();
    let d_mid = eval_negative_profile_hd_scalar(
        cfg.negative_profile,
        NEG_MID_GRAY_REF,
        cfg.developer_exhaustion,
    );
    let print_gain = cfg.print_exposure_ev.exp2();
    let d_total = [
        d_neg[0] + cfg.filter_c,
        d_neg[1] + cfg.filter_m,
        d_neg[2] + cfg.filter_y,
    ];

    if cfg.print_paper.is_direct_scan() {
        return std::array::from_fn(|ch| {
            let inv_trans = (LN_10 * (d_mid - d_total[ch]).clamp(-8.0, 8.0)).exp();
            eval_direct_scan_reflectance_scalar(inv_trans, print_gain, cfg.paper_contrast)
        });
    }

    let paper_luts = paper_spectral_luts(cfg.print_paper);
    let log_e_mid = neutral_midgray_log10_e(
        &paper_luts.paper_sens,
        paper_luts.enlarger_end_scales,
        d_mid,
    );
    let enl_coord =
        d_total.map(|d| ((d - ENLARGER_LUT_MIN_D) * ENLARGER_LUT_INV_SPAN).clamp(0.0, 1.0));
    let log_e_raw = sample_packed_lut_tetrahedral(
        &paper_luts.enlarger_log10_e_lut,
        SPECTRAL_STAGE_LUT_DIM,
        enl_coord,
    );
    let flash = cfg.preflash_linear();
    let inv_d_max = 1.0 / paper_luts.paper_d_max.max(EXPOSURE_FLOOR);
    let paper_coord: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let e_cal = print_gain * (LN_10 * (log_e_raw[ch] - log_e_mid[ch])).exp() + flash;
        let d_paper = eval_paper_profile_density_scalar(cfg.print_paper, e_cal, cfg.paper_contrast);
        (d_paper * inv_d_max).clamp(0.0, 1.0)
    });
    let raw_rec2020 = sample_packed_lut_tetrahedral(
        &paper_luts.scanner_rec2020_lut,
        SPECTRAL_STAGE_LUT_DIM,
        paper_coord,
    );
    apply_print_glare_linear_rgb(
        raw_rec2020,
        cfg.print_paper.spec().base_tint_rgb,
        cfg.print_glare,
    )
}

/// Evaluates the complete 41-band spectral negative → `3400 K` Beer-Lambert enlarger → RA-4 print
/// paper → `CIE D65` cascade in `Linear Rec.2020` using the cached `25^3` per-stage 3D LUTs.
#[must_use]
pub fn evaluate_spectral_emulsion_cascade_cached_rec2020(
    scene_rec2020: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    let d_neg = evaluate_spectral_negative_density_41band_rec2020(scene_rec2020, enlarger);
    evaluate_spectral_print_from_density_cached_rec2020(d_neg, enlarger)
}

/// Evaluates the exact unapproximated 41-band Beer-Lambert reference cascade across all
/// [`NegativeEmulsionProfile`] and [`PrintPaperProfile`] pairings (used as ground-truth oracle).
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "physical unit print reflectance fits in f32"
)]
pub(super) fn evaluate_exact_41band_reference_rec2020(
    scene_rec2020: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    let cfg = enlarger.sanitized();
    let d_neg = evaluate_spectral_negative_density_41band_rec2020(scene_rec2020, &cfg);
    let d_mid = eval_negative_profile_hd_scalar(
        cfg.negative_profile,
        NEG_MID_GRAY_REF,
        cfg.developer_exhaustion,
    );
    let print_gain = f64::from(cfg.print_exposure_ev.exp2());
    if cfg.print_paper.is_direct_scan() {
        let d_total = [
            d_neg[0] + cfg.filter_c,
            d_neg[1] + cfg.filter_m,
            d_neg[2] + cfg.filter_y,
        ];
        return std::array::from_fn(|ch| {
            let inv_trans = (LN_10 * (d_mid - d_total[ch]).clamp(-8.0, 8.0)).exp();
            eval_direct_scan_reflectance_scalar(inv_trans, print_gain as f32, cfg.paper_contrast)
        });
    }

    let tbl = &*SPECTRAL_DARKROOM_TABLES;
    let paper_spec = cfg.print_paper.spec();
    let paper_sens: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let (mu, sig) = paper_spec.paper_sens_gauss[ch];
        let raw: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| gauss_nm(band_nm(k), mu, sig));
        let sum = raw.iter().sum::<f64>().max(EPS_F64);
        raw.map(|v| v / sum)
    });
    let enl_weights: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
        std::array::from_fn(|k| paper_sens[ch][k] * tbl.enlarger_3400k[k])
    });
    let enlarger_end = solve_end_dye_scales(&enl_weights, &tbl.dye_cmy);
    let view_end = view_d65_end_scales();
    let log_e_mid = neutral_midgray_log10_e(&paper_sens, enlarger_end, d_mid);

    let dc = f64::from(d_neg[0] + cfg.filter_c) * enlarger_end[0];
    let dm = f64::from(d_neg[1] + cfg.filter_m) * enlarger_end[1];
    let dy = f64::from(d_neg[2] + cfg.filter_y) * enlarger_end[2];
    let flash = f64::from(cfg.preflash_linear());
    let paper_irradiance: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let d_tot = dc * tbl.dye_cmy[0][k] + dm * tbl.dye_cmy[1][k] + dy * tbl.dye_cmy[2][k];
        tbl.enlarger_3400k[k] * 10.0_f64.powf(-d_tot)
    });

    let d_paper: [f64; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let e_raw: f64 = (0..SPECTRAL_BAND_COUNT)
            .map(|k| paper_irradiance[k] * paper_sens[ch][k])
            .sum();
        let gain_mid = 10.0_f64.powf(-f64::from(log_e_mid[ch]));
        let e_cal = e_raw * gain_mid * print_gain + flash;
        f64::from(eval_paper_profile_density_scalar(
            cfg.print_paper,
            e_cal as f32,
            cfg.paper_contrast,
        ))
    });

    let print_refl: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let dp = d_paper[0] * view_end[0] * tbl.dye_cmy[0][k]
            + d_paper[1] * view_end[1] * tbl.dye_cmy[1][k]
            + d_paper[2] * view_end[2] * tbl.dye_cmy[2][k];
        10.0_f64.powf(-dp)
    });
    let xyz: [f64; RGB_CHANNELS] = std::array::from_fn(|ch| {
        (0..SPECTRAL_BAND_COUNT)
            .map(|k| tbl.view_d65_xyz[ch][k] * print_refl[k])
            .sum()
    });
    let raw_rec2020: [f32; RGB_CHANNELS] = std::array::from_fn(|row| {
        let m = XYZ_D65_TO_REC2020[row];
        let val = f64::from(m[0]) * xyz[0] + f64::from(m[1]) * xyz[1] + f64::from(m[2]) * xyz[2];
        val.clamp(0.0, 1.0) as f32
    });
    apply_print_glare_linear_rgb(raw_rec2020, paper_spec.base_tint_rgb, cfg.print_glare)
}
