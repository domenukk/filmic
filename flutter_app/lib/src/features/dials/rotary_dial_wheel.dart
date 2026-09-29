import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Compact tactile scale dial with horizontal drag detents, scroll wheel support, and step buttons.
class RotaryDialWheel extends StatefulWidget {
  const RotaryDialWheel({
    super.key,
    required this.parameterCode,
    required this.parameterLabel,
    required this.formattedValue,
    required this.normalizedPosition,
    required this.onStepDelta,
    this.onChangedNormalized,
    this.onResetDefault,
  });

  final String parameterCode;
  final String parameterLabel;
  final String formattedValue;
  final double normalizedPosition;
  final ValueChanged<int> onStepDelta;
  final ValueChanged<double>? onChangedNormalized;
  final VoidCallback? onResetDefault;

  @override
  State<RotaryDialWheel> createState() => _RotaryDialWheelState();
}

class _RotaryDialWheelState extends State<RotaryDialWheel> {
  double _accumulatedDragPx = 0.0;
  static const double _pixelsPerDetent = 14.0;

  void _handleHorizontalDragUpdate(
    DragUpdateDetails details,
    double trackWidth,
  ) {
    if (widget.onChangedNormalized != null && trackWidth > 1.0) {
      final nextNorm =
          (widget.normalizedPosition + details.delta.dx / trackWidth)
              .clamp(0.0, 1.0);
      widget.onChangedNormalized!(nextNorm);
      return;
    }
    _accumulatedDragPx += details.delta.dx;
    while (_accumulatedDragPx >= _pixelsPerDetent) {
      _accumulatedDragPx -= _pixelsPerDetent;
      widget.onStepDelta(1);
    }
    while (_accumulatedDragPx <= -_pixelsPerDetent) {
      _accumulatedDragPx += _pixelsPerDetent;
      widget.onStepDelta(-1);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Listener(
      onPointerSignal: (event) {
        if (event is PointerScrollEvent) {
          if (event.scrollDelta.dy < 0) {
            widget.onStepDelta(1);
          } else if (event.scrollDelta.dy > 0) {
            widget.onStepDelta(-1);
          }
        }
      },
      child: Container(
        height: LayoutConstants.rotaryWheelHeight,
        color: FilmicColors.obsidianChassis,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
        ),
        child: Row(
          children: <Widget>[
            _StepButton(
              key: const Key('dial_step_down_button'),
              symbol: '−',
              tooltip: 'Step ${widget.parameterLabel} Down',
              onTap: () => widget.onStepDelta(-1),
            ),
            const SizedBox(width: LayoutConstants.space10),
            Expanded(
              child: LayoutBuilder(
                builder: (context, constraints) {
                  final trackWidth = constraints.maxWidth > 1.0
                      ? constraints.maxWidth
                      : 180.0;
                  return GestureDetector(
                    key: const Key('rotary_dial_gesture_area'),
                    behavior: HitTestBehavior.opaque,
                    onTapDown: widget.onChangedNormalized == null
                        ? null
                        : (details) {
                            widget.onChangedNormalized!(
                              (details.localPosition.dx / trackWidth)
                                  .clamp(0.0, 1.0),
                            );
                          },
                    onHorizontalDragUpdate: (details) =>
                        _handleHorizontalDragUpdate(details, trackWidth),
                    onDoubleTap: widget.onResetDefault,
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: <Widget>[
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: <Widget>[
                            Text(
                              widget.parameterLabel,
                              style: FilmicTheme.microEngravedStyle,
                            ),
                            Text(
                              widget.formattedValue,
                              style: FilmicTheme.dialValueReadoutStyle,
                            ),
                          ],
                        ),
                        const SizedBox(height: LayoutConstants.space4),
                        SizedBox(
                          height: 18.0,
                          width: double.infinity,
                          child: CustomPaint(
                            painter: _VernierDialScalePainter(
                              normalizedPosition: widget.normalizedPosition,
                            ),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
            const SizedBox(width: LayoutConstants.space10),
            _StepButton(
              key: const Key('dial_step_up_button'),
              symbol: '+',
              tooltip: 'Step ${widget.parameterLabel} Up',
              onTap: () => widget.onStepDelta(1),
            ),
          ],
        ),
      ),
    );
  }
}

class _StepButton extends StatelessWidget {
  const _StepButton({
    super.key,
    required this.symbol,
    required this.tooltip,
    required this.onTap,
  });

  final String symbol;
  final String tooltip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      onTap: onTap,
      child: Container(
        width: 28.0,
        height: 28.0,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          border: Border.all(color: FilmicColors.hairlineDivider),
        ),
        child: Text(
          symbol,
          style: FilmicTheme.bodyMonoStyle.copyWith(
            color: FilmicColors.silverHalidePrimary,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
    );
  }
}

class _VernierDialScalePainter extends CustomPainter {
  const _VernierDialScalePainter({required this.normalizedPosition});

  final double normalizedPosition;

  static const int _tickCount = 41;

  @override
  void paint(Canvas canvas, Size size) {
    final clampedNorm = normalizedPosition.clamp(0.0, 1.0);
    final activeX = clampedNorm * size.width;

    for (var i = 0; i < _tickCount; i++) {
      final frac = i / (_tickCount - 1);
      final x = frac * size.width;
      final isMajor = i % 5 == 0;
      final distFromActive = (frac - clampedNorm).abs();
      final isNearIndicator = distFromActive < 0.03;

      final tickHeight = isMajor ? 10.0 : 5.5;
      final tickColor = isNearIndicator
          ? FilmicColors.brassDialAccent
          : isMajor
              ? FilmicColors.seleniumSecondary
              : FilmicColors.engravingMuted.withValues(alpha: 0.45);

      canvas.drawLine(
        Offset(x, size.height - 1.0),
        Offset(x, size.height - 1.0 - tickHeight),
        Paint()
          ..color = tickColor
          ..strokeWidth = isMajor ? 1.2 : 1.0,
      );
    }

    final indicatorPath = Path()
      ..moveTo(activeX, size.height - 11.0)
      ..lineTo(activeX - 3.5, 0.0)
      ..lineTo(activeX + 3.5, 0.0)
      ..close();

    canvas.drawPath(
      indicatorPath,
      Paint()
        ..color = FilmicColors.brassDialAccent
        ..style = PaintingStyle.fill,
    );
  }

  @override
  bool shouldRepaint(covariant _VernierDialScalePainter oldDelegate) =>
      oldDelegate.normalizedPosition != normalizedPosition;
}
