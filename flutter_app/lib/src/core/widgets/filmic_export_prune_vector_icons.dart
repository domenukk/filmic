import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';

part 'filmic_stack_and_storage_vector_icons.dart';

abstract final class _ExportPruneIconMetrics {
  static const double defaultSize = LayoutConstants.menuIconSize;
  static const double primaryStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double detailStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double fineStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double rebateAlpha = 0.68;
  static const double rearLayerAlpha = 0.72;
  static const double frontCutoutInflateRatio = 0.06;

  // 35mm / DNG negative frame + minus trim badge normalized coordinates.
  static const double negLeft = 0.08;
  static const double negTop = 0.14;
  static const double negWidth = 0.68;
  static const double negHeight = 0.62;
  static const double negCornerRadius = 0.07;
  static const double negTopRebateY = 0.27;
  static const double negBottomRebateY = 0.63;
  static const List<double> negSprocketTickFractions = <double>[
    0.26,
    0.42,
    0.58,
  ];
  static const double trimBadgeCenterX = 0.76;
  static const double trimBadgeCenterY = 0.74;
  static const double trimBadgeRadius = 0.19;
  static const double trimBadgeCutoutRadius = 0.25;
  static const double trimMinusHalfSpan = 0.095;
  static const double saveArrowShaftTopOffset = 0.09;
  static const double saveArrowShaftBottomOffset = 0.09;
  static const double saveArrowHeadSpread = 0.065;
  static const double saveArrowHeadBackOffset = 0.03;

  // 35mm film-negative frame with sprocket perforations (`RawNegativeVectorIcon`).
  static const double rawFrameLeft = 0.10;
  static const double rawFrameTop = 0.18;
  static const double rawFrameWidth = 0.80;
  static const double rawFrameHeight = 0.64;
  static const double rawFrameCornerRadius = 0.08;
  static const double rawTopRebateY = 0.31;
  static const double rawBottomRebateY = 0.69;
  static const List<double> rawSprocketTickFractions = <double>[
    0.26,
    0.42,
    0.58,
    0.74,
  ];

  // Unsave export tray + corner/top cross badge normalized coordinates.
  static const double trayLeft = 0.15;
  static const double trayRight = 0.85;
  static const double trayRimY = 0.60;
  static const double trayBottomY = 0.86;
  static const double trayCornerRadius = 0.09;
  static const double unsaveBadgeCenterX = 0.50;
  static const double unsaveBadgeCenterY = 0.34;
  static const double unsaveBadgeRadius = 0.22;
  static const double unsaveCrossHalfArm = 0.085;

  // Overlapping film-frame layers (`StackLayersVectorIcon`).
  static const double stackFrontLeft = 0.10;
  static const double stackFrontTop = 0.30;
  static const double stackFrontWidth = 0.58;
  static const double stackFrontHeight = 0.54;
  static const double stackMidShiftX = 0.11;
  static const double stackMidShiftY = -0.10;
  static const double stackBackShiftX = 0.22;
  static const double stackBackShiftY = -0.20;
  static const double stackCornerRadius = 0.08;
  static const double stackInnerApertureInsetX = 0.11;
  static const double stackInnerApertureInsetY = 0.12;

  // Layered film frame + corner `+` badge (`StackAddRenderVectorIcon`).
  static const double addFrameLeft = 0.09;
  static const double addFrameTop = 0.22;
  static const double addFrameWidth = 0.58;
  static const double addFrameHeight = 0.54;
  static const double addRearShiftX = 0.12;
  static const double addRearShiftY = -0.11;
  static const double addBadgeCenterX = 0.77;
  static const double addBadgeCenterY = 0.74;
  static const double addBadgeRadius = 0.19;
  static const double addBadgeCutoutRadius = 0.25;
  static const double addPlusHalfArm = 0.095;

  // Rendered photo sheet with `×` preserving sprocketed negative (`RemoveRenderKeepRawVectorIcon`).
  static const double keepRawLeft = 0.08;
  static const double keepRawTop = 0.14;
  static const double keepRawWidth = 0.58;
  static const double keepRawHeight = 0.52;
  static const double keepRawSprocketBandH = 0.11;
  static const List<double> keepRawSprocketTicks = <double>[0.20, 0.36, 0.52];
  static const double removeSheetLeft = 0.26;
  static const double removeSheetTop = 0.30;
  static const double removeSheetWidth = 0.52;
  static const double removeSheetHeight = 0.50;
  static const double removeCrossCenterX = 0.78;
  static const double removeCrossCenterY = 0.76;
  static const double removeCrossRadius = 0.18;
  static const double removeCrossCutoutRadius = 0.24;
  static const double removeCrossHalfArm = 0.075;

