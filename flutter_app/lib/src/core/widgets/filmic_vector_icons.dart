import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_spectral_and_lut_vector_icons.dart';

export 'filmic_action_vector_icons.dart';
export 'filmic_aspect_frame_vector_icon.dart';
export 'filmic_brand_mark_vector_icon.dart';
export 'filmic_camera_mode_vector_icons.dart';
export 'filmic_editor_vector_icons.dart';
export 'filmic_export_prune_vector_icons.dart';
export 'filmic_filter_vector_icons.dart';
export 'filmic_frosted_overlay_surface.dart';
export 'filmic_grading_tool_icons.dart';
export 'filmic_lab_vector_icons.dart';
export 'filmic_pro_tools_vector_icons.dart';
export 'filmic_recipe_vector_icons.dart';
export 'studio_sideways_rotation_stage.dart';

/// Monochrome hairline circle-`?` custom vector icon for quiet inline Settings
/// and tool explanations without Material icon font bloat.
class InfoCircleVectorIcon extends StatelessWidget {
  const InfoCircleVectorIcon({
    super.key,
    this.size = LayoutConstants.settingsInfoIconSize,
    this.color = FilmicColors.seleniumSecondary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: FilmicHairlineSvgGlyph(
        svgPathData: FilmicSpectralAndLutSvgPaths.infoQuestionPath,
        size: size,
        color: color,
      ),
    );
  }
}

/// Authentic handcrafted vector icons and rangefinder canvas painters.
///
/// Features pure GPU-accelerated canvas vector rendering with zero external
/// dependencies, following the Rangefinder mechanical camera aesthetic.

// ---------------------------------------------------------------------------
// 1. Aperture Iris Icon & Painter (Circular + Polygonal 5..9-blade diaphragm)
// ---------------------------------------------------------------------------

/// Geometric constants for the camera lens aperture diaphragm.
abstract final class ApertureIrisConstants {
  static const int bladeCount = 7;
  static const int minPolygonBladeCount = 3;
  static const double defaultSize = 16.0;
  static const double minApertureF = 1.4;
  static const double maxApertureF = 22.0;

  // Relative geometry ratios normalized to icon radius (0.0 to 1.0).
  static const double outerRimRatio = 0.94;
  static const double outerRimStrokeRatio = 0.08;
  static const double bladePivotRadiusRatio = 0.88;
  static const double bladeStrokeWidth = 0.9;
  static const double circularPupilStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double minPupilRatio = 0.16;
  static const double maxPupilRatio = 0.62;
  static const double defaultPupilRatio = 0.36;
  static const double circularPupilRatio = 0.50;
  static const double bladeCurveCurvature = 0.28;

  // Colors
  static const Color bladeDarkFill = Color(0xFF16171B);
  static const Color bladeEdgeHighlight = Color(0x33FFFFFF);
}

/// An authentic mechanical camera lens aperture diaphragm widget.
///
/// Renders a true circular optical pupil when [bladeCount] is `0` (`< 3`) and
/// curved overlapping iris blades forming an `N`-gon (`5, 6, 7, 8, 9`) pupil
/// otherwise. Supports customizable [size], [color], and [fNumber].
class ApertureIrisIcon extends StatelessWidget {
  const ApertureIrisIcon({
    super.key,
    this.size = ApertureIrisConstants.defaultSize,
    this.color,
    this.fNumber,
    this.bladeCount = ApertureIrisConstants.bladeCount,
  });

  /// Outer bounding diameter in logical pixels.
  final double size;

  /// Primary metal/diaphragm blade accent color.
  /// Defaults to [FilmicColors.silverHalidePrimary].
  final Color? color;

  /// Optional f-number (e.g. 1.4, 2.8, 8.0) used to drive pupil dilation.
  final double? fNumber;

  /// Diaphragm blade count (`0` for Circular Iris, `5..9` for polygonal iris).
  final int bladeCount;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size(size, size),
        painter: ApertureIrisPainter(
          color: effectiveColor,
          fNumber: fNumber,
          bladeCount: bladeCount,
        ),
      ),
    );
  }
}

