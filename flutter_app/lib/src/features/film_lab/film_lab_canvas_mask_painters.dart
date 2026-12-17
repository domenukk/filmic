import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/theme/filmic_colors.dart';
import '../../rust/recipe/grading_extensions.dart';
import '../../rust/recipe/local_layers.dart';

/// Renders `+` (include) and `−` (subtract) seed pins for
/// [LocalMaskKind.magicSelect] directly over the photo canvas.
class MagicMaskSeedsPainter extends CustomPainter {
  const MagicMaskSeedsPainter({
    required this.seeds,
  });

  static const double pinRadiusDp = 10.0;
  static const double glyphArmDp = 4.2;

  final List<MagicMaskSeed> seeds;

  @override
  void paint(Canvas canvas, Size size) {
    for (final seed in seeds) {
      final center = Offset(seed.x * size.width, seed.y * size.height);
      final accent = seed.isPositive
          ? FilmicColors.brassDialAccent
          : FilmicColors.safelightRedAccent;

      canvas.drawCircle(
        center,
        pinRadiusDp + 1.5,
        Paint()
          ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.68)
          ..style = PaintingStyle.fill,
      );
      canvas.drawCircle(
        center,
        pinRadiusDp,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.8,
      );

      final glyphPaint = Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.8
        ..strokeCap = StrokeCap.round;

      canvas.drawLine(
        Offset(center.dx - glyphArmDp, center.dy),
        Offset(center.dx + glyphArmDp, center.dy),
        glyphPaint,
      );
      if (seed.isPositive) {
        canvas.drawLine(
          Offset(center.dx, center.dy - glyphArmDp),
          Offset(center.dx, center.dy + glyphArmDp),
          glyphPaint,
        );
      }
    }
  }

  @override
  bool shouldRepaint(MagicMaskSeedsPainter oldDelegate) =>
      oldDelegate.seeds != seeds;
}

/// Renders interactive start/end handles and perpendicular falloff guides for
/// [LocalMaskKind.linearGradient].
class LinearGradientMaskPainter extends CustomPainter {
  const LinearGradientMaskPainter({
    required this.layer,
  });

  static const double handleRadiusDp = 8.0;

  final LocalAdjustmentLayer layer;

  @override
  void paint(Canvas canvas, Size size) {
    final start = Offset(
      layer.startX * size.width,
      layer.startY * size.height,
    );
    final end = Offset(
      layer.endX * size.width,
      layer.endY * size.height,
    );
    final delta = end - start;
    final len = delta.distance;
    final perp = len > 1.0
        ? Offset(-delta.dy / len, delta.dx / len)
        : const Offset(1.0, 0.0);
    final wing = size.shortestSide * 0.42;

    final stemPaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.72)
      ..strokeWidth = 1.4;
    final startWingPaint = Paint()
      ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.85)
      ..strokeWidth = 1.5;
    final endWingPaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.45)
      ..strokeWidth = 1.2;

    canvas.drawLine(start - perp * wing, start + perp * wing, startWingPaint);
    canvas.drawLine(end - perp * wing, end + perp * wing, endWingPaint);
    canvas.drawLine(start, end, stemPaint);

    // Start handle (100% mask strength): solid brass disc with dark rim.
    canvas.drawCircle(
      start,
      handleRadiusDp + 1.5,
      Paint()..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65),
    );
    canvas.drawCircle(
      start,
      handleRadiusDp,
      Paint()..color = FilmicColors.brassDialAccent,
    );

    // End handle (0% mask strength): crisp hollow silver ring.
    canvas.drawCircle(
      end,
      handleRadiusDp + 1.5,
      Paint()..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65),
    );
    canvas.drawCircle(
      end,
      handleRadiusDp,
      Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.0,
    );
  }

  @override
  bool shouldRepaint(LinearGradientMaskPainter oldDelegate) =>
      oldDelegate.layer.startX != layer.startX ||
      oldDelegate.layer.startY != layer.startY ||
      oldDelegate.layer.endX != layer.endX ||
      oldDelegate.layer.endY != layer.endY;
}

