/// User-facing copy for the live camera plates, Calibration Bench, and roll.
library;

export 'qr_and_exposure_constants.dart';
export 'string_constants_darkroom.dart';
export 'string_constants_film_lab.dart';

abstract final class StringConstants {
  // Viewfinder plates.
  static const String plateConnectingTitle = 'Starting camera…';
  static const String plateNoCameraTitle = 'No camera connected';
  static const String plateCameraAccessOffTitle = 'Camera access is off';
  static const String cameraPermissionDeniedDetail =
      'Allow camera access in Settings.';
  static const String plateOpenSettingsLabel = 'Open Settings';
  static const String plateWaitingForFrameTitle = 'Loading';
  static const String plateEmptyRollTitle = 'No photos yet';
  static const String plateRestoringRollTitle = 'Restoring roll…';
  static const String plateEmptyRollDetail = 'Captured photos appear here.';
  static const String plateRetryLabel = 'Retry';
  static const String plateBenchHint = 'Switch to Calibration Bench';

  // Live camera failure reasons.
  static const String liveCameraStartFailed = 'Camera failed to start.';
  static const String liveCameraStreamEnded = 'Camera stream ended.';
  static const String liveCameraNotStreaming =
      'Camera offline — connect camera or use Bench.';
  static const String webCameraRequiresSecureContextReason =
      'Camera requires HTTPS or localhost.';
  static const String webGpuViewfinderUnavailableReason =
      'WebGPU unavailable in this browser.';
  static const String noLiveFrameForAwb = 'No live frame for AWB.';

  // Settings → Calibration Bench.
  static const String settingsCameraSourceSection = 'CAMERA SOURCE';
  static const String settingsBenchSceneLabel = 'Bench Scene';
  static const String settingsLiveStatusLabel = 'Camera';

  /// A/B curtain label for the ungraded (pre-recipe) side of the split.
  static const String splitCompareUngradedLabel = 'Before';
  static const String liveStatusUnavailable = 'Not connected';

  // Persistent roll.
  static const String rollSaveFailed =
      'was developed but could not be saved to the roll:';
  static const String rollFinishedRewindFirst =
      'Film roll finished — rewind roll before shooting';

  // S2 Output resolution selector.
  static const String settingsOutputResolutionLabel = 'Resolution';
  static const String outputResolutionNativeCode = 'Native';
  static const String outputResolutionNativeLabel = 'Full Sensor';
  static const String outputResolutionMp24Code = '24 MP';
  static const String outputResolutionMp24Label = '24 Megapixels';
  static const String outputResolutionMp16Code = '16 MP';
  static const String outputResolutionMp16Label = '16 Megapixels';
  static const String outputResolutionMp12Code = '12 MP';
  static const String outputResolutionMp12Label = '12 Megapixels';

  // S3 Lens routing, framing view mode, and Darkroom full negative.
  static const String defaultMainCameraId = '0';
  static const String framingModeCropLabel = 'Crop View';
  static const String framingModeLinesLabel = 'Frame Lines';

  // S8 Focus action telemetry.
  static const String focusLockedSummaryPrefix = 'AF Lock · ';

  // Settings section headers and labels.
  static const String settingsTitle = 'Settings';
  static const String cameraNavLabel = 'Camera';
  static const String backToCameraLabel = 'Back to Camera';
  static const String settingsCaptureFramingSection = 'CAPTURE & FRAMING';
  static const String settingsFormatLabel = 'RAW Capture';
  static const String settingsFramingGridLabel = 'Framing Grid';
  static const String settingsGpsTaggingLabel = 'GPS Tagging';
  static const String settingsGpsStatusLabel = 'GPS Status';
  static const String settingsGpsOffLabel = 'Off';
  static const String settingsGpsOnLabel = 'On';
  static const String settingsLogVideoLabel = 'Video Range';
  static const String settingsLogVideoOffLabel = 'SDR';
  static const String settingsHlgLogLabel = '10-Bit HLG';
  static const String settingsTenBitPrefix = '10-Bit ';
  static const String hlg10SourceCode = 'HLG10';
  static const String settingsAfTrackingLabel = 'AF Tracking';
  static const String afTrackingOffLabel = 'Off';
  static const String afTrackingFaceLabel = 'Face';
  static const String afTrackingObjectLabel = 'Object';
  static const String afTrackingFaceAndObjectLabel = 'Face + Object';
  static const String pinchZoomContinuousCode = 'Continuous';
  static const String pinchZoomContinuousLabel = 'Continuous Zoom';
  static const String pinchZoomStopsCode = 'Lens Stops';
  static const String pinchZoomStopsLabel = 'Discrete Lens Stops';
  static const String settingsTabletShutterLabel = 'Tablet Shutter';
  static const String settingsCornerHistogramLabel = 'Corner Histogram';

