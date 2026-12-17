import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';

/// Minimum focal-length difference in millimeters treated as a distinct lens target.
const double _focalEpsilonMm = 1e-3;

/// Minimum 35mm-equivalent sensor focal-length difference in millimeters
/// treated as a physical camera boundary.
const double _sensorEquivEpsilonMm = 0.5;

/// Minimum valid 35mm-equivalent focal length in millimeters.
const double _minValidFocalMm = 0.1;

double _clampCropScale(double scale) => scale.clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxViewfinderCropScale,
    );

/// Evaluates the instantaneous viewfinder crop scale at normalized eased
/// animation progress [u] (`0.0..=1.0`) when transitioning from
/// ([startFocalMm], [startSensorEquivalentFocalMm], [startCropFactor]) to
/// ([endFocalMm], [endSensorEquivalentFocalMm], [endCropFactor]).
///
/// Guarantees monotonic optical + digital magnification across multi-lens
/// boundaries:
/// - **Zooming IN across physical lenses** (`endFocalMm > startFocalMm` and
///   `endSensorEquivalentFocalMm > startSensorEquivalentFocalMm`): zooms IN on
///   the outer (wider) lens first (`F(u) / startSensorEquivalentFocalMm`) up to
///   the inner lens's native focal length `endSensorEquivalentFocalMm`, then
///   hands off at `1.0x` on the inner lens (`F(u) / endSensorEquivalentFocalMm`)
///   without ever zooming out of the outer lens.
/// - **Zooming OUT across physical lenses** (`endFocalMm < startFocalMm` and
///   `endSensorEquivalentFocalMm < startSensorEquivalentFocalMm`): zooms OUT on
///   the inner lens to `1.0x` while `F(u) > startSensorEquivalentFocalMm`, then
///   hands off to the outer lens at
///   `startSensorEquivalentFocalMm / endSensorEquivalentFocalMm` and zooms OUT
///   smoothly to `endCropFactor` (`F(u) / endSensorEquivalentFocalMm`).
double evaluateSmoothLensCropScale({
  required double startFocalMm,
  required double endFocalMm,
  required double startSensorEquivalentFocalMm,
  required double endSensorEquivalentFocalMm,
  required double startCropFactor,
  required double endCropFactor,
  required double u,
  FramingViewMode framingViewMode = FramingViewMode.cropView,
}) {
  if (framingViewMode != FramingViewMode.cropView) {
    return LayoutConstants.unscaledCropFactor;
  }
  final clampedU = u.clamp(0.0, 1.0);
  final safeStartCrop = _clampCropScale(startCropFactor);
  final safeEndCrop = _clampCropScale(endCropFactor);

  if ((endFocalMm - startFocalMm).abs() <= _focalEpsilonMm) {
    if ((endSensorEquivalentFocalMm - startSensorEquivalentFocalMm).abs() >
        _sensorEquivEpsilonMm) {
      return safeEndCrop;
    }
    return _clampCropScale(
      safeStartCrop + (safeEndCrop - safeStartCrop) * clampedU,
    );
  }

  final fU = startFocalMm + (endFocalMm - startFocalMm) * clampedU;
  final e0 = startSensorEquivalentFocalMm > _minValidFocalMm
      ? startSensorEquivalentFocalMm
      : (startFocalMm / safeStartCrop);
  final e1 = endSensorEquivalentFocalMm > _minValidFocalMm
      ? endSensorEquivalentFocalMm
      : (endFocalMm / safeEndCrop);

  if ((e1 - e0).abs() <= _sensorEquivEpsilonMm) {
    return _clampCropScale(fU / e1);
  }

  if (endFocalMm > startFocalMm && e1 > e0) {
    final onOuterLens = fU < e1 - _focalEpsilonMm ||
        (endFocalMm <= e1 + _focalEpsilonMm && clampedU < 1.0);
    final activeSensorFocalMm = onOuterLens ? e0 : e1;
    return _clampCropScale(fU / activeSensorFocalMm);
  }

  if (endFocalMm < startFocalMm && e1 < e0) {
    final onInnerLens = fU > e0 + _focalEpsilonMm;
    final activeSensorFocalMm = onInnerLens ? e0 : e1;
    return _clampCropScale(fU / activeSensorFocalMm);
  }

  return _clampCropScale(fU / e1);
}

