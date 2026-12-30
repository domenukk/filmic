import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../services/hardware_camera_models.dart';
import 'focus_exposure_hud_widgets.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_grid_painter.dart';
import 'zone_focus_dof_badge.dart';

export 'focus_exposure_hud_widgets.dart';
part 'viewfinder_brightness_swipe_region.dart';

/// Vertical drag distance in logical pixels corresponding to 1/3 EV stop (`S5`).
const double _pixelsPerEvThirdStop =
    LayoutConstants.focusReticleEvThirdStopStep;

/// Resolves accumulated upright EV drag travel [accumulatedPx] into third-stop steps with a
/// neutral detent: a drag that reaches `0 EV` stops there, and leaving `0 EV` needs
/// [LayoutConstants.focusReticleEvZeroDetentStepMultiplier] steps of travel.
///
/// Returns the signed steps to apply and the travel left over for the next update.
({int thirdStops, double remainderPx}) resolveEvDragThirdStops({
  required double accumulatedPx,
  required int currentThirdStops,
}) {
  const stepPx = _pixelsPerEvThirdStop;
  if (currentThirdStops == 0) {
    const detentPx =
        stepPx * LayoutConstants.focusReticleEvZeroDetentStepMultiplier;
    final travel = accumulatedPx.abs();
    if (travel < detentPx) {
      return (thirdStops: 0, remainderPx: accumulatedPx);
    }
    final extraSteps = ((travel - detentPx) / stepPx).truncate();
    final direction = accumulatedPx.sign;
    return (
      thirdStops: (direction * (1 + extraSteps)).round(),
      remainderPx: direction * (travel - detentPx - extraSteps * stepPx),
    );
  }
  final rawSteps = (accumulatedPx / stepPx).truncate();
  final reachesZero =
      rawSteps.sign == -currentThirdStops.sign &&
      rawSteps.abs() >= currentThirdStops.abs();
  if (reachesZero) {
    return (thirdStops: -currentThirdStops, remainderPx: 0.0);
  }
  return (thirdStops: rawSteps, remainderPx: accumulatedPx - rawSteps * stepPx);
}

/// Exposure bias [exposureBiasEv] expressed in whole third stops.
int evBiasToThirdStops(double exposureBiasEv) =>
    (exposureBiasEv * evThirdStopDivisor).round();

/// Full-circle radians constant (`2π`) used to map `counterRotationTurns`
/// (`0.0`, `±0.25`, `0.5`) into world-upright gesture deltas.
const double _radiansPerFullTurn = 2.0 * math.pi;

/// Half-turn multiplier used to test whether `counterRotationTurns` leaves the
/// portrait horizontal axis aligned with the user's horizontal axis (`0` or `0.5`).
const double _halfTurnsPerFullTurn = 2.0;

/// Rotates a portrait-window gesture delta [screenDelta] into the photographer's
/// world-upright coordinate frame using [counterRotationTurns] (`0.0` for `deg0`,
/// `-0.25` for `deg90`, `0.5` for `deg180`, `+0.25` for `deg270`).
///
/// In the returned `Offset(userDx, userDy)`:
/// - `userDy < 0` is always a swipe **up** toward the sky (`+EV` brighter).
/// - `userDy > 0` is always a swipe **down** toward the ground (`-EV` darker).
/// - `userDx > 0` / `< 0` is always a swipe **right** / **left** in user space.
Offset rotateScreenDeltaToUpright(
  Offset screenDelta,
  double counterRotationTurns,
) {
  if (counterRotationTurns == 0.0) {
    return screenDelta;
  }
  final angleRad = counterRotationTurns * _radiansPerFullTurn;
  final cosA = math.cos(angleRad);
  final sinA = math.sin(angleRad);
  return Offset(
    screenDelta.dx * cosA + screenDelta.dy * sinA,
    -screenDelta.dx * sinA + screenDelta.dy * cosA,
  );
}

/// Long-press recognizer for the `AE·AF L` lock that steps aside as soon as a
/// second finger lands while it is still deciding.
///
/// Without this, a slow two-finger pinch (fingers resting longer than the
/// long-press deadline before they have spread past the scale slop) is won by
/// the long press, and the pinch never zooms.
class SingleTouchLongPressGestureRecognizer extends LongPressGestureRecognizer {
  SingleTouchLongPressGestureRecognizer({super.debugOwner});

