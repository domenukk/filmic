import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../rust/recipe/edit_document/modifiers.dart';
import '../constants/grading_tools_constants.dart';
import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';

/// Handcrafted monochrome rangefinder vector icons (`1.5 px` architectural
/// strokes, zero external assets) for every Layer-3 [ModifierKind], one-shot
/// Layer-1 optical Auto-Assist spark buttons, Film Roll lock indicators, and Save Stack.
class ModifierKindVectorIcon extends StatelessWidget {
  const ModifierKindVectorIcon({
    super.key,
    required this.kind,
    this.size = 18.0,
    this.color,
    this.isStripped = false,
    this.isBypassed = false,
  });

  final ModifierKind kind;
  final double size;
  final Color? color;
  final bool isStripped;
  final bool isBypassed;

  @override
  Widget build(BuildContext context) {
    final baseColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveColor =
        isBypassed ? baseColor.withValues(alpha: 0.35) : baseColor;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ModifierKindIconPainter(
          kind: kind,
          color: effectiveColor,
          isStripped: isStripped,
        ),
      ),
    );
  }
}

class _ModifierKindIconPainter extends CustomPainter {
  const _ModifierKindIconPainter({
    required this.kind,
    required this.color,
    required this.isStripped,
  });

  static const double _designBox = 24.0;
  static const double _strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double _detailStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;

  final ModifierKind kind;
  final Color color;
  final bool isStripped;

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
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final fill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;

