import 'package:flutter/widgets.dart';

/// Centralized widget keys for the stock-intensity slider, white-balance
/// eyedropper, 3-way color balance wheels, targeted OKLCH color editor,
/// local adjustment masks (`Magic`, `Sky`, `Skin`, `Linear`, `Radial`, `Luma`),
/// 1-tap `Auto Level` & `Draw Line`, non-destructive object removal (`Auto Dust`),
/// reference-photo look extraction, and selective copy/paste look sheet.
abstract final class GradingToolsKeys {
  static const Key stockIntensityDial = Key('filmic_stock_intensity_dial');
  static const Key wbEyedropperButton = Key('filmic_wb_eyedropper_button');
  static const Key colorSlicePickerButton = Key(
    'filmic_color_slice_picker_button',
  );
  static const Key hslRowColorPickerShortcut = Key(
    'filmic_hsl_row_color_picker_shortcut',
  );
  static const Key colorSliceHueRangeBar = Key(
    'filmic_color_slice_hue_range_bar',
  );
  static const Key colorSliceIsolateToggle = Key(
    'filmic_color_slice_isolate_toggle',
  );
  static const Key colorSliceClearButton = Key(
    'filmic_color_slice_clear_button',
  );
  static const Key colorSliceHueDial = Key('filmic_color_slice_hue_dial');
  static const Key colorSliceSatDial = Key('filmic_color_slice_sat_dial');
  static const Key colorSliceLumaDial = Key('filmic_color_slice_luma_dial');
  static const Key colorSliceSmoothnessDial = Key(
    'filmic_color_slice_smoothness_dial',
  );
  static const Key colorSliceUniformityDial = Key(
    'filmic_color_slice_uniformity_dial',
  );
  static Key colorSliceSwatch(int index) =>
      Key('filmic_color_slice_swatch_$index');
  static Key colorSliceDelete(int index) =>
      Key('filmic_color_slice_delete_$index');

  static const Key colorWheelsRoot = Key('filmic_color_balance_wheels');
  static const Key colorWheelShadows = Key('filmic_color_wheel_shadows');
  static const Key colorWheelMidtones = Key('filmic_color_wheel_midtones');
  static const Key colorWheelHighlights = Key('filmic_color_wheel_highlights');
  static const Key colorWheelShadowsTab = Key('filmic_color_wheel_tab_shadows');
  static const Key colorWheelMidtonesTab = Key(
    'filmic_color_wheel_tab_midtones',
  );
  static const Key colorWheelHighlightsTab = Key(
    'filmic_color_wheel_tab_highlights',
  );
  static const Key colorWheelShadowsLuma = Key(
    'filmic_color_wheel_luma_shadows',
  );
  static const Key colorWheelMidtonesLuma = Key(
    'filmic_color_wheel_luma_midtones',
  );
  static const Key colorWheelHighlightsLuma = Key(
    'filmic_color_wheel_luma_highlights',
  );
  static const Key colorWheelsResetButton = Key(
    'filmic_color_wheels_reset_button',
  );
  static const Key colorWheelExpandedOverlay = Key(
    'filmic_color_wheel_expanded_overlay',
  );
  static const Key colorWheelExpandedDisc = Key(
    'filmic_color_wheel_expanded_disc',
  );
  static const Key colorWheelExpandedLuma = Key(
    'filmic_color_wheel_expanded_luma',
  );

  static const Key localMasksSection = Key('filmic_local_masks_section');
  static Key localMaskAddKind(String kindName) =>
      Key('filmic_local_mask_add_$kindName');
  static Key localMaskLayerChip(int index) =>
      Key('filmic_local_mask_layer_$index');
  static Key localMaskLayerDelete(int index) =>
      Key('filmic_local_mask_delete_$index');
  static const Key localMaskOverlayToggle = Key(
    'filmic_local_mask_overlay_toggle',
  );
  static const Key localMaskInvertToggle = Key(
    'filmic_local_mask_invert_toggle',
  );
  static const Key localMaskEnabledToggle = Key(
    'filmic_local_mask_enabled_toggle',
  );
  static const Key localMaskResetDialsButton = Key(
    'filmic_local_mask_reset_dials',
  );
  static const Key localMaskCanvasEditButton = Key(
    'filmic_local_mask_canvas_edit',
  );
  static const Key localMaskClearSeedsButton = Key(
    'filmic_local_mask_clear_seeds',
  );
  static const Key localMaskExposureDial = Key(
    'filmic_local_mask_exposure_dial',
  );
  static const Key localMaskContrastDial = Key(
    'filmic_local_mask_contrast_dial',
  );
  static const Key localMaskHighlightsDial = Key(
    'filmic_local_mask_highlights_dial',
  );
  static const Key localMaskShadowsDial = Key('filmic_local_mask_shadows_dial');
  static const Key localMaskTempDial = Key('filmic_local_mask_temp_dial');
  static const Key localMaskTintDial = Key('filmic_local_mask_tint_dial');
  static const Key localMaskSaturationDial = Key(
    'filmic_local_mask_saturation_dial',
  );
  static const Key localMaskClarityDial = Key('filmic_local_mask_clarity_dial');
  static const Key localMaskDehazeDial = Key('filmic_local_mask_dehaze_dial');
  static const Key localMaskFeatherDial = Key('filmic_local_mask_feather_dial');
  static const Key localMaskSelectivityDial = Key(
    'filmic_local_mask_selectivity_dial',
  );
  static const Key localMaskOpacityDial = Key('filmic_local_mask_opacity_dial');
  static const Key localMaskLumaMinDial = Key(
    'filmic_local_mask_luma_min_dial',
  );
  static const Key localMaskLumaMaxDial = Key(
    'filmic_local_mask_luma_max_dial',
  );

