/// Centralized widget keys, photographer-facing labels, and Rust-parity
/// numeric bounds for Wave S79 grading, optics, spectral chemistry, negative
/// scan calibration, curves, monitoring overlays, keyframe easing, and exports.
library;

import 'package:flutter/widgets.dart';

/// Centralized widget keys for Wave S79 Film Lab, Monitoring, Timeline, and Darkroom controls.
abstract final class S79GradingKeys {
  // Optical Mist & Dehaze Mode & Graduated ND
  static const Key opticalMistSection = Key('s79_optical_mist_section');
  static Key opticalMistProfilePill(String code) =>
      Key('s79_optical_mist_profile_$code');
  static const Key opticalMistStrengthDial = Key(
    's79_optical_mist_strength_dial',
  );
  static const Key opticalMistScaleDial = Key('s79_optical_mist_scale_dial');
  static const Key opticalMistWarmthDial = Key('s79_optical_mist_warmth_dial');
  static Key dehazeModePill(String modeName) =>
      Key('s79_dehaze_mode_$modeName');

  static const Key gradNdSection = Key('s79_grad_nd_section');
  static const Key gradNdDensityDial = Key('s79_grad_nd_density_dial');
  static const Key gradNdAngleDial = Key('s79_grad_nd_angle_dial');
  static const Key gradNdSoftnessDial = Key('s79_grad_nd_softness_dial');
  static const Key gradNdHorizonDial = Key('s79_grad_nd_horizon_dial');
  static Key gradNdTintPresetPill(String presetName) =>
      Key('s79_grad_nd_tint_$presetName');

  // Halation multi-bounce & response mode
  static Key halationResponsePill(String modeName) =>
      Key('s79_halation_response_$modeName');
  static Key halationBounceChip(int bounces) =>
      Key('s79_halation_bounce_$bounces');

  // Local Detail (Fast Local Laplacian)
  static const Key localContrastSection = Key('s79_local_contrast_section');
  static Key localContrastModePill(String modeName) =>
      Key('s79_local_contrast_mode_$modeName');
  static const Key llapDetailFineDial = Key('s79_llap_detail_fine_dial');
  static const Key llapDetailMediumDial = Key('s79_llap_detail_medium_dial');
  static const Key llapDetailCoarseDial = Key('s79_llap_detail_coarse_dial');
  static const Key llapEdgeThresholdDial = Key('s79_llap_edge_threshold_dial');
  static const Key llapShadowLiftDial = Key('s79_llap_shadow_lift_dial');
  static const Key llapHighlightPullDial = Key('s79_llap_highlight_pull_dial');

  // Spectral Glass Filter & Custom Band
  static const Key spectralGlassSection = Key('s79_spectral_glass_section');
  static Key spectralGlassPill(String filterName) =>
      Key('s79_spectral_glass_$filterName');
  static const Key spectralCustomTogglePill = Key(
    's79_spectral_custom_toggle_pill',
  );
  static Key spectralCustomShapePill(String shapeName) =>
      Key('s79_spectral_custom_shape_$shapeName');
  static const Key spectralCustomLoNmDial = Key(
    's79_spectral_custom_lo_nm_dial',
  );
  static const Key spectralCustomHiNmDial = Key(
    's79_spectral_custom_hi_nm_dial',
  );
  static const Key spectralCustomStrengthDial = Key(
    's79_spectral_custom_strength_dial',
  );
  static const Key spectralCustomFloorDial = Key(
    's79_spectral_custom_floor_dial',
  );
  static const Key spectralCustomAutoEvToggle = Key(
    's79_spectral_custom_auto_ev_toggle',
  );

  // DIR Coupler Mode & Print Enlarger (Spectral Emulsion Cascade)
  static Key dirCouplerModePill(String modeName) =>
      Key('s79_dir_coupler_mode_$modeName');
  static const Key spectralEmulsionSection = Key(
    's79_spectral_emulsion_section',
  );
  static Key spectralEmulsionModePill(String modeName) =>
      Key('s79_spectral_emulsion_mode_$modeName');
  static const Key enlargerCyanDial = Key('s79_enlarger_cyan_dial');
  static const Key enlargerMagentaDial = Key('s79_enlarger_magenta_dial');
  static const Key enlargerYellowDial = Key('s79_enlarger_yellow_dial');
  static const Key enlargerPrintEvDial = Key('s79_enlarger_print_ev_dial');
  static const Key enlargerPreflashEvDial = Key(
    's79_enlarger_preflash_ev_dial',
  );
  static const Key enlargerExhaustionDial = Key('s79_enlarger_exhaustion_dial');

