import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/scopes.dart';

/// Renders the 64-column left-to-right IRE Luma Waveform computed by Rust
/// `compute_frame_scopes` as a smooth continuous exposure envelope (`min..max`
/// outer range, `p10..p90` core density band, R/G/B balance traces, and crisp
/// median luminance curve) with subtle `0 / 50 / 100` IRE scale cues.
class WaveformPainter extends CustomPainter {
  const WaveformPainter({
    required this.columns,
    this.showRgbParadeTraces = true,
  });

  final List<WaveformColumn> columns;
  final bool showRgbParadeTraces;

  static const double _ireMax = 100.0;
  static const double _graticuleStrokeWidth = 1.0;
  static const List<double> _ireGraticuleLevels = <double>[
    25.0,
    50.0,
    75.0,
  ];
  static const List<(double, String)> _ireScaleLabels = <(double, String)>[
    (95.0, '100'),
    (50.0, '50'),
    (5.0, '0'),
  ];
  static const double _outerRangeFillAlpha = 0.14;
  static const double _coreBandFillAlpha = 0.30;
  static const double _rgbTraceAlpha = 0.52;
  static const double _rgbTraceStrokeWidth = 1.05;
  static const double _medianStrokeWidth = 1.45;
  static const double _scaleLabelAlpha = 0.52;
  static const double _scaleLabelMinWidth = 140.0;
  static const double _scaleLabelRightInset = 4.0;
  static const double _verticalInsetPx = 3.0;

  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    );
  static final Paint _graticulePaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine
    ..strokeWidth = _graticuleStrokeWidth;
  static final Paint _outerBandPaint = Paint()
    ..color = FilmicColors.scopeLumaSilver.withValues(
      alpha: _outerRangeFillAlpha,
    )
    ..style = PaintingStyle.fill;
  static final Paint _coreBandPaint = Paint()
    ..color = FilmicColors.scopeLumaSilver.withValues(alpha: _coreBandFillAlpha)
    ..style = PaintingStyle.fill;
  static final Paint _tracePaint = Paint()
    ..strokeWidth = _rgbTraceStrokeWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round
    ..style = PaintingStyle.stroke;
  static final Paint _medianPaint = Paint()
    ..color = FilmicColors.scopeLumaSilver
    ..strokeWidth = _medianStrokeWidth
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round
    ..style = PaintingStyle.stroke;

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

    for (final ire in _ireGraticuleLevels) {
      final y = _ireToY(ire, size.height);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), _graticulePaint);
    }

    if (columns.isNotEmpty) {
      _paintContinuousBandsAndTraces(canvas, size);
    }

    if (size.width >= _scaleLabelMinWidth) {
      _paintIreScaleLabels(canvas, size);
    }
    canvas.restore();
  }

  double _colX(int index, int count, double width) {
    if (count <= 1) {
      return width * 0.5;
    }
    return (index / (count - 1)) * width;
  }

  static final Path _outerPath = Path();
  static final Path _corePath = Path();
  static final Path _medianPath = Path();
  static final Path _redPath = Path();
  static final Path _greenPath = Path();
  static final Path _bluePath = Path();
  static List<(double, TextPainter)>? _cachedScalePainters;

  void _paintContinuousBandsAndTraces(Canvas canvas, Size size) {
    final count = columns.length;
    final outerPath = _outerPath..reset();
    final corePath = _corePath..reset();
    final medianPath = _medianPath..reset();
    final redPath = _redPath..reset();
    final greenPath = _greenPath..reset();
    final bluePath = _bluePath..reset();

    for (var i = 0; i < count; i++) {
      final col = columns[i];
      final x = _colX(i, count, size.width);
      final yMax = _ireToY(col.maxIre, size.height);
      final yP90 = _ireToY(col.p90Ire, size.height);
      final yMed = _ireToY(col.medianIre, size.height);
      if (i == 0) {
        outerPath.moveTo(x, yMax);
        corePath.moveTo(x, yP90);
        medianPath.moveTo(x, yMed);
        if (showRgbParadeTraces) {
          redPath.moveTo(x, _ireToY(col.meanRIre, size.height));
          greenPath.moveTo(x, _ireToY(col.meanGIre, size.height));
          bluePath.moveTo(x, _ireToY(col.meanBIre, size.height));
        }
      } else {
        outerPath.lineTo(x, yMax);
        corePath.lineTo(x, yP90);
        medianPath.lineTo(x, yMed);
        if (showRgbParadeTraces) {
          redPath.lineTo(x, _ireToY(col.meanRIre, size.height));
          greenPath.lineTo(x, _ireToY(col.meanGIre, size.height));
          bluePath.lineTo(x, _ireToY(col.meanBIre, size.height));
        }
      }
    }

    for (var i = count - 1; i >= 0; i--) {
      final col = columns[i];
      final x = _colX(i, count, size.width);
      outerPath.lineTo(x, _ireToY(col.minIre, size.height));
      corePath.lineTo(x, _ireToY(col.p10Ire, size.height));
    }
    outerPath.close();
    corePath.close();

    canvas
      ..drawPath(outerPath, _outerBandPaint)
      ..drawPath(corePath, _coreBandPaint);

    if (showRgbParadeTraces) {
      for (final (tracePath, traceColor) in <(Path, Color)>[
        (redPath, FilmicColors.scopeRedChannel),
        (greenPath, FilmicColors.scopeGreenChannel),
        (bluePath, FilmicColors.scopeBlueChannel),
      ]) {
        _tracePaint.color = traceColor.withValues(alpha: _rgbTraceAlpha);
        canvas.drawPath(tracePath, _tracePaint);
      }
    }
    canvas.drawPath(medianPath, _medianPaint);
  }

  static List<(double, TextPainter)> _ensureScalePainters() {
    final existing = _cachedScalePainters;
    if (existing != null) {
      return existing;
    }
    final style = FilmicTheme.microEngravedStyle.copyWith(
      fontSize: LayoutConstants.fontCaptionSmall,
      color: FilmicColors.seleniumSecondary.withValues(alpha: _scaleLabelAlpha),
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    );
    final created = <(double, TextPainter)>[
      for (final (ire, label) in _ireScaleLabels)
        (
          ire,
          TextPainter(
            text: TextSpan(text: label, style: style),
            textDirection: TextDirection.ltr,
          )..layout(),
        ),
    ];
    _cachedScalePainters = created;
    return created;
  }

  void _paintIreScaleLabels(Canvas canvas, Size size) {
    for (final (ire, tp) in _ensureScalePainters()) {
      final rawY = _ireToY(ire, size.height) - tp.height * 0.5;
      final clampedY = rawY.clamp(1.0, size.height - tp.height - 1.0);
      tp.paint(
        canvas,
        Offset(size.width - tp.width - _scaleLabelRightInset, clampedY),
      );
    }
  }

  double _ireToY(double ire, double height) {
    final normalized = (ire / _ireMax).clamp(0.0, 1.0);
    final usable = (height - 2 * _verticalInsetPx).clamp(1.0, double.infinity);
    return height - _verticalInsetPx - normalized * usable;
  }

  @override
  bool shouldRepaint(covariant WaveformPainter oldDelegate) =>
      oldDelegate.columns != columns ||
      oldDelegate.showRgbParadeTraces != showRgbParadeTraces;
}
