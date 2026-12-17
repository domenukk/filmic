import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

enum _VectorscopeTarget {
  red(angleDeg: 103.5, color: FilmicColors.hslRedSwatch),
  magenta(angleDeg: 60.7, color: FilmicColors.hslMagentaSwatch),
  blue(angleDeg: 347.1, color: FilmicColors.hslBlueSwatch),
  cyan(angleDeg: 283.5, color: FilmicColors.hslCyanSwatch),
  green(angleDeg: 240.7, color: FilmicColors.hslGreenSwatch),
  yellow(angleDeg: 167.1, color: FilmicColors.hslYellowSwatch);

  const _VectorscopeTarget({
    required this.angleDeg,
    required this.color,
  });

  final double angleDeg;
  final Color color;
}

/// Renders a broadcast Rec.709 / OKab polar chromaticity vectorscope with
/// 25%/50%/75% saturation rings, crosshair axes, diagnostic skin-tone I-line
/// (`~123°`), 6 primary/secondary `[R, Mg, B, Cy, G, Yl]` target reticles,
/// optional `gridDim × gridDim` GPU/SIMD density bins, and live chromaticity
/// column vector trace when `densityBins` is not yet provided.
class VectorscopePainter extends CustomPainter {
  const VectorscopePainter({
    required this.scopes,
    this.densityBins,
    this.gridDim = LayoutConstants.vectorscopeDefaultGridDim,
  });

  final FrameScopes scopes;

  /// Optional `gridDim × gridDim` normalized `[0.0..1.0]` logarithmic `OKab`
  /// polar density grid computed in Rust (`FrameScopes.vectorscopeBins`).
  final List<double>? densityBins;
  final int gridDim;

  static const double _degreesToRadians = math.pi / 180.0;
  static const List<double> _saturationRingFractions = <double>[
    0.25,
    0.50,
    0.75,
  ];
  static const double _graticuleStrokeWidth = 1.0;
  static const double _outerRingAlpha = 0.14;
  static const double _innerRingScale = 0.72;
  static const double _skinToneLineAlpha = 0.46;
  static const double _targetBoxAlpha = 0.68;
  static const double _targetDotRadiusPx = 1.15;
  static const double _traceStrokeWidth = 1.25;
  static const double _traceStrokeAlpha = 0.58;
  static const double _sampleDotAlpha = 0.78;
  static const double _sampleDotRadiusPx = 1.55;
  static const double _centroidRingAlpha = 0.82;
  static const double _centroidRingRadiusPx = 2.6;
  static const int _densityBucketCount = 8;
  static const double _densityMaxAlpha = 0.80;
  static const double _densityThreshold = 1e-4;