    switch (kind) {
      case ModifierKind.filmGrain:
        const pts = <Offset>[
          Offset(6.5, 6.5),
          Offset(12.2, 5.4),
          Offset(17.8, 7.2),
          Offset(8.8, 11.6),
          Offset(14.8, 11.2),
          Offset(6.2, 16.8),
          Offset(11.6, 17.6),
          Offset(17.4, 16.2),
          Offset(12.0, 13.8),
        ];
        for (var i = 0; i < pts.length; i++) {
          canvas.drawCircle(pts[i], i.isEven ? 1.15 : 0.85, fill);
        }
      case ModifierKind.opticalMist:
        canvas.drawCircle(const Offset(12.0, 12.0), 3.6, stroke);
        canvas.drawCircle(
          const Offset(12.0, 12.0),
          7.6,
          Paint()
            ..color = color.withValues(alpha: 0.48)
            ..style = PaintingStyle.stroke
            ..strokeWidth = _detailStrokeWidth,
        );
        canvas.drawLine(
          const Offset(12.0, 2.2),
          const Offset(12.0, 4.0),
          stroke,
        );
        canvas.drawLine(
          const Offset(12.0, 20.0),
          const Offset(12.0, 21.8),
          stroke,
        );
        canvas.drawLine(
          const Offset(2.2, 12.0),
          const Offset(4.0, 12.0),
          stroke,
        );
        canvas.drawLine(
          const Offset(20.0, 12.0),
          const Offset(21.8, 12.0),
          stroke,
        );
      case ModifierKind.halation:
        canvas.drawCircle(const Offset(12.0, 12.0), 2.5, fill);
        canvas.drawCircle(const Offset(12.0, 12.0), 5.8, stroke);
        canvas.drawCircle(
          const Offset(12.0, 12.0),
          8.9,
          Paint()
            ..color = color.withValues(alpha: 0.42)
            ..style = PaintingStyle.stroke
            ..strokeWidth = _detailStrokeWidth,
        );
      case ModifierKind.glassDiffusion:
        canvas.drawCircle(const Offset(12.0, 12.0), 6.5, stroke);
        canvas.drawLine(
          const Offset(8.5, 12.0),
          const Offset(15.5, 12.0),
          stroke,
        );
        canvas.drawLine(
          const Offset(12.0, 8.5),
          const Offset(12.0, 15.5),
          stroke,
        );
      case ModifierKind.spectralGlass:
        canvas.drawCircle(const Offset(12.0, 12.0), 8.2, stroke);
        canvas.drawLine(
          const Offset(7.4, 9.2),
          const Offset(11.6, 5.6),
          stroke,
        );
        canvas.drawLine(
          const Offset(9.2, 14.8),
          const Offset(15.8, 8.2),
          stroke,
        );
      case ModifierKind.monoContrastGlass:
        canvas.drawCircle(const Offset(12.0, 12.0), 8.0, stroke);
        final halfPath = Path()
          ..addArc(
            Rect.fromCircle(center: const Offset(12.0, 12.0), radius: 8.0),
            -math.pi * 0.5,
            math.pi,
          )
          ..close();
        canvas.drawPath(halfPath, fill);
      case ModifierKind.infrared:
        final wave = Path()
          ..moveTo(3.2, 13.0)
          ..cubicTo(6.2, 5.2, 9.2, 5.2, 12.0, 12.0)
          ..cubicTo(14.8, 18.8, 17.8, 18.8, 20.8, 11.0);
        canvas.drawPath(wave, stroke);
        canvas.drawCircle(const Offset(18.6, 6.2), 1.4, fill);
      case ModifierKind.lightLeak:
        canvas.drawRect(const Rect.fromLTWH(4.0, 5.0, 16.0, 14.0), stroke);
        canvas.drawLine(
          const Offset(4.0, 15.0),
          const Offset(12.5, 5.0),
          stroke,
        );
        canvas.drawLine(
          const Offset(4.0, 19.0),
          const Offset(16.2, 5.0),
          stroke,
        );
      case ModifierKind.vignette:
        canvas.drawRect(const Rect.fromLTWH(3.8, 5.2, 16.4, 13.6), stroke);
        canvas.drawOval(const Rect.fromLTWH(6.8, 7.6, 10.4, 8.8), stroke);
      case ModifierKind.lensFlare:
        canvas.drawLine(
          const Offset(2.5, 12.0),
          const Offset(21.5, 12.0),
          stroke,
        );
        canvas.drawCircle(const Offset(12.0, 12.0), 3.0, stroke);
        canvas.drawCircle(const Offset(17.5, 12.0), 1.3, fill);
      case ModifierKind.clarity:
        final diamond = Path()
          ..moveTo(12.0, 4.0)
          ..lineTo(19.6, 12.0)
          ..lineTo(12.0, 20.0)
          ..lineTo(4.4, 12.0)
          ..close();
        canvas.drawPath(diamond, stroke);
        canvas.drawLine(
          const Offset(12.0, 7.5),
          const Offset(12.0, 16.5),
          stroke,
        );
      case ModifierKind.dehaze:
        for (final y in const <double>[7.5, 12.0, 16.5]) {
          final p = Path()
            ..moveTo(4.0, y)
            ..quadraticBezierTo(8.0, y - 1.8, 12.0, y)
            ..quadraticBezierTo(16.0, y + 1.8, 20.0, y);
          canvas.drawPath(p, stroke);
        }
      case ModifierKind.denoise:
        final env = Path()
          ..moveTo(3.4, 16.2)
          ..cubicTo(7.0, 16.2, 8.6, 6.4, 12.0, 6.4)
          ..cubicTo(15.4, 6.4, 17.0, 16.2, 20.6, 16.2);
        canvas.drawPath(env, stroke);
        canvas.drawLine(
          const Offset(5.4, 19.0),
          const Offset(18.6, 19.0),
          stroke,
        );
      case ModifierKind.pushPull:
        canvas.drawLine(
          const Offset(12.0, 4.8),
          const Offset(12.0, 12.8),
          stroke,
        );
        canvas.drawLine(
          const Offset(8.0, 8.8),
          const Offset(16.0, 8.8),
          stroke,
        );
        canvas.drawLine(
          const Offset(7.4, 17.6),
          const Offset(16.6, 17.6),
          stroke,
        );
      case ModifierKind.crossProcess:
        canvas.drawLine(
          const Offset(4.6, 8.4),
          const Offset(19.4, 8.4),
          stroke,
        );
        canvas.drawLine(
          const Offset(16.0, 5.4),
          const Offset(19.4, 8.4),
          stroke,
        );
        canvas.drawLine(
          const Offset(16.0, 11.4),
          const Offset(19.4, 8.4),
          stroke,
        );
        canvas.drawLine(
          const Offset(19.4, 15.6),
          const Offset(4.6, 15.6),
          stroke,
        );
        canvas.drawLine(
          const Offset(8.0, 12.6),
          const Offset(4.6, 15.6),
          stroke,
        );
        canvas.drawLine(
          const Offset(8.0, 18.6),
          const Offset(4.6, 15.6),
          stroke,
        );
      case ModifierKind.bleachBypass:
        final hex = Path()
          ..moveTo(12.0, 3.8)
          ..lineTo(18.8, 7.8)
          ..lineTo(18.8, 16.2)
          ..lineTo(12.0, 20.2)
          ..lineTo(5.2, 16.2)
          ..lineTo(5.2, 7.8)
          ..close();
        canvas.drawPath(hex, stroke);
        canvas.drawCircle(const Offset(12.0, 12.0), 2.4, fill);
      case ModifierKind.paperToner:
        final drop = Path()
          ..moveTo(12.0, 4.0)
          ..cubicTo(16.8, 10.0, 18.2, 13.0, 18.2, 15.2)
          ..arcToPoint(
            const Offset(5.8, 15.2),
            radius: const Radius.circular(6.2),
          )
          ..cubicTo(5.8, 13.0, 7.2, 10.0, 12.0, 4.0)
          ..close();
        canvas.drawPath(drop, stroke);
      case ModifierKind.solarization:
        final arch = Path()
          ..moveTo(4.0, 18.0)
          ..quadraticBezierTo(12.0, 2.0, 20.0, 18.0);
        canvas.drawPath(arch, stroke);
        canvas.drawLine(
          const Offset(4.0, 18.0),
          const Offset(20.0, 18.0),
          stroke,
        );
      case ModifierKind.customCubeLut:
        final cube = Path()
          ..moveTo(12.0, 3.8)
          ..lineTo(19.2, 7.8)
          ..lineTo(19.2, 16.2)
          ..lineTo(12.0, 20.2)
          ..lineTo(4.8, 16.2)
          ..lineTo(4.8, 7.8)
          ..close();
        canvas.drawPath(cube, stroke);
        canvas.drawLine(
          const Offset(4.8, 7.8),
          const Offset(12.0, 11.8),
          stroke,
        );
        canvas.drawLine(
          const Offset(19.2, 7.8),
          const Offset(12.0, 11.8),
          stroke,
        );
        canvas.drawLine(
          const Offset(12.0, 11.8),
          const Offset(12.0, 20.2),
          stroke,
        );
      case ModifierKind.printFrame:
        canvas.drawRect(const Rect.fromLTWH(3.4, 4.6, 17.2, 14.8), stroke);
        canvas.drawRect(const Rect.fromLTWH(6.2, 7.4, 11.6, 9.2), stroke);
    }

