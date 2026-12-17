import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/camera_enums.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

/// Canonical `<svg viewBox="0 0 24 24">` path specifications for scope modes,
/// gamut/channel monitoring, AE/AF lock, roll stamp, canister unload,
/// anamorphic streak, and cinema video controls.
abstract final class FilmicScopeModeSvgPaths {
  static const double defaultIconSize = LayoutConstants.inlineIconSize;
  static const double scopeModeDefaultIconSize =
      LayoutConstants.toolbarIconSize;
  static const double strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double fineStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double viewBoxDimension = 24.0;
  static const double scopeMainStrokeUnits = 1.75;
  static const double scopeFineStrokeUnits = 1.20;
  static const double scopeParadeBandStrokeUnits = 2.85;
  static const double scopeSkinRayStrokeUnits = 1.50;

  // Dual-band Histogram & Waveform icon (`ScopeDisplayMode.dualScopes`).
  static const String dualScopesCurvePath =
      'M 2.60 11.40 C 4.80 11.40 6.00 4.60 8.40 4.60 '
      'C 10.60 4.60 11.80 8.80 14.00 8.80 '
      'C 15.80 8.80 16.60 6.20 18.20 6.20 '
      'C 19.80 6.20 20.40 10.20 21.40 11.40';

  static const String dualScopesFillPath = '$dualScopesCurvePath Z';

  static const String dualScopesSplitLinePath = 'M 2.40 12.60 H 21.60';

  static const String dualScopesWavePath =
      'M 2.60 17.60 C 5.60 14.60 8.60 19.60 12.00 16.80 '
      'C 15.20 14.40 18.00 19.20 21.40 15.80';

  static const String scopeBaselinePath = 'M 2.40 18.40 H 21.60';

  // Unified twin-peak Histogram curve (`ScopeDisplayMode.rgbParadeHistogram`).
  static const String histCurvePath =
      'M 2.60 18.20 C 4.80 18.20 6.00 6.80 8.40 6.80 '
      'C 10.60 6.80 11.80 13.60 14.00 13.60 '
      'C 15.80 13.60 16.60 9.60 18.20 9.60 '
      'C 19.80 9.60 20.40 16.40 21.40 18.20';

  static const String histFillPath = '$histCurvePath Z';

  static const String waveGraticulePath =
      'M 3.00 5.20 H 21.00 M 3.00 18.80 H 21.00';

  static const String waveTracePath =
      'M 3.00 13.40 C 5.60 6.40 8.60 18.20 12.00 11.40 '
      'C 15.00 5.80 18.00 17.40 21.00 10.20';

  static const String rgbParadeTracksPath =
      'M 5.50 4.40 V 19.60 M 12.00 4.40 V 19.60 M 18.50 4.40 V 19.60';

  static const String rgbParadeBandsPath =
      'M 5.50 8.40 V 15.80 M 12.00 5.80 V 13.20 M 18.50 10.60 V 18.00';

  static const String vectorscopePerimeterTicksPath =
      'M 12.00 3.60 V 6.00 M 12.00 18.00 V 20.40 '
      'M 3.60 12.00 H 6.00 M 18.00 12.00 H 20.40';

  static const String vectorscopeSkinLinePath = 'M 12.00 12.00 L 7.60 5.40';

  static const double vectorscopeOuterRadiusUnits = 8.60;
  static const double vectorscopeInnerRingRadiusUnits = 4.40;
  static const double vectorscopeCenterDotRadiusUnits = 1.45;

  // AE/AF Lock padlock + reticle corner brackets.
  static const String aeAfLockReticleBracketsPath =
      'M 3.40 7.20 V 3.40 H 7.20 M 16.80 3.40 H 20.60 V 7.20 '
      'M 3.40 16.80 V 20.60 H 7.20 M 16.80 20.60 H 20.60 V 16.80';

