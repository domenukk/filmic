import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

/// Monochrome hairline `<svg viewBox="0 0 24 24">` paths for spectral darkroom
/// profiles (`NegativeEmulsionProfile`, `PrintPaperProfile`, `SpectralEmulsionMode`)
/// and pro 3D LUT delivery formats.
///
/// Uses exclusively `M`, `L`, `H`, `V`, `C`, `Q`, `Z` commands so
/// [FilmicSvgPathSpecs.parseToScaledPath] caches every glyph with zero per-frame allocations.
abstract final class FilmicSpectralAndLutSvgPaths {
  // Spectral emulsion mode glyphs
  static const String modeStandardPath =
      'M 4.40 4.80 H 19.60 V 19.20 H 4.40 Z '
      'M 6.20 16.80 C 9.40 16.60 11.00 12.00 12.00 12.00 '
      'C 13.00 12.00 14.60 7.40 17.80 7.20';
  static const String modeEnlargerPath =
      'M 8.40 3.80 H 15.60 V 7.60 H 8.40 Z '
      'M 9.60 7.60 L 5.20 17.60 M 14.40 7.60 L 18.80 17.60 '
      'M 3.60 19.60 H 20.40';
  static const String modeSpectral41Path =
      'M 10.60 4.60 L 16.80 18.60 H 4.40 Z '
      'M 2.40 12.60 L 7.60 11.80 '
      'M 14.00 10.40 L 21.60 6.80 '
      'M 14.90 12.60 L 21.60 12.60 '
      'M 15.80 14.80 L 21.60 18.40';

  // Negative emulsion stock glyphs
  static const String negBalancedPath =
      'M 3.60 5.40 H 20.40 V 18.60 H 3.60 Z '
      'M 6.80 5.40 V 18.60 M 17.20 5.40 V 18.60 '
      'M 4.70 8.20 H 5.70 M 4.70 12.00 H 5.70 M 4.70 15.80 H 5.70 '
      'M 18.30 8.20 H 19.30 M 18.30 12.00 H 19.30 M 18.30 15.80 H 19.30 '
      'M 9.00 12.00 H 15.00';
  static const String negPortraitSoftPath =
      'M 4.20 18.40 C 7.60 15.40 10.20 11.60 13.40 9.40 '
      'C 15.80 7.70 18.00 7.10 20.00 6.90 '
      'M 4.20 5.20 V 18.80 H 20.00';
  static const String negVividPath =
      'M 4.20 5.20 V 18.80 H 20.00 '
      'M 5.60 18.20 C 9.40 18.10 10.40 14.60 12.10 11.40 '
      'C 13.80 8.20 14.80 5.80 19.40 5.60';
  static const String negTungstenCinePath =
      'M 12.00 4.00 C 8.40 4.00 6.40 6.60 6.40 9.60 '
      'C 6.40 11.80 7.80 13.40 9.00 14.80 V 16.80 H 15.00 V 14.80 '
      'C 16.20 13.40 17.60 11.80 17.60 9.60 C 17.60 6.60 15.60 4.00 12.00 4.00 Z '
      'M 9.40 19.60 H 14.60 M 10.20 10.60 L 12.00 8.60 L 13.80 10.60';

  // Print paper & scanner glyphs
  static const String paperStandardRa4Path =
      'M 6.00 4.00 H 14.60 L 18.40 7.80 V 19.80 H 6.00 Z '
      'M 14.40 4.00 V 8.00 H 18.40';
  static const String paperPortraitSoftPath =
      'M 5.60 4.40 H 18.40 V 19.60 H 5.60 Z '
      'M 7.80 15.20 Q 12.00 8.80 16.20 10.40';
  static const String paperDisplayGlossPath =
      'M 5.60 4.20 H 18.40 V 19.80 H 5.60 Z '
      'M 8.20 10.80 L 13.20 6.20 M 10.20 14.40 L 15.80 9.20 '
      'M 8.20 17.20 H 15.80';
  static const String paperWarmFiberPath =
      'M 5.60 4.40 H 18.40 V 18.00 '
      'Q 16.20 19.80 14.00 18.20 Q 11.80 16.80 9.80 18.60 '
      'Q 7.80 20.00 5.60 18.20 Z '
      'M 8.60 9.20 H 15.40 M 8.60 12.80 H 13.80';
  static const String paperDirectScanPath =
      'M 4.40 6.20 H 19.60 V 17.80 H 4.40 Z '
      'M 2.80 12.00 H 21.20 M 8.00 6.20 V 9.40 M 16.00 14.60 V 17.80';

