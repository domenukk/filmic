import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../services/haptic_service.dart';
import '../viewfinder/viewfinder_canvas.dart';
import 'darkroom_zoomed_edge_pull.dart';

typedef DarkroomLoupeCallback =
    void Function({required bool active, Offset normalizedPosition});

class RepaintSignalNotifier extends ChangeNotifier {
  void notify() => notifyListeners();
}

enum DarkroomUnzoomedSwipeOutcome {
  settleToZero,
  dismissDown,
  openInfoUp,
  turnNext,
  turnPrevious,
}

abstract final class DarkroomOneToOneLoupeGestureSpec {
  static const Duration doubleTapMaxInterval = Duration(milliseconds: 250);
  static const Duration singleTapMaxDownDuration = Duration(
    milliseconds: LayoutConstants.darkroomSingleTapMaxDownDurationMs,
  );
  static const Duration singleTapConfirmDelay = Duration(
    milliseconds: LayoutConstants.darkroomSingleTapConfirmDelayMs,
  );
  static const Duration loupeHoldDuration = Duration(milliseconds: 350);
  static const Duration originalHoldDuration = Duration(milliseconds: 180);
  static const Duration contentTransitionDuration = Duration(milliseconds: 240);
  static const Duration swipeSettleDuration = Duration(milliseconds: 190);
  static const Duration borderPushDecayDuration = Duration(milliseconds: 220);

  static const double doubleTapMaxDistance = 48.0;
  static const double singleTapSlop = 14.0;
  static const double rubberBandMaxDisplacement = 56.0;
  static const double rubberBandScale = 115.0;
  static const double boundaryHapticProgress = 0.30;
  static const double boundaryHapticResetFactor = 0.5;
  static const double zoomedEdgeContactEpsilon = 2.0;
  static const double zoomedEdgePushScale = 64.0;
  static const double minEdgePushActive = 0.18;
  static const double minEdgePushContact = 0.22;
  static const double edgeHapticArmThreshold = 0.45;
  static const double edgeHapticResetThreshold = 0.15;
  static const double multiTouchScaleDeltaThreshold = 0.02;
  static const double matrixClampPositionEpsilon = 0.5;
  static const double fullyOpaqueThreshold = 0.999;
  static const int maxActivePointers = 32;
  static const int _quarterTurnModulo = 4;
  static const int _quarterTurnCw90 = 1;
  static const int _quarterTurn180 = 2;
  static const int _quarterTurnCcw90 = 3;

  /// Converts a global screen-space vector (such as `Velocity.pixelsPerSecond`
  /// from Flutter's `VelocityTracker`, which tracks global pointer positions)
  /// into the local coordinate frame of a `RotatedBox(quarterTurns: ...)`.
  static Offset rotateGlobalVectorToLocal(
    Offset globalVector,
    int quarterTurns,
  ) {
    return switch (quarterTurns % _quarterTurnModulo) {
      _quarterTurnCw90 => Offset(globalVector.dy, -globalVector.dx),
      _quarterTurn180 => Offset(-globalVector.dx, -globalVector.dy),
      _quarterTurnCcw90 => Offset(-globalVector.dy, globalVector.dx),
      _ => globalVector,
    };
  }

  static (double width, double height) viewportDimensions(BoxConstraints c) => (
    c.maxWidth > 0 ? c.maxWidth : LayoutConstants.darkroomFallbackViewportWidth,
    c.maxHeight > 0
        ? c.maxHeight
        : LayoutConstants.darkroomFallbackViewportHeight,
  );

  static Offset normalizeViewportPosition(Offset local, BoxConstraints c) {
    final (w, h) = viewportDimensions(c);
    return Offset(
      (local.dx / w).clamp(0.0, 1.0),
      (local.dy / h).clamp(0.0, 1.0),
    );
  }

  /// Inverse-transforms [local] through [transformMatrix] (when zoomed/panned)
  /// before normalizing into `[0..1]` unzoomed image coordinates.
  static Offset normalizeTransformedViewportPosition(
    Offset local,
    BoxConstraints c,
    Matrix4? transformMatrix,
  ) {
    if (transformMatrix == null || transformMatrix.isIdentity()) {
      return normalizeViewportPosition(local, c);
    }
    final inverted = Matrix4.tryInvert(transformMatrix);
    final imagePoint = inverted != null
        ? MatrixUtils.transformPoint(inverted, local)
        : local;
    return normalizeViewportPosition(imagePoint, c);
  }