  @override
  void addAllowedPointer(PointerDownEvent event) {
    if (state == GestureRecognizerState.possible &&
        event.pointer != primaryPointer) {
      resolve(GestureDisposition.rejected);
      return;
    }
    super.addAllowedPointer(event);
  }
}

/// Interactive S3/S5 Focus & Exposure HUD overlay rendered over the viewfinder:
/// - Tap-to-focus & spot-meter `⌜ ⌝ ⌞ ⌟` reticle (`viewfinder_focus_reticle`), green on AF lock,
///   with HAL focus distance badge and vertical `±3 EV` drag rail (`1/3` stops).
/// - Long-press `AE·AF L` lock badge (`viewfinder_ae_af_lock_badge`).
/// - Two-finger pinch gesture to step through reachable focal length presets (`S3`).
/// - 5×/10× Focus Loupe punch-in (`viewfinder_focus_loupe_overlay`) while turning the `MF` dial.
/// - Thin-lens Zone Focusing DoF badge (`zone_focus_dof_badge`, double-tap = hyperfocal).
/// - Amber hand Camera Shake Hint (`viewfinder_shake_hint_badge`) when shutter `< 1 / (2 × focal)` and gyro moves.
class FocusExposureHudOverlay extends StatefulWidget {
  const FocusExposureHudOverlay({
    super.key = FilmicViewfinderKeys.focusExposureHudOverlay,
    required this.hudState,
    required this.previewBmpBytes,
    required this.onTapFocusAndMeter,
    required this.onDragEvThirdStops,
    this.onLongPressAeAfLock,
    required this.onPinchScale,
    required this.onToggleLoupeMagnification,
    required this.onSnapHyperfocal,
    this.onResetExposureBias,
    this.onUnlockAeAf,
    this.onDoubleTapZoom,
    this.onPinchStart,
    this.onPinchEnd,
    this.onWheelZoom,
    this.onSwipeStock,
    this.splitCompareEnabled = false,
    this.splitCompareRatio = 0.5,
    this.onUpdateSplitRatio,
    this.isAutoFocus = true,
    this.lensFacing = CameraLensFacing.back,
    this.showZoneFocusDofBadge = true,
    this.chromePlacement = ViewfinderChromePlacement.overFrame,
    this.counterRotationTurns = 0.0,
    this.framingAspectRatio = FramingAspectRatio.openGate,
    this.desqueezeFactor = AnamorphicDesqueezeFactor.spherical1_0x,
    this.framingViewMode = FramingViewMode.cropView,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.suppressIntrinsicStockEvBadge = false,
    this.suppressRestingEvBadge = false,
    this.defaultExposureEv = 0.0,
  });

  final FocusExposureHudState hudState;
  final Uint8List previewBmpBytes;
  final bool isAutoFocus;
  final CameraLensFacing lensFacing;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final ValueChanged<double>? onUpdateSplitRatio;
  final double counterRotationTurns;
  final FramingAspectRatio framingAspectRatio;
  final AnamorphicDesqueezeFactor desqueezeFactor;
  final FramingViewMode framingViewMode;
  final double cropFactor;
  final double defaultExposureEv;

  /// When `true` (live Viewfinder when `hasManualEvOverride == false`), hides
  /// the passive top-left EV badge at rest because intrinsic stock default EV
  /// is already displayed in `TopTelemetryPlate`, while still surfacing it
  /// immediately during an active vertical EV swipe (`_isDraggingEv`).
  final bool suppressIntrinsicStockEvBadge;

  /// When `true` (live `ViewfinderWorkspace`, where `TopTelemetryPlate` and
  /// `ManualDialsStrip` already own resting EV display and 1-tap reset), hides
  /// all floating EV pills at rest (`HudExposureBiasBadge`, reticle EV pill,
  /// and tracked-subject EV pill) so EV is never duplicated on screen, while
  /// surfacing transient EV feedback during an active vertical swipe.
  final bool suppressRestingEvBadge;