  // Pro LUT export trigger (unobstructed isometric cube + top-right export arrow)
  static const String proLutExportPath =
      'M 9.60 7.20 L 15.60 10.50 V 17.10 L 9.60 20.40 L 3.60 17.10 V 10.50 Z '
      'M 3.60 10.50 L 9.60 13.80 L 15.60 10.50 M 9.60 13.80 V 20.40 '
      'M 14.60 8.20 L 20.40 3.40 M 15.80 3.40 H 20.40 V 8.00';
  static const String formatCubePath =
      'M 12.00 3.60 L 19.40 7.80 V 16.20 L 12.00 20.40 L 4.60 16.20 V 7.80 Z '
      'M 4.60 7.80 L 12.00 12.00 L 19.40 7.80 M 12.00 12.00 V 20.40';
  static const String format3dlPath =
      'M 4.40 4.40 H 19.60 V 19.60 H 4.40 Z '
      'M 6.80 16.80 H 10.00 V 13.60 H 13.20 V 10.40 H 16.40 V 7.20';
  static const String formatHaldPngPath =
      'M 4.20 4.20 H 19.80 V 19.80 H 4.20 Z '
      'M 9.40 4.20 V 19.80 M 14.60 4.20 V 19.80 '
      'M 4.20 9.40 H 19.80 M 4.20 14.60 H 19.80';
  static const String formatOcioSinglePath =
      'M 3.20 9.00 H 8.20 V 15.00 H 3.20 Z '
      'M 15.80 9.00 H 20.80 V 15.00 H 15.80 Z '
      'M 8.20 12.00 H 15.80 M 12.80 9.40 L 15.40 12.00 L 12.80 14.60';
  static const String formatSplitPairPath =
      'M 3.00 7.00 H 9.20 V 17.00 H 3.00 Z '
      'M 14.80 7.00 H 21.00 V 17.00 H 14.80 Z '
      'M 12.00 6.80 V 8.20 M 12.00 11.20 V 12.80 M 12.00 15.80 V 17.20';
  static const String formatOcioSplitPath =
      'M 3.00 7.80 H 8.40 V 16.20 H 3.00 Z '
      'M 15.60 7.80 H 21.00 V 16.20 H 15.60 Z '
      'M 8.40 12.00 H 10.60 M 13.40 12.00 H 15.60 '
      'M 12.00 8.60 V 15.40 '
      'M 5.40 4.40 H 18.60 M 5.40 19.60 H 18.60';

  // Inline QA glyphs
  static const String qaPassPath = 'M 5.40 12.40 L 9.80 16.80 L 18.80 7.40';
  static const String qaWarnPath =
      'M 12.00 4.40 L 20.20 18.80 H 3.80 Z '
      'M 12.00 9.80 V 13.80 M 12.00 16.20 V 16.90';

  // DIR Coupler glyphs
  static const String dirEdgePath =
      'M 3.60 15.80 H 9.80 L 11.20 18.40 L 12.80 5.60 L 14.20 8.20 H 20.40';
  static const String dirFullPath =
      'M 4.00 16.60 C 8.00 16.00 10.20 9.40 12.00 8.00 '
      'C 13.80 9.40 16.00 16.00 20.00 16.60 M 4.00 12.00 H 20.00';
  static const String dirHighlightPath =
      'M 4.00 17.60 H 11.20 C 13.60 17.60 15.40 10.40 18.40 5.60 L 20.20 5.60';
  static const String dirSlidePath =
      'M 4.20 5.60 H 19.80 V 18.40 H 4.20 Z '
      'M 7.60 8.40 H 16.40 V 15.60 H 7.60 Z';

