/// Canonical Viewfinder, Manual Dials, Scopes, and Shortcuts widget keys.
library;

import 'package:flutter/foundation.dart';

import 'string_constants.dart';

abstract final class FilmicViewfinderKeys {
  static const Key proHudFrameBadge = Key(StringConstants.proHudFrameBadgeKey);
  static const Key apertureIrisIcon = Key('aperture_iris_icon');
  static const Key assistCycleFlashMode = Key('assist_cycle_flash_mode');
  static const Key assistOpenSettingsButton = Key(
    'assist_open_settings_button',
  );
  static const Key assistTogglePeaking = Key('assist_toggle_peaking');
  static const Key assistToggleScopesHud = Key('assist_toggle_scopes_hud');
  static const Key assistToggleZebra = Key('assist_toggle_zebra');
  static const Key captureFormatBadgeReturnIcon = Key(
    'capture_format_badge_return_icon',
  );
  static const Key captureFormatSheet = Key('capture_format_sheet');
  static const Key captureModeToggleButton = Key('capture_mode_toggle_button');
  static const Key cycleSelfTimerButton = Key('cycle_self_timer_button');
  static const Key deckPanelAspectPicker = Key('deck_panel_aspect_picker');
  static const Key deckPanelCameraTools = Key('deck_panel_camera_tools');
  static const Key deckPanelFormatMenu = Key('deck_panel_format_menu');
  static const Key deckPanelGrabber = Key('deck_panel_grabber');
  static const Key deckPanelLiveScopes = Key('deck_panel_live_scopes');
  static const Key deckPanelManualDials = Key('deck_panel_manual_dials');
  static const Key dialStepDownButton = Key('dial_step_down_button');
  static const Key dialStepUpButton = Key('dial_step_up_button');
  static const Key emptyRollImportPhotoButton = Key(
    'empty_roll_import_photo_button',
  );
  static const Key exposurePillChevronClose = Key(
    'exposure_pill_chevron_close',
  );
  static const Key exposurePillChevronOpen = Key('exposure_pill_chevron_open');
  static const Key filmAdvanceLever = Key('film_advance_lever');
  static const Key filmLabActiveScrubOverlay = Key(
    'film_lab_active_scrub_overlay',
  );
  static const Key focusExposureHudGestureArea = Key(
    'focus_exposure_hud_gesture_area',
  );
  static const Key focusExposureHudOverlay = Key('focus_exposure_hud_overlay');
  static const Key focusLoupeMagnifiedTransform = Key(
    'focus_loupe_magnified_transform',
  );
  static const Key formatMenuJpegDng = Key('format_menu_jpeg_dng');
  static const Key formatMenuJpegOnly = Key('format_menu_jpeg_only');
  static const Key formatMenuLogVideo = Key('format_menu_log_video');
  static const Key formatMenuMaxResolution = Key('format_menu_max_resolution');
  static const Key formatMenuModeHdr3x = Key('format_menu_mode_hdr3x');
  static const Key formatMenuModeMulti2x = Key('format_menu_mode_multi2x');
  static const Key formatMenuModeSingle = Key('format_menu_mode_single');
  static const Key formatMenuModeStack4x = Key('format_menu_mode_stack4x');
  static const Key formatMenuModeVideo = Key('format_menu_mode_video');
  static const Key infraredFilterGlassStrip = Key(
    'infrared_filter_glass_strip',
  );
  static const Key liveCameraOpenSettingsHint = Key(
    'live_camera_open_settings_hint',
  );
  static const Key liveCameraOpenSystemSettingsButton = Key(
    'live_camera_open_system_settings_button',
  );
  static const Key liveCameraRetryButton = Key('live_camera_retry_button');
  static const Key monoContrastFilterStrip = Key('mono_contrast_filter_strip');
  static const Key multiExposureAutoEvButton = Key(
    'multi_exposure_auto_ev_button',
  );
  static const Key multiExposureBlendModeButton = Key(
    'multi_exposure_blend_mode_button',
  );
  static const Key multiExposureCancelButton = Key(
    'multi_exposure_cancel_button',
  );
  static const Key multiExposureGhostToggleButton = Key(
    'multi_exposure_ghost_toggle_button',
  );
  static const Key proToolActiveTally = Key('pro_tool_active_tally');
  static const Key proToolsHudBar = Key('pro_tools_hud_bar');
  static const Key quickFilmStockStrip = Key('quick_film_stock_strip');
  static const Key quickVideoRecordButton = Key('quick_video_record_button');
  static const Key quickVideoRecordButtonBody = Key(
    'quick_video_record_button_body',
  );
  static const Key quickVideoRecordButtonGlyph = Key(
    'quick_video_record_button_glyph',
  );
  static const Key resetExposureBiasBadgeButton = Key(
    'reset_exposure_bias_badge_button',
  );
  static const Key rewindFilmRollButton = Key('rewind_film_roll_button');
  static const Key rollCapacityDenominatorLabel = Key(
    'roll_capacity_denominator_label',
  );
  static const Key rollRemainingCounterDrum = Key(
    'roll_remaining_counter_drum',
  );
  static const Key rollThumbnailRestoringIndicator = Key(
    'roll_thumbnail_restoring_indicator',
  );
  static const Key rotaryDialGestureArea = Key('rotary_dial_gesture_area');
  static const Key scopesLockWhiteBalanceButton = Key(
    'scopes_lock_white_balance_button',
  );
  static const Key shortcutsOverlayCloseButton = Key(
    'shortcuts_overlay_close_button',
  );
  static const Key speedKeyGestureLayer = Key('speed_key_gesture_layer');
  static const Key speedKeyHudBadge = Key('speed_key_hud_badge');
  static const Key speedKeyHudFineBadge = Key('speed_key_hud_fine_badge');
  static const Key speedKeyHudKeyCap = Key('speed_key_hud_key_cap');
  static const Key speedKeyHudReadout = Key('speed_key_hud_readout');
  static const Key shutterFlyingCaptureCard = Key(
    'shutter_flying_capture_card',
  );
  static const Key shutterReleaseButton = Key('shutter_release_button');
  static const Key shutterVideoStopSquare = Key('shutter_video_stop_square');
  static const Key stillSnapshotWhileRecordingButton = Key(
    'still_snapshot_while_recording_button',
  );
  static const Key toggleAutoExposureButton = Key(
    'toggle_auto_exposure_button',
  );
  static const Key toggleFocusLoupeMagnificationButton = Key(
    'toggle_focus_loupe_magnification_button',
  );
  static const Key toggleLogFlatViewButton = Key('toggle_log_flat_view_button');
  static const Key toggleManualDialsButton = Key('toggle_manual_dials_button');
  static const Key viewfinderTabletopLayout = Key('viewfinder_tabletop_layout');
  static const Key viewfinderTabletopUpperPane = Key(
    'viewfinder_tabletop_upper_pane',
  );
  static const Key viewfinderTabletopLowerPane = Key(
    'viewfinder_tabletop_lower_pane',
  );
  static const Key viewfinderBookLayout = Key('viewfinder_book_layout');
  static const Key viewfinderBookLeftPane = Key('viewfinder_book_left_pane');
  static const Key viewfinderBookRightPane = Key('viewfinder_book_right_pane');
  static const Key toggleViewfinderToolsButton = Key(
    'toggle_viewfinder_tools_button',
  );
  static const Key toolsMenuCloseIcon = Key('tools_menu_close_icon');
  static const Key topActiveDriveModeIndicator = Key(
    'top_active_drive_mode_indicator',
  );
  static const Key topAspectPickerStrip = Key('top_aspect_picker_strip');
  static const Key topAspectSelectorButton = Key('top_aspect_selector_button');
  static const Key topExposureReadoutText = Key('top_exposure_readout_text');
  static const Key topFlashModeBadge = Key('top_flash_mode_badge');
  static const Key topFlipCameraButton = Key('top_flip_camera_button');
  static const Key topSelfTimerBadge = Key('top_self_timer_badge');
  static const Key unlockAeAfBadgeButton = Key('unlock_ae_af_badge_button');
  static const Key videoRecArmingBadge = Key('video_rec_arming_badge');
  static const Key videoRecDroppedFramesBadge = Key(
    'video_rec_dropped_frames_badge',
  );
  static const Key videoRecElapsedBadge = Key('video_rec_elapsed_badge');
  static const Key videoRecFailedBadge = Key('video_rec_failed_badge');
  static const Key videoRecFinalizingBadge = Key('video_rec_finalizing_badge');
  static const Key videoRecordingHudBar = Key('video_recording_hud_bar');
  static const Key videoRedShutterIndicator = Key(
    'video_red_shutter_indicator',
  );
  static const Key viewfinderAeAfLockBadge = Key('viewfinder_ae_af_lock_badge');

