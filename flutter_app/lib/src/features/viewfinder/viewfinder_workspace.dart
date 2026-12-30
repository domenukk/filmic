import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../app.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/display_posture.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/api.dart';
import '../../services/display_posture_service.dart';
import '../../state/filmic_controller.dart';
import '../shortcuts/speed_key_scrub_controller.dart'
    show viewfinderDismissPanelSignal;
import 'shutter_snap_overlay.dart';
import 'viewfinder_bottom_deck.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_setting_toast.dart';
import 'viewfinder_workspace_builders.dart';

export 'viewfinder_workspace_builders.dart';

part 'viewfinder_workspace_layout.dart';

/// Primary Phone Camera Viewfinder screen (`1/125 · ISO 100`, 3:4 live viewport,
/// on-demand Pro Scopes HUD, film stock strip / manual dials, and bottom shutter deck).
class ViewfinderWorkspace extends ConsumerStatefulWidget {
  const ViewfinderWorkspace({super.key});

  @override
  ConsumerState<ViewfinderWorkspace> createState() =>
      _ViewfinderWorkspaceState();
}

class _ViewfinderWorkspaceState extends ConsumerState<ViewfinderWorkspace>
    with SingleTickerProviderStateMixin {
  static const int _stockBannerDurationMs = 1100;

  final GlobalKey _workspaceStackKey = GlobalKey();
  final GlobalKey _viewfinderBoxKey = GlobalKey();
  final GlobalKey _rollThumbBoxKey = GlobalKey();

  late final AnimationController _shutterAnimController;
  CapturedFrameRecord? _snappedRecord;
  CapturedFrameRecord? _previousCaptureBeforeSnap;
  int? _previousRollCountBeforeSnap;
  int _lastAnimatedShutterSeq = 0;
  String? _activeFlightFrameId;
  Rect? _measuredViewfinderRect;
  Rect? _measuredRollThumbRect;

  bool _showToolsBar = false;
  bool _showFormatSheet = false;
  bool _isAspectPickerOpen = false;
  bool _didSyncInitialMountState = false;

  /// Film stock name flashed over the viewfinder after a stock change.
  String? _stockBannerLabel;
  Timer? _stockBannerTimer;

  /// Camera-tools confirmation (`ZEBRA · ON`) flashed after a tools toggle.
  String? _settingToastLabel;
  Timer? _settingToastTimer;
  bool? _lastReportedLandscape;

  @override
  void initState() {
    super.initState();
    viewfinderDismissPanelSignal.addListener(_onShellEscapeDismissSignal);
    _shutterAnimController = AnimationController(
      vsync: this,
      duration: const Duration(
        milliseconds: LayoutConstants.shutterSnapDurationMs,
      ),
    )..addStatusListener(_onShutterAnimationStatusChanged);
  }

  void _onShellEscapeDismissSignal() {
    if (!mounted || FilmicStudioShell.isTextInputActive()) {
      return;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    if (studioState.activeWorkspace != WorkspaceTab.viewfinder ||
        _canPopViewfinder(studioState)) {
      return;
    }
    _handleViewfinderBack(
      studioState,
      ref.read(filmicStudioControllerProvider.notifier),
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_didSyncInitialMountState) {
      _didSyncInitialMountState = true;
      final current = ref.read(filmicStudioControllerProvider);
      _lastAnimatedShutterSeq = current.shutterReleaseSeq;
      _activeFlightFrameId = current.inFlightCaptureFrameId;
      _snappedRecord = current.inFlightDevelopingCapture;
    }
  }

  void _onShutterAnimationStatusChanged(AnimationStatus status) {
    if (!mounted) {
      return;
    }
    final isActive =
        status == AnimationStatus.forward || status == AnimationStatus.reverse;
    ref
        .read(filmicStudioControllerProvider.notifier)
        .setShutterAnimationActive(isActive);
    if (!isActive) {
      final current = ref.read(filmicStudioControllerProvider);
      if (current.inFlightCaptureFrameId == null) {
        setState(() {
          _snappedRecord = null;
          _previousCaptureBeforeSnap = null;
          _previousRollCountBeforeSnap = null;
          _activeFlightFrameId = null;
        });
      }
    }
  }

  @override
  void dispose() {
    viewfinderDismissPanelSignal.removeListener(_onShellEscapeDismissSignal);
    _stockBannerTimer?.cancel();
    _settingToastTimer?.cancel();
    _shutterAnimController
      ..removeStatusListener(_onShutterAnimationStatusChanged)
      ..dispose();
    super.dispose();
  }

  void _checkOrientationChange(
    FilmicStudioController controller,
    bool isLandscape,
  ) {
    if (_lastReportedLandscape == null) {
      _lastReportedLandscape = isLandscape;
      final currentLandscape = ref
          .read(filmicStudioControllerProvider)
          .isLandscape;
      if (isLandscape && !currentLandscape) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) {
            unawaited(
              controller.adaptViewfinderOrientation(isLandscape: isLandscape),
            );
          }
        });
      }
      return;
    }
    if (_lastReportedLandscape != isLandscape) {
      _lastReportedLandscape = isLandscape;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          unawaited(
            controller.adaptViewfinderOrientation(isLandscape: isLandscape),
          );
        }
      });
    }
  }

  void _applySnapAnimationState({
    required CapturedFrameRecord record,
    required CapturedFrameRecord? previousCapture,
    required int previousRollCount,
    int? shutterReleaseSeq,
  }) {
    final measuredViewfinder =
        ViewfinderWorkspaceBuilders.measureRectRelativeToStack(
          stackKey: _workspaceStackKey,
          targetKey: _viewfinderBoxKey,
        );
    final measuredRollThumb =
        ViewfinderWorkspaceBuilders.measureRectRelativeToStack(
          stackKey: _workspaceStackKey,
          targetKey: _rollThumbBoxKey,
        );
    setState(() {
      if (shutterReleaseSeq != null) {
        _lastAnimatedShutterSeq = shutterReleaseSeq;
      }
      _activeFlightFrameId = record.id;
      _snappedRecord = record;
      _previousCaptureBeforeSnap = previousCapture;
      _previousRollCountBeforeSnap = previousRollCount;
      _measuredViewfinderRect = measuredViewfinder ?? _measuredViewfinderRect;
      _measuredRollThumbRect = measuredRollThumb ?? _measuredRollThumbRect;
    });
    _shutterAnimController.forward(from: 0.0);
  }

  void _startImmediateShutterAnimation(
    FilmicStudioState? previousState,
    FilmicStudioState nextState,
  ) {
    final alreadyInRoll =
        nextState.capturedRoll.isNotEmpty &&
        (previousState == null ||
            previousState.capturedRoll.isEmpty ||
            nextState.capturedRoll.first.id !=
                previousState.capturedRoll.first.id);
    final record = alreadyInRoll
        ? nextState.capturedRoll.first
        : nextState.buildInFlightSnapshotRecord();
    if (record == null) {
      setState(() {
        _lastAnimatedShutterSeq = nextState.shutterReleaseSeq;
        _activeFlightFrameId = nextState.inFlightCaptureFrameId;
        _snappedRecord = null;
        _previousCaptureBeforeSnap = nextState.capturedRoll.isNotEmpty
            ? nextState.capturedRoll.first
            : null;
        _previousRollCountBeforeSnap = nextState.capturedRoll.length;
      });
      _shutterAnimController.forward(from: 0.0);
      return;
    }
    final roll = nextState.capturedRoll;
    _applySnapAnimationState(
      record: record,
      previousCapture: alreadyInRoll
          ? (roll.length > 1 ? roll[1] : null)
          : (roll.isNotEmpty ? roll.first : null),
      previousRollCount: alreadyInRoll ? roll.length - 1 : roll.length,
      shutterReleaseSeq: nextState.shutterReleaseSeq,
    );
  }

  void _startShutterSnapAnimation(FilmicStudioState nextState) {
    final roll = nextState.capturedRoll;
    if (roll.isEmpty) {
      return;
    }
    _applySnapAnimationState(
      record: roll.first,
      previousCapture: roll.length > 1 ? roll[1] : null,
      previousRollCount: roll.length - 1,
    );
  }

  void _flashStockBanner(FilmicStudioState next) {
    _stockBannerTimer?.cancel();
    _settingToastTimer?.cancel();
    setState(() {
      _settingToastLabel = null;
      _stockBannerLabel = next.activeStockPreset.name;
    });
    _stockBannerTimer = Timer(
      const Duration(milliseconds: _stockBannerDurationMs),
      () {
        if (mounted) {
          setState(() => _stockBannerLabel = null);
        }
      },
    );
  }

  void _flashSettingToast(String label) {
    _settingToastTimer?.cancel();
    _stockBannerTimer?.cancel();
    setState(() {
      _stockBannerLabel = null;
      _settingToastLabel = label;
    });
    _settingToastTimer = Timer(
      const Duration(
        milliseconds: LayoutConstants.viewfinderSettingToastDurationMs,
      ),
      () {
        if (mounted) {
          setState(() => _settingToastLabel = null);
        }
      },
    );
  }

  /// Keeps the single-panel rule when live scopes are opened from outside the
  /// deck (settings, keyboard shortcuts, restored state): scopes take over the
  /// panel slot, so the dials / tools / aspect picker close.
  void _yieldPanelsToLiveScopes(FilmicStudioState next) {
    if (!_hasTransientPanelOpen(next)) {
      return;
    }
    if (next.showManualDials) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) {
          return;
        }
        final controller = ref.read(filmicStudioControllerProvider.notifier);
        if (next.focusExposureHud.isMfDialActive) {
          controller.endManualFocusGesture();
        }
        controller.setShowManualDials(false);
      });
    }
    setState(() {
      _showToolsBar = false;
      _showFormatSheet = false;
      _isAspectPickerOpen = false;
    });
  }

  void _handleStudioStateChange(
    FilmicStudioState? previous,
    FilmicStudioState next,
  ) {
    if (previous != null && !previous.showLiveScopes && next.showLiveScopes) {
      _yieldPanelsToLiveScopes(next);
    }
    if (previous != null) {
      // With a sheet open every toasted setting is confirmed. With no sheet
      // open only the top-plate badges (timer, flash, border, drive mode) can
      // be tapped, and their icon-only state change is easy to miss.
      final hasOpenSheet =
          _showToolsBar || _showFormatSheet || next.showManualDials;
      final isOnViewfinder =
          previous.activeWorkspace == WorkspaceTab.viewfinder &&
          next.activeWorkspace == WorkspaceTab.viewfinder;
      final settingLabel = hasOpenSheet
          ? ViewfinderSettingToast.describeChange(previous, next)
          : (isOnViewfinder
                ? ViewfinderSettingToast.describeBadgeChange(previous, next)
                : null);
      if (settingLabel != null) {
        _flashSettingToast(settingLabel);
      }
    }
    final isRestoringTransition =
        (previous?.isRollRestoring ?? false) || next.isRollRestoring;
    if (previous != null &&
        !isRestoringTransition &&
        previous.activeStockId != next.activeStockId) {
      _flashStockBanner(next);
    }
    if (previous != null &&
        next.shutterReleaseSeq != previous.shutterReleaseSeq &&
        next.shutterReleaseSeq != _lastAnimatedShutterSeq) {
      _startImmediateShutterAnimation(previous, next);
    } else if (previous != null &&
        next.capturedRoll.isNotEmpty &&
        (previous.capturedRoll.isEmpty ||
            previous.capturedRoll.first.id != next.capturedRoll.first.id)) {
      if (next.capturedRoll.first.id == _activeFlightFrameId) {
        setState(() {
          if (_shutterAnimController.isAnimating) {
            _snappedRecord = next.capturedRoll.first;
          } else {
            _snappedRecord = null;
            _previousCaptureBeforeSnap = null;
            _previousRollCountBeforeSnap = null;
            _activeFlightFrameId = null;
          }
        });
      } else if (!isRestoringTransition) {
        _startShutterSnapAnimation(next);
      }
    } else if (previous != null &&
        previous.inFlightCaptureFrameId != null &&
        next.inFlightCaptureFrameId == null &&
        !_shutterAnimController.isAnimating) {
      setState(() {
        _snappedRecord = null;
        _previousCaptureBeforeSnap = null;
        _previousRollCountBeforeSnap = null;
        _activeFlightFrameId = null;
      });
    }
    if (next.captureStatus is CaptureStatusFailed &&
        next.captureStatus != previous?.captureStatus) {
      if (_shutterAnimController.isAnimating) {
        _shutterAnimController.reset();
      }
      setState(() {
        _snappedRecord = null;
        _activeFlightFrameId = null;
      });
    } else if (previous?.captureStatus is CaptureStatusFailed &&
        next.captureStatus is! CaptureStatusFailed) {
      ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar();
    }
  }

  static bool _isRecordingBlockingBack(RecordingState recordingState) =>
      recordingState is RecordingActive ||
      recordingState is RecordingArming ||
      recordingState is RecordingFinalizing;

  bool _canPopViewfinder(FilmicStudioState studioState) {
    final hud = studioState.focusExposureHud;
    return !_isRecordingBlockingBack(studioState.recordingState) &&
        studioState.captureStatus is! CaptureStatusInProgress &&
        hud.activeLoupe == FocusLoupeMagnification.off &&
        !studioState.showLiveScopes &&
        !studioState.showManualDials &&
        !_showToolsBar &&
        !_showFormatSheet &&
        !_isAspectPickerOpen &&
        !studioState.multiExposureSession.hasLatentFrames &&
        !studioState.splitCompareEnabled &&
        hud.focusReticleNormalized == null &&
        !hud.aeAfLocked;
  }

  void _handleViewfinderBack(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (studioState.captureStatus is CaptureStatusInProgress &&
        controller.cancelSelfTimer()) {
      return;
    }
    final hud = studioState.focusExposureHud;
    if (hud.activeLoupe != FocusLoupeMagnification.off) {
      controller.endManualFocusGesture();
    } else if (studioState.showLiveScopes) {
      controller.setShowLiveScopes(false);
    } else if (studioState.showManualDials) {
      _toggleManualDials(studioState, controller);
    } else if (_showFormatSheet) {
      setState(() => _showFormatSheet = false);
    } else if (_showToolsBar) {
      setState(() => _showToolsBar = false);
    } else if (_isAspectPickerOpen) {
      setState(() => _isAspectPickerOpen = false);
    } else if (studioState.multiExposureSession.hasLatentFrames) {
      controller.cancelMultiExposureSession();
    } else if (studioState.splitCompareEnabled) {
      controller.toggleSplitCompare();
    } else if (hud.focusReticleNormalized != null || hud.aeAfLocked) {
      unawaited(controller.clearTapFocusReticle());
    } else if (studioState.recordingState is RecordingActive) {
      unawaited(controller.stopVideoCapture());
    } else if (studioState.recordingState is RecordingArming ||
        studioState.recordingState is RecordingFinalizing) {
      return;
    }
  }

  bool _hasTransientPanelOpen(FilmicStudioState studioState) =>
      studioState.showManualDials || _hasDismissScrimPanelOpen;

  /// Transient modal pickers dismissed when tapping outside on the viewfinder.
  /// Excludes `showManualDials` so photographers can tap-to-focus, pinch-zoom,
  /// and drag EV directly on the live preview while Manual Dials remain open.
  bool get _hasDismissScrimPanelOpen =>
      _showToolsBar || _showFormatSheet || _isAspectPickerOpen;

  void _closeDismissScrimPanels() {
    if (!_hasDismissScrimPanelOpen) {
      return;
    }
    setState(() {
      _showToolsBar = false;
      _showFormatSheet = false;
      _isAspectPickerOpen = false;
    });
  }

  void _endManualFocusIfDialsOpen(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (studioState.showManualDials &&
        studioState.focusExposureHud.isMfDialActive) {
      controller.endManualFocusGesture();
    }
  }

  /// Closes the dials, tools and aspect picker (live scopes stay open).
  void _closeTransientPanels(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (!_hasTransientPanelOpen(studioState)) {
      return;
    }
    _endManualFocusIfDialsOpen(studioState, controller);
    if (studioState.showManualDials) {
      controller.setShowManualDials(false);
    }
    setState(() {
      _showToolsBar = false;
      _showFormatSheet = false;
      _isAspectPickerOpen = false;
    });
  }

  void _toggleManualDials(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final nextShow = !studioState.showManualDials;
    if (nextShow &&
        studioState.isAutoExposure &&
        (studioState.activeDial == ManualDialParameter.shutterSpeed ||
            studioState.activeDial == ManualDialParameter.isoSensitivity)) {
      controller.selectManualDial(ManualDialParameter.exposureComp);
    } else if (!nextShow && studioState.focusExposureHud.isMfDialActive) {
      controller.endManualFocusGesture();
    }
    if (nextShow && studioState.showLiveScopes) {
      controller.setShowLiveScopes(false);
    }
    controller.setShowManualDials(nextShow);
    if (nextShow) {
      setState(() {
        _showToolsBar = false;
        _showFormatSheet = false;
        _isAspectPickerOpen = false;
      });
    }
  }

  void _openManualDials(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (!studioState.showManualDials) {
      _toggleManualDials(studioState, controller);
    }
  }

  void _toggleToolsBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    // When the format sub-sheet is open, tapping `✕` closes it back to the
    // resting viewfinder directly instead of stacking another transition.
    if (_showFormatSheet) {
      setState(() => _showFormatSheet = false);
      return;
    }
    final nextShow = !_showToolsBar;
    if (nextShow) {
      _endManualFocusIfDialsOpen(studioState, controller);
      if (studioState.showManualDials) {
        controller.setShowManualDials(false);
      }
      if (studioState.showLiveScopes) {
        controller.setShowLiveScopes(false);
      }
    }
    setState(() {
      _showToolsBar = nextShow;
      if (nextShow) {
        _showFormatSheet = false;
        _isAspectPickerOpen = false;
      }
    });
  }

  void _openFormatSheet(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    _endManualFocusIfDialsOpen(studioState, controller);
    if (studioState.showManualDials) {
      controller.setShowManualDials(false);
    }
    if (studioState.showLiveScopes) {
      controller.setShowLiveScopes(false);
    }
    setState(() {
      _showFormatSheet = true;
      _showToolsBar = false;
      _isAspectPickerOpen = false;
    });
  }

  void _closeFormatSheet() {
    setState(() => _showFormatSheet = false);
  }

  void _setAspectPickerOpen(
    bool open,
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (open) {
      _endManualFocusIfDialsOpen(studioState, controller);
      if (studioState.showManualDials) {
        controller.setShowManualDials(false);
      }
      if (studioState.showLiveScopes) {
        controller.setShowLiveScopes(false);
      }
    }
    setState(() {
      _isAspectPickerOpen = open;
      if (open) {
        _showToolsBar = false;
        _showFormatSheet = false;
      }
    });
  }

  /// Live scopes replace whichever sheet is open (one panel at a time).
  void _toggleLiveScopes(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final latestLiveFrame = ref.read(filmicStudioControllerProvider).liveFrame;
    if (!studioState.showLiveScopes && latestLiveFrame == null) {
      // Scopes need a live image to measure; without one the panel cannot
      // open, so say why instead of closing the tools sheet onto nothing.
      _flashSettingToast(StringConstants.settingToastScopesUnavailable);
      return;
    }
    if (!studioState.showLiveScopes) {
      _closeTransientPanels(studioState, controller);
    }
    controller.toggleLiveScopes();
  }

  @override
  Widget build(BuildContext context) {
    ref.listen<FilmicStudioState>(
      filmicStudioControllerProvider,
      _handleStudioStateChange,
    );

    final studioState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice,
          ),
        )
        .state;
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final liveFrame = studioState.effectiveLiveViewfinderFrame;

    return PopScope(
      canPop: _canPopViewfinder(studioState),
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && mounted) {
          _handleViewfinderBack(studioState, controller);
        }
      },
      child: CallbackShortcuts(
        key: FilmicViewfinderKeys.viewfinderHardwareKeyListener,
        bindings: <ShortcutActivator, VoidCallback>{
          const SingleActivator(LogicalKeyboardKey.escape): () {
            if (!FilmicStudioShell.isTextInputActive() &&
                mounted &&
                !_canPopViewfinder(studioState)) {
              _handleViewfinderBack(studioState, controller);
            }
          },
        },
        child: Stack(
          key: _workspaceStackKey,
          fit: StackFit.expand,
          children: <Widget>[
            LayoutBuilder(
              builder: (context, constraints) => _buildWorkspaceContent(
                context,
                constraints,
                studioState,
                controller,
                liveFrame,
              ),
            ),
            ShutterSnapOverlay(
              animation: _shutterAnimController,
              viewfinderRect:
                  ViewfinderWorkspaceBuilders.effectiveViewfinderRect(
                    context,
                    _measuredViewfinderRect,
                  ),
              rollThumbRect: ViewfinderWorkspaceBuilders.effectiveRollThumbRect(
                context,
                _measuredRollThumbRect,
              ),
              snappedRecord: _snappedRecord,
            ),
          ],
        ),
      ),
    );
  }
}
