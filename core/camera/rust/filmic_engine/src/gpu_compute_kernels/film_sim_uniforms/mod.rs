//! Strongly-typed `FilmSimUniforms` (`256` bytes, 16B aligned) and `Rgb8CodecPushConstants`
//! uploaded to `film_grade_image.tmpl.wgsl`, `bayer_denoise.tmpl.wgsl`, and `rgb8_codec.tmpl.wgsl`.

mod spectral_packing;

use gpu_compute::layout::ShaderType;
use spectral_packing::{LUT_COLOR_SPACE_ENUM_MASK, LUT_INTERP_ENUM_MASK};

use crate::{
    color_science::{
        AUTO_LENS_CORRECTION_FLAG_BIT, LutColorSpace, LutInterpolationMode,
        NarrowbandSpectralParams, NegativeScanConfig,
        apply_recipe_spectral_glass_to_color_matrix_4x4, infer_lut_dim_from_rgba_floats,
        pack_low16_with_unit_hi, pack_seed_flags_and_dehaze, unpack_dehaze_hi, unpack_unit_hi,
    },
    constants::{
        COMPACT_CCD_SENSOR_FLAG_BIT, DEFAULT_LUT_DIM, DIR_FULL_DENSITY_FLAG_BIT,
        FILM_GAUGE_FULL_FRAME_35_MM, OUTPUT_COLOR_SPACE_SRGB_CODE,
        RAW_ADAPTIVE_CHROMA_NR_FULL_LOG2_ISO, RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR,
        RAW_ADAPTIVE_CHROMA_NR_START_LOG2_ISO, RAW_ADAPTIVE_GRAIN_ATTEN_FULL_LOG2_ISO,
        RAW_ADAPTIVE_GRAIN_ATTEN_MAX, RAW_ADAPTIVE_GRAIN_ATTEN_START_LOG2_ISO,
        SPECTRAL_CUSTOM_IS_BANDPASS_BIT, SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT,
        SPECTRAL_EMULSION_CASCADE_FLAG_BIT, SPECTRAL_NARROWBAND_SHARPNESS_SHIFT,
        SPECTRAL_NARROWBAND_STRENGTH_SHIFT, SPECTRAL_SODIUM_NOTCH_FLAG_BIT, U8_MAX_F32,
        WORKING_SPACE_DISPLAY_REC2020_CODE, WORKING_SPACE_LEGACY_SRGB_CODE,
        WORKING_SPACE_SCENE_REC2020_CODE,
    },
    cpu_reference::grain_emulsion::grain_time_to_seed_u32,
    gpu_compute_kernels::{BlurPushConstants, PushConstants, embedded},
    pipeline::dng_opcode::fuse_user_wb_cat16_into_color_matrix_4x4,
    presets::{FilmFormatGauge, FilmStockId, StockSensitometry},
    recipe::{FilmRecipe, dequantize_guided_oklab_smooth, quantize_guided_oklab_smooth_u32},
};

const COLOR_CURVES_TONE_ACTIVE_BIT: u32 = 1 << 1;
const COLOR_CURVES_CHROMA_ACTIVE_BIT: u32 = 1 << 2;
const GUIDED_OKLAB_SMOOTH_SHIFT: u32 = 3;
const GUIDED_OKLAB_SMOOTH_MASK: u32 = 0x1F;
const COLOR_CURVES_NEG_BITS_MASK: u32 = COLOR_CURVES_TONE_ACTIVE_BIT
    | COLOR_CURVES_CHROMA_ACTIVE_BIT
    | (GUIDED_OKLAB_SMOOTH_MASK << GUIDED_OKLAB_SMOOTH_SHIFT);

/// Number of elements in the 4×4 row-major color matrix uploaded in [`FilmSimUniforms`].
pub const COLOR_MATRIX_LEN: usize = 16;

/// Expected byte size (`256` bytes = `16 × 16`B) of [`FilmSimUniforms`].
pub const FILM_SIM_UNIFORMS_BYTES: usize = 256;

#[expect(
    clippy::cast_possible_truncation,
    reason = "DEFAULT_LUT_DIM (33) fits losslessly in u32"
)]
const DEFAULT_LUT_DIM_U32: u32 = DEFAULT_LUT_DIM as u32;
const HSL_HUE_PACK_SCALE: f32 = 128.0;
const KEYSTONE_MODE_INACTIVE: f32 = 0.0;
const KEYSTONE_MODE_AUTO_CROP: f32 = 0.50;
const KEYSTONE_MODE_NO_CROP: f32 = 0.875;
const GRAIN_SEED_OVERRIDE_BIT: u32 = 1;
pub(super) const LUT_DIM_LOW_BYTE_MASK: u32 = 0xFF;

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped [i16::MIN, i16::MAX] rounded Q8.7 hue shift fits in i16"
)]
fn pack_hue_shift_pair(low_deg: f32, high_deg: f32) -> u32 {
    let conv = |deg: f32| -> u32 {
        let scaled = if deg.is_finite() {
            (deg.clamp(-180.0, 180.0) * HSL_HUE_PACK_SCALE).round()
        } else {
            0.0
        };
        u32::from((scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16).cast_unsigned())
    };
    conv(low_deg) | (conv(high_deg) << 16)
}

const fn unpack_hue_shift_pair(word: u32) -> (f32, f32) {
    let lo = ((word & 0xFFFF) as u16).cast_signed();
    let hi = ((word >> 16) as u16).cast_signed();
    (
        (lo as f32) / HSL_HUE_PACK_SCALE,
        (hi as f32) / HSL_HUE_PACK_SCALE,
    )
}