  // ITU-R BT.709 chroma difference divisors mapping 100-IRE (B-Y, R-Y) deltas
  // onto unit polar disc coordinates [-1.0, +1.0].
  static const double _cbUnitIreDivisor = 92.78;
  static const double _crUnitIreDivisor = 78.74;

  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    );
  static final Paint _outerRingPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _outerRingAlpha,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _innerGridPaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine.withValues(
      alpha: FilmicColors.scopeGraticuleLine.a * _innerRingScale,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = LayoutConstants.fineHairlineThickness;
  static final Paint _skinLinePaint = Paint()
    ..color = FilmicColors.scopeSkinToneLine.withValues(
      alpha: _skinToneLineAlpha,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth
    ..strokeCap = StrokeCap.round;
  static final Paint _targetStrokePaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _targetDotPaint = Paint()..style = PaintingStyle.fill;
  static final Paint _tracePaint = Paint()
    ..color = FilmicColors.scopePhosphorTrace.withValues(
      alpha: _traceStrokeAlpha,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = _traceStrokeWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  static final Paint _sampleDotPaint = Paint()
    ..color = FilmicColors.scopePhosphorTrace.withValues(alpha: _sampleDotAlpha)
    ..style = PaintingStyle.fill;
  static final Paint _centroidPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: _centroidRingAlpha)
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _densityCellPaint = Paint()..style = PaintingStyle.fill;
  static final Path _innerGridPath = Path();
  static final Path _outerGridPath = Path();
  static final Path _sampleDotsPath = Path();
  static final Path _tracePath = Path();
  static final List<Path> _densityBucketPaths = List<Path>.generate(
    _densityBucketCount,
    (_) => Path(),
    growable: false,
  );
  static final List<bool> _densityBucketUsed = List<bool>.filled(
    _densityBucketCount,
    false,
    growable: false,
  );

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    canvas.drawRect(Offset.zero & size, _bgPaint);

    final center = Offset(size.width * 0.5, size.height * 0.5);
    final radius = math.max(
      0.0,
      (math.min(size.width, size.height) * 0.5) -
          LayoutConstants.vectorscopeOuterMarginPx,
    );
    if (radius <= 1.0) {
      return;
    }

    _paintGraticule(canvas, center, radius);
    _paintTargetBoxes(canvas, center, radius);

    final bins = densityBins;
    if (bins != null && gridDim > 0 && bins.length >= gridDim * gridDim) {
      _paintDensityGrid(canvas, center, radius, bins);
    } else {
      _paintWaveformChromaticityTrace(canvas, center, radius);
    }
  }

  void _paintGraticule(Canvas canvas, Offset center, double radius) {
    _innerGridPath.reset();
    for (final fraction in _saturationRingFractions) {
      _innerGridPath.addOval(
        Rect.fromCircle(center: center, radius: radius * fraction),
      );
    }
    _innerGridPath
      ..moveTo(center.dx - radius, center.dy)
      ..lineTo(center.dx + radius, center.dy)
      ..moveTo(center.dx, center.dy - radius)
      ..lineTo(center.dx, center.dy + radius);
    canvas.drawPath(_innerGridPath, _innerGridPaint);

    _outerGridPath
      ..reset()
      ..addOval(Rect.fromCircle(center: center, radius: radius));
    const tickCount = LayoutConstants.vectorscopePerimeterTickCount;
    const stepRad = LayoutConstants.fullCircleRadians / tickCount;
    final innerTickRadius =
        math.max(0.0, radius - LayoutConstants.vectorscopeDegreeTickLengthPx);
    for (var i = 0; i < tickCount; i++) {
      final angle = i * stepRad;
      final cosA = math.cos(angle);
      final sinA = math.sin(angle);
      _outerGridPath
        ..moveTo(
          center.dx + (innerTickRadius * cosA),
          center.dy - (innerTickRadius * sinA),
        )
        ..lineTo(
          center.dx + (radius * cosA),
          center.dy - (radius * sinA),
        );
    }
    canvas.drawPath(_outerGridPath, _outerRingPaint);

    // Diagnostic skin-tone I-line (~123 deg broadcast vectorscope / OKab skin axis).
    const skinRad =
        LayoutConstants.vectorscopeSkinToneAngleDeg * _degreesToRadians;
    canvas.drawLine(
      center,
      Offset(
        center.dx + (radius * math.cos(skinRad)),
        center.dy - (radius * math.sin(skinRad)),
      ),
      _skinLinePaint,
    );
  }

  void _paintTargetBoxes(Canvas canvas, Offset center, double radius) {
    final targetRingRadius =
        radius * LayoutConstants.vectorscopeTargetRadiusFraction;
    const halfBox = LayoutConstants.vectorscopeTargetBoxSizePx * 0.5;
    for (final target in _VectorscopeTarget.values) {
      final rad = target.angleDeg * _degreesToRadians;
      final boxCenter = Offset(
        center.dx + (targetRingRadius * math.cos(rad)),
        center.dy - (targetRingRadius * math.sin(rad)),
      );
      final rect = Rect.fromCenter(
        center: boxCenter,
        width: halfBox * 2.0,
        height: halfBox * 2.0,
      );
      _targetStrokePaint.color = target.color.withValues(
        alpha: _targetBoxAlpha,
      );
      _targetDotPaint.color = target.color.withValues(alpha: _targetBoxAlpha);
      canvas.drawRect(rect, _targetStrokePaint);
      canvas.drawCircle(boxCenter, _targetDotRadiusPx, _targetDotPaint);
    }
  }

  void _paintDensityGrid(
    Canvas canvas,
    Offset center,
    double radius,
    List<double> bins,
  ) {
    final diameter = radius * 2.0;
    final cellSize = diameter / gridDim;
    final leftOrigin = center.dx - radius;
    final topOrigin = center.dy - radius;

    for (var b = 0; b < _densityBucketCount; b++) {
      _densityBucketPaths[b].reset();
      _densityBucketUsed[b] = false;
    }

    for (var gy = 0; gy < gridDim; gy++) {
      final normY = (((gy + 0.5) / gridDim) * 2.0) - 1.0;
      final rowOffset = gy * gridDim;
      for (var gx = 0; gx < gridDim; gx++) {
        final raw = bins[rowOffset + gx];
        if (raw <= _densityThreshold) {
          continue;
        }
        final normX = (((gx + 0.5) / gridDim) * 2.0) - 1.0;
        if ((normX * normX) + (normY * normY) > 1.0) {
          continue;
        }
        final energy = raw.clamp(0.0, 1.0);
        final bucket = ((energy * _densityBucketCount).ceil() - 1)
            .clamp(0, _densityBucketCount - 1);
        _densityBucketPaths[bucket].addRect(
          Rect.fromLTWH(
            leftOrigin + (gx * cellSize),
            topOrigin + (gy * cellSize),
            cellSize,
            cellSize,
          ),
        );
        _densityBucketUsed[bucket] = true;
      }
    }

    for (var b = 0; b < _densityBucketCount; b++) {
      if (!_densityBucketUsed[b]) {
        continue;
      }
      final bucketAlpha = ((b + 1) / _densityBucketCount) * _densityMaxAlpha;
      _densityCellPaint.color = FilmicColors.scopePhosphorTrace.withValues(
        alpha: bucketAlpha,
      );
      canvas.drawPath(_densityBucketPaths[b], _densityCellPaint);
    }
  }

  void _paintWaveformChromaticityTrace(
    Canvas canvas,
    Offset center,
    double radius,
  ) {
    final columns = scopes.waveformColumns;
    if (columns.isEmpty) {
      return;
    }
    _tracePath.reset();
    _sampleDotsPath.reset();
    var sumX = 0.0;
    var sumY = 0.0;

    for (var i = 0; i < columns.length; i++) {
      final col = columns[i];
      final lumaIre = col.medianIre;
      var uNorm = (col.meanBIre - lumaIre) / _cbUnitIreDivisor;
      var vNorm = (col.meanRIre - lumaIre) / _crUnitIreDivisor;
      final mag = math.sqrt((uNorm * uNorm) + (vNorm * vNorm));
      if (mag > 1.0) {
        uNorm /= mag;
        vNorm /= mag;
      }
      final pt = Offset(
        center.dx + (uNorm * radius),
        center.dy - (vNorm * radius),
      );
      sumX += pt.dx;
      sumY += pt.dy;
      if (i == 0) {
        _tracePath.moveTo(pt.dx, pt.dy);
      } else {
        _tracePath.lineTo(pt.dx, pt.dy);
      }
      _sampleDotsPath.addOval(
        Rect.fromCircle(center: pt, radius: _sampleDotRadiusPx),
      );
    }

    canvas.drawPath(_sampleDotsPath, _sampleDotPaint);
    if (columns.length > 1) {
      canvas.drawPath(_tracePath, _tracePaint);
    }
    final centroid = Offset(sumX / columns.length, sumY / columns.length);
    canvas.drawCircle(centroid, _centroidRingRadiusPx, _centroidPaint);
  }

  @override
  bool shouldRepaint(covariant VectorscopePainter oldDelegate) =>
      oldDelegate.scopes != scopes ||
      oldDelegate.densityBins != densityBins ||
      oldDelegate.gridDim != gridDim;
}
