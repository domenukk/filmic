import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_editor_vector_icons.dart';
import 'filmic_lab_vector_icons.dart';
import 'filmic_svg_path_specs.dart';

/// Canonical `<svg viewBox="0 0 24 24">` hairline paths for [DialParameterIconKind].
///
/// Uses exclusively `M`, `L`, `H`, `V`, `C`, `Q`, `Z` commands supported by
/// [FilmicSvgPathSpecs.parseToScaledPath] so paths cache with zero per-frame allocation.
abstract final class _DialParameterSvgPaths {
  static const double defaultIconSize = LayoutConstants.inlineIconSize;
  static const double strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth;
  static const double radiusFactor = 0.74;
  static const double depthOfFieldDefaultSize = LayoutConstants.space12;
  static const double depthOfFieldStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double stepDeltaDefaultSize = LayoutConstants.inlineIconSize;
  static const double stepDeltaStrokeWidth =
      LayoutConstants.vectorIconStrokeWidth;
  static const double contrastFillAlpha = 0.65;
  static const int sunRayCount = 8;
  static const double sunRayStepRad = math.pi * 0.25;
  static const double sunInnerRadiusRatio = 0.52;
  static const double sunRayStartRatio = 0.72;
  static const double sunRayEndRatio = 1.02;
  static const double halationCoreRatio = 0.44;
  static const double halationCoronaRatio = 0.94;
  static const int halationArcCount = 4;
  static const double halationArcSweepRad = math.pi * 0.30;
  static const double halationArcStepRad = math.pi * 0.5;
  static const double halationArcStartRad = -math.pi * 0.15;

