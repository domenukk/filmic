import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../rust/recipe.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import '../film_lab/film_lab_interactive_edit_scope.dart';
import 'speed_key_target.dart';

/// Signal incremented when an unscrubbed `F` tap toggles Film Lab chrome.
final ValueNotifier<int> filmLabChromeToggleSignal = ValueNotifier<int>(0);

/// Signal incremented when `Escape` is pressed in the Viewfinder to dismiss
/// open transient panels, live scopes, or overlays cleanly.
final ValueNotifier<int> viewfinderDismissPanelSignal = ValueNotifier<int>(0);

/// Immutable HUD view snapshot for an active hold-key Speed Key scrub session.
@immutable
final class SpeedKeyScrubSnapshot {
  const SpeedKeyScrubSnapshot({
    required this.target,
    required this.currentValue,
    required this.normalizedValue,
    required this.formattedValue,
    required this.isFineMode,
    required this.didScrub,
    this.originNormalized,
  });

  final SpeedKeyTarget target;
  final double currentValue;
  final double normalizedValue;
  final String formattedValue;
  final bool isFineMode;
  final bool didScrub;
  final double? originNormalized;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is SpeedKeyScrubSnapshot &&
          other.target == target &&
          other.currentValue == currentValue &&
          other.normalizedValue == normalizedValue &&
          other.formattedValue == formattedValue &&
          other.isFineMode == isFineMode &&
          other.didScrub == didScrub &&
          other.originNormalized == originNormalized;

  @override
  int get hashCode => Object.hash(
        target,
        currentValue,
        normalizedValue,
        formattedValue,
        isFineMode,
        didScrub,
        originNormalized,
      );
}

/// Conflict-free Hold-Key + Mouse-Drag / Scroll-Wheel Speed-Edit state machine
/// for `FilmLab` and `Viewfinder`, preserving 100% single-tap backwards
/// compatibility on unscrubbed `KeyUpEvent`.
class SpeedKeyScrubController extends ChangeNotifier {
  SpeedKeyScrubController({
    required this.readStudioState,
    required this.readController,
    required this.isEligibleContext,
    required this.onNavigateWorkspace,
  });

  static final Set<SpeedKeyScrubController> _attachedControllers =
      <SpeedKeyScrubController>{};

  /// True while at least one [FilmicStudioShell] owns Speed Key arbitration.
  static bool get hasActiveShellHandler => _attachedControllers.isNotEmpty;

  /// Cancels any active Speed Key hold across all attached studio shells.
  static void cancelAllActiveHolds() {
    for (final controller in _attachedControllers.toList()) {
      controller.cancelActiveHold();
    }
  }

  /// Workspaces where Hold-Key Speed Keys are enabled.
  static bool isSpeedKeyWorkspace(WorkspaceTab tab) => switch (tab) {
        WorkspaceTab.filmLab || WorkspaceTab.viewfinder => true,
        WorkspaceTab.darkroom || WorkspaceTab.diagnostics => false,
      };

  final FilmicStudioState Function() readStudioState;
  final FilmicStudioController Function() readController;
  final bool Function() isEligibleContext;
  final ValueChanged<WorkspaceTab> onNavigateWorkspace;

  static const Duration _doubleTapResetMaxInterval =
      Duration(milliseconds: 300);
  static const double _doubleTapResetMaxDistanceDp = 24.0;

  bool _attached = false;
  SpeedKeyTarget? _activeTarget;
  PhysicalKeyboardKey? _activeHoldPhysicalKey;
  WorkspaceTab? _holdWorkspace;
  bool _didScrub = false;
  bool _shiftSeenDuringHold = false;
  bool _ownsInteractiveEdit = false;
  bool _isFineMode = false;
  int? _activePointerId;
  Offset? _pointerDownPos;
  Offset? _lastPointerPos;
  bool _slopCleared = false;
  Duration? _lastPrimaryTapUpTimeStamp;
  Offset? _lastPrimaryTapUpPosition;
  KeyEvent? _lastProcessedKeyEvent;
  bool _lastProcessedResult = false;

  /// Currently held [SpeedKeyTarget], or `null` when idle.
  SpeedKeyTarget? get activeTarget => _activeTarget;

