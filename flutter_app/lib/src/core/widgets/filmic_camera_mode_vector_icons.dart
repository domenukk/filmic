import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/camera_enums.dart';
import '../models/camera_state.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

export 'filmic_scope_mode_vector_icons.dart';

/// Canonical `<svg viewBox="0 0 24 24">` path specifications for rangefinder
/// minimalist camera mode, framing, flash, AF tracking, and source vector icons.
abstract final class FilmicCameraModeSvgPaths {
  static const double defaultIconSize = LayoutConstants.menuIconSize;
  static const double strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double fineStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;

  // 1. ViewfinderGridMode distinct 24x24 SVG paths.
  static const String gridRuleOfThirdsPath =
      'M 3.50 9.20 L 20.50 9.20 M 3.50 14.80 L 20.50 14.80 '
      'M 9.20 3.50 L 9.20 20.50 M 14.80 3.50 L 14.80 20.50';

  static const String gridGoldenRatioPath =
      'M 3.00 6.20 H 21.00 V 17.80 H 3.00 Z '
      'M 14.20 6.20 V 17.80 '
      'M 14.20 13.40 H 21.00 '
      'M 3.00 17.80 Q 3.00 6.20 14.20 6.20 '
      'Q 21.00 6.20 21.00 13.40 '
      'Q 21.00 17.80 16.80 17.80 '
      'Q 14.20 17.80 14.20 15.20';

  static const String gridCrosshairPath =
      'M 4.00 7.00 V 4.00 H 7.00 M 17.00 4.00 H 20.00 V 7.00 '
      'M 4.00 17.00 V 20.00 H 7.00 M 17.00 20.00 H 20.00 V 17.00 '
      'M 12.00 6.50 V 17.50 M 6.50 12.00 H 17.50';

  static const String gridNoneDashedPath =
      'M 4.50 5.50 H 8.50 M 15.50 5.50 H 19.50 '
      'M 4.50 18.50 H 8.50 M 15.50 18.50 H 19.50 '
      'M 5.50 8.50 V 15.50 M 18.50 8.50 V 15.50';

  // 2. Optical Focus Peaking edge-contour + corner micro-ticks.
  static const String focusPeakingBracketsPath =
      'M 3.80 8.00 V 4.20 H 7.60 M 16.40 4.20 H 20.20 V 8.00 '
      'M 3.80 16.00 V 19.80 H 7.60 M 16.40 19.80 H 20.20 V 16.00';

  static const String focusPeakingEdgeContourPath =
      'M 6.80 15.60 L 10.40 8.60 L 13.60 13.40 L 16.00 10.20 L 18.20 15.60 '
      'M 10.40 5.80 V 7.20 M 8.20 7.20 L 9.20 8.00 M 12.60 7.20 L 11.60 8.00';

  // 3. FramingViewMode morphing gate vs brightlines.
  static const String framingBrightlineOuterPath =
      'M 3.50 8.20 V 4.50 H 7.20 M 16.80 4.50 H 20.50 V 8.20 '
      'M 3.50 15.80 V 19.50 H 7.20 M 16.80 19.50 H 20.50 V 15.80';

  static const String framingBrightlineInnerGatePath =
      'M 7.60 8.40 H 16.40 V 15.60 H 7.60 Z';

  static const String framingCroppedGatePath =
      'M 4.20 6.20 H 19.80 V 17.80 H 4.20 Z '
      'M 8.00 6.20 V 8.00 M 16.00 6.20 V 8.00 '
      'M 8.00 16.00 V 17.80 M 16.00 16.00 V 17.80';

  // 4. FlashMode distinct bolt + 'A' / slash / rays paths.
  static const String flashBoltCorePath =
      'M 12.60 3.60 L 6.40 12.80 H 11.40 L 10.20 20.40 L 16.80 11.00 H 11.80 Z';

  static const String flashBoltAutoShiftedPath =
      'M 10.80 3.60 L 5.00 12.60 H 9.60 L 8.60 20.20 L 14.80 11.00 H 10.20 Z';

  static const String flashAutoLetterAPath =
      'M 15.80 19.60 L 17.90 13.80 L 20.00 19.60 M 16.45 17.80 H 19.35';

  static const String flashOffSlashPath = 'M 4.20 4.20 L 19.80 19.80';