  static const String headroomCeilingArrowPath = 'M 4.40 5.20 H 19.60 '
      'M 12.00 19.40 V 8.60 M 7.80 12.80 L 12.00 8.40 L 16.20 12.80';
  static const String highlightShoulderRollPath =
      'M 4.20 19.00 C 6.60 13.40 9.80 7.40 15.20 6.40 '
      'C 17.20 6.05 18.80 5.95 20.20 5.95 '
      'M 4.20 5.95 H 7.00 M 9.20 5.95 H 11.20';
  static const String localToneZonesPath = 'M 3.20 18.60 H 20.80 '
      'M 3.80 18.60 L 9.60 8.20 L 14.80 18.60 '
      'M 11.40 15.20 L 15.20 9.60 L 20.20 18.60';
  static const String verticalKeystonePath =
      'M 7.20 5.00 H 16.80 L 20.00 19.00 H 4.00 Z M 12.00 8.20 V 15.80';
  static const String horizontalKeystonePath =
      'M 4.80 4.20 L 19.20 7.40 V 16.60 L 4.80 19.80 Z M 8.20 12.00 H 15.80';
  static const String captureDetailPath =
      'M 4.40 8.20 V 4.40 H 8.20 M 15.80 4.40 H 19.60 V 8.20 '
      'M 4.40 15.80 V 19.60 H 8.20 M 15.80 19.60 H 19.60 V 15.80 '
      'M 12.00 7.00 V 17.00 M 7.00 12.00 H 17.00';
  static const String edgeAcutancePath =
      'M 3.40 16.60 H 9.80 L 11.20 19.00 L 12.80 5.00 L 14.20 7.40 H 20.60';
  static const String sharpeningPeakPath =
      'M 12.00 3.80 L 19.40 19.40 H 4.60 Z M 12.00 3.80 V 19.40';
  static const String pivotFulcrumPath = 'M 3.60 11.20 H 20.40 '
      'M 12.00 11.80 L 16.60 19.20 H 7.40 Z '
      'M 5.60 8.80 V 11.20 M 18.40 8.80 V 11.20';
  static const String gammaCurvePath = 'M 4.60 4.60 V 19.40 H 19.60 '
      'M 4.60 19.40 Q 7.40 7.60 19.40 5.20';
  static const String moireWavesPath =
      'M 3.40 8.60 Q 7.70 5.00 12.00 8.60 Q 16.30 12.20 20.60 8.60 '
      'M 3.40 15.40 Q 7.70 11.80 12.00 15.40 Q 16.30 19.00 20.60 15.40 '
      'M 6.20 5.20 L 17.80 18.80';
  static const String dispersionFanPath = 'M 3.80 12.00 L 20.00 5.40 '
      'M 3.80 12.00 L 20.40 12.00 M 3.80 12.00 L 20.00 18.60';
  static const String dehazeHorizonPath = 'M 3.20 13.80 H 20.80 '
      'M 5.20 17.60 H 10.60 M 13.40 17.60 H 18.80 '
      'M 12.00 3.80 V 5.80 M 6.20 6.20 L 7.60 7.60 M 17.80 6.20 L 16.40 7.60';
  static const String atmosphereWavesPath =
      'M 4.20 7.80 Q 8.10 5.60 12.00 7.80 Q 15.90 10.00 19.80 7.80 '
      'M 4.20 12.00 Q 8.10 9.80 12.00 12.00 Q 15.90 14.20 19.80 12.00 '
      'M 4.20 16.20 Q 8.10 14.00 12.00 16.20 Q 15.90 18.40 19.80 16.20';
  static const String lensPrismPath =
      'M 12.00 4.40 L 19.30 18.40 H 4.70 Z M 14.50 11.50 L 20.70 10.00';
  static const String lensDistortionPath =
      'M 6.50 5.10 Q 12.00 3.30 17.50 5.10 Q 20.70 12.00 17.50 18.90 '
      'Q 12.00 20.70 6.50 18.90 Q 3.30 12.00 6.50 5.10';
  static const String edgeDistortionPath =
      'M 5.00 5.00 Q 12.00 7.60 19.00 5.00 Q 16.40 12.00 19.00 19.00 '
      'Q 12.00 16.40 5.00 19.00 Q 7.60 12.00 5.00 5.00';
  static const String chemistryFlaskPath = 'M 9.50 4.40 H 14.50 '
      'M 10.00 4.40 V 9.80 L 5.10 18.90 H 18.90 L 14.00 9.80 V 4.40';
  static const String irisGhostsPath =
      'M 8.60 4.40 L 12.40 6.60 V 11.00 L 8.60 13.20 L 4.80 11.00 V 6.60 Z '
      'M 15.40 10.80 L 19.20 13.00 V 17.40 L 15.40 19.60 L 11.60 17.40 V 13.00 Z';
  static const String lightLeakCornerPath = 'M 4.20 18.60 V 4.20 H 18.60 '
      'M 4.20 4.20 L 19.20 19.20 M 4.20 4.20 L 19.60 12.20 '
      'M 4.20 4.20 L 12.20 19.60';
  static const String cropZoomBracketsPath = 'M 7.20 3.40 V 16.80 H 20.60 '
      'M 3.40 7.20 H 16.80 V 20.60';
  static const String lensShadingFramePath =
      'M 4.20 4.20 H 19.80 V 19.80 H 4.20 Z '
      'M 4.20 9.40 L 9.40 4.20 M 14.60 4.20 L 19.80 9.40 '
      'M 4.20 14.60 L 9.40 19.80 M 14.60 19.80 L 19.80 14.60';
  static const String peakingSensitivityPath =
      'M 4.00 8.20 V 4.00 H 8.20 M 15.80 4.00 H 20.00 V 8.20 '
      'M 4.00 15.80 V 20.00 H 8.20 M 15.80 20.00 H 20.00 V 15.80 '
      'M 7.20 14.40 H 10.20 L 12.00 7.60 L 13.80 14.40 H 16.80';
  static const String thresholdGatePath =
      'M 4.00 18.20 Q 12.00 3.60 20.00 18.20 M 3.40 11.40 H 20.60';
  static const String chromaDenoiseBasePath =
      'M 3.60 16.80 Q 12.00 13.40 20.40 16.80';