  static const Key magicSeedPolarityPositive = Key(
    'filmic_magic_seed_polarity_positive',
  );
  static const Key magicSeedPolarityNegative = Key(
    'filmic_magic_seed_polarity_negative',
  );

  static const Key autoLevelButton = Key('filmic_optics_auto_level_button');
  static const Key autoLevelStatusReadout = Key(
    'filmic_optics_auto_level_status',
  );
  static const Key drawHorizonLineButton = Key(
    'filmic_optics_draw_horizon_line_button',
  );
  static const Key autoDustButton = Key('filmic_spot_heal_auto_dust_button');
  static const Key autoDustStatusReadout = Key(
    'filmic_spot_heal_auto_dust_status',
  );

  static const Key spotHealToggleButton = Key('filmic_spot_heal_toggle_button');
  static const Key spotHealModeHeal = Key('filmic_spot_heal_mode_heal');
  static const Key spotHealModeClone = Key('filmic_spot_heal_mode_clone');
  static const Key spotHealSizeDial = Key('filmic_spot_heal_size_dial');
  static const Key spotHealFeatherDial = Key('filmic_spot_heal_feather_dial');
  static const Key spotHealUndoButton = Key('filmic_spot_heal_undo_button');
  static const Key spotHealClearButton = Key('filmic_spot_heal_clear_button');
  static const Key spotHealCountReadout = Key('filmic_spot_heal_count_readout');

  static const Key canvasToolOverlay = Key('filmic_canvas_tool_overlay');
  static const Key canvasToolExitBar = Key('filmic_canvas_tool_exit_bar');
  static const Key canvasToolDoneButton = Key('filmic_canvas_tool_done_button');
  static const Key canvasToolLoupe = Key('filmic_canvas_tool_loupe');

  static const Key matchPhotoLookButton = Key('filmic_match_photo_look_button');
  static const Key matchPairLutButton = Key('filmic_match_pair_lut_button');
  static const Key matchLookApplyRecipeButton = Key(
    'filmic_match_look_apply_recipe',
  );
  static const Key matchLookApplyLutButton = Key('filmic_match_look_apply_lut');
  static const Key matchLookDismissButton = Key('filmic_match_look_dismiss');

  static const Key selectivePasteDialog = Key('filmic_selective_paste_dialog');
  static const Key selectivePasteConfirmButton = Key(
    'filmic_selective_paste_confirm',
  );

  static const Key filterStackPanel = Key('film_lab_filter_stack_panel');
  static const Key filterStackSaveButton = Key('filter_stack_save_button');
  static const Key filterStackClearButton = Key('filter_stack_clear_button');
  static Key filterRailIcon(String kindName) => Key('filter_rail_$kindName');
  static Key filterRow(String kindName) => Key('filter_row_$kindName');
  static Key filterToggleButton(String kindName) =>
      Key('filter_toggle_$kindName');
  static Key filterBlendModeButton(String kindName) =>
      Key('filter_blend_$kindName');
  static Key filterRemoveButton(String kindName) =>
      Key('filter_remove_$kindName');
  static Key darkroomQuickFilter(String spec) =>
      Key('darkroom_quick_filter_$spec');
  static const Key viewfinderActiveModifiersCluster = Key(
    'viewfinder_active_modifiers_cluster',
  );
  static const Key colorAutoWbButton = Key('color_auto_wb_button');
  static const Key toneAutoButton = Key('tone_auto_button');
  static const Key rawAutoDenoiseButton = Key('raw_auto_denoise_button');
}

/// Centralized plain-English UI strings for the grading tools.
abstract final class GradingToolsStrings {
  static const String stockStrengthLabel = 'Strength';
  static const String stockStrengthSemantics = 'Film Stock Strength';

