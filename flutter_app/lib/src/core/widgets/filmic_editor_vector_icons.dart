import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/camera_enums.dart';
import '../theme/filmic_colors.dart';
import 'filmic_action_vector_icons.dart';
import 'filmic_brand_mark_vector_icon.dart';

export 'filmic_dial_parameter_vector_icons.dart';

part 'filmic_darkroom_action_vector_icons.dart';

/// Canonical SVG `<path d="..."/>` specifications (`viewBox="0 0 24 24"`) for
/// the Film Lab bottom dock, Darkroom bottom action bar, and parameter dials.
abstract final class FilmicEditorSvgPaths {
  /// `<svg viewBox="0 0 24 24">` path for the 35mm film strip frame (`Stocks`).
  static const String stocksFramePath =
      'M 3.50 5.50 L 20.50 5.50 L 20.50 18.50 L 3.50 18.50 Z '
      'M 3.50 8.50 L 20.50 8.50 M 3.50 15.50 L 20.50 15.50';

  /// `<svg viewBox="0 0 24 24">` path for the darkroom chemistry bath meniscus wave (`Chemistry`).
  static const String chemistryMeniscusPath =
      'M 7.60 14.80 Q 9.80 13.50 12.00 14.80 Q 14.20 16.10 16.40 14.80';

  /// `<svg viewBox="0 0 24 24">` path for the Export / Share tray (`Export`).
  static const String exportTrayPath =
      'M 4.50 14.00 L 4.50 18.50 Q 4.50 20.00 6.00 20.00 '
      'L 18.00 20.00 Q 19.50 20.00 19.50 18.50 L 19.50 14.00';

  /// `<svg viewBox="0 0 24 24">` path for the Export upward arrow shaft & head.
  static const String exportUpArrowPath =
      'M 12.00 14.80 L 12.00 4.20 M 8.20 8.00 L 12.00 4.00 L 15.80 8.00';

  /// `<svg viewBox="0 0 24 24">` path for isometric 3D LUT cube (`3D LUT`).
  static const String cubeLutOuterPath =
      'M 12.00 3.20 L 19.60 7.60 L 19.60 16.40 L 12.00 20.80 '
      'L 4.40 16.40 L 4.40 7.60 Z';

  /// `<svg viewBox="0 0 24 24">` path for isometric 3D LUT inner edges.
  static const String cubeLutInnerPath =
      'M 4.40 7.60 L 12.00 12.00 L 19.60 7.60 M 12.00 12.00 L 12.00 20.80';

  /// `<svg viewBox="0 0 24 24">` path for re-develop / apply recipe (`Apply`).
  static const String redevelopFramePath =
      'M 5.00 5.00 L 9.50 5.00 M 5.00 5.00 L 5.00 9.50 '
      'M 19.00 5.00 L 14.50 5.00 M 19.00 5.00 L 19.00 9.50 '
      'M 5.00 19.00 L 9.50 19.00 M 5.00 19.00 L 5.00 14.50 '
      'M 19.00 19.00 L 14.50 19.00 M 19.00 19.00 L 19.00 14.50';

  /// `<svg viewBox="0 0 24 24">` path for central four-point optical spark.
  static const String redevelopSparkPath =
      'M 12.00 7.20 L 13.30 10.70 L 16.80 12.00 L 13.30 13.30 '
      'L 12.00 16.80 L 10.70 13.30 L 7.20 12.00 L 10.70 10.70 Z';

  /// `<svg viewBox="0 0 24 24">` path for diamond clarity/sharpening icon.
  static const String diamondPath =
      'M 12.00 4.00 L 19.50 12.00 L 12.00 20.00 L 4.50 12.00 Z';

  /// `<svg viewBox="0 0 24 24">` path for rangefinder depth-of-field zone brackets (`[ |◆| ]`).
  static const String dofZoneBracketsPath =
      'M 6.50 5.50 L 3.50 5.50 L 3.50 18.50 L 6.50 18.50 '
      'M 17.50 5.50 L 20.50 5.50 L 20.50 18.50 L 17.50 18.50 '
      'M 12.00 7.50 L 15.20 12.00 L 12.00 16.50 L 8.80 12.00 Z';

  /// `<svg viewBox="0 0 24 24">` path for step minus (`−`).
  static const String stepMinusPath = 'M 6.00 12.00 L 18.00 12.00';

  /// `<svg viewBox="0 0 24 24">` path for step plus (`+`).
  static const String stepPlusPath =
      'M 6.00 12.00 L 18.00 12.00 M 12.00 6.00 L 12.00 18.00';

  /// `<svg viewBox="0 0 24 24">` path for droplet tint/chemistry icon.
  static const String dropletPath =
      'M 12.00 3.80 C 12.00 3.80 6.20 10.60 6.20 14.60 '
      'C 6.20 17.80 8.80 20.20 12.00 20.20 '
      'C 15.20 20.20 17.80 17.80 17.80 14.60 '
      'C 17.80 10.60 12.00 3.80 12.00 3.80 Z';

