//! Deterministic film roll character model (`S10`): emulsion batch variation, expired film fog
//! & dye drift, lab push/pull development, and first-frame daylight leader fog.
//!
//! All roll character effects are expressed as pure, non-destructive transformations of a base
//! [`FilmRecipe`] so that both the GPU compute pipeline (`FilmicComputePipeline`) and the CPU
//! reference pipeline (`cpu_grade_rgb_reference`) produce matching output without modifying the
//! underlying RAW negative.

use serde::{Deserialize, Serialize};

use crate::recipe::{COLOR_MATRIX_LEN, FilmRecipe};

/// `SplitMix64` golden-ratio increment constant.
const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
/// `SplitMix64` first avalanche multiplier.
const SPLITMIX_MUL_A: u64 = 0xBF58_476D_1CE4_E5B9;
/// `SplitMix64` second avalanche multiplier.
const SPLITMIX_MUL_B: u64 = 0x94D0_49BB_1331_11EB;
/// Domain salt for batch exposure/density variation.
const SALT_BATCH_EXPOSURE: u64 = 0x01;
/// Domain salt for batch color-matrix warmth variation.
const SALT_BATCH_WARMTH: u64 = 0x02;
/// Domain salt for batch green/magenta tint variation.
const SALT_BATCH_TINT: u64 = 0x03;
/// Domain salt for batch grain roughness variation.
const SALT_BATCH_ROUGHNESS: u64 = 0x04;
/// Domain salt for batch grain pattern seed (`FilmRecipe::time`).
const SALT_BATCH_TIME: u64 = 0x05;
/// Domain salt for expired dye drift direction (magenta vs cyan).
const SALT_EXPIRY_DRIFT: u64 = 0x06;
/// Domain salt for first-frame authentic leader fog variation.
const SALT_LEADER_LEAK: u64 = 0x07;

/// Maximum per-roll batch exposure offset in EV (`±0.06` EV).
const BATCH_MAX_EXPOSURE_EV: f32 = 0.06;
/// Maximum per-roll batch red/blue diagonal matrix offset (`±0.025`).
const BATCH_MAX_MATRIX_SHIFT: f32 = 0.025;
/// Maximum per-roll batch tint offset (`±3.5`).
const BATCH_MAX_TINT_SHIFT: f32 = 3.5;
/// Maximum per-roll batch grain roughness offset (`±0.06`).
const BATCH_MAX_ROUGHNESS_SHIFT: f32 = 0.06;
/// Base time seed offset scale so each roll gets a distinct deterministic grain lattice.
const BATCH_TIME_SEED_SCALE: f32 = 100.0;

/// Split-toning shadow hue for aged magenta dye coupler drift (degrees).
const EXPIRY_MAGENTA_HUE_DEG: f32 = 312.0;
/// Split-toning shadow hue for aged cyan dye coupler drift (degrees).
const EXPIRY_CYAN_HUE_DEG: f32 = 188.0;

/// Base fog, contrast attenuation, dye drift, and grain growth for an [`FilmExpiry`] tier.
#[derive(Debug, Clone, Copy)]
struct ExpiryProfile {
    shadow_lift_add: f32,
    contrast_mul: f32,
    saturation_mul: f32,
    split_shadow_sat_add: f32,
    tint_drift_abs: f32,
    grain_amount_add: f32,
    grain_roughness_add: f32,
}

const EXPIRY_FRESH: ExpiryProfile = ExpiryProfile {
    shadow_lift_add: 0.0,
    contrast_mul: 1.0,
    saturation_mul: 1.0,
    split_shadow_sat_add: 0.0,
    tint_drift_abs: 0.0,
    grain_amount_add: 0.0,
    grain_roughness_add: 0.0,
};

const EXPIRY_5Y: ExpiryProfile = ExpiryProfile {
    shadow_lift_add: 0.06,
    contrast_mul: 0.94,
    saturation_mul: 0.96,
    split_shadow_sat_add: 0.08,
    tint_drift_abs: 5.0,
    grain_amount_add: 0.06,
    grain_roughness_add: 0.10,
};

const EXPIRY_15Y: ExpiryProfile = ExpiryProfile {
    shadow_lift_add: 0.14,
    contrast_mul: 0.86,
    saturation_mul: 0.90,
    split_shadow_sat_add: 0.18,
    tint_drift_abs: 11.0,
    grain_amount_add: 0.14,
    grain_roughness_add: 0.24,
};

const EXPIRY_30Y: ExpiryProfile = ExpiryProfile {
    shadow_lift_add: 0.24,
    contrast_mul: 0.76,
    saturation_mul: 0.82,
    split_shadow_sat_add: 0.30,
    tint_drift_abs: 18.0,
    grain_amount_add: 0.24,
    grain_roughness_add: 0.42,
};