  // Negative Scan 7-Parameter Calibration + Film Border Sampler
  static const Key negativeScanSection = Key('s79_negative_scan_section');
  static const Key negativeScanSampleBorderButton = Key(
    's79_negative_scan_sample_border_button',
  );
  static const Key negativeScanBaseRDial = Key('s79_negative_scan_base_r_dial');
  static const Key negativeScanBaseGDial = Key('s79_negative_scan_base_g_dial');
  static const Key negativeScanBaseBDial = Key('s79_negative_scan_base_b_dial');
  static const Key negativeScanDensityOffsetDial = Key(
    's79_negative_scan_density_offset_dial',
  );
  static const Key negativeScanMaxDensityDial = Key(
    's79_negative_scan_max_density_dial',
  );
  static const Key negativeScanGammaDial = Key('s79_negative_scan_gamma_dial');
  static const Key negativeScanPrintEvDial = Key(
    's79_negative_scan_print_ev_dial',
  );
  static const Key negativeScanToeDial = Key('s79_negative_scan_toe_dial');
  static const Key negativeScanShoulderDial = Key(
    's79_negative_scan_shoulder_dial',
  );

  // RAW Sensor Calibration dials
  static const Key rawDialDpcThreshold = Key('s79_raw_dial_dpc_threshold');
  static const Key rawDialGicThreshold = Key('s79_raw_dial_gic_threshold');
  static const Key rawDialBlackLevel = Key('s79_raw_dial_black_level');

  // Freeform Spline Curves, Chroma by Luma (C/Y), Chroma by Sat (C/C) & Chroma Smooth
  static const Key freeformCurvesSection = Key('s79_freeform_curves_section');
  static const Key freeformCurveCanvas = Key('s79_freeform_curve_canvas');
  static Key freeformCurveChannelPill(String channelName) =>
      Key('s79_freeform_curve_channel_$channelName');
  static const Key freeformCurveResetButton = Key(
    's79_freeform_curve_reset_button',
  );
  static Key chromaCurveModeTab(String modeName) =>
      Key('s79_chroma_curve_mode_$modeName');
  static Key chromaByLumaBandChip(int bandIndex) =>
      Key('s79_chroma_by_luma_band_$bandIndex');
  static Key chromaBySatBandChip(int bandIndex) =>
      Key('s79_chroma_by_sat_band_$bandIndex');
  static const Key chromaCurveBandDial = Key('s79_chroma_curve_band_dial');
  static const Key chromaCurvesResetButton = Key(
    's79_chroma_curves_reset_button',
  );
  static const Key guidedChromaSmoothDial = Key(
    's79_guided_chroma_smooth_dial',
  );

  // Monitoring Overlays (Out-of-Gamut Check & RGB Channel View)
  static const Key scopesGamutCheckButton = Key(
    's79_scopes_gamut_check_button',
  );
  static const Key scopesChannelViewButton = Key(
    's79_scopes_channel_view_button',
  );
  static Key gamutWarningSpacePill(String spaceName) =>
      Key('s79_gamut_warning_space_$spaceName');
  static Key channelIsolationPill(String modeName) =>
      Key('s79_channel_isolation_$modeName');

  // Video Keyframe Easing selector
  static const Key videoKeyframeEasingRow = Key(
    's79_video_keyframe_easing_row',
  );
  static Key videoKeyframeEasingChip(String easingName) =>
      Key('s79_video_keyframe_easing_$easingName');

  // LUT Shelf Export .cube & Darkroom Lossless DNG Archival
  static const Key lutShelfExportCubeButton = Key(
    's79_lut_shelf_export_cube_button',
  );
  static const Key darkroomMoreArchiveLosslessDngButton = Key(
    's79_darkroom_more_archive_lossless_dng',
  );
}

/// Brand-free, jargon-free user-facing copy for all Wave S79 controls.
abstract final class S79GradingStrings {
  // Optical Mist
  static const String opticalMistHeader = 'OPTICAL MIST';
  static const String opticalMistOffLabel = 'Off';
  static const String opticalMistSoftMicroLabel = 'Soft Micro';
  static const String opticalMistWarmHaloLabel = 'Warm Halo';
  static const String opticalMistClassicMistLabel = 'Classic Mist';
  static const String opticalMistAtmosphericBloomLabel = 'Atmospheric Bloom';
  static const String opticalMistStrengthLabel = 'Strength';
  static const String opticalMistScaleLabel = 'Scale';
  static const String opticalMistWarmthLabel = 'Warmth';