  // Desktop shortcuts overlay.
  static const String shortcutsOverlayTitle = 'Shortcuts';
  static const String shortcutsNavSection = 'WORKSPACES';
  static const String shortcutsCaptureSection = 'CAPTURE';
  static const String shortcutsRecipeSection = 'FILM LAB & DARKROOM';
  static const String shortcutsDialsSection = 'CONTROLS & SCOPES';
  static const String shortcutsSpeedKeysSection =
      'SPEED KEYS (HOLD + DRAG / SCROLL)';
  static const String shortcutsSpeedKeysRow1Key = '1–4';
  static const String shortcutsSpeedKeysRow1Label =
      'Exposure · Contrast · Temp · Tint';
  static const String shortcutsSpeedKeysRow2Key = 'Q W E R';
  static const String shortcutsSpeedKeysRow2Label =
      'Highlights · Shadows · Toe · Shoulder';
  static const String shortcutsSpeedKeysRow3Key = 'A S D F';
  static const String shortcutsSpeedKeysRow3Label =
      'Saturation · Clarity · Dehaze · Grain';
  static const String shortcutsSpeedKeysFineKey = 'Shift + Drag';
  static const String shortcutsSpeedKeysFineLabel = 'Fine Adjust';
  static const String shortcutsSpeedKeysResetKey = 'Hold + 0 / Bksp';
  static const String shortcutsSpeedKeysResetLabel = 'Reset Key';
  static const String speedKeyFineModeBadge = '0.1×';
  static const String speedKeyGesturePrompt = 'Drag / Scroll';
  static const String speedKeyResetHistoryPrefix = 'Reset ';
  static const String speedKeyToeLabel = 'Toe';
  static const String speedKeyShoulderLabel = 'Shoulder';
  static const String speedKeyGrainLabel = 'Grain';
  static const String speedKeyZeroEvReadout = '±0.00 EV';
  static const String speedKeyZeroSignedReadout = '0.00';
  static const String shortcutsPausedNotice =
      'Shortcuts pause during text entry';
  static const String shortcutsDismissLabel = 'Close';
  static const String shortcutsCornerHistogramKey = 'Shift + H';
  static const String shortcutsCornerHistogramLabel = 'Corner Histogram';

  // Darkroom workspace copy.
  static const String darkroomImportPhotoLabel = 'Import Photo';
  static const String darkroomLoupe100PercentBadge = '1:1 100%';

  // Lab/Darkroom/Settings UI audit (F1–F6, S1–S2, D1–D5).
  static const String hslMultiplierSuffix = '×';
  static const String percentSuffix = '%';
  static const String degreesSuffix = '°';
  static const String positiveSignPrefix = '+';
  static const String hslBandSwatchKeyPrefix = 'hsl_band_swatch_';
  static const String splitToneShadowHueLabel = 'Shadow Hue';
  static const String splitToneShadowSaturationLabel = 'Shadow Tint';
  static const String splitToneHighlightHueLabel = 'Highlight Hue';
  static const String splitToneHighlightSaturationLabel = 'Highlight Tint';
  static const String splitToneBalanceLabel = 'Balance';
  static const String settingsMonitoringSection = 'MONITORING';
  static const String settingsCaptureModeLabel = 'Capture Mode';
  static const String settingsCaptureModeSingleLabel = 'Single';
  static const String settingsPeakingColorLabel = 'Peaking';
  static const String settingsPeakingSensitivityLabel = 'Sensitivity';
  static const String darkroomShareVideoFailed = 'Could not share this video.';
  static const String darkroomSharePhotoFailed = 'Could not share this photo.';
  static const String darkroomShareRecipeFailed =
      'Could not share this preset.';

  // Viewfinder UI audit (V4–V7).
  /// Separator between fragments of one readout (`M · 1/125 · ISO 400`).
  static const String readoutSeparator = ' · ';
  static const String videoHudLogLabel = 'LOG';
  static const String videoHudFlatLabel = 'FLAT';
  static const String videoHudLutMonitoringLabel = 'LUT';

  // Edit History & Undo/Redo stack copy.
  static const String editHistoryInitialLabel = 'Original';

  // S22.4 Optical vs. digital sensor crop micro-badges & S22.5 Rangefinder top plate.
  static const String lensOpticalBadgePrefix = 'OPT ';
  static const String rangefinderTopPlateDrPrefix = 'DR ';
  static const String rangefinderTopPlateStopsSuffix = ' EV';
  static const String lensEngravingCropSeparator = ' · ';
  static const String lensEngravingCropSuffix = ' CROP';
  static const List<String> anselAdamsZoneScaleLabels = <String>[
    'I',
    'II',
    'III',
    'IV',
    'V',
    'VI',
    'VII',
    'VIII',
    'IX',
    'X',
  ];

  // ───────────────────────────────────────────────────────────────────────────
  // Viewfinder, Dials, Film Lab & Darkroom Centralized UI Strings & Tooltips
  // ───────────────────────────────────────────────────────────────────────────

  // Exposure, Focus & Telemetry modes (`pro_tools_hud.dart`, `top_telemetry_plate.dart`, `manual_dials_strip.dart`).
  static const String modeAutoExposureShort = 'AE';
  static const String modeManualExposureShort = 'M';
  static const String modeAutoFocusShort = 'AF';
  static const String modeAutoWhiteBalanceShort = 'AWB';
  static const String isoPrefix = 'ISO ';

  // Pro Tools HUD chips (`pro_tools_hud.dart`).
  static const String proToolScopesLabel = 'Scopes';
  static const String proToolRawLabel = 'RAW';
  static const String proToolSrgbLabel = 'sRGB';
  static const String proToolSettingsLabel = 'Settings';

