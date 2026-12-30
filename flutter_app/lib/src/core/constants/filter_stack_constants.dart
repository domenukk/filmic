/// Centralized widget keys, photographer-facing labels, and layout tokens for
/// the Layer-3 [FilterStackPanel] and dual preset/stack save dialog.
library;

import 'package:flutter/widgets.dart';

import 'layout_constants.dart';

/// Centralized widget keys for `FilterStackPanel` and `FilterStackSaveDialog`.
abstract final class FilterStackKeys {
  static Key expandButton(String kindName) => Key('filter_expand_$kindName');
  static Key moveUpButton(String kindName) => Key('filter_move_up_$kindName');
  static Key moveDownButton(String kindName) =>
      Key('filter_move_down_$kindName');
  static Key savedStackChip(int index) => Key('filter_saved_stack_$index');
  static const Key importCubeLutButton = Key('filter_import_cube_lut_button');
  static Key savedCubeLutChip(String id) => Key('filter_saved_cube_lut_$id');
  static const Key saveDialogNameField = Key('filter_save_dialog_name_field');
  static const Key saveDialogIncludePointColorToggle = Key(
    'filter_save_dialog_include_point_color',
  );
  static const Key saveDialogCancelButton = Key('filter_save_dialog_cancel');
  static const Key saveDialogConfirmButton = Key('filter_save_dialog_confirm');
}

/// Brand-free, jargon-free user-facing copy for Layer-3 modifiers and dialogs.
abstract final class FilterStackStrings {
  // Blend mode tooltips
  static const String blendAddTooltip = 'Add to stock';
  static const String blendOverrideTooltip = 'Override stock';
  static const String blendRemoveTooltip = 'Remove from stock';

  // Reorder & row labels
  static const String moveUpPrefix = 'Move up ';
  static const String moveDownPrefix = 'Move down ';
  static const String activeCountSeparator = ' · ';
  static const String stopsLabel = 'Stops';
  static const String strengthLabel = 'Strength';
  static const String positiveSignPrefix = '+';
  static const String percentSuffix = '%';
  static const String evSuffix = ' EV';

  // Optical Mist profiles
  static const String mistClassicLabel = 'Classic';
  static const String mistMicroLabel = 'Micro';
  static const String mistWarmLabel = 'Warm';
  static const String mistBloomLabel = 'Bloom';

  // Paper Toner baths
  static const String tonerSeleniumLabel = 'Selenium';
  static const String tonerSepiaLabel = 'Sepia';
  static const String tonerCyanotypeLabel = 'Cyanotype';
  static const String tonerPlatinumLabel = 'Platinum';
  static const String tonerGoldLabel = 'Gold';

  // Cross Process modes (zero Unicode arrows, zero brand tokens)
  static const String crossProcessE6C41Label = 'XPro Slide';
  static const String crossProcessC41E6Label = 'XPro Neg';
  static const String crossProcessRichDyeLabel = 'Rich Dye';
  static const String crossProcessDeepSkyLabel = 'Deep Sky';
  static const String crossProcessPortraitLabel = 'Portrait';

  // Bleach Bypass modes
  static const String bleachSubtleLabel = 'Subtle';
  static const String bleachModerateLabel = 'Moderate';
  static const String bleachFullLabel = 'Full';

  // Spectral Glass filters (all 9 variants)
  static const String spectralBlueLabel = 'Blue';
  static const String spectralFoliageLabel = 'Foliage';

  // Infrared modes
  static const String infraredColorLabel = 'False Color';
  static const String infraredWoodLabel = 'Wood';
  static const String infrared590Label = '590 nm';

  // Solarization modes
  static const String solarSubtleLabel = 'Subtle';
  static const String solarDramaticLabel = 'Dramatic';

  // Print Frame borders
  static const String frame35mmLabel = '35mm';
  static const String frameGalleryLabel = 'Gallery';
  static const String frameObsidianLabel = 'Obsidian';
  static const String frameInstantLabel = 'Instant';

