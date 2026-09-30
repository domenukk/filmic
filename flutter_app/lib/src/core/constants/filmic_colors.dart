import 'package:flutter/material.dart';

export '../theme/filmic_colors.dart';

/// Optical glass filter chip colors and LUT export constants for S9 (B&W Contrast
/// Filters) and S7b (33³ `.cube` LUT Export).
abstract final class MonoContrastGlassColors {
  static const Color noneClearGlass = Color(0xFFDAD8D0);
  static const Color yellowY8Glass = Color(0xFFD9B83B);
  static const Color orangeO21Glass = Color(0xFFE0823D);
  static const Color redR25Glass = Color(0xFFD94E47);
  static const Color greenG11Glass = Color(0xFF4FA866);

  static const double stripHeight = 30.0;
  static const double chipSwatchSize = 8.0;
  static const double chipSelectedBorderAlpha = 0.85;
  static const double chipFillSelectedAlpha = 0.18;
  static const double monochromeSaturationEpsilon = 0.001;

  static const int colorMatrixElementCount = 16;
  static const int colorMatrixRedDiagonalIndex = 0;
  static const int colorMatrixGreenDiagonalIndex = 5;
  static const int colorMatrixBlueDiagonalIndex = 10;
  static const int colorMatrixAlphaDiagonalIndex = 15;

  static const List<double> identityColorMatrix4x4 = <double>[
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 1.0,
  ];

  static const String monoFilterStripKey = 'mono_contrast_filter_strip';
  static const String monoFilterChipKeyPrefix = 'mono_filter_chip_';
  static const String exportLookCubeLutButtonKey =
      'export_look_cube_lut_button';
  static const String exportLookCubeLutButtonLabel = 'Export .cube LUT';
  static const String exportedCubeLutStatusPrefix =
      'Exported 33³ .cube LUT: ';

  static const int cubeLutDimension = 33;
  static const double cubeLutMaxIndex = 32.0;
  static const int cubeLutDecimalPlaces = 6;
  static const double acesCctBreakY = 0.155251141552511;
  static const double acesCctToeOffset = 0.0729055341958355;
  static const double acesCctToeSlope = 10.5402377416545;
  static const double acesCctLogScale = 17.52;
  static const double acesCctLogOffset = 9.72;
  static const double rec709LinearCut = 0.018053968510807;
  static const double rec709LinearSlope = 4.5;
  static const double rec709PowerAlpha = 1.09929682680944;
  static const double rec709PowerExponent = 0.45;
  static const double rec709LumaR = 0.2126;
  static const double rec709LumaG = 0.7152;
  static const double rec709LumaB = 0.0722;
  static const double shadowLiftScale = 0.25;
  static const double highlightRolloffScale = 0.35;
  static const double channelCurveScale = 0.20;
}
