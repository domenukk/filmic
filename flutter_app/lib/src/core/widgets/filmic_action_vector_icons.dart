import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

export 'filmic_svg_path_specs.dart';

// ---------------------------------------------------------------------------
// 1. Film Lab Animated SVG Vector Icon (Emulsion Gate + Animated S-Curve)
// ---------------------------------------------------------------------------

/// Custom animated SVG vector icon for the Film Lab launcher button.
class FilmLabVectorIcon extends StatelessWidget {
  const FilmLabVectorIcon({
    super.key,
    this.size = 20.0,
    this.color,
    this.accentColor,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      durationMs: 220,
      painterBuilder: (progress) => FilmLabVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        animationProgress: progress,
      ),
    );
  }
}

/// Painter for [FilmLabVectorIcon] rendering Filmic's canonical borderless
/// cursive `ƒ` brand mark at uniform toolbar proportions and stroke weight.
class FilmLabVectorPainter extends CustomPainter {
  const FilmLabVectorPainter({
    required this.color,
    required this.accentColor,
    this.animationProgress = 0.0,
  });

  static const double _cursiveInsetScale = 0.94;
  static const double _cursiveActiveFlexUnits = 0.55;
  static const double _cursiveStemStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double _cursiveBarStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;

  final Color color;
  final Color accentColor;
  final double animationProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }

    // Canonical borderless cursive `ƒ` matching `filmic_app_icon.svg` — unified
    // across Viewfinder, Darkroom, Film Lab, and Settings with zero extra box.
    final clampedProgress = animationProgress.clamp(0.0, 1.0);
    final activeCurveColor = clampedProgress <= 0.0
        ? color
        : (Color.lerp(color, accentColor, clampedProgress) ?? color);
    final flex = _cursiveActiveFlexUnits * clampedProgress;
    final sx = w / FilmicSvgPathSpecs.viewBoxSize;
    final sy = h / FilmicSvgPathSpecs.viewBoxSize;
    final cx = w * 0.5;
    final cy = h * 0.5;

    canvas
      ..save()
      ..translate(cx, cy)
      ..scale(_cursiveInsetScale)
      ..translate(-cx, -cy);

    final curvePath = Path()
      ..moveTo(4.80 * sx, 19.65 * sy)
      ..cubicTo(
        (7.65 + flex) * sx,
        (21.10 + flex * 0.5) * sy,
        (9.46 + flex * 0.4) * sx,
        (19.15 + flex * 0.3) * sy,
        10.50 * sx,
        15.25 * sy,
      )
      ..lineTo(13.24 * sx, 8.75 * sy)
      ..cubicTo(
        (14.28 - flex * 0.4) * sx,
        (4.85 - flex * 0.3) * sy,
        (16.23 - flex) * sx,
        (2.90 - flex * 0.5) * sy,
        19.22 * sx,
        4.33 * sy,
      );
    canvas.drawPath(
      curvePath,
      Paint()
        ..color = activeCurveColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = _cursiveStemStrokeWidth / _cursiveInsetScale
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicSvgPathSpecs.filmicCursiveFCrossbarPath,
        size,
      ),
      Paint()
        ..color = activeCurveColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = _cursiveBarStrokeWidth / _cursiveInsetScale
        ..strokeCap = StrokeCap.round,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant FilmLabVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.animationProgress != animationProgress;
}

// ---------------------------------------------------------------------------
// 2. Camera Flip / Selfie Animated SVG Vector Icon (180° Optical Arc Rotation)
// ---------------------------------------------------------------------------

/// Custom animated SVG vector icon for flipping between Rear and Front cameras.
class CameraFlipVectorIcon extends StatelessWidget {
  const CameraFlipVectorIcon({
    super.key,
    this.size = 20.0,
    this.color,
    this.accentColor,
    this.isSelfieActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isSelfieActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isSelfieActive,
      durationMs: 240,
      curve: Curves.easeOutBack,
      painterBuilder: (progress) => CameraFlipVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        isSelfieActive: isSelfieActive,
        rotationProgress: progress,
      ),
    );
  }
}

/// Painter for [CameraFlipVectorIcon] rendering twin curved rotation arrows
/// around an optical lens pupil with animated $180^\circ$ flip rotation.
class CameraFlipVectorPainter extends CustomPainter {
  const CameraFlipVectorPainter({
    required this.color,
    required this.accentColor,
    required this.isSelfieActive,
    this.rotationProgress = 0.0,
  });

  final Color color;
  final Color accentColor;
  final bool isSelfieActive;
  final double rotationProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final r = math.min(cx, cy) * 0.76;
    if (r <= 0) {
      return;
    }