  static const String aeAfLockPadlockPath =
      'M 9.20 11.20 V 8.80 C 9.20 6.80 10.40 5.60 12.00 5.60 '
      'C 13.60 5.60 14.80 6.80 14.80 8.80 V 11.20 '
      'M 7.80 11.20 H 16.20 V 17.80 H 7.80 Z';

  // Calendar / 35mm Roll-Date frame stamp (`CalendarRollHashVectorIcon`).
  static const String calendarStampFramePath =
      'M 4.00 6.20 H 20.00 V 19.20 H 4.00 Z M 4.00 10.20 H 20.00 '
      'M 8.00 3.80 V 7.20 M 16.00 3.80 V 7.20';

  static const String calendarRollHashPath =
      'M 9.60 12.60 L 8.80 17.00 M 13.20 12.60 L 12.40 17.00 '
      'M 7.80 14.00 H 14.20 M 7.40 15.80 H 13.80';

  // Slashed 35mm Canister (`FilmRollUnloadVectorIcon`).
  static const String canisterOutlinePath =
      'M 6.80 3.60 H 13.20 M 10.00 3.60 V 6.00 '
      'M 5.00 6.00 H 15.00 V 19.40 H 5.00 Z '
      'M 15.00 8.60 H 19.20 V 14.40 L 17.20 16.60 H 15.00';

  static const String canisterUnloadSlashPath = 'M 4.20 4.20 L 19.80 19.80';

  // Anamorphic Flare Streak (`AnamorphicStreakVectorIcon`).
  static const String anamorphicStreakLinePath = 'M 2.40 12.00 H 21.60 '
      'M 6.40 9.60 H 17.60 M 6.40 14.40 H 17.60';

  static const String anamorphicCoreDiamondPath =
      'M 12.00 7.20 L 14.80 12.00 L 12.00 16.80 L 9.20 12.00 Z';

  // Cinema video mode paths.
  static const String cinemaVideoGatePath =
      'M 3.40 6.80 H 15.60 V 17.20 H 3.40 Z '
      'M 15.60 10.20 L 20.60 7.40 V 16.60 L 15.60 13.80';

  static const String cinemaLogCurvePath =
      'M 5.60 15.00 Q 7.40 9.20 13.40 8.80';
}

/// Distinct 24x24 vector icon for [ScopeDisplayMode]
/// (`Both`, `Hist`, `Wave`, `Parade`, `Vector`, `Off`).
class ScopeModeVectorIcon extends StatelessWidget {
  const ScopeModeVectorIcon({
    super.key,
    required this.mode,
    this.size = FilmicScopeModeSvgPaths.scopeModeDefaultIconSize,
    this.color,
  });

  final ScopeDisplayMode mode;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ScopeModeVectorPainter(
          mode: mode,
          color: effectiveColor,
        ),
      ),
    );
  }
}

class _ScopeModeVectorPainter extends CustomPainter {
  const _ScopeModeVectorPainter({
    required this.mode,
    required this.color,
  });

  final ScopeDisplayMode mode;
  final Color color;

