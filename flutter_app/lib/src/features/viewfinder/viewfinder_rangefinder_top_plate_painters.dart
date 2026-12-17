import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

/// Convenience alias so callers can inspect `scopes.histogramBins` alongside `lumaHistogram`.
extension FrameScopesHistogramBinsX on FrameScopes {
  Uint32List get histogramBins => lumaHistogram;
}

/// Paints a subtle micro-knurled vulcanite leatherette texture and machined
/// anodized chamfer highlights across the rangefinder top plate band (`S22.5`).
class RangefinderVulcaniteTexturePainter extends CustomPainter {
  const RangefinderVulcaniteTexturePainter();

  static const double _vulcaniteDotRadius = 0.75;

  static final Paint _basePaint = Paint()
    ..color = FilmicColors.vulcaniteSurface;
  static final Paint _dotPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: LayoutConstants.rangefinderTopPlateVulcaniteAlpha,
    )
    ..style = PaintingStyle.fill;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, _basePaint);

    const pitch = LayoutConstants.rangefinderTopPlateVulcanitePitchPx;
    var row = 0;
    for (var y = pitch * 0.5; y < size.height; y += pitch) {
      final rowOffset = (row.isOdd ? pitch * 0.5 : 0.0);
      for (var x = pitch * 0.5 + rowOffset; x < size.width; x += pitch) {
        canvas.drawCircle(Offset(x, y), _vulcaniteDotRadius, _dotPaint);
      }
      row++;
    }
  }

  @override
  bool shouldRepaint(
          covariant RangefinderVulcaniteTexturePainter oldDelegate) =>
      false;
}

/// Downsamples 256-bin luminance & RGB histograms into a compact 64-bin
/// rangefinder top-plate curve (`S22.5`).
class RangefinderTopPlateHistogramPainter extends CustomPainter {
  const RangefinderTopPlateHistogramPainter({required this.scopes});

  static const double _rgbStrokeAlpha = 0.55;
  static const double _rgbFillAlpha = 0.10;
  static const double _lumaFillAlpha = 0.18;
  static const double _curveVerticalInset = 2.0;
  static const double _curveStrokeWidth = 0.85;

  static final Path _fillPath = Path();
  static final Path _strokePath = Path();
  static final Paint _fillPaint = Paint()..style = PaintingStyle.fill;
  static final Paint _strokePaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = _curveStrokeWidth;

  final FrameScopes? scopes;

  static List<int> downsampleTo64Bins(List<int>? source) {
    const targetBins = LayoutConstants.rangefinderTopPlateHistogramBinCount;
    if (source == null || source.isEmpty) {
      return List<int>.filled(targetBins, 1, growable: false);
    }
    final out = List<int>.filled(targetBins, 0, growable: false);
    final groupSize = math.max(1, source.length ~/ targetBins);
    for (var i = 0; i < targetBins; i++) {
      var sum = 0;
      final start = i * groupSize;
      final end = math.min(source.length, start + groupSize);
      for (var j = start; j < end; j++) {
        sum += source[j];
      }
      out[i] = sum;
    }
    return out;
  }

  @override
  void paint(Canvas canvas, Size size) {
    final luma64 = downsampleTo64Bins(scopes?.histogramBins);
    var maxCount = 1;
    for (final v in luma64) {
      if (v > maxCount) {
        maxCount = v;
      }
    }
    final logMax = math.log(maxCount + 1.0);
    if (scopes case final FrameScopes activeScopes) {
      for (final (hist, color) in <(Uint32List, Color)>[
        (activeScopes.redHistogram, FilmicColors.scopeRedChannel),
        (activeScopes.greenHistogram, FilmicColors.scopeGreenChannel),
        (activeScopes.blueHistogram, FilmicColors.scopeBlueChannel),
      ]) {
        _paintCurve(
          canvas,
          size,
          downsampleTo64Bins(hist),
          logMax,
          color.withValues(alpha: _rgbStrokeAlpha),
          color.withValues(alpha: _rgbFillAlpha),
        );
      }
    }
    _paintCurve(
      canvas,
      size,
      luma64,
      logMax,
      FilmicColors.scopeLumaSilver,
      FilmicColors.brassDialAccent.withValues(alpha: _lumaFillAlpha),
    );
  }

  void _paintCurve(
    Canvas canvas,
    Size size,
    List<int> bins,
    double logMax,
    Color strokeColor,
    Color fillColor,
  ) {
    if (bins.isEmpty || logMax <= 0.0) {
      return;
    }
    _strokePath.reset();
    _fillPath
      ..reset()
      ..moveTo(0.0, size.height);
    final denom = math.max(1, bins.length - 1);
    for (var i = 0; i < bins.length; i++) {
      final x = (i / denom) * size.width;
      final norm = (math.log(bins[i] + 1.0) / logMax).clamp(0.0, 1.0);
      final y = size.height - norm * (size.height - _curveVerticalInset);
      if (i == 0) {
        _strokePath.moveTo(x, y);
      } else {
        _strokePath.lineTo(x, y);
      }
      _fillPath.lineTo(x, y);
    }
    _fillPath
      ..lineTo(size.width, size.height)
      ..close();
    _fillPaint.color = fillColor;
    canvas.drawPath(_fillPath, _fillPaint);
    _strokePaint.color = strokeColor;
    canvas.drawPath(_strokePath, _strokePaint);
  }

  @override
  bool shouldRepaint(
          covariant RangefinderTopPlateHistogramPainter oldDelegate) =>
      oldDelegate.scopes != scopes;
}