    if (isStripped) {
      canvas.drawLine(
        const Offset(3.4, 20.6),
        const Offset(20.6, 3.4),
        Paint()
          ..color = FilmicColors.brassDialAccent
          ..style = PaintingStyle.stroke
          ..strokeWidth = _strokeWidth
          ..strokeCap = StrokeCap.round,
      );
    }

    canvas.restore();
  }

  @override
  bool shouldRepaint(_ModifierKindIconPainter oldDelegate) =>
      oldDelegate.kind != kind ||
      oldDelegate.color != color ||
      oldDelegate.isStripped != isStripped;
}

/// Minimalist 4-point optical star/spark hairline vector icon for one-shot
/// editable Layer-1 Auto-Assist triggers.
class AutoAssistSparkVectorIcon extends StatelessWidget {
  const AutoAssistSparkVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _AutoAssistPainter(
          color: color ?? FilmicColors.seleniumSecondary,
        ),
      ),
    );
  }
}

class _AutoAssistPainter extends CustomPainter {
  const _AutoAssistPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final s = math.min(size.width, size.height) / 24.0;
    canvas.save();
    canvas.scale(s, s);
    final primaryPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final accentPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    // Primary 4-point optical star.
    final star = Path()
      ..moveTo(10.5, 4.2)
      ..quadraticBezierTo(11.3, 11.7, 17.8, 12.5)
      ..quadraticBezierTo(11.3, 13.3, 10.5, 20.4)
      ..quadraticBezierTo(9.7, 13.3, 3.4, 12.5)
      ..quadraticBezierTo(9.7, 11.7, 10.5, 4.2)
      ..close();
    canvas.drawPath(star, primaryPaint);
    // Small secondary accent spark at upper-right.
    canvas.drawLine(
      const Offset(18.6, 3.6),
      const Offset(18.6, 8.4),
      accentPaint,
    );
    canvas.drawLine(
      const Offset(16.2, 6.0),
      const Offset(21.0, 6.0),
      accentPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_AutoAssistPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Subtle monochrome padlock glyph for Film Roll locked lab-process modifiers.
class RollLockMicroVectorIcon extends StatelessWidget {
  const RollLockMicroVectorIcon({
    super.key,
    this.size = 10.0,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _RollLockPainter(
          color: color ?? FilmicColors.seleniumSecondary,
        ),
      ),
    );
  }
}

class _RollLockPainter extends CustomPainter {
  const _RollLockPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = math.min(size.width, size.height) / 24.0;
    canvas.save();
    canvas.scale(s, s);
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawRect(const Rect.fromLTWH(5.2, 11.2, 13.6, 9.6), p);
    final shackle = Path()
      ..moveTo(8.2, 11.2)
      ..lineTo(8.2, 7.8)
      ..arcToPoint(
        const Offset(15.8, 7.8),
        radius: const Radius.circular(3.8),
      )
      ..lineTo(15.8, 11.2);
    canvas.drawPath(shackle, p);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_RollLockPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Monochrome Bookmark+ icon for saving a Film Recipe or standalone Filter Stack.
class BookmarkPlusVectorIcon extends StatelessWidget {
  const BookmarkPlusVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _BookmarkPlusPainter(
          color: color ?? FilmicColors.seleniumSecondary,
        ),
      ),
    );
  }
}