  static const double _dualAreaFillAlpha = 0.20;
  static const double _baselineAlpha = 0.45;
  static const double _paradeTrackAlpha = 0.30;
  static const double _innerRingAlpha = 0.32;
  static const double _perimeterTickAlpha = 0.65;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final scale = size.shortestSide / FilmicScopeModeSvgPaths.viewBoxDimension;
    final mainStroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicScopeModeSvgPaths.scopeMainStrokeUnits * scale
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (mode) {
      case ScopeDisplayMode.dualScopes:
        final areaFill = Paint()
          ..color = color.withValues(alpha: _dualAreaFillAlpha)
          ..style = PaintingStyle.fill;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.dualScopesFillPath,
            size,
          ),
          areaFill,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.dualScopesCurvePath,
            size,
          ),
          mainStroke,
        );
        final splitPaint = Paint()
          ..color = color.withValues(alpha: _baselineAlpha)
          ..style = PaintingStyle.stroke
          ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale
          ..strokeCap = StrokeCap.round;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.dualScopesSplitLinePath,
            size,
          ),
          splitPaint,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.dualScopesWavePath,
            size,
          ),
          mainStroke,
        );
      case ScopeDisplayMode.rgbParadeHistogram:
        final areaFill = Paint()
          ..color = color.withValues(alpha: _dualAreaFillAlpha)
          ..style = PaintingStyle.fill;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.histFillPath,
            size,
          ),
          areaFill,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.histCurvePath,
            size,
          ),
          mainStroke,
        );
        final baselinePaint = Paint()
          ..color = color.withValues(alpha: _baselineAlpha)
          ..style = PaintingStyle.stroke
          ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale
          ..strokeCap = StrokeCap.round;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.scopeBaselinePath,
            size,
          ),
          baselinePaint,
        );
      case ScopeDisplayMode.lumaWaveformIre:
        final graticulePaint = Paint()
          ..color = color.withValues(alpha: _paradeTrackAlpha)
          ..style = PaintingStyle.stroke
          ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale
          ..strokeCap = StrokeCap.round;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.waveGraticulePath,
            size,
          ),
          graticulePaint,
        );
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.waveTracePath,
            size,
          ),
          mainStroke,
        );
      case ScopeDisplayMode.rgbParade:
        final trackPaint = Paint()
          ..color = color.withValues(alpha: _paradeTrackAlpha)
          ..style = PaintingStyle.stroke
          ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale
          ..strokeCap = StrokeCap.round;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.rgbParadeTracksPath,
            size,
          ),
          trackPaint,
        );
        final bandPaint = Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth =
              FilmicScopeModeSvgPaths.scopeParadeBandStrokeUnits * scale
          ..strokeCap = StrokeCap.round;
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicScopeModeSvgPaths.rgbParadeBandsPath,
            size,
          ),
          bandPaint,
        );
      case ScopeDisplayMode.vectorscope:
        _paintVectorscopeGlyph(canvas, size, scale, mainStroke);
      case ScopeDisplayMode.minimalHud:
        canvas.drawPath(
          FilmicSvgPathSpecs.parseToScaledPath(
            FilmicRecipeSvgPaths.closeCrossPath,
            size,
          ),
          mainStroke,
        );
    }
  }

  void _paintVectorscopeGlyph(
    Canvas canvas,
    Size size,
    double scale,
    Paint mainStroke,
  ) {
    final center = Offset(size.width * 0.5, size.height * 0.5);
    final outerRadius =
        FilmicScopeModeSvgPaths.vectorscopeOuterRadiusUnits * scale;
    canvas.drawCircle(center, outerRadius, mainStroke);

    final innerRingPaint = Paint()
      ..color = color.withValues(alpha: _innerRingAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale;
    canvas.drawCircle(
      center,
      FilmicScopeModeSvgPaths.vectorscopeInnerRingRadiusUnits * scale,
      innerRingPaint,
    );

    final ticksPaint = Paint()
      ..color = color.withValues(alpha: _perimeterTickAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicScopeModeSvgPaths.scopeFineStrokeUnits * scale
      ..strokeCap = StrokeCap.round;
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicScopeModeSvgPaths.vectorscopePerimeterTicksPath,
        size,
      ),
      ticksPaint,
    );

    final skinRayPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicScopeModeSvgPaths.scopeSkinRayStrokeUnits * scale
      ..strokeCap = StrokeCap.round;
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicScopeModeSvgPaths.vectorscopeSkinLinePath,
        size,
      ),
      skinRayPaint,
    );

    final dotPaint = Paint()
      ..color = color
      ..style = PaintingStyle.fill;
    canvas.drawCircle(
      center,
      FilmicScopeModeSvgPaths.vectorscopeCenterDotRadiusUnits * scale,
      dotPaint,
    );
  }

  @override
  bool shouldRepaint(covariant _ScopeModeVectorPainter oldDelegate) =>
      oldDelegate.mode != mode || oldDelegate.color != color;
}

