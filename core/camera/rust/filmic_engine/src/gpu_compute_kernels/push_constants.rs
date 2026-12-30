//! Strongly-typed push constants and uniform structs for Filmic GPU compute shaders.

use gpu_compute::layout::ShaderType;

pub use super::film_sim_uniforms::{
    COLOR_MATRIX_LEN, FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms, Rgb8CodecMode,
    Rgb8CodecPushConstants,
};
use crate::recipe::FilmRecipe;

/// Shared 128-byte push constants struct matching `src/shaders/include/push_constants.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct PushConstants {
    pub width: f32,
    pub height: f32,
    pub time: f32,
    pub grain_seed: f32,
    pub packed_flags: u32,
    pub exposure_compensation: f32,
    pub grain_amount: f32,
    pub packed_wb: u32,
    pub packed_sat_contrast: u32,
    pub packed_black_midpoint: u32,
    pub packed_vignette_light_leak: u32,
    pub packed_hdr_peaking: u32,
    pub packed_shadow_highlight: u32,
    pub packed_clarity_sharpening: u32,
    pub packed_denoise: u32,
    pub packed_halation_ca: u32,
    pub packed_grain_shape: u32,
    pub packed_lens_distortion: u32,
    pub packed_sensor_flare: u32,
    pub packed_lens_shading_rg: u32,
    pub packed_lens_shading_b_ltm: u32,
    pub packed_curves_rg: u32,
    pub packed_curves_b_split_sat: u32,
    pub packed_split_hues_bal: u32,
    pub packed_hsl_sat_0: u32,
    pub packed_hsl_sat_1: u32,
    pub packed_hsl_lum_0: u32,
    pub packed_hsl_lum_1: u32,
    pub packed_emulsion_params: u32,
    pub packed_solarization_params: u32,
    pub packed_toner_params: u32,
    pub packed_hd_curve_params: u32,
}

impl PushConstants {
    pub(super) const FLAG_MASK_1BIT: u32 = 0b1;
    pub(super) const FLAG_MASK_2BIT: u32 = 0b11;
    pub(super) const FLAG_MASK_3BIT: u32 = 0b111;
    pub(super) const FLAG_MASK_4BIT: u32 = 0b1111;

    pub(super) const FLAG_SHIFT_ZEBRA: u32 = 2;
    pub(super) const FLAG_SHIFT_LOG_MODE: u32 = 3;
    pub(super) const FLAG_SHIFT_LUT_ENABLED: u32 = 5;
    pub(super) const FLAG_SHIFT_TONEMAP_MODE: u32 = 6;
    pub(super) const FLAG_SHIFT_IS_RAW: u32 = 8;
    pub(super) const FLAG_SHIFT_FALSE_COLOR: u32 = 9;
    pub(super) const FLAG_SHIFT_WAVEFORM: u32 = 10;
    pub(super) const FLAG_SHIFT_MONO_FILTER: u32 = 11;
    pub(super) const FLAG_SHIFT_APERTURE_BLADES: u32 = 14;
    pub(super) const FLAG_SHIFT_FLARE_TINT: u32 = 18;
    pub(super) const FLAG_SHIFT_DESQUEEZE: u32 = 20;
    pub(super) const FLAG_SHIFT_FRAMING_MASK: u32 = 23;
    pub(super) const FLAG_SHIFT_MASK_MODE: u32 = 27;
    pub(super) const FLAG_SHIFT_CHEMICAL_TONER: u32 = 29;

