import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';

/// Authentic handcrafted vector icons and rangefinder canvas painters.
///
/// Features pure GPU-accelerated canvas vector rendering with zero external
/// dependencies, following the Leica M / Fujifilm X100 mechanical camera aesthetic.

// ---------------------------------------------------------------------------
// 1. Aperture Iris Icon & Painter (7-blade mechanical camera diaphragm)
// ---------------------------------------------------------------------------

/// Geometric constants for the 7-blade camera lens aperture diaphragm.
abstract final class ApertureIrisConstants {
  static const int bladeCount = 7;
  static const double defaultSize = 16.0;
  static const double minApertureF = 1.4;
  static const double maxApertureF = 22.0;

  // Relative geometry ratios normalized to icon radius (0.0 to 1.0).
  static const double outerRimRatio = 0.94;
  static const double outerRimStrokeRatio = 0.08;
  static const double bladePivotRadiusRatio = 0.88;
  static const double bladeStrokeWidth = 0.9;
  static const double bladeOverlapSpanRad = 1.35;
  static const double minPupilRatio = 0.16;
  static const double maxPupilRatio = 0.62;
  static const double defaultPupilRatio = 0.36;
  static const double bladeCurveCurvature = 0.28;

  // Colors
  static const Color metalSatin = Color(0xFFD4D7DC);
  static const Color bladeDarkFill = Color(0xFF16171B);
  static const Color bladeEdgeHighlight = Color(0x33FFFFFF);
}

/// An authentic 7-blade mechanical camera lens aperture diaphragm widget.
///
/// Renders curved overlapping iris blades forming a heptagonal optical pupil.
/// Supports customizable [size], [color], and optical aperture [fNumber].
class ApertureIrisIcon extends StatelessWidget {
  const ApertureIrisIcon({
    super.key,
    this.size = ApertureIrisConstants.defaultSize,
    this.color,
    this.fNumber,
  });

  /// Outer bounding diameter in logical pixels.
  final double size;

  /// Primary metal/diaphragm blade accent color.
  /// Defaults to [FilmicColors.silverHalidePrimary].
  final Color? color;

  /// Optional f-number (e.g. 1.4, 2.8, 8.0) used to drive pupil dilation.
  final double? fNumber;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size(size, size),
        painter: ApertureIrisPainter(
          color: effectiveColor,
          fNumber: fNumber,
        ),
      ),
    );
  }
}

/// Custom painter rendering a 7-blade mechanical aperture iris diaphragm.
class ApertureIrisPainter extends CustomPainter {
  const ApertureIrisPainter({
    required this.color,
    this.fNumber,
  });

  final Color color;
  final double? fNumber;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final radius = math.min(cx, cy);

    if (radius <= 0.0) {
      return;
    }

    final openingRatio = _resolveOpeningRatio(fNumber);
    final pupilRadius = radius * openingRatio;
    final outerRimRadius = radius * ApertureIrisConstants.outerRimRatio;

    // 1. Outer precision-machined lens collar rim.
    final rimPaint = Paint()
      ..color = color.withValues(alpha: 0.35)
      ..style = PaintingStyle.stroke
      ..strokeWidth = math.max(
        0.8,
        radius * ApertureIrisConstants.outerRimStrokeRatio,
      );
    canvas.drawCircle(Offset(cx, cy), outerRimRadius, rimPaint);

    // 2. Compute the 7 heptagonal pupil vertex positions.
    const n = ApertureIrisConstants.bladeCount;
    const deltaAngle = (math.pi * 2.0) / n;
    const startAngleOffset = -math.pi * 0.5;

    final pupilVertices = List<Offset>.generate(n, (i) {
      final angle = startAngleOffset + (i * deltaAngle);
      return Offset(
        cx + (pupilRadius * math.cos(angle)),
        cy + (pupilRadius * math.sin(angle)),
      );
    });

    final pivotVertices = List<Offset>.generate(n, (i) {
      final angle = startAngleOffset + (i * deltaAngle);
      final r = radius * ApertureIrisConstants.bladePivotRadiusRatio;
      return Offset(
        cx + (r * math.cos(angle)),
        cy + (r * math.sin(angle)),
      );
    });

    // 3. Draw the 7 curved overlapping iris blades.
    final bladeFillPaint = Paint()
      ..color = ApertureIrisConstants.bladeDarkFill
      ..style = PaintingStyle.fill;

    final bladeStrokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = ApertureIrisConstants.bladeStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final bladeHighlightPaint = Paint()
      ..color = ApertureIrisConstants.bladeEdgeHighlight
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.5;