/// Padlock + reticle corner brackets (`⌜ ⌝ ⌞ ⌟`) vector icon for `HudAeAfLockBadge`.
class AeAfLockVectorIcon extends StatelessWidget {
  const AeAfLockVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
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
            FilmicScopeModeSvgPaths.aeAfLockReticleBracketsPath,
            FilmicScopeModeSvgPaths.aeAfLockPadlockPath,
          ],
          color: color,
          strokeWidth: FilmicScopeModeSvgPaths.strokeWidth,
        ),
      ),
    );
  }
}

/// 35mm roll & date imprint vector icon for `DarkroomFrameStyleBar` and Settings.
class CalendarRollHashVectorIcon extends StatelessWidget {
  const CalendarRollHashVectorIcon({
    super.key,
    this.size = FilmicScopeModeSvgPaths.defaultIconSize,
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
            FilmicScopeModeSvgPaths.calendarStampFramePath,
            FilmicScopeModeSvgPaths.calendarRollHashPath,
          ],
          color: color,
          strokeWidth: FilmicScopeModeSvgPaths.strokeWidth,
        ),
      ),
    );
  }
}

/// Slashed 35mm canister vector icon for unloading an active film roll.
class FilmRollUnloadVectorIcon extends StatelessWidget {
  const FilmRollUnloadVectorIcon({
    super.key,
    this.size = FilmicScopeModeSvgPaths.defaultIconSize,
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
            FilmicScopeModeSvgPaths.canisterOutlinePath,
            FilmicScopeModeSvgPaths.canisterUnloadSlashPath,
          ],
          color: color,
          strokeWidth: FilmicScopeModeSvgPaths.strokeWidth,
        ),
      ),
    );
  }
}

/// Horizontal anamorphic flare-streak swatch icon tinted in [color].
class AnamorphicStreakVectorIcon extends StatelessWidget {
  const AnamorphicStreakVectorIcon({
    super.key,
    required this.color,
    this.size = LayoutConstants.menuIconSize,
    this.isActive = false,
  });

  final Color color;
  final double size;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _AnamorphicStreakPainter(color: color, isActive: isActive),
      ),
    );
  }
}

class _AnamorphicStreakPainter extends CustomPainter {
  const _AnamorphicStreakPainter({
    required this.color,
    required this.isActive,
  });

  final Color color;
  final bool isActive;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final core = FilmicSvgPathSpecs.parseToScaledPath(
      FilmicScopeModeSvgPaths.anamorphicCoreDiamondPath,
      size,
    );
    canvas.drawPath(
      core,
      Paint()
        ..color = color.withValues(alpha: isActive ? 0.55 : 0.28)
        ..style = PaintingStyle.fill,
    );
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = isActive
          ? LayoutConstants.vectorIconStrokeWidth
          : LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicScopeModeSvgPaths.anamorphicStreakLinePath,
        size,
      ),
      stroke,
    );
    canvas.drawPath(core, stroke);
  }

  @override
  bool shouldRepaint(covariant _AnamorphicStreakPainter old) =>
      old.color != color || old.isActive != isActive;
}

/// Cinema video camera gate icon (with optional Log curve) for `CaptureFormatMenuButton`.
class CinemaVideoModeVectorIcon extends StatelessWidget {
  const CinemaVideoModeVectorIcon({
    super.key,
    this.isLog = false,
    this.size = FilmicScopeModeSvgPaths.defaultIconSize,
    this.color = FilmicColors.seleniumSecondary,
  });

  final bool isLog;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: <String>[
            FilmicScopeModeSvgPaths.cinemaVideoGatePath,
            if (isLog) FilmicScopeModeSvgPaths.cinemaLogCurvePath,
          ],
          color: color,
          strokeWidth: FilmicScopeModeSvgPaths.strokeWidth,
        ),
      ),
    );
  }
}