    /// Packs the mode and diagnostic flags from a [`FilmRecipe`] and `lut_enabled` state
    /// into a single 32-bit word (`packed_flags`) so `size_of::<PushConstants>() == 128` bytes.
    #[must_use]
    pub const fn pack_recipe_flags(recipe: &FilmRecipe, lut_enabled: bool) -> u32 {
        (recipe.peaking_color.code().cast_unsigned() & Self::FLAG_MASK_2BIT)
            | ((recipe.overlays.zebra_stripes_enabled as u32) << Self::FLAG_SHIFT_ZEBRA)
            | ((recipe.log_mode.code().cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_LOG_MODE)
            | ((lut_enabled as u32) << Self::FLAG_SHIFT_LUT_ENABLED)
            | ((recipe.tonemap_mode.code().cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_TONEMAP_MODE)
            | ((recipe.is_raw.code().cast_unsigned() & Self::FLAG_MASK_1BIT)
                << Self::FLAG_SHIFT_IS_RAW)
            | ((recipe.overlays.false_color_enabled as u32) << Self::FLAG_SHIFT_FALSE_COLOR)
            | ((recipe.overlays.waveform_enabled as u32) << Self::FLAG_SHIFT_WAVEFORM)
            | ((recipe.mono_contrast_filter.code().cast_unsigned() & Self::FLAG_MASK_3BIT)
                << Self::FLAG_SHIFT_MONO_FILTER)
            | ((recipe.aperture_blades.blade_count().cast_unsigned() & Self::FLAG_MASK_4BIT)
                << Self::FLAG_SHIFT_APERTURE_BLADES)
            | ((recipe.flare_streak_tint.code().cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_FLARE_TINT)
            | ((recipe.desqueeze_ratio.code().cast_unsigned() & Self::FLAG_MASK_3BIT)
                << Self::FLAG_SHIFT_DESQUEEZE)
            | ((recipe.framing_mask.code().cast_unsigned() & Self::FLAG_MASK_4BIT)
                << Self::FLAG_SHIFT_FRAMING_MASK)
            | ((recipe.framing_mask_mode.code().cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_MASK_MODE)
            | ((recipe.darkroom_toner.code().cast_unsigned() & Self::FLAG_MASK_3BIT)
                << Self::FLAG_SHIFT_CHEMICAL_TONER)
    }

    pub const LENS_DISTORTION_SCALE: f32 = 8192.0;
    pub const FIXED_U16_SCALE: f32 = 65535.0;
    pub const FIXED_U8_SCALE: f32 = 255.0;
    pub const FIXED_I16_SCALE: f32 = 32767.0;
    pub const FIXED_I8_SCALE: f32 = 127.0;
    pub const HD_GAMMA_SCALE: f32 = 8192.0;
    pub const WB_TEMP_SCALE: f32 = 4.0;
    pub const WB_TEMP_MAX: f32 = 16_383.75;
    pub const WB_TINT_SCALE: f32 = 256.0;
    pub const SPLIT_HUE_MAX_DEGREES: f32 = 360.0;
    pub const SPLIT_HUE_Q12_SCALE: f32 = 4095.0 / 360.0;
    pub(super) const ISO_EV_PACK_SCALE: f32 = 12.0;
    const ISO_BASE_100: f32 = 100.0;
    const ISO_MIN_PACK: u32 = 25;
    const ISO_MAX_PACK: u32 = 102_400;
    const I8_MIN_F32: f32 = -127.0;
    const I8_MAX_F32: f32 = 127.0;
    const I16_MIN_F32: f32 = -32_768.0;
    const I16_MAX_F32: f32 = 32_767.0;
    const DEFAULT_TEMPERATURE_K: f32 = 5500.0;
    const DEFAULT_DPC_GIC_THRESHOLD: f32 = 0.1;
    const DEFAULT_MIDPOINT: f32 = 0.5;
    const UNIT_MIN: f32 = 0.0;
    const UNIT_MAX: f32 = 1.0;
    pub(super) const SIGNED_UNIT_MIN: f32 = -1.0;
    pub(super) const SIGNED_UNIT_MAX: f32 = 1.0;
    const HD_GAMMA_MAX: f32 = 7.999;
    const MODE_4BIT_MIN: i32 = 0;
    const MODE_4BIT_MAX: i32 = 15;
    pub(super) const LOW_4BIT_MASK: u32 = 0x0F;
    pub(super) const LOW_8BIT_MASK: u32 = 0xFF;
    pub(super) const LOW_10BIT_MASK: u32 = 0x3FF;
    const LOW_12BIT_MASK: u32 = 0xFFF;
    pub(super) const LOW_16BIT_MASK: u32 = 0xFFFF;
    pub(super) const PEAKING_SENSITIVITY_SCALE: f32 = 1000.0;
    const PEAKING_SENSITIVITY_MAX_Q: u16 = 1000;
    pub(super) const HDR_PEAKING_GAMUT_SHIFT: u32 = 26;
    pub(super) const HDR_PEAKING_ISOLATION_SHIFT: u32 = 29;
    pub(super) const LANE_SHIFT_0: u32 = 0;
    pub(super) const LANE_SHIFT_4: u32 = 4;
    pub(super) const LANE_SHIFT_8: u32 = 8;
    pub(super) const LANE_SHIFT_12: u32 = 12;
    pub(super) const LANE_SHIFT_16: u32 = 16;
    pub(super) const LANE_SHIFT_24: u32 = 24;
    const ZERO_PACKED: u32 = 0;
    pub(super) const ZERO_U16: u16 = 0;
    pub(super) const ZERO_U8: u8 = 0;

    #[must_use]
    fn quantize_peaking_u10(val: f32) -> u32 {
        if !val.is_finite() || val <= Self::UNIT_MIN {
            return Self::ZERO_PACKED;
        }
        let scaled = val.clamp(Self::UNIT_MIN, Self::UNIT_MAX) * Self::PEAKING_SENSITIVITY_SCALE;
        let mut lo = 0_u16;
        let mut hi = Self::PEAKING_SENSITIVITY_MAX_Q;
        while lo < hi {
            let mid = lo.midpoint(hi);
            if f32::from(mid) + 0.5 <= scaled {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        u32::from(lo)
    }

    /// Packs `hdr_intensity` (signed Q3.13 `i16` in bits `0..16`), `peaking_sensitivity`
    /// (`0..=1000` in bits `16..26`), [`crate::recipe::GamutWarningSpace`] (3 bits in `26..29`),
    /// and [`crate::recipe::ChannelIsolationMode`] (3 bits in `29..32`) into `packed_hdr_peaking`.
    #[must_use]
    pub fn pack_hdr_peaking_and_overlays(
        hdr_intensity: f32,
        peaking_sensitivity: f32,
        gamut_warning_code: i32,
        channel_isolation_code: i32,
    ) -> u32 {
        let hdr_lo =
            Self::pack_lens_distortion(hdr_intensity, Self::UNIT_MIN) & Self::LOW_16BIT_MASK;
        let peak_q = Self::quantize_peaking_u10(peaking_sensitivity) << Self::LANE_SHIFT_16;
        let gamut_bits = (gamut_warning_code
            .clamp(
                Self::MODE_4BIT_MIN,
                i32::try_from(Self::FLAG_MASK_3BIT).unwrap_or(7),
            )
            .cast_unsigned()
            & Self::FLAG_MASK_3BIT)
            << Self::HDR_PEAKING_GAMUT_SHIFT;
        let iso_bits = (channel_isolation_code
            .clamp(
                Self::MODE_4BIT_MIN,
                i32::try_from(Self::FLAG_MASK_3BIT).unwrap_or(7),
            )
            .cast_unsigned()
            & Self::FLAG_MASK_3BIT)
            << Self::HDR_PEAKING_ISOLATION_SHIFT;
        hdr_lo | peak_q | gamut_bits | iso_bits
    }

    /// Packs two signed Q3.13 fixed-point values (`scale = 8192.0`) into a single `u32`.
    #[must_use]
    // SAFETY-OF-CAST: Coefficients clamped to [-32768, 32767] fit in i16 before converting to u16.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "values are explicitly clamped to i16 range before casting"
    )]
    pub fn pack_lens_distortion(k1: f32, k2: f32) -> u32 {
        let quantize = |val: f32| {
            let q = (val * Self::LENS_DISTORTION_SCALE)
                .round()
                .clamp(Self::I16_MIN_F32, Self::I16_MAX_F32) as i16;
            u32::from(q.cast_unsigned())
        };
        quantize(k1) | (quantize(k2) << Self::LANE_SHIFT_16)
    }

    /// Packs white balance `temperature` (Kelvin, Q14.2 unsigned) and `tint` (Q7.8 signed) into a single `u32`.
    #[must_use]
    // SAFETY-OF-CAST: Clamped temperature fits in u16 and clamped tint fits in i16.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "temperature and tint are clamped to u16 and i16 ranges before casting"
    )]
    pub fn pack_wb(temperature: f32, tint: f32) -> u32 {
        let u_temp = (temperature.clamp(Self::UNIT_MIN, Self::WB_TEMP_MAX) * Self::WB_TEMP_SCALE)
            .round() as u16;
        let s_tint = (tint * Self::WB_TINT_SCALE)
            .round()
            .clamp(Self::I16_MIN_F32, Self::I16_MAX_F32) as i16;
        u32::from(u_temp) | (u32::from(s_tint.cast_unsigned()) << Self::LANE_SHIFT_16)
    }

    #[must_use]
    // SAFETY-OF-CAST: Clamped value in [-1.0, 1.0] scaled by 127.0 fits in i8.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "value is clamped to [-1.0, 1.0] and scaled by 127.0 to fit in i8"
    )]
    fn quantize_i8_unit(v: f32) -> u32 {
        let s = (v.clamp(Self::SIGNED_UNIT_MIN, Self::SIGNED_UNIT_MAX) * Self::FIXED_I8_SCALE)
            .round() as i8;
        u32::from(s.cast_unsigned())
    }

