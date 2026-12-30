import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/camera_enums.dart';
import '../models/camera_state.dart';
import '../theme/filmic_colors.dart';
import 'filmic_action_vector_icons.dart';
import 'filmic_camera_mode_vector_icons.dart';
import 'filmic_editor_vector_icons.dart';
import 'filmic_photo_frame_vector_icons.dart';

export 'filmic_photo_frame_vector_icons.dart';
part 'filmic_hud_transport_vector_icons.dart';

/// Semantic vector icon kinds for `ProToolsHudBar`, `TopTelemetryPlate`,
/// `ScopesHudPanel`, and `ViewfinderPlate`.
enum ProToolVectorKind {
  grid,
  level,
  scopes,
  histogram,
  zebra,
  falseColor,
  peaking,
  bayerRaw,
  framingLines,
  photoFrame,
  aspectMask,
  selfTimer,
  afTracking,
  cameraSource,
  settings,
  toolsMenu,
  captureDrive,
  wbLock,
  flash,
  afAssist,
}

/// Canonical `<svg viewBox="0 0 24 24">` path specifications for camera HUD tools.
abstract final class _ProToolSvgPaths {
  static const double defaultChipIconSize = LayoutConstants.menuIconSize;
  static const double chipStrokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double plateStrokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double centerFraction = 0.50;
  static const double outerRadiusFraction = 0.36;
  static const double subCircleRadiusRatio = 0.32;
  static const double falseColorBandFillBaseAlpha = 0.24;
  static const double falseColorBandFillActiveBoostAlpha = 0.14;
  static const double bayerDotCoordTopLeft = 0.34;
  static const double bayerDotCoordBottomRight = 0.66;
  static const double bayerDotRadiusFraction = 0.06;
  static const double selfTimerCenterYOffset = 0.04;
  static const double selfTimerHandXRatio = 0.55;
  static const double selfTimerHandYRatio = 0.45;
  static const double selfTimerCapHalfWidthRatio = 0.35;
  static const double selfTimerCapYFraction = 0.14;
  static const int gearToothCount = 8;
  static const double settingsBoreRadiusRatio = 0.34;
  static const double settingsRimRadiusRatio = 0.72;
  static const double settingsToothOuterRatio = 0.96;
  static const double toolsMenuDotRadiusFraction = 0.08;
  static const List<double> toolsMenuDotXFractions = <double>[0.26, 0.50, 0.74];
  static const double plateLensCenterYFraction = 0.56;
  static const double plateLensRadiusFraction = 0.18;
  static const double plateSlashStartFraction = 0.22;
  static const double plateSlashEndXFraction = 0.78;
  static const double plateSlashEndYFraction = 0.84;
  static const double histogramFillBaseAlpha = 0.24;
  static const double histogramFillActiveBoostAlpha = 0.14;

  static const String grid3x3Path =
      'M 3.50 9.20 L 20.50 9.20 M 3.50 14.80 L 20.50 14.80 '
      'M 9.20 3.50 L 9.20 20.50 M 14.80 3.50 L 14.80 20.50';

  static const String levelWingsPath =
      'M 2.80 12.00 L 8.80 12.00 M 15.20 12.00 L 21.20 12.00 '
      'M 12.00 7.20 L 12.00 9.20 M 12.00 14.80 L 12.00 16.80';

  static const String scopesBarsPath =
      'M 4.50 18.50 L 4.50 11.00 M 8.20 18.50 L 8.20 6.50 '
      'M 12.00 18.50 L 12.00 9.50 M 15.80 18.50 L 15.80 5.00 '
      'M 19.50 18.50 L 19.50 12.50';

  static const String histogramCurvePath =
      'M 2.50 18.80 L 4.00 18.80 '
      'C 5.40 18.80 6.00 10.20 7.80 10.20 '
      'C 9.40 10.20 10.20 14.40 11.70 14.40 '
      'C 13.20 14.40 13.90 5.40 15.80 5.40 '
      'C 17.60 5.40 18.60 14.80 20.10 18.80 '
      'L 21.50 18.80 Z';