  /// True while any Speed Key is actively held down.
  bool get isHoldingKey => _activeTarget != null;

  /// True once the current hold has scrubbed via drag, wheel, or reset.
  bool get didScrub => _didScrub;

  /// True while `Shift` precision (`0.1×`) is active during a hold.
  bool get isFineMode => _isFineMode;

  /// Registers this controller as an active shell arbiter.
  void attach() {
    if (_attached) {
      return;
    }
    _attached = true;
    _attachedControllers.add(this);
  }

  /// Detaches this controller and tears down any in-flight scrub session.
  void detach() {
    cancelActiveHold();
    if (_attached) {
      _attached = false;
      _attachedControllers.remove(this);
    }
  }

  @override
  void dispose() {
    detach();
    super.dispose();
  }

  /// Produces the current immutable HUD snapshot for [recipe], or `null` when idle.
  SpeedKeyScrubSnapshot? snapshotFor(FilmRecipe recipe) {
    final target = _activeTarget;
    if (target == null) {
      return null;
    }
    final state = readStudioState();
    final baseline = readController().activeFilmSimBaselineRecipe;
    final pushPullOffset = state.filmLabGradesSelectedPhoto
        ? 0.0
        : state.activePushPullStop.exposureEvOffset;
    final value = target.readValue(recipe);
    return SpeedKeyScrubSnapshot(
      target: target,
      currentValue: value,
      normalizedValue: target.normalizedValue(recipe),
      formattedValue: target.formatValue(value),
      isFineMode: _isFineMode,
      didScrub: _didScrub,
      originNormalized: target.originNormalizedFor(
        baseline,
        exposurePushPullOffset: pushPullOffset,
      ),
    );
  }

  /// Synchronizes workspace changes, cancelling any held key if the user leaves
  /// the workspace where the hold began.
  void syncActiveWorkspace(WorkspaceTab activeWorkspace) {
    if (_activeTarget != null && _holdWorkspace != activeWorkspace) {
      cancelActiveHold();
    }
  }

  /// Cancels any active Speed Key hold on blur, lifecycle pause, Escape, or
  /// route transition without triggering a tap-release shortcut.
  void cancelActiveHold() {
    final hadTarget = _activeTarget != null;
    _activeTarget = null;
    _activeHoldPhysicalKey = null;
    _holdWorkspace = null;
    _didScrub = false;
    _shiftSeenDuringHold = false;
    _isFineMode = false;
    _resetPointerTracking();
    _clearDoubleTapTracking();
    _endInteractiveEditIfOwned();
    if (hadTarget) {
      notifyListeners();
    }
  }

  /// Handles hardware keyboard events ahead of `CallbackShortcuts`.
  ///
  /// Returns `true` when the event was consumed by Speed Key arbitration.
  bool handleKeyEvent(KeyEvent event) {
    if (identical(event, _lastProcessedKeyEvent)) {
      return _lastProcessedResult;
    }
    final handled = _processKeyEvent(event);
    _lastProcessedKeyEvent = event;
    _lastProcessedResult = handled;
    return handled;
  }