    #[must_use]
    // SAFETY-OF-CAST: Clamped value in [0.0, 1.0] scaled by 255.0 fits in u8.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is clamped to [0.0, 1.0] and scaled by 255.0 to fit in u8"
    )]
    fn quantize_u8_unit(v: f32) -> u32 {
        u32::from((v.clamp(Self::UNIT_MIN, Self::UNIT_MAX) * Self::FIXED_U8_SCALE).round() as u8)
    }

    /// Packs four signed unit-range `[-1.0, 1.0]` floats into four `i8` lanes in a single `u32`.
    #[must_use]
    pub fn pack_i8_quad(a: f32, b: f32, c: f32, d: f32) -> u32 {
        Self::quantize_i8_unit(a)
            | (Self::quantize_i8_unit(b) << Self::LANE_SHIFT_8)
            | (Self::quantize_i8_unit(c) << Self::LANE_SHIFT_16)
            | (Self::quantize_i8_unit(d) << Self::LANE_SHIFT_24)
    }

    /// Packs blue-channel toe/shoulder (`i8`) and split-toning shadow/highlight saturations (`u8`) into a single `u32`.
    #[must_use]
    pub fn pack_curves_b_and_split_sat(
        toe_b: f32,
        shoulder_b: f32,
        shadow_sat: f32,
        highlight_sat: f32,
    ) -> u32 {
        Self::quantize_i8_unit(toe_b)
            | (Self::quantize_i8_unit(shoulder_b) << Self::LANE_SHIFT_8)
            | (Self::quantize_u8_unit(shadow_sat) << Self::LANE_SHIFT_16)
            | (Self::quantize_u8_unit(highlight_sat) << Self::LANE_SHIFT_24)
    }

    /// Packs 12-bit shadow/highlight split-toning hues (`[0, 360]`) and 8-bit signed split balance (`[-1, 1]`).
    #[must_use]
    // SAFETY-OF-CAST: Hue clamped to [0, 360] and scaled by 4095/360 fits in 12 bits of u32.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "hues are clamped to [0.0, 360.0] and scaled to [0, 4095] before casting to u32"
    )]
    pub fn pack_split_hues_and_balance(shadow_hue: f32, highlight_hue: f32, balance: f32) -> u32 {
        let quantize_hue = |hue: f32| {
            ((hue.clamp(Self::UNIT_MIN, Self::SPLIT_HUE_MAX_DEGREES) * Self::SPLIT_HUE_Q12_SCALE)
                .round() as u32)
                & Self::LOW_12BIT_MASK
        };
        quantize_hue(shadow_hue)
            | (quantize_hue(highlight_hue) << Self::LANE_SHIFT_12)
            | (Self::quantize_i8_unit(balance) << Self::LANE_SHIFT_24)
    }

    #[must_use]
    pub fn pack_sensor_flare(dpc: f32, gic: f32, streak: f32, ghosts: f32) -> u32 {
        Self::quantize_u8_unit(dpc)
            | (Self::quantize_u8_unit(gic) << Self::LANE_SHIFT_8)
            | (Self::quantize_u8_unit(streak) << Self::LANE_SHIFT_16)
            | (Self::quantize_u8_unit(ghosts) << Self::LANE_SHIFT_24)
    }

    #[must_use]
    fn quantize_mode_4bit(mode: i32) -> u32 {
        u32::try_from(mode.clamp(Self::MODE_4BIT_MIN, Self::MODE_4BIT_MAX))
            .unwrap_or(Self::ZERO_PACKED)
    }

    #[must_use]
    // SAFETY-OF-CAST: Clamped ISO fits in f32 and quantized EV offset clamped to [-127, 127] fits in i8.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "clamped ISO fits in f32 and EV offset clamped to [-127, 127] fits in i8"
    )]
    fn quantize_iso_ev_lane(iso: u32) -> u32 {
        if iso == 0 {
            return Self::ZERO_PACKED;
        }
        let clamped_iso = iso.clamp(Self::ISO_MIN_PACK, Self::ISO_MAX_PACK) as f32;
        let ev_steps = ((clamped_iso / Self::ISO_BASE_100).log2() * Self::ISO_EV_PACK_SCALE)
            .round()
            .clamp(Self::I8_MIN_F32, Self::I8_MAX_F32) as i8;
        u32::from(ev_steps.cast_unsigned())
    }

    #[must_use]
    pub fn pack_emulsion_params(
        bleach_mode: i32,
        bleach_intensity: f32,
        ir_mode: i32,
        ir_intensity: f32,
    ) -> u32 {
        Self::pack_emulsion_params_with_iso(
            bleach_mode,
            bleach_intensity,
            ir_mode,
            ir_intensity,
            100,
        )
    }

    #[must_use]
    pub fn pack_emulsion_params_with_iso(
        bleach_mode: i32,
        bleach_intensity: f32,
        ir_mode: i32,
        ir_intensity: f32,
        iso: u32,
    ) -> u32 {
        let bm = Self::quantize_mode_4bit(bleach_mode);
        let bi = Self::quantize_u8_unit(bleach_intensity) << Self::LANE_SHIFT_4;
        let im = Self::quantize_mode_4bit(ir_mode) << Self::LANE_SHIFT_12;
        let ii = Self::quantize_u8_unit(ir_intensity) << Self::LANE_SHIFT_16;
        let iso_lane = Self::quantize_iso_ev_lane(iso) << Self::LANE_SHIFT_24;
        bm | bi | im | ii | iso_lane
    }

    #[must_use]
    pub fn pack_solarization_params(
        cross_process: i32,
        solarization_mode: i32,
        solarization_intensity: f32,
        solarization_threshold: f32,
        spectral_dispersion: f32,
    ) -> u32 {
        let cp = Self::quantize_mode_4bit(cross_process);
        let sm = Self::quantize_mode_4bit(solarization_mode) << Self::LANE_SHIFT_4;
        let u_int = Self::quantize_u8_unit(solarization_intensity) << Self::LANE_SHIFT_8;
        let u_thresh = Self::quantize_u8_unit(solarization_threshold) << Self::LANE_SHIFT_16;
        let u_disp = Self::quantize_u8_unit(spectral_dispersion) << Self::LANE_SHIFT_24;
        cp | sm | u_int | u_thresh | u_disp
    }

    #[must_use]
    // SAFETY-OF-CAST: Toner parameters clamped to normalized ranges fit in u16 and i16.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "toner parameters clamped to normalized ranges fit in u16 and i16"
    )]
    pub fn pack_toner_params(intensity: f32, balance: f32) -> u32 {
        let u_int = (intensity.clamp(Self::UNIT_MIN, Self::UNIT_MAX) * Self::FIXED_U16_SCALE)
            .round() as u16;
        let s_bal = (balance.clamp(Self::SIGNED_UNIT_MIN, Self::SIGNED_UNIT_MAX)
            * Self::FIXED_I16_SCALE)
            .round() as i16;
        u32::from(u_int) | (u32::from(s_bal.cast_unsigned()) << Self::LANE_SHIFT_16)
    }

    #[must_use]
    // SAFETY-OF-CAST: H&D curve gamma clamped to [0.0, 7.999] scaled by 8192 fits in u16.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "H&D curve gamma clamped to calibrated range fits in u16"
    )]
    pub fn pack_hd_curve_params(gamma: f32, toe: f32, shoulder: f32) -> u32 {
        let u_gamma =
            (gamma.clamp(Self::UNIT_MIN, Self::HD_GAMMA_MAX) * Self::HD_GAMMA_SCALE).round() as u16;
        u32::from(u_gamma)
            | (Self::quantize_i8_unit(toe) << Self::LANE_SHIFT_16)
            | (Self::quantize_i8_unit(shoulder) << Self::LANE_SHIFT_24)
    }
}