  static const String zebraStripesPath =
      'M 4.50 5.50 L 19.50 5.50 L 19.50 18.50 L 4.50 18.50 Z '
      'M 5.50 15.00 L 12.50 6.00 M 9.50 18.00 L 17.50 7.50 '
      'M 14.50 18.00 L 19.00 12.20';

  static const String falseColorFrameAndBandsPath =
      'M 3.80 5.20 L 20.20 5.20 L 20.20 18.80 L 3.80 18.80 Z '
      'M 3.80 9.40 L 8.80 9.40 L 10.80 7.50 L 15.20 7.50 L 17.00 9.40 L 20.20 9.40 '
      'M 3.80 12.90 L 7.40 12.90 L 9.40 11.10 L 14.00 11.10 L 15.80 12.90 L 20.20 12.90 '
      'M 3.80 16.00 L 12.20 16.00 L 13.80 14.60 L 20.20 14.60';

  static const String falseColorMidBandFillPath =
      'M 3.80 9.40 L 8.80 9.40 L 10.80 7.50 L 15.20 7.50 L 17.00 9.40 L 20.20 9.40 '
      'L 20.20 12.90 L 15.80 12.90 L 14.00 11.10 L 9.40 11.10 L 7.40 12.90 L 3.80 12.90 Z';

  static const String framingBrightlinePath =
      'M 4.00 8.50 L 4.00 5.00 L 7.50 5.00 '
      'M 16.50 5.00 L 20.00 5.00 L 20.00 8.50 '
      'M 4.00 15.50 L 4.00 19.00 L 7.50 19.00 '
      'M 16.50 19.00 L 20.00 19.00 L 20.00 15.50 '
      'M 8.20 9.00 L 15.80 9.00 L 15.80 15.00 L 8.20 15.00 Z';

  static const String aspectMaskPath =
      'M 3.50 6.00 L 20.50 6.00 L 20.50 18.00 L 3.50 18.00 Z '
      'M 3.50 9.00 L 20.50 9.00 M 3.50 15.00 L 20.50 15.00';

  static const String bayerMosaicPath =
      'M 4.50 4.50 L 19.50 4.50 L 19.50 19.50 L 4.50 19.50 Z '
      'M 12.00 4.50 L 12.00 19.50 M 4.50 12.00 L 19.50 12.00';

  static const String afTrackingPath =
      'M 4.50 8.50 L 4.50 4.50 L 8.50 4.50 '
      'M 15.50 4.50 L 19.50 4.50 L 19.50 8.50 '
      'M 4.50 15.50 L 4.50 19.50 L 8.50 19.50 '
      'M 15.50 19.50 L 19.50 19.50 L 19.50 15.50 '
      'M 12.00 9.20 L 12.00 14.80 M 9.20 12.00 L 14.80 12.00';

  static const String wbLockShacklePath =
      'M 8.20 11.00 L 8.20 8.20 C 8.20 5.80 9.80 4.20 12.00 4.20 '
      'C 14.20 4.20 15.80 5.80 15.80 8.20 L 15.80 11.00 '
      'M 6.20 11.00 L 17.80 11.00 L 17.80 19.50 L 6.20 19.50 Z';

  static const String captureDrivePath =
      'M 4.50 7.00 L 16.50 7.00 L 16.50 17.50 L 4.50 17.50 Z '
      'M 8.00 4.50 L 19.50 4.50 L 19.50 15.00';

  static const String flashBoltPath =
      'M 13.20 3.50 L 6.50 13.00 L 11.80 13.00 '
      'L 10.80 20.50 L 17.50 11.00 L 12.20 11.00 Z';

  static const String afAssistBeamPath =
      'M 4.20 8.50 L 4.20 5.00 L 7.80 5.00 '
      'M 4.20 15.50 L 4.20 19.00 L 7.80 19.00 '
      'M 13.80 6.80 L 10.20 12.20 L 13.60 12.20 '
      'L 12.60 17.20 L 16.60 11.60 L 13.20 11.60 Z '
      'M 18.80 8.20 L 20.60 7.00 '
      'M 19.20 12.00 L 21.20 12.00 '
      'M 18.80 15.80 L 20.60 17.00';

  static const String plateCameraBodyPath =
      'M 3.50 7.50 L 7.20 7.50 L 8.80 5.20 L 15.20 5.20 L 16.80 7.50 '
      'L 20.50 7.50 L 20.50 18.80 L 3.50 18.80 Z';
}