/// Film simulation uniform buffer (`256` bytes, 16B aligned) matching `struct FilmSimUniforms`
/// in `shaders/include/push_constants.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct FilmSimUniforms {
    pub color_matrix: [f32; COLOR_MATRIX_LEN],
    pub saturation: f32,
    pub tile_offset_x: f32,
    pub tile_offset_y: f32,
    pub packed_full_dims: u32,
    pub noise_a: f32,
    pub noise_b: f32,
    pub iso_norm: f32,
    pub luma_detail_preserve: f32,
    pub agx_inset_strength: f32,
    pub color_chrome_strength: f32,
    pub color_chrome_blue: f32,
    pub spectral_narrowband_packed: u32,
    pub spatial_scale: f32,
    pub eberhard_acutance: f32,
    pub halation_tint_r: f32,
    pub halation_tint_g: f32,
    pub halation_tint_b: f32,
    pub output_color_space: f32,
    pub working_space_mode: f32,
    pub cat16_wb_fused: f32,
    pub src_origin_x: f32,
    pub src_origin_y: f32,
    pub packed_src_dims: u32,
    pub lut_dim: u32,
    pub hsl_hue_shifts_packed: [u32; 4],
    pub keystone_params: [f32; 4],
    pub lut_color_space: u32,
    pub lut_interp_mode: u32,
    pub film_gauge_mm: f32,
    pub dir_coupler_strength: f32,
    pub neg_dmin_r: f32,
    pub neg_dmin_g: f32,
    pub neg_dmin_b: f32,
    pub neg_enabled: u32,
    pub neg_density_offset: f32,
    pub neg_d_max: f32,
    pub neg_paper_gamma: f32,
    pub neg_print_exposure: f32,
    pub neg_paper_toe: f32,
    pub neg_paper_shoulder: f32,
    pub grain_seed_u32: u32,
    pub grain_seed_override: u32,
}