/// Development exposure, contrast, grain, and shadow-lift offsets for a [`PushPull`] process.
#[derive(Debug, Clone, Copy)]
struct PushPullProfile {
    exposure_ev: f32,
    contrast: f32,
    grain_amount: f32,
    grain_roughness: f32,
    shadow_lift: f32,
}

const PROCESS_PULL_1: PushPullProfile = PushPullProfile {
    exposure_ev: -0.50,
    contrast: -0.14,
    grain_amount: -0.06,
    grain_roughness: -0.08,
    shadow_lift: -0.02,
};

const PROCESS_BOX_SPEED: PushPullProfile = PushPullProfile {
    exposure_ev: 0.0,
    contrast: 0.0,
    grain_amount: 0.0,
    grain_roughness: 0.0,
    shadow_lift: 0.0,
};

const PROCESS_PUSH_1: PushPullProfile = PushPullProfile {
    exposure_ev: 0.60,
    contrast: 0.16,
    grain_amount: 0.10,
    grain_roughness: 0.14,
    shadow_lift: 0.03,
};

const PROCESS_PUSH_2: PushPullProfile = PushPullProfile {
    exposure_ev: 1.15,
    contrast: 0.32,
    grain_amount: 0.22,
    grain_roughness: 0.28,
    shadow_lift: 0.06,
};

/// First-frame index (1-based) that receives authentic daylight leader fog.
pub const LEADER_FRAME_INDEX_ONE_BASED: u32 = 1;
/// Base light-leak intensity boost applied to frame 1 when `authentic_leader` is enabled.
pub const LEADER_LIGHT_LEAK_BASE_BOOST: f32 = 0.48;
/// Additional seed-dependent variation on frame 1's leader light leak (`[0.0, 0.14]`).
const LEADER_LIGHT_LEAK_VARIATION: f32 = 0.14;

/// Emulsion age tier for a loaded film roll (`S10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilmExpiry {
    /// Fresh cold-stored emulsion with zero base fog or color drift.
    Fresh,
    /// 5 years past expiry: subtle base fog, slightly softer contrast, mild color drift.
    Expired5y,
    /// 15 years past expiry: noticeable base fog, lower contrast, magenta/cyan dye shift, coarser grain.
    Expired15y,
    /// 30 years past expiry: heavy base fog, compressed contrast, strong dye shift, pronounced grain.
    Expired30y,
}

impl FilmExpiry {
    /// All expiry levels ordered from freshest to oldest.
    pub const ALL: [Self; 4] = [
        Self::Fresh,
        Self::Expired5y,
        Self::Expired15y,
        Self::Expired30y,
    ];

    const fn profile(self) -> ExpiryProfile {
        match self {
            Self::Fresh => EXPIRY_FRESH,
            Self::Expired5y => EXPIRY_5Y,
            Self::Expired15y => EXPIRY_15Y,
            Self::Expired30y => EXPIRY_30Y,
        }
    }
}

/// Lab development push/pull process chosen when developing a roll (`S10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PushPull {
    /// Pull 1 stop (`-1 EV` development): lower contrast, finer grain, gentler highlights.
    Pull1,
    /// Standard box-speed development (`0 EV`).
    BoxSpeed,
    /// Push 1 stop (`+1 EV` development): lifted exposure, higher contrast, more visible grain.
    Push1,
    /// Push 2 stops (`+2 EV` development): strong exposure lift, punchy contrast, gritty grain.
    Push2,
}

impl PushPull {
    /// All push/pull development steps ordered from [`Self::Pull1`] to [`Self::Push2`].
    pub const ALL: [Self; 4] = [Self::Pull1, Self::BoxSpeed, Self::Push1, Self::Push2];

    const fn profile(self) -> PushPullProfile {
        match self {
            Self::Pull1 => PROCESS_PULL_1,
            Self::BoxSpeed => PROCESS_BOX_SPEED,
            Self::Push1 => PROCESS_PUSH_1,
            Self::Push2 => PROCESS_PUSH_2,
        }
    }
}

/// Complete character specification for a loaded film roll (`S10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RollCharacter {
    /// Deterministic 64-bit emulsion batch seed.
    pub batch_seed: u64,
    /// Emulsion age tier.
    pub expiry: FilmExpiry,
    /// Lab push/pull development choice.
    pub push_pull: PushPull,
    /// Whether frame 1 receives a partial daylight-loading leader light leak.
    pub authentic_leader: bool,
}

impl Default for RollCharacter {
    fn default() -> Self {
        Self {
            batch_seed: 1,
            expiry: FilmExpiry::Fresh,
            push_pull: PushPull::BoxSpeed,
            authentic_leader: false,
        }
    }
}

/// Deterministic `SplitMix64` hash mixer.
const fn splitmix64(seed: u64, salt: u64) -> u64 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(SPLITMIX_GAMMA));
    z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_A);
    z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_B);
    z ^ (z >> 31)
}

