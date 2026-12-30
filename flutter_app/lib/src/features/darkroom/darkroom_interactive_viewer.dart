import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/widgets/studio_sideways_rotation_stage.dart';
import '../../services/haptic_service.dart';
import 'darkroom_interactive_viewer_math.dart';
import 'darkroom_viewer_painters.dart';
import 'darkroom_zoomed_edge_pull.dart';

export '../../core/widgets/studio_sideways_rotation_stage.dart'
    show DarkroomViewportQuarterTurnsScope;
export 'darkroom_interactive_viewer_math.dart';

/// Interactive photo & grading viewer supporting 120Hz `Listenable`-driven
/// pinch-to-zoom (`0.5x .. 4.0x`), animated double-tap zoom (`1.0x <-> 2.5x`),
/// stationary hold-for-original (`Before`) and 1:1 loupe inspection,
/// rubber-band roll boundary hints, zoomed border rails, and 1:1 A/B split drag.
class DarkroomInteractiveViewer extends StatefulWidget {
  const DarkroomInteractiveViewer({
    super.key,
    this.gestureDetectorKey = FilmicDarkroomKeys.darkroomLoupeGestureDetector,
    this.interactiveViewerKey,
    this.contentId,
    this.canSwipePrevious = true,
    this.canSwipeNext = true,
    this.currentItemIndex,
    this.totalItemCount,
    this.previousBoundaryLabel =
        FilmicDarkroomStrings.darkroomFirstFrameBoundaryLabel,
    this.nextBoundaryLabel =
        FilmicDarkroomStrings.darkroomEndOfRollBoundaryLabel,
    this.splitCompareEnabled = false,
    this.splitCompareRatio = 0.5,
    this.onUpdateSplitRatio,
    this.onHoldOriginalCompareChanged,
    this.onLongPressLoupeChanged,
    this.onZoomedChanged,
    this.onSwipeNext,
    this.onSwipePrevious,
    this.onSwipeDownDismiss,
    this.onSwipeUpInfo,
    this.onSingleTap,
    this.viewportQuarterTurns = 0,
    required this.child,
  });

  static const Key rollBoundaryHintKey =
      FilmicDarkroomKeys.darkroomRollBoundaryHint;
  static const Key rollBoundaryGlowLeftKey =
      FilmicDarkroomKeys.darkroomRollBoundaryGlowLeft;
  static const Key rollBoundaryGlowRightKey =
      FilmicDarkroomKeys.darkroomRollBoundaryGlowRight;
  static const Key zoomBorderRailsKey =
      FilmicDarkroomKeys.darkroomZoomBorderRails;
  static const Key zoomHudPillKey = FilmicDarkroomKeys.darkroomZoomHudPill;

  final Key? gestureDetectorKey;
  final Key? interactiveViewerKey;
  final String? contentId;
  final bool canSwipePrevious;
  final bool canSwipeNext;
  final int? currentItemIndex;
  final int? totalItemCount;
  final String previousBoundaryLabel;
  final String nextBoundaryLabel;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final ValueChanged<double>? onUpdateSplitRatio;
  final ValueChanged<bool>? onHoldOriginalCompareChanged;
  final DarkroomLoupeCallback? onLongPressLoupeChanged;
  final ValueChanged<bool>? onZoomedChanged;
  final VoidCallback? onSwipeNext;
  final VoidCallback? onSwipePrevious;
  final VoidCallback? onSwipeDownDismiss;
  final VoidCallback? onSwipeUpInfo;
  final VoidCallback? onSingleTap;
  final int viewportQuarterTurns;
  final Widget child;

  @override
  State<DarkroomInteractiveViewer> createState() =>
      DarkroomInteractiveViewerState();
}