    for (var i = 0; i < n; i++) {
      final nextIdx = (i + 1) % n;
      final pivot = pivotVertices[i];
      final nextPivot = pivotVertices[nextIdx];
      final pupilStart = pupilVertices[i];
      final pupilEnd = pupilVertices[nextIdx];

      final bladePath = Path()..moveTo(pivot.dx, pivot.dy);

      // Inward curve from outer pivot to inner pupil edge.
      final ctrlX1 = (pivot.dx + pupilStart.dx) * 0.5 +
          ((pupilStart.dy - pivot.dy) *
              ApertureIrisConstants.bladeCurveCurvature);
      final ctrlY1 = (pivot.dy + pupilStart.dy) * 0.5 -
          ((pupilStart.dx - pivot.dx) *
              ApertureIrisConstants.bladeCurveCurvature);
      bladePath.quadraticBezierTo(ctrlX1, ctrlY1, pupilStart.dx, pupilStart.dy);

      // Flat chord defining one facet of the heptagonal aperture opening.
      bladePath.lineTo(pupilEnd.dx, pupilEnd.dy);

      // Outward curve from pupil end to next outer pivot.
      final ctrlX2 = (pupilEnd.dx + nextPivot.dx) * 0.5 -
          ((nextPivot.dy - pupilEnd.dy) *
              ApertureIrisConstants.bladeCurveCurvature);
      final ctrlY2 = (pupilEnd.dy + nextPivot.dy) * 0.5 +
          ((nextPivot.dx - pupilEnd.dx) *
              ApertureIrisConstants.bladeCurveCurvature);
      bladePath.quadraticBezierTo(ctrlX2, ctrlY2, nextPivot.dx, nextPivot.dy);

      bladePath.close();

      canvas.drawPath(bladePath, bladeFillPaint);
      canvas.drawPath(bladePath, bladeStrokePaint);
      canvas.drawPath(bladePath, bladeHighlightPaint);
    }

    // 4. Subtle center pupil glow/opening accent ring.
    final pupilAccentPaint = Paint()
      ..color = color.withValues(alpha: 0.18)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.8;
    canvas.drawCircle(Offset(cx, cy), pupilRadius, pupilAccentPaint);
  }

  static double _resolveOpeningRatio(double? fNumber) {
    if (fNumber == null || fNumber <= 0.0) {
      return ApertureIrisConstants.defaultPupilRatio;
    }
    // High f-number (f/22) -> narrow pupil; low f-number (f/1.4) -> wide open.
    final clamped = fNumber.clamp(
      ApertureIrisConstants.minApertureF,
      ApertureIrisConstants.maxApertureF,
    );
    final t = (clamped - ApertureIrisConstants.minApertureF) /
        (ApertureIrisConstants.maxApertureF -
            ApertureIrisConstants.minApertureF);
    return ApertureIrisConstants.maxPupilRatio -
        (t *
            (ApertureIrisConstants.maxPupilRatio -
                ApertureIrisConstants.minPupilRatio));
  }

  @override
  bool shouldRepaint(covariant ApertureIrisPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.fNumber != fNumber;
}

// ---------------------------------------------------------------------------
// 2. Film Canister Icon & Painter (Vintage 35mm metal cassette silhouette)
// ---------------------------------------------------------------------------

/// Geometric constants for the vintage 35mm film canister silhouette.
abstract final class FilmCanisterConstants {
  static const double defaultSize = 20.0;
  static const double cassetteAspectWidth = 0.85;

  // Normalized proportions
  static const double spoolHeightRatio = 0.12;
  static const double spoolWidthRatio = 0.28;
  static const double capHeightRatio = 0.08;
  static const double capWidthRatio = 0.76;
  static const double bodyWidthRatio = 0.70;
  static const double accentBandHeightRatio = 0.24;
  static const double tongueWidthRatio = 0.28;
  static const double tongueHeightRatio = 0.44;
  static const double sprocketHoleWidthRatio = 0.07;
  static const double sprocketHoleHeightRatio = 0.10;

  // Default colors
  static const Color darkMetalBody = Color(0xFF18191E);
  static const Color silverRimCap = Color(0xFFD6DAE2);
  static const Color filmTongueEmulsion = Color(0xFF2A2B33);
}

/// Vintage 35mm film metal cassette silhouette widget.
///
/// Features knurled spool spindle, metal cassette caps, protruding 35mm film
/// tongue with sprocket hole, and a golden emulsion accent band.
class FilmCanisterIcon extends StatelessWidget {
  const FilmCanisterIcon({
    super.key,
    this.size = FilmCanisterConstants.defaultSize,
    this.color,
    this.accentColor,
  });