  static ViewfinderCanvas? _findViewfinderCanvas(Widget widget) {
    if (widget is ViewfinderCanvas) {
      return widget;
    }
    if (widget is StudioStagePositionedFrame) {
      return _findViewfinderCanvas(widget.child);
    }
    if (widget is ProxyWidget) {
      return _findViewfinderCanvas(widget.child);
    }
    if (widget is SingleChildRenderObjectWidget) {
      final child = widget.child;
      return child != null ? _findViewfinderCanvas(child) : null;
    }
    if (widget is MultiChildRenderObjectWidget) {
      for (final child in widget.children) {
        final found = _findViewfinderCanvas(child);
        if (found != null) {
          return found;
        }
      }
    }
    return null;
  }

  static StudioStagePositionedFrame? _findStageFrame(Widget widget) {
    if (widget is StudioStagePositionedFrame) {
      return widget;
    }
    if (widget is ProxyWidget) {
      return _findStageFrame(widget.child);
    }
    if (widget is SingleChildRenderObjectWidget) {
      final child = widget.child;
      return child != null ? _findStageFrame(child) : null;
    }
    return null;
  }

  static (double left, double width) resolveRenderedImageHorizontalBounds(
    BoxConstraints constraints,
    Widget child,
  ) {
    final (maxW, maxH) = viewportDimensions(constraints);
    final stageFrame = _findStageFrame(child);
    final stageRect = stageFrame != null
        ? stageFrame.resolveStageRect(constraints)
        : Rect.fromLTWH(0.0, 0.0, maxW, maxH);
    final canvas = _findViewfinderCanvas(child);
    if (canvas != null) {
      final stageConstraints = BoxConstraints.tight(stageRect.size);
      final aspect = canvas.effectiveFrameAspectRatioForConstraints(
        stageConstraints,
      );
      if (aspect > 0) {
        final imageWidth = math.min(stageRect.width, stageRect.height * aspect);
        return (
          stageRect.left + (stageRect.width - imageWidth) * 0.5,
          imageWidth > 0 ? imageWidth : stageRect.width,
        );
      }
    }
    return (stageRect.left, stageRect.width);
  }

  static Matrix4? clampZoomMatrixTranslation(Matrix4 matrix, Size viewport) {
    if (viewport.width <= 0 || viewport.height <= 0) {
      return null;
    }
    final scale = matrix.getMaxScaleOnAxis();
    final delta = scale - LayoutConstants.unscaledCropFactor;
    final (targetTx, targetTy) = scale < LayoutConstants.unscaledCropFactor
        ? (-viewport.width * delta * 0.5, -viewport.height * delta * 0.5)
        : (
            matrix.storage[12].clamp(-viewport.width * delta, 0.0),
            matrix.storage[13].clamp(-viewport.height * delta, 0.0),
          );
    if ((matrix.storage[12] - targetTx).abs() <= matrixClampPositionEpsilon &&
        (matrix.storage[13] - targetTy).abs() <= matrixClampPositionEpsilon) {
      return null;
    }
    return Matrix4.identity()
      ..translate(targetTx, targetTy)
      ..scale(scale);
  }

  static Matrix4 computeDoubleTapZoomMatrix(Offset focal, BoxConstraints c) {
    final (w, h) = viewportDimensions(c);
    const targetScale = LayoutConstants.doubleTapZoomFactor;
    final delta = targetScale - LayoutConstants.unscaledCropFactor;
    return Matrix4.identity()
      ..translate(
        (-focal.dx * delta).clamp(-w * delta, 0.0),
        (-focal.dy * delta).clamp(-h * delta, 0.0),
      )
      ..scale(targetScale);
  }

  static (bool clearPush, Matrix4? target) computeInteractionEndSettle(
    Matrix4 currentMatrix,
    Size viewport,
  ) {
    final s = currentMatrix.getMaxScaleOnAxis();
    const unscaled = LayoutConstants.unscaledCropFactor;
    if ((s - unscaled).abs() <= LayoutConstants.photoZoomDeadband) {
      return (
        true,
        currentMatrix != Matrix4.identity() ? Matrix4.identity() : null,
      );
    }
    if (s < unscaled - LayoutConstants.photoZoomDeadband) {
      final c = s.clamp(LayoutConstants.minInteractiveZoomScale, unscaled);
      final halfDelta = (unscaled - c) * 0.5;
      return (
        true,
        Matrix4.identity()
          ..translate(viewport.width * halfDelta, viewport.height * halfDelta)
          ..scale(c),
      );
    }
    return (false, null);
  }