  // Custom Stock & Filter Strips (`viewfinder_filter_strips.dart`).

  // Multi-Exposure & Video Recording HUDs (`multi_exposure_hud_bar.dart`, `video_recording_hud_bar.dart`).
  static const String multiExposureHideGhostTooltip = 'Hide Ghost';
  static const String multiExposureShowGhostTooltip = 'Show Ghost';
  static const String multiExposureCancelTooltip = 'Cancel Multi-Exposure';
  static const String videoHudRecPrefix = 'REC ';
  static const String videoHudDropPrefix = 'DROP ';
  static const String videoHudArmingLabel = 'Arming…';
  static const String videoHudSavingLabel = 'Saving…';
  static const String videoHudErrorPrefix = 'REC ERR: ';

  // Shutter Deck, Focus HUD & Rotary Dials (`shutter_deck_buttons.dart`, `focus_exposure_hud_overlay.dart`, `shutter_snap_overlay.dart`, `shutter_release_assembly.dart`, `rotary_dial_wheel.dart`).
  static const String shutterStopVideoTooltip = 'Stop Video Recording';
  static const String shutterRecordVideoTooltip = 'Record Video';
  static const String shutterSwitchToRearCameraTooltip =
      'Switch to Rear Camera';
  static const String shutterSwitchToSelfieCameraTooltip =
      'Switch to Selfie Camera';
  static const String shutterOpenFilmLabTooltip = 'Open Film Lab';
  static const String shutterReleaseSemanticsLabel = 'Shutter Release';
  static const String focusHudAeAfUnlockTooltip = 'Tap to Unlock AE/AF';
  static const String focusHudEvResetPrefix =
      'Tap to Reset Exposure Compensation (';
  static const String focusHudEvResetSuffix = ')';

  /// Formats the EV reset badge accessibility/tooltip label for a stock's `homeEv`.
  static String formatFocusHudEvResetTooltip(String formattedHomeEv) =>
      '$focusHudEvResetPrefix$formattedHomeEv$focusHudEvResetSuffix';
  static const String focusHudPeakSuffix = ' PEAK';
  static const String focusHudAfLockedPrefix = 'AF Locked · ';
  static const String focusHudAfScanningPrefix = 'AF Scanning · ';
  static const String focusHudAfFailedPrefix = 'AF Failed · ';
  static const String focusHudAfLockedSemantics = 'AF Locked';
  static const String focusHudAfScanningSemantics = 'AF Scanning';
  static const String focusHudAfFailedSemantics = 'AF Failed';
  static const String focusHudAeSpotMeterSemantics = 'AE Spot Meter';
  static const String floatingHudDragHandleTooltip =
      'Drag to Move Controls (Double-Tap to Reset)';
  static const String rotaryStepPrefix = 'Step ';
  static const String rotaryStepDownSuffix = ' Down';
  static const String rotaryStepUpSuffix = ' Up';

  // Darkroom More Menu, Composite Bar & Film Roll Contact Sheet (`darkroom_more_menu.dart`, `darkroom_composite_bar.dart`, `film_roll_contact_sheet.dart`).
  static const String darkroomMoreRecipeLinkLabel = 'Share or Paste Preset';
  static const String filmRoll24ExpLabel = '24 Exp';
  static const String filmRoll36ExpLabel = '36 Exp';
  static const String filmRollNoPeekingLabel = 'No Peeking';
  static const String filmRollRewindLabel = 'Rewind';

  // Film Lab Recipe Shelves & Library (`film_recipe_shelves.dart`, `film_recipe_import_and_saved_rows.dart`).
  static const String savePresetLabel = 'Save Preset';
  static const String filmLabTitle = 'Film Lab';

  // Film Lab Grain & Optics (`grain_and_optics_panel.dart`, `grain_and_optics_subsections.dart`).
  static const String opticsCropStopsLabel = 'Crop';
  static const String opticsResetFullSensorLabel = '1×';

  // Film Lab Tone Curves & Emulsion Chemistry (`tone_curves_panel.dart`, `emulsion_chemistry_panel.dart`).

  // Film Lab RAW Sensor & Color Pipeline (`raw_sensor_panel.dart`).
  static const String rawTonemapLabel = 'Tonemap';
  static const String rawGamutLabel = 'Gamut';

  // Auto-Exposure Guardrails & Photo Frame Settings (`diagnostics_workspace.dart`, `darkroom_workspace.dart`, `manual_dials_strip.dart`).
  static const String settingsAutoExposureSection = 'AUTO EXPOSURE';
  static const String settingsMaxIsoLabel = 'Max ISO';
  static const String settingsMinIsoLabel = 'Min ISO';
  static const String settingsMinShutterLabel = 'Min Shutter';
  static const String settingsMaxShutterLabel = 'Max Shutter';
  static const String dialGuardrailMaxPrefix = 'MAX';
  static const String dialGuardrailMinPrefix = 'MIN';
  static const String dialIsoLimitPrefix = '≤';
  static const String dialShutterLimitPrefix = '≥';
  static const String settingsPhotoFrameLabel = 'Frame';
  static const String settingsFrameFieldsLabel = 'Frame Info';
  static const String frameFieldFilmSimLabel = 'Film Sim';
  static const String frameFieldExposureLabel = 'EXIF';
  static const String frameFieldCaptionLabel = 'Roll / Date';
  static const String proHudFrameBadgeKey = 'pro_hud_frame_badge';
  static const String filmLabActiveFrameBadgeKey =
      'film_lab_active_frame_badge';
  static const String photoFrameShortOff = 'OFF';
  static const String photoFrameShortGallery = 'GAL';
  static const String photoFrameShortObsidian = 'OBS';
  static const String photoFrameShortInstant = 'INST';
  static const String photoFrameShortRebate35mm = '35MM';
  static const String photoFrameBadgeTooltip = 'Cycle Frame (Long-press: Off)';