/// Custom painter rendering a circular (`0`) or `N`-blade (`5..9`) aperture iris.
class ApertureIrisPainter extends CustomPainter {
  const ApertureIrisPainter({
    required this.color,
    this.fNumber,
    this.bladeCount = ApertureIrisConstants.bladeCount,
  });

  final Color color;
  final double? fNumber;
  final int bladeCount;

  void _drawBlades(
    Canvas canvas,
    List<Offset> pivotVertices,
    List<Offset> pupilVertices,
    int n,
  ) {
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
      final ctrlX1 =
          (pivot.dx + pupilStart.dx) * 0.5 +
          ((pupilStart.dy - pivot.dy) *
              ApertureIrisConstants.bladeCurveCurvature);
      final ctrlY1 =
          (pivot.dy + pupilStart.dy) * 0.5 -
          ((pupilStart.dx - pivot.dx) *
              ApertureIrisConstants.bladeCurveCurvature);
      bladePath.quadraticBezierTo(ctrlX1, ctrlY1, pupilStart.dx, pupilStart.dy);

      // Flat chord defining one facet of the heptagonal aperture opening.
      bladePath.lineTo(pupilEnd.dx, pupilEnd.dy);

      // Outward curve from pupil end to next outer pivot.
      final ctrlX2 =
          (pupilEnd.dx + nextPivot.dx) * 0.5 -
          ((nextPivot.dy - pupilEnd.dy) *
              ApertureIrisConstants.bladeCurveCurvature);
      final ctrlY2 =
          (pupilEnd.dy + nextPivot.dy) * 0.5 +
          ((nextPivot.dx - pupilEnd.dx) *
              ApertureIrisConstants.bladeCurveCurvature);
      bladePath.quadraticBezierTo(ctrlX2, ctrlY2, nextPivot.dx, nextPivot.dy);

      bladePath.close();

      canvas.drawPath(bladePath, bladeFillPaint);
      canvas.drawPath(bladePath, bladeStrokePaint);
      canvas.drawPath(bladePath, bladeHighlightPaint);
    }
  }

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
      ..color = color.withValues(alpha: 0.42)
      ..style = PaintingStyle.stroke
      ..strokeWidth = math.max(
        0.8,
        radius * ApertureIrisConstants.outerRimStrokeRatio,
      );
    canvas.drawCircle(Offset(cx, cy), outerRimRadius, rimPaint);

    if (bladeCount < ApertureIrisConstants.minPolygonBladeCount) {
      final circularPupilR = fNumber == null
          ? radius * ApertureIrisConstants.circularPupilRatio
          : pupilRadius;
      final annulus = Path()
        ..fillType = PathFillType.evenOdd
        ..addOval(
          Rect.fromCircle(center: Offset(cx, cy), radius: outerRimRadius),
        )
        ..addOval(
          Rect.fromCircle(center: Offset(cx, cy), radius: circularPupilR),
        );
      canvas.drawPath(
        annulus,
        Paint()
          ..color = ApertureIrisConstants.bladeDarkFill
          ..style = PaintingStyle.fill,
      );
      canvas.drawCircle(
        Offset(cx, cy),
        circularPupilR,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = ApertureIrisConstants.circularPupilStrokeWidth,
      );
      return;
    }

    // 2. Compute the N-gon pupil vertex positions.
    final n = bladeCount;
    final pupilVertices = _regularPolygonVertices(cx, cy, pupilRadius, n);
    final pivotVertices = _regularPolygonVertices(
      cx,
      cy,
      radius * ApertureIrisConstants.bladePivotRadiusRatio,
      n,
    );

    // 3. Draw the N curved overlapping iris blades.
    _drawBlades(canvas, pivotVertices, pupilVertices, n);

    // 4. Subtle center pupil glow/opening accent ring.
    final pupilAccentPaint = Paint()
      ..color = color.withValues(alpha: 0.18)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.8;
    canvas.drawCircle(Offset(cx, cy), pupilRadius, pupilAccentPaint);
  }

  static List<Offset> _regularPolygonVertices(
    double cx,
    double cy,
    double r,
    int count,
  ) {
    final deltaAngle = (math.pi * 2.0) / count;
    const startAngleOffset = -math.pi * 0.5;
    return List<Offset>.generate(count, (i) {
      final angle = startAngleOffset + (i * deltaAngle);
      return Offset(cx + (r * math.cos(angle)), cy + (r * math.sin(angle)));
    });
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
    final t =
        (clamped - ApertureIrisConstants.minApertureF) /
        (ApertureIrisConstants.maxApertureF -
            ApertureIrisConstants.minApertureF);
    return ApertureIrisConstants.maxPupilRatio -
        (t *
            (ApertureIrisConstants.maxPupilRatio -
                ApertureIrisConstants.minPupilRatio));
  }

  @override
  bool shouldRepaint(covariant ApertureIrisPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.fNumber != fNumber ||
      oldDelegate.bladeCount != bladeCount;
}