    final arcColor = Color.lerp(color, accentColor, rotationProgress) ?? color;
    final strokePaint = Paint()
      ..color = arcColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final rotAngle = rotationProgress * math.pi;
    final oval = Rect.fromCircle(center: Offset(cx, cy), radius: r);
    final startTop = -2.62 + rotAngle;
    const sweep = 2.22;
    canvas.drawArc(oval, startTop, sweep, false, strokePaint);
    final endTopAngle = startTop + sweep;
    final topTip = Offset(
      cx + r * math.cos(endTopAngle),
      cy + r * math.sin(endTopAngle),
    );
    FilmicSvgPathSpecs.drawArcArrowhead(
      canvas,
      topTip,
      endTopAngle + (math.pi * 0.5),
      r * 0.36,
      strokePaint,
    );

    final startBottom = 0.52 + rotAngle;
    canvas.drawArc(oval, startBottom, sweep, false, strokePaint);
    final endBottomAngle = startBottom + sweep;
    final bottomTip = Offset(
      cx + r * math.cos(endBottomAngle),
      cy + r * math.sin(endBottomAngle),
    );
    FilmicSvgPathSpecs.drawArcArrowhead(
      canvas,
      bottomTip,
      endBottomAngle + (math.pi * 0.5),
      r * 0.36,
      strokePaint,
    );

    final pupilPaint = Paint()
      ..color = isSelfieActive ? accentColor : color.withValues(alpha: 0.72)
      ..style = isSelfieActive ? PaintingStyle.fill : PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth;
    canvas.drawCircle(Offset(cx, cy), r * 0.28, pupilPaint);
  }

  @override
  bool shouldRepaint(covariant CameraFlipVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.isSelfieActive != isSelfieActive ||
      oldDelegate.rotationProgress != rotationProgress;
}

// ---------------------------------------------------------------------------
// 3. Draw Horizon Line, Mask Polarity (+/−) & Archive Lossless DNG Vector Icons
// ---------------------------------------------------------------------------

/// Minimalist two-endpoint tilted leveling line icon for `Draw Line` (distinct
/// from [AutoLevelVectorIcon]'s spirit-level plumb glyph).
class DrawHorizonLineVectorIcon extends StatelessWidget {
  const DrawHorizonLineVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _DrawHorizonLinePainter(color: effectiveColor),
      ),
    );
  }
}

class _DrawHorizonLinePainter extends CustomPainter {
  const _DrawHorizonLinePainter({required this.color});

  static const double _designBox = 24.0;
  static const double _anchorRadius = 2.4;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final scale = math.min(size.width, size.height) / _designBox;
    canvas.save();
    canvas.scale(scale, scale);
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    const leftAnchor = Offset(5.2, 16.4);
    const rightAnchor = Offset(18.8, 7.6);
    canvas.drawCircle(leftAnchor, _anchorRadius, stroke);
    canvas.drawCircle(rightAnchor, _anchorRadius, stroke);
    canvas.drawLine(
      const Offset(7.3, 15.0),
      const Offset(16.7, 9.0),
      stroke,
    );
    final refPaint = Paint()
      ..color = color.withValues(alpha: 0.45)
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(
      const Offset(4.2, 19.6),
      const Offset(19.8, 19.6),
      refPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _DrawHorizonLinePainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Crisp hairline `+` / `−` vector glyph for interactive mask seed polarity.
class MaskPolarityVectorIcon extends StatelessWidget {
  const MaskPolarityVectorIcon({
    super.key,
    required this.isSubtract,
    this.size = LayoutConstants.space12,
    this.color,
  });

  final bool isSubtract;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _MaskPolarityPainter(
          isSubtract: isSubtract,
          color: effectiveColor,
        ),
      ),
    );
  }
}

/// Hairline `+` vector icon for positive mask selection polarity.
class PolarityPlusVectorIcon extends MaskPolarityVectorIcon {
  const PolarityPlusVectorIcon({
    super.key,
    super.size = LayoutConstants.space12,
    super.color,
  }) : super(isSubtract: false);
}

/// Hairline `−` vector icon for negative mask subtraction polarity.
class PolarityMinusVectorIcon extends MaskPolarityVectorIcon {
  const PolarityMinusVectorIcon({
    super.key,
    super.size = LayoutConstants.space12,
    super.color,
  }) : super(isSubtract: true);
}

class _MaskPolarityPainter extends CustomPainter {
  const _MaskPolarityPainter({
    required this.isSubtract,
    required this.color,
  });

  static const double _armFraction = 0.30;

  final bool isSubtract;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final cx = size.width * LayoutConstants.verticalCenterRatio;
    final cy = size.height * LayoutConstants.verticalCenterRatio;
    final arm = math.min(size.width, size.height) * _armFraction;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(cx - arm, cy), Offset(cx + arm, cy), stroke);
    if (!isSubtract) {
      canvas.drawLine(Offset(cx, cy - arm), Offset(cx, cy + arm), stroke);
    }
  }

  @override
  bool shouldRepaint(covariant _MaskPolarityPainter oldDelegate) =>
      oldDelegate.isSubtract != isSubtract || oldDelegate.color != color;
}