  // Sprocketed negative strip with central exposure brackets (`RawNegativeBadgeVectorIcon`).
  static const double badgeStripLeft = 0.08;
  static const double badgeStripTop = 0.16;
  static const double badgeStripWidth = 0.84;
  static const double badgeStripHeight = 0.68;
  static const double badgeStripTopRebateY = 0.29;
  static const double badgeStripBottomRebateY = 0.71;
  static const List<double> badgeStripSprockets = <double>[
    0.22,
    0.38,
    0.62,
    0.78,
  ];
  static const double badgeGateLeft = 0.28;
  static const double badgeGateRight = 0.72;
  static const double badgeGateTop = 0.37;
  static const double badgeGateBottom = 0.63;
  static const double badgeGateArm = 0.10;

  // Storage cylinder + upward space-reclaim spark (`ReclaimStorageSparkVectorIcon`).
  static const double storageLeft = 0.12;
  static const double storageRight = 0.68;
  static const double storageTopCenterY = 0.27;
  static const double storageBottomCenterY = 0.75;
  static const double storageMidDiscY = 0.51;
  static const double storageEllipseHalfH = 0.10;
  static const double sparkCenterX = 0.80;
  static const double sparkCenterY = 0.28;
  static const double sparkOuterArm = 0.14;
  static const double sparkDiagArm = 0.075;
  static const double sparkCutoutRadius = 0.20;
  static const double halfTurnRadians = 3.141592653589793;
}

Widget _buildSquareExportVectorIcon({
  required double size,
  required Color? color,
  required CustomPainter Function(Color effectiveColor) painterBuilder,
}) =>
    RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: painterBuilder(color ?? FilmicColors.seleniumSecondary),
      ),
    );

void _paintSprocketedRawNegativeFrame(
  Canvas canvas,
  Size size, {
  required Color color,
}) {
  final w = size.width;
  final h = size.height;
  final framePaint = Paint()
    ..color = color
    ..style = PaintingStyle.stroke
    ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  final rebatePaint = Paint()
    ..color = color.withValues(alpha: _ExportPruneIconMetrics.rebateAlpha)
    ..style = PaintingStyle.stroke
    ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
    ..strokeCap = StrokeCap.round;

  final left = w * _ExportPruneIconMetrics.rawFrameLeft;
  final top = h * _ExportPruneIconMetrics.rawFrameTop;
  final right = left + w * _ExportPruneIconMetrics.rawFrameWidth;
  final bottom = top + h * _ExportPruneIconMetrics.rawFrameHeight;
  final topRebateY = h * _ExportPruneIconMetrics.rawTopRebateY;
  final bottomRebateY = h * _ExportPruneIconMetrics.rawBottomRebateY;

  canvas.drawRRect(
    RRect.fromRectAndRadius(
      Rect.fromLTRB(left, top, right, bottom),
      Radius.circular(w * _ExportPruneIconMetrics.rawFrameCornerRadius),
    ),
    framePaint,
  );
  canvas.drawLine(
    Offset(left, topRebateY),
    Offset(right, topRebateY),
    rebatePaint,
  );
  canvas.drawLine(
    Offset(left, bottomRebateY),
    Offset(right, bottomRebateY),
    rebatePaint,
  );
  for (final tickFrac in _ExportPruneIconMetrics.rawSprocketTickFractions) {
    final tickX = w * tickFrac;
    canvas.drawLine(
      Offset(tickX, top),
      Offset(tickX, topRebateY),
      rebatePaint,
    );
    canvas.drawLine(
      Offset(tickX, bottomRebateY),
      Offset(tickX, bottom),
      rebatePaint,
    );
  }
}

/// Minimal 35mm film-negative frame with sprocket perforations for RAW / DNG export.
class RawNegativeVectorIcon extends StatelessWidget {
  const RawNegativeVectorIcon({
    super.key,
    this.size = _ExportPruneIconMetrics.defaultSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) => _buildSquareExportVectorIcon(
        size: size,
        color: color,
        painterBuilder: (effectiveColor) =>
            _RawNegativeVectorPainter(color: effectiveColor),
      );
}

class _RawNegativeVectorPainter extends CustomPainter {
  const _RawNegativeVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    _paintSprocketedRawNegativeFrame(canvas, size, color: color);
  }