  bool _processKeyEvent(KeyEvent event) {
    if (!isEligibleContext()) {
      cancelActiveHold();
      return false;
    }
    final studioState = readStudioState();
    final workspace = studioState.activeWorkspace;
    if (!isSpeedKeyWorkspace(workspace)) {
      cancelActiveHold();
      return false;
    }
    if (_activeTarget != null && _holdWorkspace != workspace) {
      cancelActiveHold();
    }

    final logicalKey = event.logicalKey;
    if (_isShiftKey(logicalKey)) {
      if (_activeTarget != null) {
        _shiftSeenDuringHold = true;
        final nextFine = HardwareKeyboard.instance.isShiftPressed;
        if (nextFine != _isFineMode) {
          _isFineMode = nextFine;
          notifyListeners();
        }
      }
      return false;
    }

    if (_activeTarget != null && HardwareKeyboard.instance.isShiftPressed) {
      _shiftSeenDuringHold = true;
    }

    final hasBlockingModifier = HardwareKeyboard.instance.isControlPressed ||
        HardwareKeyboard.instance.isAltPressed ||
        HardwareKeyboard.instance.isMetaPressed;
    if (hasBlockingModifier) {
      if (_activeTarget != null) {
        cancelActiveHold();
      }
      return false;
    }

    final active = _activeTarget;
    if (active != null) {
      if (event is KeyDownEvent && logicalKey == LogicalKeyboardKey.escape) {
        cancelActiveHold();
        return true;
      }
      if (_isResetKey(event)) {
        if (event is KeyDownEvent) {
          _resetActiveTargetToBaseline();
        }
        return true;
      }
      if (active.matchesKeyEvent(
        event,
        activePhysicalKey: _activeHoldPhysicalKey,
      )) {
        if (event is KeyRepeatEvent || event is KeyDownEvent) {
          return true;
        }
        if (event is KeyUpEvent) {
          _completeHoldAndMaybeRunTapAction(studioState);
          return true;
        }
      }
    }

    if (event is KeyDownEvent) {
      final target = SpeedKeyTarget.fromKeyEvent(event);
      if (target == null) {
        return false;
      }
      if (_activeTarget != null) {
        _resetPointerTracking();
        _clearDoubleTapTracking();
        _endInteractiveEditIfOwned();
      }
      final shiftPressed = HardwareKeyboard.instance.isShiftPressed;
      _activeTarget = target;
      _activeHoldPhysicalKey = event.physicalKey;
      _holdWorkspace = workspace;
      _didScrub = false;
      _shiftSeenDuringHold = shiftPressed;
      _isFineMode = shiftPressed;
      _resetPointerTracking();
      _clearDoubleTapTracking();
      notifyListeners();
      return true;
    }

    return false;
  }

  /// Records pointer-down anchor for drag scrubbing, or resets to baseline on
  /// secondary-button (right-click) press while a Speed Key is held.
  void handlePointerDown(PointerDownEvent event) {
    if (_activeTarget == null) {
      return;
    }
    if ((event.buttons & kSecondaryMouseButton) != 0) {
      _clearDoubleTapTracking();
      _resetPointerTracking();
      _resetActiveTargetToBaseline();
      return;
    }
    _activePointerId = event.pointer;
    _pointerDownPos = event.position;
    _lastPointerPos = event.position;
    _slopCleared = false;
  }

  /// Applies continuous pointer drag deltas (`dx` or `-dy`) live mid-drag.
  void handlePointerMove(PointerMoveEvent event) {
    final target = _activeTarget;
    if (target == null || !event.down) {
      return;
    }
    if (_activePointerId == null) {
      _activePointerId = event.pointer;
      _pointerDownPos = event.position;
      _lastPointerPos = event.position;
      _slopCleared = false;
      return;
    }
    if (event.pointer != _activePointerId) {
      return;
    }
    final downPos = _pointerDownPos ?? event.position;
    if (!_slopCleared) {
      final totalOffset = event.position - downPos;
      if (totalOffset.distance < LayoutConstants.speedKeyDragSlopDp) {
        return;
      }
      _slopCleared = true;
      _clearDoubleTapTracking();
    }
    final lastPos = _lastPointerPos ?? downPos;
    final dx = event.position.dx - lastPos.dx;
    final dy = event.position.dy - lastPos.dy;
    _lastPointerPos = event.position;
    final dominantDelta = dx.abs() >= dy.abs() ? dx : -dy;
    if (dominantDelta == 0.0) {
      return;
    }
    _syncShiftFineMode();
    final fineScale =
        _isFineMode ? LayoutConstants.speedKeyFineMultiplier : 1.0;
    final deltaNorm =
        (dominantDelta * fineScale) / LayoutConstants.speedKeyFullRangeDragDp;
    _applyValueDelta(deltaNorm * target.span);
  }

