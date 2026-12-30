import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import 'filmic_dial_physics.dart';

/// Compact tactile scale dial with horizontal drag detents, scroll wheel support, and step buttons.
class RotaryDialWheel extends StatefulWidget {
  const RotaryDialWheel({
    super.key,
    required this.parameterCode,
    required this.parameterLabel,
    required this.formattedValue,
    required this.normalizedPosition,
    required this.onStepDelta,
    this.defaultValue,
    this.minValue = 0.0,
    this.maxValue = 1.0,
    this.defaultNormalizedPosition,
    this.onChangedNormalized,
    this.onResetDefault,
  });

  final String parameterCode;
  final String parameterLabel;
  final String formattedValue;
  final double normalizedPosition;
  final double? defaultValue;
  final double minValue;
  final double maxValue;
  final double? defaultNormalizedPosition;
  final ValueChanged<int> onStepDelta;
  final ValueChanged<double>? onChangedNormalized;
  final VoidCallback? onResetDefault;

  @override
  State<RotaryDialWheel> createState() => _RotaryDialWheelState();
}

class _RotaryDialWheelState extends State<RotaryDialWheel> {
  double _accumulatedDragPx = 0.0;
  double _originHoldNorm = 0.0;
  Duration? _lastDragSourceTimestamp;
  DateTime _lastDragTime = DateTime.now();
  double? _dragNormalized;
  double? _pointerDownGlobalY;
  double? _latestPointerGlobalY;
  static const double _pixelsPerDetent = 14.0;
  static const int _totalDetents = 41;
  static const double _minDtSec = 0.001;
  static const double _maxDtSec = 0.25;
  static const double _scrollDeltaThreshold = 0.5;
  static const double _fallbackTrackWidth = 180.0;

  static double _usableVernierTrackWidth(double width) =>
      (width - (LayoutConstants.vernierDialHorizontalInset * 2.0)).clamp(
        1.0,
        width,
      );

  double get _effectiveNormalized =>
      (_dragNormalized ?? widget.normalizedPosition).clamp(0.0, 1.0);

  double? get _resolvedDefaultNormalized {
    if (widget.defaultNormalizedPosition != null) {
      return widget.defaultNormalizedPosition!.clamp(0.0, 1.0);
    }
    if (widget.defaultValue != null &&
        (widget.maxValue - widget.minValue).abs() >
            LayoutConstants.microFloatComparisonEpsilon) {
      return ((widget.defaultValue! - widget.minValue) /
              (widget.maxValue - widget.minValue))
          .clamp(0.0, 1.0);
    }
    if (widget.minValue < 0.0 && widget.maxValue > 0.0) {
      return (-widget.minValue / (widget.maxValue - widget.minValue)).clamp(
        0.0,
        1.0,
      );
    }
    return null;
  }