  /// Bounding size of the canister icon.
  final double size;

  /// Metal rim and cassette outline color.
  /// Defaults to [FilmicColors.silverHalidePrimary].
  final Color? color;

  /// Golden emulsion band accent color.
  /// Defaults to [FilmicColors.brassDialAccent].
  final Color? accentColor;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;

    return RepaintBoundary(
      child: CustomPaint(
        size: Size(size, size),
        painter: FilmCanisterPainter(
          color: effectiveColor,
          accentColor: effectiveAccent,
        ),
      ),
    );
  }
}

/// Custom painter for the vintage 35mm film cassette silhouette.
class FilmCanisterPainter extends CustomPainter {
  const FilmCanisterPainter({
    required this.color,
    required this.accentColor,
  });

  final Color color;
  final Color accentColor;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;

    if (w <= 0.0 || h <= 0.0) {
      return;
    }

    final spoolH = h * FilmCanisterConstants.spoolHeightRatio;
    final capH = h * FilmCanisterConstants.capHeightRatio;
    final bodyH = h - (spoolH + (capH * 2.0));
    final bodyW = w * FilmCanisterConstants.bodyWidthRatio;
    final capW = w * FilmCanisterConstants.capWidthRatio;
    final spoolW = w * FilmCanisterConstants.spoolWidthRatio;

    final canisterLeft = w * 0.05;
    final bodyTop = spoolH + capH;
    final bodyBottom = bodyTop + bodyH;

    // 1. Protruding film tongue / leader (right side of velvet trap).
    final tongueW = w * FilmCanisterConstants.tongueWidthRatio;
    final tongueH = h * FilmCanisterConstants.tongueHeightRatio;
    final tongueLeft = canisterLeft + bodyW - 1.0;
    final tongueTop = bodyTop + (bodyH * 0.22);

    final tonguePath = Path()
      ..moveTo(tongueLeft, tongueTop)
      ..lineTo(tongueLeft + tongueW, tongueTop)
      ..lineTo(tongueLeft + tongueW, tongueTop + tongueH)
      ..lineTo(tongueLeft, tongueTop + tongueH)
      ..close();

    final tongueFill = Paint()
      ..color = FilmCanisterConstants.filmTongueEmulsion
      ..style = PaintingStyle.fill;
    final tongueBorder = Paint()
      ..color = color.withValues(alpha: 0.6)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.8;

    canvas.drawPath(tonguePath, tongueFill);
    canvas.drawPath(tonguePath, tongueBorder);

    // Micro sprocket hole on the film tongue.
    final spw = w * FilmCanisterConstants.sprocketHoleWidthRatio;
    final sph = h * FilmCanisterConstants.sprocketHoleHeightRatio;
    final spRect = Rect.fromLTWH(
      tongueLeft + (tongueW * 0.45),
      tongueTop + (tongueH * 0.20),
      spw,
      sph,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(spRect, const Radius.circular(0.8)),
      Paint()
        ..color = FilmicColors.obsidianChassis
        ..style = PaintingStyle.fill,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(spRect, const Radius.circular(0.8)),
      Paint()
        ..color = color.withValues(alpha: 0.4)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.5,
    );

    // 2. Knurled spool spindle (top-center).
    final spoolLeft = canisterLeft + ((capW - spoolW) * 0.5);
    final spoolRect = Rect.fromLTWH(spoolLeft, 0.0, spoolW, spoolH + 1.0);
    canvas.drawRRect(
      RRect.fromRectAndRadius(spoolRect, const Radius.circular(1.0)),
      Paint()
        ..color = color.withValues(alpha: 0.85)
        ..style = PaintingStyle.fill,
    );
    // Spool core center notch
    canvas.drawLine(
      Offset(spoolLeft + (spoolW * 0.5), 1.0),
      Offset(spoolLeft + (spoolW * 0.5), spoolH - 1.0),
      Paint()
        ..color = FilmicColors.obsidianChassis
        ..strokeWidth = 0.8,
    );

    // 3. Cylindrical metal canister body.
    final bodyRect = Rect.fromLTWH(canisterLeft, bodyTop, bodyW, bodyH);
    canvas.drawRRect(
      RRect.fromRectAndRadius(bodyRect, const Radius.circular(1.5)),
      Paint()
        ..color = FilmCanisterConstants.darkMetalBody
        ..style = PaintingStyle.fill,
    );