  @override
  bool shouldRepaint(covariant _RawNegativeVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

void _paintSprocketedRawNegativeWithCornerBadge(
  Canvas canvas,
  Size size, {
  required Color color,
  required void Function(Canvas canvas, Offset center, double w, Paint paint)
      paintBadgeGlyph,
}) {
  final w = size.width;
  final h = size.height;
  if (w <= 0 || h <= 0) {
    return;
  }

  final badgeCenter = Offset(
    w * _ExportPruneIconMetrics.trimBadgeCenterX,
    h * _ExportPruneIconMetrics.trimBadgeCenterY,
  );
  final cutoutPath = Path.combine(
    PathOperation.difference,
    Path()..addRect(Offset.zero & size),
    Path()
      ..addOval(
        Rect.fromCircle(
          center: badgeCenter,
          radius: w * _ExportPruneIconMetrics.trimBadgeCutoutRadius,
        ),
      ),
  );

  final framePaint = Paint()
    ..color = color
    ..style = PaintingStyle.stroke
    ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  final rebatePaint = Paint()
    ..color = color.withValues(alpha: _ExportPruneIconMetrics.rebateAlpha)
    ..style = PaintingStyle.stroke
    ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
    ..strokeCap = StrokeCap.round;

  final negLeft = w * _ExportPruneIconMetrics.negLeft;
  final negTop = h * _ExportPruneIconMetrics.negTop;
  final negRight = negLeft + w * _ExportPruneIconMetrics.negWidth;
  final negBottom = negTop + h * _ExportPruneIconMetrics.negHeight;
  final topRebateY = h * _ExportPruneIconMetrics.negTopRebateY;
  final bottomRebateY = h * _ExportPruneIconMetrics.negBottomRebateY;

  canvas.save();
  canvas.clipPath(cutoutPath);
  canvas.drawRRect(
    RRect.fromRectAndRadius(
      Rect.fromLTRB(negLeft, negTop, negRight, negBottom),
      Radius.circular(w * _ExportPruneIconMetrics.negCornerRadius),
    ),
    framePaint,
  );
  canvas.drawLine(
    Offset(negLeft, topRebateY),
    Offset(negRight, topRebateY),
    rebatePaint,
  );
  canvas.drawLine(
    Offset(negLeft, bottomRebateY),
    Offset(negRight, bottomRebateY),
    rebatePaint,
  );
  for (final tickFrac in _ExportPruneIconMetrics.negSprocketTickFractions) {
    final tickX = w * tickFrac;
    canvas.drawLine(
      Offset(tickX, negTop),
      Offset(tickX, topRebateY),
      rebatePaint,
    );
    canvas.drawLine(
      Offset(tickX, bottomRebateY),
      Offset(tickX, negBottom),
      rebatePaint,
    );
  }
  canvas.restore();

  final badgeRadius = w * _ExportPruneIconMetrics.trimBadgeRadius;
  canvas.drawCircle(badgeCenter, badgeRadius, framePaint);
  paintBadgeGlyph(canvas, badgeCenter, w, framePaint);
}

/// Custom vector icon for saving/exporting an internal 16-bit RAW `.dng` or
/// original Log master (`35mm` negative frame + down-arrow badge).
class RawNegativeSaveVectorIcon extends StatelessWidget {
  const RawNegativeSaveVectorIcon({
    super.key,
    this.size = _ExportPruneIconMetrics.defaultSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) => _buildSquareExportVectorIcon(
        size: size,
        color: color,
        painterBuilder: (effectiveColor) =>
            _RawNegativeSaveVectorPainter(color: effectiveColor),
      );
}

class _RawNegativeSaveVectorPainter extends CustomPainter {
  const _RawNegativeSaveVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    _paintSprocketedRawNegativeWithCornerBadge(
      canvas,
      size,
      color: color,
      paintBadgeGlyph: (c, center, w, paint) {
        final topY =
            center.dy - w * _ExportPruneIconMetrics.saveArrowShaftTopOffset;
        final tipY =
            center.dy + w * _ExportPruneIconMetrics.saveArrowShaftBottomOffset;
        final spread = w * _ExportPruneIconMetrics.saveArrowHeadSpread;
        final headY =
            center.dy + w * _ExportPruneIconMetrics.saveArrowHeadBackOffset;
        c.drawLine(Offset(center.dx, topY), Offset(center.dx, tipY), paint);
        final head = Path()
          ..moveTo(center.dx - spread, headY)
          ..lineTo(center.dx, tipY)
          ..lineTo(center.dx + spread, headY);
        c.drawPath(head, paint);
      },
    );
  }

  @override
  bool shouldRepaint(covariant _RawNegativeSaveVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Custom vector icon for pruning internal 16-bit RAW `.dng` negatives while
/// retaining the developed positive JPEG/WebP (`35mm` negative frame + minus trim badge).
class RawNegativePruneVectorIcon extends StatelessWidget {
  const RawNegativePruneVectorIcon({
    super.key,
    this.size = _ExportPruneIconMetrics.defaultSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) => _buildSquareExportVectorIcon(
        size: size,
        color: color,
        painterBuilder: (effectiveColor) =>
            _RawNegativePruneVectorPainter(color: effectiveColor),
      );
}

class _RawNegativePruneVectorPainter extends CustomPainter {
  const _RawNegativePruneVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    _paintSprocketedRawNegativeWithCornerBadge(
      canvas,
      size,
      color: color,
      paintBadgeGlyph: (c, center, w, paint) {
        final minusHalf = w * _ExportPruneIconMetrics.trimMinusHalfSpan;
        c.drawLine(
          Offset(center.dx - minusHalf, center.dy),
          Offset(center.dx + minusHalf, center.dy),
          paint,
        );
      },
    );
  }

  @override
  bool shouldRepaint(covariant _RawNegativePruneVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Custom vector icon for removing an external saved library/gallery copy while
/// keeping the internal Darkroom roll item untouched (export tray + `×` badge,
/// visually distinct from [TrashCanVectorIcon]).
class UnsaveExportVectorIcon extends StatelessWidget {
  const UnsaveExportVectorIcon({
    super.key,
    this.size = _ExportPruneIconMetrics.defaultSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) => _buildSquareExportVectorIcon(
        size: size,
        color: color,
        painterBuilder: (effectiveColor) =>
            _UnsaveExportVectorPainter(color: effectiveColor),
      );
}

class _UnsaveExportVectorPainter extends CustomPainter {
  const _UnsaveExportVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final left = w * _ExportPruneIconMetrics.trayLeft;
    final right = w * _ExportPruneIconMetrics.trayRight;
    final rimY = h * _ExportPruneIconMetrics.trayRimY;
    final bottomY = h * _ExportPruneIconMetrics.trayBottomY;
    final cornerR = w * _ExportPruneIconMetrics.trayCornerRadius;

    final trayPath = Path()
      ..moveTo(left, rimY)
      ..lineTo(left, bottomY - cornerR)
      ..quadraticBezierTo(left, bottomY, left + cornerR, bottomY)
      ..lineTo(right - cornerR, bottomY)
      ..quadraticBezierTo(right, bottomY, right, bottomY - cornerR)
      ..lineTo(right, rimY);
    canvas.drawPath(trayPath, strokePaint);

    final badgeCenter = Offset(
      w * _ExportPruneIconMetrics.unsaveBadgeCenterX,
      h * _ExportPruneIconMetrics.unsaveBadgeCenterY,
    );
    final badgeRadius = w * _ExportPruneIconMetrics.unsaveBadgeRadius;
    final arm = w * _ExportPruneIconMetrics.unsaveCrossHalfArm;
    final badgeStrokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.detailStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawCircle(badgeCenter, badgeRadius, badgeStrokePaint);
    canvas.drawLine(
      Offset(badgeCenter.dx - arm, badgeCenter.dy - arm),
      Offset(badgeCenter.dx + arm, badgeCenter.dy + arm),
      badgeStrokePaint,
    );
    canvas.drawLine(
      Offset(badgeCenter.dx + arm, badgeCenter.dy - arm),
      Offset(badgeCenter.dx - arm, badgeCenter.dy + arm),
      badgeStrokePaint,
    );
  }

  @override
  bool shouldRepaint(covariant _UnsaveExportVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}