  /// `<svg viewBox="0 0 24 24">` path for generic S-curve parameter icon.
  static const String defaultScurvePath =
      'M 4.0 19.0 C 10.0 19.0 14.0 5.0 20.0 5.0';

  /// `<svg viewBox="0 0 24 24">` path for rangefinder trash bin lid and handle (`Trash`).
  static const String trashLidPath =
      'M 4.50 6.50 L 19.50 6.50 '
      'M 9.20 6.50 L 9.20 4.50 Q 9.20 3.60 10.10 3.60 '
      'L 13.90 3.60 Q 14.80 3.60 14.80 4.50 L 14.80 6.50';

  /// `<svg viewBox="0 0 24 24">` path for rangefinder trash bin tapered body (`Trash`).
  static const String trashBodyPath =
      'M 6.30 6.50 L 7.20 19.00 Q 7.30 20.40 8.70 20.40 '
      'L 15.30 20.40 Q 16.70 20.40 16.80 19.00 L 17.70 6.50';

  /// `<svg viewBox="0 0 24 24">` path for rangefinder trash bin vertical flutes (`Trash`).
  static const String trashFlutesPath =
      'M 9.80 10.00 L 10.20 17.00 '
      'M 12.00 10.00 L 12.00 17.00 '
      'M 14.20 10.00 L 13.80 17.00';

  /// `<svg viewBox="0 0 24 24">` path for restore tray/bin base (`Restore`).
  static const String restoreTrayPath =
      'M 5.40 13.80 L 6.30 19.00 Q 6.45 20.20 7.70 20.20 '
      'L 16.30 20.20 Q 17.55 20.20 17.70 19.00 L 18.60 13.80';

  /// `<svg viewBox="0 0 24 24">` path for arc/upward restore arrow out of tray (`Restore`).
  static const String restoreArcUpArrowPath =
      'M 14.80 15.40 Q 10.20 15.40 10.20 10.60 L 10.20 4.80 '
      'M 6.80 8.20 L 10.20 4.60 L 13.60 8.20';

  /// `<svg viewBox="0 0 24 24">` path for counter-clockwise undo arrow (`Undo`).
  static const String historyUndoArrowPath =
      'M 8.80 5.60 L 4.50 9.90 L 8.80 14.20 '
      'M 5.00 9.90 L 14.20 9.90 Q 19.20 9.90 19.20 14.20 '
      'Q 19.20 18.40 14.80 18.40 L 11.20 18.40';

  /// `<svg viewBox="0 0 24 24">` path for clockwise redo arrow (`Redo`).
  static const String historyRedoArrowPath =
      'M 15.20 5.60 L 19.50 9.90 L 15.20 14.20 '
      'M 19.00 9.90 L 9.80 9.90 Q 4.80 9.90 4.80 14.20 '
      'Q 4.80 18.40 9.20 18.40 L 12.80 18.40';
}

// ---------------------------------------------------------------------------
// 1. Animated SVG Vector Icons for the 6 Film Lab Editor Section Tabs
// ---------------------------------------------------------------------------

/// Custom animated SVG vector icon for each [FilmLabSection] tab in the
/// bottom thumb dock (`Stocks`, `Tone`, `Color`, `Split`, `Grain`, `Sensor`).
class FilmLabSectionVectorIcon extends StatelessWidget {
  const FilmLabSectionVectorIcon({
    super.key,
    required this.section,
    required this.isActive,
    this.size = 18.0,
    this.color,
    this.accentColor,
  });

  final FilmLabSection section;
  final bool isActive;
  final double size;
  final Color? color;
  final Color? accentColor;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (isActive
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      durationMs: 220,
      painterBuilder: (progress) => _FilmLabSectionVectorPainter(
        section: section,
        color: effectiveColor,
        accentColor: effectiveAccent,
        progress: progress,
      ),
    );
  }
}

class _FilmLabSectionVectorPainter extends CustomPainter {
  const _FilmLabSectionVectorPainter({
    required this.section,
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  final FilmLabSection section;
  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    switch (section) {
      case FilmLabSection.filmStocks:
        _paintStocks(canvas, size);
      case FilmLabSection.toneCurves:
        _paintToneCurves(canvas, size);
      case FilmLabSection.hslColorMixer:
        _paintColorWheel(canvas, size);
      case FilmLabSection.splitToning:
        _paintSplitToning(canvas, size);
      case FilmLabSection.grainAndOptics:
        _paintGrainAndOptics(canvas, size);
      case FilmLabSection.rawSensorPreDemosaic:
        _paintBayerSensor(canvas, size);
    }
  }

  static const double _toneCursiveInsetScale = 0.92;
  static const double _toneCursiveCrossbarRatio = 0.90;
  static const double _activeInteriorFillAlpha = 0.16;

  void _paintStocks(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final clampedProgress = progress.clamp(0.0, 1.0);
    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.stocksFramePath,
        size,
      ),
      strokePaint,
    );