  static double nextEdgePush(double current, bool atEdge, double inwardDelta) {
    if (atEdge && inwardDelta > 0) {
      return (current + inwardDelta / zoomedEdgePushScale).clamp(
        minEdgePushActive,
        1.0,
      );
    }
    return atEdge ? math.max(current, minEdgePushContact) : 0.0;
  }

  static Widget applyTransitionTransform(
    Widget child,
    double viewportWidth,
    double progress,
    int lastSwipeDirection,
    Offset liveOffset,
  ) {
    final entrySlideDx = lastSwipeDirection == 0
        ? 0.0
        : (-lastSwipeDirection *
                  viewportWidth *
                  LayoutConstants.darkroomTransitionSlideFraction) *
              (1.0 - progress);
    final totalDx = entrySlideDx + liveOffset.dx;
    final totalDy = liveOffset.dy;
    final dragPenalty = viewportWidth > 0
        ? ((liveOffset.dx.abs() / viewportWidth) *
                      LayoutConstants.darkroomDragHorizontalScalePenalty +
                  (liveOffset.dy.abs() / viewportWidth) *
                      LayoutConstants.darkroomDragVerticalScalePenalty)
              .clamp(0.0, LayoutConstants.darkroomDragMaxScalePenalty)
        : 0.0;
    final scale =
        (LayoutConstants.darkroomTransitionMinScale +
            LayoutConstants.darkroomTransitionScaleRange * progress) *
        (1.0 - dragPenalty);
    final opacity =
        (LayoutConstants.darkroomTransitionMinOpacity +
                LayoutConstants.darkroomTransitionOpacityRange * progress)
            .clamp(0.0, 1.0);

    var result = scale != 1.0
        ? Transform.scale(scale: scale, child: child)
        : child;
    if (totalDx != 0.0 || totalDy != 0.0) {
      result = Transform.translate(
        offset: Offset(totalDx, totalDy),
        child: result,
      );
    }
    return opacity < fullyOpaqueThreshold
        ? Opacity(opacity: opacity, child: result)
        : result;
  }
}

class LoupeAndDoubleTapPointerTracker {
  bool loupeActive = false;
  bool holdingOriginalActive = false;
  Timer? _loupeHoldTimer;
  Timer? _originalHoldTimer;
  Timer? _singleTapTimer;
  int activePointerCount = 0;
  bool gestureHadMultiTouch = false;
  Offset? _pointerDownPosition;
  Duration? _pointerDownTimeStamp;
  Offset lastLocalFocalPoint = Offset.zero;
  bool _pointerMovedBeyondSlop = false;
  Duration? _lastTapUpTimeStamp;
  Offset? _lastTapUpPosition;
  DarkroomLoupeCallback? onLoupeChanged;
  ValueChanged<bool>? onHoldOriginalChanged;
  VoidCallback? onSingleTap;

  bool get isHoldGestureActive => loupeActive || holdingOriginalActive;

  void syncCallbacks(
    DarkroomLoupeCallback? onLoupe,
    ValueChanged<bool>? onHoldOriginal, {
    VoidCallback? onSingleTapCallback,
  }) {
    onLoupeChanged = onLoupe;
    onHoldOriginalChanged = onHoldOriginal;
    onSingleTap = onSingleTapCallback;
  }

  void cancelTimers() {
    _loupeHoldTimer?.cancel();
    _loupeHoldTimer = null;
    _originalHoldTimer?.cancel();
    _originalHoldTimer = null;
    _singleTapTimer?.cancel();
    _singleTapTimer = null;
  }

  void deactivateIfActive() {
    if (loupeActive) {
      loupeActive = false;
      onLoupeChanged?.call(
        active: false,
        normalizedPosition: const Offset(0.5, 0.5),
      );
    }
    if (holdingOriginalActive) {
      holdingOriginalActive = false;
      onHoldOriginalChanged?.call(false);
    }
  }

  void _resetPointerAfterEnd() {
    if (activePointerCount == 0) {
      gestureHadMultiTouch = false;
    }
    _lastTapUpTimeStamp = null;
    _lastTapUpPosition = null;
    deactivateIfActive();
  }

  Timer _startHoldTimer(
    Duration duration,
    bool Function() canFire,
    VoidCallback onTriggered,
  ) {
    return Timer(duration, () {
      if (canFire() &&
          activePointerCount == 1 &&
          !gestureHadMultiTouch &&
          !_pointerMovedBeyondSlop) {
        unawaited(FilmicHapticService.instance.triggerDetent());
        onTriggered();
      }
    });
  }