/// Renders the spotlight ellipse, center drag handle, and perimeter resize
/// handle for [LocalMaskKind.radialGradient].
class RadialGradientMaskPainter extends CustomPainter {
  const RadialGradientMaskPainter({
    required this.layer,
  });

  static const double handleRadiusDp = 8.0;

  final LocalAdjustmentLayer layer;

  static Offset rimHandlePixel(LocalAdjustmentLayer layer, Size size) => Offset(
        (layer.centerX + layer.radiusX).clamp(0.02, 0.98) * size.width,
        layer.centerY * size.height,
      );

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(
      layer.centerX * size.width,
      layer.centerY * size.height,
    );
    final rx = (layer.radiusX * size.width).clamp(8.0, size.width * 1.5);
    final ry = (layer.radiusY * size.height).clamp(8.0, size.height * 1.5);
    final oval =
        Rect.fromCenter(center: center, width: rx * 2.0, height: ry * 2.0);

    canvas.drawOval(
      oval,
      Paint()
        ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.45)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3.0,
    );
    canvas.drawOval(
      oval,
      Paint()
        ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.88)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5,
    );

    final innerFeather = (1.0 - layer.feather * 0.65).clamp(0.25, 0.95);
    canvas.drawOval(
      Rect.fromCenter(
        center: center,
        width: rx * 2.0 * innerFeather,
        height: ry * 2.0 * innerFeather,
      ),
      Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.32)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0,
    );

    // Center drag handle.
    canvas.drawCircle(
      center,
      handleRadiusDp + 1.5,
      Paint()..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65),
    );
    canvas.drawCircle(
      center,
      handleRadiusDp,
      Paint()..color = FilmicColors.brassDialAccent,
    );

    // Rim resize handle at +X semi-axis (or bottom when +X clips right edge).
    final rim = rimHandlePixel(layer, size);
    canvas.drawCircle(
      rim,
      handleRadiusDp + 1.5,
      Paint()..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65),
    );
    canvas.drawCircle(
      rim,
      handleRadiusDp - 1.0,
      Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.0,
    );
  }

  @override
  bool shouldRepaint(RadialGradientMaskPainter oldDelegate) =>
      oldDelegate.layer.centerX != layer.centerX ||
      oldDelegate.layer.centerY != layer.centerY ||
      oldDelegate.layer.radiusX != layer.radiusX ||
      oldDelegate.layer.radiusY != layer.radiusY ||
      oldDelegate.layer.feather != layer.feather;
}

/// Renders the user-dragged 2-point horizon or vertical plumb reference line.
class HorizonReferenceLinePainter extends CustomPainter {
  const HorizonReferenceLinePainter({
    required this.startNorm,
    required this.endNorm,
  });

  final Offset? startNorm;
  final Offset? endNorm;

  @override
  void paint(Canvas canvas, Size size) {
    if (startNorm == null || endNorm == null) {
      return;
    }
    final a = Offset(startNorm!.dx * size.width, startNorm!.dy * size.height);
    final b = Offset(endNorm!.dx * size.width, endNorm!.dy * size.height);

    canvas.drawLine(
      a,
      b,
      Paint()
        ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.65)
        ..strokeWidth = 3.4
        ..strokeCap = StrokeCap.round,
    );
    canvas.drawLine(
      a,
      b,
      Paint()
        ..color = FilmicColors.brassDialAccent
        ..strokeWidth = 1.8
        ..strokeCap = StrokeCap.round,
    );

    for (final pt in <Offset>[a, b]) {
      canvas.drawCircle(
        pt,
        math.min(6.5, size.shortestSide * 0.03),
        Paint()..color = FilmicColors.brassDialAccent,
      );
    }
  }

  @override
  bool shouldRepaint(HorizonReferenceLinePainter oldDelegate) =>
      oldDelegate.startNorm != startNorm || oldDelegate.endNorm != endNorm;
}

