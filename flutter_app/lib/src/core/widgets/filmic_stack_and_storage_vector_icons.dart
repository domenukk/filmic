part of 'filmic_export_prune_vector_icons.dart';

/// Crisp overlapping 3-layer film-frame stack glyph for `[⧉ N]` stack badges
/// and `DarkroomStackSwitcherPill`.
class StackLayersVectorIcon extends StatelessWidget {
  const StackLayersVectorIcon({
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
            _StackLayersVectorPainter(color: effectiveColor),
      );
}

class _StackLayersVectorPainter extends CustomPainter {
  const _StackLayersVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final cornerR =
        Radius.circular(w * _ExportPruneIconMetrics.stackCornerRadius);
    final inflate = w * _ExportPruneIconMetrics.frontCutoutInflateRatio;
    final frontRect = Rect.fromLTWH(
      w * _ExportPruneIconMetrics.stackFrontLeft,
      h * _ExportPruneIconMetrics.stackFrontTop,
      w * _ExportPruneIconMetrics.stackFrontWidth,
      h * _ExportPruneIconMetrics.stackFrontHeight,
    );
    final midRect = frontRect.shift(
      Offset(
        w * _ExportPruneIconMetrics.stackMidShiftX,
        h * _ExportPruneIconMetrics.stackMidShiftY,
      ),
    );
    final backRect = frontRect.shift(
      Offset(
        w * _ExportPruneIconMetrics.stackBackShiftX,
        h * _ExportPruneIconMetrics.stackBackShiftY,
      ),
    );

    final rearPaint = Paint()
      ..color = color.withValues(alpha: _ExportPruneIconMetrics.rearLayerAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final frontPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final clipMid = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()
        ..addRRect(
            RRect.fromRectAndRadius(frontRect.inflate(inflate), cornerR)),
    );
    final clipBack = Path.combine(
      PathOperation.difference,
      clipMid,
      Path()
        ..addRRect(RRect.fromRectAndRadius(midRect.inflate(inflate), cornerR)),
    );

    canvas.save();
    canvas.clipPath(clipBack);
    canvas.drawRRect(RRect.fromRectAndRadius(backRect, cornerR), rearPaint);
    canvas.restore();

    canvas.save();
    canvas.clipPath(clipMid);
    canvas.drawRRect(RRect.fromRectAndRadius(midRect, cornerR), rearPaint);
    canvas.restore();

    canvas.drawRRect(RRect.fromRectAndRadius(frontRect, cornerR), frontPaint);
    final innerGate = Rect.fromLTRB(
      frontRect.left + w * _ExportPruneIconMetrics.stackInnerApertureInsetX,
      frontRect.top + h * _ExportPruneIconMetrics.stackInnerApertureInsetY,
      frontRect.right - w * _ExportPruneIconMetrics.stackInnerApertureInsetX,
      frontRect.bottom - h * _ExportPruneIconMetrics.stackInnerApertureInsetY,
    );
    canvas.drawRect(innerGate, rearPaint);
  }