  /// Whether this overlay draws the [ZoneFocusDofBadge] itself. The live
  /// viewfinder passes `false` and hands the badge to `ViewfinderCanvas`, which
  /// places it under the frame when there is room.
  final bool showZoneFocusDofBadge;

  /// Where the canvas put the lens pills; decides the gesture dead zone at
  /// the image bottom (none when the pills sit under the frame).
  final ViewfinderChromePlacement chromePlacement;
  final void Function(Offset normalizedPoint, Size viewportSize)
  onTapFocusAndMeter;
  final ValueChanged<int> onDragEvThirdStops;
  final ValueChanged<Offset>? onLongPressAeAfLock;

  /// Called with the cumulative pinch scale (1.0 at gesture start).
  final ValueChanged<double> onPinchScale;

  /// Called once when a two-finger pinch begins.
  final VoidCallback? onPinchStart;

  /// Called once when a two-finger pinch ends.
  final VoidCallback? onPinchEnd;

  /// Called with vertical mouse-wheel `scrollDelta.dy` to zoom the viewfinder smoothly.
  final ValueChanged<double>? onWheelZoom;

  /// Called with `+1` (next) or `-1` (previous) on a horizontal one-finger
  /// swipe across the image to change the film simulation.
  final ValueChanged<int>? onSwipeStock;
  final VoidCallback onToggleLoupeMagnification;
  final VoidCallback onSnapHyperfocal;
  final VoidCallback? onResetExposureBias;
  final VoidCallback? onUnlockAeAf;
  final VoidCallback? onDoubleTapZoom;

  /// Rotates a screen-space touch delta or fling velocity vector by
  /// `-counterRotationTurns * 2π` into the user's upright world frame:
  /// - `0.0` (`Deg0`): `(dx, dy)`
  /// - `-0.25` (`Deg90`): `(-dy, dx)`
  /// - `0.25` (`Deg270`): `(dy, -dx)`
  /// - `0.5` (`Deg180`): `(-dx, -dy)`
  static Offset rotateDeltaToUserFrame(
    Offset screenDelta,
    double counterRotationTurns,
  ) {
    if (counterRotationTurns == 0.0) {
      return screenDelta;
    }
    final radians = -counterRotationTurns * LayoutConstants.fullCircleRadians;
    final cosA = math.cos(radians);
    final sinA = math.sin(radians);
    return Offset(
      screenDelta.dx * cosA - screenDelta.dy * sinA,
      screenDelta.dx * sinA + screenDelta.dy * cosA,
    );
  }

  @override
  State<FocusExposureHudOverlay> createState() =>
      _FocusExposureHudOverlayState();
}

