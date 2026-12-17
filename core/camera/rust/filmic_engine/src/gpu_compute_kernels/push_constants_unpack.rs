//! Unpack accessors on [`super::PushConstants`] mirroring `src/shaders/include/push_constants.tmpl.wgsl`.

use super::PushConstants;

impl PushConstants {
    #[must_use]
    fn unpack_lens_distortion_lane(word: u32, shift: u32) -> f32 {
        let raw_u16 =
            u16::try_from((word >> shift) & Self::LOW_16BIT_MASK).unwrap_or(Self::ZERO_U16);
        f32::from(raw_u16.cast_signed()) / Self::LENS_DISTORTION_SCALE
    }

    #[must_use]
    fn unpack_u8_unit_lane(word: u32, shift: u32) -> f32 {
        let raw = u8::try_from((word >> shift) & Self::LOW_8BIT_MASK).unwrap_or(Self::ZERO_U8);
        f32::from(raw) / Self::FIXED_U8_SCALE
    }

    #[must_use]
    fn unpack_i8_unit_lane(word: u32, shift: u32) -> f32 {
        let raw_u8 = u8::try_from((word >> shift) & Self::LOW_8BIT_MASK).unwrap_or(Self::ZERO_U8);
        (f32::from(raw_u8.cast_signed()) / Self::FIXED_I8_SCALE)
            .clamp(Self::SIGNED_UNIT_MIN, Self::SIGNED_UNIT_MAX)
    }

    #[must_use]
    pub fn lens_distortion_k1(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_lens_distortion, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn lens_distortion_k2(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_lens_distortion, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn black_level(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_black_midpoint, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn curves_midpoint(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_black_midpoint, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn denoise_chroma(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_denoise, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn denoise_luma(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_denoise, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn vignette_amount(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_vignette_light_leak, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn dpc_threshold(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_sensor_flare, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn gic_threshold(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_sensor_flare, Self::LANE_SHIFT_8)
    }

    #[must_use]
    pub fn flare_anamorphic_streak(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_sensor_flare, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn flare_ghost_intensity(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_sensor_flare, Self::LANE_SHIFT_24)
    }

    #[must_use]
    const fn unpack_mode_4bit(word: u32, shift: u32) -> i32 {
        ((word >> shift) & Self::LOW_4BIT_MASK).cast_signed()
    }

    #[must_use]
    pub fn bleach_bypass_mode(&self) -> i32 {
        Self::unpack_mode_4bit(self.packed_emulsion_params, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn bleach_bypass_intensity(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_emulsion_params, Self::LANE_SHIFT_4)
    }

    #[must_use]
    pub fn infrared_mode(&self) -> i32 {
        Self::unpack_mode_4bit(self.packed_emulsion_params, Self::LANE_SHIFT_12)
    }

    #[must_use]
    pub fn infrared_intensity(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_emulsion_params, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn iso_ratio(&self) -> f32 {
        let raw_u8 = u8::try_from(
            (self.packed_emulsion_params >> Self::LANE_SHIFT_24) & Self::LOW_8BIT_MASK,
        )
        .unwrap_or(Self::ZERO_U8);
        2.0_f32.powf(f32::from(raw_u8.cast_signed()) / Self::ISO_EV_PACK_SCALE)
    }

    #[must_use]
    pub fn cross_process_mode(&self) -> i32 {
        Self::unpack_mode_4bit(self.packed_solarization_params, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn solarization_mode(&self) -> i32 {
        Self::unpack_mode_4bit(self.packed_solarization_params, Self::LANE_SHIFT_4)
    }

    #[must_use]
    pub fn solarization_intensity(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_solarization_params, Self::LANE_SHIFT_8)
    }

    #[must_use]
    pub fn solarization_threshold(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_solarization_params, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn spectral_dispersion_amount(&self) -> f32 {
        Self::unpack_u8_unit_lane(self.packed_solarization_params, Self::LANE_SHIFT_24)
    }

    #[must_use]
    pub fn toner_intensity(&self) -> f32 {
        let raw = u16::try_from(self.packed_toner_params & Self::LOW_16BIT_MASK)
            .unwrap_or(Self::ZERO_U16);
        f32::from(raw) / Self::FIXED_U16_SCALE
    }

    #[must_use]
    pub fn toner_balance(&self) -> f32 {
        let raw_u16 =
            u16::try_from((self.packed_toner_params >> Self::LANE_SHIFT_16) & Self::LOW_16BIT_MASK)
                .unwrap_or(Self::ZERO_U16);
        let raw = raw_u16.cast_signed();
        (f32::from(raw) / Self::FIXED_I16_SCALE).clamp(Self::SIGNED_UNIT_MIN, Self::SIGNED_UNIT_MAX)
    }

    #[must_use]
    pub fn hd_gamma(&self) -> f32 {
        let raw = u16::try_from(self.packed_hd_curve_params & Self::LOW_16BIT_MASK)
            .unwrap_or(Self::ZERO_U16);
        f32::from(raw) / Self::HD_GAMMA_SCALE
    }

    #[must_use]
    pub fn hd_toe(&self) -> f32 {
        Self::unpack_i8_unit_lane(self.packed_hd_curve_params, Self::LANE_SHIFT_16)
    }

    #[must_use]
    pub fn hd_shoulder(&self) -> f32 {
        Self::unpack_i8_unit_lane(self.packed_hd_curve_params, Self::LANE_SHIFT_24)
    }

    #[must_use]
    const fn unpack_flag(&self, shift: u32, mask: u32) -> i32 {
        ((self.packed_flags >> shift) & mask).cast_signed()
    }

    #[must_use]
    pub const fn peaking_color(&self) -> i32 {
        self.unpack_flag(Self::LANE_SHIFT_0, Self::FLAG_MASK_2BIT)
    }

    #[must_use]
    pub const fn zebra_stripes_enabled(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_ZEBRA, Self::FLAG_MASK_1BIT)
    }

    #[must_use]
    pub const fn log_mode(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_LOG_MODE, Self::FLAG_MASK_2BIT)
    }

    #[must_use]
    pub const fn lut_enabled(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_LUT_ENABLED, Self::FLAG_MASK_1BIT)
    }

    #[must_use]
    pub const fn tonemap_mode(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_TONEMAP_MODE, Self::FLAG_MASK_2BIT)
    }

    #[must_use]
    pub const fn is_raw(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_IS_RAW, Self::FLAG_MASK_1BIT)
    }

    #[must_use]
    pub const fn false_color_enabled(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_FALSE_COLOR, Self::FLAG_MASK_1BIT)
    }

    #[must_use]
    pub const fn waveform_enabled(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_WAVEFORM, Self::FLAG_MASK_1BIT)
    }

    #[must_use]
    pub const fn mono_contrast_filter(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_MONO_FILTER, Self::FLAG_MASK_3BIT)
    }

    #[must_use]
    pub const fn aperture_blades(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_APERTURE_BLADES, Self::FLAG_MASK_4BIT)
    }

    #[must_use]
    pub const fn flare_streak_tint(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_FLARE_TINT, Self::FLAG_MASK_2BIT)
    }

    #[must_use]
    pub const fn desqueeze_ratio(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_DESQUEEZE, Self::FLAG_MASK_3BIT)
    }