  void handlePointerDown(
    PointerDownEvent event,
    BoxConstraints constraints,
    bool Function() canFireHoldTimer,
    VoidCallback onMultiTouchAbort, {
    Matrix4? transformMatrix,
  }) {
    activePointerCount += 1;
    lastLocalFocalPoint = event.localPosition;
    if (activePointerCount >= 2) {
      _lastTapUpTimeStamp = null;
      _lastTapUpPosition = null;
      onMultiTouchAbort();
      return;
    }
    gestureHadMultiTouch = false;
    _pointerDownPosition = event.localPosition;
    _pointerDownTimeStamp = event.timeStamp;
    _pointerMovedBeyondSlop = false;
    cancelTimers();
    if (onHoldOriginalChanged != null) {
      _originalHoldTimer = _startHoldTimer(
        DarkroomOneToOneLoupeGestureSpec.originalHoldDuration,
        canFireHoldTimer,
        () {
          holdingOriginalActive = true;
          onHoldOriginalChanged?.call(true);
        },
      );
    }
    if (onLoupeChanged != null) {
      _loupeHoldTimer = _startHoldTimer(
        DarkroomOneToOneLoupeGestureSpec.loupeHoldDuration,
        canFireHoldTimer,
        () {
          if (holdingOriginalActive) {
            holdingOriginalActive = false;
            onHoldOriginalChanged?.call(false);
          }
          final norm =
              DarkroomOneToOneLoupeGestureSpec.normalizeTransformedViewportPosition(
                lastLocalFocalPoint,
                constraints,
                transformMatrix,
              );
          loupeActive = true;
          onLoupeChanged?.call(active: true, normalizedPosition: norm);
        },
      );
    }
  }

  void handlePointerMove(
    PointerMoveEvent event,
    BoxConstraints constraints, {
    Matrix4? transformMatrix,
  }) {
    lastLocalFocalPoint = event.localPosition;
    if (activePointerCount >= 2) {
      gestureHadMultiTouch = true;
      cancelTimers();
      deactivateIfActive();
      return;
    }
    if (loupeActive) {
      final norm =
          DarkroomOneToOneLoupeGestureSpec.normalizeTransformedViewportPosition(
            event.localPosition,
            constraints,
            transformMatrix,
          );
      onLoupeChanged?.call(active: true, normalizedPosition: norm);
      return;
    }
    final downPos = _pointerDownPosition;
    if (downPos != null &&
        (event.localPosition - downPos).distance >
            DarkroomOneToOneLoupeGestureSpec.singleTapSlop) {
      _pointerMovedBeyondSlop = true;
      cancelTimers();
    }
  }

  bool handlePointerUp(
    PointerUpEvent event, {
    bool Function()? canFireSingleTap,
  }) {
    activePointerCount = (activePointerCount - 1).clamp(
      0,
      DarkroomOneToOneLoupeGestureSpec.maxActivePointers,
    );
    final downTime = _pointerDownTimeStamp;
    _pointerDownTimeStamp = null;
    cancelTimers();
    if (gestureHadMultiTouch ||
        _pointerMovedBeyondSlop ||
        isHoldGestureActive) {
      _resetPointerAfterEnd();
      return false;
    }
    final prevTime = _lastTapUpTimeStamp;
    final prevPos = _lastTapUpPosition;
    final dt = prevTime != null ? (event.timeStamp - prevTime) : null;
    if (dt != null &&
        dt >= Duration.zero &&
        dt <= DarkroomOneToOneLoupeGestureSpec.doubleTapMaxInterval &&
        prevPos != null &&
        (event.localPosition - prevPos).distance <=
            DarkroomOneToOneLoupeGestureSpec.doubleTapMaxDistance) {
      _lastTapUpTimeStamp = null;
      _lastTapUpPosition = null;
      return true;
    }
    _lastTapUpTimeStamp = event.timeStamp;
    _lastTapUpPosition = event.localPosition;
    final pressDuration = downTime != null
        ? (event.timeStamp - downTime)
        : Duration.zero;
    if (onSingleTap != null &&
        pressDuration >= Duration.zero &&
        pressDuration <=
            DarkroomOneToOneLoupeGestureSpec.singleTapMaxDownDuration) {
      _singleTapTimer = Timer(
        DarkroomOneToOneLoupeGestureSpec.singleTapConfirmDelay,
        () {
          _singleTapTimer = null;
          _lastTapUpTimeStamp = null;
          _lastTapUpPosition = null;
          if ((canFireSingleTap?.call() ?? true) &&
              activePointerCount == 0 &&
              !gestureHadMultiTouch &&
              !isHoldGestureActive) {
            onSingleTap?.call();
          }
        },
      );
    }
    return false;
  }