  static String? purePathFor(DialParameterIconKind kind) => switch (kind) {
        DialParameterIconKind.iso => FilmicEditorSvgPaths.stocksFramePath,
        DialParameterIconKind.focus => FilmicEditorSvgPaths.dofZoneBracketsPath,
        DialParameterIconKind.peakingSensitivity => peakingSensitivityPath,
        DialParameterIconKind.headroom => headroomCeilingArrowPath,
        DialParameterIconKind.highlightRoll => highlightShoulderRollPath,
        DialParameterIconKind.localTone => localToneZonesPath,
        DialParameterIconKind.pivot => pivotFulcrumPath,
        DialParameterIconKind.gamma => gammaCurvePath,
        DialParameterIconKind.blackLevelStep =>
          FilmicLabVectorSvgPaths.blackLevelStepPath,
        DialParameterIconKind.captureDetail => captureDetailPath,
        DialParameterIconKind.edgeAcutance => edgeAcutancePath,
        DialParameterIconKind.sharpening => sharpeningPeakPath,
        DialParameterIconKind.denoiseWavelet =>
          FilmicLabVectorSvgPaths.denoiseWaveletCurvePath,
        DialParameterIconKind.droplet => FilmicEditorSvgPaths.dropletPath,
        DialParameterIconKind.lightLeak => lightLeakCornerPath,
        DialParameterIconKind.irisGhosts => irisGhostsPath,
        DialParameterIconKind.dispersion => dispersionFanPath,
        DialParameterIconKind.atmosphere => atmosphereWavesPath,
        DialParameterIconKind.lensPrism => lensPrismPath,
        DialParameterIconKind.moire => moireWavesPath,
        DialParameterIconKind.lensDistortion => lensDistortionPath,
        DialParameterIconKind.edgeDistortion => edgeDistortionPath,
        DialParameterIconKind.cropZoom => cropZoomBracketsPath,
        DialParameterIconKind.verticalKeystone => verticalKeystonePath,
        DialParameterIconKind.horizontalKeystone => horizontalKeystonePath,
        DialParameterIconKind.chemistryIntensity => chemistryFlaskPath,
        DialParameterIconKind.thresholdGate => thresholdGatePath,
        DialParameterIconKind.lensShading => lensShadingFramePath,
        DialParameterIconKind.diamond => FilmicEditorSvgPaths.diamondPath,
        DialParameterIconKind.scurve => FilmicEditorSvgPaths.defaultScurvePath,
        DialParameterIconKind.shutter ||
        DialParameterIconKind.exposure ||
        DialParameterIconKind.contrast ||
        DialParameterIconKind.shadow ||
        DialParameterIconKind.sensorCfa ||
        DialParameterIconKind.clarity ||
        DialParameterIconKind.chromaDenoise ||
        DialParameterIconKind.temperature ||
        DialParameterIconKind.hueWheel ||
        DialParameterIconKind.saturation ||
        DialParameterIconKind.grain ||
        DialParameterIconKind.grainSize ||
        DialParameterIconKind.halation ||
        DialParameterIconKind.flareStreak ||
        DialParameterIconKind.dehaze ||
        DialParameterIconKind.chromaticAberration ||
        DialParameterIconKind.horizonLevel ||
        DialParameterIconKind.vignette =>
          null,
      };
}

/// Strongly-typed parameter icon category for [DialParameterVectorIcon],
/// resolved explicitly or once outside `CustomPainter.paint()`.
enum DialParameterIconKind {
  shutter,
  iso,
  focus,
  peakingSensitivity,
  exposure,
  headroom,
  highlightRoll,
  localTone,
  contrast,
  shadow,
  pivot,
  gamma,
  blackLevelStep,
  sensorCfa,
  captureDetail,
  edgeAcutance,
  sharpening,
  clarity,
  denoiseWavelet,
  chromaDenoise,
  temperature,
  droplet,
  hueWheel,
  saturation,
  grain,
  grainSize,
  halation,
  lightLeak,
  flareStreak,
  irisGhosts,
  dispersion,
  atmosphere,
  dehaze,
  lensPrism,
  moire,
  chromaticAberration,
  lensDistortion,
  edgeDistortion,
  cropZoom,
  horizonLevel,
  verticalKeystone,
  horizontalKeystone,
  chemistryIntensity,
  thresholdGate,
  vignette,
  lensShading,
  diamond,
  scurve;

