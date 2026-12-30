/// Canonical Film Lab, Stocks & Recipes, Chemistry, Optics & RAW widget keys.
library;

import 'package:flutter/widgets.dart';

import 'string_constants.dart';

abstract final class FilmicFilmLabKeys {
  static const Key filmLabActiveFrameBadge = Key(
    StringConstants.filmLabActiveFrameBadgeKey,
  );
  static const Key activeStockExplanationText = Key(
    'active_stock_explanation_text',
  );
  static const Key chemistryDialBleachBypass = Key(
    'chemistry_dial_bleach_bypass',
  );
  static const Key chemistryDialEdgeAcutance = Key(
    'chemistry_dial_edge_acutance',
  );
  static const Key clearCustomCubeLutButton = Key(
    'clear_custom_cube_lut_button',
  );
  static const Key closeFilmLabHistoryButton = Key(
    'close_film_lab_history_button',
  );
  static const Key colorAwbModeAuto = Key('color_awb_mode_auto');
  static const Key colorAwbModeManual = Key('color_awb_mode_manual');
  static const Key colorDialTemperature = Key('color_dial_temperature');
  static const Key cancelSaveRecipeButton = Key('cancel_save_recipe_button');
  static const Key colorDialTint = Key('color_dial_tint');
  static const ValueKey<String> cubeLutEditorClosed = ValueKey<String>(
    'cube_lut_editor_closed',
  );
  static const ValueKey<String> saveRecipeShelfOpen = ValueKey<String>(
    'save_recipe_shelf_open',
  );
  static const ValueKey<String> importRecipeShelfOpen = ValueKey<String>(
    'import_recipe_shelf_open',
  );
  static const ValueKey<String> emulsionsCatalogView = ValueKey<String>(
    'emulsions_catalog_view',
  );
  static const Key filmLabHistoryButton = Key('film_lab_history_button');
  static const Key filmLabHistoryPanel = Key('film_lab_history_panel');
  static const Key filmLabInteractiveViewer = Key(
    'film_lab_interactive_viewer',
  );
  static const Key filmLabLoupeGestureDetector = Key(
    'film_lab_loupe_gesture_detector',
  );
  static const Key filmLabOverlaySheet = Key('film_lab_overlay_sheet');
  static const Key filmLabScrollMoreCue = Key('film_lab_scroll_more_cue');
  static const Key filmLabPerspectiveGridOverlay = Key(
    'film_lab_perspective_grid_overlay',
  );
  static const Key filmLabPhotoDoneButton = Key('film_lab_photo_done_button');
  static const Key filmLabPhotoGradingCanvas = Key(
    'film_lab_photo_grading_canvas',
  );
  static const Key filmLabPhotoRevertButton = Key(
    'film_lab_photo_revert_button',
  );
  static const Key filmLabRedoButton = Key('film_lab_redo_button');
  static const Key filmLabSaveNewRenderButton = Key(
    'film_lab_save_new_render_button',
  );
  static const Key filmLabSheetDragHandle = Key('film_lab_sheet_drag_handle');
  static const Key filmLabStockBanner = Key('film_lab_stock_banner');
  static const Key filmLabTabletSplitLayout = Key(
    'film_lab_tablet_split_layout',
  );
  static const Key filmLabTabletopLayout = Key('film_lab_tabletop_layout');
  static const Key filmLabBookLayout = Key('film_lab_book_layout');
  static const Key filmLabTitle = Key('film_lab_title');
  static const Key filmLabToggleSplitButton = Key(
    'film_lab_toggle_split_button',
  );
  static const Key filmLabSplitBaselinePill = Key(
    'film_lab_split_baseline_pill',
  );
  static const Key filmLabUndoButton = Key('film_lab_undo_button');
  static const Key applyStashedCameraLookChip = Key(
    'film_lab_apply_stashed_camera_look_chip',
  );
  static const Key filmicIoStatusBanner = Key('filmic_io_status_banner');
  static const Key hslBandHueDial = Key('hsl_band_hue_dial');
  static const Key importPhotoXmpButton = Key('import_photo_xmp_button');
  static const Key openRecipeFileButton = Key('open_recipe_file_button');
  static const Key negativeScanOffChip = Key('negative_scan_off_chip');
  static const Key negativeScanOnChip = Key('negative_scan_on_chip');
  static const Key opticDialAnamorphicStreak = Key(
    'optic_dial_anamorphic_streak',
  );
  static const Key opticDialChromaNr = Key('optic_dial_chroma_nr');
  static const Key opticDialClarity = Key('optic_dial_clarity');
  static const Key opticDialCropZoom = Key('optic_dial_crop_zoom');
  static const Key opticDialDefringe = Key('optic_dial_defringe');
  static const Key opticDialDehaze = Key('optic_dial_dehaze');
  static const Key opticDialDiffusion = Key('optic_dial_diffusion');
  static const Key opticDialDistortionK1 = Key('optic_dial_distortion_k1');
  static const Key opticDialDistortionK2 = Key('optic_dial_distortion_k2');
  static const Key opticDialGrainAmount = Key('optic_dial_grain_amount');
  static const Key opticDialGrainRoughness = Key('optic_dial_grain_roughness');
  static const Key opticDialHalation = Key('optic_dial_halation');
  static const Key opticDialHdrHeadroom = Key('optic_dial_hdr_headroom');
  static const Key opticDialHorizonRoll = Key('optic_dial_horizon_roll');
  static const Key opticDialInfraredIntensity = Key(
    'optic_dial_infrared_intensity',
  );
  static const Key opticDialIrisGhosts = Key('optic_dial_iris_ghosts');
  static const Key opticDialKeystonePitch = Key('optic_dial_keystone_pitch');
  static const Key opticDialKeystoneYaw = Key('optic_dial_keystone_yaw');
  static const Key opticDialLumaNr = Key('optic_dial_luma_nr');
  static const Key opticDialMoire = Key('optic_dial_moire');
  static const Key opticDialSharpening = Key('optic_dial_sharpening');
  static const Key opticDialSpectralDispersion = Key(
    'optic_dial_spectral_dispersion',
  );
  static const Key opticDialVignette = Key('optic_dial_vignette');
  static const Key opticsResetPerspectiveButton = Key(
    'optics_reset_perspective_button',
  );
  static const Key pasteFilmicRecipeButton = Key('paste_filmic_recipe_button');
  static const Key rawDialCaptureDetail = Key('raw_dial_capture_detail');
  static const Key recipeDescriptionInput = Key('recipe_description_input');
  static const Key recipeNameInput = Key('recipe_name_input');
  static const Key resetRecipeButton = Key('reset_recipe_button');
  static const Key saveFilmicRecipeButton = Key('save_filmic_recipe_button');
  static const Key saveRecipeDialog = Key('save_recipe_dialog');
  static const Key stocksExportCubeLutButton = Key(
    'stocks_export_cube_lut_button',
  );
  static const Key stocksPresetActionBar = Key('stocks_preset_action_bar');
  static const Key stocksQuickImportButton = Key('stocks_quick_import_button');
  static const Key stocksQuickSavePresetButton = Key(
    'stocks_quick_save_preset_button',
  );
  static const Key stocksQuickSharePresetButton = Key(
    'stocks_quick_share_preset_button',
  );
  static const Key toneDialContrast = Key('tone_dial_contrast');
  static const Key toneDialExposure = Key('tone_dial_exposure');
  static const Key toneCurveInteractiveCanvas = Key(
    'tone_curve_interactive_canvas',
  );
  static const Key toneCurveMasterTargetButton = Key(
    'tone_curve_master_target_button',
  );
  static const Key toneDialHighlights = Key('tone_dial_highlights');
  static const Key toneDialPivot = Key('tone_dial_pivot');
  static const Key toneDialShadows = Key('tone_dial_shadows');
  static const Key videoFrameScrubber = Key('video_frame_scrubber');
  static const Key videoFrameScrubberReadout = Key(
    'video_frame_scrubber_readout',
  );
  static const Key videoFrameScrubberPrevButton = Key(
    'video_frame_scrubber_prev_button',
  );
  static const Key videoFrameScrubberNextButton = Key(
    'video_frame_scrubber_next_button',
  );
  static const Key videoTimelineScrubRuler = Key('video_timeline_scrub_ruler');
  static const Key videoGradeKeyframeToggleButton = Key(
    'video_grade_keyframe_toggle_button',
  );
  static const Key videoMotionSpeedToggleButton = Key(
    'video_motion_speed_toggle_button',
  );
  static const Key videoMotionSpeedStrip = Key('video_motion_speed_strip');
  static const Key videoSpeedModeTab = Key('video_speed_mode_tab');
  static const Key videoZoomModeTab = Key('video_zoom_mode_tab');
  static const Key videoReframeGestureStage = Key(
    'video_reframe_gesture_stage',
  );
  static const Key videoReframeResetButton = Key('video_reframe_reset_button');
  static const Key videoCropZoomSlider = Key('video_crop_zoom_slider');
  static Key videoSpeedPresetButton(String presetName) =>
      Key('video_speed_preset_$presetName');
  static const Key videoLogAndMotionHeader = Key('video_log_and_motion_header');
  static const Key videoLogShutterReadout = Key('video_log_shutter_readout');
  static const Key videoStepMotionGrainButton = Key(
    'video_step_motion_grain_button',
  );