/// Custom animated `<svg viewBox="0 0 24 24">` vector icon for camera HUD pills.
class ProToolChipVectorIcon extends StatelessWidget {
  const ProToolChipVectorIcon({
    super.key,
    required this.kind,
    this.size = _ProToolSvgPaths.defaultChipIconSize,
    this.color,
    this.isActive = false,
  });

  final ProToolVectorKind kind;
  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _ProToolChipVectorPainter(
        kind: kind,
        color: effectiveColor,
        progress: progress,
      ),
    );
  }
}

class _ProToolChipVectorPainter extends CustomPainter {
  const _ProToolChipVectorPainter({
    required this.kind,
    required this.color,
    this.progress = 0.0,
  });

  final ProToolVectorKind kind;
  final Color color;
  final double progress;

  void _drawSvgPath(Canvas canvas, Size size, String svgPath, Paint paint) {
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(svgPath, size), paint);
  }

  void _paintFalseColor(Canvas canvas, Size size, Paint stroke) {
    final bandFill = Paint()
      ..color = color.withValues(
        alpha:
            _ProToolSvgPaths.falseColorBandFillBaseAlpha +
            _ProToolSvgPaths.falseColorBandFillActiveBoostAlpha * progress,
      )
      ..style = PaintingStyle.fill;
    _drawSvgPath(
      canvas,
      size,
      _ProToolSvgPaths.falseColorMidBandFillPath,
      bandFill,
    );
    _drawSvgPath(
      canvas,
      size,
      _ProToolSvgPaths.falseColorFrameAndBandsPath,
      stroke,
    );
  }

  void _paintBayerRaw(Canvas canvas, Size size, Paint stroke, Paint fill) {
    _drawSvgPath(canvas, size, _ProToolSvgPaths.bayerMosaicPath, stroke);
    final dotR = size.width * _ProToolSvgPaths.bayerDotRadiusFraction;
    canvas.drawCircle(
      Offset(
        size.width * _ProToolSvgPaths.bayerDotCoordTopLeft,
        size.height * _ProToolSvgPaths.bayerDotCoordTopLeft,
      ),
      dotR,
      fill,
    );
    canvas.drawCircle(
      Offset(
        size.width * _ProToolSvgPaths.bayerDotCoordBottomRight,
        size.height * _ProToolSvgPaths.bayerDotCoordBottomRight,
      ),
      dotR,
      fill,
    );
  }

  void _paintSelfTimer(
    Canvas canvas,
    Size size,
    double cx,
    double cy,
    double r,
    Paint stroke,
  ) {
    final dialCy = cy + size.height * _ProToolSvgPaths.selfTimerCenterYOffset;
    canvas.drawCircle(Offset(cx, dialCy), r, stroke);
    canvas.drawLine(
      Offset(cx, dialCy),
      Offset(
        cx + r * _ProToolSvgPaths.selfTimerHandXRatio,
        cy - r * _ProToolSvgPaths.selfTimerHandYRatio,
      ),
      stroke,
    );
    final capHalfW = r * _ProToolSvgPaths.selfTimerCapHalfWidthRatio;
    final capY = size.height * _ProToolSvgPaths.selfTimerCapYFraction;
    canvas.drawLine(
      Offset(cx - capHalfW, capY),
      Offset(cx + capHalfW, capY),
      stroke,
    );
  }

  void _paintGeometricGear(
    Canvas canvas,
    double cx,
    double cy,
    double r,
    Paint stroke,
  ) {
    final rot = progress * (math.pi / _ProToolSvgPaths.gearToothCount);
    final rimR = r * _ProToolSvgPaths.settingsRimRadiusRatio;
    final outerR = r * _ProToolSvgPaths.settingsToothOuterRatio;
    final boreR = r * _ProToolSvgPaths.settingsBoreRadiusRatio;
    canvas.drawCircle(Offset(cx, cy), rimR, stroke);
    canvas.drawCircle(Offset(cx, cy), boreR, stroke);
    for (var i = 0; i < _ProToolSvgPaths.gearToothCount; i++) {
      final angle = rot + (i * math.pi * 2.0 / _ProToolSvgPaths.gearToothCount);
      final cosA = math.cos(angle);
      final sinA = math.sin(angle);
      canvas.drawLine(
        Offset(cx + rimR * cosA, cy + rimR * sinA),
        Offset(cx + outerR * cosA, cy + outerR * sinA),
        stroke,
      );
    }
  }

  void _paintToolsMenuDots(Canvas canvas, Size size, double cy, Paint fill) {
    final dotR =
        size.width *
        (_ProToolSvgPaths.toolsMenuDotRadiusFraction + 0.015 * progress);
    for (final dx in _ProToolSvgPaths.toolsMenuDotXFractions) {
      canvas.drawCircle(Offset(size.width * dx, cy), dotR, fill);
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ProToolSvgPaths.chipStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final fill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;
    final cx = size.width * _ProToolSvgPaths.centerFraction;
    final cy = size.height * _ProToolSvgPaths.centerFraction;
    final r =
        math.min(size.width, size.height) *
        _ProToolSvgPaths.outerRadiusFraction;

    switch (kind) {
      case ProToolVectorKind.grid:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.grid3x3Path, stroke);
      case ProToolVectorKind.level:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.levelWingsPath, stroke);
        canvas.drawCircle(
          Offset(cx, cy),
          r * _ProToolSvgPaths.subCircleRadiusRatio,
          stroke,
        );
      case ProToolVectorKind.scopes:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.scopesBarsPath, stroke);
      case ProToolVectorKind.histogram:
        final histPath = FilmicSvgPathSpecs.parseToScaledPath(
          _ProToolSvgPaths.histogramCurvePath,
          size,
        );
        canvas
          ..drawPath(
            histPath,
            Paint()
              ..color = color.withValues(
                alpha:
                    _ProToolSvgPaths.histogramFillBaseAlpha +
                    _ProToolSvgPaths.histogramFillActiveBoostAlpha * progress,
              )
              ..style = PaintingStyle.fill,
          )
          ..drawPath(histPath, stroke);
      case ProToolVectorKind.zebra:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.zebraStripesPath, stroke);
      case ProToolVectorKind.falseColor:
        _paintFalseColor(canvas, size, stroke);
      case ProToolVectorKind.peaking:
        _drawSvgPath(
          canvas,
          size,
          FilmicCameraModeSvgPaths.focusPeakingBracketsPath,
          stroke,
        );
        _drawSvgPath(
          canvas,
          size,
          FilmicCameraModeSvgPaths.focusPeakingEdgeContourPath,
          stroke,
        );
      case ProToolVectorKind.bayerRaw:
        _paintBayerRaw(canvas, size, stroke, fill);
      case ProToolVectorKind.framingLines:
        _drawSvgPath(
          canvas,
          size,
          _ProToolSvgPaths.framingBrightlinePath,
          stroke,
        );
      case ProToolVectorKind.photoFrame:
        _drawSvgPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.hudMattedFrameOuterPath,
          stroke,
        );
        final innerPath = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicPhotoFrameSvgPaths.hudMattedFrameInnerWindowPath,
          size,
        );
        if (progress > 0.0) {
          canvas.drawPath(
            innerPath,
            Paint()
              ..color = color.withValues(alpha: 0.18 * progress)
              ..style = PaintingStyle.fill,
          );
        }
        canvas.drawPath(innerPath, stroke);
        _drawSvgPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.hudMattedFrameCaptionPath,
          stroke,
        );
      case ProToolVectorKind.aspectMask:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.aspectMaskPath, stroke);
      case ProToolVectorKind.selfTimer:
        _paintSelfTimer(canvas, size, cx, cy, r, stroke);
      case ProToolVectorKind.afTracking:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.afTrackingPath, stroke);
      case ProToolVectorKind.cameraSource:
        _drawSvgPath(canvas, size, FilmicEditorSvgPaths.diamondPath, stroke);
        canvas.drawCircle(
          Offset(cx, cy),
          r * _ProToolSvgPaths.subCircleRadiusRatio,
          fill,
        );
      case ProToolVectorKind.settings:
        _paintGeometricGear(canvas, cx, cy, r, stroke);
      case ProToolVectorKind.toolsMenu:
        _paintToolsMenuDots(canvas, size, cy, fill);
      case ProToolVectorKind.captureDrive:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.captureDrivePath, stroke);
      case ProToolVectorKind.wbLock:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.wbLockShacklePath, stroke);
      case ProToolVectorKind.flash:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.flashBoltPath, stroke);
      case ProToolVectorKind.afAssist:
        _drawSvgPath(canvas, size, _ProToolSvgPaths.afAssistBeamPath, stroke);
    }
  }

  @override
  bool shouldRepaint(covariant _ProToolChipVectorPainter oldDelegate) =>
      oldDelegate.kind != kind ||
      oldDelegate.color != color ||
      oldDelegate.progress != progress;
}

