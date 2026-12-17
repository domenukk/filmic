import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import 'dial_readout_input_parser.dart';
import 'filmic_dial_physics.dart';
import 'vernier_track_painter.dart';

export 'dial_readout_input_parser.dart';
export 'vernier_track_painter.dart';

/// Idle settle window that groups rapid mouse scroll-wheel notches on a
/// [TactileDialRow] into one undo entry and one interactive LOD scrub session.
const Duration _wheelScrubIdleTimeout = Duration(milliseconds: 240);

/// Tactile Vernier scale dial row for continuous and stepped parameter control.
///
/// Designed with a classic rangefinder look: zero boxy step buttons, a wide
/// full-bleed engraved Vernier scale that is effortless to slide by hand
/// anywhere along the row, mouse scroll-wheel stepping, and double-tap reset
/// to [defaultValue].
class TactileDialRow extends StatefulWidget {
  const TactileDialRow({
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.formatted,
    required this.onChanged,
    this.iconKind,
    this.semanticsLabel,
    this.formatValue,
    this.defaultValue,
    this.step,
    this.accentColor = FilmicColors.silverHalidePrimary,
    this.valueColor = FilmicColors.silverHalidePrimary,
    this.labelWidth = LayoutConstants.tactileDialLabelWidth,
    this.hapticPattern = HapticPattern.dialDetent,
    this.showsAlignmentGridOnScrub = false,
    this.dialKey,
    super.key,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final String formatted;
  final ValueChanged<double> onChanged;
  final DialParameterIconKind? iconKind;
  final String? semanticsLabel;
  final String Function(double value)? formatValue;
  final double? defaultValue;
  final double? step;
  final Color accentColor;
  final Color valueColor;
  final double labelWidth;
  final HapticPattern hapticPattern;
  final bool showsAlignmentGridOnScrub;
  final Key? dialKey;

  @override
  State<TactileDialRow> createState() => _TactileDialRowState();
}

class _TactileDialRowState extends State<TactileDialRow> {
  static const double _defaultStepDivisor = 40.0;
  static const double _regularLabelRowWidthThreshold = 332.0;
  static const double _regularLabelWidthBoost = 12.0;
  static const double _compactLabelScale = 0.94;
  static const double _labelIconSize = 12.0;
  static const double _labelInactiveIconAlpha = 0.82;
  static const double _fractionalPercentRangeMax = 2.5;
  static const double _evZeroThreshold = 0.005;
  static const double _fineStepThreshold = 0.01;

  bool _isDragging = false;
  double? _dragValue;
  double _originHoldNorm = 0.0;
  double _precisionScale = 1.0;
  double? _auxPointerDownGlobalY;
  double? _auxLatestGlobalY;
  bool _isReadoutHovered = false;
  bool _isEditingValue = false;
  bool _isCancellingEdit = false;
  TextEditingController? _readoutController;
  FocusNode? _readoutFocusNode;
  Duration? _latestReadoutUpTimeStamp;
  Duration? _prevReadoutTapTimeStamp;
  Offset? _prevReadoutTapLocalPos;
  double? _preFirstReadoutTapValue;
  String? _preFirstReadoutTapFormatted;

  double _resolveAuxPrecisionScale(Offset fallbackGlobalPos) {
    final anchorY = _auxPointerDownGlobalY;
    final perpScale = anchorY == null
        ? 1.0
        : FilmicDialPhysics.perpendicularPrecisionScale(
            (_auxLatestGlobalY ?? fallbackGlobalPos.dy) - anchorY,
          );
    final shiftScale = HardwareKeyboard.instance.isShiftPressed
        ? LayoutConstants.tactileDialMouseFinePrecisionScale
        : 1.0;
    return math.min(perpScale, shiftScale);
  }

  void _updatePrecisionScale(double nextScale) {
    if ((_precisionScale - nextScale).abs() <=
        LayoutConstants.fineFloatComparisonEpsilon) {
      return;
    }
    setState(() {
      _precisionScale = nextScale;
    });
    _publishScrubState();
  }

  double get _effectiveValue =>
      (_isDragging ? (_dragValue ?? widget.value) : widget.value)
          .clamp(widget.min, widget.max);

  double get _span => (widget.max - widget.min).abs() <
          LayoutConstants.microFloatComparisonEpsilon
      ? 1.0
      : (widget.max - widget.min);

  double get _effectiveStep => widget.step ?? (_span / _defaultStepDivisor);

  double _normalizeValue(double val) =>
      ((val - widget.min) / _span).clamp(0.0, 1.0);

  double get _normalized => _normalizeValue(_effectiveValue);

  String _formatEffectiveValue(double val, {bool forceDynamic = false}) {
    if (widget.formatValue != null) {
      return widget.formatValue!(val);
    }
    if (!forceDynamic &&
        (!_isDragging ||
            (val - widget.value).abs() <
                LayoutConstants.floatComparisonEpsilon)) {
      return widget.formatted;
    }
    final sample = widget.formatted.trim();
    if (sample.endsWith('%')) {
      final isSigned = sample.startsWith('+') ||
          (widget.min < 0.0 && widget.max > 0.0 && !sample.startsWith('0'));
      final pct = (val.abs() <= _fractionalPercentRangeMax &&
              widget.max <= _fractionalPercentRangeMax)
          ? (val * LayoutConstants.percentScale).round()
          : val.round();
      if (isSigned && pct > 0) {
        return '+$pct%';
      }
      return '$pct%';
    }
    if (sample.endsWith('EV')) {
      final sign =
          val > _evZeroThreshold ? '+' : (val < -_evZeroThreshold ? '-' : '±');
      return '$sign${val.abs().toStringAsFixed(1)} EV';
    }
    if (sample.endsWith('K')) {
      if (sample.startsWith('+') ||
          sample.startsWith('-') ||
          sample.startsWith('±')) {
        final rounded = val.round();
        final sign = rounded > 0 ? '+' : (rounded < 0 ? '' : '±');
        return '$sign${rounded}K';
      }
      return '${val.round()}K';
    }
    if (sample.endsWith('×')) {
      return '${val.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}×';
    }
    if (sample.endsWith('°')) {
      return '${val.round()}°';
    }
    if (widget.step != null && widget.step! >= 1.0) {
      final rounded = val.round();
      if (sample.startsWith('+') && rounded >= 0) {
        return '+$rounded';
      }
      return '$rounded';
    }
    if (widget.step != null && widget.step! < _fineStepThreshold) {
      return val.toStringAsFixed(
        AppConstants.tactileDialFineStepDecimalPlaces,
      );
    }
    return val.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces);
  }

  String get _effectiveFormatted => _formatEffectiveValue(_effectiveValue);

  double? get _originNormalized {
    if (widget.defaultValue != null) {
      return _normalizeValue(widget.defaultValue!);
    }
    if (widget.min < 0.0 && widget.max > 0.0) {
      return _normalizeValue(0.0);
    }
    return null;
  }

  bool get _isAtDefaultOrigin {
    final origin = _originNormalized;
    if (origin == null) {
      return (_effectiveValue - widget.min).abs() <=
          LayoutConstants.fineFloatComparisonEpsilon;
    }
    return (_normalized - origin).abs() <=
        LayoutConstants.fineFloatComparisonEpsilon;
  }

  Color get _effectiveAccentColor => (!_isDragging && _isAtDefaultOrigin)
      ? FilmicColors.silverHalidePrimary
      : widget.accentColor;

  void _publishScrubState({double? nextValue}) {
    if (!_isDragging) {
      return;
    }
    final effectiveVal = (nextValue ?? _effectiveValue).clamp(
      widget.min,
      widget.max,
    );
    final norm = _normalizeValue(effectiveVal);
    activeDialScrubNotifier.value = ActiveDialScrubState(
      label: widget.label,
      formatted: _formatEffectiveValue(effectiveVal),
      normalized: norm,
      originNormalized: _originNormalized,
      accentColor: widget.accentColor,
      valueColor: widget.valueColor,
      showAlignmentGrid: widget.showsAlignmentGridOnScrub,
      precisionScale: _precisionScale,
    );
  }

  @override
  void didUpdateWidget(covariant TactileDialRow oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_isDragging) {
      _dragValue = null;
    } else if (oldWidget.formatted != widget.formatted && _dragValue == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _isDragging) {
          _publishScrubState();
        }
      });
    }
  }

  @override
  void dispose() {
    _endWheelScrubSession(fromDispose: true);
    _readoutFocusNode?.removeListener(_handleReadoutFocusChanged);
    _readoutFocusNode?.dispose();
    _readoutController?.dispose();
    if (_isDragging && activeDialScrubNotifier.value?.label == widget.label) {
      final clearLabel = widget.label;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (activeDialScrubNotifier.value?.label == clearLabel) {
          activeDialScrubNotifier.value = null;
        }
      });
    }
    super.dispose();
  }

  Timer? _wheelScrubTimer;
  int? _wheelScrubSessionId;

  void _beginOrExtendWheelScrubSession() {
    if (!_isDragging && _wheelScrubSessionId == null) {
      activeDialScrubSessionId += 1;
      final sessionId = activeDialScrubSessionId;
      _wheelScrubSessionId = sessionId;
      currentDialScrubSessionId = sessionId;
      wheelScrubEditCountNotifier.value += 1;
    }
    _wheelScrubTimer?.cancel();
    _wheelScrubTimer = Timer(_wheelScrubIdleTimeout, _endWheelScrubSession);
  }

  void _endWheelScrubSession({bool fromDispose = false}) {
    _wheelScrubTimer?.cancel();
    _wheelScrubTimer = null;
    final ownedId = _wheelScrubSessionId;
    if (ownedId == null) {
      return;
    }
    _wheelScrubSessionId = null;
    if (currentDialScrubSessionId == ownedId) {
      currentDialScrubSessionId = null;
    }
    void releaseCount() {
      final cur = wheelScrubEditCountNotifier.value;
      if (cur > 0) {
        wheelScrubEditCountNotifier.value = cur - 1;
      }
    }

    final phase = SchedulerBinding.instance.schedulerPhase;
    if (fromDispose ||
        phase == SchedulerPhase.persistentCallbacks ||
        phase == SchedulerPhase.midFrameMicrotasks) {
      WidgetsBinding.instance.addPostFrameCallback((_) => releaseCount());
      return;
    }
    releaseCount();
  }

  void _handleReadoutFocusChanged() {
    if (!mounted || !_isEditingValue) {
      return;
    }
    if (!(_readoutFocusNode?.hasFocus ?? false)) {
      if (_isCancellingEdit) {
        _isCancellingEdit = false;
        setState(() => _isEditingValue = false);
      } else {
        _commitEditingReadout();
      }
    }
  }

  void _beginEditingReadout({
    required double seedValue,
    required String seedFormatted,
  }) {
    _endWheelScrubSession();
    final clampedSeed = seedValue.clamp(widget.min, widget.max);
    if ((clampedSeed - widget.value).abs() >
        LayoutConstants.fineFloatComparisonEpsilon) {
      widget.onChanged(clampedSeed);
    }
    final seedText = DialReadoutInputParser.formatEditableSeed(
      value: clampedSeed,
      formatted: seedFormatted,
      min: widget.min,
      max: widget.max,
      step: widget.step,
    );
    final controller = _readoutController ??= TextEditingController();
    controller.value = TextEditingValue(
      text: seedText,
      selection: TextSelection(baseOffset: 0, extentOffset: seedText.length),
    );
    final focusNode = _readoutFocusNode ??=
        (FocusNode()..addListener(_handleReadoutFocusChanged));
    _isCancellingEdit = false;
    setState(() {
      _isEditingValue = true;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_isEditingValue) {
        return;
      }
      focusNode.requestFocus();
      controller.selection = TextSelection(
        baseOffset: 0,
        extentOffset: controller.text.length,
      );
    });
  }

  void _commitEditingReadout() {
    if (!_isEditingValue) {
      return;
    }
    final rawText = _readoutController?.text ?? '';
    final parsed = DialReadoutInputParser.parseUserInput(
      rawText,
      formatted: widget.formatted,
      min: widget.min,
      max: widget.max,
    );
    setState(() => _isEditingValue = false);
    if (parsed != null &&
        (parsed - widget.value).abs() >
            LayoutConstants.fineFloatComparisonEpsilon) {
      activeDialScrubSessionId += 1;
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
      _emitClamped(parsed);
    }
  }

  void _cancelEditingReadout() {
    if (!_isEditingValue) {
      return;
    }
    _isCancellingEdit = true;
    _readoutFocusNode?.unfocus();
    setState(() => _isEditingValue = false);
  }

  void _stepEditingReadout(int direction, {required bool fine}) {
    final currentText = _readoutController?.text ?? '';
    final baseValue = DialReadoutInputParser.parseUserInput(
          currentText,
          formatted: widget.formatted,
          min: widget.min,
          max: widget.max,
        ) ??
        _effectiveValue;
    final stepDelta = _effectiveStep *
        (fine ? LayoutConstants.tactileDialMouseWheelFineStepScale : 1.0);
    final nextVal =
        (baseValue + direction * stepDelta).clamp(widget.min, widget.max);
    activeDialScrubSessionId += 1;
    unawaited(FilmicHapticService.instance.trigger(widget.hapticPattern));
    _emitClamped(nextVal);
    final nextSeed = DialReadoutInputParser.formatEditableSeed(
      value: nextVal,
      formatted: _formatEffectiveValue(nextVal, forceDynamic: true),
      min: widget.min,
      max: widget.max,
      step: widget.step,
    );
    final controller = _readoutController;
    if (controller != null) {
      controller.value = TextEditingValue(
        text: nextSeed,
        selection: TextSelection(baseOffset: 0, extentOffset: nextSeed.length),
      );
    }
  }

  void _handleReadoutTapUp(TapUpDetails details) {
    final nowStamp = _latestReadoutUpTimeStamp;
    final prevStamp = _prevReadoutTapTimeStamp;
    final prevPos = _prevReadoutTapLocalPos;
    final isDoubleTap = nowStamp != null &&
        prevStamp != null &&
        prevPos != null &&
        (nowStamp - prevStamp) >= Duration.zero &&
        (nowStamp - prevStamp) <= kDoubleTapTimeout &&
        (details.localPosition - prevPos).distance <= kDoubleTapSlop;
    if (isDoubleTap) {
      final originalValue = _preFirstReadoutTapValue ?? _effectiveValue;
      final originalFormatted =
          _preFirstReadoutTapFormatted ?? _effectiveFormatted;
      _prevReadoutTapTimeStamp = null;
      _prevReadoutTapLocalPos = null;
      _preFirstReadoutTapValue = null;
      _preFirstReadoutTapFormatted = null;
      _beginEditingReadout(
        seedValue: originalValue,
        seedFormatted: originalFormatted,
      );
      return;
    }
    _prevReadoutTapTimeStamp = nowStamp;
    _prevReadoutTapLocalPos = details.localPosition;
    _preFirstReadoutTapValue = _effectiveValue;
    _preFirstReadoutTapFormatted = _effectiveFormatted;
    final fine = HardwareKeyboard.instance.isShiftPressed;
    if (details.localPosition.dx <
        LayoutConstants.tactileDialReadoutWidth * 0.5) {
      _stepBy(-1, fine: fine);
    } else {
      _stepBy(1, fine: fine);
    }
  }

  void _startScrubbing() {
    _endWheelScrubSession();
    if (!_isDragging) {
      activeDialScrubSessionId += 1;
      currentDialScrubSessionId = activeDialScrubSessionId;
      _originHoldNorm = 0.0;
      _precisionScale = 1.0;
      setState(() {
        _isDragging = true;
        _dragValue = widget.value.clamp(widget.min, widget.max);
      });
    }
    _publishScrubState();
  }

  void _endScrubbing() {
    _auxPointerDownGlobalY = null;
    _auxLatestGlobalY = null;
    if (_isDragging) {
      currentDialScrubSessionId = null;
      setState(() {
        _isDragging = false;
        _dragValue = null;
        _precisionScale = 1.0;
      });
    }
    if (activeDialScrubNotifier.value?.label == widget.label) {
      activeDialScrubNotifier.value = null;
    }
  }

  void _emitClamped(double next) {
    final clamped = next.clamp(widget.min, widget.max);
    if (_isDragging) {
      setState(() {
        _dragValue = clamped;
      });
      _publishScrubState(nextValue: clamped);
    }
    widget.onChanged(clamped);
  }

  void _stepBy(int direction, {bool fine = false}) {
    final stepDelta = _effectiveStep *
        (fine ? LayoutConstants.tactileDialMouseWheelFineStepScale : 1.0);
    unawaited(FilmicHapticService.instance.trigger(widget.hapticPattern));
    _emitClamped(_effectiveValue + direction * stepDelta);
  }

  void _stepByWheel(int direction, {bool fine = false}) {
    _beginOrExtendWheelScrubSession();
    _stepBy(direction, fine: fine);
  }

  void _resetIfPossible() {
    _endWheelScrubSession();
    final target = widget.defaultValue ??
        (widget.min < 0.0 && widget.max > 0.0 ? 0.0 : null);
    if (target != null &&
        (_effectiveValue - target).abs() >
            LayoutConstants.fineFloatComparisonEpsilon) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
      _emitClamped(target);
    }
  }

  void _applyDeltaNormalized(double deltaNorm) {
    final currentVal = _effectiveValue;
    final currentNorm = _normalizeValue(currentVal);
    final origin = _originNormalized;
    var targetNorm = currentNorm + deltaNorm;
    if (origin != null) {
      final detent = FilmicDialPhysics.applyOriginDetent(
        currentNorm: currentNorm,
        deltaNorm: deltaNorm,
        originNorm: origin,
        holdNorm: _originHoldNorm,
      );
      _originHoldNorm = detent.holdNorm;
      if (detent.nextNorm == currentNorm) {
        return;
      }
      targetNorm = detent.nextNorm;
    }
    final nextVal =
        (widget.min + targetNorm * _span).clamp(widget.min, widget.max);
    final nextNorm = _normalizeValue(nextVal);
    final currentStep = (currentNorm * _defaultStepDivisor).round();
    final nextStep = (nextNorm * _defaultStepDivisor).round();
    if (nextStep != currentStep) {
      unawaited(FilmicHapticService.instance.trigger(widget.hapticPattern));
    }
    _emitClamped(nextVal);
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final availableWidth =
            constraints.maxWidth.isFinite && constraints.maxWidth > 0.0
                ? constraints.maxWidth
                : MediaQuery.sizeOf(context).width;
        final double effectiveLabelWidth;
        if (availableWidth < AppConstants.compactDialRowBreakpoint320) {
          effectiveLabelWidth =
              widget.labelWidth < AppConstants.compactDialLabelWidth320
                  ? widget.labelWidth
                  : AppConstants.compactDialLabelWidth320;
        } else if (availableWidth < _regularLabelRowWidthThreshold) {
          final minCompactWidth =
              widget.labelWidth < AppConstants.compactDialLabelWidth360
                  ? widget.labelWidth
                  : AppConstants.compactDialLabelWidth360;
          effectiveLabelWidth = (widget.labelWidth * _compactLabelScale)
              .clamp(minCompactWidth, widget.labelWidth);
        } else {
          effectiveLabelWidth =
              widget.labelWidth >= LayoutConstants.tactileDialLabelWidth
                  ? widget.labelWidth + _regularLabelWidthBoost
                  : widget.labelWidth;
        }

        final scrubDimEnabled = FilmLabScrubDimScope.isEnabled(context);
        final rowContent = MouseRegion(
          cursor: SystemMouseCursors.resizeLeftRight,
          child: ConstrainedBox(
            key: widget.dialKey,
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: DecoratedBox(
              decoration: (_isDragging && scrubDimEnabled)
                  ? BoxDecoration(
                      color: FilmicColors.obsidianChassis.withValues(
                        alpha: LayoutConstants.filmLabActiveScrubRowScrimAlpha,
                      ),
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusSmall),
                    )
                  : const BoxDecoration(),
              child: Row(
                children: <Widget>[
                  _buildLabel(effectiveLabelWidth),
                  const SizedBox(width: LayoutConstants.space8),
                  Expanded(
                    child: _buildVernierTrack(),
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  _buildReadout(),
                ],
              ),
            ),
          ),
        );
        if (!scrubDimEnabled) {
          return rowContent;
        }
        return ValueListenableBuilder<bool>(
          valueListenable: isDialScrubbingNotifier,
          builder: (context, isAnyScrubbing, child) {
            // Keep the actively dragged slider at 1.0 full visibility; gently
            // dim only inactive sibling rows on overlapping phone sheets.
            final targetOpacity = (_isDragging || !isAnyScrubbing)
                ? 1.0
                : LayoutConstants.filmLabScrubDimmedOpacity;
            if (targetOpacity >= 0.999) {
              return child!;
            }
            return Opacity(
              opacity: targetOpacity,
              child: child,
            );
          },
          child: rowContent,
        );
      },
    );
  }

  Widget _buildLabel(double effectiveLabelWidth) {
    return Listener(
      onPointerDown: (event) {
        _auxPointerDownGlobalY = event.position.dy;
        _auxLatestGlobalY = event.position.dy;
      },
      onPointerMove: (event) {
        _auxLatestGlobalY = event.position.dy;
        if (_isDragging) {
          _updatePrecisionScale(_resolveAuxPrecisionScale(event.position));
        }
      },
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        dragStartBehavior: DragStartBehavior.start,
        onDoubleTap: _resetIfPossible,
        onHorizontalDragStart: (details) {
          _auxPointerDownGlobalY ??= details.globalPosition.dy;
          _startScrubbing();
        },
        onHorizontalDragUpdate: (details) {
          final scale = _resolveAuxPrecisionScale(details.globalPosition);
          _updatePrecisionScale(scale);
          _applyDeltaNormalized(
            (details.delta.dx * scale) /
                LayoutConstants.tactileDialMinDragSpanPx,
          );
        },
        onHorizontalDragEnd: (_) => _endScrubbing(),
        onHorizontalDragCancel: _endScrubbing,
        child: Container(
          width: effectiveLabelWidth,
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          alignment: Alignment.centerLeft,
          child: Row(
            children: <Widget>[
              DialParameterVectorIcon(
                label: widget.label,
                kind: widget.iconKind,
                size: _labelIconSize,
                color: _isDragging
                    ? widget.accentColor
                    : FilmicColors.seleniumSecondary.withValues(
                        alpha: _labelInactiveIconAlpha,
                      ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              Expanded(
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    alignment: Alignment.centerLeft,
                    child: Text(
                      widget.label,
                      semanticsLabel: widget.semanticsLabel,
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: _isDragging
                            ? FilmicColors.silverHalidePrimary
                            : FilmicColors.seleniumSecondary,
                        fontWeight:
                            _isDragging ? FontWeight.w600 : FontWeight.w400,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildVernierTrack() {
    return VernierTrackControl(
      normalized: _normalized,
      originNormalized: _originNormalized,
      accentColor: _effectiveAccentColor,
      isDragging: _isDragging,
      precisionScale: _precisionScale,
      onPrecisionScaleChanged: _updatePrecisionScale,
      onScrubStart: _startScrubbing,
      onScrubEnd: _endScrubbing,
      onNormalizedChanged: (norm) {
        final currentStep = (_normalized * _defaultStepDivisor).round();
        final nextStep = (norm * _defaultStepDivisor).round();
        if (nextStep != currentStep) {
          unawaited(
            FilmicHapticService.instance.trigger(widget.hapticPattern),
          );
        }
        _emitClamped(widget.min + norm.clamp(0.0, 1.0) * _span);
      },
      onDeltaNormalized: _applyDeltaNormalized,
      onStep: _stepByWheel,
      onDoubleTap: _resetIfPossible,
    );
  }

  Widget _buildReadout() {
    if (_isEditingValue) {
      return Focus(
        onKeyEvent: (_, event) {
          if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
            return KeyEventResult.ignored;
          }
          if (event.logicalKey == LogicalKeyboardKey.escape) {
            _cancelEditingReadout();
            return KeyEventResult.handled;
          }
          if (event.logicalKey == LogicalKeyboardKey.arrowUp) {
            _stepEditingReadout(
              1,
              fine: HardwareKeyboard.instance.isShiftPressed,
            );
            return KeyEventResult.handled;
          }
          if (event.logicalKey == LogicalKeyboardKey.arrowDown) {
            _stepEditingReadout(
              -1,
              fine: HardwareKeyboard.instance.isShiftPressed,
            );
            return KeyEventResult.handled;
          }
          return KeyEventResult.ignored;
        },
        child: Container(
          width: LayoutConstants.tactileDialReadoutWidth,
          height: LayoutConstants.minTouchTargetSize,
          alignment: Alignment.centerRight,
          child: DecoratedBox(
            decoration: const BoxDecoration(
              border: Border(
                bottom: BorderSide(
                  color: FilmicColors.brassDialAccent,
                  width: LayoutConstants.tactileDialReadoutUnderlineThickness,
                ),
              ),
            ),
            child: TextField(
              key: FilmicFilmLabKeys.dialReadoutTextField(widget.label),
              controller: _readoutController,
              focusNode: _readoutFocusNode,
              autofocus: true,
              textAlign: TextAlign.right,
              maxLines: 1,
              cursorColor: FilmicColors.brassDialAccent,
              cursorWidth: LayoutConstants.tactileDialReadoutUnderlineThickness,
              keyboardType: TextInputType.numberWithOptions(
                signed: widget.min < 0.0,
                decimal: true,
              ),
              textInputAction: TextInputAction.done,
              style: FilmicTheme.dialValueReadoutStyle.copyWith(
                fontSize: LayoutConstants.fontCaption,
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
              ),
              decoration: const InputDecoration(
                isDense: true,
                border: InputBorder.none,
                contentPadding: EdgeInsets.symmetric(
                  vertical: LayoutConstants.space2,
                ),
              ),
              onSubmitted: (_) => _commitEditingReadout(),
              onTapOutside: (_) => _commitEditingReadout(),
            ),
          ),
        ),
      );
    }

    return MouseRegion(
      cursor: _isDragging
          ? SystemMouseCursors.resizeLeftRight
          : SystemMouseCursors.text,
      onEnter: (_) {
        if (!_isReadoutHovered) {
          setState(() => _isReadoutHovered = true);
        }
      },
      onExit: (_) {
        if (_isReadoutHovered) {
          setState(() => _isReadoutHovered = false);
        }
      },
      child: Listener(
        onPointerDown: (event) {
          _auxPointerDownGlobalY = event.position.dy;
          _auxLatestGlobalY = event.position.dy;
        },
        onPointerMove: (event) {
          _auxLatestGlobalY = event.position.dy;
          if (_isDragging) {
            _updatePrecisionScale(_resolveAuxPrecisionScale(event.position));
          }
        },
        onPointerUp: (event) {
          _latestReadoutUpTimeStamp = event.timeStamp;
        },
        onPointerSignal: (event) {
          if (event is PointerScrollEvent && event.scrollDelta.dy != 0.0) {
            GestureBinding.instance.pointerSignalResolver.register(
              event,
              (resolved) {
                if (!mounted || resolved is! PointerScrollEvent) {
                  return;
                }
                final fine = HardwareKeyboard.instance.isShiftPressed;
                if (resolved.scrollDelta.dy < 0.0) {
                  _stepByWheel(1, fine: fine);
                } else if (resolved.scrollDelta.dy > 0.0) {
                  _stepByWheel(-1, fine: fine);
                }
              },
            );
          }
        },
        child: GestureDetector(
          key: FilmicFilmLabKeys.dialReadoutTapTarget(widget.label),
          behavior: HitTestBehavior.opaque,
          dragStartBehavior: DragStartBehavior.start,
          onTapUp: _handleReadoutTapUp,
          onHorizontalDragStart: (details) {
            _prevReadoutTapTimeStamp = null;
            _prevReadoutTapLocalPos = null;
            _preFirstReadoutTapValue = null;
            _preFirstReadoutTapFormatted = null;
            _auxPointerDownGlobalY ??= details.globalPosition.dy;
            _startScrubbing();
          },
          onHorizontalDragUpdate: (details) {
            final scale = _resolveAuxPrecisionScale(details.globalPosition);
            _updatePrecisionScale(scale);
            _applyDeltaNormalized(
              (details.delta.dx * scale) /
                  LayoutConstants.tactileDialMinDragSpanPx,
            );
          },
          onHorizontalDragEnd: (_) => _endScrubbing(),
          onHorizontalDragCancel: _endScrubbing,
          child: Container(
            width: LayoutConstants.tactileDialReadoutWidth,
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            alignment: Alignment.centerRight,
            child: DecoratedBox(
              decoration: BoxDecoration(
                border: Border(
                  bottom: BorderSide(
                    color: _isReadoutHovered
                        ? FilmicColors.silverHalidePrimary.withValues(
                            alpha: LayoutConstants
                                .tactileDialReadoutHoverUnderlineAlpha,
                          )
                        : Colors.transparent,
                    width: LayoutConstants.hairlineThickness,
                  ),
                ),
              ),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerRight,
                child: Text(
                  _effectiveFormatted,
                  maxLines: 1,
                  softWrap: false,
                  textAlign: TextAlign.right,
                  style: FilmicTheme.dialValueReadoutStyle.copyWith(
                    fontSize: LayoutConstants.fontCaption,
                    color: _isReadoutHovered
                        ? FilmicColors.silverHalidePrimary
                        : widget.valueColor,
                    fontWeight: _isDragging ? FontWeight.w700 : FontWeight.w600,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