impl Default for PushConstants {
    fn default() -> Self {
        Self {
            width: Self::UNIT_MIN,
            height: Self::UNIT_MIN,
            time: Self::UNIT_MIN,
            grain_seed: Self::UNIT_MIN,
            packed_flags: Self::FLAG_MASK_1BIT << Self::FLAG_SHIFT_IS_RAW,
            exposure_compensation: Self::UNIT_MIN,
            grain_amount: Self::UNIT_MIN,
            packed_wb: Self::pack_wb(Self::DEFAULT_TEMPERATURE_K, Self::UNIT_MIN),
            packed_sat_contrast: Self::pack_lens_distortion(Self::UNIT_MAX, Self::UNIT_MAX),
            packed_black_midpoint: Self::pack_lens_distortion(
                Self::UNIT_MIN,
                Self::DEFAULT_MIDPOINT,
            ),
            packed_vignette_light_leak: Self::ZERO_PACKED,
            packed_hdr_peaking: Self::ZERO_PACKED,
            packed_shadow_highlight: Self::ZERO_PACKED,
            packed_clarity_sharpening: Self::ZERO_PACKED,
            packed_denoise: Self::ZERO_PACKED,
            packed_halation_ca: Self::ZERO_PACKED,
            packed_grain_shape: Self::pack_lens_distortion(Self::UNIT_MAX, Self::UNIT_MAX),
            packed_lens_distortion: Self::ZERO_PACKED,
            packed_sensor_flare: Self::pack_sensor_flare(
                Self::DEFAULT_DPC_GIC_THRESHOLD,
                Self::DEFAULT_DPC_GIC_THRESHOLD,
                Self::UNIT_MIN,
                Self::UNIT_MIN,
            ),
            packed_lens_shading_rg: Self::ZERO_PACKED,
            packed_lens_shading_b_ltm: Self::ZERO_PACKED,
            packed_curves_rg: Self::ZERO_PACKED,
            packed_curves_b_split_sat: Self::ZERO_PACKED,
            packed_split_hues_bal: Self::ZERO_PACKED,
            packed_hsl_sat_0: Self::ZERO_PACKED,
            packed_hsl_sat_1: Self::ZERO_PACKED,
            packed_hsl_lum_0: Self::ZERO_PACKED,
            packed_hsl_lum_1: Self::ZERO_PACKED,
            packed_emulsion_params: Self::pack_emulsion_params(
                Self::MODE_4BIT_MIN,
                Self::UNIT_MIN,
                Self::MODE_4BIT_MIN,
                Self::UNIT_MIN,
            ),
            packed_solarization_params: Self::pack_solarization_params(
                Self::MODE_4BIT_MIN,
                Self::MODE_4BIT_MIN,
                Self::UNIT_MIN,
                Self::DEFAULT_MIDPOINT,
                Self::UNIT_MIN,
            ),
            packed_toner_params: Self::pack_toner_params(Self::UNIT_MIN, Self::UNIT_MIN),
            packed_hd_curve_params: Self::pack_hd_curve_params(
                Self::UNIT_MAX,
                Self::UNIT_MIN,
                Self::UNIT_MIN,
            ),
        }
    }
}