class _BookmarkPlusPainter extends CustomPainter {
  const _BookmarkPlusPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = math.min(size.width, size.height) / 24.0;
    canvas.save();
    canvas.scale(s, s);
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final body = Path()
      ..moveTo(6.2, 4.4)
      ..lineTo(14.8, 4.4)
      ..lineTo(14.8, 19.8)
      ..lineTo(10.5, 16.4)
      ..lineTo(6.2, 19.8)
      ..close();
    canvas.drawPath(body, p);
    canvas.drawLine(const Offset(18.6, 5.2), const Offset(18.6, 10.4), p);
    canvas.drawLine(const Offset(16.0, 7.8), const Offset(21.2, 7.8), p);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_BookmarkPlusPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Compact inline monochrome SVG cluster showing up to 3 active Layer-3
/// modifiers inside the Viewfinder telemetry bar (zero extra floating pill).
class InlineActiveModifiersCluster extends StatelessWidget {
  const InlineActiveModifiersCluster({
    super.key,
    required this.items,
    required this.bypassed,
    required this.onTap,
    required this.onLongPress,
  });

  final List<({ModifierKind kind, bool isStripped, bool enabled})> items;
  final bool bypassed;
  final VoidCallback onTap;
  final VoidCallback onLongPress;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: bypassed ? 'Filters bypassed' : 'Active filters',
      child: Tooltip(
        message: 'Tap to bypass filters · Hold to open Filters',
        excludeFromSemantics: true,
        child: InkWell(
          key: GradingToolsKeys.viewfinderActiveModifiersCluster,
          canRequestFocus: false,
          onTap: onTap,
          onLongPress: onLongPress,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4.0, vertical: 6.0),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                for (final item in items.take(3))
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 1.5),
                    child: ModifierKindVectorIcon(
                      kind: item.kind,
                      size: LayoutConstants.inlineIconSize,
                      color: bypassed
                          ? FilmicColors.seleniumSecondary
                          : FilmicColors.brassDialAccent,
                      isStripped: item.isStripped,
                      isBypassed: bypassed || !item.enabled,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
