import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

/// Handcrafted rangefinder vector icons (`1.5 px` canonical stroke):
/// - [AwbBadgeVectorIcon] & [KelvinThermometerVectorIcon] (`[AWB]` vs `[K]` WB toggle)
/// - [ExtractVideoStillVectorIcon] & [MotionGrainStepVectorIcon] (video grading)
/// - [DarkroomMetadataVectorIcon] (civil timestamp, pin, compass, coordinates & map actions)
/// - Shared RAW sensor & wavelet SVG path specs consumed by `DialParameterVectorIcon`
abstract final class FilmicLabVectorSvgPaths {
  /// Precision optical prism + `A` balance mark for `[AWB]`.
  static const String awbBalanceArcPath =
      'M 4.20 12.00 A 7.80 7.80 0 1 1 19.80 12.00 '
      'M 7.80 16.40 L 11.40 7.60 L 15.00 16.40 '
      'M 9.10 13.80 H 13.70';

  /// Subtle shift +/- crosshair ticks on `[AWB]` badge.
  static const String awbShiftMicroTicksPath =
      'M 17.80 6.20 V 9.40 M 16.20 7.80 H 19.40';

  /// Kelvin thermometer stem + `K` mark for Fixed Kelvin `[K]`.
  static const String kelvinThermometerStemPath = 'M 7.40 4.60 V 13.80 '
      'M 5.40 16.40 A 2.60 2.60 0 1 0 9.40 16.40 A 2.60 2.60 0 1 0 5.40 16.40 '
      'M 9.60 6.80 H 11.60 M 9.60 10.00 H 11.20 '
      'M 14.20 7.20 V 16.80 M 19.20 7.40 L 14.40 12.20 L 19.40 16.80';

  /// Wavelet denoise envelope + attenuated impulse ticks.
  static const String denoiseWaveletCurvePath =
      'M 3.40 15.80 C 6.80 15.80 8.60 6.40 12.00 6.40 '
      'C 15.40 6.40 17.20 15.80 20.60 15.80 '
      'M 6.00 18.80 H 18.00';

  /// Black-level pedestal step-wedge shadow floor glyph.
  static const String blackLevelStepPath = 'M 3.80 18.80 H 20.20 '
      'M 4.60 18.80 V 14.80 H 9.60 V 10.80 H 14.60 V 6.80 H 19.40 V 18.80';

  /// Cinema filmstrip gate + lifted still photo frame corner brackets (`S60.2c`).
  static const String extractVideoStillPath =
      'M 3.60 5.40 H 20.40 V 18.60 H 3.60 Z '
      'M 6.40 5.40 V 7.40 M 12.00 5.40 V 7.40 M 17.60 5.40 V 7.40 '
      'M 6.40 16.60 V 18.60 M 12.00 16.60 V 18.60 M 17.60 16.60 V 18.60 '
      'M 8.20 11.20 V 9.40 H 10.00 M 15.80 11.20 V 9.40 H 14.00 '
      'M 8.20 12.80 V 14.60 H 10.00 M 15.80 12.80 V 14.60 H 14.00';

  /// Temporal motion grain advance arc + halide crystal cluster (`S60.2c`).
  static const String motionGrainStepPath =
      'M 6.20 16.80 A 7.20 7.20 0 1 1 18.40 14.80 '
      'M 15.80 15.00 L 18.60 15.20 L 18.80 12.40 '
      'M 9.80 10.20 H 10.00 M 13.80 9.60 H 14.00 '
      'M 11.80 12.80 H 12.00 M 9.60 14.20 H 9.80 M 14.20 13.60 H 14.40';

  static const String metadataClockPath =
      'M 12 3.2 A 8.8 8.8 0 1 0 12 20.8 A 8.8 8.8 0 1 0 12 3.2 '
      'M 12 7.2 V 12.2 L 15.6 14.4';

  static const String metadataLocationPinPath =
      'M 12 3.2 C 8.4 3.2 5.6 6.0 5.6 9.6 C 5.6 14.2 12 20.8 12 20.8 '
      'C 12 20.8 18.4 14.2 18.4 9.6 C 18.4 6.0 15.6 3.2 12 3.2 Z '
      'M 9.6 9.6 A 2.4 2.4 0 1 0 14.4 9.6 A 2.4 2.4 0 1 0 9.6 9.6';

