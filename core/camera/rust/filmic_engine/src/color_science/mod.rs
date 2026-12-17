pub mod aces_cct;
pub mod advanced_color;
pub mod auto_geometry_and_dust;
pub mod awb;
pub mod bleach_bypass;
pub mod color_curves;
pub mod cross_processing;
pub mod darkroom_chemistry;
pub mod diffusion_psf;
pub mod dither_tpdf;
pub mod fast_jpeg;
pub mod filmic_hdr;
pub mod gamut_map_yrg;
pub mod guided_filter;
pub mod infrared;
pub mod jpeg;
pub mod lens_optics;
pub mod local_laplacian;
mod local_mask_selectors;
pub mod local_masks;
pub mod local_masks_gpu;
pub mod look_extract;
pub mod lut_3d;
pub mod lut_pchip;
pub mod multiscale_pyramid;
pub mod photo_encoder;
pub mod solarization;
pub mod spectral_emulsion;
pub mod spectral_filter;
pub mod spot_heal;
pub mod toning;
pub mod working_space;
pub mod zone_system;

pub use aces_cct::{export_aces_cct_look_cube_lut, export_look_cube_lut};
pub use advanced_color::{
    SampledPhotoColor, apply_advanced_color_and_tpdf_dither_f32_to_rgb8,
    apply_advanced_color_to_rgb_f32_in_place, apply_advanced_color_to_rgb8_in_place,
    quantize_rgb_f32_to_rgb16, sample_rgb8_color_and_wb,
    solve_wb_temperature_and_tint_from_linear_rgb,
};
pub use auto_geometry_and_dust::{
    AutoGeometrySuggestion, detect_sensor_dust_spots_rgb8, estimate_auto_horizon_and_keystone_rgb8,
    solve_two_point_horizon_roll_deg,
};
pub use bleach_bypass::{BleachBypassMode, apply_bleach_bypass_cpu, bleach_bypass_grain_modifiers};
pub use color_curves::{
    CIE_1931_LOCUS_VERTEX_COUNT, CIE_1931_LOCUS_VERTICES, COLOR_CURVES_CHROMA_OFFSET,
    COLOR_CURVES_LUT_MAX_IDX, COLOR_CURVES_LUT_MAX_IDX_F32, COLOR_CURVES_LUT_SIZE,
    GAMUT_WARNING_EPS, GUIDED_OKLAB_EPS_VAR, GuidedOklabLinearModel, PACKED_COLOR_CURVES_LUT_LEN,
    PackedColorCurvesLut, PchipSpline1D, SPECTRAL_LOCUS_TOL, SRGB_TO_XYZ_D65,
    evaluate_chroma_by_chroma_curve, evaluate_chroma_by_luma_curve, evaluate_freeform_spline_curve,
    fit_guided_oklab_ab_model_3x3, is_linear_working_rgb_out_of_gamut,
    is_post_matrix_linear_rgb_out_of_gamut, is_xy_inside_cie1931_spectral_locus,
};
pub use cross_processing::{CrossProcessMode, apply_cross_process_cpu};
pub use darkroom_chemistry::{
    DIR_COUPLER_MATRIX, DirCouplerMode, DirNeutralWarpLut, NegativeScanConfig,
    apply_dir_coupler_block_simd, apply_dir_coupler_block_simd_with_mode, apply_dir_coupler_pixel,
    apply_dir_coupler_pixel_with_mode, apply_dir_coupler_plane_cpu,
    apply_dir_coupler_plane_scaled_cpu, apply_dir_coupler_plane_scaled_with_mode_cpu,
    apply_negative_scan_inversion_block_simd, apply_negative_scan_inversion_plane_simd,
    apply_negative_scan_inversion_scalar_rgb, apply_negative_scan_stage_plane_simd,
    compute_dir_coupler_radius_px, dir_forward_neutral_density, gaussian_3x3_scaled_at,
    invert_dir_neutral_density_closed_form_scalar, invert_dir_neutral_density_closed_form_simd,
    sample_negative_film_border_dmin_default_border_simd, sample_negative_film_border_dmin_simd,
};
pub use diffusion_psf::{
    BURT_ADELSON_OCTAVE_SIGMAS_PX, MAX_MIST_PYRAMID_OCTAVES, OpticalMistParams, OpticalMistProfile,
    ProjectedMistPyramid, apply_optical_mist_psf_plane, apply_optical_mist_psf_plane_with_params,
    evaluate_projected_mist_pixel, maxwell_boltzmann_log_sigma_weight, mist_commercial_stop_curve,
    project_mist_for_burt_adelson_pyramid, project_mist_octave_weights,
};
pub use dither_tpdf::{
    apply_tpdf_dither_rgb_cpu, quantize_rgb_tpdf_dither_lanes, quantize_rgb_tpdf_dither_scalar,
    quantize_rgb_tpdf_dither_simd,
};
pub use filmic_hdr::{
    FILMIC_HDR_HEADROOM_EPSILON, FilmicIsoGainMap, MAX_FILMIC_HDR_HEADROOM_STOPS,
    MIN_FILMIC_HDR_HEADROOM_STOPS, SUBTLE_SLIDE_HDR_HEADROOM_STOPS, build_filmic_display_gain_map,
    build_filmic_scene_linear_gain_map, embed_iso21496_gain_map_in_jpeg,
    jpeg_has_iso21496_gain_map, sanitize_filmic_hdr_headroom,
};
pub use gamut_map_yrg::{
    gamut_map_and_encode_rec2020_plane_in_place_simd, gamut_map_and_encode_rec2020_yrg,
    gamut_map_linear_rec2020_yrg, gamut_map_rec2020_plane_to_rgb8_simd, lms_2006_to_rec2020,
    lms_2006_to_yrg, rec2020_to_lms_2006, rec2020_to_yrg, ych_to_yrg, yrg_to_lms_2006,
    yrg_to_rec2020, yrg_to_ych,
};
pub use guided_filter::{
    ColorGuidedAffine, ColorGuidedFilterCoeffs, GuideGridDims, GuideVec3, GuidedAffine1D,
    GuidedFilterCoeffs, GuidedSample, SymmetricMat3, box_mean_2d,
    compute_color_guided_filter_coeffs, compute_guided_filter_coeffs,
};
pub use infrared::{InfraredMode, apply_infrared_emulsion_cpu, estimate_nir_reflectance};
pub use lens_optics::{
    AUTO_LENS_CORRECTION_FLAG_BIT, LENS_OPTICS_EPSILON, MAX_DEHAZE_AMOUNT, MIN_DEHAZE_AMOUNT,
    apply_axial_defringe_12tap, apply_moire_suppression_3x3, apply_optical_dehaze_pixel,
    apply_optical_diffusion_pixel, apply_physical_diffusion_and_dehaze_pixel,
    apply_physical_diffusion_and_dehaze_row_simd, compute_diffusion_core_radius_px,
    pack_low16_with_unit_hi, pack_seed_flags_and_dehaze, unpack_dehaze_hi, unpack_unit_hi,
};
pub use local_laplacian::{
    DEHAZE_FLAG_AIRLIGHT_OVERRIDE, DEHAZE_FLAG_DEHAZE_ACTIVE, DEHAZE_FLAG_DOMAIN_MASK,
    DEHAZE_FLAG_GRAD_ND_ACTIVE, DEHAZE_FLAG_GRAD_ND_HARD_EDGE, DEHAZE_FLAG_NEG_SCAN,
    GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE, GUIDED_DEHAZE_TILE_HALO_PX, GuidedDehazeStageConfig,
    GuidedDehazeUniforms, LLAP_FLAG_HAS_TONE, LLAP_FLAG_NEG_SCAN, LLAP_GAUSS_SIGMA_SCALE,
    LLAP_HIGHLIGHT_GAIN, LLAP_HIGHLIGHT_START, LLAP_INV_LOG_RANGE, LLAP_LOG_RANGE, LLAP_LUMA_FLOOR,
    LLAP_LUMA_RATIO_EPS, LLAP_MAX_G_OUT, LLAP_MAX_GAIN_RATIO, LLAP_MAX_LEVELS,
    LLAP_MIN_EFFECTIVE_SIGMA, LLAP_MIN_G_OUT, LLAP_REF_NODES, LLAP_REF_NODES_MAX_F32,
    LLAP_SHADOW_END, LLAP_SHADOW_GAIN, LocalLaplacianScratch, LocalLaplacianStageConfig,
    LocalLaplacianUniforms, TiledAirlightOverrideGuard, active_tiled_airlight_override,
    apply_guided_dehaze_and_grad_nd_in_place_cpu, apply_local_laplacian_cpu,
    apply_local_laplacian_in_place_with_scratch, apply_pregrade_scene_linear_stages_cpu,
    compute_llap_level_dims, default_guided_dehaze_tuning, domain_for_recipe,
    estimate_global_airlight_for_bayer_mosaic, estimate_global_airlight_for_float_plane,
    estimate_global_airlight_for_float_plane_with_radius,
    estimate_global_airlight_for_owned_float_plane_with_radius, estimate_global_airlight_for_rgb8,
};
pub use local_masks::{
    PregradeMaskOverlay, apply_local_layers_to_float_plane_gpu_or_false,
    apply_local_layers_to_float_plane_in_place, apply_local_layers_to_float_window_in_place,
    apply_local_layers_to_rgb8_in_place, apply_pregrade_mask_overlay_to_rgb8_in_place,
    capture_pregrade_mask_overlay_from_float_plane, capture_pregrade_mask_overlay_from_rgb8,
    render_local_mask_overlays_to_rgb8_in_place,
};
pub use look_extract::{
    ExtractedPhotoLook, extract_look_from_reference_photo_bytes,
    fit_cube_lut_from_before_after_bytes,
};
pub use lut_3d::{
    CubeLut3D, CustomLutSummary, LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode,
    MAX_NATIVE_CUSTOM_LUT_DIM, SHADER_BUFFER_LUT_DIM, SHADER_IMAGE3D_LUT_DIM, apple_log_decode,
    apple_log_encode, infer_lut_dim_from_rgba_floats, parse_rgb_triple,
};
pub use lut_pchip::{
    apply_lut_pchip_plane_in_place_simd, evaluate_lut_in_space_cpu, fc_monotone_slope_scalar,
    fc_monotone_slope_simd, pchip_1d_scalar, pchip_1d_simd, sample_packed_lut_pchip,
    sample_packed_lut_pchip_block_simd, sample_packed_lut_tetrahedral,
};
pub use multiscale_pyramid::{
    MultiscalePyramidConfig, MultiscalePyramidDomain, MultiscalePyramidUniforms,
    PyramidExpandStepWeights, apply_multiscale_pyramid_cpu, apply_multiscale_pyramid_in_place_cpu,
    apply_optical_mist_pyramid_in_place_cpu,
};
pub use photo_encoder::{
    DISPLAY_P3_ICC_PROFILE, JXL_FILE_EXTENSION, JXL_MIME_TYPE, PhotoDeliveryFormat,
    PhotoEncodeError, PhotoEncodeRequest, PhotoMetadataPayloads, PhotoQualityPreset, Rgb8Image,
    SRGB_ICC_PROFILE, encode_preview_thumbnail_jpeg, encode_rgb8_jpeg, encode_rgb8_jxl,
    encode_rgb8_photo, encode_rgb8_photo_with_headroom, encode_rgb8_webp,
};
pub use solarization::{SolarizationMode, apply_sabattier_rgb, apply_sabattier_scalar};
pub use spectral_emulsion::{
    DEFAULT_PAPER_CONTRAST, HALATION_HIGHLIGHT_BOOST_FLOOR, MAX_PAPER_CONTRAST, MAX_PRINT_GLARE,
    MIN_PAPER_CONTRAST, MIN_PRINT_GLARE, NegativeEmulsionProfile, PREFLASH_DISABLED_EV,
    PrintPaperProfile, SPECTRAL_41BAND_FULL_VEC4S, SPECTRAL_41BAND_NEG_ONLY_VEC4S,
    SPLIT_NEG_WIRE_MAX_DENSITY, SPLIT_NEG_WIRE_MIN_DENSITY, SpectralEmulsionMode,
    SpectralEnlargerConfig, analytical_cmy_dye_absorption_41, analytical_negative_sensitivities_41,
    apply_energy_conserving_halation_pixel, apply_pre_halation_highlight_boost_rgb,
    apply_pre_halation_highlight_boost_scalar, apply_pre_halation_micro_scatter_pixel,
    apply_print_glare_linear_rgb, apply_spectral_emulsion_cascade_block_simd,
    apply_spectral_emulsion_cascade_pixel, apply_spectral_emulsion_cascade_plane_simd,
    apply_spectral_emulsion_mode_pixel, compute_multibounce_halation_weights,
    decode_split_negative_density_wire, encode_split_negative_density_wire,
    enlarger_lamp_3400k_spd_41, eval_direct_scan_reflectance_scalar,
    eval_negative_profile_hd_scalar, eval_negative_sublayer_hd_scalar,
    eval_paper_profile_density_scalar, evaluate_spectral_emulsion_cascade_41band_rec2020,
    evaluate_spectral_emulsion_cascade_cached_rec2020,
    evaluate_spectral_negative_density_41band_rec2020,
    evaluate_spectral_print_from_density_cached_rec2020, is_legacy_default_halation,
    pack_spectral_41band_gpu_tail, planckian_spd_nm, spectral_41band_gpu_tail_key,
};
pub use spectral_filter::{
    NarrowbandSpectralParams, SODIUM_CHROMA_INV_VAR, SODIUM_NOTCH_ATTEN, SODIUM_PURITY_ONSET,
    SODIUM_PURITY_SPAN, SpectralCustomFilter, SpectralFilterShape, SpectralGlassFilter,
    apply_narrowband_custom_filter_rec2020, apply_narrowband_custom_filter_rec2020_in_place_simd,
    apply_narrowband_sodium_notch_rec2020, apply_narrowband_sodium_notch_rec2020_in_place_simd,
    apply_recipe_spectral_glass_to_color_matrix_4x4,
    apply_spectral_transmittance_41_nonlinear_rec2020, cie_1931_2deg_xyz_wyman_nm,
    cie_d65_relative_spd_nm, monochromatic_rec2020_chromaticity_nm, reflectance_41_to_rgb_rec709,
    reflectance_41_to_rgb_rec2020, rgb_to_reflectance_41_rec709, rgb_to_reflectance_41_rec2020,
    rgb_to_spectral_sigmoid_41_rec709, rgb_to_spectral_sigmoid_41_rec2020,
    right_mul_color_matrix_4x4_by_mat3, sodium_589_rec2020_chromaticity,
};
pub use spot_heal::{
    SpotHealOffsetSuggestion, apply_spot_heal_strokes_to_float_plane_in_place,
    apply_spot_heal_strokes_to_float_window_in_place, apply_spot_heal_strokes_to_rgb8_in_place,
    expand_source_roi_for_spot_heals, suggest_spot_heal_source_offset_rgb8,
};
pub use toning::{DarkroomToner, apply_chemical_darkroom_toner_cpu};
pub use working_space::{
    COLOR_SPACE_LABEL_DISPLAY_P3, COLOR_SPACE_LABEL_SRGB, OutputColorSpace,
    compress_out_of_gamut_rec2020, compress_out_of_gamut_rec2020_in_place_simd, iec_61966_2_1_eotf,
    iec_61966_2_1_oetf, linear_display_p3_to_rec2020, linear_rec2020_to_display_p3,
    linear_rec2020_to_srgb, linear_srgb_to_rec2020, srgb_u8_to_linear_lut,
    xyz_d50_to_linear_rec2020,
};
pub use zone_system::{
    AnselAdamsZone, HD_EXHAUSTION_COUPLING, NOMINAL_ZONE_ANCHORS, ZONE_COUNT,
    apply_black_anchored_shadow_lift_scalar, apply_black_anchored_shadow_lift_simd,
    apply_hd_zone_curve_rgb, apply_hd_zone_curve_scalar, eval_exhaustion_zone_curve_scalar,
    eval_exhaustion_zone_curve_simd,
};

#[cfg(test)]
mod grading_extensions_tests;
#[cfg(test)]
mod local_masks_and_auto_tests;
