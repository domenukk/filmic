import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/film_format_gauge_enum.dart';
import '../models/optical_enums.dart';
import '../theme/filmic_colors.dart';

/// Geometric constants for [AspectFrameVectorIcon] proportional gate glyphs.
abstract final class AspectFrameIconConstants {
  static const double defaultSize = LayoutConstants.space12;
  static const double strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth;
  static const double minReadableRatio = 0.62;
  static const double maxReadableRatio = 2.65;
  static const double boxPaddingRatio = 0.10;
  static const double cornerRadiusRatio = 0.11;
  static const double openGateBracketFraction = 0.30;
  static const double openGateAspectRatio = 4.0 / 3.0;
  static const double super8AspectRatio = 5.79 / 4.01;
  static const double halfFrameAspectRatio = 18.0 / 24.0;
  static const double fullFrame35AspectRatio = 36.0 / 24.0;
  static const double medium645AspectRatio = 56.0 / 41.5;
  static const double medium6x7AspectRatio = 70.0 / 56.0;
  static const double large4x5AspectRatio = 5.0 / 4.0;
  static const double super8ScaleFactor = 0.72;
  static const double halfFrameScaleFactor = 0.84;
  static const double fullFrameScaleFactor = 0.90;
  static const double medium645ScaleFactor = 0.94;
  static const double medium6x7ScaleFactor = 0.98;
  static const double largeFormatScaleFactor = 1.0;
  static const double sheetFilmNotchRatio = 0.22;
}

/// Visual framing adornment rendered on an [AspectFrameVectorIcon].
enum AspectFrameGlyphStyle {
  /// Solid hairline rectangle scaled to the target width-to-height ratio.
  closedGate,

  /// Four brightline corner brackets signifying an uncropped open/auto gate.
  openGateBrackets,

  /// Full-gate sheet film frame with a subtle top-right holder registration notch.
  sheetFilmGate,
}

/// Crisp, minimal hairline micro-SVG rendering a proportional photographic
/// aspect-ratio or physical film-format gate rectangle.
class AspectFrameVectorIcon extends StatelessWidget {
  const AspectFrameVectorIcon({
    super.key,
    required this.aspectRatio,
    this.scaleFactor = AspectFrameIconConstants.largeFormatScaleFactor,
    this.style = AspectFrameGlyphStyle.closedGate,
    this.size = AspectFrameIconConstants.defaultSize,
    this.color,
  });

  /// Creates a proportional gate icon for a [FramingAspectRatio] pill.
  factory AspectFrameVectorIcon.forAspect(
    FramingAspectRatio aspect, {
    Key? key,
    double size = AspectFrameIconConstants.defaultSize,
    Color? color,
  }) {
    final isOpen = aspect == FramingAspectRatio.openGate;
    return AspectFrameVectorIcon(
      key: key,
      aspectRatio: isOpen
          ? AspectFrameIconConstants.openGateAspectRatio
          : aspect.targetAspect,
      style: isOpen
          ? AspectFrameGlyphStyle.openGateBrackets
          : AspectFrameGlyphStyle.closedGate,
      size: size,
      color: color,
    );
  }

  /// Creates a proportional physical gate icon for a [FilmFormatGaugeOption] pill.
  factory AspectFrameVectorIcon.forFilmGauge(
    FilmFormatGaugeOption gauge, {
    Key? key,
    double size = AspectFrameIconConstants.defaultSize,
    Color? color,
  }) {
    final (double ratio, double scale, AspectFrameGlyphStyle style) =
        switch (gauge) {
      FilmFormatGaugeOption.stockDefault => (
          AspectFrameIconConstants.fullFrame35AspectRatio,
          AspectFrameIconConstants.fullFrameScaleFactor,
          AspectFrameGlyphStyle.openGateBrackets,
        ),
      FilmFormatGaugeOption.super8 => (
          AspectFrameIconConstants.super8AspectRatio,
          AspectFrameIconConstants.super8ScaleFactor,
          AspectFrameGlyphStyle.closedGate,
        ),
      FilmFormatGaugeOption.halfFrame18x24 => (
          AspectFrameIconConstants.halfFrameAspectRatio,
          AspectFrameIconConstants.halfFrameScaleFactor,
          AspectFrameGlyphStyle.closedGate,
        ),
      FilmFormatGaugeOption.fullFrame35mm => (
          AspectFrameIconConstants.fullFrame35AspectRatio,
          AspectFrameIconConstants.fullFrameScaleFactor,
          AspectFrameGlyphStyle.closedGate,
        ),
      FilmFormatGaugeOption.medium6x45 => (
          AspectFrameIconConstants.medium645AspectRatio,
          AspectFrameIconConstants.medium645ScaleFactor,
          AspectFrameGlyphStyle.closedGate,
        ),
      FilmFormatGaugeOption.medium6x7 => (
          AspectFrameIconConstants.medium6x7AspectRatio,
          AspectFrameIconConstants.medium6x7ScaleFactor,
          AspectFrameGlyphStyle.closedGate,
        ),
      FilmFormatGaugeOption.large4x5 => (
          AspectFrameIconConstants.large4x5AspectRatio,
          AspectFrameIconConstants.largeFormatScaleFactor,
          AspectFrameGlyphStyle.sheetFilmGate,
        ),
    };
    return AspectFrameVectorIcon(
      key: key,
      aspectRatio: ratio,
      scaleFactor: scale,
      style: style,
      size: size,
      color: color,
    );
  }