  // Top-bar Capture Format & Drive Mode sheet (`capture_format_menu.dart`).
  static const String formatMenuSinglePhotoLabel = 'Single Photo';
  static const String formatMenuDoubleExposureLabel = 'Double Exposure';
  static const String formatMenuHdrBracketLabel = 'HDR Bracket';
  static const String formatMenuLowLightStackLabel = 'Low-Light Stack';
  static const String formatMenuCinemaVideoLabel = 'Cinema Video';
  static const String formatMenuMaxResolutionLabel = 'Max Resolution';
  static const String formatMenuLogVideoLabel = '10-Bit Log Video';
  static const String formatBadgeMenuTooltip =
      'Photo Format & Capture Mode (Tap or Hold)';
  static const String formatBadgeVideoMenuTooltip = 'Video Format & Settings';
  static const String formatBadgeReturnTooltip =
      'Tap: Return to Single Photo · Hold: Format & Mode Menu';

  // Analog Film Roll Mode in Settings & Darkroom (`diagnostics_workspace.dart`, `darkroom_more_menu.dart`).
  static const String settingsFilmRollSection = 'FILM ROLL MODE';
  static const String settingsFilmRollLabel = 'Film Roll';
  static const String settingsFilmRollOffLabel = 'Off';
  static const String settingsFilmRollStatusLabel = 'Loaded Roll';

  // Hardware Flash & AF-Assist Light (`pro_tools_hud.dart`, `top_telemetry_plate.dart`, `diagnostics_exposure_and_frame_rows.dart`).
  static const String settingsAfAssistLabel = 'AF-Assist Light';
  static const String flashOffCode = 'FLS';
  static const String flashAutoCode = 'FLS A';
  static const String flashOnCode = 'FLS ON';
  static const String flashTorchCode = 'TORCH';
  static const String flashOffLabel = 'Off';
  static const String flashAutoLabel = 'Auto';
  static const String flashOnLabel = 'On';
  static const String flashTorchLabel = 'Torch';
  static const String flashHudOffBadge = 'FLS · OFF';
  static const String flashHudAutoBadge = 'FLS · A';
  static const String flashHudOnBadge = 'FLS · ON';
  static const String flashHudTorchBadge = 'TORCH';
  static const String flashTopAutoBadge = 'A';
  static const String flashTopOnBadge = 'ON';
  static const String flashTopTorchBadge = 'TORCH';
  static const String flashTopCompactTorchBadge = 'T';
  static const String flashCycleTooltip =
      'Cycle Flash Mode (Off / Auto / On / Torch)';
  static const String flashTopBadgeTooltip =
      'Cycle Flash Mode (Long-press: Off)';
  static const String afAssistOffCode = 'AF LED';
  static const String afAssist20PercentCode = 'AF Low';
  static const String afAssistOffLabel = 'Off';
  static const String afAssist20PercentLabel = 'Low';

  // S36 Darkroom Trash Bin, 1-Tap Soft Delete & Floating Quick Undo.
  static const String darkroomTrashEmptyStateMessage = 'Trash is empty';
  static const String shortcutsQuickUndoLabel = 'Undo';
  static const String shortcutsRedoEditLabel = 'Redo';
  static const String shortcutsDarkroomTrashLabel = 'Delete';

  // S37 RAW File Deletion & Photos RAW Auto-Save copy.
  static const String darkroomExportPruneRawLabel = 'Delete RAW File';
  static const String darkroomExportRemoveExportLabel = 'Remove Library Copy';
  static const String settingsSaveRawDngLabel = 'Save RAW to Photos';

  // Persistent capture failure diagnostics & sanitizer copy.
  static const String settingsLastCaptureErrorLabel = 'Last Capture Error';
  static const String settingsClearLastCaptureErrorTooltip =
      'Dismiss last capture error';
  static const String captureErrorTimedOutMessage = 'Camera capture timed out.';
  static const String captureErrorStorageFullMessage =
      'Storage full — free up space and retry.';

  // Darkroom viewer boundaries, video transport tooltips, and error prefixes.

