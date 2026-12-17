import 'package:flutter/material.dart';

import '../theme/filmic_colors.dart';

export '../theme/filmic_colors.dart';

/// Optical glass filter chip colors for S9 (B&W Contrast Filters).
abstract final class MonoContrastGlassColors {
  static const Color noneClearGlass = FilmicColors.scopeLumaSilver;
  static const Color yellowY8Glass = FilmicColors.hslYellowSwatch;
  static const Color orangeO21Glass = FilmicColors.hslOrangeSwatch;
  static const Color redR25Glass = FilmicColors.hslRedSwatch;
  static const Color greenG11Glass = FilmicColors.hslGreenSwatch;

  static const double monochromeSaturationEpsilon = 0.001;
}