  static const String flashTorchRaysPath =
      'M 18.00 7.20 L 20.40 5.80 M 18.60 12.00 H 21.20 M 18.00 16.80 L 20.40 18.20';

  // 6. AfTrackingMode distinct subject brackets.
  static const String afBracketsPath =
      'M 4.00 8.20 V 4.00 H 8.20 M 15.80 4.00 H 20.00 V 8.20 '
      'M 4.00 15.80 V 20.00 H 8.20 M 15.80 20.00 H 20.00 V 15.80';

  static const String afFaceShouldersPath =
      'M 8.20 17.20 Q 12.00 14.20 15.80 17.20';

  static const String afObjectDiamondPath =
      'M 12.00 8.20 L 15.80 12.00 L 12.00 15.80 L 8.20 12.00 Z';

  static const String afCombinedMiniDiamondPath =
      'M 16.20 7.20 L 18.00 9.00 L 16.20 10.80 L 14.40 9.00 Z';
}

/// Distinct 24x24 vector icon for each [ViewfinderGridMode].
class ViewfinderGridModeVectorIcon extends StatelessWidget {
  const ViewfinderGridModeVectorIcon({
    super.key,
    required this.mode,
    this.size = FilmicCameraModeSvgPaths.defaultIconSize,
    this.color,
  });

  final ViewfinderGridMode mode;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (mode == ViewfinderGridMode.none
            ? FilmicColors.seleniumSecondary
            : FilmicColors.silverHalidePrimary);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ViewfinderGridModePainter(mode: mode, color: effectiveColor),
      ),
    );
  }
}

class _ViewfinderGridModePainter extends CustomPainter {
  const _ViewfinderGridModePainter({required this.mode, required this.color});

  final ViewfinderGridMode mode;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final spec = switch (mode) {
      ViewfinderGridMode.ruleOfThirds =>
        FilmicCameraModeSvgPaths.gridRuleOfThirdsPath,
      ViewfinderGridMode.goldenRatio =>
        FilmicCameraModeSvgPaths.gridGoldenRatioPath,
      ViewfinderGridMode.crosshairLevel =>
        FilmicCameraModeSvgPaths.gridCrosshairPath,
      ViewfinderGridMode.none => FilmicCameraModeSvgPaths.gridNoneDashedPath,
    };
    final paint = Paint()
      ..color = mode == ViewfinderGridMode.none
          ? color.withValues(alpha: 0.72)
          : color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicCameraModeSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(spec, size), paint);
  }

  @override
  bool shouldRepaint(covariant _ViewfinderGridModePainter old) =>
      old.mode != mode || old.color != color;
}

/// Distinct 24x24 vector icon for [FramingViewMode] (`frameLines` vs `cropView`).
class FramingViewModeVectorIcon extends StatelessWidget {
  const FramingViewModeVectorIcon({
    super.key,
    required this.isFrameLines,
    this.size = FilmicCameraModeSvgPaths.defaultIconSize,
    this.color,
  });

  final bool isFrameLines;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (isFrameLines
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isFrameLines,
      painterBuilder: (progress) => _FramingViewModePainter(
        isFrameLines: isFrameLines,
        color: effectiveColor,
        progress: progress,
      ),
    );
  }
}

class _FramingViewModePainter extends CustomPainter {
  const _FramingViewModePainter({
    required this.isFrameLines,
    required this.color,
    required this.progress,
  });

  final bool isFrameLines;
  final Color color;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicCameraModeSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    if (isFrameLines) {
      canvas.drawPath(
        FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.framingBrightlineOuterPath,
          size,
        ),
        stroke,
      );
      final inner = FilmicSvgPathSpecs.parseToScaledPath(
        FilmicCameraModeSvgPaths.framingBrightlineInnerGatePath,
        size,
      );
      canvas.drawPath(
        inner,
        Paint()
          ..color = color.withValues(alpha: 0.18 * progress)
          ..style = PaintingStyle.fill,
      );
      canvas.drawPath(inner, stroke);
    } else {
      canvas.drawPath(
        FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.framingCroppedGatePath,
          size,
        ),
        stroke,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _FramingViewModePainter old) =>
      old.isFrameLines != isFrameLines ||
      old.color != color ||
      old.progress != progress;
}