/// Renders target/source rings and capsule strokes for [SpotHealStroke]s.
class SpotHealRingsPainter extends CustomPainter {
  const SpotHealRingsPainter({
    required this.strokes,
    required this.selectedIndex,
    required this.draftStart,
    required this.draftEnd,
    required this.draftRadius,
  });

  final List<SpotHealStroke> strokes;
  final int? selectedIndex;
  final Offset? draftStart;
  final Offset? draftEnd;
  final double draftRadius;

  void _drawDashedCircle(
    Canvas canvas,
    Offset center,
    double radius,
    Paint paint,
  ) {
    const dashes = 16;
    const step = (math.pi * 2.0) / dashes;
    final rect = Rect.fromCircle(center: center, radius: radius);
    for (var i = 0; i < dashes; i++) {
      canvas.drawArc(rect, i * step, step * 0.55, false, paint);
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    final minEdge = size.shortestSide;
    for (var i = 0; i < strokes.length; i++) {
      final s = strokes[i];
      final isSelected = i == selectedIndex;
      final start = Offset(s.startX * size.width, s.startY * size.height);
      final end = Offset(s.endX * size.width, s.endY * size.height);
      final mid = Offset((start.dx + end.dx) * 0.5, (start.dy + end.dy) * 0.5);
      final src = Offset(
        mid.dx + s.sourceDx * size.width,
        mid.dy + s.sourceDy * size.height,
      );
      final r = (s.radius * minEdge).clamp(4.0, minEdge * 0.4);

      final targetPaint = Paint()
        ..color = (isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.silverHalidePrimary)
            .withValues(alpha: isSelected ? 0.90 : 0.50)
        ..style = PaintingStyle.stroke
        ..strokeWidth = isSelected ? 1.6 : 1.1;
      final sourcePaint = Paint()
        ..color = FilmicColors.silverHalidePrimary
            .withValues(alpha: isSelected ? 0.72 : 0.34)
        ..style = PaintingStyle.stroke
        ..strokeWidth = isSelected ? 1.3 : 0.9;
      final linePaint = Paint()
        ..color = FilmicColors.silverHalidePrimary
            .withValues(alpha: isSelected ? 0.55 : 0.25)
        ..strokeWidth = 0.9;

      canvas.drawLine(mid, src, linePaint);
      if ((end - start).distance > 2.0) {
        final capsulePaint = Paint()
          ..color = targetPaint.color.withValues(alpha: 0.22)
          ..style = PaintingStyle.stroke
          ..strokeWidth = r * 2.0
          ..strokeCap = StrokeCap.round;
        canvas.drawLine(start, end, capsulePaint);
      }
      canvas.drawCircle(mid, r, targetPaint);
      _drawDashedCircle(canvas, src, r * 0.92, sourcePaint);
    }

    if (draftStart != null && draftEnd != null) {
      final a =
          Offset(draftStart!.dx * size.width, draftStart!.dy * size.height);
      final b = Offset(draftEnd!.dx * size.width, draftEnd!.dy * size.height);
      final r = (draftRadius * minEdge).clamp(4.0, minEdge * 0.4);
      canvas.drawLine(
        a,
        b,
        Paint()
          ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.26)
          ..strokeWidth = r * 2.0
          ..strokeCap = StrokeCap.round,
      );
      canvas.drawCircle(
        b,
        r,
        Paint()
          ..color = FilmicColors.brassDialAccent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.6,
      );
    }
  }

  @override
  bool shouldRepaint(SpotHealRingsPainter oldDelegate) =>
      oldDelegate.strokes != strokes ||
      oldDelegate.selectedIndex != selectedIndex ||
      oldDelegate.draftStart != draftStart ||
      oldDelegate.draftEnd != draftEnd ||
      oldDelegate.draftRadius != draftRadius;
}