// ---------------------------------------------------------------------------
// 2. Frame Stack Vector Icon & Painter (Monochrome rangefinder gallery stack)
// ---------------------------------------------------------------------------

/// Geometric constants for the monochrome minimal frame-stack gallery icon.
abstract final class FrameStackIconConstants {
  static const double defaultSize = 20.0;
  static const double frontLeftRatio = 0.12;
  static const double frontTopRatio = 0.28;
  static const double frontWidthRatio = 0.62;
  static const double frontHeightRatio = 0.54;
  static const double backOffsetXRatio = 0.14;
  static const double backOffsetYRatio = -0.12;
  static const double cornerRadiusRatio = 0.09;
  static const double primaryStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double secondaryStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double secondaryStrokeAlpha = 0.72;
}

/// Crisp, monochrome rangefinder minimal geometric frame-stack vector icon
/// representing the captured gallery roll without cartoon colors.
class FrameStackVectorIcon extends StatelessWidget {
  const FrameStackVectorIcon({
    super.key,
    this.size = FrameStackIconConstants.defaultSize,
    this.color,
  });

  /// Bounding size of the frame-stack icon.
  final double size;

  /// Monochrome stroke color. Defaults to [FilmicColors.silverHalidePrimary].
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FrameStackVectorPainter(color: effectiveColor),
      ),
    );
  }
}

/// Custom painter rendering two cleanly offset monochrome photographic frames.
class FrameStackVectorPainter extends CustomPainter {
  const FrameStackVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0.0 || h <= 0.0) {
      return;
    }

    final frontRect = Rect.fromLTWH(
      w * FrameStackIconConstants.frontLeftRatio,
      h * FrameStackIconConstants.frontTopRatio,
      w * FrameStackIconConstants.frontWidthRatio,
      h * FrameStackIconConstants.frontHeightRatio,
    );
    final backRect = frontRect.shift(
      Offset(
        w * FrameStackIconConstants.backOffsetXRatio,
        h * FrameStackIconConstants.backOffsetYRatio,
      ),
    );
    final cornerRadius = Radius.circular(
      w * FrameStackIconConstants.cornerRadiusRatio,
    );

    // Clip out the front frame interior so the stacked rear frame never bleeds through.
    final rearClip = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()..addRRect(
        RRect.fromRectAndRadius(frontRect.inflate(1.2), cornerRadius),
      ),
    );
    final backPaint = Paint()
      ..color = color.withValues(
        alpha: FrameStackIconConstants.secondaryStrokeAlpha,
      )
      ..style = PaintingStyle.stroke
      ..strokeWidth = FrameStackIconConstants.secondaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.save();
    canvas.clipPath(rearClip);
    canvas.drawRRect(
      RRect.fromRectAndRadius(backRect, cornerRadius),
      backPaint,
    );
    canvas.restore();

    final frontPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FrameStackIconConstants.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawRRect(
      RRect.fromRectAndRadius(frontRect, cornerRadius),
      frontPaint,
    );
  }

  @override
  bool shouldRepaint(covariant FrameStackVectorPainter oldDelegate) =>
      oldDelegate.color != color;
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
  static const double noParallaxTick = 0.0;
  static const double defaultStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double outerFrameStrokeWidth = 1.0;
  static const double croppedStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double defaultBrightlineAlpha = 0.46;
  static const double croppedBrightlineAlpha = 0.85;
  static const double centerIndexTickHalfLength = 8.0;
  static const double centerIndexTickDepth = 4.0;
}