impl PushConstants {
    /// Applies core tone, color, and exposure adjustments from a recipe.
    pub fn apply_core_recipe(&mut self, recipe: &FilmRecipe, lut_enabled: bool) {
        self.packed_flags = Self::pack_recipe_flags(recipe, lut_enabled);
        self.exposure_compensation = recipe.exposure_compensation;
        self.grain_amount = recipe.grain_amount;
        self.packed_wb = Self::pack_wb(recipe.effective_temperature_k(), recipe.effective_tint());
        self.packed_sat_contrast = Self::pack_lens_distortion(recipe.saturation, recipe.contrast);
        self.packed_black_midpoint =
            Self::pack_lens_distortion(recipe.black_level, recipe.curves_midpoint);
        self.packed_vignette_light_leak =
            Self::pack_lens_distortion(recipe.vignette_amount, recipe.light_leak_intensity);
        self.packed_hdr_peaking = Self::pack_hdr_peaking_and_overlays(
            recipe.hdr_intensity,
            recipe.peaking_sensitivity,
            recipe.gamut_warning_space.code(),
            recipe.channel_isolation_mode.code(),
        );
        self.packed_shadow_highlight =
            Self::pack_lens_distortion(recipe.shadow_lift, recipe.highlight_rolloff);
        self.packed_clarity_sharpening =
            Self::pack_lens_distortion(recipe.clarity, recipe.sharpening);
        self.packed_denoise =
            Self::pack_lens_distortion(recipe.denoise_chroma, recipe.denoise_luma);
        self.packed_halation_ca =
            Self::pack_lens_distortion(recipe.halation_amount, recipe.chromatic_aberration_amount);
        self.packed_grain_shape =
            Self::pack_lens_distortion(recipe.grain_roughness, recipe.grain_color_correlation);
        self.packed_lens_distortion =
            Self::pack_lens_distortion(recipe.lens_distortion_amount, recipe.lens_distortion_k2);
    }