  /// Fallback resolver for callers that do not yet pass an explicit [iconKind].
  static DialParameterIconKind fromLabel(String label) {
    final lower = label.toLowerCase();
    return _matchCameraAndSensor(lower) ??
        _matchOpticsAndGeometry(lower) ??
        _matchToneColorAndChemistry(lower);
  }

  static DialParameterIconKind? _matchCameraAndSensor(String lower) {
    if (lower.contains('shutter') || lower == 'ss') {
      return DialParameterIconKind.shutter;
    }
    if (lower.contains('iso')) return DialParameterIconKind.iso;
    if (lower.contains('peaking') || lower.contains('sensitivity')) {
      return DialParameterIconKind.peakingSensitivity;
    }
    if (lower.contains('focus') || lower == 'mf') {
      return DialParameterIconKind.focus;
    }
    if (lower.contains('black')) return DialParameterIconKind.blackLevelStep;
    if (lower.contains('capture detail') || lower == 'detail') {
      return DialParameterIconKind.captureDetail;
    }
    if (lower.contains('green bal') ||
        lower.contains('pixel') ||
        lower.contains('cfa')) {
      return DialParameterIconKind.sensorCfa;
    }
    if (lower.contains('chroma nr') || lower == 'color') {
      return DialParameterIconKind.chromaDenoise;
    }
    if (lower.contains('nr') || lower.contains('denoise')) {
      return DialParameterIconKind.denoiseWavelet;
    }
    if (lower.contains('local tone')) return DialParameterIconKind.localTone;
    if (lower.contains('headroom') || lower.contains('hdr')) {
      return DialParameterIconKind.headroom;
    }
    if (lower.contains('acutance')) return DialParameterIconKind.edgeAcutance;
    if (lower.contains('sharp')) return DialParameterIconKind.sharpening;
    if (lower.contains('clarity')) return DialParameterIconKind.clarity;
    return null;
  }

  static DialParameterIconKind? _matchOpticsAndGeometry(String lower) {
    if (lower.contains('halation') || lower == 'halo') {
      return DialParameterIconKind.halation;
    }
    if (lower.contains('ghost')) return DialParameterIconKind.irisGhosts;
    if (lower.contains('leak')) return DialParameterIconKind.lightLeak;
    if (lower.contains('flare') || lower.contains('streak')) {
      return DialParameterIconKind.flareStreak;
    }
    if (lower.contains('dehaze')) return DialParameterIconKind.dehaze;
    if (lower.contains('diffusion')) return DialParameterIconKind.atmosphere;
    if (lower.contains('moir')) return DialParameterIconKind.moire;
    if (lower.contains('aberration')) {
      return DialParameterIconKind.chromaticAberration;
    }
    if (lower.contains('dispersion')) return DialParameterIconKind.dispersion;
    if (lower.contains('defringe')) return DialParameterIconKind.lensPrism;
    if (lower.contains('edge distortion')) {
      return DialParameterIconKind.edgeDistortion;
    }
    if (lower.contains('distortion')) {
      return DialParameterIconKind.lensDistortion;
    }
    if (lower.contains('vertical') && lower.contains('tilt')) {
      return DialParameterIconKind.verticalKeystone;
    }
    if (lower.contains('horizontal') && lower.contains('tilt')) {
      return DialParameterIconKind.horizontalKeystone;
    }
    if (lower.contains('horizon') || lower.contains('tilt')) {
      return DialParameterIconKind.horizonLevel;
    }
    if (lower.contains('size')) return DialParameterIconKind.grainSize;
    if (lower.contains('grain')) return DialParameterIconKind.grain;
    if (lower.contains('crop')) return DialParameterIconKind.cropZoom;
    if (lower.contains('shading')) return DialParameterIconKind.lensShading;
    if (lower.contains('vignette') || lower == 'vign') {
      return DialParameterIconKind.vignette;
    }
    return null;
  }

