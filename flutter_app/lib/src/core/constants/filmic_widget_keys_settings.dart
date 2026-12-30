/// Canonical Camera Settings, Calibration Bench, Auto-Exposure, and Storage widget keys.
library;

import 'package:flutter/foundation.dart';

abstract final class FilmicSettingsKeys {
  static const Key benchPipelineRaw = Key('bench_pipeline_raw');
  static const Key benchPipelineSrgb = Key('bench_pipeline_srgb');
  static const Key captureModeSingle = Key('capture_mode_single');
  static const Key diagnosticsDismissLastCaptureError = Key(
    'diagnostics_dismiss_last_capture_error',
  );
  static const Key diagnosticsLastCaptureErrorRow = Key(
    'diagnostics_last_capture_error_row',
  );
  static const Key gpsTaggingOff = Key('gps_tagging_off');
  static const Key gpsTaggingOn = Key('gps_tagging_on');
  static const Key gpsOpenSystemSettingsButton = Key(
    'gps_open_system_settings_button',
  );
  static const Key outputResolutionMaxSensor = Key(
    'output_resolution_max_sensor',
  );
  static const Key photoDeliveryFormatJpeg = Key('photo_delivery_format_jpeg');
  static const Key photoDeliveryFormatWebp = Key('photo_delivery_format_webp');
  static const Key photoDeliveryFormatJxl = Key('photo_delivery_format_jxl');
  static const Key photoFrameFieldCaption = Key('photo_frame_field_caption');
  static const Key photoFrameFieldExif = Key('photo_frame_field_exif');
  static const Key photoFrameFieldFilmSim = Key('photo_frame_field_film_sim');
  static const Key photoQualityArchival95 = Key('photo_quality_archival_95');
  static const Key photoQualityBalanced88 = Key('photo_quality_balanced_88');
  static const Key photoQualityCompact80 = Key('photo_quality_compact_80');
  static const Key settingsAwbMeteringRow = Key('settings_awb_metering_row');
  static const Key settingsClearTempCacheButton = Key(
    'settings_clear_temp_cache_button',
  );
  static const Key settingsFilmRoll24 = Key('settings_film_roll_24');
  static const Key settingsFilmRoll36 = Key('settings_film_roll_36');
  static const Key settingsFilmRollOff = Key('settings_film_roll_off');
  static const Key settingsLogVideoOff = Key('settings_log_video_off');
  static const Key settingsPeakingColorOff = Key('settings_peaking_color_off');
  static const Key settingsPhotoDeliveryFormatRow = Key(
    'settings_photo_delivery_format_row',
  );
  static const Key settingsPhotoQualityRow = Key('settings_photo_quality_row');
  static const Key settingsPruneAllRawsButton = Key(
    'settings_prune_all_raws_button',
  );
  static const Key settingsRawStorageRow = Key('settings_raw_storage_row');
  static const Key settingsRewindRollButton = Key(
    'settings_rewind_roll_button',
  );
  static const Key settingsRollNoPeekingOff = Key(
    'settings_roll_no_peeking_off',
  );
  static const Key settingsRollNoPeekingOn = Key('settings_roll_no_peeking_on');
  static const Key settingsSaveRawDngToLibraryOff = Key(
    'settings_save_raw_dng_to_library_off',
  );
  static const Key settingsSaveRawDngToLibraryOn = Key(
    'settings_save_raw_dng_to_library_on',
  );
  static const Key settingsSaveRawDngToLibraryToggle = Key(
    'settings_save_raw_dng_to_library_toggle',
  );
  static const Key settingsStorageDevelopedRollRow = Key(
    'settings_storage_developed_roll_row',
  );
  static const Key settingsStorageRawNegativesRow = Key(
    'settings_storage_raw_negatives_row',
  );
  static const Key settingsStorageSection = Key('settings_storage_section');
  static const Key settingsStorageTempCacheRow = Key(
    'settings_storage_temp_cache_row',
  );
  static const Key settingsStorageTotalRow = Key('settings_storage_total_row');
  static const Key settingsStorageVideoClipsRow = Key(
    'settings_storage_video_clips_row',
  );
  static const Key toggleLogRecordingButton = Key(
    'toggle_log_recording_button',
  );
  static const Key settingsWebAutoDownloadToggle = Key(
    'settings_web_auto_download_toggle',
  );
  static const Key settingsWebAutoDownloadOff = Key(
    'settings_web_auto_download_off',
  );
  static const Key settingsWebAutoDownloadOn = Key(
    'settings_web_auto_download_on',
  );
  static const Key settingsAutoMacroToggle = Key('settings_auto_macro_toggle');
  static const Key settingsAutoMacroOff = Key('settings_auto_macro_off');
  static const Key settingsAutoMacroOn = Key('settings_auto_macro_on');