/// Distinct 24x24 vector icon for [FlashMode] (`off`, `auto`, `on`, `torch`).
class FlashModeVectorIcon extends StatelessWidget {
  const FlashModeVectorIcon({
    super.key,
    required this.mode,
    this.size = FilmicCameraModeSvgPaths.defaultIconSize,
    this.color,
  });

  final FlashMode mode;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (mode.isActive
            ? FilmicColors.brassDialAccent
            : FilmicColors.seleniumSecondary);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _FlashModeVectorPainter(mode: mode, color: effectiveColor),
      ),
    );
  }
}

class _FlashModeVectorPainter extends CustomPainter {
  const _FlashModeVectorPainter({required this.mode, required this.color});

  final FlashMode mode;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicCameraModeSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    switch (mode) {
      case FlashMode.off:
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.flashBoltCorePath,
            size,
          ),
          Paint()
            ..color = color.withValues(alpha: 0.72)
            ..style = PaintingStyle.stroke
            ..strokeWidth = FilmicCameraModeSvgPaths.fineStrokeWidth
            ..strokeJoin = StrokeJoin.round,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.flashOffSlashPath,
            size,
          ),
          stroke,
        );
      case FlashMode.auto:
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.flashBoltAutoShiftedPath,
            size,
          ),
          stroke,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.flashAutoLetterAPath,
            size,
          ),
          Paint()
            ..color = color
            ..style = PaintingStyle.stroke
            ..strokeWidth = FilmicCameraModeSvgPaths.fineStrokeWidth
            ..strokeCap = StrokeCap.round
            ..strokeJoin = StrokeJoin.round,
        );
      case FlashMode.on:
        final bolt = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.flashBoltCorePath,
          size,
        );
        canvas.drawPath(
          bolt,
          Paint()
            ..color = color.withValues(alpha: 0.35)
            ..style = PaintingStyle.fill,
        );
        canvas.drawPath(bolt, stroke);
      case FlashMode.torch:
        final bolt = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.flashBoltAutoShiftedPath,
          size,
        );
        canvas.drawPath(
          bolt,
          Paint()
            ..color = color.withValues(alpha: 0.35)
            ..style = PaintingStyle.fill,
        );
        canvas.drawPath(bolt, stroke);
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.flashTorchRaysPath,
            size,
          ),
          stroke,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _FlashModeVectorPainter old) =>
      old.mode != mode || old.color != color;
}

/// Distinct 24x24 vector icon for [AfTrackingMode] (`off`, `facePriority`, `objectTracking`, `faceAndObject`).
class AfTrackingModeVectorIcon extends StatelessWidget {
  const AfTrackingModeVectorIcon({
    super.key,
    required this.mode,
    this.size = FilmicCameraModeSvgPaths.defaultIconSize,
    this.color,
  });

  final AfTrackingMode mode;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (mode.isEnabled
            ? FilmicColors.rangefinderGreenOk
            : FilmicColors.seleniumSecondary);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _AfTrackingModePainter(mode: mode, color: effectiveColor),
      ),
    );
  }
}

class _AfTrackingModePainter extends CustomPainter {
  const _AfTrackingModePainter({required this.mode, required this.color});

  final AfTrackingMode mode;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = mode == AfTrackingMode.off
          ? color.withValues(alpha: 0.72)
          : color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicCameraModeSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicCameraModeSvgPaths.afBracketsPath,
        size,
      ),
      stroke,
    );
    switch (mode) {
      case AfTrackingMode.off:
        break;
      case AfTrackingMode.facePriority:
        canvas.drawCircle(
          Offset(size.width * 0.50, size.height * 0.42),
          size.shortestSide * 0.14,
          stroke,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.afFaceShouldersPath,
            size,
          ),
          stroke,
        );
      case AfTrackingMode.objectTracking:
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.afObjectDiamondPath,
            size,
          ),
          stroke,
        );
      case AfTrackingMode.faceAndObject:
        canvas.drawCircle(
          Offset(size.width * 0.43, size.height * 0.44),
          size.shortestSide * 0.12,
          stroke,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.afFaceShouldersPath,
            size,
          ),
          stroke,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicCameraModeSvgPaths.afCombinedMiniDiamondPath,
            size,
          ),
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _AfTrackingModePainter old) =>
      old.mode != mode || old.color != color;
}