  static DialParameterIconKind _matchToneColorAndChemistry(String lower) {
    if (lower.contains('hue')) return DialParameterIconKind.hueWheel;
    if (lower.contains('sat')) return DialParameterIconKind.saturation;
    if (lower.contains('highlight') || lower.contains('shoulder')) {
      return DialParameterIconKind.highlightRoll;
    }
    if (lower.contains('exposure') || lower == 'ev' || lower.contains('lum')) {
      return DialParameterIconKind.exposure;
    }
    if (lower.contains('contrast') ||
        lower == 'cont' ||
        lower.contains('balance')) {
      return DialParameterIconKind.contrast;
    }
    if (lower.contains('shadow') || lower.contains('toe')) {
      return DialParameterIconKind.shadow;
    }
    if (lower.contains('pivot')) return DialParameterIconKind.pivot;
    if (lower.contains('gamma')) return DialParameterIconKind.gamma;
    if (lower.contains('temp') ||
        lower.contains('awb') ||
        lower.contains('warmth') ||
        lower.contains('kelvin')) {
      return DialParameterIconKind.temperature;
    }
    if (lower.contains('white balance') ||
        lower == 'wb' ||
        lower.contains('tint') ||
        lower.contains('toner')) {
      return DialParameterIconKind.droplet;
    }
    if (lower.contains('threshold')) return DialParameterIconKind.thresholdGate;
    if (lower.contains('intensity') ||
        lower.contains('silver') ||
        lower.contains('ir ') ||
        lower.contains('monochrome')) {
      return DialParameterIconKind.chemistryIntensity;
    }
    return DialParameterIconKind.scurve;
  }
}

/// Compact semantic SVG vector icon rendered next to each `TactileDialRow` label.
class DialParameterVectorIcon extends StatelessWidget {
  const DialParameterVectorIcon({
    super.key,
    this.label = '',
    required this.color,
    this.kind,
    this.size = _DialParameterSvgPaths.defaultIconSize,
  });

  final String label;
  final DialParameterIconKind? kind;
  final Color color;
  final double size;

  @override
  Widget build(BuildContext context) {
    final resolvedKind = kind ?? DialParameterIconKind.fromLabel(label);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _DialParameterVectorPainter(kind: resolvedKind, color: color),
      ),
    );
  }
}

class _DialParameterVectorPainter extends CustomPainter {
  const _DialParameterVectorPainter({required this.kind, required this.color});

  final DialParameterIconKind kind;
  final Color color;