impl FilmSimUniforms {
    const FULL_DIM_MASK: u32 = 0xFFFF;
    const FULL_DIM_HEIGHT_SHIFT: u32 = 16;
    const DEFAULT_SATURATION: f32 = 1.0;
    const ZERO_OFFSET: f32 = 0.0;
    const ZERO_PACKED_DIMS: u32 = 0;
    const REFERENCE_LONG_EDGE: f32 = 1080.0;
    pub const FALLBACK_NOISE_A_ISO100: f32 = 1.8e-4;
    pub const FALLBACK_NOISE_B_ISO100: f32 = 2.5e-6;
    const IDENTITY_COLOR_MATRIX: [f32; COLOR_MATRIX_LEN] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    /// Computes `spatial_scale = max(full_width, full_height) / 1080.0`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "image dimensions (< 65536) fit losslessly in f32"
    )]
    pub const fn compute_spatial_scale(full_width: u32, full_height: u32) -> f32 {
        let max_dim = if full_width >= full_height {
            full_width
        } else {
            full_height
        };
        let safe_dim = if max_dim > 0 { max_dim } else { 1 };
        (safe_dim as f32) / Self::REFERENCE_LONG_EDGE
    }

    /// Constructs [`FilmSimUniforms`] from the flat 16-element **row-major** 4×4 color matrix and saturation.
    #[must_use]
    pub const fn from_matrix(color_matrix: [f32; COLOR_MATRIX_LEN], saturation: f32) -> Self {
        let sens = StockSensitometry::DEFAULT;
        let neg = NegativeScanConfig::DISABLED;
        Self {
            color_matrix,
            saturation,
            tile_offset_x: Self::ZERO_OFFSET,
            tile_offset_y: Self::ZERO_OFFSET,
            packed_full_dims: Self::ZERO_PACKED_DIMS,
            noise_a: Self::FALLBACK_NOISE_A_ISO100,
            noise_b: Self::FALLBACK_NOISE_B_ISO100,
            iso_norm: 1.0,
            luma_detail_preserve: sens.luma_detail_preserve,
            agx_inset_strength: sens.agx_inset_strength,
            color_chrome_strength: sens.color_chrome_strength,
            color_chrome_blue: sens.color_chrome_blue,
            spectral_narrowband_packed: 0,
            spatial_scale: 1.0,
            eberhard_acutance: sens.eberhard_acutance,
            halation_tint_r: sens.halation_tint[0],
            halation_tint_g: sens.halation_tint[1],
            halation_tint_b: sens.halation_tint[2],
            output_color_space: OUTPUT_COLOR_SPACE_SRGB_CODE,
            working_space_mode: WORKING_SPACE_LEGACY_SRGB_CODE,
            cat16_wb_fused: 0.0,
            src_origin_x: Self::ZERO_OFFSET,
            src_origin_y: Self::ZERO_OFFSET,
            packed_src_dims: Self::ZERO_PACKED_DIMS,
            lut_dim: DEFAULT_LUT_DIM_U32,
            hsl_hue_shifts_packed: [0; 4],
            keystone_params: [0.0; 4],
            lut_color_space: LutColorSpace::PostDisplay as u32,
            lut_interp_mode: LutInterpolationMode::Tetrahedral as u32,
            film_gauge_mm: FILM_GAUGE_FULL_FRAME_35_MM,
            dir_coupler_strength: sens.dir_coupler_strength,
            neg_dmin_r: neg.dmin_rgb[0],
            neg_dmin_g: neg.dmin_rgb[1],
            neg_dmin_b: neg.dmin_rgb[2],
            neg_enabled: 0,
            neg_density_offset: neg.density_offset,
            neg_d_max: neg.d_max,
            neg_paper_gamma: neg.paper_gamma,
            neg_print_exposure: neg.print_exposure,
            neg_paper_toe: neg.paper_toe,
            neg_paper_shoulder: neg.paper_shoulder,
            grain_seed_u32: 0,
            grain_seed_override: 0,
        }
    }

    /// Constructs [`FilmSimUniforms`] from `recipe`, `full_dims`, and optional `stock_id`,
    /// populating stock sensitometry, ISO-adaptive Poisson-Gaussian noise model, `spatial_scale`,
    /// format gauge, DIR coupler strength, deterministic grain seed, and
    /// [`crate::color_science::OutputColorSpace`].
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "clamped ISO fits losslessly in f32"
    )]
    pub fn from_recipe(
        recipe: &FilmRecipe,
        full_dims: (u32, u32),
        stock_id: Option<FilmStockId>,
    ) -> Self {
        let sens = StockSensitometry::resolve(recipe, stock_id);
        let eff_iso = if recipe.iso > 0 { recipe.iso } else { 100 };
        let iso_norm = (eff_iso.max(25) as f32) / 100.0;
        let noise_a = Self::FALLBACK_NOISE_A_ISO100 * iso_norm;
        let noise_b = Self::FALLBACK_NOISE_B_ISO100 * iso_norm * iso_norm;
        let spatial_scale = Self::compute_spatial_scale(full_dims.0, full_dims.1);
        let packed_full_dims = if full_dims.0 <= Self::FULL_DIM_MASK
            && full_dims.1 <= Self::FULL_DIM_MASK
            && full_dims.0 > 0
            && full_dims.1 > 0
        {
            (full_dims.0 & Self::FULL_DIM_MASK)
                | ((full_dims.1 & Self::FULL_DIM_MASK) << Self::FULL_DIM_HEIGHT_SHIFT)
        } else {
            Self::ZERO_PACKED_DIMS
        };
        let output_cs = recipe.color_space;
        let neg = recipe.effective_negative_scan_config();
        let fused_cm = apply_recipe_spectral_glass_to_color_matrix_4x4(
            recipe.color_matrix_array(),
            recipe,
            recipe.is_raw.is_raw(),
        );
        Self {
            color_matrix: fused_cm,
            saturation: recipe.saturation,
            tile_offset_x: Self::ZERO_OFFSET,
            tile_offset_y: Self::ZERO_OFFSET,
            packed_full_dims,
            noise_a,
            noise_b,
            iso_norm,
            luma_detail_preserve: sens.luma_detail_preserve,
            agx_inset_strength: sens.agx_inset_strength,
            color_chrome_strength: sens.color_chrome_strength,
            color_chrome_blue: sens.color_chrome_blue,
            spectral_narrowband_packed: 0,
            spatial_scale,
            eberhard_acutance: sens.eberhard_acutance,
            halation_tint_r: sens.halation_tint[0],
            halation_tint_g: sens.halation_tint[1],
            halation_tint_b: sens.halation_tint[2],
            output_color_space: output_cs.uniform_code(),
            working_space_mode: WORKING_SPACE_LEGACY_SRGB_CODE,
            cat16_wb_fused: 0.0,
            src_origin_x: Self::ZERO_OFFSET,
            src_origin_y: Self::ZERO_OFFSET,
            packed_src_dims: Self::ZERO_PACKED_DIMS,
            lut_dim: DEFAULT_LUT_DIM_U32,
            hsl_hue_shifts_packed: [0; 4],
            keystone_params: [0.0; 4],
            lut_color_space: pack_low16_with_unit_hi(
                LutColorSpace::PostDisplay as u32,
                recipe.defringe_amount,
            ),
            lut_interp_mode: pack_low16_with_unit_hi(
                LutInterpolationMode::Tetrahedral as u32,
                recipe.moire_suppression,
            ),
            film_gauge_mm: sens.format_gauge.gauge_mm(),
            dir_coupler_strength: sens.dir_coupler_strength,
            neg_dmin_r: neg.dmin_rgb[0],
            neg_dmin_g: neg.dmin_rgb[1],
            neg_dmin_b: neg.dmin_rgb[2],
            neg_enabled: pack_low16_with_unit_hi(u32::from(neg.enabled), recipe.diffusion_amount),
            neg_density_offset: neg.density_offset,
            neg_d_max: neg.d_max,
            neg_paper_gamma: neg.paper_gamma,
            neg_print_exposure: neg.print_exposure,
            neg_paper_toe: neg.paper_toe,
            neg_paper_shoulder: neg.paper_shoulder,
            grain_seed_u32: grain_time_to_seed_u32(recipe.effective_grain_seed()),
            grain_seed_override: Self::build_recipe_seed_override_flags(recipe, &sens),
        }
        .with_hsl_hue_shifts(recipe.hsl_hue_shifts_deg())
        .with_horizon_keystone(recipe.horizon_keystone_config())
        .with_recipe_spectral_extensions(recipe)
        .with_color_curves_from_recipe(recipe)
        .with_vignette_shape(recipe.vignette_midpoint, recipe.vignette_feather)
    }

    /// Packs freeform tone-curve active flag (bit 1), `C/Y` & `C/C` chroma-curve active flag
    /// (bit 2), and 5-bit quantized `guided_oklab_chroma_smooth` (`0..=20` in bits `3..8`) into
    /// spare low bits of `neg_enabled` while keeping `size_of::<FilmSimUniforms>() == 256`.
    #[must_use]
    pub fn with_color_curves_flags(
        mut self,
        has_tone: bool,
        has_chroma: bool,
        guided_smooth: f32,
    ) -> Self {
        let q = quantize_guided_oklab_smooth_u32(guided_smooth) & GUIDED_OKLAB_SMOOTH_MASK;
        let bits = (if has_tone {
            COLOR_CURVES_TONE_ACTIVE_BIT
        } else {
            0
        }) | (if has_chroma {
            COLOR_CURVES_CHROMA_ACTIVE_BIT
        } else {
            0
        }) | (q << GUIDED_OKLAB_SMOOTH_SHIFT);
        self.neg_enabled = (self.neg_enabled & !COLOR_CURVES_NEG_BITS_MASK) | bits;
        self
    }

    /// Populates the color-curves & guided `OKLab` pre-smoothing bits from `recipe.color_curves`,
    /// clearing bits `1..=7` when `recipe.color_curves` is `None`.
    #[must_use]
    pub fn with_color_curves_from_recipe(self, recipe: &FilmRecipe) -> Self {
        if let Some(ref cfg) = recipe.color_curves {
            self.with_color_curves_flags(
                cfg.has_active_tone_curves(),
                cfg.has_active_chroma_curves(),
                cfg.guided_oklab_chroma_smooth,
            )
        } else {
            self.with_color_curves_flags(false, false, 0.0)
        }
    }

    /// Returns `true` when freeform master/RGB PCHIP tone curves are active in the curves LUT.
    #[must_use]
    pub const fn has_tone_curves_lut(&self) -> bool {
        (self.neg_enabled & COLOR_CURVES_TONE_ACTIVE_BIT) != 0
    }

    /// Returns `true` when `OKLab` `C/Y` or `C/C` chroma curves are active in the curves LUT.
    #[must_use]
    pub const fn has_chroma_curves_lut(&self) -> bool {
        (self.neg_enabled & COLOR_CURVES_CHROMA_ACTIVE_BIT) != 0
    }

    /// Unpacks the 5-bit quantized `L`-guided `OKLab` `(a, b)` pre-smoothing strength (`[0.0, 1.0]`).
    #[must_use]
    pub fn guided_oklab_chroma_smooth(&self) -> f32 {
        let q = (self.neg_enabled >> GUIDED_OKLAB_SMOOTH_SHIFT) & GUIDED_OKLAB_SMOOTH_MASK;
        dequantize_guided_oklab_smooth(q)
    }

    fn build_recipe_seed_override_flags(recipe: &FilmRecipe, sens: &StockSensitometry) -> u32 {
        let mut flags = pack_seed_flags_and_dehaze(
            true,
            recipe.lens_correction.is_auto(),
            recipe.dehaze_amount,
        );
        if sens.sensor_model.is_compact_ccd() {
            flags |= COMPACT_CCD_SENSOR_FLAG_BIT;
        }
        if recipe.dir_coupler_mode.is_full_density() {
            flags |= DIR_FULL_DENSITY_FLAG_BIT;
        }
        if recipe.spectral_emulsion_mode.is_analytical_cascade() {
            flags |= SPECTRAL_EMULSION_CASCADE_FLAG_BIT;
        }
        flags
    }

    fn with_recipe_spectral_extensions(mut self, recipe: &FilmRecipe) -> Self {
        self = self.with_dir_coupler_mode(recipe.dir_coupler_mode);
        if recipe.spectral_emulsion_mode.is_analytical_cascade() {
            self = self
                .with_spectral_enlarger(recipe.effective_spectral_enlarger_config())
                .with_spectral_emulsion_mode(recipe.spectral_emulsion_mode);
        }
        if let Some(nb) = recipe
            .active_spectral_custom_filter()
            .and_then(|c| c.narrowband_params_rec2020())
        {
            self = self.with_custom_narrowband(&nb);
        } else if recipe.has_active_sodium_notch() {
            self = self.with_sodium_notch(1.0);
        }
        self
    }

    /// Configures 8-band `OKLCH` hue shifts in degrees (`Reds..Magentas`).
    #[must_use]
    pub fn with_hsl_hue_shifts(mut self, shifts_deg: [f32; 8]) -> Self {
        self.hsl_hue_shifts_packed = [
            pack_hue_shift_pair(shifts_deg[0], shifts_deg[1]),
            pack_hue_shift_pair(shifts_deg[2], shifts_deg[3]),
            pack_hue_shift_pair(shifts_deg[4], shifts_deg[5]),
            pack_hue_shift_pair(shifts_deg[6], shifts_deg[7]),
        ];
        self
    }

    /// Returns the 8-band `OKLCH` hue shifts in degrees (`Reds..Magentas`).
    #[must_use]
    pub const fn hsl_hue_shifts(&self) -> [f32; 8] {
        let (h0, h1) = unpack_hue_shift_pair(self.hsl_hue_shifts_packed[0]);
        let (h2, h3) = unpack_hue_shift_pair(self.hsl_hue_shifts_packed[1]);
        let (h4, h5) = unpack_hue_shift_pair(self.hsl_hue_shifts_packed[2]);
        let (h6, h7) = unpack_hue_shift_pair(self.hsl_hue_shifts_packed[3]);
        [h0, h1, h2, h3, h4, h5, h6, h7]
    }

    /// Configures 3D LUT cube edge dimension (`17..=65`), native [`LutColorSpace`], and [`LutInterpolationMode`].
    #[must_use]
    pub const fn with_lut_config(
        mut self,
        dim: u32,
        space: LutColorSpace,
        interp: LutInterpolationMode,
    ) -> Self {
        self.lut_dim = (self.lut_dim & !LUT_DIM_LOW_BYTE_MASK) | (dim & LUT_DIM_LOW_BYTE_MASK);
        self.lut_color_space = (self.lut_color_space & !LUT_COLOR_SPACE_ENUM_MASK)
            | ((space as u32) & LUT_COLOR_SPACE_ENUM_MASK);
        self.lut_interp_mode = (self.lut_interp_mode & !LUT_INTERP_ENUM_MASK)
            | ((interp as u32) & LUT_INTERP_ENUM_MASK);
        self
    }

    /// Overrides only [`LutInterpolationMode`] (bit `0`) while preserving `print_glare`,
    /// `Spectral41BandCascade`, and the high-halfword `moire_suppression` payload.
    #[must_use]
    pub const fn with_lut_interpolation(mut self, interp: LutInterpolationMode) -> Self {
        self.lut_interp_mode = (self.lut_interp_mode & !LUT_INTERP_ENUM_MASK)
            | ((interp as u32) & LUT_INTERP_ENUM_MASK);
        self
    }

    /// Builds live-viewfinder `FilmSimUniforms` (shared by WebGPU and Vulkan swapchain preview)
    /// resolving the active 33³ LUT color space and unconditionally enabling per-frame dynamic grain
    /// animation from `pc.grain_seed` / `time_s` even when `recipe.time > 0.0`.
    #[must_use]
    pub fn for_live_preview_surface(
        recipe: &FilmRecipe,
        dims: (u32, u32),
        stock: Option<FilmStockId>,
    ) -> Self {
        let lut_space = crate::presets::resolve_recipe_active_lut(recipe, stock)
            .map_or(LutColorSpace::PostDisplay, |l| l.color_space);
        Self::from_recipe(recipe, dims, stock)
            .with_lut_config(
                DEFAULT_LUT_DIM_U32,
                lut_space,
                LutInterpolationMode::Tetrahedral,
            )
            .with_dynamic_grain_seed()
    }

    /// Unconditionally clears `grain_seed_override` bit 0 so live Vulkan/WebGPU viewfinder grain
    /// always animates from per-frame `pc.grain_seed` / `time_s` while preserving bits 1..31
    /// (`auto_lens_correction`, compact CCD sensor flag, and optical `dehaze_amount`).
    #[must_use]
    pub const fn with_dynamic_grain_seed(mut self) -> Self {
        self.grain_seed_override &= !GRAIN_SEED_OVERRIDE_BIT;
        self
    }

    /// Infers and sets `lut_dim` from a flat RGBA32F 3D LUT slice (`N^3 * 4` floats).
    #[must_use]
    pub fn with_inferred_lut_dim(mut self, lut_floats: &[f32]) -> Self {
        if let Some(dim) = infer_lut_dim_from_rgba_floats(lut_floats) {
            self.lut_dim = (self.lut_dim & !LUT_DIM_LOW_BYTE_MASK) | (dim & LUT_DIM_LOW_BYTE_MASK);
        }
        self
    }

    /// Overrides the physical [`FilmFormatGauge`] scaling dye-cloud spatial pitch (`36.0 / gauge_mm`).
    #[must_use]
    pub const fn with_film_format_gauge(mut self, gauge: FilmFormatGauge) -> Self {
        self.film_gauge_mm = gauge.gauge_mm();
        self
    }

    /// Overrides the Kodak DIR coupler interlayer edge-inhibition strength (`[0.0, 2.0]`).
    #[must_use]
    pub const fn with_dir_coupler(mut self, strength: f32) -> Self {
        self.dir_coupler_strength = strength;
        self
    }

    /// Enables narrowband `589 nm` sodium-vapor rejection at `strength` (`[0.0, 1.0]`).
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0.0, 255.0] strength fits losslessly in u32"
    )]
    pub fn with_sodium_notch(mut self, strength: f32) -> Self {
        let q = if strength.is_finite() && strength > 0.0 {
            ((strength.clamp(0.0, 1.0) * U8_MAX_F32).round() as u32).min(255)
        } else {
            0
        };
        self.grain_seed_override &= !(SPECTRAL_SODIUM_NOTCH_FLAG_BIT
            | SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT
            | SPECTRAL_CUSTOM_IS_BANDPASS_BIT
            | (0xFF << SPECTRAL_NARROWBAND_STRENGTH_SHIFT));
        if q > 0 {
            self.grain_seed_override |=
                SPECTRAL_SODIUM_NOTCH_FLAG_BIT | (q << SPECTRAL_NARROWBAND_STRENGTH_SHIFT);
        }
        self
    }

    /// Unpacks the active `589 nm` sodium-notch strength (`None` when disabled or overridden).
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "8-bit [0, 255] integer fits losslessly in f32"
    )]
    pub const fn sodium_notch_strength(&self) -> Option<f32> {
        if (self.grain_seed_override & SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT) != 0
            || (self.grain_seed_override & SPECTRAL_SODIUM_NOTCH_FLAG_BIT) == 0
        {
            return None;
        }
        let q = (self.grain_seed_override >> SPECTRAL_NARROWBAND_STRENGTH_SHIFT) & 0xFF;
        if q == 0 {
            None
        } else {
            Some((q as f32) / U8_MAX_F32)
        }
    }

    /// Packs custom narrowband notch/bandpass parameters matching `film_grade_image.tmpl.wgsl`.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped u8 and u16 quantizers fit losslessly in u32"
    )]
    pub fn with_custom_narrowband(mut self, nb: &NarrowbandSpectralParams) -> Self {
        let qs = if nb.strength.is_finite() && nb.strength > 0.0 {
            ((nb.strength.clamp(0.0, 1.0) * U8_MAX_F32).round() as u32).min(255)
        } else {
            0
        };
        self.grain_seed_override &= !(SPECTRAL_SODIUM_NOTCH_FLAG_BIT
            | SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT
            | SPECTRAL_CUSTOM_IS_BANDPASS_BIT
            | (0xFF << SPECTRAL_NARROWBAND_STRENGTH_SHIFT));
        self.neg_enabled &= !(0xFF << SPECTRAL_NARROWBAND_SHARPNESS_SHIFT);
        if qs == 0 {
            return self;
        }
        let q_iv = ((nb.chroma_inv_var.clamp(2.0, 510.0) * 0.5).round() as u32).clamp(1, 255);
        let qr = ((nb.target_chroma_rec2020[0].clamp(0.0, 1.0) * 65_535.0).round() as u32) & 0xFFFF;
        let qg = ((nb.target_chroma_rec2020[1].clamp(0.0, 1.0) * 65_535.0).round() as u32) & 0xFFFF;
        self.spectral_narrowband_packed = qr | (qg << 16);
        self.neg_enabled |= q_iv << SPECTRAL_NARROWBAND_SHARPNESS_SHIFT;
        self.grain_seed_override |=
            SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT | (qs << SPECTRAL_NARROWBAND_STRENGTH_SHIFT);
        if nb.is_bandpass {
            self.grain_seed_override |= SPECTRAL_CUSTOM_IS_BANDPASS_BIT;
        }
        self
    }

    /// Unpacks custom narrowband filter parameters matching WGSL 1:1 (`None` when disabled).
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "16-bit and 8-bit integers fit losslessly in f32"
    )]
    pub fn custom_narrowband_params(&self) -> Option<NarrowbandSpectralParams> {
        if (self.grain_seed_override & SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT) == 0 {
            return None;
        }
        let qs = (self.grain_seed_override >> SPECTRAL_NARROWBAND_STRENGTH_SHIFT) & 0xFF;
        if qs == 0 {
            return None;
        }
        let tr = ((self.spectral_narrowband_packed & 0xFFFF) as f32) / 65_535.0;
        let tg = (((self.spectral_narrowband_packed >> 16) & 0xFFFF) as f32) / 65_535.0;
        let tb = (1.0 - tr - tg).max(0.0);
        let q_iv = (self.neg_enabled >> SPECTRAL_NARROWBAND_SHARPNESS_SHIFT) & 0xFF;
        Some(NarrowbandSpectralParams {
            target_chroma_rec2020: [tr, tg, tb],
            chroma_inv_var: (q_iv as f32) * 2.0,
            strength: (qs as f32) / U8_MAX_F32,
            is_bandpass: (self.grain_seed_override & SPECTRAL_CUSTOM_IS_BANDPASS_BIT) != 0,
        })
    }

    /// Returns a copy with `neg_enabled` bit 0 cleared (used when `multiscale_pyramid` already
    /// inverted the negative ahead of `film_grade_image`) while preserving all other packed bits.
    #[must_use]
    pub const fn without_negative_scan_bit(mut self) -> Self {
        self.neg_enabled &= !1;
        self
    }

    /// Attaches Beer-Lambert / Cineon negative-scan inversion (`Negadoctor`) parameters.
    #[must_use]
    pub const fn with_negative_scan(mut self, cfg: NegativeScanConfig) -> Self {
        self.neg_dmin_r = cfg.dmin_rgb[0];
        self.neg_dmin_g = cfg.dmin_rgb[1];
        self.neg_dmin_b = cfg.dmin_rgb[2];
        self.neg_enabled = (self.neg_enabled & !1) | if cfg.enabled { 1 } else { 0 };
        self.neg_density_offset = cfg.density_offset;
        self.neg_d_max = cfg.d_max;
        self.neg_paper_gamma = cfg.paper_gamma;
        self.neg_print_exposure = cfg.print_exposure;
        self.neg_paper_toe = cfg.paper_toe;
        self.neg_paper_shoulder = cfg.paper_shoulder;
        self
    }

    /// Reconstructs [`NegativeScanConfig`] from this uniform block.
    #[must_use]
    pub const fn negative_scan_config(&self) -> NegativeScanConfig {
        NegativeScanConfig {
            enabled: (self.neg_enabled & 1) != 0,
            dmin_rgb: [self.neg_dmin_r, self.neg_dmin_g, self.neg_dmin_b],
            density_offset: self.neg_density_offset,
            d_max: self.neg_d_max,
            paper_gamma: self.neg_paper_gamma,
            print_exposure: self.neg_print_exposure,
            paper_toe: self.neg_paper_toe,
            paper_shoulder: self.neg_paper_shoulder,
        }
    }

    /// Reconstructs [`LutColorSpace`] from `self.lut_color_space`.
    #[must_use]
    pub const fn lut_color_space_enum(&self) -> LutColorSpace {
        LutColorSpace::from_code(self.lut_color_space & LUT_COLOR_SPACE_ENUM_MASK)
    }

    /// Reconstructs [`LutInterpolationMode`] from `self.lut_interp_mode`.
    #[must_use]
    pub const fn lut_interp_mode_enum(&self) -> LutInterpolationMode {
        LutInterpolationMode::from_code(self.lut_interp_mode & LUT_INTERP_ENUM_MASK)
    }

    /// Returns `true` when explicit deterministic `grain_seed_u32` override (bit 0) is active.
    #[must_use]
    pub const fn has_grain_seed_override(&self) -> bool {
        (self.grain_seed_override & 1) != 0
    }

    /// Returns `true` when `auto_lens_correction` (bit 1) is enabled.
    #[must_use]
    pub const fn auto_lens_correction_enabled(&self) -> bool {
        (self.grain_seed_override & AUTO_LENS_CORRECTION_FLAG_BIT) != 0
    }

    /// Returns `true` when 2005 compact CCD sensor response (bit 2) is active.
    #[must_use]
    pub const fn is_compact_ccd_sensor(&self) -> bool {
        (self.grain_seed_override & COMPACT_CCD_SENSOR_FLAG_BIT) != 0
    }

    /// Computes effective ISO-equivalent noise level (`max(iso_norm, noise_a / FALLBACK_NOISE_A_ISO100)`).
    #[inline]
    #[must_use]
    pub fn effective_noise_iso_norm(noise_a: f32, iso_norm: f32) -> f32 {
        let safe_iso = if iso_norm.is_finite() && iso_norm > 0.0 {
            iso_norm
        } else {
            1.0
        };
        let noise_equiv = if noise_a.is_finite() && noise_a > 0.0 {
            noise_a / Self::FALLBACK_NOISE_A_ISO100
        } else {
            0.0
        };
        safe_iso.max(noise_equiv)
    }

    /// Computes the automatic high-ISO chroma-only NR floor for RAW captures (`is_raw == 1`):
    /// strictly `0.0` at `ISO <= 400`, smoothly ramping to `RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR`.
    #[inline]
    #[must_use]
    pub fn compute_raw_adaptive_chroma_nr_floor(noise_a: f32, iso_norm: f32) -> f32 {
        let iso_equiv = Self::effective_noise_iso_norm(noise_a, iso_norm);
        if iso_equiv <= 1.0 {
            return 0.0;
        }
        let t = crate::tone_curves::smoothstep_scalar(
            RAW_ADAPTIVE_CHROMA_NR_START_LOG2_ISO,
            RAW_ADAPTIVE_CHROMA_NR_FULL_LOG2_ISO,
            iso_equiv.log2(),
        );
        t * RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR
    }

    /// Computes the high-ISO synthetic grain attenuation multiplier (`[0.35, 1.0]`) for RAW captures
    /// (`is_raw == 1`): strictly `1.0` at `ISO <= 800`, preventing synthetic grain from stacking on
    /// top of high-ISO sensor shot noise.
    #[inline]
    #[must_use]
    pub fn compute_raw_adaptive_grain_scale(noise_a: f32, iso_norm: f32) -> f32 {
        let iso_equiv = Self::effective_noise_iso_norm(noise_a, iso_norm);
        if iso_equiv <= 1.0 {
            return 1.0;
        }
        let t = crate::tone_curves::smoothstep_scalar(
            RAW_ADAPTIVE_GRAIN_ATTEN_START_LOG2_ISO,
            RAW_ADAPTIVE_GRAIN_ATTEN_FULL_LOG2_ISO,
            iso_equiv.log2(),
        );
        1.0 - t * RAW_ADAPTIVE_GRAIN_ATTEN_MAX
    }

    /// Unpacks axial `LoCA` `defringe_amount` (`[0.0, 1.0]`) from `lut_color_space` high 16 bits.
    #[must_use]
    pub fn defringe_amount(&self) -> f32 {
        unpack_unit_hi(self.lut_color_space)
    }

    /// Unpacks Nyquist `moire_suppression` (`[0.0, 1.0]`) from `lut_interp_mode` high 16 bits.
    #[must_use]
    pub fn moire_suppression(&self) -> f32 {
        unpack_unit_hi(self.lut_interp_mode)
    }

    /// Unpacks optical glass `diffusion_amount` (`[0.0, 1.0]`) from `neg_enabled` high 16 bits.
    #[must_use]
    pub fn diffusion_amount(&self) -> f32 {
        unpack_unit_hi(self.neg_enabled)
    }

    /// Unpacks signed optical `dehaze_amount` (`[-0.5, 1.0]`) from `grain_seed_override` high 16 bits.
    #[must_use]
    pub fn dehaze_amount(&self) -> f32 {
        unpack_dehaze_hi(self.grain_seed_override)
    }

    /// Configures this uniform block for unbounded `Linear Rec.2020 (D65)` scene-referred RAW grading.
    #[must_use]
    pub fn with_scene_linear_rec2020(mut self, temperature: f32, tint: f32) -> Self {
        self.working_space_mode = WORKING_SPACE_SCENE_REC2020_CODE;
        self.cat16_wb_fused = 1.0;
        self.color_matrix =
            fuse_user_wb_cat16_into_color_matrix_4x4(self.color_matrix, temperature, tint);
        self
    }

    /// Configures this uniform block for wide-gamut display-referred `Rec.2020 (D65)` grading.
    #[must_use]
    pub const fn with_display_rec2020(mut self) -> Self {
        self.working_space_mode = WORKING_SPACE_DISPLAY_REC2020_CODE;
        self
    }

    /// Overrides the Poisson-Gaussian `(noise_a, noise_b)` variance profile and `iso_norm`.
    #[must_use]
    pub const fn with_noise_profile(mut self, noise_a: f32, noise_b: f32, iso_norm: f32) -> Self {
        self.noise_a = noise_a;
        self.noise_b = noise_b;
        self.iso_norm = iso_norm;
        self
    }

    /// Attaches padded tile origin `(tile_offset_x, tile_offset_y)` and full-frame dimensions.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "tile offsets (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    pub const fn with_tile_context(
        mut self,
        tile_offset_x: u32,
        tile_offset_y: u32,
        full_width: u32,
        full_height: u32,
    ) -> Self {
        self.tile_offset_x = tile_offset_x as f32;
        self.tile_offset_y = tile_offset_y as f32;
        self.src_origin_x = tile_offset_x as f32;
        self.src_origin_y = tile_offset_y as f32;
        self.spatial_scale = Self::compute_spatial_scale(full_width, full_height);
        self.packed_full_dims = (full_width & Self::FULL_DIM_MASK)
            | ((full_height & Self::FULL_DIM_MASK) << Self::FULL_DIM_HEIGHT_SHIFT);
        self
    }

    /// Attaches an explicit backprojected source window `(src_x, src_y, src_w, src_h)`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "source window offsets (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    pub const fn with_roi_source_window(
        mut self,
        src_x: u32,
        src_y: u32,
        src_width: u32,
        src_height: u32,
    ) -> Self {
        self.src_origin_x = src_x as f32;
        self.src_origin_y = src_y as f32;
        self.packed_src_dims = if src_width <= Self::FULL_DIM_MASK
            && src_height <= Self::FULL_DIM_MASK
            && src_width > 0
            && src_height > 0
        {
            (src_width & Self::FULL_DIM_MASK)
                | ((src_height & Self::FULL_DIM_MASK) << Self::FULL_DIM_HEIGHT_SHIFT)
        } else {
            Self::ZERO_PACKED_DIMS
        };
        self
    }

    /// Resolves the full-frame aspect ratio `width / height` from `packed_full_dims` (`1.0` if unset).
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "16-bit packed dimensions fit losslessly in f32"
    )]
    pub fn resolved_full_aspect_ratio(&self) -> f32 {
        if self.packed_full_dims != 0 {
            let fw = (self.packed_full_dims & Self::FULL_DIM_MASK).max(1) as f32;
            let fh = ((self.packed_full_dims >> Self::FULL_DIM_HEIGHT_SHIFT) & Self::FULL_DIM_MASK)
                .max(1) as f32;
            fw / fh
        } else {
            1.0
        }
    }

    /// Configures horizon roll + perspective keystone homography with explicit `auto_crop` selection.
    #[must_use]
    pub fn with_horizon_keystone_crop(
        mut self,
        cfg: crate::optics::HorizonKeystoneConfig,
        auto_crop: bool,
    ) -> Self {
        if cfg.is_identity() {
            self.keystone_params = [0.0, 0.0, 0.0, KEYSTONE_MODE_INACTIVE];
        } else {
            let mode = if auto_crop {
                KEYSTONE_MODE_AUTO_CROP
            } else {
                KEYSTONE_MODE_NO_CROP
            };
            self.keystone_params = [cfg.roll_deg, cfg.pitch_keystone, cfg.yaw_keystone, mode];
        }
        self
    }

    /// Configures horizon roll + perspective keystone homography (`auto_crop = true`).
    #[must_use]
    pub fn with_horizon_keystone(self, cfg: crate::optics::HorizonKeystoneConfig) -> Self {
        self.with_horizon_keystone_crop(cfg, true)
    }

    /// Returns `true` when a non-identity horizon/keystone homography is encoded in this UBO.
    #[must_use]
    pub fn has_keystone_homography(&self) -> bool {
        self.keystone_params[3] >= 0.25
    }

    /// Builds the active $3 \times 3$ normalized-UV inverse homography for `aspect_ratio` (`None` when identity).
    #[must_use]
    pub fn keystone_inv_matrix_for_aspect(&self, aspect_ratio: f32) -> Option<[[f32; 3]; 3]> {
        if !self.has_keystone_homography() {
            return None;
        }
        let cfg = crate::optics::HorizonKeystoneConfig {
            roll_deg: self.keystone_params[0],
            pitch_keystone: self.keystone_params[1],
            yaw_keystone: self.keystone_params[2],
        };
        let auto_crop = self.keystone_params[3] < 0.75;
        Some(crate::optics::build_inverse_keystone_homography(
            cfg,
            aspect_ratio,
            auto_crop,
        ))
    }

    /// Extracts the active $3 \times 3$ normalized-UV inverse homography using `packed_full_dims` (`None` when identity).
    #[must_use]
    pub fn keystone_inv_matrix_opt(&self) -> Option<[[f32; 3]; 3]> {
        self.keystone_inv_matrix_for_aspect(self.resolved_full_aspect_ratio())
    }
}