    /// Applies individual RGB toe/shoulder curves and 8-band HSL adjustments.
    pub fn apply_curves_and_hsl(&mut self, recipe: &FilmRecipe) {
        self.packed_curves_rg = Self::pack_i8_quad(
            recipe.curves_toe_r,
            recipe.curves_shoulder_r,
            recipe.curves_toe_g,
            recipe.curves_shoulder_g,
        );
        self.packed_curves_b_split_sat = Self::pack_curves_b_and_split_sat(
            recipe.curves_toe_b,
            recipe.curves_shoulder_b,
            recipe.split_shadow_saturation,
            recipe.split_highlight_saturation,
        );
        self.packed_split_hues_bal = Self::pack_split_hues_and_balance(
            recipe.split_shadow_hue,
            recipe.split_highlight_hue,
            recipe.split_balance,
        );
        self.packed_hsl_sat_0 = Self::pack_i8_quad(
            recipe.hsl_sat_reds,
            recipe.hsl_sat_oranges,
            recipe.hsl_sat_yellows,
            recipe.hsl_sat_greens,
        );
        self.packed_hsl_sat_1 = Self::pack_i8_quad(
            recipe.hsl_sat_cyans,
            recipe.hsl_sat_blues,
            recipe.hsl_sat_purples,
            recipe.hsl_sat_magentas,
        );
        self.packed_hsl_lum_0 = Self::pack_i8_quad(
            recipe.hsl_lum_reds,
            recipe.hsl_lum_oranges,
            recipe.hsl_lum_yellows,
            recipe.hsl_lum_greens,
        );
        self.packed_hsl_lum_1 = Self::pack_i8_quad(
            recipe.hsl_lum_cyans,
            recipe.hsl_lum_blues,
            recipe.hsl_lum_purples,
            recipe.hsl_lum_magentas,
        );
    }