  static void _drawSvg(Canvas canvas, Size size, String pathSpec, Paint paint) {
    canvas.drawPath(
        FilmicSvgPathSpecs.parseToScaledPath(pathSpec, size), paint);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _DialParameterSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final purePath = _DialParameterSvgPaths.purePathFor(kind);
    if (purePath != null) {
      _drawSvg(canvas, size, purePath, stroke);
      return;
    }

    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final r = math.min(cx, cy) * _DialParameterSvgPaths.radiusFactor;

    switch (kind) {
      case DialParameterIconKind.shutter:
        canvas.drawCircle(Offset(cx, cy), r, stroke);
        canvas.drawLine(
          Offset(cx - r * 0.55, cy - r * 0.55),
          Offset(cx + r * 0.55, cy + r * 0.55),
          stroke,
        );
        canvas.drawLine(
          Offset(cx - r * 0.55, cy + r * 0.55),
          Offset(cx + r * 0.55, cy - r * 0.55),
          stroke,
        );
      case DialParameterIconKind.exposure:
        _drawSunRadiance(canvas, cx, cy, r, stroke);
      case DialParameterIconKind.contrast:
        canvas.drawCircle(Offset(cx, cy), r, stroke);
        canvas.drawArc(
          Rect.fromCircle(center: Offset(cx, cy), radius: r),
          -math.pi * 0.5,
          math.pi,
          true,
          Paint()
            ..color = color.withValues(
                alpha: _DialParameterSvgPaths.contrastFillAlpha)
            ..style = PaintingStyle.fill,
        );
      case DialParameterIconKind.shadow:
        canvas.drawCircle(Offset(cx, cy), r, stroke);
        canvas.drawArc(
          Rect.fromCircle(center: Offset(cx + r * 0.28, cy), radius: r * 0.72),
          math.pi * 0.55,
          math.pi * 0.90,
          false,
          stroke,
        );
      case DialParameterIconKind.sensorCfa:
        _drawSensorCfa(canvas, size, stroke);
      case DialParameterIconKind.clarity:
        canvas.drawCircle(Offset(cx, cy), r * 0.94, stroke);
        canvas.drawCircle(Offset(cx, cy), r * 0.42, stroke);
        canvas.drawLine(
          Offset(cx - r * 0.94, cy),
          Offset(cx - r * 0.62, cy),
          stroke,
        );
        canvas.drawLine(
          Offset(cx + r * 0.62, cy),
          Offset(cx + r * 0.94, cy),
          stroke,
        );
      case DialParameterIconKind.chromaDenoise:
        _drawSvg(
          canvas,
          size,
          _DialParameterSvgPaths.chromaDenoiseBasePath,
          stroke,
        );
        canvas.drawCircle(
          Offset(cx - r * 0.34, cy - r * 0.26),
          r * 0.36,
          stroke,
        );
        canvas.drawCircle(
          Offset(cx + r * 0.34, cy - r * 0.26),
          r * 0.36,
          stroke,
        );
      case DialParameterIconKind.temperature:
        canvas.drawCircle(Offset(cx, cy + r * 0.45), r * 0.36, stroke);
        canvas.drawLine(
          Offset(cx, cy - r * 0.85),
          Offset(cx, cy + r * 0.12),
          stroke,
        );
        canvas.drawLine(
          Offset(cx + r * 0.22, cy - r * 0.55),
          Offset(cx + r * 0.52, cy - r * 0.55),
          stroke,
        );
        canvas.drawLine(
          Offset(cx + r * 0.22, cy - r * 0.20),
          Offset(cx + r * 0.44, cy - r * 0.20),
          stroke,
        );
      case DialParameterIconKind.hueWheel:
        canvas.drawCircle(Offset(cx, cy), r * 0.88, stroke);
        canvas.drawLine(Offset(cx, cy - r * 0.88), Offset(cx, cy), stroke);
        canvas.drawLine(
          Offset(cx, cy),
          Offset(cx + r * 0.76, cy + r * 0.44),
          stroke,
        );
        canvas.drawLine(
          Offset(cx, cy),
          Offset(cx - r * 0.76, cy + r * 0.44),
          stroke,
        );
      case DialParameterIconKind.saturation:
        final ringR = r * 0.52;
        canvas.drawCircle(Offset(cx, cy - r * 0.32), ringR, stroke);
        canvas.drawCircle(Offset(cx - r * 0.30, cy + r * 0.24), ringR, stroke);
        canvas.drawCircle(Offset(cx + r * 0.30, cy + r * 0.24), ringR, stroke);
      case DialParameterIconKind.grain:
        final fill = Paint()
          ..color = color
          ..style = PaintingStyle.fill;
        canvas.drawCircle(Offset(cx, cy - r * 0.45), r * 0.24, fill);
        canvas.drawCircle(
          Offset(cx - r * 0.45, cy + r * 0.35),
          r * 0.24,
          fill,
        );
        canvas.drawCircle(
          Offset(cx + r * 0.45, cy + r * 0.35),
          r * 0.24,
          fill,
        );
      case DialParameterIconKind.grainSize:
        final fill = Paint()
          ..color = color
          ..style = PaintingStyle.fill;
        canvas.drawCircle(
          Offset(cx - r * 0.72, cy + r * 0.42),
          r * 0.16,
          fill,
        );
        canvas.drawCircle(
          Offset(cx - r * 0.14, cy + r * 0.14),
          r * 0.26,
          stroke,
        );
        canvas.drawCircle(
          Offset(cx + r * 0.56, cy - r * 0.24),
          r * 0.40,
          stroke,
        );
      case DialParameterIconKind.halation:
        _drawHalationCorona(canvas, cx, cy, r, stroke);
      case DialParameterIconKind.flareStreak:
        canvas.drawLine(
          Offset(cx - r * 1.05, cy),
          Offset(cx + r * 1.05, cy),
          stroke,
        );
        canvas.drawLine(
          Offset(cx, cy - r * 0.62),
          Offset(cx, cy + r * 0.62),
          stroke,
        );
        canvas.drawCircle(Offset(cx, cy), r * 0.26, stroke);
      case DialParameterIconKind.dehaze:
        _drawSvg(
            canvas, size, _DialParameterSvgPaths.dehazeHorizonPath, stroke);
        canvas.drawArc(
          Rect.fromCircle(center: Offset(cx, cy + r * 0.20), radius: r * 0.48),
          math.pi,
          math.pi,
          false,
          stroke,
        );
      case DialParameterIconKind.chromaticAberration:
        final ringR = r * 0.66;
        canvas.drawCircle(Offset(cx - r * 0.32, cy), ringR, stroke);
        canvas.drawCircle(Offset(cx + r * 0.32, cy), ringR, stroke);
      case DialParameterIconKind.horizonLevel:
        canvas.drawLine(
          Offset(cx - r * 0.98, cy),
          Offset(cx - r * 0.34, cy),
          stroke,
        );
        canvas.drawLine(
          Offset(cx + r * 0.34, cy),
          Offset(cx + r * 0.98, cy),
          stroke,
        );
        canvas.drawCircle(Offset(cx, cy), r * 0.30, stroke);
      case DialParameterIconKind.vignette:
        _drawSvg(canvas, size, FilmicEditorSvgPaths.redevelopFramePath, stroke);
        canvas.drawOval(
          Rect.fromCenter(
            center: Offset(cx, cy),
            width: r * 1.24,
            height: r * 0.96,
          ),
          stroke,
        );
      case DialParameterIconKind.iso ||
            DialParameterIconKind.focus ||
            DialParameterIconKind.peakingSensitivity ||
            DialParameterIconKind.headroom ||
            DialParameterIconKind.highlightRoll ||
            DialParameterIconKind.localTone ||
            DialParameterIconKind.pivot ||
            DialParameterIconKind.gamma ||
            DialParameterIconKind.blackLevelStep ||
            DialParameterIconKind.captureDetail ||
            DialParameterIconKind.edgeAcutance ||
            DialParameterIconKind.sharpening ||
            DialParameterIconKind.denoiseWavelet ||
            DialParameterIconKind.droplet ||
            DialParameterIconKind.lightLeak ||
            DialParameterIconKind.irisGhosts ||
            DialParameterIconKind.dispersion ||
            DialParameterIconKind.atmosphere ||
            DialParameterIconKind.lensPrism ||
            DialParameterIconKind.moire ||
            DialParameterIconKind.lensDistortion ||
            DialParameterIconKind.edgeDistortion ||
            DialParameterIconKind.cropZoom ||
            DialParameterIconKind.verticalKeystone ||
            DialParameterIconKind.horizontalKeystone ||
            DialParameterIconKind.chemistryIntensity ||
            DialParameterIconKind.thresholdGate ||
            DialParameterIconKind.lensShading ||
            DialParameterIconKind.diamond ||
            DialParameterIconKind.scurve:
        break;
    }
  }

