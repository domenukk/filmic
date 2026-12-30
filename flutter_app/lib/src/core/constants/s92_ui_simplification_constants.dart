/// Centralized widget keys and concise photographer-facing copy for Wave S92
/// local collapsible advanced disclosures, single-line SVG checkmark toggles,
/// `(?)` visual concept guides, and A/B split-curtain labels.
library;

import 'package:flutter/widgets.dart';

/// Centralized widget keys for Wave S92 local disclosures, checkmark toggles,
/// and `(?)` guide sheets.
abstract final class S92UiPolishKeys {
  // Sensor tab local disclosures
  static const Key sensorColorPipelineDisclosure = Key(
    's92_sensor_color_pipeline_disclosure',
  );
  static const Key sensorHighlightRecoveryDisclosure = Key(
    's92_sensor_highlight_recovery_disclosure',
  );
  static const Key sensorCalibrationDisclosure = Key(
    's92_sensor_calibration_disclosure',
  );
  static const Key sensorDiagnosticsDisclosure = Key(
    's92_sensor_diagnostics_disclosure',
  );

  // Chemistry tab local disclosures & 1-line toggles
  static const Key chemistryPrintEnlargerDisclosure = Key(
    's92_chemistry_print_enlarger_disclosure',
  );
  static const Key chemistrySpecialEffectsDisclosure = Key(
    's92_chemistry_special_effects_disclosure',
  );
  static const Key chemistryFilterStackDisclosure = Key(
    's92_chemistry_filter_stack_disclosure',
  );
  static const Key filmLabBookResizeHandle = Key(
    's92_film_lab_book_resize_handle',
  );
  static const Key filmLabSideDockOverlayToggle = Key(
    's92_film_lab_side_dock_overlay_toggle',
  );

  // Optics tab local disclosures & 1-line toggles
  static const Key opticsLensGeometryDisclosure = Key(
    's92_optics_lens_geometry_disclosure',
  );
  static const Key opticsFlareDisclosure = Key('s92_optics_flare_disclosure');
  static const Key opticsMultiScaleDetailCheckRow = Key(
    's92_optics_multiscale_detail_check_row',
  );

  // Tone tab local disclosure
  static const Key toneFineCurvesDisclosure = Key(
    's92_tone_fine_curves_disclosure',
  );

  // (?) Guide buttons & modal sheet
  static const Key tonemapGuideButton = Key('s92_tonemap_guide_button');
  static const Key couplerGuideButton = Key('s92_coupler_guide_button');
  static const Key printEnlargerGuideButton = Key(
    's92_print_enlarger_guide_button',
  );
  static const Key conceptGuideSheet = Key('s92_concept_guide_sheet');
  static const Key conceptGuideDragHandle = Key(
    's92_concept_guide_drag_handle',
  );
  static Key conceptGuideOption(String id) => Key('s92_guide_option_$id');
  static Key conceptGuidePreviewThumb(String id) =>
      Key('s92_guide_preview_$id');
}

/// Concise, plain-English, brand-free copy for Wave S92 disclosures & guides.
abstract final class S92UiPolishStrings {
  // Split-curtain right-side label
  static const String splitCompareAfterLabel = 'After';
  static const String splitCompareEditedSuffix = ' · Edited';
  static const String standardStockCanonicalName = 'Standard';

  // Local disclosure row titles
  static const String sensorColorPipelineTitle = 'Color Pipeline';
  static const String sensorHighlightRecoveryTitle = 'Highlight Recovery';
  static const String sensorCalibrationTitle = 'Sensor Calibration';
  static const String sensorDiagnosticsTitle = 'Diagnostics';
  static const String colorCouplingLabel = 'Color Coupling';

  static const String chemistryPrintEnlargerTitle = 'Print Enlarger';
  static const String chemistrySpecialEffectsTitle = 'Special Effects';
  static const String chemistryFilterStackTitle = 'Filter Stack';
  static const String negativeScanToggleTitle = 'Negative Scan';
  static const String filmLabResizeHandleSemantics =
      'Drag to resize Film Lab panel; long-press to reset width';
  static const String filmLabSideDockOverlayTooltip =
      'Overlay panel over photo';
  static const String filmLabSideDockSplitTooltip = 'Dock panel beside photo';

  static const String opticsLensGeometryTitle = 'Lens Geometry';
  static const String opticsFlareTitle = 'Flare & Sunstars';
  static const String opticsLensFixTitle = 'Lens Fix';
  static const String opticsMultiScaleDetailTitle = 'Multi-Scale Detail';
  static const String opticsGuidedDehazeTitle = 'Edge-Guided';
  static const String opticsHalationBalancedTitle = 'Balanced Glow';

  static const String toneFineCurvesTitle = 'Fine Curves';

  static const String summaryJoiner = ' · ';

  static const String defaultBadgeLabel = 'Default';
  static const String displayP3ShortSummary = 'P3';
  static const String guideTooltipSuffix = ' guide';
  static const String guideCloseLabel = 'Done';

  // Tonemap (?) visual guide
  static const String tonemapGuideTitle = 'TONEMAP';
  static const String tonemapGuideSubtitle = 'Highlight roll-off';
  static const String tonemapAgxDesc = 'Smooth, natural hues';
  static const String tonemapAcesDesc = 'Punchy, warm highlights';
  static const String tonemapReinhardDesc = 'Soft, neutral tones';
  static const String tonemapSigmoidDesc = 'Crisp contrast, strict hue';

  // Color Coupling (DIR) (?) visual guide
  static const String couplerGuideTitle = 'COLOR COUPLING';
  static const String couplerGuideSubtitle = 'Chemical color separation';
  static const String couplerEdgeDesc = 'Crisp borders';
  static const String couplerFullDesc = 'Rich, neutral grays';
  static const String couplerHighlightDesc = 'Clean bright purity';
  static const String couplerSlideDesc = 'Deep slide shadows';

  // Print Enlarger (?) visual guide
  static const String enlargerGuideTitle = 'PRINT ENLARGER';
  static const String enlargerGuideSubtitle = 'Negative-to-paper print';
  static const String enlargerOffDesc = 'Direct stock grade';
  static const String enlargerFastDesc = '3-channel print curve';
  static const String enlargerSpectralDesc = '41-band lamp & dye';
}