  static const String wbEyedropperTooltip = 'Pick neutral white balance';
  static const String wbEyedropperShortLabel = 'Pick';

  static const String targetedColorHeader = 'POINT COLOR';
  static const String pickColorTooltip = 'Pick a color directly from the photo';
  static const String deleteColorSliceTooltip = 'Remove color point';
  static const String showRangeTooltip =
      'Desaturate colors outside the selected range';
  static const String sliceHueLabel = 'Hue';
  static const String sliceSaturationLabel = 'Saturation';
  static const String sliceLightnessLabel = 'Lightness';
  static const String sliceSmoothnessLabel = 'Range';
  static const String sliceUniformityLabel = 'Uniformity';

  static const String colorBalanceWheelsHeader = 'COLOR BALANCE WHEELS';
  static const String wheelShadowsLabel = 'Shadows';
  static const String wheelMidtonesLabel = 'Midtones';
  static const String wheelHighlightsLabel = 'Highlights';
  static const String wheelResetLabel = 'Reset';
  static const String wheelDoubleTapHint = 'Double-tap wheel to reset';
  static const String wheelNeutralLabel = 'Neutral';

  static const String localMasksHeader = 'LOCAL MASKS';
  static const String showMaskLabel = 'Mask';
  static const String showMaskTooltip = 'Preview selected mask overlay';
  static const String invertMaskLabel = 'Invert';
  static const String layerEnabledOnLabel = 'On';
  static const String layerEnabledOffLabel = 'Off';
  static const String resetLayerLabel = 'Reset';
  static const String editOnPhotoLabel = 'Place';
  static const String editingOnPhotoLabel = 'Done';
  static const String clearSeedsLabel = 'Reset Pins';
  static const String maskSelectivityLabel = 'Edge Tightness';
  static const String maskFeatherLabel = 'Feather';
  static const String maskOpacityLabel = 'Opacity';
  static const String maskLumaMinLabel = 'Luma Low';
  static const String maskLumaMaxLabel = 'Luma High';
  static const String localExposureLabel = 'Exposure';
  static const String localContrastLabel = 'Contrast';
  static const String localHighlightsLabel = 'Highlights';
  static const String localShadowsLabel = 'Shadows';
  static const String localTempLabel = 'Warmth';
  static const String localTintLabel = 'Tint';
  static const String localSaturationLabel = 'Saturation';
  static const String localClarityLabel = 'Clarity';
  static const String localDehazeLabel = 'Dehaze';
  static const String magicSeedIncludeLabel = 'Add';
  static const String magicSeedSubtractLabel = 'Sub';
  static const String emptyMagicSeedsHint = 'Tap subject to select.';

  static const String autoLevelLabel = 'Auto Level';
  static const String autoLevelAlreadyLevelStatus = 'Already level';
  static const String autoLevelTooltip =
      'Automatically straighten horizon and converging verticals';
  static const String drawHorizonLineLabel = 'Draw Line';
  static const String drawHorizonLineActiveLabel = 'Done Line';
  static const String drawHorizonLineTooltip =
      'Drag along any horizon or vertical wall to level';
  static const String autoDustLabel = 'Auto Dust';
  static const String autoDustNoneFoundStatus = 'Clean · 0 spots';
  static const String autoDustTooltip =
      'Detect and heal sensor dust spots in smooth areas';

  static const String objectRemovalHeader = 'OBJECT REMOVAL';
  static const String retouchOnPhotoLabel = 'Retouch';
  static const String retouchActiveLabel = 'Done';
  static const String modeHealLabel = 'Heal';
  static const String modeCloneLabel = 'Clone';
  static const String brushSizeLabel = 'Size';
  static const String brushFeatherLabel = 'Feather';
  static const String undoSpotLabel = 'Undo';
  static const String clearSpotsLabel = 'Clear';
  static const String spotsNonDestructiveNote =
      'Applied before grain · RAW untouched';

  static const String bannerWbPrompt = 'Tap neutral gray or white';
  static const String bannerColorSlicePrompt = 'Tap color to target';
  static const String bannerSpotHealPrompt =
      'Brush spot · drag ring for source';
  static const String bannerMagicMaskPrompt = 'Tap subject';
  static const String bannerLinearMaskPrompt = 'Drag handles';
  static const String bannerRadialMaskPrompt = 'Drag center or rim';
  static const String bannerHorizonLinePrompt = 'Drag along horizon or edge';
  static const String bannerDoneLabel = 'Done';