  /// `RotatedBox` that keeps a live image world-registered inside a rotated
  /// stage (see `ViewfinderCanvas.imageQuarterTurns`).
  static const Key viewfinderImageOrientationBox = Key(
    'viewfinder_image_orientation_box',
  );
  static const Key viewfinderAspectRatioFrame = Key(
    'viewfinder_aspect_ratio_frame',
  );
  static const Key viewfinderBelowFrameChrome = Key(
    'viewfinder_below_frame_chrome',
  );
  static const Key viewfinderCaptureErrorBanner = Key(
    'viewfinder_capture_error_banner',
  );
  static const Key viewfinderDismissPanelsScrim = Key(
    'viewfinder_dismiss_panels_scrim',
  );
  static const Key viewfinderDismissRewindPromptButton = Key(
    'viewfinder_dismiss_rewind_prompt_button',
  );
  static const Key viewfinderEvBiasBadgeRotation = Key(
    'viewfinder_ev_bias_badge_rotation',
  );
  static const Key viewfinderEvBiasLabel = Key('viewfinder_ev_bias_label');
  static const Key viewfinderFilmLabCounterRotation = Key(
    'viewfinder_film_lab_counter_rotation',
  );
  static const Key viewfinderFlipCameraCounterRotation = Key(
    'viewfinder_flip_camera_counter_rotation',
  );
  static const Key viewfinderStillSnapshotCounterRotation = Key(
    'viewfinder_still_snapshot_counter_rotation',
  );
  static const Key viewfinderFlutterTexture = Key('viewfinder_flutter_texture');
  static const Key viewfinderFocusLoupeOverlay = Key(
    'viewfinder_focus_loupe_overlay',
  );
  static const Key viewfinderFloatingHudDragHandle = Key(
    'viewfinder_floating_hud_drag_handle',
  );
  static const Key viewfinderFocusReticle = Key('viewfinder_focus_reticle');
  static const Key viewfinderFocusReticleRotation = Key(
    'viewfinder_focus_reticle_rotation',
  );
  static const Key viewfinderGpuCanvas = Key('viewfinder_gpu_canvas');
  static const Key viewfinderHardwareKeyListener = Key(
    'viewfinder_hardware_key_listener',
  );
  static const Key viewfinderLensCropTween = Key('viewfinder_lens_crop_tween');
  static const Key viewfinderLogMonitoringBadge = Key(
    'viewfinder_log_monitoring_badge',
  );
  static const Key viewfinderOrientationCounterRotation = Key(
    'viewfinder_orientation_counter_rotation',
  );
  static const Key viewfinderOuterBrightnessSwipeRegion = Key(
    'viewfinder_outer_brightness_swipe_region',
  );
  static const Key viewfinderPhoneLandscapeShutterDock = Key(
    'viewfinder_phone_landscape_shutter_dock',
  );
  static const Key viewfinderCornerMiniHistogram = Key(
    'viewfinder_corner_mini_histogram',
  );
  static const Key viewfinderPlateEmptyRoll = Key('viewfinder_plate_emptyRoll');
  static const ValueKey<String> viewfinderQuickFilmStockStrip =
      ValueKey<String>('viewfinder_quick_film_stock_strip');
  static const Key viewfinderRangefinderTopPlateBand = Key(
    'viewfinder_rangefinder_top_plate_band',
  );
  static const Key viewfinderRangefinderTopPlateEngravingMode = Key(
    'viewfinder_rangefinder_top_plate_engraving_mode',
  );
  static const Key viewfinderRangefinderTopPlateHistToggle = Key(
    'viewfinder_rangefinder_top_plate_hist_toggle',
  );
  static const Key viewfinderRangefinderTopPlateHistogramMode = Key(
    'viewfinder_rangefinder_top_plate_histogram_mode',
  );
  static const Key viewfinderRewindAndLoadRollButton = Key(
    'viewfinder_rewind_and_load_roll_button',
  );
  static const Key viewfinderRewindRollPromptBanner = Key(
    'viewfinder_rewind_roll_prompt_banner',
  );
  static const Key viewfinderRollCounterRotation = Key(
    'viewfinder_roll_counter_rotation',
  );
  static const Key viewfinderRollThumbCounterRotation = Key(
    'viewfinder_roll_thumb_counter_rotation',
  );
  static const Key viewfinderSelfieMirrorFlip = Key(
    'viewfinder_selfie_mirror_flip',
  );
  static const Key viewfinderSettingToast = Key('viewfinder_setting_toast');
  static const Key viewfinderShakeHintBadge = Key(
    'viewfinder_shake_hint_badge',
  );
  static const Key viewfinderStockBanner = Key('viewfinder_stock_banner');
  static const Key viewfinderTabletControlDeck = Key(
    'viewfinder_tablet_control_deck',
  );
  static const Key viewfinderTabletSideShutterDock = Key(
    'viewfinder_tablet_side_shutter_dock',
  );
  static const Key viewfinderTabletSideZoomDock = Key(
    'viewfinder_tablet_side_zoom_dock',
  );
  static const Key viewfinderTextureCropTween = Key(
    'viewfinder_texture_crop_tween',
  );
  static const Key viewfinderTextureSelfieMirrorFlip = Key(
    'viewfinder_texture_selfie_mirror_flip',
  );
  static const Key viewfinderTrackedSubjectBadge = Key(
    'viewfinder_tracked_subject_badge',
  );
  static const Key viewfinderTrackedSubjectBadgeRotation = Key(
    'viewfinder_tracked_subject_badge_rotation',
  );
  static const Key viewfinderTrackedSubjectBox = Key(
    'viewfinder_tracked_subject_box',
  );
  static const Key workspaceNavDarkroom = Key('workspace_nav_darkroom');
  static const Key workspaceNavFilmLab = Key('workspace_nav_filmLab');
  static const Key workspaceNavViewfinder = Key('workspace_nav_viewfinder');
  static const Key zoneFocusDofBadge = Key('zone_focus_dof_badge');