  // S42.2 Minimalist HUD, Rewind Banner, Streamlined Darkroom & Storage Settings copy.
  static const String rangefinderTopPlateHistToggleTooltip =
      'Toggle Live Zone Histogram';
  static const String rewindAndLoadNewRollLabel = 'Rewind & Load New Roll';
  static const String rewindRollPromptDismissTooltip = 'Dismiss rewind prompt';
  static const String rollCounterCapacitySeparator = '/';
  static const String rollRewindSemanticsLabel = 'Rewind Finished Film Roll';
  static const String settingsPhotoDeliveryFormatLabel = 'Photo Format';
  static const String settingsPhotoQualityLabel = 'Photo Quality';
  static const String photoFormatJpegLabel = 'JPEG';
  static const String photoFormatWebpLabel = 'WebP';
  static const String photoFormatJxlLabel = 'JPEG XL';
  static const String settingsStorageSection = 'STORAGE';
  static const String settingsStorageTotalLabel = 'App Storage';
  static const String settingsStorageRawNegativesLabel = 'RAW Negatives';
  static const String settingsStorageDevelopedRollLabel = 'Developed Roll';
  static const String settingsStorageVideoClipsLabel = 'Video Clips';
  static const String settingsStorageTempCacheLabel = 'Temp & Cache';
  static const String settingsStorageActionsLabel = 'Cleanup';
  static const String settingsPruneRawsShortLabel = 'Delete RAW Files';
  static const String settingsClearTempCacheLabel = 'Reclaim Space';

  // S49.1 Unified Landscape Studio, Custom-SVG Minimalism & De-Redundancy copy.
  static const String formatDngPlusPrefix = 'DNG + ';
  static const String formatPhotoOnlySuffix = ' Only';
  static const String settingsOutputArchiveSection = 'OUTPUT & ARCHIVE';
  static const String proToolHorizonLevelSemantics = 'Horizon Level';
  static const String proToolLiveScopesSemantics = 'Live Scopes';
  static const String proToolZebraSemantics = 'Zebra Stripes';
  static const String proToolFalseColorSemantics = 'False Color';
  static const String proToolFocusPeakingSemantics = 'Focus Peaking';
  static const String proToolPhotoFramePrefix = 'Frame: ';
  static const String proToolSelfTimerPrefix = 'Self-Timer: ';
  static const String proToolFlashPrefix = 'Flash: ';
  static const String plateBenchShortLabel = 'Bench';
  static const String plateOpenDarkroomLabel = 'Darkroom';
  static const String rewindShortActionLabel = 'Rewind';
  static const String focusHudShakeWarningSemantics = 'Camera Shake Warning';
  static const String aeModeAutoSemantics = 'Auto Exposure';
  static const String aeModeManualSemantics = 'Manual Exposure';
  static const String scopesLockWbPrefix = 'Lock White Balance (';
  static const String scopesLockWbSuffix = ' K)';
  static const String scopesUnlockWbTooltip = 'Unlock WB';
  static const String kelvinUnitSuffix = ' K';
  static const String scopesNoClippingLabel = 'No clipping';
  static const String scopesShadowsPrefix = 'Shadows ';
  static const String scopesHighlightsPrefix = 'Highlights ';
  static const String scopesWhiteBalancePrefix = 'White Balance ';
  static const String multiExposureAutoEvSemantics =
      'Auto Exposure Compensation';
  static const String pushPullPull1Short = '−1';
  static const String pushPullNormalShort = '0';
  static const String pushPullPush1Short = '+1';
  static const String pushPullPush2Short = '+2';

  // S49.2 Shared aperture & EXIF inspector labels.
  static const String aperturePrefix = 'ƒ/';
  static const String rawInspectorLensLabel = 'Lens';

  // S51.1 Immersive hidable studio chrome & drawer close copy.
  static const String shortcutsToggleChromeLabel = 'Manual Dials';

  // S52.1b Darkroom interactive cartographic location map card copy.
  static const String darkroomLocationSectionHeader = 'LOCATION';
  static const String darkroomNoLocationLabel = 'No location';
  static const String darkroomCopyLocationTooltip = 'Copy Coordinates';
  static const String darkroomOpenInMapsTooltip = 'Open in Maps';
  static const String darkroomEditLocationTooltip = 'Edit Location';
  static const String darkroomSetLocationTooltip = 'Set Location';
  static const String darkroomClearLocationTooltip = 'Clear Location';
  static const String darkroomLocationInputHint =
      'lat, lon (e.g. 1.3521, 103.8198)';
  static const String darkroomUseCurrentGpsLabel = 'Use GPS';
  static const String darkroomUseCurrentGpsTooltip = 'Use Current GPS';
  static const String darkroomApplyLocationLabel = 'Apply';
  static const String darkroomApplyLocationTooltip = 'Apply Coordinates';
  static const String darkroomLocationInvalidInputHint =
      'Enter valid coordinates (e.g. 47.3769, 8.5417)';
  static const String darkroomLocationGpsUnavailableHint =
      'Current GPS fix unavailable';

  // S52.2b Unified Swipe-Up Overview Inspector, Film Sim Quick Editor & Civil Metadata copy.
  static const String darkroomCaptionInputHint = 'Add caption…';
  static const String darkroomSaveCaptionTooltip = 'Save Caption';
  static const String darkroomClearCaptionTooltip = 'Clear Caption';
  static const String darkroomEditDateTimeTooltip = 'Edit Capture Date & Time';
  static const String darkroomDateTimeInputHint = '2026-11-17 16:42 +08:00';
  static const String darkroomApplyDateTimeLabel = 'Apply';
  static const String darkroomApplyDateTimeTooltip =
      'Apply Capture Date & Time';
  static const String darkroomDateTimeInvalidInputHint =
      'Use format: 2026-11-17 16:42 +08:00';
  static const String darkroomCivilUtcPrefix = 'UTC';
  static const String darkroomUnknownDateLabel = '—';
  static const String darkroomStockDefaultLabel = 'Stock Default';
  static const String rawInspectorExposureLabel = 'Exposure';
  static const String rawInspectorExposureBiasLabel = 'Exp. Bias';
  static const String rawInspectorFocusLabel = 'Focus';