    #[must_use]
    pub const fn framing_mask(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_FRAMING_MASK, Self::FLAG_MASK_4BIT)
    }

    #[must_use]
    pub const fn framing_mask_mode(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_MASK_MODE, Self::FLAG_MASK_2BIT)
    }

    #[must_use]
    pub const fn chemical_toner(&self) -> i32 {
        self.unpack_flag(Self::FLAG_SHIFT_CHEMICAL_TONER, Self::FLAG_MASK_3BIT)
    }

    #[must_use]
    pub fn hdr_intensity(&self) -> f32 {
        Self::unpack_lens_distortion_lane(self.packed_hdr_peaking, Self::LANE_SHIFT_0)
    }

    #[must_use]
    pub fn peaking_sensitivity(&self) -> f32 {
        let raw =
            u16::try_from((self.packed_hdr_peaking >> Self::LANE_SHIFT_16) & Self::LOW_10BIT_MASK)
                .unwrap_or(Self::ZERO_U16);
        (f32::from(raw) / Self::PEAKING_SENSITIVITY_SCALE).clamp(0.0, 1.0)
    }

    #[must_use]
    pub const fn gamut_warning_space(&self) -> i32 {
        ((self.packed_hdr_peaking >> Self::HDR_PEAKING_GAMUT_SHIFT) & Self::FLAG_MASK_3BIT)
            .cast_signed()
    }

    #[must_use]
    pub const fn channel_isolation_mode(&self) -> i32 {
        ((self.packed_hdr_peaking >> Self::HDR_PEAKING_ISOLATION_SHIFT) & Self::FLAG_MASK_3BIT)
            .cast_signed()
    }
}