impl Default for FilmSimUniforms {
    fn default() -> Self {
        Self::from_matrix(Self::IDENTITY_COLOR_MATRIX, Self::DEFAULT_SATURATION)
    }
}

/// Direction of [`Rgb8CodecPushConstants`] (`rgb8_codec.tmpl.wgsl`).
#[repr(u32)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Rgb8CodecMode {
    /// Unpacks packed `RGB8` `u32` words into normalized `[0.0, 1.0]` `RgbaPixel`s.
    Unpack = 0,
    /// Quantizes and packs `RgbaPixel`s into packed `RGB8` `u32` words (lossless on exact `u8` steps).
    Pack = 1,
    /// Applies deterministic 1-LSB 3-channel R2-TPDF dithering at `(tile_offset + (x, y))` before packing.
    PackDithered = 2,
}

/// Push constants for `src/shaders/rgb8_codec.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct Rgb8CodecPushConstants {
    pub pixel_count: u32,
    pub group_count: u32,
    pub grid_stride_x: u32,
    pub mode: u32,
    pub frame_width: u32,
    pub tile_offset_x: u32,
    pub tile_offset_y: u32,
    pub reserved_pad: u32,
}

impl Rgb8CodecPushConstants {
    pub const PIXELS_PER_GROUP: usize = 4;
    pub const WORDS_PER_GROUP: usize = 3;
    const MAX_WORKGROUPS_X: u32 = 1024;
    const MIN_WORKGROUPS: u32 = 1;
    const WG_X: u32 = embedded::rgb8_codec::WORKGROUP_SIZE_X;
    const WG_Y: u32 = embedded::rgb8_codec::WORKGROUP_SIZE_Y;
    const THREADS_PER_WG: u32 = Self::WG_X * Self::WG_Y;