    /// Applies lens shading, sensor flare, darkroom toners, and emulsion parameters.
    pub fn apply_optics_and_emulsion(&mut self, recipe: &FilmRecipe, time: f32) {
        self.packed_sensor_flare = Self::pack_sensor_flare(
            recipe.dpc_threshold,
            recipe.gic_threshold,
            recipe.flare_anamorphic_streak,
            recipe.flare_ghost_intensity,
        );
        self.packed_lens_shading_rg =
            Self::pack_lens_distortion(recipe.lens_shading_r, recipe.lens_shading_g);
        self.packed_lens_shading_b_ltm =
            Self::pack_lens_distortion(recipe.lens_shading_b, recipe.local_tonemap_strength);
        self.grain_seed = if time == Self::UNIT_MIN {
            recipe.effective_grain_seed()
        } else {
            time
        };
        self.packed_emulsion_params = Self::pack_emulsion_params_with_iso(
            recipe.bleach_bypass_mode.code(),
            recipe.bleach_bypass_intensity,
            recipe.infrared_mode.code(),
            recipe.infrared_intensity,
            recipe.iso,
        );
        self.packed_solarization_params = Self::pack_solarization_params(
            recipe.cross_process_mode.code(),
            recipe.solarization_mode.code(),
            recipe.solarization_intensity,
            recipe.solarization_threshold,
            recipe.spectral_dispersion_amount,
        );
        self.packed_toner_params =
            Self::pack_toner_params(recipe.toner_intensity, recipe.toner_balance);
        self.packed_hd_curve_params =
            Self::pack_hd_curve_params(recipe.hd_gamma, recipe.hd_toe, recipe.hd_shoulder);
    }
}

