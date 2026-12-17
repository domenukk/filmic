import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Subtle, borderless monochrome thermal status readout surfaced in
/// `TopTelemetryPlate` solely when device thermal pressure is `serious` or
/// `critical`.
class TopThermalPressureIndicator extends StatelessWidget {
  const TopThermalPressureIndicator({
    super.key,
    required this.pressure,
    this.counterRotationTurns = 0.0,
  });

  final CameraThermalPressure pressure;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    if (!pressure.isElevated) {
      return const SizedBox.shrink();
    }
    final color = switch (pressure.level) {
      ThermalPressureLevel.critical => FilmicColors.silverHalidePrimary,
      ThermalPressureLevel.serious ||
      ThermalPressureLevel.fair ||
      ThermalPressureLevel.nominal =>
        FilmicColors.seleniumSecondary,
    };
    final isCritical = switch (pressure.level) {
      ThermalPressureLevel.critical => true,
      ThermalPressureLevel.serious ||
      ThermalPressureLevel.fair ||
      ThermalPressureLevel.nominal =>
        false,
    };
    return Semantics(
      label: pressure.level.tooltip,
      child: Tooltip(
        message: pressure.level.tooltip,
        excludeFromSemantics: true,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: AnimatedRotation(
          turns: counterRotationTurns,
          duration: const Duration(
            milliseconds: LayoutConstants.counterRotationDurationMs,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              CustomPaint(
                size: const Size(
                  LayoutConstants.telemetryHeaderPillIconSize,
                  LayoutConstants.telemetryHeaderPillIconSize,
                ),
                painter: _ThermalThermometerPainter(
                  color: color,
                  isCritical: isCritical,
                ),
              ),
              const SizedBox(width: LayoutConstants.space4),
              Text(
                pressure.level.shortLabel,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: color,
                  fontSize: LayoutConstants.telemetryHeaderPillFontSize,
                  fontWeight: isCritical ? FontWeight.w600 : FontWeight.w500,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                  letterSpacing: LayoutConstants.telemetryReadoutLetterSpacing,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

final class _ThermalThermometerPainter extends CustomPainter {
  const _ThermalThermometerPainter({
    required this.color,
    required this.isCritical,
  });

  static const double _centerXRatio = 0.5;
  static const double _stemHalfWidthRatio = 0.14;
  static const double _stemTopRatio = 0.10;
  static const double _stemBottomRatio = 0.64;
  static const double _bulbCenterYRatio = 0.78;
  static const double _bulbRadiusRatio = 0.19;
  static const double _mercuryTopSeriousRatio = 0.42;
  static const double _mercuryTopCriticalRatio = 0.22;
  static const double _mercuryBulbFillRatio = 0.11;

  final Color color;
  final bool isCritical;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final cx = w * _centerXRatio;
    final stemHalfW = w * _stemHalfWidthRatio;
    final bulbCenter = Offset(cx, h * _bulbCenterYRatio);
    final bulbRadius = w * _bulbRadiusRatio;

    final outlinePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final stemRect = RRect.fromLTRBR(
      cx - stemHalfW,
      h * _stemTopRatio,
      cx + stemHalfW,
      h * _stemBottomRatio,
      Radius.circular(stemHalfW),
    );
    canvas.drawRRect(stemRect, outlinePaint);
    canvas.drawCircle(bulbCenter, bulbRadius, outlinePaint);

    final fillPaint = Paint()
      ..color = color
      ..style = PaintingStyle.fill;
    canvas.drawCircle(bulbCenter, w * _mercuryBulbFillRatio, fillPaint);

    final mercuryTopY =
        h * (isCritical ? _mercuryTopCriticalRatio : _mercuryTopSeriousRatio);
    canvas.drawLine(
      Offset(cx, mercuryTopY),
      bulbCenter,
      outlinePaint,
    );
  }

  @override
  bool shouldRepaint(_ThermalThermometerPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isCritical != isCritical;
}
