import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../services/haptic_service.dart';

/// Tactile Vernier scale dial row for continuous and stepped parameter control.
///
/// Replaces generic Material sliders with an interactive rangefinder-style
/// Vernier scale that supports horizontal drag, direct tap positioning,
/// mouse scroll-wheel stepping, discrete `−`/`+` fine-step buttons, and
/// double-tap reset to [defaultValue].
class TactileDialRow extends StatelessWidget {
  const TactileDialRow({
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.formatted,
    required this.onChanged,
    this.defaultValue,
    this.step,
    this.accentColor = FilmicColors.brassDialAccent,
    this.labelWidth = _defaultLabelWidth,
    this.dialKey,
    super.key,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final String formatted;
  final ValueChanged<double> onChanged;
  final double? defaultValue;
  final double? step;
  final Color accentColor;
  final double labelWidth;
  final Key? dialKey;

  static const double _defaultLabelWidth = 118.0;
  static const double _readoutWidth = 58.0;
  static const double _defaultStepDivisor = 40.0;

  double get _span => (max - min).abs() < 1e-6 ? 1.0 : (max - min);

  double get _effectiveStep => step ?? (_span / _defaultStepDivisor);

  double get _normalized => ((value - min) / _span).clamp(0.0, 1.0);

  double? get _originNormalized {
    if (defaultValue != null) {
      return ((defaultValue! - min) / _span).clamp(0.0, 1.0);
    }
    if (min < 0.0 && max > 0.0) {
      return ((0.0 - min) / _span).clamp(0.0, 1.0);
    }
    return null;
  }

  HapticPattern get _stepHapticPattern =>
      (label.contains('EV') || label.contains('Exposure'))
          ? HapticPattern.evThird
          : HapticPattern.dialDetent;

  void _emitClamped(double next) {
    onChanged(next.clamp(min, max));
  }

  void _stepBy(int direction) {
    unawaited(FilmicHapticService.instance.trigger(_stepHapticPattern));
    _emitClamped(value + direction * _effectiveStep);
  }

  void _resetIfPossible() {
    if (defaultValue != null) {
      _emitClamped(defaultValue!);
    } else if (min < 0.0 && max > 0.0) {
      _emitClamped(0.0);
    }
  }

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      key: dialKey,
      height: LayoutConstants.tactileDialRowHeight,
      child: Row(
        children: <Widget>[
          GestureDetector(
            behavior: HitTestBehavior.opaque,
            onDoubleTap: _resetIfPossible,
            child: SizedBox(
              width: labelWidth,
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space6),
          Expanded(
            child: _VernierTrackControl(
              normalized: _normalized,
              originNormalized: _originNormalized,
              accentColor: accentColor,
              onNormalizedChanged: (norm) {
                _emitClamped(min + norm.clamp(0.0, 1.0) * _span);
              },
              onDeltaNormalized: (deltaNorm) {
                _emitClamped(value + deltaNorm * _span);
              },
              onStep: _stepBy,
              onDoubleTap: _resetIfPossible,
            ),
          ),
          const SizedBox(width: LayoutConstants.space6),
          _StepMicroButton(
            symbol: '−',
            onTap: () => _stepBy(-1),
          ),
          GestureDetector(
            behavior: HitTestBehavior.opaque,
            onDoubleTap: _resetIfPossible,
            child: SizedBox(
              width: _readoutWidth,
              child: Text(
                formatted,
                textAlign: TextAlign.center,
                style: FilmicTheme.dialValueReadoutStyle.copyWith(
                  fontSize: LayoutConstants.fontCaption,
                  color: accentColor,
                ),
              ),
            ),
          ),
          _StepMicroButton(
            symbol: '+',
            onTap: () => _stepBy(1),
          ),
        ],
      ),
    );
  }
}

class _VernierTrackControl extends StatelessWidget {
  const _VernierTrackControl({
    required this.normalized,
    required this.originNormalized,
    required this.accentColor,
    required this.onNormalizedChanged,
    required this.onDeltaNormalized,
    required this.onStep,
    required this.onDoubleTap,
  });