/// Distinct archival box vector icon for `Archive Lossless DNG` (separate from
/// `RawNegativeSaveVectorIcon`).
class ArchiveLosslessDngVectorIcon extends StatelessWidget {
  const ArchiveLosslessDngVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ArchiveLosslessDngPainter(color: effectiveColor),
      ),
    );
  }
}

class _ArchiveLosslessDngPainter extends CustomPainter {
  const _ArchiveLosslessDngPainter({required this.color});

  static const String _boxAndLidPath = 'M 3.40 5.00 H 20.60 V 8.80 H 3.40 Z '
      'M 5.00 8.80 V 18.40 Q 5.00 19.60 6.20 19.60 '
      'H 17.80 Q 19.00 19.60 19.00 18.40 V 8.80';
  static const String _compressArrowsPath =
      'M 9.60 12.20 L 12.00 14.40 L 14.40 12.20 '
      'M 9.40 16.60 H 14.60';

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final primary = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final detail = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(_boxAndLidPath, size),
      primary,
    );
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(_compressArrowsPath, size),
      detail,
    );
  }

  @override
  bool shouldRepaint(covariant _ArchiveLosslessDngPainter oldDelegate) =>
      oldDelegate.color != color;
}

// ---------------------------------------------------------------------------
// 4. Split Compare (A/B) & Reset Recipe Animated SVG Vector Icons
// ---------------------------------------------------------------------------

/// Custom animated SVG vector icon for Before/After (`A/B`) split comparison.
class SplitCompareVectorIcon extends StatelessWidget {
  const SplitCompareVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => SplitCompareVectorPainter(
        color: effectiveColor,
        isActive: isActive,
        curtainProgress: progress,
      ),
    );
  }
}

/// Painter for [SplitCompareVectorIcon].
class SplitCompareVectorPainter extends CustomPainter {
  const SplitCompareVectorPainter({
    required this.color,
    required this.isActive,
    this.curtainProgress = 0.0,
  });

  final Color color;
  final bool isActive;
  final double curtainProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }

    final frameRect = RRect.fromRectAndRadius(
      Rect.fromLTWH(w * 0.15, h * 0.21, w * 0.70, h * 0.58),
      Radius.circular(w * 0.10),
    );
    final clampedProgress = curtainProgress.clamp(0.0, 1.0);
    final splitX = w * (0.50 + 0.05 * math.sin(clampedProgress * math.pi));
    if (clampedProgress > 0.01) {
      final leftHalf =
          Rect.fromLTWH(w * 0.15, h * 0.21, splitX - w * 0.15, h * 0.58);
      canvas.save();
      canvas.clipRRect(frameRect);
      canvas.drawRect(
        leftHalf,
        Paint()
          ..color = color.withValues(alpha: 0.22 * clampedProgress)
          ..style = PaintingStyle.fill,
      );
      canvas.restore();
    }

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawRRect(frameRect, strokePaint);
    canvas.drawLine(
      Offset(splitX, h * 0.14),
      Offset(splitX, h * 0.86),
      strokePaint,
    );
  }

  @override
  bool shouldRepaint(covariant SplitCompareVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.isActive != isActive ||
      oldDelegate.curtainProgress != curtainProgress;
}

/// Custom vector icon for resetting a film recipe to stock defaults.
class ResetRecipeVectorIcon extends StatelessWidget {
  const ResetRecipeVectorIcon({
    super.key,
    this.size = LayoutConstants.toolbarIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: ResetRecipeVectorPainter(color: effectiveColor),
      ),
    );
  }
}

/// Painter for [ResetRecipeVectorIcon].
class ResetRecipeVectorPainter extends CustomPainter {
  const ResetRecipeVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.52;
    final r = math.min(cx, cy) * 0.66;
    if (r <= 0) {
      return;
    }

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final oval = Rect.fromCircle(center: Offset(cx, cy), radius: r);
    const startAngle = -2.30;
    const sweepAngle = 4.65;
    canvas.drawArc(oval, startAngle, sweepAngle, false, strokePaint);

    final tip = Offset(
      cx + r * math.cos(startAngle),
      cy + r * math.sin(startAngle),
    );
    FilmicSvgPathSpecs.drawArcArrowhead(
      canvas,
      tip,
      startAngle - (math.pi * 0.5),
      r * 0.44,
      strokePaint,
      spread: 0.62,
    );
  }

  @override
  bool shouldRepaint(covariant ResetRecipeVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Custom SVG vector icon for the Back-to-Camera navigation chevron (`<`).
class BackChevronVectorIcon extends StatelessWidget {
  const BackChevronVectorIcon({
    super.key,
    this.size = LayoutConstants.toolbarIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: BackChevronVectorPainter(color: effectiveColor),
      ),
    );
  }
}