/// Clean minimal geometric Settings gear vector icon.
class SettingsGearVectorIcon extends StatelessWidget {
  const SettingsGearVectorIcon({
    super.key,
    this.size = 16.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return ProToolChipVectorIcon(
      kind: ProToolVectorKind.settings,
      size: size,
      color: color,
      isActive: isActive,
    );
  }
}

/// Clean minimal geometric Histogram vector icon for HUD & Rangefinder top plate.
class HistogramVectorIcon extends StatelessWidget {
  const HistogramVectorIcon({
    super.key,
    this.size = 15.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return ProToolChipVectorIcon(
      kind: ProToolVectorKind.histogram,
      size: size,
      color: color,
      isActive: isActive,
    );
  }
}

/// Custom `<svg viewBox="0 0 24 24">` rangefinder camera plate icon for `ViewfinderPlate`.
class ViewfinderPlateVectorIcon extends StatelessWidget {
  const ViewfinderPlateVectorIcon({
    super.key,
    required this.kind,
    required this.size,
    required this.color,
  });

  final ViewfinderPlateKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ViewfinderPlateVectorPainter(kind: kind, color: color),
      ),
    );
  }
}

class _ViewfinderPlateVectorPainter extends CustomPainter {
  const _ViewfinderPlateVectorPainter({
    required this.kind,
    required this.color,
  });