  // UI simplification, inline checkmark toggles, local disclosures & (?) guide glyphs
  static const String chevronRightPath =
      'M 9.20 6.40 L 15.20 12.00 L 9.20 17.60';
  static const String infoQuestionPath =
      'M 12.00 3.20 C 7.14 3.20 3.20 7.14 3.20 12.00 '
      'C 3.20 16.86 7.14 20.80 12.00 20.80 C 16.86 20.80 20.80 16.86 20.80 12.00 '
      'C 20.80 7.14 16.86 3.20 12.00 3.20 Z '
      'M 9.60 9.40 C 9.60 7.90 10.70 7.00 12.10 7.00 '
      'C 13.50 7.00 14.50 7.90 14.50 9.10 C 14.50 10.40 13.40 11.00 12.60 11.60 '
      'C 12.15 11.95 12.00 12.40 12.00 13.20 '
      'M 12.00 16.20 V 16.80';
  static const String negativeFilmInvertPath =
      'M 3.60 5.40 H 20.40 V 18.60 H 3.60 Z '
      'M 6.80 5.40 V 18.60 M 17.20 5.40 V 18.60 '
      'M 4.70 8.40 H 5.70 M 4.70 15.60 H 5.70 '
      'M 18.30 8.40 H 19.30 M 18.30 15.60 H 19.30 '
      'M 9.20 15.20 L 14.80 8.80 M 9.40 9.20 H 11.20 M 12.80 14.80 H 14.60';
  static const String colorPipelineCurvePath =
      'M 4.00 4.40 V 19.60 H 20.00 '
      'M 4.80 18.80 C 8.40 18.40 10.20 12.60 12.60 9.40 '
      'C 15.00 6.20 17.40 5.40 19.80 5.20';
  static const String sensorGridPath =
      'M 4.40 4.40 H 19.60 V 19.60 H 4.40 Z '
      'M 9.50 4.40 V 19.60 M 14.50 4.40 V 19.60 '
      'M 4.40 9.50 H 19.60 M 4.40 14.50 H 19.60';
  static const String diagnosticsEyePath =
      'M 2.80 12.00 C 5.60 7.40 8.60 5.80 12.00 5.80 '
      'C 15.40 5.80 18.40 7.40 21.20 12.00 '
      'C 18.40 16.60 15.40 18.20 12.00 18.20 '
      'C 8.60 18.20 5.60 16.60 2.80 12.00 Z '
      'M 12.00 9.20 C 10.45 9.20 9.20 10.45 9.20 12.00 '
      'C 9.20 13.55 10.45 14.80 12.00 14.80 '
      'C 13.55 14.80 14.80 13.55 14.80 12.00 '
      'C 14.80 10.45 13.55 9.20 12.00 9.20 Z';
  static const String highlightRecoverPath =
      'M 12.00 3.60 V 6.40 M 6.20 6.20 L 8.10 8.10 M 17.80 6.20 L 15.90 8.10 '
      'M 4.00 12.40 H 6.60 M 17.40 12.40 H 20.00 '
      'M 8.20 12.40 C 8.20 10.30 9.90 8.60 12.00 8.60 '
      'C 14.10 8.60 15.80 10.30 15.80 12.40 '
      'M 4.40 16.20 H 19.60 M 7.40 19.60 H 16.60';
  static const String lensFixGridPath =
      'M 5.40 4.60 Q 12.00 3.20 18.60 4.60 Q 20.00 12.00 18.60 19.40 '
      'Q 12.00 20.80 5.40 19.40 Q 4.00 12.00 5.40 4.60 Z '
      'M 12.00 4.00 V 20.00 M 4.70 12.00 H 19.30';
  static const String lensGeometryPrismPath =
      'M 12.00 3.80 L 20.20 19.20 H 3.80 Z '
      'M 7.80 12.20 L 16.20 12.20 M 12.00 12.20 V 19.20';
  static const String layersDetailPath =
      'M 12.00 4.00 L 20.20 8.40 L 12.00 12.80 L 3.80 8.40 Z '
      'M 3.80 12.40 L 12.00 16.80 L 20.20 12.40 '
      'M 3.80 16.20 L 12.00 20.40 L 20.20 16.20';
  static const String darkroomSparkPath =
      'M 12.00 3.40 C 12.60 8.80 15.20 11.40 20.60 12.00 '
      'C 15.20 12.60 12.60 15.20 12.00 20.60 '
      'C 11.40 15.20 8.80 12.60 3.40 12.00 '
      'C 8.80 11.40 11.40 8.80 12.00 3.40 Z';