  void handlePointerCancel() {
    activePointerCount = (activePointerCount - 1).clamp(
      0,
      DarkroomOneToOneLoupeGestureSpec.maxActivePointers,
    );
    cancelTimers();
    _resetPointerAfterEnd();
  }
}

class ZoomBorderPushState {
  double leftPush = 0.0;
  double rightPush = 0.0;
  double topPush = 0.0;
  double bottomPush = 0.0;
  bool edgeHapticArmed = true;

  bool get hasAnyPush =>
      leftPush > 0 || rightPush > 0 || topPush > 0 || bottomPush > 0;

  void clear() {
    leftPush = 0.0;
    rightPush = 0.0;
    topPush = 0.0;
    bottomPush = 0.0;
    edgeHapticArmed = true;
  }

  void decayByFactor(double factor) {
    leftPush *= factor;
    rightPush *= factor;
    topPush *= factor;
    bottomPush *= factor;
  }

  bool update(Matrix4 matrix, ScaleUpdateDetails details, BoxConstraints c) {
    final scale = matrix.getMaxScaleOnAxis();
    if (scale <=
        LayoutConstants.unscaledCropFactor +
            LayoutConstants.photoZoomDeadband) {
      return false;
    }
    final (w, h) = DarkroomOneToOneLoupeGestureSpec.viewportDimensions(c);
    final tx = matrix.storage[12];
    final ty = matrix.storage[13];
    final minTx = -w * (scale - 1.0);
    final minTy = -h * (scale - 1.0);
    const eps = DarkroomOneToOneLoupeGestureSpec.zoomedEdgeContactEpsilon;
    final dx = details.focalPointDelta.dx;
    final dy = details.focalPointDelta.dy;

    leftPush = DarkroomOneToOneLoupeGestureSpec.nextEdgePush(
      leftPush,
      tx >= -eps,
      dx,
    );
    rightPush = DarkroomOneToOneLoupeGestureSpec.nextEdgePush(
      rightPush,
      tx <= minTx + eps,
      -dx,
    );
    topPush = DarkroomOneToOneLoupeGestureSpec.nextEdgePush(
      topPush,
      ty >= -eps,
      dy,
    );
    bottomPush = DarkroomOneToOneLoupeGestureSpec.nextEdgePush(
      bottomPush,
      ty <= minTy + eps,
      -dy,
    );

    final maxPush = math.max(
      math.max(leftPush, rightPush),
      math.max(topPush, bottomPush),
    );
    if (maxPush < DarkroomOneToOneLoupeGestureSpec.edgeHapticResetThreshold) {
      edgeHapticArmed = true;
      return false;
    }
    final fire =
        edgeHapticArmed &&
        maxPush >= DarkroomOneToOneLoupeGestureSpec.edgeHapticArmThreshold;
    if (fire) {
      edgeHapticArmed = false;
    }
    return fire;
  }
}

class RollBoundarySwipeTracker {
  double dragAccumulatedDx = 0.0;
  double dragAccumulatedDy = 0.0;
  Offset liveSwipeOffset = Offset.zero;
  double rollBoundaryProgress = 0.0;
  bool rollBoundaryHapticFired = false;

  Offset _settleStartOffset = Offset.zero;
  double _settleStartBoundaryProgress = 0.0;

  bool get _isAtZero =>
      liveSwipeOffset == Offset.zero && rollBoundaryProgress == 0.0;

  void resetAll() {
    resetAccumulators();
    clearLiveOffsetAndBoundary();
    rollBoundaryHapticFired = false;
  }

  void resetAccumulators() {
    dragAccumulatedDx = 0.0;
    dragAccumulatedDy = 0.0;
  }

  bool clearLiveOffsetAndBoundary() {
    if (_isAtZero) {
      return false;
    }
    liveSwipeOffset = Offset.zero;
    rollBoundaryProgress = 0.0;
    return true;
  }

  bool beginSettleToZero() {
    if (_isAtZero) {
      return false;
    }
    _settleStartOffset = liveSwipeOffset;
    _settleStartBoundaryProgress = rollBoundaryProgress;
    return true;
  }

