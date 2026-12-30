part of 'focus_exposure_hud_overlay.dart';

/// Outer rotation-aware vertical brightness swipe wrapper for viewfinder areas
/// outside the active image frame (letterbox mattes, rangefinder top plate, and
/// over-frame chrome margins).
///
/// Touches inside [FocusExposureHudOverlay] enter the gesture arena before this
/// ancestor and win automatically, while touches on taps/buttons inside the
/// outer canvas resolve normally unless dragged past gesture slop.
class ViewfinderBrightnessSwipeRegion extends StatefulWidget {
  const ViewfinderBrightnessSwipeRegion({
    super.key = FilmicViewfinderKeys.viewfinderOuterBrightnessSwipeRegion,
    required this.child,
    this.onDragEvThirdStops,
    this.counterRotationTurns = 0.0,
    this.exposureBiasEv = 0.0,
  });

  final Widget child;
  final ValueChanged<int>? onDragEvThirdStops;

  /// Current exposure bias, used to rest the swipe on `0 EV`.
  final double exposureBiasEv;
  final double counterRotationTurns;

  @override
  State<ViewfinderBrightnessSwipeRegion> createState() =>
      _ViewfinderBrightnessSwipeRegionState();
}

class _ViewfinderBrightnessSwipeRegionState
    extends State<ViewfinderBrightnessSwipeRegion> {
  static const double _pinchScaleStartSlop = 0.03;
  static const double _horizontalAxisDominanceFactor = 1.2;
  static const double _axisLockSlopPx = 14.0;
  static const int _maxTrackedPointers = 32;

  int _activePointerCount = 0;
  bool _gestureHadMultiTouch = false;
  double _dragAccumulatedDx = 0.0;
  double _dragTotalDy = 0.0;
  double _dragAccumulatedDy = 0.0;
  Axis? _dragAxis;
  int _dragEvThirdStops = 0;

  @override
  void didUpdateWidget(covariant ViewfinderBrightnessSwipeRegion oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.exposureBiasEv != widget.exposureBiasEv) {
      _dragEvThirdStops = evBiasToThirdStops(widget.exposureBiasEv);
    }
  }

  void _handleScaleUpdate(ScaleUpdateDetails details) {
    final onDragEv = widget.onDragEvThirdStops;
    if (onDragEv == null) {
      return;
    }
    if (details.pointerCount >= 2 ||
        _activePointerCount >= 2 ||
        (details.scale - 1.0).abs() > _pinchScaleStartSlop) {
      _gestureHadMultiTouch = true;
      _dragAccumulatedDy = 0.0;
      return;
    }
    if (_gestureHadMultiTouch) {
      return;
    }
    final uprightDelta = rotateScreenDeltaToUpright(
      details.focalPointDelta,
      widget.counterRotationTurns,
    );
    _dragAccumulatedDx += uprightDelta.dx;
    _dragTotalDy += uprightDelta.dy;
    _dragAccumulatedDy -= uprightDelta.dy;

    if (_dragAxis == null &&
        (_dragAccumulatedDx.abs() > _axisLockSlopPx ||
            _dragTotalDy.abs() > _axisLockSlopPx)) {
      if (_dragAccumulatedDx.abs() >
          _dragTotalDy.abs() * _horizontalAxisDominanceFactor) {
        _dragAxis = Axis.horizontal;
        _dragAccumulatedDy = 0.0;
      } else {
        _dragAxis = Axis.vertical;
      }
    }
    if (_dragAxis != Axis.vertical) {
      return;
    }
    final resolved = resolveEvDragThirdStops(
      accumulatedPx: _dragAccumulatedDy,
      currentThirdStops: _dragEvThirdStops,
    );
    _dragAccumulatedDy = resolved.remainderPx;
    if (resolved.thirdStops != 0) {
      _dragEvThirdStops += resolved.thirdStops;
      onDragEv(resolved.thirdStops);
    }
  }

  @override
  Widget build(BuildContext context) {
    if (widget.onDragEvThirdStops == null) {
      return widget.child;
    }
    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (_) {
        _activePointerCount += 1;
        _gestureHadMultiTouch = _activePointerCount >= 2;
      },
      onPointerUp: (_) {
        _activePointerCount = (_activePointerCount - 1).clamp(
          0,
          _maxTrackedPointers,
        );
        if (_activePointerCount == 0) {
          _gestureHadMultiTouch = false;
        }
      },
      onPointerCancel: (_) {
        _activePointerCount = (_activePointerCount - 1).clamp(
          0,
          _maxTrackedPointers,
        );
        if (_activePointerCount == 0) {
          _gestureHadMultiTouch = false;
        }
      },
      child: GestureDetector(
        behavior: HitTestBehavior.translucent,
        onScaleStart: (details) {
          _dragAccumulatedDx = 0.0;
          _dragTotalDy = 0.0;
          _dragAccumulatedDy = 0.0;
          _dragAxis = null;
          _dragEvThirdStops = evBiasToThirdStops(widget.exposureBiasEv);
          if (details.pointerCount >= 2 || _activePointerCount >= 2) {
            _gestureHadMultiTouch = true;
          }
        },
        onScaleUpdate: _handleScaleUpdate,
        child: widget.child,
      ),
    );
  }
}
