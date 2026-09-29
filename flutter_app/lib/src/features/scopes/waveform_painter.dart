import 'package:flutter/material.dart';

import '../../core/theme/filmic_colors.dart';
import '../../rust/scopes.dart';

/// Renders the 64-column IRE Luma Waveform and RGB Parade computed by Rust `compute_frame_scopes`.
class WaveformPainter extends CustomPainter {
  const WaveformPainter({
    required this.columns,
    this.showRgbParadeTraces = true,
  });

  final List<WaveformColumn> columns;
  final bool showRgbParadeTraces;

  static const double _ireMax = 100.0;

  @override
  void paint(Canvas canvas, Size size) {
    final bgPaint = Paint()..color = FilmicColors.obsidianChassis;
    canvas.drawRect(Offset.zero & size, bgPaint);

    // Draw IRE horizontal reference lines (10, 25, 50, 75, 90 IRE).
    final graticulePaint = Paint()
      ..color = FilmicColors.scopeGraticuleLine
      ..strokeWidth = 1.0;

    for (final ire in const <double>[10.0, 25.0, 50.0, 75.0, 90.0]) {
      final y = _ireToY(ire, size.height);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), graticulePaint);
    }

    if (columns.isEmpty) {
      return;
    }

    final colWidth = size.width / columns.length;
    final minMaxPaint = Paint()
      ..color = FilmicColors.scopeLumaSilver.withValues(alpha: 0.25)
      ..strokeWidth = (colWidth * 0.65).clamp(1.5, 6.0)
      ..strokeCap = StrokeCap.butt;

    final p10P90Paint = Paint()
      ..color = FilmicColors.scopeLumaSilver.withValues(alpha: 0.55)
      ..strokeWidth = (colWidth * 0.65).clamp(1.5, 6.0)
      ..strokeCap = StrokeCap.butt;

    final medianPath = Path();
    final redPath = Path();
    final greenPath = Path();
    final bluePath = Path();

    for (var i = 0; i < columns.length; i++) {
      final col = columns[i];
      final x = (i + 0.5) * colWidth;

      final yMin = _ireToY(col.minIre, size.height);
      final yMax = _ireToY(col.maxIre, size.height);
      final yP10 = _ireToY(col.p10Ire, size.height);
      final yP90 = _ireToY(col.p90Ire, size.height);
      final yMed = _ireToY(col.medianIre, size.height);

      canvas.drawLine(Offset(x, yMax), Offset(x, yMin), minMaxPaint);
      canvas.drawLine(Offset(x, yP90), Offset(x, yP10), p10P90Paint);

      if (i == 0) {
        medianPath.moveTo(x, yMed);
        redPath.moveTo(x, _ireToY(col.meanRIre, size.height));
        greenPath.moveTo(x, _ireToY(col.meanGIre, size.height));
        bluePath.moveTo(x, _ireToY(col.meanBIre, size.height));
      } else {
        medianPath.lineTo(x, yMed);
        redPath.lineTo(x, _ireToY(col.meanRIre, size.height));
        greenPath.lineTo(x, _ireToY(col.meanGIre, size.height));
        bluePath.lineTo(x, _ireToY(col.meanBIre, size.height));
      }
    }

    if (showRgbParadeTraces) {
      canvas.drawPath(
        redPath,
        Paint()
          ..color = FilmicColors.scopeRedChannel.withValues(alpha: 0.75)
          ..strokeWidth = 1.15
          ..style = PaintingStyle.stroke,
      );
      canvas.drawPath(
        greenPath,
        Paint()
          ..color = FilmicColors.scopeGreenChannel.withValues(alpha: 0.75)
          ..strokeWidth = 1.15
          ..style = PaintingStyle.stroke,
      );
      canvas.drawPath(
        bluePath,
        Paint()
          ..color = FilmicColors.scopeBlueChannel.withValues(alpha: 0.75)
          ..strokeWidth = 1.15
          ..style = PaintingStyle.stroke,
      );
    }

    canvas.drawPath(
      medianPath,
      Paint()
        ..color = FilmicColors.brassDialAccent
        ..strokeWidth = 1.4
        ..style = PaintingStyle.stroke,
    );
  }

  double _ireToY(double ire, double height) {
    final normalized = (ire / _ireMax).clamp(0.0, 1.0);
    return height - (normalized * (height - 4.0)) - 2.0;
  }

  @override
  bool shouldRepaint(covariant WaveformPainter oldDelegate) =>
      oldDelegate.columns != columns ||
      oldDelegate.showRgbParadeTraces != showRgbParadeTraces;
}