  // S54.2 Tonemap Sigmoid & Pro Cinema RGB Parade / Vectorscope Scopes copy.
  static const String tonemapSigmoidCode = 'Sigmoid';
  static const String tonemapSigmoidLabel = 'Sigmoid';
  static const String scopeModeRgbParadeCode = 'Parade';
  static const String scopeModeRgbParadeLabel = 'RGB Parade';
  static const String scopeModeVectorscopeCode = 'Vector';
  static const String scopeModeVectorscopeLabel = 'Vectorscope';
  static const String scopesDynamicRangePrefix = 'Scopes · ';
  static const String scopesEvSuffix = ' EV';

  // S57.2 Physical Film Format Gauge, Capture Detail, DIR Coupler, Negative Scan & Keystone copy.
  static const String opticsFilmFormatLabel = 'Film Format';
  static const String filmFormatAutoShort = 'Auto';
  static const String filmFormatAutoLabel = 'Stock Default';
  static const String filmFormatSuper8Short = '8mm';
  static const String filmFormatSuper8Label = 'Super 8';
  static const String filmFormatHalfShort = 'Half';
  static const String filmFormatHalfLabel = 'Half Frame';
  static const String filmFormat35mmShort = '35mm';
  static const String filmFormat35mmLabel = '35mm';
  static const String filmFormat645Short = '645';
  static const String filmFormat645Label = '645 Medium';
  static const String filmFormat6x7Short = '6×7';
  static const String filmFormat6x7Label = '6×7 Medium';
  static const String filmFormat4x5Short = '4×5';
  static const String filmFormat4x5Label = '4×5 Large';
  static const String chemistryEdgeAcutanceLabel = 'Edge Acutance';
  static const String chemistryNegativeScanLabel = 'Negative Scan';
  static const String opticsHorizonLabel = 'Horizon';
  static const String opticsVerticalTiltLabel = 'Vertical Tilt';
  static const String opticsHorizontalTiltLabel = 'Horizontal Tilt';
  static const String rawCaptureDetailLabel = 'Capture Detail';

  // S59.2 Unified Rangefinder Aspect Selector copy.
  static const String aspectFullSensorShortLabel = 'Full';
  static const String aspectSelectorTooltipPrefix = 'Aspect Ratio: ';
  static const String aspectSelectorResetHint = ' (Long-press: Full)';
  static const String aspectPickerSemanticsLabel =
      'Rangefinder Aspect Ratio Picker';

  // S59.3 Film Sim Default Offsets, Rebalanced 6-Tab Film Lab & Scopes-First Insight copy.
  static const String awbShiftPrefix = 'AWB ';
  static const String hslTempLabel = 'Temp';
  static const String tintNeutralReadout = '±0';
  static const String filmLabChemistryTitle = 'Chemistry';
  static const String filmLabChemistrySubtitle =
      'Split toning, chemical toners & cross-process';
  static const String filmLabOpticsTitle = 'Optics';
  static const String filmLabOpticsSubtitle =
      'Film format, grain, halation & lens geometry';
  static const String settingsAwbMeteringLabel = 'AWB Metering';
  static const String darkroomLocationShortLabel = 'Location';

  // Single-slot viewfinder deck panels: dismissal semantics and setting toasts.
  static const String deckPanelDismissHint = 'Swipe down to close';
  static const String deckPanelTitleAspectPicker = 'Aspect Ratio';
  static const String deckPanelTitleFormatMenu = 'Capture Format';
  static const String deckPanelTitleManualDials = 'Manual Controls';
  static const String deckPanelTitleCameraTools = 'Camera Tools';
  static const String proToolsMenuButtonSemantics = 'Tools Menu';
  static const String deckPanelTitleLiveScopes = 'Live Scopes';
  static const String settingToastScopesUnavailable = 'Scopes · No Live Image';
  static const String settingToastMicOffRecordingSilent = 'Mic Off · No Audio';
  static const String settingToastSeparator = ' · ';
  static const String settingToastOn = 'On';
  static const String settingToastOff = 'Off';
  static const String settingToastGrid = 'Grid';
  static const String settingToastLevel = 'Level';
  static const String settingToastZebra = 'Zebra';
  static const String settingToastFalseColor = 'False Color';
  static const String settingToastPeaking = 'Peaking';
  static const String settingToastSplit = 'Split A/B';
  static const String settingToastBorder = 'Frame';
  static const String settingToastTimer = 'Timer';
  static const String settingToastFlash = 'Flash';
  static const String settingToastAfAssist = 'AF Light';
  static const String settingToastAfTracking = 'AF Tracking';
  static const String settingToastAutoMacro = 'Auto Macro';
  static const String settingsAutoMacroLabel = 'Auto Macro';
  static const String settingToastRawPipeline = 'Pipeline';
  static const String settingsFramingViewLabel = 'Framing View';
  static const String proToolFormatCaption = 'Format';
  static const String dialAutoModeLabel = 'AUTO';
  static const String formatTileSingleCaption = 'Single';
  static const String formatTileDoubleCaption = '2× Exp';
  static const String formatTileHdrCaption = 'Bracket';
  static const String formatTileStackCaption = 'Stack';
  static const String formatTileVideoCaption = 'Video';
  static const String formatTileLogCaption = '10-Bit Log';
  static const String formatSheetSemanticsLabel = 'Capture format and mode';
  static const String settingToastExposure = 'Exposure';
  static const String settingToastWhiteBalance = 'WB';
  static const String settingToastManual = 'Manual';
  static const String settingToastAuto = 'Auto';
  static const String settingToastLogVideo = '10-Bit Log';
  static const String settingToastMaxResSuffix = ' MP';

