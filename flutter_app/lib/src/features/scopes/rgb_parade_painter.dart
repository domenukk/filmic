import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

enum _ParadeChannel {
  red(laneIndex: 0, color: FilmicColors.scopeRedChannel),
  green(laneIndex: 1, color: FilmicColors.scopeGreenChannel),
  blue(laneIndex: 2, color: FilmicColors.scopeBlueChannel);

  const _ParadeChannel({
    required this.laneIndex,
    required this.color,
  });

  final int laneIndex;
  final Color color;

  double meanIreOf(WaveformColumn column) => switch (this) {
        _ParadeChannel.red => column.meanRIre,
        _ParadeChannel.green => column.meanGIre,
        _ParadeChannel.blue => column.meanBIre,
      };
}

/// Renders the 3-lane side-by-side RGB Parade IRE waveform monitor from
/// precomputed Rust [WaveformColumn] summaries (or optional 2D density bins).
class RgbParadePainter extends CustomPainter {
  const RgbParadePainter({
    required this.columns,
    this.densityBins,
    this.densityRows = _defaultDensityRows,
  });

  final List<WaveformColumn> columns;

  /// Optional normalized `[0.0..1.0]` `3 * columns * densityRows` logarithmic
  /// density grid computed in Rust (`FrameScopes.rgbParadeBins`).
  final List<double>? densityBins;
  final int densityRows;