  /// Clears pointer drag tracking on pointer release, resetting to baseline
  /// when two primary taps/clicks occur within the double-tap window.
  void handlePointerUp(PointerUpEvent event) {
    if (event.pointer != _activePointerId) {
      return;
    }
    final wasTap = !_slopCleared;
    _resetPointerTracking();
    if (!wasTap || _activeTarget == null) {
      _clearDoubleTapTracking();
      return;
    }
    final prevTime = _lastPrimaryTapUpTimeStamp;
    final prevPos = _lastPrimaryTapUpPosition;
    if (prevTime != null &&
        prevPos != null &&
        event.timeStamp >= prevTime &&
        (event.timeStamp - prevTime) <= _doubleTapResetMaxInterval &&
        (event.position - prevPos).distance <= _doubleTapResetMaxDistanceDp) {
      _clearDoubleTapTracking();
      _resetActiveTargetToBaseline();
    } else {
      _lastPrimaryTapUpTimeStamp = event.timeStamp;
      _lastPrimaryTapUpPosition = event.position;
    }
  }

  /// Clears pointer drag tracking on pointer cancellation.
  void handlePointerCancel(PointerCancelEvent event) {
    if (event.pointer == _activePointerId) {
      _resetPointerTracking();
      _clearDoubleTapTracking();
    }
  }

  void _clearDoubleTapTracking() {
    _lastPrimaryTapUpTimeStamp = null;
    _lastPrimaryTapUpPosition = null;
  }

  /// Steps the active Speed Key parameter via mouse scroll wheel while held.
  void handlePointerSignal(PointerSignalEvent event) {
    if (_activeTarget == null || event is! PointerScrollEvent) {
      return;
    }
    final rawDelta = event.scrollDelta.dy != 0.0
        ? -event.scrollDelta.dy
        : event.scrollDelta.dx;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(
      event,
      (resolved) {
        final active = _activeTarget;
        if (active == null || resolved is! PointerScrollEvent) {
          return;
        }
        final resolvedDelta = resolved.scrollDelta.dy != 0.0
            ? -resolved.scrollDelta.dy
            : resolved.scrollDelta.dx;
        if (resolvedDelta == 0.0) {
          return;
        }
        final direction = resolvedDelta > 0.0 ? 1.0 : -1.0;
        _syncShiftFineMode();
        final fineScale =
            _isFineMode ? LayoutConstants.speedKeyFineMultiplier : 1.0;
        _applyValueDelta(direction * active.wheelStep * fineScale);
      },
    );
  }

  void _syncShiftFineMode() {
    final shiftPressed = HardwareKeyboard.instance.isShiftPressed;
    if (shiftPressed) {
      _shiftSeenDuringHold = true;
    }
    _isFineMode = shiftPressed;
  }

  void _applyValueDelta(double deltaValue) {
    final target = _activeTarget;
    if (target == null) {
      return;
    }
    _didScrub = true;
    _beginInteractiveEditIfNeeded();
    final state = readStudioState();
    final controller = readController();
    final currentValue = target.readValue(state.activeRecipe);
    final nextValue =
        (currentValue + deltaValue).clamp(target.minValue, target.maxValue);
    if ((nextValue - currentValue).abs() >
        LayoutConstants.microFloatComparisonEpsilon) {
      if (target == SpeedKeyTarget.exposure) {
        controller.setExposureCompensation(nextValue);
      } else {
        controller.updateRecipe(
          target.writeValue(state.activeRecipe, nextValue),
        );
      }
    }
    notifyListeners();
  }