  // Halation multi-bounce options (1..6)
  static const String bounce1Label = '1×';
  static const String bounce2Label = '2×';
  static const String bounce3Label = '3×';
  static const String bounce4Label = '4×';
  static const String bounce5Label = '5×';
  static const String bounce6Label = '6×';

  // Denoise dials
  static const String denoiseLumaLabel = 'Luma';
  static const String denoiseChromaLabel = 'Chroma';

  // Lens Flare dials & options
  static const String flareStreakLabel = 'Streak';
  static const String flareGhostsLabel = 'Ghosts';
  static const String flareDispersionLabel = 'Dispersion';
  static const String flareTintBlueLabel = 'Blue';
  static const String flareTintAmberLabel = 'Amber';
  static const String flareTintMagentaLabel = 'Magenta';
  static const String flareTintSilverLabel = 'Silver';
  static const String flareBladesCircularLabel = 'Circular';
  static const String flareBlades5Label = '5';
  static const String flareBlades6Label = '6';
  static const String flareBlades7Label = '7';
  static const String flareBlades8Label = '8';
  static const String flareBlades9Label = '9';

  // Custom .cube 3D LUT row
  static const String importCubeLutLabel = 'Import .cube';
  static const String importCubeLutTooltip = 'Import a .cube 3D LUT file';
  static const String defaultCustomLutTitle = 'Custom LUT';
  static const String noCubeLutLoadedLabel = 'No .cube loaded';

  // Dual save dialog
  static const String saveDialogNameHint = 'Name';
  static const String saveDialogConfirmLabel = 'Save';

  // Media library save feedback
  static const String mediaAlreadySavedSummary = 'Saved';
}

/// Canonical sizing, step, and numeric tokens for `FilterStackPanel`.
abstract final class FilterStackLayout {
  static const double railItemWidth = 48.0;
  static const double railHeight = 48.0;
  static const double stripHeight = LayoutConstants.minTouchTargetSize;
  static const double railLabelFontSize = 9.0;
  static const double railLockOffsetRight = -4.0;
  static const double railLockOffsetTop = -3.0;
  static const double railLockBadgeSize = 10.0;
  static const double tallyWidth = 14.0;
  static const double subParamLeftIndent = LayoutConstants.space24;
  static const double strippedReadoutLeftIndent = LayoutConstants.space28;
  static const double saveDialogMaxWidth = 340.0;
  static const double toggleBoxSize = LayoutConstants.settingsIconSize;
  static const double blendGlyphArmFraction = 0.28;
  static const double blendEqualsGapFraction = 0.14;
  static const double blendCircleRadiusFraction = 0.34;
  static const double blendSlashUnitFactor = 0.70710678;
  static const double checkStartXFraction = 0.18;
  static const double checkStartYFraction = 0.52;
  static const double checkMidXFraction = 0.42;
  static const double checkMidYFraction = 0.76;
  static const double checkEndXFraction = 0.84;
  static const double checkEndYFraction = 0.26;

  // Numeric bounds & dial steps
  static const double minPushPullStops = -2.0;
  static const double maxPushPullStops = 3.0;
  static const double pushPullStep = 0.5;
  static const double maxOpticalMistStrength = 2.0;
  static const double unitStep = 0.02;
  static const double percentScale = 100.0;
  static const double defaultDenoiseLuma = 0.25;
  static const double defaultDenoiseChroma = 0.45;
  static const double defaultFlareStreak = 0.35;
  static const double defaultFlareGhosts = 0.25;
  static const double defaultFlareDispersion = 0.15;
  static const int collapsedChevronQuarterTurns = 2;
  static const int expandedChevronQuarterTurns = 3;
  static const int moveUpChevronQuarterTurns = 1;
  static const int moveDownChevronQuarterTurns = 3;
}
