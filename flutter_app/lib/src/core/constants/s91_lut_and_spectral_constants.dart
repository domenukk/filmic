/// Centralized widget keys, photographer-facing labels, and Rust-parity
/// numeric bounds for Wave S91 spectral darkroom print controls, pre-halation
/// highlight boost, and the Pro 3D LUT Export sheet.
library;

import 'package:flutter/widgets.dart';

/// Centralized widget keys for Wave S91 Film Lab and Pro LUT Export controls.
abstract final class S91LutAndSpectralKeys {
  // Spectral Negative x Print Paper darkroom cascade
  static Key negativeProfilePill(String profileName) =>
      Key('s91_negative_profile_$profileName');
  static Key printPaperPill(String paperName) =>
      Key('s91_print_paper_$paperName');
  static const Key enlargerPaperContrastDial = Key(
    's91_enlarger_paper_contrast_dial',
  );
  static const Key enlargerPrintGlareDial = Key(
    's91_enlarger_print_glare_dial',
  );

  // Pre-halation highlight boost
  static const Key halationHighlightBoostDial = Key(
    's91_halation_highlight_boost_dial',
  );

  // Pro LUT Export trigger & sheet controls
  static const Key proLutExportButton = Key('s91_pro_lut_export_button');
  static const Key proLutExportSheet = Key('s91_pro_lut_export_sheet');
  static const Key proLutDragHandle = Key('s91_pro_lut_drag_handle');
  static const Key proLutCloseButton = Key('s91_pro_lut_close_button');
  static Key proLutFormatChip(String formatName) =>
      Key('s91_pro_lut_format_$formatName');
  static Key proLutInputSpaceChip(String spaceName) =>
      Key('s91_pro_lut_input_$spaceName');
  static Key proLutOutputSpaceChip(String spaceName) =>
      Key('s91_pro_lut_output_$spaceName');
  static Key proLutDimensionChip(int dim) => Key('s91_pro_lut_dim_$dim');
  static Key proLutHaldLevelChip(int level) => Key('s91_pro_lut_hald_$level');
  static const Key proLutLumixHeaderToggle = Key(
    's91_pro_lut_lumix_header_toggle',
  );
  static const Key proLutSdrHeadroomDial = Key('s91_pro_lut_sdr_headroom_dial');
  static const Key proLutRunQaToggle = Key('s91_pro_lut_run_qa_toggle');
  static const Key proLutSubmitButton = Key('s91_pro_lut_submit_button');
  static const Key proLutQaBadge = Key('s91_pro_lut_qa_badge');
  static const Key proLutSplitDimWarning = Key('s91_pro_lut_split_dim_warning');
}

/// Concise, brand-free photographer-facing copy for Wave S91 controls.
abstract final class S91LutAndSpectralStrings {
  // Print Enlarger negative x paper selectors & dials
  static const String negativeRowLabel = 'NEGATIVE';
  static const String negBalancedLabel = 'Balanced';
  static const String negPortraitLabel = 'Portrait';
  static const String negVividLabel = 'Vivid';
  static const String negTungstenLabel = 'Tungsten';

  static const String paperRowLabel = 'PAPER';
  static const String paperRa4Label = 'RA-4';
  static const String paperPortraitLabel = 'Portrait';
  static const String paperGlossLabel = 'Gloss';
  static const String paperWarmFiberLabel = 'Fiber';
  static const String paperDirectScanLabel = 'Scan';

  static const String paperGradeLabel = 'Paper Grade';
  static const String paperGlareLabel = 'Paper Glare';

  // Pre-halation SDR highlight boost
  static const String halationHighlightBoostLabel = 'Highlight Boost';

  // Pro LUT Export sheet
  static const String proLutButtonLabel = 'LUT';
  static const String proLutButtonTooltip =
      'Export 3D LUT (.cube, .3dl, Hald PNG, OCIO v2, split negative+print)';
  static const String proLutSheetTitle = '3D LUT';
  static const String proLutFormatLabel = 'FORMAT';
  static const String proLutInputLabel = 'INPUT';
  static const String proLutOutputLabel = 'OUTPUT';
  static const String proLutSizeLabel = 'SIZE';
  static const String proLutHaldLevelLabel = 'LEVEL';
  static const String proLutLumixHeaderLabel = 'V-Log Header';
  static const String proLutHeadroomLabel = 'Headroom';
  static const String proLutHeadroomOff = 'Off';
  static const String proLutVerifyQaLabel = 'QA Check';
  static const String proLutExportAction = 'Export';
  static const String proLutExportingAction = 'Exporting…';
  static const String proLutDoneAction = 'Done';
  static const String proLutSplitLowDimWarning =
      '33³+ recommended for split negative + print accuracy';
  static const String proLutOutputSrgbLabel = 'sRGB';
  static const String proLutOutputP3Label = 'Display P3';

  // Format short labels
  static const String fmtCubeLabel = '.cube';
  static const String fmt3dlLabel = '.3dl';
  static const String fmtHaldLabel = 'Hald 16b';
  static const String fmtOcioLabel = 'OCIO v2';
  static const String fmtSplitCubeLabel = 'Split 2×';
  static const String fmtOcioSplitLabel = 'OCIO Split';

  // Input space short labels
  static const String spaceSrgbLabel = 'sRGB';
  static const String spaceLinear2020Label = 'Lin 2020';
  static const String spaceAcesCctLabel = 'ACEScct';
  static const String spaceAppleLogLabel = 'Apple Log';
  static const String spaceHlgLabel = 'HLG';
  static const String spaceSLog3Label = 'S-Log3';
  static const String spaceFLog2Label = 'F-Log2';
  static const String spaceVLogLabel = 'V-Log';
  static const String spaceLogC3Label = 'LogC3';
  static const String spaceLogC4Label = 'LogC4';
  static const String spaceLog3G10Label = 'Log3G10';
  static const String spaceDwgLabel = 'DaVinci Int';
  static const String spaceTLogLabel = 'T-Log';
}

/// Exact physical parameter bounds mirroring Rust `filmic_engine`.
abstract final class S91LutAndSpectralBounds {
  static const double minPaperContrast = 0.50;
  static const double defaultPaperContrast = 1.00;
  static const double maxPaperContrast = 2.00;
  static const double paperContrastStep = 0.05;

  static const double minPrintGlare = 0.0;
  static const double defaultPrintGlare = 0.0;
  static const double maxPrintGlare = 0.06;
  static const double printGlareStep = 0.002;

  static const double minHalationHighlightBoost = 0.0;
  static const double defaultHalationHighlightBoost = 0.0;
  static const double maxHalationHighlightBoost = 1.0;
  static const double halationHighlightBoostStep = 0.02;

  static const List<int> cubeDimensions = <int>[17, 33, 65];
  static const int defaultCubeDimension = 33;
  static const int minRecommendedSplitDimension = 33;
  static const List<int> haldLevels = <int>[4, 6, 8, 12];
  static const int defaultHaldLevel = 8;

  static const double minSdrHeadroomStops = 0.0;
  static const double maxSdrHeadroomStops = 8.0;
  static const double sdrHeadroomStep = 0.25;
  static const double sdrHeadroomActiveEpsilon = 0.01;
}