  // S60.2a Centralized Darkroom, Film Lab & Quick Undo UI prefixes and tooltips.
  static const String undoLabelCaptionPrefix = 'Caption · ';
  static const String undoLabelClearedCaptionPrefix = 'Cleared caption · ';
  static const String undoLabelTimestampPrefix = 'Date · ';
  static const String undoLabelLocationPrefix = 'Location · ';
  static const String undoLabelClearedLocationPrefix = 'Cleared location · ';
  static const String undoLabelStockPrefix = 'Stock · ';
  static const String undoLabelProcessPrefix = 'Process · ';
  static const String undoLabelFullNegativePrefix = 'Full Negative · ';
  static const String undoLabelCroppedFramePrefix = 'Cropped Frame · ';
  static const String undoLabelFramePrefix = 'Frame · ';
  static const String undoLabelFreshLookPrefix = 'Fresh Look · ';
  static const String undoLabelRollCharacterPrefix = 'Roll Character · ';
  static const String darkroomRecipeContrastPrefix = 'Contrast ';
  static const String darkroomRecipeSaturationPrefix = 'Sat ';
  static const String darkroomRecipeGrainPrefix = 'Grain ';
  static const String darkroomRecipeHalationPrefix = 'Halation ';
  static const String videoTenBitPrefix = '10-BIT ';

  // S60.2c Unified Photo RAW & Video Log Editing/Grading Studio copy.
  static const String undoLabelCameraLookPrefix = 'Camera Look · ';
  static const String extractedVideoStillSummaryPrefix =
      'Extracted still from ';

  // S61.3 Stack Switcher, Save as New Render, Independent RAW/Render Menus & Storage Reclaim copy.
  static const String darkroomRawOnlyDevelopCtaLabel =
      'RAW Negative · Develop Render';
  static const String darkroomDevelopingQueueCountPrefix = 'Developing… (';
  static const String darkroomDevelopingQueueCountSuffix = ' queued)';
  static const String darkroomExportRemoveRenderKeepRawLabel =
      'Remove Render (Keep RAW)';
  static const String darkroomMoreTrashEntireStackLabel = 'Trash Stack';

  // S62 Film Sim Grain & Denoise Presets, Web Browser Roll / Downloads, Sharing & Zoom Shortcuts copy.
  static const String recipeCopiedLinkSummary =
      'Share link copied to clipboard';
  static const String recipeSharedLinkSummary = 'Shared film simulation link';
  static const String settingsWebAutoDownloadLabel = 'Auto-Download';
  static const String shortcutsZoomInOutLabel = 'Zoom In / Out';
  static const String shortcutsZoomResetLabel = 'Reset Zoom';
  static const String shortcutsEditInFilmLabLabel = 'Edit in Film Lab';
  static const String shortcutsEditInFilmLabEnterKey = 'Enter';
  static const String shortcutsEditInFilmLabEKey = 'E';
  static const String shortcutsCopyLookLabel = 'Copy Look';
  static const String shortcutsPasteLookLabel = 'Paste Look';
  static const String shortcutsSelectivePasteLookLabel = 'Selective Paste Look';
  static const String shortcutsSelectivePasteCtrlKey = 'Ctrl+Alt+V';
  static const String shortcutsSelectivePasteCmdKey = 'Cmd+Opt+V';

  // S63 Hardware-SIMD JPEG XL, Optical Finishing, Auto Lens Correction & Filmic Highlight Headroom copy.