  static const String matchPhotoLookLabel = 'Match Look';
  static const String matchPhotoLookTooltip =
      'Extract an editable look & 3D LUT from any photo';
  static const String matchPairLutLabel = 'Before / After';
  static const String matchPairLutTooltip =
      'Fit a 33³ .cube 3D LUT from an unedited + edited photo pair';
  static const String applyExtractedRecipeLabel = 'Apply Recipe';
  static const String applyExtractedLutLabel = 'Apply 3D LUT';
  static const String dismissLabel = 'Dismiss';
  static const String pickBeforePhotoHint = 'Pick unedited (Before) photo…';
  static const String pickAfterPhotoHint = 'Pick edited (After) photo…';

  static const String selectivePasteTitle = 'Paste Look';
  static const String selectivePasteAction = 'Paste Selected';
  static const String copyCategoryFilmStockAndColor =
      'Stock, Tone, Color & Wheels';
  static const String copyCategoryFiltersAndEffects =
      'Filters & Darkroom Stack';
  static const String copyCategoryExposureAndWb = 'Exposure & White Balance';
  static const String copyCategoryDenoiseAndSharpening =
      'Denoise, Detail & Lens';
  static const String copyCategoryPointColor = 'Point Color';
  static const String copyCategoryGeometryAndCrop = 'Geometry & Crop';
  static const String copyCategoryLocalMasks = 'Local Adjustment Masks';
  static const String copyCategorySpotHeals = 'Object Removal Spots';
  static const String filterStackHeader = 'FILTERS';
  static const String filterStackSaveTooltip = 'Save Filter Stack';
  static const String filterStackResetTooltip = 'Clear unlocked filters';
  static const String filterStackStrippedReadout = 'Stripped · 0%';
  static const String filterStackBypassPrefix = 'Bypass ';
  static const String filterStackEnablePrefix = 'Enable ';
  static const String filterStackRemovePrefix = 'Remove ';
  static const String filterStackOptionsPrefix = 'Options for ';
  static const String filterStackRollLockedTooltip =
      'Locked until loaded film roll is rewound';
  static const String autoToneTooltip = 'Auto exposure & tone (editable)';
  static const String autoWbTooltip = 'Auto white balance (editable)';
  static const String autoDenoiseTooltip = 'Auto noise reduction (editable)';
  static const String saveChoiceRecipeTitle = 'Film Recipe';
  static const String saveChoiceRecipeSubtitle = 'Base stock + active filters';
  static const String saveChoiceStackTitle = 'Filter Stack';
  static const String saveChoiceStackSubtitle =
      'Reusable filters only (keeps any stock)';
  static const String includePointColorLabel = 'Include Point Color';
  static const String saveDialogNameHint = 'Name';
  static const String saveDialogConfirmAction = 'Save';
  static const String darkroomQuickFilterNoGrainSpec = 'grain:strip';
  static const String darkroomQuickFilterNoGrainLabel = 'No Grain';
  static const String darkroomQuickFilterMistSpec = 'mist:0.25';
  static const String darkroomQuickFilterMistLabel = 'Mist';
  static const String darkroomQuickFilterPushOneSpec = 'push:+1.0';
  static const String darkroomQuickFilterPushOneLabel = 'Push +1';
  static const String darkroomQuickFilterBorder35mmSpec = 'border:35mm';
  static const String darkroomQuickFilterBorder35mmLabel = 'Frame';
  static const String matchedPairLookDefaultTitle = 'Matched Pair Look';
}

/// Numeric bounds mirrored from Rust `recipe/grading_extensions.rs` and `recipe/local_layers.rs`.
abstract final class GradingToolsBounds {
  static const double minStockIntensity = 0.0;
  static const double maxStockIntensity = 1.0;
  static const double defaultStockIntensity = 1.0;
  static const double stockIntensityStep = 0.01;

  static const int maxTargetedColorSlices = 6;
  static const double defaultSliceSmoothnessDeg = 28.0;
  static const double minSliceSmoothnessDeg = 6.0;
  static const double maxSliceSmoothnessDeg = 90.0;
  static const double minSliceHueShiftDeg = -60.0;
  static const double maxSliceHueShiftDeg = 60.0;
  static const double maxThreeWayLuma = 0.35;

  static const int maxLocalAdjustmentLayers = 6;
  static const int maxMagicMaskSeeds = 12;
  static const double maxLocalExposureEv = 2.5;
  static const double minLocalDehaze = -0.5;
  static const double maxLocalDehaze = 1.0;
  static const double minLocalFeather = 0.02;
  static const double defaultLocalFeather = 0.35;
  static const double minLocalSelectivity = 0.05;
  static const double defaultLocalSelectivity = 0.50;

  static const int maxSpotHealStrokes = 48;
  static const int defaultMaxAutoDustSpots = 16;
  static const double minSpotRadius = 0.004;
  static const double maxSpotRadius = 0.22;
  static const double defaultSpotRadius = 0.032;
  static const double defaultSpotFeather = 0.35;
  static const double defaultSampleRadiusNorm = 0.008;
}