/// CIE chromaticity gamut-triangle hairline icon with D65 inner point for
/// live Out-of-Gamut monitoring (`Gamut Check`).
class GamutCheckVectorIcon extends StatelessWidget {
  const GamutCheckVectorIcon({
    super.key,
    this.size = FilmicScopeModeSvgPaths.scopeModeDefaultIconSize,
    this.color = FilmicColors.seleniumSecondary,
    this.isActive = false,
  });

  final double size;
  final Color color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _GamutCheckVectorPainter(color: color, isActive: isActive),
      ),
    );
  }
}

class _GamutCheckVectorPainter extends CustomPainter {
  const _GamutCheckVectorPainter({
    required this.color,
    required this.isActive,
  });

  static const String _gamutTrianglePath =
      'M 11.40 4.00 L 20.00 18.60 L 4.00 19.20 Z';
  static const Offset _whitePointNorm = Offset(11.80 / 24.0, 14.00 / 24.0);
  static const double _whitePointRadiusRatio = 1.45 / 24.0;
  static const double _activeFillAlpha = 0.18;

  final Color color;
  final bool isActive;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final tri = FilmicSvgPathSpecs.parseToScaledPath(_gamutTrianglePath, size);
    if (isActive) {
      canvas.drawPath(
        tri,
        Paint()
          ..color = color.withValues(alpha: _activeFillAlpha)
          ..style = PaintingStyle.fill,
      );
    }
    canvas.drawPath(
      tri,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
    canvas.drawCircle(
      Offset(
        size.width * _whitePointNorm.dx,
        size.height * _whitePointNorm.dy,
      ),
      size.shortestSide * _whitePointRadiusRatio,
      Paint()
        ..color = color
        ..style = PaintingStyle.fill,
    );
  }

  @override
  bool shouldRepaint(covariant _GamutCheckVectorPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isActive != isActive;
}

/// Overlapping RGB channel-slider hairline icon for live `Channel View` isolation.
class ChannelViewVectorIcon extends StatelessWidget {
  const ChannelViewVectorIcon({
    super.key,
    this.size = FilmicScopeModeSvgPaths.scopeModeDefaultIconSize,
    this.color = FilmicColors.seleniumSecondary,
    this.isActive = false,
  });

  final double size;
  final Color color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ChannelViewVectorPainter(color: color, isActive: isActive),
      ),
    );
  }
}

class _ChannelViewVectorPainter extends CustomPainter {
  const _ChannelViewVectorPainter({
    required this.color,
    required this.isActive,
  });

  static const double _ringRadiusRatio = 4.4 / 24.0;
  static const Offset _topCenterNorm = Offset(12.0 / 24.0, 9.2 / 24.0);
  static const Offset _leftCenterNorm = Offset(8.8 / 24.0, 14.6 / 24.0);
  static const Offset _rightCenterNorm = Offset(15.2 / 24.0, 14.6 / 24.0);
  static const double _activeFillAlpha = 0.22;

  final Color color;
  final bool isActive;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final r = size.shortestSide * _ringRadiusRatio;
    final top =
        Offset(size.width * _topCenterNorm.dx, size.height * _topCenterNorm.dy);
    final left = Offset(
      size.width * _leftCenterNorm.dx,
      size.height * _leftCenterNorm.dy,
    );
    final right = Offset(
      size.width * _rightCenterNorm.dx,
      size.height * _rightCenterNorm.dy,
    );
    if (isActive) {
      canvas.drawCircle(
        top,
        r,
        Paint()
          ..color = color.withValues(alpha: _activeFillAlpha)
          ..style = PaintingStyle.fill,
      );
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth;
    canvas
      ..drawCircle(top, r, stroke)
      ..drawCircle(left, r, stroke)
      ..drawCircle(right, r, stroke);
  }

  @override
  bool shouldRepaint(covariant _ChannelViewVectorPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isActive != isActive;
}