    #[must_use]
    pub const fn packed_word_count(pixel_count: usize) -> usize {
        pixel_count
            .div_ceil(Self::PIXELS_PER_GROUP)
            .saturating_mul(Self::WORDS_PER_GROUP)
    }

    #[must_use]
    pub fn for_mode(pixel_count: usize, mode: Rgb8CodecMode) -> (Self, gpu_compute::Dispatch) {
        let px_u32 = u32::try_from(pixel_count).unwrap_or(u32::MAX);
        let group_count = px_u32
            .div_ceil(u32::try_from(Self::PIXELS_PER_GROUP).unwrap_or(1))
            .max(Self::MIN_WORKGROUPS);
        let total_wgs = group_count
            .div_ceil(Self::THREADS_PER_WG)
            .max(Self::MIN_WORKGROUPS);
        let groups_x = total_wgs.min(Self::MAX_WORKGROUPS_X);
        let groups_y = total_wgs.div_ceil(groups_x).max(Self::MIN_WORKGROUPS);
        let grid_stride_x = groups_x.saturating_mul(Self::WG_X);
        (
            Self {
                pixel_count: px_u32,
                group_count,
                grid_stride_x,
                mode: mode as u32,
                frame_width: 0,
                tile_offset_x: 0,
                tile_offset_y: 0,
                reserved_pad: 0,
            },
            gpu_compute::Dispatch::new(groups_x, groups_y, Self::MIN_WORKGROUPS),
        )
    }

