import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

/// Renders the 256-bin RGB + Rec.709 Luma histogram computed by Rust `compute_frame_scopes`.
class HistogramPainter extends CustomPainter {
  const HistogramPainter({
    required this.scopes,
    this.showRgbChannels = true,
  });

  final FrameScopes scopes;
  final bool showRgbChannels;

  @override
  void paint(Canvas canvas, Size size) {
    final bgPaint = Paint()..color = FilmicColors.obsidianChassis;
    canvas.drawRect(Offset.zero & size, bgPaint);

    // Draw vertical quarter-stop graticules and 5%/95% clipping warning lines.
    final gridPaint = Paint()
      ..color = FilmicColors.scopeGraticuleLine
      ..strokeWidth = 1.0;

    for (final fraction in const <double>[0.25, 0.50, 0.75]) {
      final x = size.width * fraction;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), gridPaint);
    }

    for (final fraction in const <double>[0.33, 0.66]) {
      final y = size.height * fraction;
      canvas.drawLine(Offset(0, y), Offset(size.width, y), gridPaint);
    }

    final lumaBins = scopes.lumaHistogram;
    if (lumaBins.isEmpty) {
      return;
    }

    var maxBinCount = 1;
    for (final count in lumaBins) {
      if (count > maxBinCount) {
        maxBinCount = count;
      }
    }
    if (showRgbChannels) {
      for (final count in scopes.redHistogram) {
        if (count > maxBinCount) {
          maxBinCount = count;
        }
      }
      for (final count in scopes.greenHistogram) {
        if (count > maxBinCount) {
          maxBinCount = count;
        }
      }
      for (final count in scopes.blueHistogram) {
        if (count > maxBinCount) {
          maxBinCount = count;
        }
      }
    }

    final logScaleMax = math.log(maxBinCount + 1.0);

    if (showRgbChannels) {
      _drawChannelCurve(
        canvas: canvas,
        size: size,
        bins: scopes.redHistogram,
        logScaleMax: logScaleMax,
        strokeColor: FilmicColors.scopeRedChannel.withValues(alpha: 0.75),
        fillColor: FilmicColors.scopeRedChannel.withValues(alpha: 0.14),
      );
      _drawChannelCurve(
        canvas: canvas,
        size: size,
        bins: scopes.greenHistogram,
        logScaleMax: logScaleMax,
        strokeColor: FilmicColors.scopeGreenChannel.withValues(alpha: 0.75),
        fillColor: FilmicColors.scopeGreenChannel.withValues(alpha: 0.14),
      );
      _drawChannelCurve(
        canvas: canvas,
        size: size,
        bins: scopes.blueHistogram,
        logScaleMax: logScaleMax,
        strokeColor: FilmicColors.scopeBlueChannel.withValues(alpha: 0.75),
        fillColor: FilmicColors.scopeBlueChannel.withValues(alpha: 0.14),
      );
    }

    _drawChannelCurve(
      canvas: canvas,
      size: size,
      bins: lumaBins,
      logScaleMax: logScaleMax,
      strokeColor: FilmicColors.scopeLumaSilver,
      fillColor: FilmicColors.scopeLumaSilver.withValues(alpha: 0.18),
    );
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
    final strokePath = Path();
    final fillPath = Path()..moveTo(0, size.height);
    final count = bins.length;
    final denom = math.max(1, count - 1);

    for (var i = 0; i < count; i++) {
      final x = (i / denom) * size.width;
      final normalized = (math.log(bins[i] + 1.0) / logScaleMax).clamp(0.0, 1.0);
      final y = size.height - (normalized * (size.height - 4.0));
      if (i == 0) {
        strokePath.moveTo(x, y);
      } else {
        strokePath.lineTo(x, y);
      }
      fillPath.lineTo(x, y);
    }
    fillPath
      ..lineTo(size.width, size.height)
      ..close();

    canvas.drawPath(
      fillPath,
      Paint()
        ..color = fillColor
        ..style = PaintingStyle.fill,
    );
    canvas.drawPath(
      strokePath,
      Paint()
        ..color = strokeColor
        ..strokeWidth = 1.25
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant HistogramPainter oldDelegate) =>
      oldDelegate.scopes != scopes ||
      oldDelegate.showRgbChannels != showRgbChannels;
}
