import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';

/// Paints the recessed chassis ratchet guide arc underneath the coupled
/// Film-Advance Ratchet Thumb Lever (`S`, `C`, `BKT` detents).
class ChassisRatchetGuidePainter extends CustomPainter {
  const ChassisRatchetGuidePainter({
    required this.windProgress,
    this.compact = false,
  });

  final double windProgress;
  final bool compact;

  static const double _compactGuideRadius = 41.0;
  static const double _regularGuideRadius = 43.0;
  static const double _minActiveWindProgress = 0.01;
  static const double _activeArcBaseAlpha = 0.35;
  static const double _activeArcProgressAlphaGain = 0.55;
  static const double _detentTickAlpha = 0.42;
  static const double _detentTickHalfLength = 2.4;
  static const double _repaintProgressEpsilon = 0.005;

  static final Paint _slotPaint = Paint()
    ..color = FilmicColors.chassisRatchetGroove
    ..style = PaintingStyle.stroke
    ..strokeWidth = LayoutConstants.chassisSlotStrokeWidth
    ..strokeCap = StrokeCap.round;

  static final Paint _tickPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _detentTickAlpha,
    )
    ..strokeWidth = LayoutConstants.chassisDetentTickStrokeWidth
    ..strokeCap = StrokeCap.round;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width * 0.5, size.height * 0.5);
    final guideRadius = compact ? _compactGuideRadius : _regularGuideRadius;
    const startAngle = LayoutConstants.filmAdvanceGuideStartAngleRad;
    const sweepAngle = LayoutConstants.filmAdvanceGuideSweepAngleRad;

    // Recessed track groove in the top plate chassis.
    canvas.drawArc(
      Rect.fromCircle(center: center, radius: guideRadius),
      startAngle,
      sweepAngle,
      false,
      _slotPaint,
    );

    // Subtle brass progress highlight along the ratchet arc when wound.
    if (windProgress > _minActiveWindProgress) {
      final activeArcPaint = Paint()
        ..color = FilmicColors.brassDialAccent.withValues(
          alpha:
              (_activeArcBaseAlpha + _activeArcProgressAlphaGain * windProgress)
                  .clamp(0.0, 1.0),
        )
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.chassisActiveArcStrokeWidth
        ..strokeCap = StrokeCap.round;
      canvas.drawArc(
        Rect.fromCircle(center: center, radius: guideRadius),
        startAngle,
        sweepAngle * windProgress.clamp(0.0, 1.0),
        false,
        activeArcPaint,
      );
    }

    // Mechanical pawl detent ticks along the right-hand arc.
    const detents = LayoutConstants.shutterRatchetDetentsCount;
    for (var i = 0; i < detents; i++) {
      final frac = detents > 1 ? i / (detents - 1).toDouble() : 0.0;
      final angle = startAngle + sweepAngle * frac;
      final innerPt = Offset(
        center.dx + math.cos(angle) * (guideRadius - _detentTickHalfLength),
        center.dy + math.sin(angle) * (guideRadius - _detentTickHalfLength),
      );
      final outerPt = Offset(
        center.dx + math.cos(angle) * (guideRadius + _detentTickHalfLength),
        center.dy + math.sin(angle) * (guideRadius + _detentTickHalfLength),
      );
      canvas.drawLine(innerPt, outerPt, _tickPaint);
    }
  }

  @override
  bool shouldRepaint(covariant ChassisRatchetGuidePainter oldDelegate) =>
      oldDelegate.compact != compact ||
      (oldDelegate.windProgress - windProgress).abs() > _repaintProgressEpsilon;
}

/// Paints the coaxial rangefinder Film-Advance Ratchet Thumb Lever arm and
/// contoured vulcanite thumb tip extending from behind the shutter bezel.
class ThumbLeverArmPainter extends CustomPainter {
  const ThumbLeverArmPainter({
    required this.windProgress,
    this.compact = false,
  });

  final double windProgress;
  final bool compact;

  static const Offset _regularTipCenterOffset = Offset(45.0, 0.5);
  static const Offset _compactTipCenterOffset = Offset(42.5, 0.5);
  static const double _regularReachScale = 1.00;
  static const double _compactReachScale = 0.94;
  static const double _compactThumbPadWidth = 8.8;
  static const double _compactThumbPadHeight = 7.2;
  static const int _compactKnurledRidgeCount = 3;
  static const double _compactKnurledRidgeStartDx = 2.4;
  static const double _armShadowElevation = 2.5;
  static const double _armBrassBaseLerp = 0.22;
  static const double _armBrassProgressLerpGain = 0.45;
  static const List<double> _armGradientStops = <double>[0.0, 0.52, 1.0];
  static const double _armBorderAlpha = 0.55;
  static const double _thumbPadBorderBaseAlpha = 0.55;
  static const double _thumbPadBorderProgressAlphaGain = 0.35;
  static const double _knurledRidgeAlpha = 0.42;
  static const double _knurledRidgeStartOffsetDx = 3.6;
  static const double _knurledRidgeHalfHeight = 2.2;
  static const double _repaintProgressEpsilon = 0.005;