  void applySettleTick(double easedT) {
    liveSwipeOffset =
        Offset.lerp(_settleStartOffset, Offset.zero, easedT) ?? Offset.zero;
    rollBoundaryProgress = _settleStartBoundaryProgress * (1.0 - easedT);
  }

  bool updateZoomedEdgePull(
    ZoomedEdgePull pullTracker,
    ScaleUpdateDetails details,
    Matrix4 matrix,
  ) {
    pullTracker.update(
      fingerDx: details.focalPointDelta.dx,
      translationX: matrix.storage[12],
    );
    final pull = pullTracker.pullDx;
    final norm =
        1.0 -
        math.exp(
          -pull.abs() / DarkroomOneToOneLoupeGestureSpec.rubberBandScale,
        );
    const maxDisp = DarkroomOneToOneLoupeGestureSpec.rubberBandMaxDisplacement;
    liveSwipeOffset = Offset(
      pull.sign * maxDisp * norm / matrix.getMaxScaleOnAxis(),
      0.0,
    );
    final fire = pullTracker.isArmed && !rollBoundaryHapticFired;
    rollBoundaryHapticFired =
        pullTracker.isArmed && (rollBoundaryHapticFired || fire);
    return fire;
  }

  bool updateUnzoomedLiveSwipe(
    bool canSwipePrevious,
    bool canSwipeNext, {
    bool canSwipeUp = false,
  }) {
    if (dragAccumulatedDx.abs() < dragAccumulatedDy.abs()) {
      if (dragAccumulatedDy > 0 || (dragAccumulatedDy < 0 && canSwipeUp)) {
        liveSwipeOffset = Offset(
          0.0,
          dragAccumulatedDy * LayoutConstants.darkroomVerticalSwipeDamping,
        );
        rollBoundaryProgress = 0.0;
      }
      return false;
    }
    if ((dragAccumulatedDx > 0 && canSwipePrevious) ||
        (dragAccumulatedDx < 0 && canSwipeNext)) {
      liveSwipeOffset = Offset(
        dragAccumulatedDx * LayoutConstants.darkroomHorizontalSwipeDamping,
        0.0,
      );
      rollBoundaryProgress = 0.0;
      return false;
    }
    const scale = DarkroomOneToOneLoupeGestureSpec.rubberBandScale;
    const maxDisp = DarkroomOneToOneLoupeGestureSpec.rubberBandMaxDisplacement;
    const hThresh = DarkroomOneToOneLoupeGestureSpec.boundaryHapticProgress;
    const hReset = DarkroomOneToOneLoupeGestureSpec.boundaryHapticResetFactor;
    final norm = 1.0 - math.exp(-dragAccumulatedDx.abs() / scale);
    final sign = dragAccumulatedDx.sign;
    liveSwipeOffset = Offset(sign * maxDisp * norm, 0.0);
    rollBoundaryProgress = (sign * norm).clamp(-1.0, 1.0);
    final fire = !rollBoundaryHapticFired && norm >= hThresh;
    if (fire) {
      rollBoundaryHapticFired = true;
    } else if (norm < hThresh * hReset) {
      rollBoundaryHapticFired = false;
    }
    return fire;
  }

  DarkroomUnzoomedSwipeOutcome classifyUnzoomedSwipeEnd(
    Offset velocityPxPerSec,
    bool splitCompareEnabled, {
    bool canSwipeUp = false,
  }) {
    const vThresh = LayoutConstants.swipeVelocityThreshold;
    const dThresh = LayoutConstants.swipeDistanceThreshold;
    if (dragAccumulatedDy.abs() > dragAccumulatedDx.abs()) {
      if (velocityPxPerSec.dy > vThresh || dragAccumulatedDy > dThresh) {
        return DarkroomUnzoomedSwipeOutcome.dismissDown;
      }
      if (canSwipeUp &&
          (velocityPxPerSec.dy < -vThresh || dragAccumulatedDy < -dThresh)) {
        return DarkroomUnzoomedSwipeOutcome.openInfoUp;
      }
    }
    if (splitCompareEnabled) {
      return DarkroomUnzoomedSwipeOutcome.settleToZero;
    }
    if (velocityPxPerSec.dx < -vThresh || dragAccumulatedDx < -dThresh) {
      return DarkroomUnzoomedSwipeOutcome.turnNext;
    }
    if (velocityPxPerSec.dx > vThresh || dragAccumulatedDx > dThresh) {
      return DarkroomUnzoomedSwipeOutcome.turnPrevious;
    }
    return DarkroomUnzoomedSwipeOutcome.settleToZero;
  }
}