  // Dehaze Mode
  static const String dehazeModeRowLabel = 'Dehaze Mode';
  static const String dehazeModeStandardLabel = 'Standard';
  static const String dehazeModeGuidedLabel = 'Guided';

  // Graduated ND
  static const String gradNdHeader = 'GRADUATED ND';
  static const String gradNdDensityLabel = 'Density';
  static const String gradNdAngleLabel = 'Angle';
  static const String gradNdSoftnessLabel = 'Softness';
  static const String gradNdHorizonLabel = 'Horizon';
  static const String gradNdTintLabel = 'Tint';
  static const String gradNdTintNeutralLabel = 'Neutral';
  static const String gradNdTintWarmLabel = 'Warm';
  static const String gradNdTintCoolLabel = 'Cool';
  static const String gradNdTintAmberLabel = 'Amber';
  static const String gradNdTintRoseLabel = 'Rose';
  static const String evUnitSuffix = ' EV';

  // Halation Multi-Bounce & Response Mode
  static const String halationResponseLabel = 'Response';
  static const String halationAdditiveLabel = 'Additive';
  static const String halationBalancedLabel = 'Balanced';
  static const String halationBouncesLabel = 'Bounces';

  // Local Detail
  static const String localContrastHeader = 'LOCAL DETAIL';
  static const String localContrastBalancedLabel = 'Balanced';
  static const String localContrastLocalDetailLabel = 'Local Detail';
  static const String llapFineLabel = 'Fine';
  static const String llapMediumLabel = 'Medium';
  static const String llapCoarseLabel = 'Coarse';
  static const String llapEdgeThresholdLabel = 'Edge Threshold';
  static const String llapShadowLiftLabel = 'Shadow Lift';
  static const String llapHighlightPullLabel = 'Highlight Pull';

  // Spectral Glass Filter & Custom Band
  static const String glassFilterHeader = 'GLASS FILTER';
  static const String glassFilterOffLabel = 'Off';
  static const String glassFilterYellowLabel = 'Yellow';
  static const String glassFilterOrangeLabel = 'Orange';
  static const String glassFilterRedLabel = 'Red';
  static const String glassFilterGreenLabel = 'Green';
  static const String glassFilterOrtho580Label = 'Ortho 580';
  static const String glassFilterDeepBlueLabel = 'Deep Blue';
  static const String glassFilterSodium589Label = 'Sodium 589';
  static const String glassFilterOrtho550Label = 'Ortho 550';
  static const String glassFilterYellowGreenLabel = 'Yellow-Green';
  static const String glassFilterCustomBandLabel = 'Custom Band';
  static const String customFilterShapeLabel = 'Shape';
  static const String customFilterBandpassLabel = 'Bandpass';
  static const String customFilterShortpassLabel = 'Shortpass';
  static const String customFilterLongpassLabel = 'Longpass';
  static const String customFilterNotchLabel = 'Notch';
  static const String customFilterLowNmLabel = 'Low Band';
  static const String customFilterHighNmLabel = 'High Band';
  static const String customFilterStrengthLabel = 'Strength';
  static const String customFilterFloorLabel = 'Floor';
  static const String customFilterAutoEvLabel = 'Auto EV';
  static const String nanometerSuffix = ' nm';

  // DIR Coupler Mode & Print Enlarger
  static const String dirCouplerModeLabel = 'Coupler';
  static const String dirCouplerEdgeOnlyLabel = 'Edge';
  static const String dirCouplerFullDensityLabel = 'Full';
  static const String dirCouplerHighlightLabel = 'Highlight';
  static const String dirCouplerSlideLabel = 'Slide';

  static const String printEnlargerHeader = 'PRINT ENLARGER';
  static const String emulsionStandardLabel = 'Standard';
  static const String emulsionPrintEnlargerLabel = 'Enlarger';
  static const String emulsionSpectralPrintLabel = 'Spectral';
  static const String enlargerCyanLabel = 'Cyan';
  static const String enlargerMagentaLabel = 'Magenta';
  static const String enlargerYellowLabel = 'Yellow';
  static const String enlargerPrintEvLabel = 'Print EV';
  static const String enlargerPreflashEvLabel = 'Preflash EV';
  static const String enlargerPreflashOffReadout = 'Off';
  static const String enlargerExhaustionLabel = 'Exhaustion';