  // Mini 24×24 SVG curve diagrams for the (?) visual guide sheets
  static const String curveAgxPath =
      'M 3.00 19.80 C 6.80 19.60 9.60 14.00 12.40 9.80 '
      'C 15.20 5.80 17.80 4.60 21.00 4.30';
  static const String curveAcesPath =
      'M 3.00 20.20 C 7.60 20.10 9.40 15.20 11.80 10.60 '
      'C 14.20 6.20 16.20 4.40 21.00 4.10';
  static const String curveReinhardPath =
      'M 3.00 19.60 C 5.80 13.80 9.60 9.40 14.20 7.00 '
      'C 16.80 5.70 19.00 5.10 21.00 4.80';
  static const String curveSigmoidPath =
      'M 3.00 20.00 C 8.40 19.90 10.20 14.80 12.00 11.80 '
      'C 13.80 8.80 15.60 4.20 21.00 4.10';
  static const String guideAxesPath = 'M 3.00 3.60 V 20.40 H 21.00';

  /// Stacked photographic frames glyph for Darkroom navigation actions.
  static const String darkroomFramesPath =
      'M 4.40 7.40 H 16.40 V 19.40 H 4.40 Z '
      'M 7.80 4.40 H 19.60 V 16.20';

  /// Side-dock floating overlay vs. side-by-side split toggle glyph (`0 0 24 24`).
  static const String sideDockOverlayTogglePath =
      'M 3.60 5.00 H 20.40 V 19.00 H 3.60 Z '
      'M 14.20 5.00 V 19.00 '
      'M 16.80 9.40 H 18.20 M 16.80 12.00 H 18.20 M 16.80 14.60 H 18.20';
}

/// Renders any single-stroke `24×24` hairline SVG path from [FilmicSpectralAndLutSvgPaths].
class FilmicHairlineSvgGlyph extends StatelessWidget {
  const FilmicHairlineSvgGlyph({
    super.key,
    required this.svgPathData,
    this.size = LayoutConstants.inlineIconSize,
    this.color = FilmicColors.seleniumSecondary,
    this.strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth,
  });

  final String svgPathData;
  final double size;
  final Color color;
  final double strokeWidth;

  @override
  Widget build(BuildContext context) {
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(
        painter: _HairlineSvgGlyphPainter(
          svgPathData: svgPathData,
          color: color,
          strokeWidth: strokeWidth,
        ),
      ),
    );
  }
}

class _HairlineSvgGlyphPainter extends CustomPainter {
  const _HairlineSvgGlyphPainter({
    required this.svgPathData,
    required this.color,
    required this.strokeWidth,
  });

  final String svgPathData;
  final Color color;
  final double strokeWidth;

  @override
  void paint(Canvas canvas, Size size) {
    final path = FilmicSvgPathSpecs.parseToScaledPath(svgPathData, size);
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..isAntiAlias = true;
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(covariant _HairlineSvgGlyphPainter oldDelegate) =>
      oldDelegate.svgPathData != svgPathData ||
      oldDelegate.color != color ||
      oldDelegate.strokeWidth != strokeWidth;
}