  static final Path _armPath = Path();
  static final Paint _armBorderPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(alpha: _armBorderAlpha)
    ..style = PaintingStyle.stroke
    ..strokeWidth = LayoutConstants.fineHairlineThickness;
  static final Paint _vulcanitePadPaint = Paint()
    ..color = FilmicColors.leverVulcanitePad;
  static final Paint _ridgePaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _knurledRidgeAlpha,
    )
    ..strokeWidth = LayoutConstants.fineHairlineThickness
    ..strokeCap = StrokeCap.round;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width * 0.5, size.height * 0.5);
    _paintLeverArm(canvas, center);
    final tipCenter =
        center + (compact ? _compactTipCenterOffset : _regularTipCenterOffset);
    _paintThumbPad(canvas, tipCenter);
    _paintKnurledGrip(canvas, tipCenter);
  }

  void _paintLeverArm(Canvas canvas, Offset center) {
    final reachScale = compact ? _compactReachScale : _regularReachScale;
    final controlDx = LayoutConstants.thumbLeverControlDx * reachScale;
    final tipDx = LayoutConstants.thumbLeverTipDx * reachScale;
    final shaderOuterDx = LayoutConstants.thumbLeverShaderOuterDx * reachScale;
    // Cast metallic drop shadow below the lever arm.
    _armPath
      ..reset()
      ..moveTo(
        center.dx + LayoutConstants.thumbLeverBaseDx,
        center.dy - LayoutConstants.thumbLeverBaseHalfHeight,
      )
      ..quadraticBezierTo(
        center.dx + controlDx,
        center.dy - LayoutConstants.thumbLeverTopControlDy,
        center.dx + tipDx,
        center.dy - LayoutConstants.thumbLeverTipTopDy,
      )
      ..arcToPoint(
        Offset(
          center.dx + tipDx,
          center.dy + LayoutConstants.thumbLeverTipBottomDy,
        ),
        radius: const Radius.circular(LayoutConstants.thumbLeverTipArcRadius),
      )
      ..quadraticBezierTo(
        center.dx + controlDx,
        center.dy + LayoutConstants.thumbLeverBottomControlDy,
        center.dx + LayoutConstants.thumbLeverBaseDx,
        center.dy + LayoutConstants.thumbLeverBaseHalfHeight,
      )
      ..close();

    canvas.drawShadow(_armPath, Colors.black, _armShadowElevation, false);

    // Satin-chrome / brass forged lever arm body.
    final armRect = Rect.fromLTRB(
      center.dx + LayoutConstants.thumbLeverBaseDx,
      center.dy - LayoutConstants.thumbLeverShaderHalfHeight,
      center.dx + shaderOuterDx,
      center.dy + LayoutConstants.thumbLeverShaderHalfHeight,
    );
    final armPaint = Paint()
      ..shader =
          ui.Gradient.linear(armRect.topCenter, armRect.bottomCenter, <Color>[
            FilmicColors.leverSatinTop,
            Color.lerp(
              FilmicColors.leverSatinMid,
              FilmicColors.brassDialAccent,
              _armBrassBaseLerp + (windProgress * _armBrassProgressLerpGain),
            )!,
            FilmicColors.leverSatinShadow,
          ], _armGradientStops);
    canvas.drawPath(_armPath, armPaint);
    canvas.drawPath(_armPath, _armBorderPaint);
  }

  void _paintThumbPad(Canvas canvas, Offset tipCenter) {
    // Contoured vulcanite thumb pad at the tip of the lever.
    final tipRRect = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: tipCenter,
        width: compact ? _compactThumbPadWidth : LayoutConstants.thumbPadWidth,
        height: compact
            ? _compactThumbPadHeight
            : LayoutConstants.thumbPadHeight,
      ),
      const Radius.circular(LayoutConstants.thumbPadCornerRadius),
    );
    canvas.drawRRect(tipRRect, _vulcanitePadPaint);
    canvas.drawRRect(
      tipRRect,
      Paint()
        ..color = FilmicColors.brassDialAccent.withValues(
          alpha:
              _thumbPadBorderBaseAlpha +
              (_thumbPadBorderProgressAlphaGain * windProgress),
        )
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.fineHairlineThickness,
    );
  }

  void _paintKnurledGrip(Canvas canvas, Offset tipCenter) {
    // Tactile knurled grip ridges on the thumb tip.
    final ridgeCount = compact
        ? _compactKnurledRidgeCount
        : LayoutConstants.knurledGripRidgeCount;
    final startDx = compact
        ? _compactKnurledRidgeStartDx
        : _knurledRidgeStartOffsetDx;
    for (var i = 0; i < ridgeCount; i++) {
      final rx =
          tipCenter.dx -
          startDx +
          (i * LayoutConstants.knurledGripRidgeSpacing);
      canvas.drawLine(
        Offset(rx, tipCenter.dy - _knurledRidgeHalfHeight),
        Offset(rx, tipCenter.dy + _knurledRidgeHalfHeight),
        _ridgePaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant ThumbLeverArmPainter oldDelegate) =>
      oldDelegate.compact != compact ||
      (oldDelegate.windProgress - windProgress).abs() > _repaintProgressEpsilon;
}