  // Negative Scan
  static const String negativeScanSampleBorderLabel = 'Sample Border';
  static const String negativeScanSampleBorderTooltip =
      'Sample clear film border to set base mask';
  static const String negativeScanBaseRLabel = 'Base R';
  static const String negativeScanBaseGLabel = 'Base G';
  static const String negativeScanBaseBLabel = 'Base B';
  static const String negativeScanDensityOffsetLabel = 'Density Offset';
  static const String negativeScanMaxDensityLabel = 'Max Density';
  static const String negativeScanGammaLabel = 'Gamma';
  static const String negativeScanPrintEvLabel = 'Print EV';
  static const String negativeScanToeLabel = 'Paper Toe';
  static const String negativeScanShoulderLabel = 'Paper Shoulder';

  // RAW Sensor Calibration
  static const String rawSensorCalibrationHeader = 'SENSOR CALIBRATION';
  static const String rawHotPixelsLabel = 'Hot Pixels';
  static const String rawGreenBalanceLabel = 'Green Balance';
  static const String rawBlackLevelLabel = 'Black Level';

  // Freeform Tone Curves, Chroma by Luma, Chroma by Sat & Chroma Smooth
  static const String freeformCurveHeader = 'TONE CURVE';
  static const String curveChannelMasterLabel = 'Master';
  static const String curveChannelRedLabel = 'R';
  static const String curveChannelGreenLabel = 'G';
  static const String curveChannelBlueLabel = 'B';
  static const String curveResetLabel = 'Reset';
  static const String freeformCurveSemantics =
      'Tone Curve — tap to add control point, drag to shape, double-tap to reset';

  static const String chromaCurvesHeader = 'CHROMA CURVES';
  static const String chromaByLumaLabel = 'Chroma by Luma';
  static const String chromaBySatLabel = 'Chroma by Sat';
  static const String chromaSmoothLabel = 'Chroma Smooth';
  static const List<String> chromaByLumaBandLabels = <String>[
    'Black',
    'Deep',
    'Shadow',
    'Low',
    'Mid',
    'High',
    'Light',
    'White',
  ];
  static const List<String> chromaBySatBandLabels = <String>[
    'Gray',
    'Muted',
    'Soft',
    'Subtle',
    'Mid',
    'Rich',
    'Vivid',
    'Max',
  ];

  // Monitoring Overlays
  static const String monitoringHeader = 'MONITORING';
  static const String gamutCheckLabel = 'Gamut Check';
  static const String channelViewLabel = 'Channel View';
  static const String monitoringOffLabel = 'Off';
  static const String gamutSrgbLabel = 'sRGB';
  static const String gamutDisplayP3Label = 'Display P3';
  static const String gamutRec2020Label = 'Rec.2020';
  static const String gamutSpectralLabel = 'Spectral';
  static const String channelRedLabel = 'R';
  static const String channelGreenLabel = 'G';
  static const String channelBlueLabel = 'B';
  static const String channelLumaLabel = 'Luma';

  // Video Keyframe Easing
  static const String keyframeEaseRowLabel = 'Ease';
  static const String easingLinearLabel = 'Linear';
  static const String easingStepLabel = 'Step';
  static const String easingEaseInLabel = 'Ease In';
  static const String easingEaseOutLabel = 'Ease Out';
  static const String easingSmoothLabel = 'Smooth';

  // Export .cube & Archive Lossless DNG
  static const String exportCubeActionLabel = 'Export .cube';
  static const String exportCubeActionTooltip =
      'Export active recipe as 33³ .cube 3D LUT';
  static const String archiveLosslessDngLabel = 'Archive Lossless DNG';
  static const String archiveLosslessAlreadyCompressedSummary =
      'DNG negative is already losslessly compressed';
  static const String archiveLosslessNotApplicableSummary =
      'Lossless DNG archival is not applicable to this file';
  static const String archiveLosslessUnavailableSummary =
      'RAW negative file is unavailable for archival';
  static const String archiveLosslessSavedPrefix =
      'Archived lossless DNG · saved ';
  static const String archiveLosslessCompressedPrefix = 'Archived lossless DNG';
}

/// Exact physical parameter bounds mirroring the Rust `filmic_engine` SSOT.
abstract final class S79GradingBounds {
  // Optical Mist
  static const double minOpticalMistStrength = 0.0;
  static const double maxOpticalMistStrength = 2.0;
  static const double defaultOpticalMistActiveStrength = 0.35;
  static const double opticalMistActiveEpsilon = 1e-4;
  static const double minOpticalMistScale = 0.25;
  static const double maxOpticalMistScale = 4.0;
  static const double defaultOpticalMistScale = 1.0;
  static const double minOpticalMistWarmth = -1.0;
  static const double maxOpticalMistWarmth = 1.0;

