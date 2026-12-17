/// User-facing copy dedicated to the Film Lab workspace.
library;

abstract final class FilmicFilmLabStrings {
  static const String opticsAberrationLabel = 'Aberration';
  static const String opticsDistortionLabel = 'Distortion';
  static const String opticsEdgeDistortionLabel = 'Edge Distortion';
  static const String editHistoryUndoTooltip = 'Undo Edit (Ctrl+Z)';
  static const String editHistoryRedoTooltip = 'Redo Edit (Ctrl+Shift+Z)';
  static const String editHistoryListTooltip = 'Edit History Stack';
  static const String editHistoryRedoAdaptiveLabel = 'Redo';
  static const String editHistoryCurrentBadge = 'Active';
  static const String filmLabBackToDarkroomTooltip =
      'Back to Darkroom (Keep, Copy, or Discard)';
  static const String filmLabBackToCameraTooltip = 'Back to Camera';
  static const String filmStockCatalogClearLutPill = 'Remove LUT';
  static const String recipeNameHint = 'Preset name…';
  static const String recipeDescriptionHint = 'Description (optional)…';
  static const String recipeSaveTooltip = 'Save preset';
  static const String recipeCancelLabel = 'Cancel';
  static const String recipeCancelTooltip = 'Cancel';
  static const String recipeSavedToastPrefix = 'Saved preset "';
  static const String recipeSavedToastSuffix = '"';
  static const String recipeSavedDefaultSuffix = ' Preset';
  static const String recipeLibraryRemoveTooltipPrefix = 'Delete ';
  static const String recipeLibraryRemoveTooltipSuffix = '';
  static const String recipeImportPasteLabel = 'Paste';
  static const String recipeImportPasteTooltip = 'Paste from clipboard';
  static const String recipeImportOpenFileLabel = 'From File';
  static const String recipeImportOpenFileTooltip =
      'Open .filmic preset or .cube LUT file';
  static const String recipeImportPhotoXmpLabel = 'From Photo';
  static const String recipeImportPhotoXmpTooltip = 'Read preset from a photo';
  static const String stocksCameraLookPrefix = 'Use Camera Look · ';
  static const String opticsGrainStrengthLabel = 'Grain Strength';
  static const String opticsGrainSizeLabel = 'Grain Size';
  static const String opticsVignetteLabel = 'Vignette';
  static const String opticsHalationLabel = 'Halation';
  static const String opticsClarityLabel = 'Clarity';
  static const String opticsSharpeningLabel = 'Sharpening';
  static const String opticsLightLeakLabel = 'Light Leak';
  static const String opticsFlareAndDiffractionHeader = 'LENS FLARE';
  static const String opticsStreakTintLabel = 'Streak Tint';
  static const String opticsApertureLabel = 'Aperture';
  static const String opticsStreakFlareLabel = 'Streak Flare';
  static const String opticsIrisGhostsLabel = 'Iris Ghosts';
  static const String opticsDispersionLabel = 'Dispersion';
  static const String opticsCropZoomLabel = 'Crop Zoom';
  static const String opticsInfraredHeader = 'INFRARED';
  static const String opticsIrResponseLabel = 'IR Response';
  static const String toneExposureLabel = 'Exposure';
  static const String toneContrastLabel = 'Contrast';
  static const String toneHighlightsLabel = 'Highlight Roll';
  static const String toneShadowsLabel = 'Shadows';
  static const String tonePivotLabel = 'Pivot';
  static const String chemistryTonersSectionTitle = 'TONERS';
  static const String chemistryPushPullInlineLabel = 'Push / Pull';
  static const String chemistrySolarizationSectionTitle = 'SOLARIZATION';
  static const String chemistrySolarizationIntensityLabel = 'Intensity';
  static const String chemistrySolarizationThresholdLabel = 'Threshold';
  static const String chemistryBleachBypassSectionTitle = 'BLEACH BYPASS';
  static const String chemistryBleachBypassLabel = 'Bleach Bypass';
  static const String chemistrySilverRetentionLabel = 'Silver Retention';
  static const String chemistryHdGammaLabel = 'Gamma';
  static const String chemistryGammaUnitSuffix = 'γ';
  static const String chemistryToeSoftnessLabel = 'Toe Softness';
  static const String chemistryShoulderRolloffLabel = 'Shoulder Roll';
  static const String chemistryTonerDensityLabel = 'Toner Density';
  static const String chemistryTonerBalanceLabel = 'Toner Balance';
  static const String rawShadingRLabel = 'Shading R';
  static const String rawShadingGLabel = 'Shading G';
  static const String rawShadingBLabel = 'Shading B';
  static const String rawLocalToneLabel = 'Local Tone';
  static const String toneSensitometrySectionHeader = 'CURVE SHAPE';
  static const String toneRgbChannelsSectionHeader = 'RGB CHANNELS';
  static const String chemistryNegativeScanSectionTitle = 'NEGATIVE SCAN';
  static const String opticsFilmAndGrainHeader = 'FILM & GRAIN';
  static const String opticsAtmosphereHeader = 'ATMOSPHERE';
  static const String opticsLensCorrectionsHeader = 'LENS CORRECTIONS';
  static const String opticsDesqueezeLabel = 'Desqueeze';
  static const String opticsAspectLabel = 'Aspect';
  static const String sensorColorAndHdrHeader = 'COLOR & HDR';
  static const String sensorDetailHeader = 'DETAIL';
  static const String sensorNoiseReductionHeader = 'NOISE REDUCTION';
  static const String sensorLensShadingHeader = 'LENS SHADING';
  static const String filmLabDoneSaveSemantics = 'Done — Save Edits';
  static const String opticsCropAndFramingHeader = 'CROP & FRAMING';
  static const String opticsPerspectiveHeader = 'STRAIGHTEN & PERSPECTIVE';
  static const String wbModeAutoSemantics =
      'Auto White Balance (AWB + Warmth Shift)';
  static const String wbModeManualSemantics = 'Fixed Kelvin White Balance';
  static const String hslTintLabel = 'Tint';
  static const String hslSaturationLabel = 'Saturation';
  static const String hslWbHeaderLabel = 'WB';
  static const String hslKelvinModeLabel = 'Manual';
  static const String stocksSaveRecipeLabel = 'Save Preset';
  static const String stocksShareLabel = 'Share';
  static const String stocksImportLabel = 'Import';
  static const String stocksExportCubeLabel = '.cube';
  static const String stocksExportLutLabel = 'Export LUT';
  static const String filmLabCloseSaveRecipeTooltip = 'Close Save Preset';
  static const String filmLabCloseImportTooltip = 'Close Import';
  static const String filmLabRevertPhotoTooltip = 'Reset or Revert';
  static const String filmLabSplitCompareTooltip =
      'Compare Before & After (Hold for Original)';
  static const String filmLabSplitBaselineToggleTooltip =
      'Switch A/B baseline (Source / Saved Edit)';
  static const String filmLabResetRecipeTooltip = 'Reset to Stock Default';
  static const String filmLabDoneEditingTooltip = 'Save Changes';
  static const String filmLabSaveShortLabel = 'Save';
  static const String filmLabCopyShortLabel = 'Save Copy';
  static const String filmLabSaveAsNewCopyTooltip = 'Save as Copy';
  static const String filmLabResetMenuRevertSavedLabel = 'Revert Changes';
  static const String filmLabResetMenuNeutralLogLabel = 'Original Log';
  static const String filmLabResetMenuNeutralRawLabel = 'Original Unedited';
  static const String filmLabResetMenuNeutralLabel = 'Original Unedited';
  static const String filmLabResetMenuStockDefaultsPrefix = 'Reset to ';
  static const String filmLabResetMenuStockDefaultsSuffix = '';
  static const String filmLabResetNeutralLogHistoryLabel = 'Neutral Log';
  static const String filmLabResetNeutralRawHistoryLabel = 'Neutral RAW';
  static const String filmLabResetNeutralHistoryLabel = 'Neutral Look';
  static const String filmLabResetStockHistoryPrefix = 'Reset ';
  static const String filmLabExitSheetTitle = 'Unsaved Changes';
  static const String filmLabExitSheetRawSubtitle =
      'Original RAW stays untouched.';
  static const String filmLabExitSheetLogSubtitle =
      'Original Log video stays untouched.';
  static const String filmLabExitSheetStandardSubtitle =
      'Save or discard your edits.';
  static const String filmLabExitSaveCopyLabel = 'Save as Copy';
  static const String filmLabExitSaveCopySubtitle =
      'Add a new version alongside current';
  static const String filmLabExitOverwriteLabel = 'Overwrite';
  static const String filmLabExitOverwriteSubtitle =
      'Update this version (Undo in Darkroom)';
  static const String filmLabExitDiscardLabel = 'Discard Changes';
  static const String filmLabExitKeepEditingLabel = 'Keep Editing';
  static const String videoEightBitSdrUpperLabel = '8-BIT SDR';
  static const String videoAppleLogUpperLabel = 'APPLE LOG';
  static const String videoHlg10UpperLabel = 'HLG10';
  static const String videoAcesCctUpperLabel = 'FILMIC LOG';
  static const String video180DegreeShutterSuffix = '(180°)';
  static const String videoShutterUnitFractionPrefix = '1/';
  static const String videoShutterSecondsSuffix = 's ';
  static const String videoMotionGrainLabel = 'Motion Grain';
  static const String videoMotionGrainTooltip = 'Shuffle film grain pattern';
  static const String videoFrameScrubberPrefix = 'F ';
  static const String videoFrameScrubberPrevTooltip = 'Previous Video Frame';
  static const String videoFrameScrubberNextTooltip = 'Next Video Frame';
  static const String videoKeyframePinTooltip =
      'Pin look keyframe here to crossfade grades across clip';
  static const String videoKeyframeRemoveTooltip =
      'Remove look keyframe at current position';
  static const String videoTimelineScrubSemantics =
      'Video timeline — drag to scrub frames';
  static const String opticsLensCorrectionLabel = 'Lens Profile';
  static const String lensCorrectionAutoLabel = 'Auto';
  static const String lensCorrectionOffLabel = 'Off';
  static const String opticsDefringeLabel = 'Defringe';
  static const String opticsMoireLabel = 'Moiré';
  static const String opticsDiffusionLabel = 'Diffusion';
  static const String opticsDehazeLabel = 'Dehaze';
  static const String opticsHighlightHeadroomDialLabel = 'Headroom';
  static const String headroomEvUnitSuffix = ' EV';
  static const String headroomPositivePrefix = '+';
  static const String filmLabLutLibraryLabel = 'Saved LUTs';
  static const String filmLabLutMixLabel = 'LUT Mix';
  static const String filmLabSheetDragHandleSemantics =
      'Close Film Simulation overlay';
  static const String filmLabHistorySheetTitle = 'Edit History';
  static const String chemistryMonoFilterSectionTitle = 'B&W FILTER';
  static const String monoFilterNoneLabel = 'None';
  static const String monoFilterYellowLabel = 'Yellow';
  static const String monoFilterOrangeLabel = 'Orange';
  static const String monoFilterRedLabel = 'Red';
  static const String monoFilterGreenLabel = 'Green';
  static const String videoTrimStartTooltip = 'Set clip start here';
  static const String videoTrimStartClearTooltip = 'Clear clip start cut';
  static const String videoTrimEndTooltip = 'Set clip end here';
  static const String videoTrimEndClearTooltip = 'Clear clip end cut';
  static const String videoMotionSpeedTooltip = 'Speed & frame motion';
  static const String videoSpeedRowLabel = 'Speed';
  static const String videoZoomRowLabel = 'Crop';
  static const String videoReframeResetTooltip = 'Reset crop & pan';
  static const String videoReframeHistoryLabel = 'Video Zoom & Pan';
  static const String videoTiltVariantCue = 'Tilt';
  static const String stocksDeletePresetLabel = 'Delete';
  static const String presetColorSwatchTooltipPrefix = 'Preset color ';
  static const String rawHighlightReconstructHeader =
      'HIGHLIGHT RECONSTRUCTION';
  static const String rawHighlightReconstructModeOff = 'Off';
  static const String rawHighlightReconstructModeLocal = 'Local';
  static const String rawHighlightReconstructModeAuto = 'Auto';
  static const String rawHighlightReconstructModePyramid = 'Pyramid';
  static const String rawHighlightReconstructClipThresholdLabel =
      'Clip Threshold';
  static const String rawHighlightReconstructFringeDesatLabel = 'Fringe Desat';
  static const String rawHighlightReconstructTransitionLabel = 'Transition';
  static const String rawHighlightReconstructMultiplierSuffix = '×';
}
