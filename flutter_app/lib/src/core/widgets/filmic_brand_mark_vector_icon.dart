import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

abstract final class _FilmicBrandMarkMetrics {
  static const double defaultSize = 16.0;
  static const double bareStrokeWidth = 1.85;
  static const double medallionGlyphStrokeWidth = 1.45;
  static const double medallionRingStrokeWidth = 1.15;
  static const double medallionRadiusRatio = 0.44;
  static const double medallionGlyphInsetScale = 0.60;
  static const double medallionRingIdleAlpha = 0.65;
  static const double medallionActiveFillAlpha = 0.14;
  static const double crossbarStrokeRatio = 0.82;
  static const double minInsetScale = 0.1;
}

/// Paints Filmic's canonical cursive sensitometric S-curve `ƒ` mark
/// (`assets/icons/filmic_app_icon.svg`) centered within [size].
void paintFilmicCursiveF(
  Canvas canvas,
  Size size, {
  required Color color,
  double insetScale = 1.0,
  double strokeWidth = _FilmicBrandMarkMetrics.bareStrokeWidth,
  double crossbarStrokeRatio = _FilmicBrandMarkMetrics.crossbarStrokeRatio,
}) {
  if (size.width <= 0 || size.height <= 0) {
    return;
  }
  final effectiveScale = math.max(
    insetScale,
    _FilmicBrandMarkMetrics.minInsetScale,
  );
  final cx = size.width * 0.5;
  final cy = size.height * 0.5;
  final scaledStemWidth = strokeWidth / effectiveScale;
  final scaledBarWidth = scaledStemWidth * crossbarStrokeRatio;

  canvas
    ..save()
    ..translate(cx, cy)
    ..scale(effectiveScale)
    ..translate(-cx, -cy);

  final stemPaint = Paint()
    ..color = color
    ..style = PaintingStyle.stroke
    ..strokeWidth = scaledStemWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  canvas.drawPath(
    FilmicSvgPathSpecs.parseToScaledPath(
      FilmicSvgPathSpecs.filmicCursiveFStemPath,
      size,
    ),
    stemPaint,
  );

  final barPaint = Paint()
    ..color = color
    ..style = PaintingStyle.stroke
    ..strokeWidth = scaledBarWidth
    ..strokeCap = StrokeCap.round;
  canvas.drawPath(
    FilmicSvgPathSpecs.parseToScaledPath(
      FilmicSvgPathSpecs.filmicCursiveFCrossbarPath,
      size,
    ),
    barPaint,
  );
  canvas.restore();
}

/// Canonical SVG vector widget for Filmic's cursive sensitometric `ƒ` brand mark,
/// matching the app icon medallion and 35mm film rebate emblem.
class FilmicBrandMarkVectorIcon extends StatelessWidget {
  const FilmicBrandMarkVectorIcon({
    super.key,
    this.size = _FilmicBrandMarkMetrics.defaultSize,
    this.color,
    this.accentColor,
    this.isActive = false,
    this.showMedallion = false,
    this.strokeWidth,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;
  final bool showMedallion;
  final double? strokeWidth;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    final resolvedColor = isActive ? effectiveAccent : effectiveColor;
    final resolvedStroke =
        strokeWidth ??
        (showMedallion
            ? _FilmicBrandMarkMetrics.medallionGlyphStrokeWidth
            : _FilmicBrandMarkMetrics.bareStrokeWidth);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _FilmicBrandMarkPainter(
          color: resolvedColor,
          isActive: isActive,
          showMedallion: showMedallion,
          strokeWidth: resolvedStroke,
        ),
      ),
    );
  }
}

class _FilmicBrandMarkPainter extends CustomPainter {
  const _FilmicBrandMarkPainter({
    required this.color,
    required this.isActive,
    required this.showMedallion,
    required this.strokeWidth,
  });

  final Color color;
  final bool isActive;
  final bool showMedallion;
  final double strokeWidth;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    if (showMedallion) {
      final center = Offset(size.width * 0.5, size.height * 0.5);
      final radius =
          math.min(size.width, size.height) *
          _FilmicBrandMarkMetrics.medallionRadiusRatio;
      if (isActive) {
        canvas.drawCircle(
          center,
          radius,
          Paint()
            ..color = color.withValues(
              alpha: _FilmicBrandMarkMetrics.medallionActiveFillAlpha,
            )
            ..style = PaintingStyle.fill,
        );
      }
      canvas.drawCircle(
        center,
        radius,
        Paint()
          ..color = isActive
              ? color
              : color.withValues(
                  alpha: _FilmicBrandMarkMetrics.medallionRingIdleAlpha,
                )
          ..style = PaintingStyle.stroke
          ..strokeWidth = _FilmicBrandMarkMetrics.medallionRingStrokeWidth,
      );
    }

    paintFilmicCursiveF(
      canvas,
      size,
      color: color,
      insetScale: showMedallion
          ? _FilmicBrandMarkMetrics.medallionGlyphInsetScale
          : 1.0,
      strokeWidth: strokeWidth,
    );
  }

  @override
  bool shouldRepaint(covariant _FilmicBrandMarkPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.isActive != isActive ||
      oldDelegate.showMedallion != showMedallion ||
      oldDelegate.strokeWidth != strokeWidth;
}