/// Ultra-crisp optical brightline corner brackets (`⌜ ⌝ ⌞ ⌟`) and subtle
/// rangefinder parallax alignment ticks painter.
class RangefinderFramelinesPainter extends CustomPainter {
  const RangefinderFramelinesPainter({
    this.color = FilmicColors.silverHalidePrimary,
    this.inset = RangefinderFramelinesConstants.defaultInset,
    this.frameRect,
    this.bracketLength = RangefinderFramelinesConstants.defaultCornerLength,
    this.parallaxTick = RangefinderFramelinesConstants.defaultParallaxTick,
    this.strokeWidth = RangefinderFramelinesConstants.defaultStrokeWidth,
    this.showCenterIndexTicks = true,
    this.showBottomCenterTick = true,
    this.showBottomBrackets = true,
    this.showLeftBrackets = true,
    this.showRightBrackets = true,
  });

  final Color color;
  final double inset;
  final Rect? frameRect;
  final double bracketLength;
  final double parallaxTick;
  final double strokeWidth;
  final bool showCenterIndexTicks;
  final bool showBottomCenterTick;
  final bool showBottomBrackets;
  final bool showLeftBrackets;
  final bool showRightBrackets;

  void _drawCornerBrackets(
    Canvas canvas,
    double left,
    double top,
    double right,
    double bottom,
    Paint brightlinePaint,
  ) {
    final arm = bracketLength;
    final tick = parallaxTick;

    // Top-Left L-bracket (`⌜`) + parallax compensation notch
    if (showLeftBrackets) {
      canvas.drawLine(
        Offset(left, top),
        Offset(left + arm, top),
        brightlinePaint,
      );
      canvas.drawLine(
        Offset(left, top),
        Offset(left, top + arm),
        brightlinePaint,
      );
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
    }

    // Top-Right L-bracket (`⌝`)
    if (showRightBrackets) {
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
    }

    // Bottom-Left L-bracket (`⌞`)
    if (showBottomBrackets && showLeftBrackets) {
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
    }

    // Bottom-Right L-bracket (`⌟`) + parallax compensation notch
    if (showBottomBrackets && showRightBrackets) {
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
    }
  }

