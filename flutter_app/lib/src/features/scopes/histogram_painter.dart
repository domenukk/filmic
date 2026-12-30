import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

/// Renders the 256-bin RGB + Rec.709 Luma histogram computed by Rust `compute_frame_scopes`.
class HistogramPainter extends CustomPainter {
  const HistogramPainter({required this.scopes, this.showRgbChannels = true});

  final FrameScopes scopes;
  final bool showRgbChannels;

  static const double _graticuleStrokeWidth = 1.0;
  static const List<double> _verticalGraticuleFractions = <double>[
    0.25,
    0.50,
    0.75,
  ];
  static const List<double> _horizontalGraticuleFractions = <double>[
    0.33,
    0.66,
  ];
  static const double _rgbStrokeAlpha = 0.75;
  static const double _rgbFillAlpha = 0.14;
  static const double _lumaFillAlpha = 0.18;
  static const double _topHeadroomPx = 4.0;
  static const double _curveStrokeWidth = 1.25;

  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    );
  static final Paint _gridPaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _fillPaint = Paint()..style = PaintingStyle.fill;
  static final Paint _strokePaint = Paint()
    ..strokeWidth = _curveStrokeWidth
    ..style = PaintingStyle.stroke;
  static final Path _strokePath = Path();
  static final Path _fillPath = Path();

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final rrect = RRect.fromRectAndRadius(
      Offset.zero & size,
      const Radius.circular(LayoutConstants.radiusMedium),
    );
    canvas
      ..save()
      ..clipRRect(rrect)
      ..drawRRect(rrect, _bgPaint);

    // Draw vertical quarter-stop graticules and 5%/95% clipping warning lines.
    for (final fraction in _verticalGraticuleFractions) {
      final x = size.width * fraction;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), _gridPaint);
    }

    for (final fraction in _horizontalGraticuleFractions) {
      final y = size.height * fraction;
      canvas.drawLine(Offset(0, y), Offset(size.width, y), _gridPaint);
    }

    final lumaBins = scopes.lumaHistogram;
    if (lumaBins.isEmpty) {
      canvas.restore();
      return;
    }

    final rgbChannels = <(List<int>, Color)>[
      (scopes.redHistogram, FilmicColors.scopeRedChannel),
      (scopes.greenHistogram, FilmicColors.scopeGreenChannel),
      (scopes.blueHistogram, FilmicColors.scopeBlueChannel),
    ];

    var maxBinCount = 1;
    for (final count in lumaBins) {
      if (count > maxBinCount) {
        maxBinCount = count;
      }
    }
    if (showRgbChannels) {
      for (final (channelBins, _) in rgbChannels) {
        for (final count in channelBins) {
          if (count > maxBinCount) {
            maxBinCount = count;
          }
        }
      }
    }

    final logScaleMax = math.log(maxBinCount + 1.0);

    if (showRgbChannels) {
      for (final (channelBins, channelColor) in rgbChannels) {
        _drawChannelCurve(
          canvas: canvas,
          size: size,
          bins: channelBins,
          logScaleMax: logScaleMax,
          strokeColor: channelColor.withValues(alpha: _rgbStrokeAlpha),
          fillColor: channelColor.withValues(alpha: _rgbFillAlpha),
        );
      }
    }

    _drawChannelCurve(
      canvas: canvas,
      size: size,
      bins: lumaBins,
      logScaleMax: logScaleMax,
      strokeColor: FilmicColors.scopeLumaSilver,
      fillColor: FilmicColors.scopeLumaSilver.withValues(alpha: _lumaFillAlpha),
    );
    canvas.restore();
  }

  void _drawChannelCurve({
    required Canvas canvas,
    required Size size,
    required List<int> bins,
    required double logScaleMax,
    required Color strokeColor,
    required Color fillColor,
  }) {
    if (bins.isEmpty || logScaleMax <= 0.0) {
      return;
    }
    _strokePath.reset();
    _fillPath
      ..reset()
      ..moveTo(0, size.height);
    final count = bins.length;
    final denom = math.max(1, count - 1);

    for (var i = 0; i < count; i++) {
      final x = (i / denom) * size.width;
      final normalized = (math.log(bins[i] + 1.0) / logScaleMax).clamp(
        0.0,
        1.0,
      );
      final y = size.height - (normalized * (size.height - _topHeadroomPx));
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
  bool shouldRepaint(covariant HistogramPainter oldDelegate) =>
      oldDelegate.scopes != scopes ||
      oldDelegate.showRgbChannels != showRgbChannels;
}