  // Halation bounces
  static const int minHalationBounces = 1;
  static const int maxHalationBounces = 6;
  static const int defaultHalationBounces = 3;

  // Graduated ND
  static const double minGradNdStops = 0.0;
  static const double maxGradNdStops = 8.0;
  static const double gradNdActiveEpsilon = 1e-4;
  static const double minGradNdAngleDeg = -180.0;
  static const double maxGradNdAngleDeg = 180.0;
  static const double minGradNdSoftness = 0.0;
  static const double maxGradNdSoftness = 4.0;
  static const double defaultGradNdSoftness = 0.25;
  static const double defaultGradNdAnchor = 0.5;

  // Local Detail (Fast Local Laplacian)
  static const double llapMinDetail = -1.0;
  static const double llapMaxDetail = 2.0;
  static const double llapMinEdgeSigma = 0.05;
  static const double llapMaxEdgeSigma = 1.0;
  static const double llapDefaultEdgeSigma = 0.22;
  static const double llapMinToneShift = -1.0;
  static const double llapMaxToneShift = 1.0;

  // Custom Spectral Glass Filter
  static const double spectralMinNm = 380.0;
  static const double spectralMaxNm = 780.0;
  static const double spectralDefaultLoNm = 573.0;
  static const double spectralDefaultHiNm = 605.0;
  static const double spectralDefaultRollNm = 8.0;
  static const double spectralDefaultFloor = 0.10;
  static const double spectralDefaultActiveStrength = 0.85;

  // Print Enlarger (Spectral Emulsion Cascade)
  static const double enlargerMinFilterCc = 0.0;
  static const double enlargerMaxFilterCc = 2.0;
  static const double enlargerMinPrintEv = -4.0;
  static const double enlargerMaxPrintEv = 4.0;
  static const double enlargerMinPreflashEv = -16.0;
  static const double enlargerMaxPreflashEv = 0.0;
  static const double enlargerPreflashActiveMinEv = -15.5;
  static const double enlargerDefaultExhaustion = 0.22;

  // Negative Scan Calibration
  static const double negBaseMin = 0.05;
  static const double negBaseMax = 1.0;
  static const double negDefaultBaseR = 0.85;
  static const double negDefaultBaseG = 0.48;
  static const double negDefaultBaseB = 0.28;
  static const double negMinDensityOffset = 0.0;
  static const double negMaxDensityOffset = 2.0;
  static const double negMinDMax = 0.05;
  static const double negMaxDMax = 4.0;
  static const double negDefaultDMax = 1.10;
  static const double negMinGamma = 0.10;
  static const double negMaxGamma = 8.0;
  static const double negDefaultGamma = 1.65;
  static const double negMinPrintEv = -4.0;
  static const double negMaxPrintEv = 4.0;
  static const double negDefaultPrintExposure = 1.0;
  static const double negDefaultToe = 0.02;
  static const double negMaxShoulder = 2.0;
  static const double negDefaultShoulder = 0.12;

  // RAW Sensor Pre-Demosaic Calibration & Highlight Reconstruction
  static const double rawDefaultDpcThreshold = 0.10;
  static const double rawDefaultGicThreshold = 0.10;
  static const double rawMinBlackLevel = -0.25;
  static const double rawMaxBlackLevel = 0.25;
  static const double hlreconMinWhiteLevelScale = 0.50;
  static const double hlreconMaxWhiteLevelScale = 1.05;
  static const double hlreconMinDesatStrength = 0.0;
  static const double hlreconMaxDesatStrength = 2.0;
  static const double hlreconMinSoftness = 0.25;
  static const double hlreconMaxSoftness = 4.0;
  static const double hlreconDefaultUnit = 1.0;

  // Freeform Spline & Chroma Curves
  static const int maxSplinePoints = 16;
  static const int chromaCurveBandCount = 8;
  static const double chromaCurveMinMult = 0.0;
  static const double chromaCurveMaxMult = 2.0;
  static const double chromaCurveNeutralMult = 1.0;
  static const double guidedChromaSmoothStep = 0.05;

  // Cube LUT Export & Interactive LOD
  static const int exportCubeLutDimension = 33;
  static const int minCubeLutDimension = 2;
  static const int maxCubeLutDimension = 65;
  static const int scrubbingLodDivisor = 2;
}