class _FocusExposureHudOverlayState extends State<FocusExposureHudOverlay>
    with SingleTickerProviderStateMixin {
  static const Duration _doubleTapMaxInterval = Duration(milliseconds: 300);
  static const double _doubleTapMaxDistance = 48.0;
  static const Duration _reticleHoldAndFadeDuration = Duration(
    milliseconds: LayoutConstants.focusReticleHoldAndFadeDurationMs,
  );
  static const double _reticleRestingOpacity =
      LayoutConstants.focusReticleRestingOpacity;
  static const double _reticleFadeCurveStart =
      LayoutConstants.focusReticleFadeCurveStart;
  static const Alignment _overFrameLoupeAlignment = Alignment(0.0, -0.38);
  static const double _pinchScaleStartSlop = 0.03;
  static const double _pinchScaleUpdateDeltaSlop = 0.0015;
  static const int _maxTrackedPointers = 32;

  late final AnimationController _reticleFadeController;
  late final Animation<double> _reticleOpacityAnimation;

  double _dragAccumulatedDy = 0.0;
  double _lastPinchScale = 1.0;
  bool _pinchActive = false;
  double _dragAccumulatedDx = 0.0;
  double _dragTotalDy = 0.0;
  int _dragStockStepsFired = 0;
  Axis? _dragAxis;
  bool _isDraggingEv = false;
  int _dragEvThirdStops = 0;
  int? _settledTapSequence;
  Offset? _settledReticleNormalized;

  /// Travel in logical pixels before a single-finger drag locks to an axis.
  static const double _axisLockSlopPx = 14.0;

  int _activePointerCount = 0;
  bool _gestureHadMultiTouch = false;
  Duration _latestPointerUpTimeStamp = Duration.zero;
  Duration? _lastTapUpTimeStamp;
  Offset? _lastTapUpPosition;

  @override
  void initState() {
    super.initState();
    _reticleFadeController = AnimationController(
      vsync: this,
      duration: _reticleHoldAndFadeDuration,
    );
    _reticleOpacityAnimation =
        Tween<double>(begin: 1.0, end: _reticleRestingOpacity).animate(
          CurvedAnimation(
            parent: _reticleFadeController,
            curve: const Interval(
              _reticleFadeCurveStart,
              1.0,
              curve: Curves.easeOutCubic,
            ),
          ),
        );
    _syncReticleFadeWithHud(null, widget.hudState);
  }

  @override
  void didUpdateWidget(covariant FocusExposureHudOverlay oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.hudState.exposureBiasEv != widget.hudState.exposureBiasEv) {
      _dragEvThirdStops = evBiasToThirdStops(widget.hudState.exposureBiasEv);
    }
    _syncReticleFadeWithHud(oldWidget.hudState, widget.hudState);
  }

  static bool _isAfSettled(FocusExposureHudState hud) {
    if (hud.hardwareAfState == HardwareAfState.activeScan) {
      return false;
    }
    return hud.afLocked ||
        hud.spotMeterOnly ||
        hud.hardwareAfState.isFocused ||
        hud.afFailed ||
        hud.hardwareAfState.isFailedOrUnfocused;
  }

  void _resetReticleFadeToVisible() {
    _settledTapSequence = null;
    _settledReticleNormalized = null;
    if (_reticleFadeController.value != 0.0 ||
        _reticleFadeController.isAnimating) {
      _reticleFadeController.reset();
    }
  }

  void _syncReticleFadeWithHud(
    FocusExposureHudState? prev,
    FocusExposureHudState next, {
    bool forceRestart = false,
  }) {
    final reticleNorm = next.focusReticleNormalized;
    if (reticleNorm == null ||
        next.aeAfLocked ||
        _isDraggingEv ||
        next.hardwareAfState == HardwareAfState.activeScan) {
      _resetReticleFadeToVisible();
      return;
    }
    final isNewTap =
        prev == null ||
        prev.focusReticleNormalized != reticleNorm ||
        prev.focusTapSequence != next.focusTapSequence;
    if (isNewTap || forceRestart) {
      _settledTapSequence = null;
      _settledReticleNormalized = null;
    }
    // Once a tap has settled and started (or completed) its 2.5 s auto-fade,
    // ignore passive continuous-AF background trims on the same tap so the
    // visual reticle fades cleanly to 0.0 and stays clear while hardware focus
    // remains held underneath.
    final alreadyFadingOrCleared =
        _settledTapSequence == next.focusTapSequence &&
        _settledReticleNormalized == reticleNorm;
    if (alreadyFadingOrCleared && prev != null && !prev.aeAfLocked) {
      return;
    }
    if (!_isAfSettled(next)) {
      _resetReticleFadeToVisible();
      return;
    }
    _settledTapSequence = next.focusTapSequence;
    _settledReticleNormalized = reticleNorm;
    _reticleFadeController.forward(from: 0.0);
  }

  @override
  void dispose() {
    _reticleFadeController.dispose();
    super.dispose();
  }

  bool get _hasActiveAspectGate =>
      widget.framingAspectRatio != FramingAspectRatio.openGate &&
      widget.framingAspectRatio.targetAspect > 0.0;

  Rect? _resolveActiveFramingGateRect(Size size) {
    if (!_hasActiveAspectGate || size.width <= 0.0 || size.height <= 0.0) {
      return null;
    }
    final gate = ViewfinderGridPainter.computeFramingGuideRect(
      size: size,
      framingAspectRatio: widget.framingAspectRatio,
      framingViewMode: widget.framingViewMode,
      cropFactor: widget.cropFactor,
      desqueezeFactor: widget.desqueezeFactor,
      baseOrientationTurns: widget.counterRotationTurns,
    ).intersect(Offset.zero & size);
    return (gate.width > 0.0 && gate.height > 0.0) ? gate : null;
  }

  /// Canonical screen-space `[0..1]` tap normalization (`A2`, `AF-02`):
  /// `(0.0, 0.0)` is always top-left and `(1.0, 1.0)` is always bottom-right on screen
  /// for both rear and front cameras; Rust `mapViewPointToSensor` performs the single
  /// horizontal mirror into sensor active-array space when `lensFacing == front`.
  ///
  /// When a still framing mask (e.g. `65:24`, `4:5`, `1:1`) is active, clamps
  /// taps into the active [ViewfinderGridPainter.computeFramingGuideRect] so
  /// tapping the darkened letterbox never places AF outside the framed gate.
  Offset _normalizeOffset(Offset localPosition, Size size) {
    final w = size.width > 0 ? size.width : 1.0;
    final h = size.height > 0 ? size.height : 1.0;
    final gate = _resolveActiveFramingGateRect(size);
    final clampedX = gate != null
        ? localPosition.dx.clamp(gate.left, gate.right)
        : localPosition.dx.clamp(0.0, w);
    final clampedY = gate != null
        ? localPosition.dy.clamp(gate.top, gate.bottom)
        : localPosition.dy.clamp(0.0, h);
    return Offset(
      (clampedX / w).clamp(0.0, 1.0),
      (clampedY / h).clamp(0.0, 1.0),
    );
  }

  @override
  Widget build(BuildContext context) {
    final hud = widget.hudState;
    return LayoutBuilder(
      builder: (context, constraints) {
        final viewportSize = Size(
          constraints.maxWidth > 0
              ? constraints.maxWidth
              : LayoutConstants.darkroomFallbackViewportWidth,
          constraints.maxHeight > 0
              ? constraints.maxHeight
              : LayoutConstants.darkroomFallbackViewportHeight,
        );
        final reticleNorm = hud.focusReticleNormalized;
        final tracked = hud.trackedSubject;
        final showTrackedBox =
            widget.isAutoFocus &&
            !hud.spotMeterOnly &&
            hud.afTrackingMode.isEnabled &&
            tracked != null &&
            tracked.trackingLocked;

        final suppressEvAtRest =
            widget.suppressRestingEvBadge ||
            widget.suppressIntrinsicStockEvBadge;
        final showEvPill =
            (!suppressEvAtRest || _isDraggingEv) &&
            FocusExposureHudWidgetConstants.shouldShowStandaloneEvBadge(
              hud,
              isDraggingEv: _isDraggingEv,
            );
        final resetCallback = widget.suppressRestingEvBadge
            ? null
            : widget.onResetExposureBias;
        final activeCropRect = _resolveActiveCropRect(viewportSize);
        final activeFramingGate = _resolveActiveFramingGateRect(viewportSize);

        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            _buildGestureLayer(
              viewportSize,
              overlayChild: Stack(
                fit: StackFit.expand,
                clipBehavior: Clip.none,
                children: <Widget>[
                  if (showTrackedBox)
                    TrackedSubjectOverlayWidget(
                      tracked: tracked,
                      viewportSize: viewportSize,
                      hud: hud,
                      lensFacing: widget.lensFacing,
                      chromePlacement: widget.chromePlacement,
                      counterRotationTurns: widget.counterRotationTurns,
                      isDraggingEv: _isDraggingEv,
                      suppressRestingEvBadge: suppressEvAtRest,
                    )
                  else if (reticleNorm != null)
                    FocusReticleOverlayWidget(
                      reticleNorm: reticleNorm,
                      viewportSize: viewportSize,
                      hud: hud,
                      lensFacing: widget.lensFacing,
                      chromePlacement: widget.chromePlacement,
                      counterRotationTurns: widget.counterRotationTurns,
                      opacityAnimation: _reticleOpacityAnimation,
                      isDraggingEv: _isDraggingEv,
                      suppressRestingEvBadge: suppressEvAtRest,
                      onResetExposureBias: resetCallback,
                      defaultExposureEv: widget.defaultExposureEv,
                      activeFramingGateRect: activeFramingGate,
                    )
                  else if (showEvPill)
                    HudExposureBiasBadge(
                      hud: hud,
                      counterRotationTurns: widget.counterRotationTurns,
                      activeCropRect: activeCropRect,
                      onResetExposureBias: resetCallback,
                      defaultExposureEv: widget.defaultExposureEv,
                    ),
                  if (hud.aeAfLocked)
                    HudAeAfLockBadge(
                      counterRotationTurns: widget.counterRotationTurns,
                      onUnlockAeAf: widget.onUnlockAeAf,
                    ),
                ],
              ),
            ),
            if (hud.cameraShakeWarning)
              HudShakeWarningBadge(
                counterRotationTurns: widget.counterRotationTurns,
              ),
            if (hud.isMfDialActive)
              Align(
                alignment:
                    widget.chromePlacement ==
                        ViewfinderChromePlacement.overFrame
                    ? _overFrameLoupeAlignment
                    : Alignment.center,
                child: FocusLoupeWindowWidget(
                  hud: hud,
                  previewBmpBytes: widget.previewBmpBytes,
                  lensFacing: widget.lensFacing,
                  onToggleLoupeMagnification: widget.onToggleLoupeMagnification,
                ),
              ),
            if (widget.showZoneFocusDofBadge) _buildZoneFocusDofBadge(hud),
          ],
        );
      },
    );
  }

  Rect _resolveActiveCropRect(Size viewportSize) {
    if (widget.framingViewMode != FramingViewMode.frameLines ||
        viewportSize.width <= 0.0 ||
        viewportSize.height <= 0.0) {
      return Offset.zero & viewportSize;
    }
    return ViewfinderGridPainter.computeFramingGuideRect(
      size: viewportSize,
      framingAspectRatio: widget.framingAspectRatio,
      framingViewMode: widget.framingViewMode,
      cropFactor: widget.cropFactor,
      desqueezeFactor: widget.desqueezeFactor,
      baseOrientationTurns: widget.counterRotationTurns,
    );
  }

  void _handleTapUp(TapUpDetails details, Size viewportSize) {
    final prevTime = _lastTapUpTimeStamp;
    final prevPos = _lastTapUpPosition;
    final dt = prevTime != null ? (_latestPointerUpTimeStamp - prevTime) : null;
    if (widget.onDoubleTapZoom != null &&
        dt != null &&
        dt >= Duration.zero &&
        dt <= _doubleTapMaxInterval &&
        prevPos != null &&
        (details.localPosition - prevPos).distance <= _doubleTapMaxDistance) {
      _lastTapUpTimeStamp = null;
      _lastTapUpPosition = null;
      widget.onDoubleTapZoom!();
      return;
    }
    _lastTapUpTimeStamp = _latestPointerUpTimeStamp;
    _lastTapUpPosition = details.localPosition;
    final norm = _normalizeOffset(details.localPosition, viewportSize);
    widget.onTapFocusAndMeter(norm, viewportSize);
  }

  void _handleScaleUpdate(ScaleUpdateDetails details, Size viewportSize) {
    if (details.pointerCount >= 2 ||
        _activePointerCount >= 2 ||
        (details.scale - 1.0).abs() > _pinchScaleStartSlop) {
      if (!_pinchActive) {
        _pinchActive = true;
        widget.onPinchStart?.call();
      }
      _gestureHadMultiTouch = true;
      _dragAccumulatedDy = 0.0;
      if ((details.scale - _lastPinchScale).abs() >
          _pinchScaleUpdateDeltaSlop) {
        _lastPinchScale = details.scale;
        widget.onPinchScale(details.scale);
      }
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

    final canDragHorizontally =
        widget.onSwipeStock != null ||
        (widget.splitCompareEnabled && widget.onUpdateSplitRatio != null);
    // Lock the gesture to one axis in the photographer's world-upright frame
    // so swiping up/down always adjusts brightness (exposure compensation)
    // regardless of device rotation or A/B split-compare state.
    if (_dragAxis == null &&
        (_dragAccumulatedDx.abs() > _axisLockSlopPx ||
            _dragTotalDy.abs() > _axisLockSlopPx)) {
      if (canDragHorizontally &&
          _dragAccumulatedDx.abs() >
              _dragTotalDy.abs() * LayoutConstants.gestureDominanceRatio) {
        _dragAxis = Axis.horizontal;
        _dragAccumulatedDy = 0.0;
      } else {
        _dragAxis = Axis.vertical;
        if (!_isDraggingEv) {
          setState(() {
            _isDraggingEv = true;
            _resetReticleFadeToVisible();
          });
        }
      }
    }
    if (_dragAxis == Axis.horizontal) {
      if (widget.splitCompareEnabled && widget.onUpdateSplitRatio != null) {
        final w = viewportSize.width > 0
            ? viewportSize.width
            : LayoutConstants.darkroomFallbackViewportWidth;
        final isPortraitAxis =
            (widget.counterRotationTurns * _halfTurnsPerFullTurn)
                .round()
                .isEven;
        if (isPortraitAxis) {
          widget.onUpdateSplitRatio!(details.localFocalPoint.dx / w);
        } else {
          widget.onUpdateSplitRatio!(
            widget.splitCompareRatio + uprightDelta.dx / w,
          );
        }
        return;
      }
      if (_dragStockStepsFired == 0 &&
          _dragAccumulatedDx.abs() >=
              LayoutConstants.stockSwipeStepDistancePx) {
        // Swipe left (finger moves left in user upright frame) = next stock.
        final stepDirection = _dragAccumulatedDx < 0 ? 1 : -1;
        _dragStockStepsFired = 1;
        widget.onSwipeStock?.call(stepDirection);
      }
      return;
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
      widget.onDragEvThirdStops(resolved.thirdStops);
    }
  }

  void _handlePointerDown(PointerDownEvent _) {
    _activePointerCount += 1;
    if (_activePointerCount >= 2) {
      _gestureHadMultiTouch = true;
      _lastTapUpTimeStamp = null;
      _lastTapUpPosition = null;
    } else {
      _gestureHadMultiTouch = false;
    }
  }

  void _handleScaleStart(ScaleStartDetails details) {
    _dragAccumulatedDy = 0.0;
    _lastPinchScale = 1.0;
    _pinchActive = false;
    _dragAccumulatedDx = 0.0;
    _dragTotalDy = 0.0;
    _dragStockStepsFired = 0;
    _dragAxis = null;
    _dragEvThirdStops = evBiasToThirdStops(widget.hudState.exposureBiasEv);
    if (details.pointerCount >= 2 || _activePointerCount >= 2) {
      _gestureHadMultiTouch = true;
    }
  }

  void _handleScaleEnd(ScaleEndDetails details) {
    if (_pinchActive) {
      _pinchActive = false;
      widget.onPinchEnd?.call();
    }
    if (!_gestureHadMultiTouch &&
        _activePointerCount <= 1 &&
        !widget.splitCompareEnabled &&
        widget.onSwipeStock != null) {
      final userVelocity = FocusExposureHudOverlay.rotateDeltaToUserFrame(
        details.velocity.pixelsPerSecond,
        widget.counterRotationTurns,
      );
      final vx = userVelocity.dx;
      final vy = userVelocity.dy;
      final isHorizontalDominant =
          vx.abs() > vy.abs() * LayoutConstants.gestureDominanceRatio;
      if (isHorizontalDominant &&
          _dragAxis != Axis.vertical &&
          _dragStockStepsFired == 0 &&
          vx.abs() >= LayoutConstants.stockSwipeFlingMinVelocityPxPerSec) {
        final stepDirection = vx < 0 ? 1 : -1;
        _dragStockStepsFired = 1;
        widget.onSwipeStock!(stepDirection);
      }
    }
    if (_isDraggingEv) {
      setState(() => _isDraggingEv = false);
      _syncReticleFadeWithHud(
        widget.hudState,
        widget.hudState,
        forceRestart: true,
      );
    }
    _dragAxis = null;
    _dragStockStepsFired = 0;
    _dragAccumulatedDx = 0.0;
    _dragTotalDy = 0.0;
  }

  Widget _buildGestureLayer(Size viewportSize, {required Widget overlayChild}) {
    return Positioned(
      left: 0,
      right: 0,
      top: 0,
      bottom: widget.chromePlacement.imageBottomInset,
      child: Listener(
        behavior: HitTestBehavior.translucent,
        onPointerSignal: (event) {
          final onWheel = widget.onWheelZoom;
          if (event is PointerScrollEvent &&
              onWheel != null &&
              event.scrollDelta.dy != 0.0) {
            GestureBinding.instance.pointerSignalResolver.register(event, (
              resolvedEvent,
            ) {
              if (mounted && resolvedEvent is PointerScrollEvent) {
                onWheel(resolvedEvent.scrollDelta.dy);
              }
            });
          }
        },
        onPointerDown: _handlePointerDown,
        onPointerUp: (event) {
          _latestPointerUpTimeStamp = event.timeStamp;
          _activePointerCount = (_activePointerCount - 1).clamp(
            0,
            _maxTrackedPointers,
          );
          if (_activePointerCount == 0 && _gestureHadMultiTouch) {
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
            if (_isDraggingEv) {
              setState(() => _isDraggingEv = false);
              _syncReticleFadeWithHud(
                widget.hudState,
                widget.hudState,
                forceRestart: true,
              );
            }
          }
          _lastTapUpTimeStamp = null;
          _lastTapUpPosition = null;
        },
        child: RawGestureDetector(
          key: FilmicViewfinderKeys.focusExposureHudGestureArea,
          behavior: HitTestBehavior.translucent,
          gestures: _gestureRecognizers(
            viewportSize,
            MediaQuery.maybeGestureSettingsOf(context),
          ),
          child: overlayChild,
        ),
      ),
    );
  }

  /// Tap (focus/meter, double-tap zoom), multi-touch-aware long press
  /// (`AE·AF L`), and scale (pinch zoom, EV and stock swipes) recognizers.
  Map<Type, GestureRecognizerFactory> _gestureRecognizers(
    Size viewportSize,
    DeviceGestureSettings? gestureSettings,
  ) => <Type, GestureRecognizerFactory>{
    TapGestureRecognizer:
        GestureRecognizerFactoryWithHandlers<TapGestureRecognizer>(
          () => TapGestureRecognizer(debugOwner: this),
          // `gestureSettings` goes first: a trailing cascade after an arrow-bodied handler
          // would be parsed into that handler's (void) body.
          (instance) => instance
            ..gestureSettings = gestureSettings
            ..onTapUp = (details) => _handleTapUp(details, viewportSize),
        ),
    if (widget.onLongPressAeAfLock case final onLongPress?)
      SingleTouchLongPressGestureRecognizer:
          GestureRecognizerFactoryWithHandlers<
            SingleTouchLongPressGestureRecognizer
          >(
            () => SingleTouchLongPressGestureRecognizer(debugOwner: this),
            (instance) => instance
              ..gestureSettings = gestureSettings
              ..onLongPressStart = (details) {
                if (_activePointerCount >= 2 || _gestureHadMultiTouch) {
                  return;
                }
                final norm = _normalizeOffset(
                  details.localPosition,
                  viewportSize,
                );
                onLongPress(norm);
              },
          ),
    ScaleGestureRecognizer:
        GestureRecognizerFactoryWithHandlers<ScaleGestureRecognizer>(
          () => ScaleGestureRecognizer(debugOwner: this),
          (instance) => instance
            ..gestureSettings = gestureSettings
            ..onStart = _handleScaleStart
            ..onEnd = _handleScaleEnd
            ..onUpdate = (details) => _handleScaleUpdate(details, viewportSize),
        ),
  };

  Widget _buildZoneFocusDofBadge(FocusExposureHudState hud) {
    return Positioned(
      left: LayoutConstants.space12,
      bottom: LayoutConstants.zoneFocusDofBadgeBottom,
      child: ZoneFocusDofBadge(
        dofZone: hud.dofZone,
        isAutoFocus: widget.isAutoFocus,
        counterRotationTurns: widget.counterRotationTurns,
        onSnapHyperfocal: widget.onSnapHyperfocal,
      ),
    );
  }
}