  void _drawSunRadiance(
    Canvas canvas,
    double cx,
    double cy,
    double r,
    Paint stroke,
  ) {
    canvas.drawCircle(
      Offset(cx, cy),
      r * _DialParameterSvgPaths.sunInnerRadiusRatio,
      stroke,
    );
    for (var i = 0; i < _DialParameterSvgPaths.sunRayCount; i++) {
      final a = i * _DialParameterSvgPaths.sunRayStepRad;
      final start = r * _DialParameterSvgPaths.sunRayStartRatio;
      final end = r * _DialParameterSvgPaths.sunRayEndRatio;
      canvas.drawLine(
        Offset(cx + start * math.cos(a), cy + start * math.sin(a)),
        Offset(cx + end * math.cos(a), cy + end * math.sin(a)),
        stroke,
      );
    }
  }

  void _drawHalationCorona(
    Canvas canvas,
    double cx,
    double cy,
    double r,
    Paint stroke,
  ) {
    canvas.drawCircle(
      Offset(cx, cy),
      r * _DialParameterSvgPaths.halationCoreRatio,
      stroke,
    );
    final coronaRect = Rect.fromCircle(
      center: Offset(cx, cy),
      radius: r * _DialParameterSvgPaths.halationCoronaRatio,
    );
    for (var i = 0; i < _DialParameterSvgPaths.halationArcCount; i++) {
      canvas.drawArc(
        coronaRect,
        _DialParameterSvgPaths.halationArcStartRad +
            i * _DialParameterSvgPaths.halationArcStepRad,
        _DialParameterSvgPaths.halationArcSweepRad,
        false,
        stroke,
      );
    }
  }