  @override
  bool shouldRepaint(covariant _StackLayersVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Layered film frame with a crisp corner `+` badge for Film Lab
/// `Save as New Render` and Darkroom duplicate/new-version menus and overview
/// info sheet (`DarkroomStackSwitcherPill` uses [PlusHairlineVectorIcon]).
class StackAddRenderVectorIcon extends StatelessWidget {
  const StackAddRenderVectorIcon({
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
            _StackAddRenderVectorPainter(color: effectiveColor),
      );
}

class _StackAddRenderVectorPainter extends CustomPainter {
  const _StackAddRenderVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final cornerR =
        Radius.circular(w * _ExportPruneIconMetrics.stackCornerRadius);
    final inflate = w * _ExportPruneIconMetrics.frontCutoutInflateRatio;
    final frontRect = Rect.fromLTWH(
      w * _ExportPruneIconMetrics.addFrameLeft,
      h * _ExportPruneIconMetrics.addFrameTop,
      w * _ExportPruneIconMetrics.addFrameWidth,
      h * _ExportPruneIconMetrics.addFrameHeight,
    );
    final rearRect = frontRect.shift(
      Offset(
        w * _ExportPruneIconMetrics.addRearShiftX,
        h * _ExportPruneIconMetrics.addRearShiftY,
      ),
    );
    final badgeCenter = Offset(
      w * _ExportPruneIconMetrics.addBadgeCenterX,
      h * _ExportPruneIconMetrics.addBadgeCenterY,
    );

    final badgeCutout = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()
        ..addOval(
          Rect.fromCircle(
            center: badgeCenter,
            radius: w * _ExportPruneIconMetrics.addBadgeCutoutRadius,
          ),
        ),
    );
    final rearCutout = Path.combine(
      PathOperation.difference,
      badgeCutout,
      Path()
        ..addRRect(
            RRect.fromRectAndRadius(frontRect.inflate(inflate), cornerR)),
    );

    final rearPaint = Paint()
      ..color = color.withValues(alpha: _ExportPruneIconMetrics.rearLayerAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.detailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final frontPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.save();
    canvas.clipPath(rearCutout);
    canvas.drawRRect(RRect.fromRectAndRadius(rearRect, cornerR), rearPaint);
    canvas.restore();

    canvas.save();
    canvas.clipPath(badgeCutout);
    canvas.drawRRect(RRect.fromRectAndRadius(frontRect, cornerR), frontPaint);
    canvas.restore();

    final badgeR = w * _ExportPruneIconMetrics.addBadgeRadius;
    final arm = w * _ExportPruneIconMetrics.addPlusHalfArm;
    canvas.drawCircle(badgeCenter, badgeR, frontPaint);
    canvas.drawLine(
      Offset(badgeCenter.dx - arm, badgeCenter.dy),
      Offset(badgeCenter.dx + arm, badgeCenter.dy),
      frontPaint,
    );
    canvas.drawLine(
      Offset(badgeCenter.dx, badgeCenter.dy - arm),
      Offset(badgeCenter.dx, badgeCenter.dy + arm),
      frontPaint,
    );
  }

  @override
  bool shouldRepaint(covariant _StackAddRenderVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Crisp, borderless monochrome rangefinder hairline `+` glyph for trailing
/// `New Version` actions inside `DarkroomStackSwitcherPill`.
class PlusHairlineVectorIcon extends StatelessWidget {
  const PlusHairlineVectorIcon({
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
            _PlusHairlineVectorPainter(color: effectiveColor),
      );
}

class _PlusHairlineVectorPainter extends CustomPainter {
  const _PlusHairlineVectorPainter({required this.color});

  static const double _centerRatio = 0.5;
  static const double _halfArmRatio = 0.28;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final cx = w * _centerRatio;
    final cy = h * _centerRatio;
    final armX = w * _halfArmRatio;
    final armY = h * _halfArmRatio;
    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawLine(Offset(cx - armX, cy), Offset(cx + armX, cy), strokePaint);
    canvas.drawLine(Offset(cx, cy - armY), Offset(cx, cy + armY), strokePaint);
  }

  @override
  bool shouldRepaint(covariant _PlusHairlineVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Rendered photo sheet with a subtle `×` badge while preserving the sprocketed
/// negative edge behind it (`Remove Render (Keep RAW)` / `Delete This Render`).
class RemoveRenderKeepRawVectorIcon extends StatelessWidget {
  const RemoveRenderKeepRawVectorIcon({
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
            _RemoveRenderKeepRawVectorPainter(color: effectiveColor),
      );
}

class _RemoveRenderKeepRawVectorPainter extends CustomPainter {
  const _RemoveRenderKeepRawVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final cornerR =
        Radius.circular(w * _ExportPruneIconMetrics.negCornerRadius);
    final inflate = w * _ExportPruneIconMetrics.frontCutoutInflateRatio;
    final negRect = Rect.fromLTWH(
      w * _ExportPruneIconMetrics.keepRawLeft,
      h * _ExportPruneIconMetrics.keepRawTop,
      w * _ExportPruneIconMetrics.keepRawWidth,
      h * _ExportPruneIconMetrics.keepRawHeight,
    );
    final sheetRect = Rect.fromLTWH(
      w * _ExportPruneIconMetrics.removeSheetLeft,
      h * _ExportPruneIconMetrics.removeSheetTop,
      w * _ExportPruneIconMetrics.removeSheetWidth,
      h * _ExportPruneIconMetrics.removeSheetHeight,
    );
    final crossCenter = Offset(
      w * _ExportPruneIconMetrics.removeCrossCenterX,
      h * _ExportPruneIconMetrics.removeCrossCenterY,
    );

    final crossCutout = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()
        ..addOval(
          Rect.fromCircle(
            center: crossCenter,
            radius: w * _ExportPruneIconMetrics.removeCrossCutoutRadius,
          ),
        ),
    );
    final negCutout = Path.combine(
      PathOperation.difference,
      crossCutout,
      Path()
        ..addRRect(
            RRect.fromRectAndRadius(sheetRect.inflate(inflate), cornerR)),
    );

    final negPaint = Paint()
      ..color = color.withValues(alpha: _ExportPruneIconMetrics.rearLayerAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final sheetPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.save();
    canvas.clipPath(negCutout);
    canvas.drawRRect(RRect.fromRectAndRadius(negRect, cornerR), negPaint);
    final rebateY =
        negRect.top + h * _ExportPruneIconMetrics.keepRawSprocketBandH;
    canvas.drawLine(
      Offset(negRect.left, rebateY),
      Offset(negRect.right, rebateY),
      negPaint,
    );
    for (final tickFrac in _ExportPruneIconMetrics.keepRawSprocketTicks) {
      final tickX = w * tickFrac;
      canvas.drawLine(
        Offset(tickX, negRect.top),
        Offset(tickX, rebateY),
        negPaint,
      );
    }
    canvas.restore();

    canvas.save();
    canvas.clipPath(crossCutout);
    canvas.drawRRect(RRect.fromRectAndRadius(sheetRect, cornerR), sheetPaint);
    canvas.restore();

    final badgeR = w * _ExportPruneIconMetrics.removeCrossRadius;
    final arm = w * _ExportPruneIconMetrics.removeCrossHalfArm;
    canvas.drawCircle(crossCenter, badgeR, sheetPaint);
    canvas.drawLine(
      Offset(crossCenter.dx - arm, crossCenter.dy - arm),
      Offset(crossCenter.dx + arm, crossCenter.dy + arm),
      sheetPaint,
    );
    canvas.drawLine(
      Offset(crossCenter.dx + arm, crossCenter.dy - arm),
      Offset(crossCenter.dx - arm, crossCenter.dy + arm),
      sheetPaint,
    );
  }

  @override
  bool shouldRepaint(covariant _RemoveRenderKeepRawVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Sprocketed 35mm negative strip with optical exposure-gate corner brackets
/// for `RAW-only` badges and `Develop Render` CTAs.
class RawNegativeBadgeVectorIcon extends StatelessWidget {
  const RawNegativeBadgeVectorIcon({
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
            _RawNegativeBadgeVectorPainter(color: effectiveColor),
      );
}

class _RawNegativeBadgeVectorPainter extends CustomPainter {
  const _RawNegativeBadgeVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final framePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final detailPaint = Paint()
      ..color = color.withValues(alpha: _ExportPruneIconMetrics.rebateAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
      ..strokeCap = StrokeCap.round;

    final left = w * _ExportPruneIconMetrics.badgeStripLeft;
    final top = h * _ExportPruneIconMetrics.badgeStripTop;
    final right = left + w * _ExportPruneIconMetrics.badgeStripWidth;
    final bottom = top + h * _ExportPruneIconMetrics.badgeStripHeight;
    final topRebate = h * _ExportPruneIconMetrics.badgeStripTopRebateY;
    final bottomRebate = h * _ExportPruneIconMetrics.badgeStripBottomRebateY;

    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTRB(left, top, right, bottom),
        Radius.circular(w * _ExportPruneIconMetrics.rawFrameCornerRadius),
      ),
      framePaint,
    );
    canvas.drawLine(
        Offset(left, topRebate), Offset(right, topRebate), detailPaint);
    canvas.drawLine(
      Offset(left, bottomRebate),
      Offset(right, bottomRebate),
      detailPaint,
    );
    for (final tick in _ExportPruneIconMetrics.badgeStripSprockets) {
      final tx = w * tick;
      canvas.drawLine(Offset(tx, top), Offset(tx, topRebate), detailPaint);
      canvas.drawLine(
        Offset(tx, bottomRebate),
        Offset(tx, bottom),
        detailPaint,
      );
    }

    final gLeft = w * _ExportPruneIconMetrics.badgeGateLeft;
    final gRight = w * _ExportPruneIconMetrics.badgeGateRight;
    final gTop = h * _ExportPruneIconMetrics.badgeGateTop;
    final gBottom = h * _ExportPruneIconMetrics.badgeGateBottom;
    final armX = w * _ExportPruneIconMetrics.badgeGateArm;
    final armY = h * _ExportPruneIconMetrics.badgeGateArm;
    canvas.drawLine(
        Offset(gLeft, gTop), Offset(gLeft + armX, gTop), framePaint);
    canvas.drawLine(
        Offset(gLeft, gTop), Offset(gLeft, gTop + armY), framePaint);
    canvas.drawLine(
        Offset(gRight - armX, gTop), Offset(gRight, gTop), framePaint);
    canvas.drawLine(
        Offset(gRight, gTop), Offset(gRight, gTop + armY), framePaint);
    canvas.drawLine(
      Offset(gLeft, gBottom - armY),
      Offset(gLeft, gBottom),
      framePaint,
    );
    canvas.drawLine(
      Offset(gLeft, gBottom),
      Offset(gLeft + armX, gBottom),
      framePaint,
    );
    canvas.drawLine(
      Offset(gRight - armX, gBottom),
      Offset(gRight, gBottom),
      framePaint,
    );
    canvas.drawLine(
      Offset(gRight, gBottom - armY),
      Offset(gRight, gBottom),
      framePaint,
    );
  }

  @override
  bool shouldRepaint(covariant _RawNegativeBadgeVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Storage cylinder with corner reclaim spark glyph for `Reclaim Pruned Space`
/// and `Reclaim Space`.
class ReclaimStorageSparkVectorIcon extends StatelessWidget {
  const ReclaimStorageSparkVectorIcon({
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
            _ReclaimStorageSparkVectorPainter(color: effectiveColor),
      );
}

class _ReclaimStorageSparkVectorPainter extends CustomPainter {
  const _ReclaimStorageSparkVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    final sparkCenter = Offset(
      w * _ExportPruneIconMetrics.sparkCenterX,
      h * _ExportPruneIconMetrics.sparkCenterY,
    );
    final sparkCutout = Path.combine(
      PathOperation.difference,
      Path()..addRect(Offset.zero & size),
      Path()
        ..addOval(
          Rect.fromCircle(
            center: sparkCenter,
            radius: w * _ExportPruneIconMetrics.sparkCutoutRadius,
          ),
        ),
    );

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.primaryStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final detailPaint = Paint()
      ..color = color.withValues(alpha: _ExportPruneIconMetrics.rebateAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ExportPruneIconMetrics.fineStrokeWidth
      ..strokeCap = StrokeCap.round;

    final left = w * _ExportPruneIconMetrics.storageLeft;
    final right = w * _ExportPruneIconMetrics.storageRight;
    final topY = h * _ExportPruneIconMetrics.storageTopCenterY;
    final midY = h * _ExportPruneIconMetrics.storageMidDiscY;
    final bottomY = h * _ExportPruneIconMetrics.storageBottomCenterY;
    final ry = h * _ExportPruneIconMetrics.storageEllipseHalfH;

    canvas.save();
    canvas.clipPath(sparkCutout);
    canvas.drawOval(
      Rect.fromLTRB(left, topY - ry, right, topY + ry),
      strokePaint,
    );
    canvas.drawLine(Offset(left, topY), Offset(left, bottomY), strokePaint);
    canvas.drawLine(Offset(right, topY), Offset(right, bottomY), strokePaint);
    canvas.drawArc(
      Rect.fromLTRB(left, midY - ry, right, midY + ry),
      0.0,
      _ExportPruneIconMetrics.halfTurnRadians,
      false,
      detailPaint,
    );
    canvas.drawArc(
      Rect.fromLTRB(left, bottomY - ry, right, bottomY + ry),
      0.0,
      _ExportPruneIconMetrics.halfTurnRadians,
      false,
      strokePaint,
    );
    canvas.restore();

    final arm = w * _ExportPruneIconMetrics.sparkOuterArm;
    final diag = w * _ExportPruneIconMetrics.sparkDiagArm;
    canvas.drawLine(
      Offset(sparkCenter.dx - arm, sparkCenter.dy),
      Offset(sparkCenter.dx + arm, sparkCenter.dy),
      strokePaint,
    );
    canvas.drawLine(
      Offset(sparkCenter.dx, sparkCenter.dy - arm),
      Offset(sparkCenter.dx, sparkCenter.dy + arm),
      strokePaint,
    );
    canvas.drawLine(
      Offset(sparkCenter.dx - diag, sparkCenter.dy - diag),
      Offset(sparkCenter.dx + diag, sparkCenter.dy + diag),
      detailPaint,
    );
    canvas.drawLine(
      Offset(sparkCenter.dx + diag, sparkCenter.dy - diag),
      Offset(sparkCenter.dx - diag, sparkCenter.dy + diag),
      detailPaint,
    );
  }

  @override
  bool shouldRepaint(
    covariant _ReclaimStorageSparkVectorPainter oldDelegate,
  ) =>
      oldDelegate.color != color;
}