    // 4. Golden emulsion accent band.
    final bandH = bodyH * FilmCanisterConstants.accentBandHeightRatio;
    final bandTop = bodyTop + ((bodyH - bandH) * 0.5);
    final bandRect = Rect.fromLTWH(canisterLeft, bandTop, bodyW, bandH);
    canvas.drawRect(
      bandRect,
      Paint()
        ..color = accentColor.withValues(alpha: 0.90)
        ..style = PaintingStyle.fill,
    );

    // Micro DX barcode ticks on the golden accent band.
    final tickPaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.75)
      ..strokeWidth = 0.8;
    canvas.drawLine(
      Offset(canisterLeft + (bodyW * 0.28), bandTop + 1.0),
      Offset(canisterLeft + (bodyW * 0.28), bandTop + bandH - 1.0),
      tickPaint,
    );
    canvas.drawLine(
      Offset(canisterLeft + (bodyW * 0.44), bandTop + 1.0),
      Offset(canisterLeft + (bodyW * 0.44), bandTop + bandH - 1.0),
      tickPaint,
    );
    canvas.drawLine(
      Offset(canisterLeft + (bodyW * 0.60), bandTop + 1.0),
      Offset(canisterLeft + (bodyW * 0.60), bandTop + bandH - 1.0),
      tickPaint,
    );

    // Canister body border outline.
    canvas.drawRRect(
      RRect.fromRectAndRadius(bodyRect, const Radius.circular(1.5)),
      Paint()
        ..color = color.withValues(alpha: 0.75)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.8,
    );

    // 5. Metal End-Caps (top and bottom rims).
    final capLeft = canisterLeft + ((bodyW - capW) * 0.5);
    final topCapRect = Rect.fromLTWH(capLeft, spoolH, capW, capH);
    final bottomCapRect = Rect.fromLTWH(capLeft, bodyBottom, capW, capH);

    final capFill = Paint()
      ..color = FilmCanisterConstants.silverRimCap
      ..style = PaintingStyle.fill;
    final capBorder = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.8;

    for (final rect in <Rect>[topCapRect, bottomCapRect]) {
      canvas.drawRRect(
        RRect.fromRectAndRadius(rect, const Radius.circular(1.0)),
        capFill,
      );
      canvas.drawRRect(
        RRect.fromRectAndRadius(rect, const Radius.circular(1.0)),
        capBorder,
      );
    }
  }

  @override
  bool shouldRepaint(covariant FilmCanisterPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.accentColor != accentColor;
}

// ---------------------------------------------------------------------------
// 3. Rangefinder Framelines Painter (Optical brightline brackets & ticks)
// ---------------------------------------------------------------------------

/// Geometric constants for the optical rangefinder framelines.
abstract final class RangefinderFramelinesConstants {
  static const double defaultInset = LayoutConstants.rangefinderBrightlineInset;
  static const double defaultCornerLength =
      LayoutConstants.rangefinderCornerBracketLength;
  static const double defaultParallaxTick =
      LayoutConstants.rangefinderParallaxTickLength;
  static const double defaultStrokeWidth = 1.15;
  static const double centerIndexTickHalfLength = 8.0;
  static const double centerIndexTickDepth = 4.0;
}

/// Ultra-crisp optical brightline corner brackets (`⌜ ⌝ ⌞ ⌟`) and subtle
/// rangefinder parallax alignment ticks painter.
class RangefinderFramelinesPainter extends CustomPainter {
  const RangefinderFramelinesPainter({
    this.color = FilmicColors.silverHalidePrimary,
    this.inset = RangefinderFramelinesConstants.defaultInset,
    this.bracketLength = RangefinderFramelinesConstants.defaultCornerLength,
    this.parallaxTick = RangefinderFramelinesConstants.defaultParallaxTick,
    this.strokeWidth = RangefinderFramelinesConstants.defaultStrokeWidth,
    this.showCenterIndexTicks = true,
  });

  final Color color;
  final double inset;
  final double bracketLength;
  final double parallaxTick;
  final double strokeWidth;
  final bool showCenterIndexTicks;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;

    final left = inset;
    final top = inset;
    final right = w - inset;
    final bottom = h - inset;

    if (right - left < bracketLength * 2.0 ||
        bottom - top < bracketLength * 2.0) {
      return;
    }

    final brightlinePaint = Paint()
      ..color = color.withValues(alpha: 0.65)
      ..strokeWidth = strokeWidth
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.square;

    final arm = bracketLength;
    final tick = parallaxTick;

    // Top-Left L-bracket (`⌜`) + Leica parallax compensation notch
    canvas.drawLine(Offset(left, top), Offset(left + arm, top), brightlinePaint);
    canvas.drawLine(Offset(left, top), Offset(left, top + arm), brightlinePaint);
    canvas.drawLine(
      Offset(left + arm, top),
      Offset(left + arm, top + tick),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(left, top + arm),
      Offset(left + tick, top + arm),
      brightlinePaint,
    );