  static const int _laneCount = 3;
  static const int _defaultDensityRows = 64;
  static const int _densityBucketCount = 8;
  static const double _ireMin = 0.0;
  static const double _ireMid = 50.0;
  static const double _ireMax = 100.0;
  static const List<double> _primaryIreLevels = <double>[
    _ireMin,
    _ireMid,
    _ireMax,
  ];
  static const List<double> _secondaryIreLevels = <double>[25.0, 75.0];
  static const double _graticuleStrokeWidth = 1.0;
  static const double _secondaryGraticuleScale = 0.55;
  static const double _laneDividerAlpha = 0.12;
  static const double _outerEnvelopeAlpha = 0.22;
  static const double _innerEnvelopeAlpha = 0.48;
  static const double _meanTraceAlpha = 0.90;
  static const double _densityMaxAlpha = 0.78;
  static const double _densityThreshold = 1e-4;
  static const double _densityCellHorizontalOverlapPx = 0.6;
  static const double _columnWidthFactor = 0.72;
  static const double _minColumnStrokeWidth = 1.0;
  static const double _maxColumnStrokeWidth = 4.5;
  static const double _meanTraceStrokeWidth = 1.25;
  static const double _verticalInsetRangePx = 4.0;
  static const double _bottomInsetPx = 2.0;

  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    );
  static final Paint _primaryGridPaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _secondaryGridPaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine.withValues(
      alpha: FilmicColors.scopeGraticuleLine.a * _secondaryGraticuleScale,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = LayoutConstants.fineHairlineThickness;
  static final Paint _laneDividerPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _laneDividerAlpha,
    )
    ..style = PaintingStyle.stroke
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _envelopePaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeCap = StrokeCap.butt;
  static final Paint _tracePaint = Paint()
    ..strokeWidth = _meanTraceStrokeWidth
    ..style = PaintingStyle.stroke
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  static final Paint _densityCellPaint = Paint()..style = PaintingStyle.fill;
  static final Path _secondaryGridPath = Path();
  static final Path _primaryGridPath = Path();
  static final Path _laneDividerPath = Path();
  static final Path _outerEnvelopePath = Path();
  static final Path _innerEnvelopePath = Path();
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
    _paintGraticuleAndDividers(canvas, size);

    final bins = densityBins;
    if (bins != null &&
        densityRows > 0 &&
        bins.length >= _laneCount * densityRows) {
      _paintPrecomputedDensity(canvas, size, bins);
      return;
    }

    if (columns.isEmpty) {
      return;
    }
    final laneSpan = size.width / _laneCount;
    for (final channel in _ParadeChannel.values) {
      _paintChannelLane(canvas, size, channel, laneSpan);
    }
  }

  void _paintGraticuleAndDividers(Canvas canvas, Size size) {
    _secondaryGridPath.reset();
    for (final ire in _secondaryIreLevels) {
      final y = _ireToY(ire, size.height);
      _secondaryGridPath
        ..moveTo(0.0, y)
        ..lineTo(size.width, y);
    }
    canvas.drawPath(_secondaryGridPath, _secondaryGridPaint);

    _primaryGridPath.reset();
    for (final ire in _primaryIreLevels) {
      final y = _ireToY(ire, size.height);
      _primaryGridPath
        ..moveTo(0.0, y)
        ..lineTo(size.width, y);
    }
    canvas.drawPath(_primaryGridPath, _primaryGridPaint);

    _laneDividerPath.reset();
    final laneSpan = size.width / _laneCount;
    for (var split = 1; split < _laneCount; split++) {
      final dividerX = laneSpan * split;
      _laneDividerPath
        ..moveTo(dividerX, 0.0)
        ..lineTo(dividerX, size.height);
    }
    canvas.drawPath(_laneDividerPath, _laneDividerPaint);
  }

  void _paintChannelLane(
    Canvas canvas,
    Size size,
    _ParadeChannel channel,
    double laneSpan,
  ) {
    const gutter = LayoutConstants.rgbParadeLaneGutterPx;
    final laneLeft = (channel.laneIndex * laneSpan) + gutter;
    final laneWidth = math.max(1.0, laneSpan - (gutter * 2.0));
    final colWidth = laneWidth / columns.length;
    final barStroke = (colWidth * _columnWidthFactor).clamp(
      _minColumnStrokeWidth,
      _maxColumnStrokeWidth,
    );
    _envelopePaint.strokeWidth = barStroke;

    final outerColor = channel.color.withValues(alpha: _outerEnvelopeAlpha);
    final innerColor = channel.color.withValues(alpha: _innerEnvelopeAlpha);
    _outerEnvelopePath.reset();
    _innerEnvelopePath.reset();
    _tracePath.reset();

    for (var i = 0; i < columns.length; i++) {
      final col = columns[i];
      final x = laneLeft + ((i + 0.5) * colWidth);
      final channelMean = channel.meanIreOf(col);
      final deltaMin = math.max(0.0, col.medianIre - col.minIre);
      final deltaMax = math.max(0.0, col.maxIre - col.medianIre);
      final deltaP10 = math.max(0.0, col.medianIre - col.p10Ire);
      final deltaP90 = math.max(0.0, col.p90Ire - col.medianIre);

      final chMin = (channelMean - deltaMin).clamp(_ireMin, _ireMax);
      final chMax = (channelMean + deltaMax).clamp(_ireMin, _ireMax);
      final chP10 = (channelMean - deltaP10).clamp(_ireMin, _ireMax);
      final chP90 = (channelMean + deltaP90).clamp(_ireMin, _ireMax);

      final yMin = _ireToY(chMin, size.height);
      final yMax = _ireToY(chMax, size.height);
      final yP10 = _ireToY(chP10, size.height);
      final yP90 = _ireToY(chP90, size.height);
      final yMean = _ireToY(channelMean, size.height);

      _outerEnvelopePath
        ..moveTo(x, yMax)
        ..lineTo(x, yMin);
      _innerEnvelopePath
        ..moveTo(x, yP90)
        ..lineTo(x, yP10);

      if (i == 0) {
        _tracePath.moveTo(x, yMean);
      } else {
        _tracePath.lineTo(x, yMean);
      }
    }

    _envelopePaint.color = outerColor;
    canvas.drawPath(_outerEnvelopePath, _envelopePaint);
    _envelopePaint.color = innerColor;
    canvas.drawPath(_innerEnvelopePath, _envelopePaint);

    _tracePaint.color = channel.color.withValues(alpha: _meanTraceAlpha);
    canvas.drawPath(_tracePath, _tracePaint);
  }

  /// Computes the horizontal fill width for a single RGB parade density column,
  /// extending by [_densityCellHorizontalOverlapPx] so fractional-pixel Impeller
  /// and CanvasKit fills never expose dark vertical seams while strictly
  /// clamping to [laneRight] so fills never bleed past the lane boundary.
  @visibleForTesting
  static double computeDensityCellDrawWidth({
    required double left,
    required double cellWidth,
    required double laneRight,
  }) =>
      math.min(
        cellWidth + _densityCellHorizontalOverlapPx,
        math.max(0.0, laneRight - left),
      );

  void _paintPrecomputedDensity(
    Canvas canvas,
    Size size,
    List<double> bins,
  ) {
    final colsPerChannel = bins.length ~/ (_laneCount * densityRows);
    if (colsPerChannel <= 0) {
      return;
    }
    final laneSpan = size.width / _laneCount;
    const gutter = LayoutConstants.rgbParadeLaneGutterPx;
    final usableHeight = math.max(1.0, size.height - _verticalInsetRangePx);
    final cellHeight = usableHeight / densityRows;

    for (final channel in _ParadeChannel.values) {
      final laneLeft = (channel.laneIndex * laneSpan) + gutter;
      final laneWidth = math.max(1.0, laneSpan - (gutter * 2.0));
      final laneRight = laneLeft + laneWidth;
      final cellWidth = laneWidth / colsPerChannel;
      final channelOffset = channel.laneIndex * colsPerChannel * densityRows;

      for (var b = 0; b < _densityBucketCount; b++) {
        _densityBucketPaths[b].reset();
        _densityBucketUsed[b] = false;
      }

      for (var cx = 0; cx < colsPerChannel; cx++) {
        final left = laneLeft + (cx * cellWidth);
        final drawWidth = computeDensityCellDrawWidth(
          left: left,
          cellWidth: cellWidth,
          laneRight: laneRight,
        );
        final colOffset = channelOffset + (cx * densityRows);
        for (var ry = 0; ry < densityRows; ry++) {
          final raw = bins[colOffset + ry];
          if (raw <= _densityThreshold) {
            continue;
          }
          final energy = raw.clamp(0.0, 1.0);
          final bucket = ((energy * _densityBucketCount).ceil() - 1)
              .clamp(0, _densityBucketCount - 1);
          final top = size.height - _bottomInsetPx - ((ry + 1) * cellHeight);
          _densityBucketPaths[bucket].addRect(
            Rect.fromLTWH(left, top, drawWidth, cellHeight),
          );
          _densityBucketUsed[bucket] = true;
        }
      }

      for (var b = 0; b < _densityBucketCount; b++) {
        if (!_densityBucketUsed[b]) {
          continue;
        }
        final bucketAlpha = ((b + 1) / _densityBucketCount) * _densityMaxAlpha;
        _densityCellPaint.color = channel.color.withValues(alpha: bucketAlpha);
        canvas.drawPath(_densityBucketPaths[b], _densityCellPaint);
      }
    }
  }

  double _ireToY(double ire, double height) {
    final normalized = (ire / _ireMax).clamp(0.0, 1.0);
    return height -
        (normalized * (height - _verticalInsetRangePx)) -
        _bottomInsetPx;
  }

  @override
  bool shouldRepaint(covariant RgbParadePainter oldDelegate) =>
      oldDelegate.columns != columns ||
      oldDelegate.densityBins != densityBins ||
      oldDelegate.densityRows != densityRows;
}