class DarkroomInteractiveViewerState extends State<DarkroomInteractiveViewer>
    with TickerProviderStateMixin {
  late final TransformationController _transformationController;
  late final AnimationController _zoomAnimController;
  late final AnimationController _swipeSettleController;
  late final AnimationController _borderDecayController;
  final RepaintSignalNotifier _repaintNotifier = RepaintSignalNotifier();

  Matrix4Tween? _zoomMatrixTween;
  bool _isPhotoZoomed = false;
  bool _isClampingMatrix = false;
  Size _lastViewportSize = const Size(
    LayoutConstants.darkroomFallbackViewportWidth,
    LayoutConstants.darkroomFallbackViewportHeight,
  );

  final LoupeAndDoubleTapPointerTracker _pointerTracker =
      LoupeAndDoubleTapPointerTracker();
  final RollBoundarySwipeTracker _swipeTracker = RollBoundarySwipeTracker();
  final ZoomedEdgePull _zoomedEdgePull = ZoomedEdgePull();
  final ZoomBorderPushState _borderPush = ZoomBorderPushState();

  int _lastSwipeDirection = 0;
  String? _lastContentId;
  bool _isUserInteracting = false;

  bool get isZoomed => _isPhotoZoomed;

  @visibleForTesting
  int get debugLastSwipeDirection => _lastSwipeDirection;

  bool resetZoomIfZoomed() {
    if (!_isPhotoZoomed) {
      return false;
    }
    _borderPush.clear();
    _animateMatrixTo(Matrix4.identity());
    setState(() => _isPhotoZoomed = false);
    return true;
  }

  @override
  void initState() {
    super.initState();
    _lastContentId = widget.contentId;
    _transformationController = TransformationController()
      ..addListener(_onTransformationChanged);
    _zoomAnimController = AnimationController(
      vsync: this,
      duration: const Duration(
        milliseconds: LayoutConstants.lensCropTransitionDurationMs,
      ),
    )..addListener(_onZoomAnimationTick);
    _swipeSettleController = AnimationController(
      vsync: this,
      duration: DarkroomOneToOneLoupeGestureSpec.swipeSettleDuration,
    )..addListener(_onSwipeSettleTick);
    _borderDecayController = AnimationController(
      vsync: this,
      duration: DarkroomOneToOneLoupeGestureSpec.borderPushDecayDuration,
    )..addListener(_onBorderDecayTick);
  }

  @override
  void didUpdateWidget(covariant DarkroomInteractiveViewer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.contentId != _lastContentId) {
      if (oldWidget.currentItemIndex != null &&
          widget.currentItemIndex != null &&
          widget.currentItemIndex != oldWidget.currentItemIndex) {
        _lastSwipeDirection =
            widget.currentItemIndex! > oldWidget.currentItemIndex! ? -1 : 1;
      } else if (widget.contentId != oldWidget.contentId &&
          widget.currentItemIndex == oldWidget.currentItemIndex) {
        _lastSwipeDirection = -1;
      }
      _lastContentId = widget.contentId;
      _resetViewerTransformsAndGestures();
    } else if (widget.viewportQuarterTurns != oldWidget.viewportQuarterTurns) {
      _resetViewerTransformsAndGestures();
    }
  }

  void _resetViewerTransformsAndGestures() {
    _zoomAnimController.stop();
    _swipeSettleController.stop();
    _borderDecayController.stop();
    _zoomMatrixTween = null;
    _transformationController.value = Matrix4.identity();
    final wasZoomed = _isPhotoZoomed;
    _isPhotoZoomed = false;
    if (wasZoomed) {
      final cb = widget.onZoomedChanged;
      if (cb != null) {
        scheduleMicrotask(() {
          if (mounted) {
            cb(false);
          }
        });
      }
    }
    _swipeTracker.resetAll();
    _borderPush.clear();
    _pointerTracker
      ..cancelTimers()
      ..deactivateIfActive();
    _repaintNotifier.notify();
  }

  @override
  void dispose() {
    _pointerTracker.cancelTimers();
    _zoomAnimController.dispose();
    _swipeSettleController.dispose();
    _borderDecayController.dispose();
    _transformationController.dispose();
    _repaintNotifier.dispose();
    super.dispose();
  }

  void _onZoomAnimationTick() {
    final tween = _zoomMatrixTween;
    if (tween != null) {
      _transformationController.value = tween.transform(
        Curves.easeOutCubic.transform(_zoomAnimController.value),
      );
    }
  }

  void _onSwipeSettleTick() {
    _swipeTracker.applySettleTick(
      Curves.easeOutCubic.transform(_swipeSettleController.value),
    );
    _repaintNotifier.notify();
  }

  void _onBorderDecayTick() {
    _borderPush.decayByFactor(
      1.0 - Curves.easeOutCubic.transform(_borderDecayController.value),
    );
    _repaintNotifier.notify();
  }

  void _animateSwipeSettleToZero() {
    if (_swipeTracker.beginSettleToZero()) {
      _swipeSettleController.forward(from: 0.0);
    }
  }

  void _animateMatrixTo(Matrix4 target) {
    _zoomAnimController.stop();
    _zoomMatrixTween = Matrix4Tween(
      begin: _transformationController.value.clone(),
      end: target,
    );
    _zoomAnimController.forward(from: 0.0);
  }

  void _onTransformationChanged() {
    if (_isClampingMatrix) {
      return;
    }
    final matrix = _transformationController.value;
    final scale = matrix.getMaxScaleOnAxis();
    if (!_zoomAnimController.isAnimating) {
      final clamped =
          DarkroomOneToOneLoupeGestureSpec.clampZoomMatrixTranslation(
            matrix,
            _lastViewportSize,
          );
      if (clamped != null) {
        _isClampingMatrix = true;
        _transformationController.value = clamped;
        _isClampingMatrix = false;
      }
    }
    final isZoomed =
        (scale - LayoutConstants.unscaledCropFactor).abs() >
        LayoutConstants.photoZoomDeadband;
    if (isZoomed != _isPhotoZoomed) {
      setState(() {
        _isPhotoZoomed = isZoomed;
        if (isZoomed) {
          _swipeTracker.clearLiveOffsetAndBoundary();
        } else {
          _borderPush.clear();
        }
      });
      widget.onZoomedChanged?.call(isZoomed);
    }
    _repaintNotifier.notify();
  }

  void _toggleDoubleTapZoom(Offset focalPoint, BoxConstraints constraints) {
    unawaited(FilmicHapticService.instance.triggerDetent());
    if (_isPhotoZoomed) {
      _borderPush.clear();
      _animateMatrixTo(Matrix4.identity());
      return;
    }
    _animateMatrixTo(
      DarkroomOneToOneLoupeGestureSpec.computeDoubleTapZoomMatrix(
        focalPoint,
        constraints,
      ),
    );
  }

  void _abortSingleFingerGestureForMultiTouch({bool notifyRepaint = true}) {
    _pointerTracker
      ..gestureHadMultiTouch = true
      ..cancelTimers()
      ..deactivateIfActive();
    _swipeTracker.resetAccumulators();
    if (_swipeTracker.clearLiveOffsetAndBoundary() && notifyRepaint) {
      _repaintNotifier.notify();
    }
  }

  void _handleInteractionStart(ScaleStartDetails details) {
    if (!_isUserInteracting && mounted) {
      setState(() => _isUserInteracting = true);
    }
    _zoomAnimController.stop();
    _zoomMatrixTween = null;
    _swipeSettleController.stop();
    _borderDecayController.stop();
    _pointerTracker.lastLocalFocalPoint = details.localFocalPoint;
    if (details.pointerCount >= 2 || _pointerTracker.activePointerCount >= 2) {
      _abortSingleFingerGestureForMultiTouch();
      return;
    }
    _swipeTracker.rollBoundaryHapticFired = false;
    if (!_isPhotoZoomed) {
      _swipeTracker.resetAccumulators();
    } else {
      _borderPush.edgeHapticArmed = true;
      _zoomedEdgePull.begin(_transformationController.value.storage[12]);
    }
  }

  bool get _canTurnPages =>
      !widget.splitCompareEnabled &&
      (widget.onSwipeNext != null || widget.onSwipePrevious != null);

  void _updateZoomedBorderPush(
    ScaleUpdateDetails details,
    BoxConstraints constraints,
  ) {
    if (_borderPush.update(
      _transformationController.value,
      details,
      constraints,
    )) {
      unawaited(FilmicHapticService.instance.triggerDetent());
    }
    _repaintNotifier.notify();
  }

  void _handleInteractionUpdate(
    ScaleUpdateDetails details,
    BoxConstraints constraints,
  ) {
    _pointerTracker.lastLocalFocalPoint = details.localFocalPoint;
    if (_pointerTracker.isHoldGestureActive) {
      return;
    }
    if (details.pointerCount >= 2 ||
        _pointerTracker.activePointerCount >= 2 ||
        (details.scale - LayoutConstants.unscaledCropFactor).abs() >
            DarkroomOneToOneLoupeGestureSpec.multiTouchScaleDeltaThreshold) {
      _abortSingleFingerGestureForMultiTouch(notifyRepaint: false);
      _updateZoomedBorderPush(details, constraints);
      return;
    }

    if (_isPhotoZoomed) {
      _updateZoomedBorderPush(details, constraints);
      if (_canTurnPages) {
        if (_swipeTracker.updateZoomedEdgePull(
          _zoomedEdgePull,
          details,
          _transformationController.value,
        )) {
          unawaited(
            FilmicHapticService.instance.trigger(HapticPattern.evThird),
          );
        }
        _repaintNotifier.notify();
      }
      return;
    }

    if (details.pointerCount == 1 && !_pointerTracker.gestureHadMultiTouch) {
      final dx = details.focalPointDelta.dx;
      final dy = details.focalPointDelta.dy;
      if (widget.splitCompareEnabled && widget.onUpdateSplitRatio != null) {
        if (dx.abs() >= dy.abs()) {
          final (
            imageLeft,
            imageWidth,
          ) = DarkroomOneToOneLoupeGestureSpec.resolveRenderedImageHorizontalBounds(
            constraints,
            widget.child,
          );
          widget.onUpdateSplitRatio!(
            (details.localFocalPoint.dx - imageLeft) / imageWidth,
          );
          return;
        }
      }
      _swipeTracker
        ..dragAccumulatedDx += dx
        ..dragAccumulatedDy += dy;
      final hasLiveSwipeCallbacks =
          widget.onSwipeNext != null ||
          widget.onSwipePrevious != null ||
          widget.onSwipeDownDismiss != null ||
          widget.onSwipeUpInfo != null;
      final allowSplitVerticalLiveSwipe =
          widget.splitCompareEnabled &&
          (widget.onSwipeDownDismiss != null || widget.onSwipeUpInfo != null) &&
          dy.abs() > dx.abs() &&
          _swipeTracker.dragAccumulatedDy.abs() >
              _swipeTracker.dragAccumulatedDx.abs();
      if ((!widget.splitCompareEnabled && hasLiveSwipeCallbacks) ||
          allowSplitVerticalLiveSwipe) {
        if (_swipeTracker.updateUnzoomedLiveSwipe(
          widget.canSwipePrevious,
          widget.canSwipeNext,
          canSwipeUp: widget.onSwipeUpInfo != null,
        )) {
          unawaited(
            FilmicHapticService.instance.trigger(HapticPattern.evThird),
          );
        }
        _repaintNotifier.notify();
      }
    }
  }

  void _handleInteractionEnd(ScaleEndDetails details) {
    if (_isUserInteracting && mounted) {
      setState(() => _isUserInteracting = false);
    }
    final (
      clearPush,
      settleTarget,
    ) = DarkroomOneToOneLoupeGestureSpec.computeInteractionEndSettle(
      _transformationController.value,
      _lastViewportSize,
    );
    if (settleTarget != null) {
      _animateMatrixTo(settleTarget);
    }
    if (clearPush) {
      _borderPush.clear();
    } else if (_borderPush.hasAnyPush) {
      _borderDecayController.forward(from: 0.0);
    }

    final localVelocity =
        DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(
          details.velocity.pixelsPerSecond,
          widget.viewportQuarterTurns,
        );

    if (_isPhotoZoomed &&
        !_pointerTracker.gestureHadMultiTouch &&
        _canTurnPages) {
      final turn = _zoomedEdgePull.end(velocityX: localVelocity.dx);
      if (turn != null) {
        _turnPage(turn);
        return;
      }
    }

    if (_isPhotoZoomed || _pointerTracker.gestureHadMultiTouch) {
      if (_pointerTracker.activePointerCount == 0) {
        _pointerTracker.gestureHadMultiTouch = false;
      }
      _animateSwipeSettleToZero();
      return;
    }

    switch (_swipeTracker.classifyUnzoomedSwipeEnd(
      localVelocity,
      widget.splitCompareEnabled,
      canSwipeUp: widget.onSwipeUpInfo != null,
    )) {
      case DarkroomUnzoomedSwipeOutcome.dismissDown:
        _swipeTracker.clearLiveOffsetAndBoundary();
        _repaintNotifier.notify();
        widget.onSwipeDownDismiss?.call();
      case DarkroomUnzoomedSwipeOutcome.openInfoUp:
        _swipeTracker.clearLiveOffsetAndBoundary();
        _repaintNotifier.notify();
        unawaited(FilmicHapticService.instance.triggerDetent());
        widget.onSwipeUpInfo?.call();
      case DarkroomUnzoomedSwipeOutcome.turnNext:
        _turnPage(DarkroomPageTurn.next);
      case DarkroomUnzoomedSwipeOutcome.turnPrevious:
        _turnPage(DarkroomPageTurn.previous);
      case DarkroomUnzoomedSwipeOutcome.settleToZero:
        _animateSwipeSettleToZero();
    }
  }

  void _turnPage(DarkroomPageTurn turn) {
    final (canTurn, onTurn) = switch (turn) {
      DarkroomPageTurn.next => (widget.canSwipeNext, widget.onSwipeNext),
      DarkroomPageTurn.previous => (
        widget.canSwipePrevious,
        widget.onSwipePrevious,
      ),
    };
    if (canTurn && onTurn != null) {
      _lastSwipeDirection = turn.swipeSign;
      _swipeTracker.clearLiveOffsetAndBoundary();
      _repaintNotifier.notify();
      onTurn();
      return;
    }
    if (!_swipeTracker.rollBoundaryHapticFired) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.evThird));
    }
    _swipeTracker.rollBoundaryProgress = turn.swipeSign.toDouble();
    _animateSwipeSettleToZero();
  }

  Widget _buildTransitionedChild(double viewportWidth) {
    return TweenAnimationBuilder<double>(
      key: ValueKey<String?>(widget.contentId),
      tween: Tween<double>(begin: 0.0, end: 1.0),
      duration: DarkroomOneToOneLoupeGestureSpec.contentTransitionDuration,
      curve: Curves.easeOutCubic,
      builder: (context, progress, child) => AnimatedBuilder(
        animation: _repaintNotifier,
        builder: (context, innerChild) =>
            DarkroomOneToOneLoupeGestureSpec.applyTransitionTransform(
              innerChild!,
              viewportWidth,
              progress,
              _lastSwipeDirection,
              _swipeTracker.liveSwipeOffset,
            ),
        child: child,
      ),
      child: RepaintBoundary(child: widget.child),
    );
  }

  Widget _buildBorderAndZoomOverlays(BoxConstraints constraints) {
    return DarkroomViewportQuarterTurnsScope(
      quarterTurns: widget.viewportQuarterTurns,
      child: AnimatedBuilder(
        animation: _repaintNotifier,
        builder: (context, _) {
          final (w, h) = DarkroomOneToOneLoupeGestureSpec.viewportDimensions(
            constraints,
          );
          return DarkroomZoomAndBoundaryOverlayStack(
            viewportWidth: w,
            viewportHeight: h,
            matrix: _transformationController.value,
            rollBoundaryProgress: _swipeTracker.rollBoundaryProgress,
            lastLocalFocalPointDy: _pointerTracker.lastLocalFocalPoint.dy,
            zoomLeftPush: _borderPush.leftPush,
            zoomRightPush: _borderPush.rightPush,
            zoomTopPush: _borderPush.topPush,
            zoomBottomPush: _borderPush.bottomPush,
            previousBoundaryLabel: widget.previousBoundaryLabel,
            nextBoundaryLabel: widget.nextBoundaryLabel,
            currentItemIndex: widget.currentItemIndex,
            totalItemCount: widget.totalItemCount,
            rollBoundaryHintKey: DarkroomInteractiveViewer.rollBoundaryHintKey,
            rollBoundaryGlowLeftKey:
                DarkroomInteractiveViewer.rollBoundaryGlowLeftKey,
            rollBoundaryGlowRightKey:
                DarkroomInteractiveViewer.rollBoundaryGlowRightKey,
            zoomBorderRailsKey: DarkroomInteractiveViewer.zoomBorderRailsKey,
            zoomHudPillKey: DarkroomInteractiveViewer.zoomHudPillKey,
            onTapResetZoom: resetZoomIfZoomed,
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    _pointerTracker.syncCallbacks(
      widget.onLongPressLoupeChanged,
      widget.onHoldOriginalCompareChanged,
      onSingleTapCallback: widget.onSingleTap,
    );
    return LayoutBuilder(
      builder: (context, constraints) {
        final (viewportWidth, viewportHeight) =
            DarkroomOneToOneLoupeGestureSpec.viewportDimensions(constraints);
        _lastViewportSize = Size(viewportWidth, viewportHeight);

        return Listener(
          key: widget.gestureDetectorKey,
          behavior: HitTestBehavior.opaque,
          onPointerSignal: (event) {
            if (event is PointerScrollEvent && event.scrollDelta.dy != 0.0) {
              GestureBinding.instance.pointerSignalResolver.register(event, (
                resolved,
              ) {
                if (!mounted || resolved is! PointerScrollEvent) {
                  return;
                }
                final factor = resolved.scrollDelta.dy < 0.0
                    ? _wheelZoomStepRatio
                    : 1.0 / _wheelZoomStepRatio;
                zoomByFactorAt(factor, resolved.localPosition);
              });
            }
          },
          onPointerDown: (event) {
            _swipeSettleController.stop();
            _pointerTracker.handlePointerDown(
              event,
              constraints,
              () => mounted && !_zoomAnimController.isAnimating,
              _abortSingleFingerGestureForMultiTouch,
              transformMatrix: _transformationController.value,
            );
          },
          onPointerMove: (event) => _pointerTracker.handlePointerMove(
            event,
            constraints,
            transformMatrix: _transformationController.value,
          ),
          onPointerUp: (event) {
            if (_pointerTracker.handlePointerUp(
              event,
              canFireSingleTap: () =>
                  mounted && !_zoomAnimController.isAnimating,
            )) {
              _toggleDoubleTapZoom(event.localPosition, constraints);
            }
          },
          onPointerCancel: (_) {
            _pointerTracker.handlePointerCancel();
            _animateSwipeSettleToZero();
          },
          child: MouseRegion(
            cursor:
                widget.splitCompareEnabled && widget.onUpdateSplitRatio != null
                ? SystemMouseCursors.resizeLeftRight
                : (_isPhotoZoomed
                      ? (_isUserInteracting
                            ? SystemMouseCursors.grabbing
                            : SystemMouseCursors.grab)
                      : MouseCursor.defer),
            child: Stack(
              fit: StackFit.expand,
              children: <Widget>[
                InteractiveViewer(
                  key: widget.interactiveViewerKey,
                  transformationController: _transformationController,
                  boundaryMargin: EdgeInsets.symmetric(
                    horizontal:
                        viewportWidth *
                        LayoutConstants.zoomOutBoundaryMarginFactor,
                    vertical:
                        viewportHeight *
                        LayoutConstants.zoomOutBoundaryMarginFactor,
                  ),
                  minScale: LayoutConstants.minInteractiveZoomScale,
                  maxScale: LayoutConstants.maxInteractiveZoomScale,
                  panEnabled: true,
                  scaleEnabled: true,
                  onInteractionStart: _handleInteractionStart,
                  onInteractionUpdate: (details) =>
                      _handleInteractionUpdate(details, constraints),
                  onInteractionEnd: _handleInteractionEnd,
                  child: _buildTransitionedChild(viewportWidth),
                ),
                _buildBorderAndZoomOverlays(constraints),
              ],
            ),
          ),
        );
      },
    );
  }

  static const double _wheelZoomStepRatio = 1.16;

  /// Zooms the photo by [scaleFactor] keeping [localFocalPoint] anchored under the cursor.
  void zoomByFactorAt(double scaleFactor, Offset localFocalPoint) {
    final vp = _lastViewportSize;
    if (vp.width <= 0.0 ||
        vp.height <= 0.0 ||
        !scaleFactor.isFinite ||
        scaleFactor <= 0.0) {
      return;
    }
    _zoomAnimController.stop();
    _zoomMatrixTween = null;
    final m = _transformationController.value;
    final oldScale = m.getMaxScaleOnAxis();
    final nextScale = (oldScale * scaleFactor).clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxInteractiveZoomScale,
    );
    if ((nextScale - LayoutConstants.unscaledCropFactor).abs() <=
        LayoutConstants.photoZoomDeadband) {
      _borderPush.clear();
      _transformationController.value = Matrix4.identity();
      return;
    }
    final sceneX = (localFocalPoint.dx - m.storage[12]) / oldScale;
    final sceneY = (localFocalPoint.dy - m.storage[13]) / oldScale;
    final delta = nextScale - LayoutConstants.unscaledCropFactor;
    final nextTx = (localFocalPoint.dx - sceneX * nextScale).clamp(
      -vp.width * delta,
      0.0,
    );
    final nextTy = (localFocalPoint.dy - sceneY * nextScale).clamp(
      -vp.height * delta,
      0.0,
    );
    final updated = Matrix4.identity()
      ..setTranslationRaw(nextTx, nextTy, 0.0)
      ..multiply(Matrix4.diagonal3Values(nextScale, nextScale, 1.0));
    _transformationController.value = updated;
  }

  /// Steps center-anchored photo zoom by [scaleFactor] for desktop `+` / `-` shortcuts.
  void stepZoomByFactor(double scaleFactor) {
    final vp = _lastViewportSize;
    zoomByFactorAt(
      scaleFactor,
      Offset(
        vp.width * LayoutConstants.verticalCenterRatio,
        vp.height * LayoutConstants.verticalCenterRatio,
      ),
    );
  }
}