  void _drawCenterIndexTicks(
    Canvas canvas,
    double w,
    double top,
    double bottom,
    Paint brightlinePaint,
  ) {
    final cx = w * 0.5;
    const halfLen = RangefinderFramelinesConstants.centerIndexTickHalfLength;
    const depth = RangefinderFramelinesConstants.centerIndexTickDepth;

    canvas.drawLine(
      Offset(cx - halfLen, top),
      Offset(cx + halfLen, top),
      brightlinePaint,
    );
    canvas.drawLine(Offset(cx, top), Offset(cx, top + depth), brightlinePaint);

    if (showBottomBrackets && showBottomCenterTick) {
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
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;

    final left = frameRect?.left ?? inset;
    final top = frameRect?.top ?? inset;
    final right = frameRect?.right ?? (w - inset);
    final bottom = frameRect?.bottom ?? (h - inset);

    if (right - left < bracketLength * 2.0 ||
        bottom - top < bracketLength * 2.0) {
      return;
    }

    final brightlinePaint = Paint()
      ..color = color.withValues(alpha: 0.65)
      ..strokeWidth = strokeWidth
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.square;

    _drawCornerBrackets(canvas, left, top, right, bottom, brightlinePaint);

    if (showCenterIndexTicks) {
      _drawCenterIndexTicks(canvas, w, top, bottom, brightlinePaint);
    }
  }

  @override
  bool shouldRepaint(covariant RangefinderFramelinesPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.inset != inset ||
      oldDelegate.frameRect != frameRect ||
      oldDelegate.bracketLength != bracketLength ||
      oldDelegate.parallaxTick != parallaxTick ||
      oldDelegate.strokeWidth != strokeWidth ||
      oldDelegate.showCenterIndexTicks != showCenterIndexTicks ||
      oldDelegate.showBottomCenterTick != showBottomCenterTick ||
      oldDelegate.showBottomBrackets != showBottomBrackets ||
      oldDelegate.showLeftBrackets != showLeftBrackets ||
      oldDelegate.showRightBrackets != showRightBrackets;
}

// ---------------------------------------------------------------------------
// 4. Focus Reticle & Subject Tracking Bracket Painter (`⌜ ⌝ ⌞ ⌟` + `+`)
// ---------------------------------------------------------------------------

/// Paints optical corner brackets (`⌜ ⌝ ⌞ ⌟`) and a subtle center metering
/// crosshair (`+`) for the tap-to-focus reticle and AF subject tracking frame.
class FocusReticleBracketPainter extends CustomPainter {
  const FocusReticleBracketPainter({
    required this.color,
    this.bracketLength = 12.0,
    this.strokeWidth = LayoutConstants.vectorIconStrokeWidth,
    this.showCenterCrosshair = true,
  });

  final Color color;
  final double bracketLength;
  final double strokeWidth;
  final bool showCenterCrosshair;

  void _drawBrackets(Canvas canvas, Size size, Paint paint) {
    final w = size.width;
    final h = size.height;
    final arm = math.min(bracketLength, math.min(w, h) * 0.32);

    // Top-left `⌜`
    canvas.drawLine(Offset.zero, Offset(arm, 0.0), paint);
    canvas.drawLine(Offset.zero, Offset(0.0, arm), paint);

    // Top-right `⌝`
    canvas.drawLine(Offset(w - arm, 0.0), Offset(w, 0.0), paint);
    canvas.drawLine(Offset(w, 0.0), Offset(w, arm), paint);

    // Bottom-left `⌞`
    canvas.drawLine(Offset(0.0, h - arm), Offset(0.0, h), paint);
    canvas.drawLine(Offset(0.0, h), Offset(arm, h), paint);

    // Bottom-right `⌟`
    canvas.drawLine(Offset(w - arm, h), Offset(w, h), paint);
    canvas.drawLine(Offset(w, h - arm), Offset(w, h), paint);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }

    final shadowPaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65)
      ..strokeWidth = strokeWidth + 1.4
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.square;

    final mainPaint = Paint()
      ..color = color
      ..strokeWidth = strokeWidth
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.square;

    _drawBrackets(canvas, size, shadowPaint);
    _drawBrackets(canvas, size, mainPaint);

    if (showCenterCrosshair) {
      final cx = size.width * 0.5;
      final cy = size.height * 0.5;
      const crossHalf = 3.5;
      final crossPaint = Paint()
        ..color = color.withValues(alpha: 0.72)
        ..strokeWidth = 1.0
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(
        Offset(cx - crossHalf, cy),
        Offset(cx + crossHalf, cy),
        crossPaint,
      );
      canvas.drawLine(
        Offset(cx, cy - crossHalf),
        Offset(cx, cy + crossHalf),
        crossPaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant FocusReticleBracketPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.bracketLength != bracketLength ||
      oldDelegate.strokeWidth != strokeWidth ||
      oldDelegate.showCenterCrosshair != showCenterCrosshair;
}