  // Parameterized Film Lab, Stocks & Recipes, Chemistry, Optics & RAW key builders.
  static Key apertureBlades(String bladeName) =>
      Key('aperture_blades_$bladeName');
  static Key bleachBypassChip(String modeLabel) =>
      Key('bleach_bypass_chip_$modeLabel');
  static Key chemicalTonerChip(String tonerName) =>
      Key('chemical_toner_chip_$tonerName');
  static Key crossProcessChip(String modeLabel) =>
      Key('cross_process_chip_$modeLabel');
  static Key deleteSavedFilmic(String fileName) =>
      Key('delete_saved_filmic_$fileName');
  static Key desqueezePill(String factorName) =>
      Key('desqueeze_pill_$factorName');
  static Key filmFormatGauge(String optionName) =>
      Key('film_format_gauge_$optionName');
  static Key filmLabHistoryItem(int index) =>
      Key('film_lab_history_item_$index');
  static Key filmLabSection(String sectionCode) =>
      Key('film_lab_section_$sectionCode');
  static PageStorageKey<String> filmLabSectionScroll(String viewCode) =>
      PageStorageKey<String>('film_lab_section_scroll_$viewCode');
  static ValueKey<String> filmLabSectionBody({
    required String sectionCode,
    required bool showHistoryPanel,
  }) => ValueKey<String>('${sectionCode}_$showHistoryPanel');
  static Key filmStockCard(String slug) => Key('film_stock_card_$slug');
  static Key filmStockExplanation(String slug) =>
      Key('film_stock_explanation_$slug');
  static Key flareTint(String tintName) => Key('flare_tint_$tintName');
  static Key framingAspectPill(String aspectName) =>
      Key('framing_aspect_pill_$aspectName');
  static Key hslBandActiveDot(String bandName) =>
      Key('hsl_band_active_dot_$bandName');
  static Key hslBandSwatch(String bandName) =>
      Key('${StringConstants.hslBandSwatchKeyPrefix}$bandName');
  static Key irModePill(String modeName) => Key('ir_mode_pill_$modeName');
  static Key loadSavedFilmic(String fileName) =>
      Key('load_saved_filmic_$fileName');
  static Key pushPullChip(String stopName) => Key('push_pull_chip_$stopName');
  static Key rawGamut(String code) => Key('raw_gamut_$code');
  static Key rawProfile(String code) => Key('raw_profile_$code');
  static Key rawTonemap(String code) => Key('raw_tonemap_$code');
  static Key shareSavedFilmic(String fileName) =>
      Key('share_saved_filmic_$fileName');
  static Key solarizationModeChip(String modeLabel) =>
      Key('solarization_mode_chip_$modeLabel');
  static Key lensCorrectionPill(String modeName) =>
      Key('lens_correction_pill_$modeName');
  static const Key filmLabSavedLutShelf = Key('film_lab_saved_lut_shelf');
  static const Key filmLabCustomLutMixDial = Key(
    'film_lab_custom_lut_mix_dial',
  );
  static Key savedCubeLutChip(String id) => Key('saved_cube_lut_chip_$id');
  static Key deleteSavedCubeLutButton(String id) =>
      Key('delete_saved_cube_lut_$id');
  static const Key filmLabRevertToSavedItem = Key(
    'film_lab_revert_to_saved_item',
  );
  static const Key filmLabResetToNeutralItem = Key(
    'film_lab_reset_to_neutral_item',
  );
  static const Key filmLabResetStockDefaultsItem = Key(
    'film_lab_reset_stock_defaults_item',
  );
  static const Key filmLabExitEditSheet = Key('film_lab_exit_edit_sheet');
  static const Key filmLabExitSaveCopyButton = Key(
    'film_lab_exit_save_copy_button',
  );
  static const Key filmLabExitOverwriteButton = Key(
    'film_lab_exit_overwrite_button',
  );
  static const Key filmLabExitDiscardButton = Key(
    'film_lab_exit_discard_button',
  );
  static const Key filmLabExitKeepEditingButton = Key(
    'film_lab_exit_keep_editing_button',
  );
  static const Key filmLabMonoContrastFilterStrip = Key(
    'film_lab_mono_contrast_filter_strip',
  );
  static Key filmLabMonoFilterChip(String filterName) =>
      Key('film_lab_mono_filter_chip_$filterName');
  static Key opticsPhotoFramePill(String name) =>
      Key('optics_photo_frame_$name');
  static const Key opticsFrameInfoFilmSimPill = Key(
    'optics_frame_info_film_sim',
  );
  static const Key opticsFrameInfoExifPill = Key('optics_frame_info_exif');
  static const Key opticsFrameInfoCaptionPill = Key(
    'optics_frame_info_caption',
  );
  static const Key videoTrimStartButton = Key('video_trim_start_button');
  static const Key videoTrimEndButton = Key('video_trim_end_button');
  static Key savedPresetColorSwatch(String hex) =>
      Key('saved_preset_color_swatch_$hex');
  static const Key rawHighlightReconstructSection = Key(
    'raw_highlight_reconstruct_section',
  );
  static Key rawHighlightReconstructModePill(String modeName) =>
      Key('raw_highlight_reconstruct_mode_$modeName');
  static const Key rawHighlightReconstructWhiteScaleDial = Key(
    'raw_highlight_reconstruct_white_scale_dial',
  );
  static const Key rawHighlightReconstructDesatDial = Key(
    'raw_highlight_reconstruct_desat_dial',
  );
  static const Key rawHighlightReconstructSoftnessDial = Key(
    'raw_highlight_reconstruct_softness_dial',
  );
  static Key dialReadoutTapTarget(String label) =>
      Key('dial_readout_tap_target_$label');
  static Key dialReadoutTextField(String label) =>
      Key('dial_readout_text_field_$label');
}