    for (final xFrac in const <double>[0.36, 0.64]) {
      canvas.drawLine(
        Offset(w * xFrac, h * 0.35),
        Offset(w * xFrac, h * 0.65),
        strokePaint,
      );
    }
    if (clampedProgress > 0.0) {
      canvas.drawRect(
        Rect.fromLTWH(w * 0.38, h * 0.37, w * 0.24, h * 0.26),
        Paint()
          ..color = color.withValues(
            alpha: _activeInteriorFillAlpha * clampedProgress,
          )
          ..style = PaintingStyle.fill,
      );
    }
  }

  void _paintToneCurves(Canvas canvas, Size size) {
    paintFilmicCursiveF(
      canvas,
      size,
      color: color,
      insetScale: _toneCursiveInsetScale,
      strokeWidth: LayoutConstants.vectorIconStrokeWidth,
      crossbarStrokeRatio: _toneCursiveCrossbarRatio,
    );
  }

  void _paintColorWheel(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.52;
    final ringR = size.width * 0.22;
    final clampedProgress = progress.clamp(0.0, 1.0);
    final orbit = size.width * (0.135 + 0.015 * clampedProgress);
    final ringPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth;

    const angles = <double>[-math.pi * 0.5, math.pi * 0.1667, math.pi * 0.8333];
    for (final angle in angles) {
      final center = Offset(
        cx + orbit * math.cos(angle),
        cy + orbit * math.sin(angle),
      );
      canvas.drawCircle(center, ringR, ringPaint);
    }
  }

  static const double _chemistryFillStartFraction = 0.56;
  static const double _chemistryFillHeightFraction = 0.44;

  void _paintSplitToning(Canvas canvas, Size size) {
    final dropletPath = FilmicSvgPathSpecs.parseToScaledPath(
      FilmicEditorSvgPaths.dropletPath,
      size,
    );
    final clampedProgress = progress.clamp(0.0, 1.0);
    if (clampedProgress > 0.0) {
      canvas.save();
      canvas.clipPath(dropletPath);
      canvas.drawRect(
        Rect.fromLTWH(
          0.0,
          size.height * _chemistryFillStartFraction,
          size.width,
          size.height * _chemistryFillHeightFraction,
        ),
        Paint()
          ..color = color.withValues(
            alpha: _activeInteriorFillAlpha * clampedProgress,
          )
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
    canvas.drawPath(dropletPath, strokePaint);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.chemistryMeniscusPath,
        size,
      ),
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
        ..strokeCap = StrokeCap.round,
    );
  }

  void _paintGrainAndOptics(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final r = size.width * 0.35;

    canvas.drawCircle(
      Offset(cx, cy),
      r,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconStrokeWidth,
    );

    final dotPaint = Paint()
      ..color = color
      ..style = PaintingStyle.fill;
    const offsets = <Offset>[
      Offset(0.0, 0.0),
      Offset(-0.14, -0.09),
      Offset(0.14, -0.09),
      Offset(-0.12, 0.12),
      Offset(0.12, 0.12),
      Offset(0.0, -0.18),
      Offset(0.0, 0.18),
    ];
    for (final off in offsets) {
      canvas.drawCircle(
        Offset(cx + off.dx * size.width, cy + off.dy * size.height),
        size.width * 0.045,
        dotPaint,
      );
    }
  }

  void _paintBayerSensor(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final clampedProgress = progress.clamp(0.0, 1.0);
    final cell = w * 0.30;
    final gap = w * 0.07;
    final startX = (w - (cell * 2 + gap)) * 0.5;
    final startY = (h - (cell * 2 + gap)) * 0.5;
    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth;

    for (var gy = 0; gy < 2; gy++) {
      for (var gx = 0; gx < 2; gx++) {
        final rect = RRect.fromRectAndRadius(
          Rect.fromLTWH(
            startX + gx * (cell + gap),
            startY + gy * (cell + gap),
            cell,
            cell,
          ),
          Radius.circular(w * 0.055),
        );
        if (clampedProgress > 0.0 && gx == gy) {
          canvas.drawRRect(
            rect,
            Paint()
              ..color = color.withValues(
                alpha: _activeInteriorFillAlpha * clampedProgress,
              )
              ..style = PaintingStyle.fill,
          );
        }
        canvas.drawRRect(rect, strokePaint);
      }
    }
  }

  @override
  bool shouldRepaint(covariant _FilmLabSectionVectorPainter oldDelegate) =>
      oldDelegate.section != section ||
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.progress != progress;
}