/// Painter for [BackChevronVectorIcon] using [FilmicSvgPathSpecs.backChevronPath].
class BackChevronVectorPainter extends FilmicStaticSvgStrokePainter {
  const BackChevronVectorPainter({required super.color})
      : super(
          svgPaths: const <String>[FilmicSvgPathSpecs.backChevronPath],
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        );
}

/// Custom animated SVG vector icon for the 35mm Film Roll canister controls.
class FilmRollCanisterVectorIcon extends StatelessWidget {
  const FilmRollCanisterVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.accentColor,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => FilmRollCanisterVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        isActive: isActive,
        leaderPullProgress: progress,
      ),
    );
  }
}

/// Painter for [FilmRollCanisterVectorIcon].
class FilmRollCanisterVectorPainter extends CustomPainter {
  const FilmRollCanisterVectorPainter({
    required this.color,
    required this.accentColor,
    required this.isActive,
    this.leaderPullProgress = 0.0,
  });

  final Color color;
  final Color accentColor;
  final bool isActive;
  final double leaderPullProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }

    final strokeColor =
        Color.lerp(color, accentColor, leaderPullProgress) ?? color;
    final strokePaint = Paint()
      ..color = strokeColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicSvgPathSpecs.canisterSpindlePath,
        size,
      ),
      strokePaint,
    );

    final body = RRect.fromRectAndRadius(
      Rect.fromLTWH(w * 0.18, h * 0.24, w * 0.46, h * 0.62),
      Radius.circular(w * 0.08),
    );
    canvas.drawRRect(body, strokePaint);

    final leaderRight = w * (0.86 + 0.06 * leaderPullProgress);
    final leader = Path()
      ..moveTo(w * 0.64, h * 0.36)
      ..lineTo(leaderRight, h * 0.36)
      ..lineTo(leaderRight, h * 0.62)
      ..lineTo(leaderRight - w * 0.10, h * 0.72)
      ..lineTo(w * 0.64, h * 0.72);
    canvas.drawPath(leader, strokePaint);
  }

  @override
  bool shouldRepaint(covariant FilmRollCanisterVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.isActive != isActive ||
      oldDelegate.leaderPullProgress != leaderPullProgress;
}

/// Custom animated SVG vector icon for the EXIF / DNG & Scopes Info inspector.
class ExifInfoVectorIcon extends StatelessWidget {
  const ExifInfoVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      durationMs: 180,
      painterBuilder: (progress) => ExifInfoVectorPainter(
        color: effectiveColor,
        isActive: isActive,
        activeProgress: progress,
      ),
    );
  }
}

/// Painter for [ExifInfoVectorIcon].
class ExifInfoVectorPainter extends CustomPainter {
  const ExifInfoVectorPainter({
    required this.color,
    required this.isActive,
    this.activeProgress = 0.0,
  });

  final Color color;
  final bool isActive;
  final double activeProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final r = math.min(cx, cy) * 0.76;
    if (r <= 0) {
      return;
    }

    if (activeProgress > 0.01) {
      canvas.drawCircle(
        Offset(cx, cy),
        r,
        Paint()
          ..color = color.withValues(alpha: 0.16 * activeProgress)
          ..style = PaintingStyle.fill,
      );
    }

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawCircle(Offset(cx, cy), r, strokePaint);
    canvas.drawLine(
      Offset(cx, cy - r * 0.08),
      Offset(cx, cy + r * 0.44),
      strokePaint,
    );
    canvas.drawCircle(
      Offset(cx, cy - r * 0.40),
      1.15,
      Paint()
        ..color = color
        ..style = PaintingStyle.fill,
    );
  }

  @override
  bool shouldRepaint(covariant ExifInfoVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.isActive != isActive ||
      oldDelegate.activeProgress != activeProgress;
}

/// Custom SVG vector icon for importing an external photo/RAW/DNG/JPEG to grade
/// (minimal photo frame rectangle with mountain/horizon line + corner `+` badge).
class ImportPhotoVectorIcon extends StatelessWidget {
  const ImportPhotoVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: ImportPhotoVectorPainter(color: effectiveColor),
      ),
    );
  }
}

/// Painter for [ImportPhotoVectorIcon] rendering a minimal photo frame with
/// mountain horizon and a corner `+` badge using [FilmicSvgPathSpecs].
class ImportPhotoVectorPainter extends FilmicStaticSvgStrokePainter {
  const ImportPhotoVectorPainter({required super.color})
      : super(
          svgPaths: const <String>[
            FilmicSvgPathSpecs.importPhotoFramePath,
            FilmicSvgPathSpecs.importPhotoPlusBadgePath,
          ],
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        );
}