    // Top-Right L-bracket (`⌝`)
    canvas.drawLine(
      Offset(right - arm, top),
      Offset(right, top),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(right, top),
      Offset(right, top + arm),
      brightlinePaint,
    );

    // Bottom-Left L-bracket (`⌞`)
    canvas.drawLine(
      Offset(left, bottom - arm),
      Offset(left, bottom),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(left, bottom),
      Offset(left + arm, bottom),
      brightlinePaint,
    );

    // Bottom-Right L-bracket (`⌟`) + Leica parallax compensation notch
    canvas.drawLine(
      Offset(right - arm, bottom),
      Offset(right, bottom),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(right, bottom - arm),
      Offset(right, bottom),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(right - arm, bottom),
      Offset(right - arm, bottom - tick),
      brightlinePaint,
    );
    canvas.drawLine(
      Offset(right, bottom - arm),
      Offset(right - tick, bottom - arm),
      brightlinePaint,
    );

    // Top-center & bottom-center optical frameline index ticks
    if (showCenterIndexTicks) {
      final cx = w * 0.5;
      const halfLen =
          RangefinderFramelinesConstants.centerIndexTickHalfLength;
      const depth = RangefinderFramelinesConstants.centerIndexTickDepth;

      canvas.drawLine(
        Offset(cx - halfLen, top),
        Offset(cx + halfLen, top),
        brightlinePaint,
      );
      canvas.drawLine(
        Offset(cx, top),
        Offset(cx, top + depth),
        brightlinePaint,
      );

      canvas.drawLine(
        Offset(cx - halfLen, bottom),
        Offset(cx + halfLen, bottom),
        brightlinePaint,
      );
      canvas.drawLine(
        Offset(cx, bottom),
        Offset(cx, bottom - depth),
        brightlinePaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant RangefinderFramelinesPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.inset != inset ||
      oldDelegate.bracketLength != bracketLength ||
      oldDelegate.parallaxTick != parallaxTick ||
      oldDelegate.strokeWidth != strokeWidth ||
      oldDelegate.showCenterIndexTicks != showCenterIndexTicks;
}

// ---------------------------------------------------------------------------
// 4. Minimalist Battery & Storage Telemetry Vector Indicators
// ---------------------------------------------------------------------------

/// Subtle, minimalist rangefinder battery vector icon.
class RangefinderBatteryIcon extends StatelessWidget {
  const RangefinderBatteryIcon({
    super.key,
    this.level = 0.98,
    this.color = FilmicColors.silverHalidePrimary,
    this.width = 16.0,
    this.height = 9.0,
  });

  final double level;
  final Color color;
  final double width;
  final double height;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size(width, height),
        painter: _RangefinderBatteryPainter(
          level: level,
          color: color,
        ),
      ),
    );
  }
}

class _RangefinderBatteryPainter extends CustomPainter {
  const _RangefinderBatteryPainter({
    required this.level,
    required this.color,
  });

  final double level;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    const terminalW = 1.5;
    final bodyW = w - terminalW - 1.0;

    // Battery outer casing
    final bodyRect = Rect.fromLTWH(0.0, 0.0, bodyW, h);
    canvas.drawRRect(
      RRect.fromRectAndRadius(bodyRect, const Radius.circular(1.5)),
      Paint()
        ..color = color.withValues(alpha: 0.6)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.9,
    );

    // Battery positive terminal nipple on right
    final nippleH = h * 0.44;
    final nippleY = (h - nippleH) * 0.5;
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(bodyW + 0.5, nippleY, terminalW, nippleH),
        const Radius.circular(0.5),
      ),
      Paint()
        ..color = color.withValues(alpha: 0.6)
        ..style = PaintingStyle.fill,
    );

    // Internal charge level bar
    final clampedLevel = level.clamp(0.0, 1.0);
    final fillW = (bodyW - 3.0) * clampedLevel;
    if (fillW > 0.5) {
      final fillRect = Rect.fromLTWH(1.5, 1.5, fillW, h - 3.0);
      canvas.drawRRect(
        RRect.fromRectAndRadius(fillRect, const Radius.circular(0.8)),
        Paint()
          ..color = clampedLevel < 0.20
              ? FilmicColors.safelightRedAccent
              : color.withValues(alpha: 0.85)
          ..style = PaintingStyle.fill,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _RangefinderBatteryPainter oldDelegate) =>
      oldDelegate.level != level || oldDelegate.color != color;
}