  void _resetActiveTargetToBaseline() {
    final target = _activeTarget;
    if (target == null) {
      return;
    }
    _didScrub = true;
    final state = readStudioState();
    final controller = readController();
    final baseline = controller.activeFilmSimBaselineRecipe;
    final pushPullOffset = state.filmLabGradesSelectedPhoto
        ? 0.0
        : state.activePushPullStop.exposureEvOffset;
    final resetRecipe = target.resetToBaseline(
      state.activeRecipe,
      baseline,
      exposurePushPullOffset: pushPullOffset,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    controller.updateRecipe(
      resetRecipe,
      historyLabel:
          '${StringConstants.speedKeyResetHistoryPrefix}${target.label}',
    );
    notifyListeners();
  }

  void _completeHoldAndMaybeRunTapAction(FilmicStudioState state) {
    final target = _activeTarget;
    final workspace = _holdWorkspace ?? state.activeWorkspace;
    final wasScrubbed = _didScrub;
    final shiftWasInvolved =
        _shiftSeenDuringHold || HardwareKeyboard.instance.isShiftPressed;
    _activeTarget = null;
    _activeHoldPhysicalKey = null;
    _holdWorkspace = null;
    _didScrub = false;
    _shiftSeenDuringHold = false;
    _isFineMode = false;
    _resetPointerTracking();
    _clearDoubleTapTracking();
    _endInteractiveEditIfOwned();
    notifyListeners();
    if (target == null || wasScrubbed || shiftWasInvolved) {
      return;
    }
    _dispatchSingleTapAction(target, workspace, state);
  }

  void _dispatchSingleTapAction(
    SpeedKeyTarget target,
    WorkspaceTab workspace,
    FilmicStudioState state,
  ) {
    final controller = readController();
    switch (target) {
      case SpeedKeyTarget.exposure:
        if (workspace == WorkspaceTab.filmLab) {
          controller.selectFilmLabSection(FilmLabSection.filmStocks);
        } else if (state.canUseRawCaptureModes) {
          controller.selectCaptureMode(CaptureMode.singleRawDng);
        }
      case SpeedKeyTarget.contrast:
        if (workspace == WorkspaceTab.filmLab) {
          controller.selectFilmLabSection(FilmLabSection.toneCurves);
        } else {
          controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
        }
      case SpeedKeyTarget.temperature:
        if (workspace == WorkspaceTab.filmLab) {
          controller.selectFilmLabSection(FilmLabSection.hslColorMixer);
        } else if (state.canUseRawCaptureModes) {
          controller.selectCaptureMode(CaptureMode.burstStack4x);
        }
      case SpeedKeyTarget.tint:
        if (workspace == WorkspaceTab.filmLab) {
          controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        } else if (state.canUseRawCaptureModes) {
          controller.selectCaptureMode(CaptureMode.bracketHdr3x);
        }
      case SpeedKeyTarget.highlightRolloff:
        break;
      case SpeedKeyTarget.shadowLift:
        controller.cycleScopeDisplayMode();
      case SpeedKeyTarget.hdToe:
        controller.cycleBleachBypassMode();
      case SpeedKeyTarget.hdShoulder:
        if (state.canToggleBayerRawBench) {
          controller.toggleBayerRawPipeline();
        }
      case SpeedKeyTarget.saturation:
        controller.cycleFramingAspectRatio();
      case SpeedKeyTarget.clarity:
        onNavigateWorkspace(WorkspaceTab.diagnostics);
      case SpeedKeyTarget.dehaze:
        onNavigateWorkspace(WorkspaceTab.darkroom);
      case SpeedKeyTarget.grain:
        if (workspace == WorkspaceTab.filmLab) {
          filmLabChromeToggleSignal.value += 1;
        } else if (state.canControlAnyFocus) {
          controller.triggerFocusAction();
        }
    }
  }

  void _beginInteractiveEditIfNeeded() {
    if (_ownsInteractiveEdit) {
      return;
    }
    _ownsInteractiveEdit = true;
    FilmLabInteractiveEditTracker.begin(FilmLabInteractiveEditKind.speedKey);
  }

  void _endInteractiveEditIfOwned() {
    if (!_ownsInteractiveEdit) {
      return;
    }
    _ownsInteractiveEdit = false;
    FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.speedKey);
  }

  void _resetPointerTracking() {
    _activePointerId = null;
    _pointerDownPos = null;
    _lastPointerPos = null;
    _slopCleared = false;
  }

  static bool _isShiftKey(LogicalKeyboardKey key) =>
      key == LogicalKeyboardKey.shiftLeft ||
      key == LogicalKeyboardKey.shiftRight;

  static bool _isResetKey(KeyEvent event) {
    final key = event.logicalKey;
    final physical = event.physicalKey;
    return key == LogicalKeyboardKey.digit0 ||
        key == LogicalKeyboardKey.numpad0 ||
        key == LogicalKeyboardKey.backspace ||
        key == LogicalKeyboardKey.delete ||
        physical == PhysicalKeyboardKey.digit0 ||
        physical == PhysicalKeyboardKey.numpad0;
  }
}