/// Maps a 64-bit hash to a deterministic float in `[0.0, 1.0]`.
// SAFETY-OF-CAST: Upper 24 bits (0..=16_777_215) fit losslessly in f32 mantissa.
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit integer (0..=0xFFFFFF) fits losslessly in f32 24-bit significand"
)]
const fn hash_unit_f32(seed: u64, salt: u64) -> f32 {
    let bits24 = (splitmix64(seed, salt) >> 40) as u32;
    (bits24 as f32) / 16_777_215.0
}

/// Maps a 64-bit hash to a deterministic signed float in `[-1.0, 1.0]`.
const fn hash_signed_f32(seed: u64, salt: u64) -> f32 {
    hash_unit_f32(seed, salt) * 2.0 - 1.0
}

/// Applies `character` for `frame_index_one_based` (`1..=N`) to `base`, returning a sanitized
/// [`FilmRecipe`] that uses only existing shader/CPU-reference grading parameters.
#[must_use]
pub fn apply_roll_character(
    base: &FilmRecipe,
    character: &RollCharacter,
    frame_index_one_based: u32,
) -> FilmRecipe {
    let mut out = base.clone();
    let seed = character.batch_seed;

    // 1. Subtle per-roll batch variation from `batch_seed`.
    let batch_ev = hash_signed_f32(seed, SALT_BATCH_EXPOSURE) * BATCH_MAX_EXPOSURE_EV;
    let batch_warmth = hash_signed_f32(seed, SALT_BATCH_WARMTH) * BATCH_MAX_MATRIX_SHIFT;
    let batch_tint = hash_signed_f32(seed, SALT_BATCH_TINT) * BATCH_MAX_TINT_SHIFT;
    let batch_rough = hash_signed_f32(seed, SALT_BATCH_ROUGHNESS) * BATCH_MAX_ROUGHNESS_SHIFT;
    let batch_time = hash_unit_f32(seed, SALT_BATCH_TIME) * BATCH_TIME_SEED_SCALE;

    out.exposure_compensation += batch_ev;
    if out.smart_awb {
        out.awb_shift_tint += batch_tint;
    }
    out.tint += batch_tint;
    out.grain_roughness += batch_rough;
    out.time += batch_time;

    let mut cm = out.color_matrix_array();
    // Preserve monochrome neutrality if the stock is pure B&W (`saturation == 0.0`), otherwise
    // apply a slight opposing R/B diagonal warmth shift.
    if out.saturation > 0.0 {
        cm[0] += batch_warmth;
        cm[10] -= batch_warmth;
    } else {
        let mono_shift = batch_warmth * 0.5;
        cm[0] += mono_shift;
        cm[4] += mono_shift;
        cm[8] += mono_shift;
    }
    out.color_matrix = cm.to_vec();
    debug_assert_eq!(out.color_matrix.len(), COLOR_MATRIX_LEN);

    // 2. Expired film base fog, contrast softening, seed-chosen magenta/cyan drift, and grain.
    let exp = character.expiry.profile();
    out.shadow_lift += exp.shadow_lift_add;
    out.contrast *= exp.contrast_mul;
    out.saturation *= exp.saturation_mul;
    out.grain_amount += exp.grain_amount_add;
    out.grain_roughness += exp.grain_roughness_add;
    if exp.split_shadow_sat_add > 0.0 && out.saturation > 0.0 {
        let drift_magenta = (splitmix64(seed, SALT_EXPIRY_DRIFT) & 1) == 0;
        out.split_shadow_hue = if drift_magenta {
            EXPIRY_MAGENTA_HUE_DEG
        } else {
            EXPIRY_CYAN_HUE_DEG
        };
        out.split_shadow_saturation =
            (out.split_shadow_saturation + exp.split_shadow_sat_add).clamp(0.0, 1.0);
        let expiry_tint_drift = if drift_magenta {
            exp.tint_drift_abs
        } else {
            -exp.tint_drift_abs
        };
        if out.smart_awb {
            out.awb_shift_tint += expiry_tint_drift;
        }
        out.tint += expiry_tint_drift;
    }

    // 3. Push / pull lab development adjustments.
    let pp = character.push_pull.profile();
    out.exposure_compensation += pp.exposure_ev;
    out.contrast += pp.contrast;
    out.grain_amount += pp.grain_amount;
    out.grain_roughness += pp.grain_roughness;
    out.shadow_lift += pp.shadow_lift;

    // 4. Optional authentic daylight-loaded leader fog on frame 1 only.
    if character.authentic_leader && frame_index_one_based == LEADER_FRAME_INDEX_ONE_BASED {
        let leak_var = hash_unit_f32(seed, SALT_LEADER_LEAK) * LEADER_LIGHT_LEAK_VARIATION;
        out.light_leak_intensity += LEADER_LIGHT_LEAK_BASE_BOOST + leak_var;
    }

    out.sanitize();
    out
}

#[cfg(test)]
mod tests;