  void _drawSensorCfa(Canvas canvas, Size size, Paint stroke) {
    final s = math.min(size.width, size.height);
    final cell = s * 0.30;
    final gap = s * 0.08;
    final ox = (size.width - (cell * 2.0 + gap)) * 0.5;
    final oy = (size.height - (cell * 2.0 + gap)) * 0.5;
    final rad = Radius.circular(s * 0.06);
    for (var gy = 0; gy < 2; gy++) {
      for (var gx = 0; gx < 2; gx++) {
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(
              ox + gx * (cell + gap),
              oy + gy * (cell + gap),
              cell,
              cell,
            ),
            rad,
          ),
          stroke,
        );
      }
    }
  }

  @override
  bool shouldRepaint(covariant _DialParameterVectorPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}

/// Custom SVG vector icon for the Rangefinder Depth-of-Field Zone badge (`ZoneFocusDofBadge`),
/// replacing the needless word `'DoF'` with optical focus-zone brackets and a focal plane diamond.
class DepthOfFieldZoneVectorIcon extends StatelessWidget {
  const DepthOfFieldZoneVectorIcon({
    super.key,
    this.size = _DialParameterSvgPaths.depthOfFieldDefaultSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[FilmicEditorSvgPaths.dofZoneBracketsPath],
          color: effectiveColor,
          strokeWidth: _DialParameterSvgPaths.depthOfFieldStrokeWidth,
        ),
      ),
    );
  }
}

/// Custom SVG vector icon for `RotaryDialWheel` step buttons (`−` / `+`).
class StepDeltaVectorIcon extends StatelessWidget {
  const StepDeltaVectorIcon({
    super.key,
    required this.isIncrement,
    this.size = _DialParameterSvgPaths.stepDeltaDefaultSize,
    this.color,
  });

  final bool isIncrement;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: isIncrement
              ? const <String>[FilmicEditorSvgPaths.stepPlusPath]
              : const <String>[FilmicEditorSvgPaths.stepMinusPath],
          color: effectiveColor,
          strokeWidth: _DialParameterSvgPaths.stepDeltaStrokeWidth,
        ),
      ),
    );
  }
}