  final ViewfinderPlateKind kind;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ProToolSvgPaths.plateStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    if (kind == ViewfinderPlateKind.emptyRoll) {
      final w = size.width;
      final h = size.height;
      final frontRect = Rect.fromLTWH(w * 0.12, h * 0.28, w * 0.62, h * 0.54);
      final backRect = frontRect.shift(Offset(w * 0.14, -h * 0.12));
      final radius = Radius.circular(w * 0.08);
      final rearClip = Path.combine(
        PathOperation.difference,
        Path()..addRect(Offset.zero & size),
        Path()
          ..addRRect(RRect.fromRectAndRadius(frontRect.inflate(1.2), radius)),
      );
      canvas.save();
      canvas.clipPath(rearClip);
      canvas.drawRRect(
        RRect.fromRectAndRadius(backRect, radius),
        Paint()
          ..color = color.withValues(alpha: 0.72)
          ..style = PaintingStyle.stroke
          ..strokeWidth = _ProToolSvgPaths.plateStrokeWidth * 0.88
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round,
      );
      canvas.restore();
      canvas.drawRRect(RRect.fromRectAndRadius(frontRect, radius), stroke);
      return;
    }

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        _ProToolSvgPaths.plateCameraBodyPath,
        size,
      ),
      stroke,
    );
    final lensCenter = Offset(
      size.width * _ProToolSvgPaths.centerFraction,
      size.height * _ProToolSvgPaths.plateLensCenterYFraction,
    );
    final lensRadius = size.width * _ProToolSvgPaths.plateLensRadiusFraction;
    canvas.drawCircle(lensCenter, lensRadius, stroke);

    if (kind == ViewfinderPlateKind.noCamera) {
      canvas.drawLine(
        Offset(
          size.width * _ProToolSvgPaths.plateSlashStartFraction,
          size.height * _ProToolSvgPaths.plateSlashStartFraction,
        ),
        Offset(
          size.width * _ProToolSvgPaths.plateSlashEndXFraction,
          size.height * _ProToolSvgPaths.plateSlashEndYFraction,
        ),
        stroke,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ViewfinderPlateVectorPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}