  // Parameterized Viewfinder, Dials & Scopes key builders.
  static Key dialOverrideDot(String dialName) =>
      Key('dial_override_dot_$dialName');
  static Key dialTab(String dialName) => Key('dial_tab_$dialName');
  static Key dialsMaxIsoChip(String presetName) =>
      Key('dials_max_iso_chip_$presetName');
  static Key dialsMinShutterChip(String presetName) =>
      Key('dials_min_shutter_chip_$presetName');
  static Key irModeChip(String modeName) => Key('ir_mode_chip_$modeName');
  static Key lensPill(String focalLabel) => Key('lens_pill_$focalLabel');
  static Key lensPillOpticalCropDetail(String focalLabel) =>
      Key('lens_pill_optical_crop_detail_$focalLabel');
  static Key lensPillRotation(String focalLabel) =>
      Key('lens_pill_rotation_$focalLabel');
  static Key monoFilterChip(String filterName) =>
      Key('mono_filter_chip_$filterName');
  static Key quickSavedFilmic(String fileName) =>
      Key('quick_saved_filmic_$fileName');
  static Key quickStock(String slug) => Key('quick_stock_$slug');
  static Key scopeModePill(String modeName) => Key('scope_mode_pill_$modeName');
  static Key topAspectOption(String presetName) =>
      Key('top_aspect_option_$presetName');
  static Key viewfinderPlate(String kindName) =>
      Key('viewfinder_plate_$kindName');
  static const Key proVideoFpsChip = Key('pro_video_fps_chip');
  static const Key proVideoShutterAngleChip = Key(
    'pro_video_shutter_angle_chip',
  );
  static const Key proVideoStabilizationChip = Key(
    'pro_video_stabilization_chip',
  );
  static const Key proAudioInputModeChip = Key('pro_audio_input_mode_chip');
  static const Key proAudioVuMeter = Key('pro_audio_vu_meter');
}