  static const String metadataCompassPath =
      'M 12 2.6 A 9.4 9.4 0 1 0 12 21.4 A 9.4 9.4 0 1 0 12 2.6 '
      'M 12 5.0 L 15.2 12 L 12 19.0 L 8.8 12 Z';

  static const String metadataCopyCoordinatesPath =
      'M 8 15 H 5 V 4 H 16 V 7 M 8 8 H 19 V 20 H 8 Z';

  static const String metadataTargetReticlePath =
      'M 12 5.4 A 6.6 6.6 0 1 0 12 18.6 A 6.6 6.6 0 1 0 12 5.4 '
      'M 12 2.4 V 5.8 M 12 18.2 V 21.6 M 2.4 12 H 5.8 M 18.2 12 H 21.6';

  static const String metadataExternalMapsPath =
      'M 14 4 H 20 V 10 M 20 4 L 11 13 M 18 13 V 19 H 5 V 6 H 11';
}

/// Strongly-typed icon selector for Darkroom timestamp and cartographic actions.
enum DarkroomMetadataIconKind {
  clock,
  locationPin,
  compass,
  copyCoordinates,
  targetReticle,
  externalMaps;

  String get svgPath => switch (this) {
        DarkroomMetadataIconKind.clock =>
          FilmicLabVectorSvgPaths.metadataClockPath,
        DarkroomMetadataIconKind.locationPin =>
          FilmicLabVectorSvgPaths.metadataLocationPinPath,
        DarkroomMetadataIconKind.compass =>
          FilmicLabVectorSvgPaths.metadataCompassPath,
        DarkroomMetadataIconKind.copyCoordinates =>
          FilmicLabVectorSvgPaths.metadataCopyCoordinatesPath,
        DarkroomMetadataIconKind.targetReticle =>
          FilmicLabVectorSvgPaths.metadataTargetReticlePath,
        DarkroomMetadataIconKind.externalMaps =>
          FilmicLabVectorSvgPaths.metadataExternalMapsPath,
      };
}

/// Centralized hairline vector icon for Darkroom civil date-time and location controls.
class DarkroomMetadataVectorIcon extends StatelessWidget {
  const DarkroomMetadataVectorIcon({
    super.key,
    required this.kind,
    this.size = LayoutConstants.inlineIconSize,
    this.color = FilmicColors.seleniumSecondary,
  });

  final DarkroomMetadataIconKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: <String>[kind.svgPath],
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Custom rangefinder `[AWB]` Auto White Balance + Shift vector icon.
class AwbBadgeVectorIcon extends StatelessWidget {
  const AwbBadgeVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color = FilmicColors.silverHalidePrimary,
    this.hasShift = false,
  });

  final double size;
  final Color color;
  final bool hasShift;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: <String>[
            FilmicLabVectorSvgPaths.awbBalanceArcPath,
            if (hasShift) FilmicLabVectorSvgPaths.awbShiftMicroTicksPath,
          ],
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Custom rangefinder `[K]` Fixed Kelvin Thermometer vector icon.
class KelvinThermometerVectorIcon extends StatelessWidget {
  const KelvinThermometerVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color = FilmicColors.brassDialAccent,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[
            FilmicLabVectorSvgPaths.kelvinThermometerStemPath,
          ],
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Cinema filmstrip + inner still gate icon for `Extract Still to Roll` (`S60.2c`).
class ExtractVideoStillVectorIcon extends StatelessWidget {
  const ExtractVideoStillVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color = FilmicColors.seleniumSecondary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[
            FilmicLabVectorSvgPaths.extractVideoStillPath,
          ],
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Temporal motion-grain seed advance icon for video grading (`S60.2c`).
class MotionGrainStepVectorIcon extends StatelessWidget {
  const MotionGrainStepVectorIcon({
    super.key,
    this.size = LayoutConstants.inlineIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[
            FilmicLabVectorSvgPaths.motionGrainStepPath,
          ],
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}