/// Stateful zoom transform that animates 35mm-equivalent focal length $F(t)$
/// monotonically and coordinates multi-lens optical handoffs so switching
/// lenses never zooms out to zoom in (or zooms in to zoom out).
class SmoothLensCropTransform extends StatefulWidget {
  const SmoothLensCropTransform({
    super.key,
    required this.targetFocalMm,
    required this.targetCropFactor,
    this.frameCropFactor = LayoutConstants.unscaledCropFactor,
    this.streamingSensorEquivalentFocalMm,
    this.framingViewMode = FramingViewMode.cropView,
    this.duration = const Duration(
      milliseconds: LayoutConstants.lensCropTransitionDurationMs,
    ),
    this.curve = Curves.easeOutCubic,
    required this.child,
  });

  final double targetFocalMm;
  final double targetCropFactor;
  final double frameCropFactor;
  final double? streamingSensorEquivalentFocalMm;
  final FramingViewMode framingViewMode;
  final Duration duration;
  final Curve curve;
  final Widget child;

  @override
  State<SmoothLensCropTransform> createState() =>
      _SmoothLensCropTransformState();
}

class _SmoothLensCropTransformState extends State<SmoothLensCropTransform>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller;
  late double _startFocalMm;
  late double _endFocalMm;
  late double _startSensorEquivMm;
  late double _endSensorEquivMm;
  late double _startCropFactor;
  late double _endCropFactor;

  double _resolvedTargetCrop(SmoothLensCropTransform w) =>
      w.framingViewMode == FramingViewMode.cropView
          ? _clampCropScale(w.targetCropFactor)
          : LayoutConstants.unscaledCropFactor;

  double _resolvedTargetFocalMm(SmoothLensCropTransform w) =>
      w.targetFocalMm > _minValidFocalMm
          ? w.targetFocalMm
          : LayoutConstants.defaultEquivFocalLengthMm.toDouble();

  double _resolvedSensorEquivMm(SmoothLensCropTransform w) {
    final explicit = w.streamingSensorEquivalentFocalMm;
    if (explicit != null && explicit > _minValidFocalMm) {
      return explicit;
    }
    final focal = _resolvedTargetFocalMm(w);
    final crop = _resolvedTargetCrop(w);
    return focal / crop;
  }

  double get _easedProgress => widget.curve.transform(_controller.value);

  double get _currentFocalMm =>
      _startFocalMm + (_endFocalMm - _startFocalMm) * _easedProgress;

  double get _currentScale => evaluateSmoothLensCropScale(
        startFocalMm: _startFocalMm,
        endFocalMm: _endFocalMm,
        startSensorEquivalentFocalMm: _startSensorEquivMm,
        endSensorEquivalentFocalMm: _endSensorEquivMm,
        startCropFactor: _startCropFactor,
        endCropFactor: _endCropFactor,
        u: _easedProgress,
        framingViewMode: widget.framingViewMode,
      );

  @override
  void initState() {
    super.initState();
    _startFocalMm = _resolvedTargetFocalMm(widget);
    _endFocalMm = _startFocalMm;
    _startCropFactor = _resolvedTargetCrop(widget);
    _endCropFactor = _startCropFactor;
    _startSensorEquivMm = _resolvedSensorEquivMm(widget);
    _endSensorEquivMm = _startSensorEquivMm;
    _controller = AnimationController(
      vsync: this,
      duration: widget.duration,
      value: 1.0,
    );
  }

  @override
  void didUpdateWidget(covariant SmoothLensCropTransform oldWidget) {
    super.didUpdateWidget(oldWidget);
    _controller.duration = widget.duration;
    final nextFocalMm = _resolvedTargetFocalMm(widget);
    final nextCrop = _resolvedTargetCrop(widget);
    final nextSensorEquivMm = _resolvedSensorEquivMm(widget);

    final focalChanged = (nextFocalMm - _endFocalMm).abs() > _focalEpsilonMm;
    final sensorChanged =
        (nextSensorEquivMm - _endSensorEquivMm).abs() > _sensorEquivEpsilonMm;
    final cropChanged = (nextCrop - _endCropFactor).abs() >
        LayoutConstants.floatComparisonEpsilon;
    final modeChanged = widget.framingViewMode != oldWidget.framingViewMode;

    if (!focalChanged && !sensorChanged && !cropChanged && !modeChanged) {
      return;
    }

    if (widget.duration == Duration.zero) {
      _startFocalMm = nextFocalMm;
      _endFocalMm = nextFocalMm;
      _startSensorEquivMm = nextSensorEquivMm;
      _endSensorEquivMm = nextSensorEquivMm;
      _startCropFactor = nextCrop;
      _endCropFactor = nextCrop;
      _controller.value = 1.0;
      return;
    }

    // Asynchronous hardware camera handoff for the same target focal length:
    // rebase the sensor denominator without starting a reverse zoom tween.
    if (!focalChanged && sensorChanged) {
      final prevSensorEquivMm = _endSensorEquivMm;
      if (nextSensorEquivMm > prevSensorEquivMm) {
        // Inner (longer) camera just became active: snap denominator to
        // nextSensorEquivMm and clamp any remaining focal interpolation >= nextSensorEquivMm.
        _startFocalMm = math.max(_currentFocalMm, nextSensorEquivMm);
        _endFocalMm = nextFocalMm;
        _startSensorEquivMm = nextSensorEquivMm;
        _endSensorEquivMm = nextSensorEquivMm;
        _startCropFactor = _clampCropScale(_startFocalMm / nextSensorEquivMm);
        _endCropFactor = nextCrop;
        if ((_endFocalMm - _startFocalMm).abs() <= _focalEpsilonMm) {
          _controller.value = 1.0;
        }
        return;
      } else {
        // Outer (wider) camera just became active during a zoom-out:
        // start at the handoff focal length (prevSensorEquivMm) on the outer
        // sensor and smoothly zoom OUT to nextFocalMm.
        final handoffFocalMm = math.max(_currentFocalMm, prevSensorEquivMm);
        _startFocalMm = handoffFocalMm;
        _endFocalMm = nextFocalMm;
        _startSensorEquivMm = nextSensorEquivMm;
        _endSensorEquivMm = nextSensorEquivMm;
        _startCropFactor = _clampCropScale(handoffFocalMm / nextSensorEquivMm);
        _endCropFactor = nextCrop;
        _controller.forward(from: 0.0);
        return;
      }
    }

    final currentScaleNow = _currentScale;
    final currentFocalNow = _currentFocalMm;
    final currentSensorNow = _controller.isAnimating
        ? ((currentFocalNow / currentScaleNow)
            .clamp(_minValidFocalMm, double.infinity))
        : _endSensorEquivMm;

    _startFocalMm = currentFocalNow;
    _endFocalMm = nextFocalMm;
    _startSensorEquivMm = currentSensorNow;
    _endSensorEquivMm = nextSensorEquivMm;
    _startCropFactor = currentScaleNow;
    _endCropFactor = nextCrop;
    _controller.forward(from: 0.0);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _controller,
      child: widget.child,
      builder: (context, child) {
        final rawScale = _currentScale;
        final appliedFrameCrop =
            widget.framingViewMode == FramingViewMode.cropView
                ? _clampCropScale(widget.frameCropFactor)
                : LayoutConstants.unscaledCropFactor;
        final scale = _clampCropScale(rawScale / appliedFrameCrop);
        // Always keep the Transform in the tree (even at 1.0×): swapping
        // between a bare child and a Transform-wrapped child changes the
        // element depth, remounts the image and flashes black mid-zoom.
        return Transform.scale(
          scale: scale,
          child: child,
        );
      },
    );
  }
}