  final double normalized;
  final double? originNormalized;
  final Color accentColor;
  final ValueChanged<double> onNormalizedChanged;
  final ValueChanged<double> onDeltaNormalized;
  final ValueChanged<int> onStep;
  final VoidCallback onDoubleTap;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final trackWidth =
            constraints.maxWidth > 1.0 ? constraints.maxWidth : 120.0;
        return Listener(
          onPointerSignal: (event) {
            if (event is PointerScrollEvent) {
              if (event.scrollDelta.dy < 0) {
                onStep(1);
              } else if (event.scrollDelta.dy > 0) {
                onStep(-1);
              }
            }
          },
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onDoubleTap: onDoubleTap,
            onTapDown: (details) {
              onNormalizedChanged(
                (details.localPosition.dx / trackWidth).clamp(0.0, 1.0),
              );
            },
            onHorizontalDragUpdate: (details) {
              onDeltaNormalized(details.delta.dx / trackWidth);
            },
            child: SizedBox(
              height: LayoutConstants.tactileDialRowHeight,
              width: double.infinity,
              child: CustomPaint(
                painter: _VernierTrackPainter(
                  normalized: normalized,
                  originNormalized: originNormalized,
                  accentColor: accentColor,
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _StepMicroButton extends StatelessWidget {
  const _StepMicroButton({
    required this.symbol,
    required this.onTap,
  });

  final String symbol;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      child: Container(
        width: LayoutConstants.tactileDialStepButtonSize,
        height: LayoutConstants.tactileDialStepButtonSize,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: FilmicColors.elevatedRowSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          border: Border.all(
            color: FilmicColors.hairlineDivider,
            width: LayoutConstants.hairlineThickness,
          ),
        ),
        child: Text(
          symbol,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.silverHalidePrimary,
            fontWeight: FontWeight.w700,
          ),
        ),
      ),
    );
  }
}

class _VernierTrackPainter extends CustomPainter {
  const _VernierTrackPainter({
    required this.normalized,
    required this.originNormalized,
    required this.accentColor,
  });

  final double normalized;
  final double? originNormalized;
  final Color accentColor;

  static const int _tickCount = 24;
  static const double _horizontalInset = 5.0;

  @override
  void paint(Canvas canvas, Size size) {
    final usableWidth =
        (size.width - _horizontalInset * 2.0).clamp(1.0, size.width);
    final centerY = size.height * 0.56;

    // Subtle baseline hairline.
    final baseLinePaint = Paint()
      ..color = FilmicColors.hairlineDivider
      ..strokeWidth = 1.0;
    canvas.drawLine(
      Offset(_horizontalInset, centerY),
      Offset(_horizontalInset + usableWidth, centerY),
      baseLinePaint,
    );

    // Engraved Vernier scale ticks.
    final majorTickPaint = Paint()
      ..color = FilmicColors.seleniumSecondary.withValues(alpha: 0.65)
      ..strokeWidth = 1.1;
    final minorTickPaint = Paint()
      ..color = FilmicColors.engravingMuted.withValues(alpha: 0.42)
      ..strokeWidth = 0.9;

    for (var i = 0; i <= _tickCount; i++) {
      final t = i / _tickCount;
      final x = _horizontalInset + t * usableWidth;
      final isMajor = i % 6 == 0;
      final isMid = i % 3 == 0;
      final halfLen = isMajor ? 5.5 : (isMid ? 3.8 : 2.4);
      canvas.drawLine(
        Offset(x, centerY - halfLen),
        Offset(x, centerY + halfLen),
        isMajor ? majorTickPaint : minorTickPaint,
      );
    }

    // Active modulation bar from origin (or left edge) to current needle.
    final startFrac = (originNormalized ?? 0.0).clamp(0.0, 1.0);
    final endFrac = normalized.clamp(0.0, 1.0);
    final startX = _horizontalInset + startFrac * usableWidth;
    final endX = _horizontalInset + endFrac * usableWidth;

    if ((endX - startX).abs() > 0.5) {
      final activePaint = Paint()
        ..color = accentColor.withValues(alpha: 0.78)
        ..strokeWidth = 2.2
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(
        Offset(startX, centerY),
        Offset(endX, centerY),
        activePaint,
      );
    }

    // Origin notch if bipolar or default value is set.
    if (originNormalized != null) {
      final originPaint = Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.5)
        ..strokeWidth = 1.2;
      canvas.drawLine(
        Offset(startX, centerY - 6.5),
        Offset(startX, centerY + 6.5),
        originPaint,
      );
    }

    // Current position needle + top index triangle.
    final needlePaint = Paint()
      ..color = accentColor
      ..strokeWidth = 2.0
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(
      Offset(endX, centerY - 8.0),
      Offset(endX, centerY + 8.0),
      needlePaint,
    );

    final pointerPath = Path()
      ..moveTo(endX, centerY - 4.5)
      ..lineTo(endX - 3.6, centerY - 9.5)
      ..lineTo(endX + 3.6, centerY - 9.5)
      ..close();
    final pointerPaint = Paint()
      ..color = accentColor
      ..style = PaintingStyle.fill;
    canvas.drawPath(pointerPath, pointerPaint);
  }

  @override
  bool shouldRepaint(covariant _VernierTrackPainter oldDelegate) {
    return oldDelegate.normalized != normalized ||
        oldDelegate.originNormalized != originNormalized ||
        oldDelegate.accentColor != accentColor;
  }
}