  // Parameterized Settings & Calibration Bench key builders.
  static Key aeMaxIso(String presetName) => Key('ae_max_iso_$presetName');
  static Key aeMaxShutter(String presetName) =>
      Key('ae_max_shutter_$presetName');
  static Key aeMinIso(String presetName) => Key('ae_min_iso_$presetName');
  static Key aeMinShutter(String presetName) =>
      Key('ae_min_shutter_$presetName');
  static Key afTrackingMode(String modeName) =>
      Key('af_tracking_mode_$modeName');
  static Key benchScene(String sceneName) => Key('bench_scene_$sceneName');
  static Key captureFormat(String modeName) => Key('capture_format_$modeName');
  static Key feedSource(String modeName) => Key('feed_source_$modeName');
  static Key outputResolution(String resName) =>
      Key('output_resolution_$resName');
  static Key photoFramePreset(String presetName) =>
      Key('photo_frame_preset_$presetName');
  static const Key photoFramePreviewCarousel = Key(
    'photo_frame_preview_carousel',
  );
  static const Key photoFramePreviewButton = Key('photo_frame_preview_button');
  static const Key photoFrameSwipeSheet = Key('photo_frame_swipe_sheet');
  static const Key photoFrameSwipePageView = Key('photo_frame_swipe_page_view');
  static const Key photoFrameSheetDoneButton = Key(
    'photo_frame_sheet_done_button',
  );
  static const Key photoFrameSheetFieldFilmSim = Key(
    'photo_frame_sheet_field_film_sim',
  );
  static const Key photoFrameSheetFieldExif = Key(
    'photo_frame_sheet_field_exif',
  );
  static const Key photoFrameSheetFieldCaption = Key(
    'photo_frame_sheet_field_caption',
  );
  static Key photoFrameSheetDot(String presetName) =>
      Key('photo_frame_sheet_dot_$presetName');
  static Key photoFrameSheetCard(String presetName) =>
      Key('photo_frame_sheet_card_$presetName');
  static const Key settingsInfoSheet = Key('settings_info_sheet');
  static const Key settingsInfoSheetCloseButton = Key(
    'settings_info_sheet_close_button',
  );
  static const Key settingsInfoPhotoFormat = Key('settings_info_photo_format');
  static const Key settingsInfoPhotoQuality = Key(
    'settings_info_photo_quality',
  );
  static const Key settingsInfoCaptureMode = Key('settings_info_capture_mode');
  static const Key settingsInfoSaveRaw = Key('settings_info_save_raw');
  static Key settingsAfAssist(String modeName) =>
      Key('settings_af_assist_$modeName');
  static Key settingsAwbAlgo(String algoName) =>
      Key('settings_awb_algo_$algoName');
  static Key settingsFramingView(String modeName) =>
      Key('settings_framing_view_$modeName');
  static Key settingsGridMode(String gridName) =>
      Key('settings_grid_mode_$gridName');
  static Key settingsOnOff(String keyPrefix, {required bool isOn}) =>
      Key('${keyPrefix}_${isOn ? 'on' : 'off'}');
  static const Key noCameraImportPhotoButton = Key(
    'no_camera_import_photo_button',
  );
  static const Key noCameraOpenDarkroomButton = Key(
    'no_camera_open_darkroom_button',
  );
  static const Key scopesToggleFalseColorButton = Key(
    'scopes_toggle_false_color_button',
  );
  static const Key settingsCornerHistogramRow = Key(
    'settings_corner_histogram_row',
  );
  static const Key settingsCornerHistogramOff = Key(
    'settings_corner_histogram_off',
  );
  static const Key settingsCornerHistogramOn = Key(
    'settings_corner_histogram_on',
  );
  static Key settingsPeakingColor(String colorName) =>
      Key('settings_peaking_color_$colorName');
  static const Key settingsShareMetadataPolicyRow = Key(
    'settings_share_metadata_policy_row',
  );
  static Key settingsShareMetadataPolicy(String policyName) =>
      Key('settings_share_metadata_policy_$policyName');
  static const Key settingsHapticsRow = Key('settings_haptics_row');
  static const Key settingsHapticsOff = Key('settings_haptics_off');
  static const Key settingsHapticsOn = Key('settings_haptics_on');
  static const Key settingsKeyboardShortcutsButton = Key(
    'settings_keyboard_shortcuts_button',
  );
  static const Key settingsOpenSourceLicensesButton = Key(
    'settings_open_source_licenses_button',
  );
  static const Key settingsPrivacyPolicyButton = Key(
    'settings_privacy_policy_button',
  );
  static const Key settingsSupportButton = Key('settings_support_button');
  static Key tabletShutterPlacement(String placementName) =>
      Key('tablet_shutter_placement_$placementName');
}