/// Builds a [`PushConstants`] struct from the current image dimensions, recipe, and LUT state.
#[must_use]
// SAFETY-OF-CAST: Image width and height (< 65536) fit losslessly in 24-bit f32 mantissa.
#[expect(
    clippy::cast_precision_loss,
    reason = "image width and height (< 65536) fit losslessly in 24-bit f32 mantissa"
)]
pub fn create_push_constants(
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    time: f32,
    lut_enabled: bool,
) -> PushConstants {
    let mut pc = PushConstants {
        width: width as f32,
        height: height as f32,
        time,
        ..PushConstants::default()
    };
    pc.apply_core_recipe(recipe, lut_enabled);
    pc.apply_curves_and_hsl(recipe);
    pc.apply_optics_and_emulsion(recipe, time);
    pc
}

/// Separable Gaussian blur push constants (`32` bytes, 16B aligned) matching `blur_common.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct BlurPushConstants {
    pub width: f32,
    pub height: f32,
    pub direction_x: i32,
    pub direction_y: i32,
    pub spatial_scale: f32,
    pub pad0: f32,
    pub pad1: f32,
    pub pad2: f32,
}

impl BlurPushConstants {
    const AXIS_ACTIVE: i32 = 1;
    const AXIS_INACTIVE: i32 = 0;
    const REFERENCE_LONG_EDGE: f32 = 1080.0;

    // SAFETY-OF-CAST: Image width and height (< 65536) fit losslessly in 24-bit f32 mantissa.
    #[expect(
        clippy::cast_precision_loss,
        reason = "image width and height (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    const fn with_direction_and_scale(
        width: u32,
        height: u32,
        direction_x: i32,
        direction_y: i32,
        spatial_scale: f32,
    ) -> Self {
        Self {
            width: width as f32,
            height: height as f32,
            direction_x,
            direction_y,
            spatial_scale,
            pad0: 0.0,
            pad1: 0.0,
            pad2: 0.0,
        }
    }

    // SAFETY-OF-CAST: Image dimensions (< 65536) fit losslessly in f32.
    #[expect(
        clippy::cast_precision_loss,
        reason = "image dimensions (< 65536) fit losslessly in f32"
    )]
    const fn default_scale(width: u32, height: u32) -> f32 {
        let max_dim = if width >= height { width } else { height };
        let safe_dim = if max_dim > 0 { max_dim } else { 1 };
        (safe_dim as f32) / Self::REFERENCE_LONG_EDGE
    }

    /// Horizontal Gaussian blur pass (`direction = (1, 0)`).
    #[must_use]
    pub const fn horizontal(width: u32, height: u32) -> Self {
        Self::with_direction_and_scale(
            width,
            height,
            Self::AXIS_ACTIVE,
            Self::AXIS_INACTIVE,
            Self::default_scale(width, height),
        )
    }

    /// Vertical Gaussian blur pass (`direction = (0, 1)`).
    #[must_use]
    pub const fn vertical(width: u32, height: u32) -> Self {
        Self::with_direction_and_scale(
            width,
            height,
            Self::AXIS_INACTIVE,
            Self::AXIS_ACTIVE,
            Self::default_scale(width, height),
        )
    }

    /// Horizontal Gaussian blur pass with an explicit full-frame `spatial_scale` (for tiled processing).
    #[must_use]
    pub const fn horizontal_scaled(width: u32, height: u32, spatial_scale: f32) -> Self {
        Self::with_direction_and_scale(
            width,
            height,
            Self::AXIS_ACTIVE,
            Self::AXIS_INACTIVE,
            spatial_scale,
        )
    }

    /// Vertical Gaussian blur pass with an explicit full-frame `spatial_scale` (for tiled processing).
    #[must_use]
    pub const fn vertical_scaled(width: u32, height: u32, spatial_scale: f32) -> Self {
        Self::with_direction_and_scale(
            width,
            height,
            Self::AXIS_INACTIVE,
            Self::AXIS_ACTIVE,
            spatial_scale,
        )
    }
}