    #[must_use]
    pub fn unpack(pixel_count: usize) -> (Self, gpu_compute::Dispatch) {
        Self::for_mode(pixel_count, Rgb8CodecMode::Unpack)
    }

    #[must_use]
    pub fn pack(pixel_count: usize) -> (Self, gpu_compute::Dispatch) {
        Self::for_mode(pixel_count, Rgb8CodecMode::Pack)
    }

    #[must_use]
    pub fn pack_dithered(
        width: u32,
        height: u32,
        tile_offset_x: u32,
        tile_offset_y: u32,
    ) -> (Self, gpu_compute::Dispatch) {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let (mut pc, grid) = Self::for_mode(pixel_count, Rgb8CodecMode::PackDithered);
        pc.frame_width = width.max(1);
        pc.tile_offset_x = tile_offset_x;
        pc.tile_offset_y = tile_offset_y;
        (pc, grid)
    }
}

const _: () = {
    assert!(size_of::<PushConstants>() == 128);
    assert!(size_of::<BlurPushConstants>() == 32);
    assert!(size_of::<FilmSimUniforms>() == FILM_SIM_UNIFORMS_BYTES);
    embedded::bayer_denoise::assert_push_constants::<PushConstants>();
    embedded::demosaic::assert_push_constants::<PushConstants>();
    embedded::passthrough::assert_push_constants::<PushConstants>();
    embedded::rgb8_codec::assert_push_constants::<Rgb8CodecPushConstants>();
    embedded::blur::assert_push_constants::<BlurPushConstants>();
    embedded::blur_buffer::assert_push_constants::<BlurPushConstants>();
    embedded::film_grade_image::assert_push_constants::<PushConstants>();
    assert!(
        size_of::<FilmSimUniforms>() == size_of::<embedded::bayer_denoise::FilmSimUniforms>(),
        "FilmSimUniforms size must match wgsl-tmpl reflected bayer_denoise::FilmSimUniforms"
    );
    assert!(
        size_of::<FilmSimUniforms>() == size_of::<embedded::film_grade_image::FilmSimUniforms>(),
        "FilmSimUniforms size must match wgsl-tmpl reflected FilmSimUniforms"
    );
    assert!(
        size_of::<crate::pipeline::raw::BayerPrepareHlreconUniforms>()
            == size_of::<embedded::bayer_prepare_and_hlrecon::BayerPrepareHlreconUniforms>(),
        "BayerPrepareHlreconUniforms size must match wgsl-tmpl reflected BayerPrepareHlreconUniforms"
    );
    assert!(
        size_of::<crate::pipeline::raw::DemosaicRcdUniforms>()
            == size_of::<embedded::demosaic_rcd::DemosaicRcdUniforms>(),
        "DemosaicRcdUniforms size must match wgsl-tmpl reflected DemosaicRcdUniforms"
    );
    assert!(
        size_of::<crate::pipeline::raw::CaptureDeconvUniforms>()
            == size_of::<embedded::capture_deconv_rl::CaptureDeconvUniforms>(),
        "CaptureDeconvUniforms size must match wgsl-tmpl reflected CaptureDeconvUniforms"
    );
    assert!(
        size_of::<crate::cpu_reference::wavelet_denoise::WaveletDenoiseUniforms>()
            == size_of::<embedded::denoise_vst_atrous::WaveletDenoiseUniforms>(),
        "WaveletDenoiseUniforms size must match wgsl-tmpl reflected WaveletDenoiseUniforms"
    );
    assert!(
        size_of::<crate::color_science::MultiscalePyramidUniforms>()
            == size_of::<embedded::multiscale_pyramid::MultiscalePyramidUniforms>(),
        "MultiscalePyramidUniforms size must match wgsl-tmpl reflected MultiscalePyramidUniforms"
    );
    assert!(
        size_of::<crate::pipeline::raw::AutoCaUniforms>()
            == size_of::<embedded::auto_ca::AutoCaUniforms>(),
        "AutoCaUniforms size must match wgsl-tmpl reflected AutoCaUniforms"
    );
};