  // S67 Darkroom batch copy/paste, share privacy stripping, LUT library & Pro-AV HUD copy.
  static const String settingsShareMetadataPolicyLabel = 'Share Metadata';
  static const String settingsHapticsLabel = 'Haptics';
  static const String settingsKeyboardShortcutsLabel = 'Keyboard Shortcuts';
  static const String settingsOpenSourceLicensesLabel = 'Open-Source Licenses';
  static const String privacyPolicyUrl = 'https://dmnk.co/filmic/privacy.html';
  static const String privacyPolicyLabel = 'Privacy Policy';
  static const String sourceAndSupportUrl =
      'https://github.com/domenukk/filmic/issues';
  static const String supportLabel = 'Support';
  static const String couldNotOpenLinkMessage = 'Could not open link.';
  static const String renderErrorFallbackMessage =
      'Something went wrong. Please restart Filmic.';
  static const String startupErrorTitle = 'Unable to start Filmic';
  static const String startupErrorDetail =
      'Initialization failed. Please try again.';
  static const String importVideoMissingPathError =
      'Could not open this video file. Choose a video stored on your device.';
  static const String importFileEmptyError =
      'The selected file is empty or could not be read.';
  static const String appDisplayName = 'Filmic';
  static const String appReleaseVersionLabel = '1.0.0';
  static const String settingsPeakingColorSemanticsPrefix = 'Peaking: ';
  static const String dialKelvinModeCue = 'K';
  static const String dialFocusToggleCueSeparator = '·';
  static const String dialTapToggleFocusHint = 'Tap to toggle AF/MF';
  static const String dialTapToggleWbHint = 'Tap to toggle AWB/Kelvin';
  static const String proAudioVuClipLabel = 'CLIP';
  static const String proVideoFpsTooltip = 'Cycle Video Frame Rate';
  static const String proVideoShutterAngleTooltip =
      'Cycle Cinema Shutter Angle';
  static const String proVideoStabilizationTooltip =
      'Cycle Video Stabilization';
  static const String proAudioInputModeTooltip =
      'Toggle Standard vs Unprocessed Microphone Input';
  static const String proAudioInputChipPrefix = 'MIC ';

  // Unified non-destructive Video Log & Photo RAW versioning, originals & undo copy.
  static const String undoLabelEditedPrefix = 'Edited · ';
  static const String undoLabelNewCopyPrefix = 'New copy · ';
  static const String savedNewVideoCopyPrefix = 'Saved new video copy ';
  static const String undoLabelRemovedVideoGradePrefix = 'Removed grade · ';
  static const String undoLabelKeptLogSuffix = ' (kept Log)';
  static const String darkroomLogOnlyDevelopCtaLabel = 'Log Original · Grade';
  static const String darkroomExportRemoveGradeKeepLogLabel =
      'Remove Grade (Keep Log)';
  static const String splitCompareOriginalLogBadge = 'LOG';
  static const String splitCompareOriginalRawBadge = 'RAW';
  static const String splitCompareOriginalEditBadge = 'Saved Edit';
  static const String splitCompareBaselineSourceToast = 'Source';
  static const String splitCompareBaselineEntryEditToast = 'Saved Edit';

  // Wave S93: Calm Settings (?) explanation sheets, swipeable frame previews,
  // and TopTelemetryPlate manual dials tooltips.
  static const String settingsInfoAboutPrefix = 'About ';
  static const String settingsInfoCloseLabel = 'Done';
  static const String settingsInfoPhotoFormatJpegBody =
      'Most widely compatible across every device, app, web browser, and print lab.';
  static const String settingsInfoPhotoFormatWebpBody =
      'Roughly 25–35% smaller than JPEG at matching quality; supported by Google Photos, Android, iOS, and modern browsers.';
  static const String settingsInfoPhotoFormatJxlBody =
      'Best compression efficiency with native wide-gamut and HDR fidelity; newer ecosystem support.';
  static const String settingsInfoPhotoQualityStandardHeading = 'Standard (88)';
  static const String settingsInfoPhotoQualityStandardBody =
      'Visually transparent everyday compression with smaller file sizes.';
  static const String settingsInfoPhotoQualityMaximumHeading = 'Maximum (95)';
  static const String settingsInfoPhotoQualityMaximumBody =
      'Archival near-lossless encoding (~1.8–2.5× larger files).';
  static const String settingsInfoPhotoQualityFootnote =
      'Full megapixel resolution and RAW .dng negatives are identical in both modes.';
  static const String settingsInfoCaptureModeSingleBody =
      'Standard single-frame capture.';
  static const String settingsInfoCaptureModeLowLightHeading = 'Low-Light 4×';
  static const String settingsInfoCaptureModeLowLightBody =
      'Captures and aligns 4 RAW frames to reduce night noise.';
  static const String settingsInfoCaptureModeHdrHeading =
      'Bracket 3× (±1.5 EV)';
  static const String settingsInfoCaptureModeHdrBody =
      'Physical 3-frame RAW exposure bracket merged in linear RAW before applying your film simulation.';
  static const String settingsInfoCaptureModeDoubleBody =
      'Two-shot live ghost blend. You can also merge any existing photos later in Darkroom.';
  static const String settingsInfoSaveRawOffBody =
      "Keeps the RAW .dng negative inside Filmic's internal Roll & Darkroom for non-destructive editing while saving only your developed photo to the system gallery.";
  static const String settingsInfoSaveRawOnBody =
      'Also saves a copy of the large .dng negative into your system Photos library (which syncs to cloud backup).';

  static const String settingsPhotoFramePreviewLabel = 'Preview';
  static const String settingsPhotoFramePreviewTooltip =
      'Swipe full-size frame previews';
  static const String settingsPhotoFrameSwipeHint =
      'Swipe to preview frame styles';
  static const String photoFrameSampleStockName = 'Chrome 64';
  static const String photoFrameSampleExif = '35mm · ƒ/2.0 · 1/250 · ISO 100';
  static const String photoFrameSampleCaption = 'ROLL #1 · 12A';
  static const String photoFrameSampleRebateEdge = '35MM · 12A';

  static const String topTelemetryOpenDialsTooltip = 'Manual exposure dials';
  static const String topTelemetryCloseDialsTooltip =
      'Close manual exposure dials';
}