  @override
  void didUpdateWidget(covariant RotaryDialWheel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.parameterCode != oldWidget.parameterCode ||
        widget.defaultNormalizedPosition !=
            oldWidget.defaultNormalizedPosition) {
      _dragNormalized = null;
      _originHoldNorm = 0.0;
      _lastDragSourceTimestamp = null;
    }
  }

  double _consumeDragDtSeconds(Duration? sourceTimestamp) {
    const microsPerSecond = 1e6;
    if (sourceTimestamp != null) {
      final previous = _lastDragSourceTimestamp;
      _lastDragSourceTimestamp = sourceTimestamp;
      if (previous != null && sourceTimestamp > previous) {
        return ((sourceTimestamp - previous).inMicroseconds / microsPerSecond)
            .clamp(_minDtSec, _maxDtSec);
      }
      return _maxDtSec;
    }
    final now = DateTime.now();
    final dtSec =
        (now.difference(_lastDragTime).inMicroseconds / microsPerSecond).clamp(
          _minDtSec,
          _maxDtSec,
        );
    _lastDragTime = now;
    return dtSec;
  }

  void _handleHorizontalDragUpdate(
    DragUpdateDetails details,
    double trackWidth,
  ) {
    final dtSec = _consumeDragDtSeconds(details.sourceTimeStamp);
    final anchorY = _pointerDownGlobalY;
    final currentY = _latestPointerGlobalY ?? details.globalPosition.dy;
    final precisionScale = anchorY == null
        ? 1.0
        : FilmicDialPhysics.perpendicularPrecisionScale(currentY - anchorY);
    final gearedDx = details.delta.dx * precisionScale;
    final velocityPxPerSec = gearedDx / dtSec;

    if (widget.onChangedNormalized != null && trackWidth > 1.0) {
      final currentNorm = _effectiveNormalized;
      final scaledDeltaNorm = precisionScale < 0.85
          ? gearedDx / trackWidth
          : FilmicDialPhysics.scaleDisplacement(
              rawDeltaPx: gearedDx,
              velocityPxPerSec: velocityPxPerSec,
              trackWidth: trackWidth,
            );
      var targetNorm = currentNorm + scaledDeltaNorm;
      final originNorm = _resolvedDefaultNormalized;
      if (originNorm != null) {
        final detent = FilmicDialPhysics.applyOriginDetent(
          currentNorm: currentNorm,
          deltaNorm: scaledDeltaNorm,
          originNorm: originNorm,
          holdNorm: _originHoldNorm,
        );
        _originHoldNorm = detent.holdNorm;
        if (detent.nextNorm == currentNorm) {
          return;
        }
        targetNorm = detent.nextNorm;
      }
      final nextNorm = targetNorm.clamp(0.0, 1.0);
      final detentsCrossed = FilmicDialPhysics.countDetentCrossings(
        previousNorm: currentNorm,
        nextNorm: nextNorm,
        totalDetents: _totalDetents,
      );
      final snappedToOrigin =
          originNorm != null &&
          (currentNorm - originNorm).abs() >
              FilmicDialPhysics.originDetentEpsilonNorm &&
          (nextNorm - originNorm).abs() <=
              FilmicDialPhysics.originDetentEpsilonNorm;
      if (detentsCrossed != 0 || snappedToOrigin) {
        unawaited(FilmicHapticService.instance.triggerDetent());
      }
      setState(() {
        _dragNormalized = nextNorm;
      });
      widget.onChangedNormalized!(nextNorm);
      return;
    }
    const damping = FilmicDialPhysics.stepDragDamping;
    _accumulatedDragPx += gearedDx * damping;
    while (_accumulatedDragPx >= _pixelsPerDetent) {
      _accumulatedDragPx -= _pixelsPerDetent;
      unawaited(FilmicHapticService.instance.triggerDetent());
      widget.onStepDelta(1);
    }
    while (_accumulatedDragPx <= -_pixelsPerDetent) {
      _accumulatedDragPx += _pixelsPerDetent;
      unawaited(FilmicHapticService.instance.triggerDetent());
      widget.onStepDelta(-1);
    }
  }

  Widget _buildDialTrack(double trackWidth) {
    return Semantics(
      slider: true,
      label: '${widget.parameterLabel} (${widget.parameterCode})',
      value: widget.formattedValue,
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeLeftRight,
        child: GestureDetector(
          key: FilmicViewfinderKeys.rotaryDialGestureArea,
          behavior: HitTestBehavior.opaque,
          dragStartBehavior: DragStartBehavior.down,
          onTapDown: widget.onChangedNormalized == null
              ? null
              : (details) {
                  final usableWidth = _usableVernierTrackWidth(trackWidth);
                  final norm =
                      ((details.localPosition.dx -
                                  LayoutConstants.vernierDialHorizontalInset) /
                              usableWidth)
                          .clamp(0.0, 1.0);
                  unawaited(FilmicHapticService.instance.triggerDetent());
                  setState(() {
                    _dragNormalized = norm;
                  });
                  widget.onChangedNormalized!(norm);
                },
          onHorizontalDragStart: (details) {
            _accumulatedDragPx = 0.0;
            _originHoldNorm = 0.0;
            _pointerDownGlobalY ??= details.globalPosition.dy;
            _lastDragSourceTimestamp = details.sourceTimeStamp;
            _lastDragTime = DateTime.now();
            _dragNormalized = widget.normalizedPosition;
          },
          onHorizontalDragUpdate: (details) =>
              _handleHorizontalDragUpdate(details, trackWidth),
          onHorizontalDragEnd: (_) => _endHorizontalDrag(),
          onHorizontalDragCancel: _endHorizontalDrag,
          onDoubleTap: () {
            _originHoldNorm = 0.0;
            setState(() {
              _dragNormalized = null;
            });
            widget.onResetDefault?.call();
          },
          child: Center(
            child: SizedBox(
              height: LayoutConstants.rotaryVernierScaleHeight,
              width: double.infinity,
              child: RepaintBoundary(
                child: CustomPaint(
                  painter: _VernierDialScalePainter(
                    normalizedPosition: _effectiveNormalized,
                    defaultNormalizedPosition: _resolvedDefaultNormalized,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  void _endHorizontalDrag() {
    _accumulatedDragPx = 0.0;
    _originHoldNorm = 0.0;
    _pointerDownGlobalY = null;
    _latestPointerGlobalY = null;
    _lastDragSourceTimestamp = null;
    setState(() {
      _dragNormalized = null;
    });
  }

  @override
  Widget build(BuildContext context) {
    return Listener(
      onPointerDown: (event) {
        _pointerDownGlobalY = event.position.dy;
        _latestPointerGlobalY = event.position.dy;
      },
      onPointerMove: (event) {
        _latestPointerGlobalY = event.position.dy;
      },
      onPointerUp: (_) {
        _pointerDownGlobalY = null;
        _latestPointerGlobalY = null;
      },
      onPointerCancel: (_) {
        _pointerDownGlobalY = null;
        _latestPointerGlobalY = null;
      },
      onPointerSignal: (event) {
        if (event is PointerScrollEvent) {
          final dominantDelta =
              event.scrollDelta.dx.abs() > event.scrollDelta.dy.abs()
              ? event.scrollDelta.dx
              : event.scrollDelta.dy;
          if (dominantDelta.abs() < _scrollDeltaThreshold) {
            return;
          }
          GestureBinding.instance.pointerSignalResolver.register(event, (
            resolved,
          ) {
            if (!mounted || resolved is! PointerScrollEvent) {
              return;
            }
            final delta =
                resolved.scrollDelta.dx.abs() > resolved.scrollDelta.dy.abs()
                ? resolved.scrollDelta.dx
                : resolved.scrollDelta.dy;
            if (delta < 0) {
              widget.onStepDelta(1);
            } else if (delta > 0) {
              widget.onStepDelta(-1);
            }
          });
        }
      },
      child: Container(
        height: LayoutConstants.rotaryWheelHeight,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
        ),
        child: Row(
          children: <Widget>[
            _StepButton(
              key: FilmicViewfinderKeys.dialStepDownButton,
              isIncrement: false,
              tooltip:
                  '${StringConstants.rotaryStepPrefix}${widget.parameterLabel}${StringConstants.rotaryStepDownSuffix}',
              onTap: () => widget.onStepDelta(-1),
            ),
            const SizedBox(width: LayoutConstants.space10),
            Expanded(
              child: LayoutBuilder(
                builder: (context, constraints) {
                  final trackWidth = constraints.maxWidth > 1.0
                      ? constraints.maxWidth
                      : _fallbackTrackWidth;
                  return _buildDialTrack(trackWidth);
                },
              ),
            ),
            const SizedBox(width: LayoutConstants.space10),
            _StepButton(
              key: FilmicViewfinderKeys.dialStepUpButton,
              isIncrement: true,
              tooltip:
                  '${StringConstants.rotaryStepPrefix}${widget.parameterLabel}${StringConstants.rotaryStepUpSuffix}',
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
    required this.isIncrement,
    required this.tooltip,
    required this.onTap,
  });

  final bool isIncrement;
  final String tooltip;
  final VoidCallback onTap;

  static const double _stepIconSize = 13.0;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Center(
            child: StepDeltaVectorIcon(
              isIncrement: isIncrement,
              size: _stepIconSize,
              color: FilmicColors.seleniumSecondary,
            ),
          ),
        ),
      ),
    );
  }
}

class _VernierDialScalePainter extends CustomPainter {
  const _VernierDialScalePainter({
    required this.normalizedPosition,
    this.defaultNormalizedPosition,
  });

  final double normalizedPosition;
  final double? defaultNormalizedPosition;

  static const double _majorTickStrokeWidth = 1.4;
  static const double _minorTickStrokeWidth = 1.0;
  static const double _minorTickMutedAlpha = 0.56;
  static const double _homeDetentAlpha = 0.90;
  static const int _majorTickModulo = 5;
  static const double _nearIndicatorThreshold = 0.03;
  static const double _majorTickHeight = 19.0;
  static const double _minorTickHeight = 11.0;
  static const double _tickBottomOffset = 1.0;
  static const double _pointerHeight = 6.5;
  static const double _pointerGapAboveMajor = 3.0;
  static const double _indicatorHalfWidth = 3.8;

  static final Paint _activeMajorPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary
    ..strokeWidth = _majorTickStrokeWidth;
  static final Paint _activeMinorPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary
    ..strokeWidth = _minorTickStrokeWidth;
  static final Paint _majorPaint = Paint()
    ..color = FilmicColors.seleniumSecondary
    ..strokeWidth = _majorTickStrokeWidth;
  static final Paint _minorPaint = Paint()
    ..color = FilmicColors.engravingMuted.withValues(
      alpha: _minorTickMutedAlpha,
    )
    ..strokeWidth = _minorTickStrokeWidth;
  static final Paint _indicatorPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary
    ..style = PaintingStyle.fill;
  static final Paint _brassDetentPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: _homeDetentAlpha)
    ..style = PaintingStyle.fill;
  static final Path _pointerPath = Path();
  static final Path _homeDetentPath = Path();

  @override
  void paint(Canvas canvas, Size size) {
    const inset = LayoutConstants.vernierDialHorizontalInset;
    final usableWidth = _RotaryDialWheelState._usableVernierTrackWidth(
      size.width,
    );
    final clampedNorm = normalizedPosition.clamp(0.0, 1.0);
    final activeX = inset + clampedNorm * usableWidth;

    for (var i = 0; i < _RotaryDialWheelState._totalDetents; i++) {
      final frac = i / (_RotaryDialWheelState._totalDetents - 1);
      final x = inset + frac * usableWidth;
      final isMajor = i % _majorTickModulo == 0;
      final isNearIndicator =
          (frac - clampedNorm).abs() < _nearIndicatorThreshold;
      final tickHeight = isMajor ? _majorTickHeight : _minorTickHeight;
      final paint = isNearIndicator
          ? (isMajor ? _activeMajorPaint : _activeMinorPaint)
          : (isMajor ? _majorPaint : _minorPaint);

      canvas.drawLine(
        Offset(x, size.height - _tickBottomOffset),
        Offset(x, size.height - _tickBottomOffset - tickHeight),
        paint,
      );
    }

    if (defaultNormalizedPosition case final double defaultNorm) {
      final detentX = inset + defaultNorm.clamp(0.0, 1.0) * usableWidth;
      _homeDetentPath
        ..reset()
        ..moveTo(
          detentX,
          size.height -
              LayoutConstants.brassHomeDetentHeight -
              _tickBottomOffset,
        )
        ..lineTo(
          detentX - LayoutConstants.brassHomeDetentHalfWidth,
          size.height,
        )
        ..lineTo(
          detentX + LayoutConstants.brassHomeDetentHalfWidth,
          size.height,
        )
        ..close();
      canvas.drawPath(_homeDetentPath, _brassDetentPaint);
    }

    final pointerTipY =
        size.height -
        _tickBottomOffset -
        _majorTickHeight -
        _pointerGapAboveMajor;
    final pointerBaseY = (pointerTipY - _pointerHeight).clamp(0.0, size.height);
    _pointerPath
      ..reset()
      ..moveTo(activeX, pointerTipY)
      ..lineTo(activeX - _indicatorHalfWidth, pointerBaseY)
      ..lineTo(activeX + _indicatorHalfWidth, pointerBaseY)
      ..close();

    canvas.drawPath(_pointerPath, _indicatorPaint);
  }

  @override
  bool shouldRepaint(covariant _VernierDialScalePainter oldDelegate) =>
      oldDelegate.normalizedPosition != normalizedPosition ||
      oldDelegate.defaultNormalizedPosition != defaultNormalizedPosition;
}