  final double aspectRatio;
  final double scaleFactor;
  final AspectFrameGlyphStyle style;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: AspectFrameVectorPainter(
          aspectRatio: aspectRatio,
          scaleFactor: scaleFactor,
          style: style,
          color: effectiveColor,
        ),
      ),
    );
  }
}

/// Painter for [AspectFrameVectorIcon].
class AspectFrameVectorPainter extends CustomPainter {
  const AspectFrameVectorPainter({
    required this.aspectRatio,
    required this.scaleFactor,
    required this.style,
    required this.color,
  });

  final double aspectRatio;
  final double scaleFactor;
  final AspectFrameGlyphStyle style;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final clampedRatio = aspectRatio.clamp(
      AspectFrameIconConstants.minReadableRatio,
      AspectFrameIconConstants.maxReadableRatio,
    );
    final usableW =
        size.width * (1.0 - AspectFrameIconConstants.boxPaddingRatio * 2.0);
    final usableH =
        size.height * (1.0 - AspectFrameIconConstants.boxPaddingRatio * 2.0);
    final clampedScale = scaleFactor.clamp(0.5, 1.0);
    final maxW = usableW * clampedScale;
    final maxH = usableH * clampedScale;

    final double frameW;
    final double frameH;
    if (clampedRatio >= 1.0) {
      frameW = maxW;
      frameH = (maxW / clampedRatio).clamp(0.0, maxH);
    } else {
      frameH = maxH;
      frameW = (maxH * clampedRatio).clamp(0.0, maxW);
    }

    final rect = Rect.fromCenter(
      center: Offset(size.width * 0.5, size.height * 0.5),
      width: frameW,
      height: frameH,
    );
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = AspectFrameIconConstants.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (style) {
      case AspectFrameGlyphStyle.closedGate:
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            rect,
            Radius.circular(
              size.shortestSide * AspectFrameIconConstants.cornerRadiusRatio,
            ),
          ),
          stroke,
        );
      case AspectFrameGlyphStyle.openGateBrackets:
        _drawCornerBrackets(canvas, rect, stroke);
      case AspectFrameGlyphStyle.sheetFilmGate:
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            rect,
            Radius.circular(
              size.shortestSide * AspectFrameIconConstants.cornerRadiusRatio,
            ),
          ),
          stroke,
        );
        final notch =
            rect.shortestSide * AspectFrameIconConstants.sheetFilmNotchRatio;
        canvas.drawLine(
          Offset(rect.right - notch, rect.top),
          Offset(rect.right, rect.top + notch),
          stroke,
        );
    }
  }

  static void _drawCornerBrackets(Canvas canvas, Rect rect, Paint stroke) {
    final arm =
        rect.shortestSide * AspectFrameIconConstants.openGateBracketFraction;
    final path = Path()
      ..moveTo(rect.left, rect.top + arm)
      ..lineTo(rect.left, rect.top)
      ..lineTo(rect.left + arm, rect.top)
      ..moveTo(rect.right - arm, rect.top)
      ..lineTo(rect.right, rect.top)
      ..lineTo(rect.right, rect.top + arm)
      ..moveTo(rect.left, rect.bottom - arm)
      ..lineTo(rect.left, rect.bottom)
      ..lineTo(rect.left + arm, rect.bottom)
      ..moveTo(rect.right - arm, rect.bottom)
      ..lineTo(rect.right, rect.bottom)
      ..lineTo(rect.right, rect.bottom - arm);
    canvas.drawPath(path, stroke);
  }

  @override
  bool shouldRepaint(covariant AspectFrameVectorPainter oldDelegate) =>
      oldDelegate.aspectRatio != aspectRatio ||
      oldDelegate.scaleFactor != scaleFactor ||
      oldDelegate.style != style ||
      oldDelegate.color != color;
}
