import 'dart:async';
import 'dart:collection';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../app.dart';
import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/display_posture.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../services/haptic_service.dart';
import '../../core/widgets/filmic_frosted_overlay_surface.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../core/widgets/studio_sideways_rotation_stage.dart';
import '../../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../../rust/presets.dart' show FilmStockId;
import '../../rust/recipe.dart' show FilmRecipe;
import '../../services/display_posture_service.dart';
import '../../state/filmic_controller.dart';
import '../film_lab/film_recipe_shelves.dart';
import 'darkroom_action_pill.dart';
import 'darkroom_composite_bar.dart';
import 'darkroom_interactive_viewer.dart';
import 'darkroom_loupe_overlay.dart';
import 'darkroom_stack_switcher.dart';
import 'darkroom_video_preview.dart';
import 'darkroom_workspace_panels.dart';
import 'film_roll_contact_sheet.dart';

export 'darkroom_stack_switcher.dart';
export 'darkroom_workspace_panels.dart';

part 'darkroom_workspace_actions.dart';
part 'darkroom_workspace_layout.dart';

/// Unified Phone, Sideways-Phone, Landscape-Window & Tablet Darkroom Studio:
/// - Rotates portrait-locked phones seamlessly into a full landscape studio via
///   [StudioSidewaysRotationStage] (`Overlay.wrap` + rotated `MediaQuery`).
/// - Enforces mutually-exclusive [DarkroomActiveDrawer] state so drawers never
///   stack over each other.
/// - Docks all 4 drawers and a 100dp vertical contact-sheet rail on the side
///   in landscape (`isLandscapeStudio`) so photos stay large and unoccluded.
class DarkroomWorkspace extends ConsumerStatefulWidget {
  const DarkroomWorkspace({super.key});

  @override
  ConsumerState<DarkroomWorkspace> createState() => _DarkroomWorkspaceState();
}

class _DarkroomWorkspaceState extends ConsumerState<DarkroomWorkspace>
    with WidgetsBindingObserver {
  static const int _adjacentPrewarmRadius = 2;
  static const int _maxConcurrentPopupMenus = 4;
  static final Uint8List _emptyBmpBytes = Uint8List(0);

  final GlobalKey<DarkroomInteractiveViewerState> _interactiveViewerKey =
      GlobalKey<DarkroomInteractiveViewerState>();
  final GlobalKey<ScaffoldMessengerState> _messengerKey =
      GlobalKey<ScaffoldMessengerState>();
  late final TextEditingController _deepLinkController;
  late final ScrollController _infoScrollController;

  DarkroomActiveDrawer? _userActiveDrawer;
  double _infoSheetExpandFraction = 0.0;
  FilmRollPhase? _lastObservedRollPhase;
  int _openPopupMenuCount = 0;
  bool _isChromeHidden = false;
  final Set<String> _selectedCompositeIds = <String>{};
  CompositeBlendMode _compositeBlendMode = CompositeBlendMode.additive;
  bool _compositeAutoEv = true;
  bool _isCompositing = false;
  final LinkedHashMap<String, Uint8List> _ungradedPreviewLru =
      LinkedHashMap<String, Uint8List>();
  String? _loadingUngradedFrameId;
  String? _loadedUngradedFrameId;
  Uint8List? _loadedUngradedBmpBytes;
  String? _loadingFullResFrameId;
  String? _loadedFullResFrameId;
  Uint8List? _loadedFullResBytes;
  bool _isPhotoZoomed = false;
  bool _lastLoupeActive = false;
  int _loupeRoiGeneration = 0;
  bool _loupeRoiInFlight = false;
  bool _loupeRoiPendingRefresh = false;
  String? _loupeRoiFrameId;
  LoupeRoiCropResult? _loupeRoiCrop;
  final ValueNotifier<LoupeRoiCropResult?> _loupeRoiNotifier =
      ValueNotifier<LoupeRoiCropResult?>(null);
  Offset? _lastLoupeRoiPosition;
  Size _lastDarkroomViewportSize = Size.zero;
  Size _lastDarkroomPreviewViewportSize = Size.zero;
  bool _lastDarkroomLoupeChromeHidden = false;
  bool _lastDarkroomIsLandscape = false;
  double _lastDarkroomDpr = 1.0;
  String? _lastSyncedCaptureId;
  bool? _lastSyncedIsDeveloping;
  bool? _lastSyncedHasLoadedPreview;
  bool _lastSyncedWantsUngraded = false;
  String? _lastSyncedDeepLink;
  late final DarkroomVideoTransportBridge _videoTransportBridge;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _deepLinkController = TextEditingController();
    _infoScrollController = ScrollController();
    _videoTransportBridge = DarkroomVideoTransportBridge();
    HardwareKeyboard.instance.addHandler(_handleHardwareKeyEvent);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        unawaited(
          ref
              .read(filmicStudioControllerProvider.notifier)
              .refreshStorageBreakdown(),
        );
      }
    });
  }

  @override
  void didHaveMemoryPressure() {
    super.didHaveMemoryPressure();
    if (!mounted) {
      return;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    final selectedId = studioState.selectedRollItem?.id;
    final wantsUngraded =
        studioState.effectiveSplitCompareEnabled ||
        studioState.holdingOriginalCompare;
    final keysToEvict = <String>[
      for (final id in _ungradedPreviewLru.keys)
        if (!wantsUngraded || id != selectedId) id,
    ];
    for (final id in keysToEvict) {
      final evicted = _ungradedPreviewLru.remove(id);
      if (evicted != null) {
        GaplessBmpImage.evict(evicted);
      }
    }
    var changed = false;
    final needsFullRes = _isPhotoZoomed || _lastLoupeActive;
    final prevFullRes = _loadedFullResBytes;
    if (!needsFullRes || _loadedFullResFrameId != selectedId) {
      if (_loadingFullResFrameId != null ||
          _loadedFullResFrameId != null ||
          prevFullRes != null) {
        _loadingFullResFrameId = null;
        _loadedFullResFrameId = null;
        _loadedFullResBytes = null;
        if (prevFullRes != null) {
          GaplessBmpImage.evict(prevFullRes);
        }
        changed = true;
      }
    }
    final prevUngraded = _loadedUngradedBmpBytes;
    if (!wantsUngraded || _loadedUngradedFrameId != selectedId) {
      if (_loadingUngradedFrameId != null ||
          _loadedUngradedFrameId != null ||
          prevUngraded != null) {
        _loadingUngradedFrameId = null;
        _loadedUngradedFrameId = null;
        _loadedUngradedBmpBytes = null;
        _lastSyncedWantsUngraded = false;
        if (prevUngraded != null) {
          GaplessBmpImage.evict(prevUngraded);
        }
        changed = true;
      }
    }
    if (changed && mounted) {
      setState(() {});
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    final prevFullRes = _loadedFullResBytes;
    _loadedFullResBytes = null;
    if (prevFullRes != null) {
      GaplessBmpImage.evict(prevFullRes);
    }
    _loupeRoiGeneration += 1;
    _loupeRoiNotifier.dispose();
    HardwareKeyboard.instance.removeHandler(_handleHardwareKeyEvent);
    _deepLinkController.dispose();
    _infoScrollController.dispose();
    _videoTransportBridge.dispose();
    super.dispose();
  }

  void _setChromeHidden(bool hidden) {
    _isChromeHidden = hidden;
  }

  void _setInfoSheetExpandFraction(double value) {
    setState(() => _infoSheetExpandFraction = value);
  }

  DarkroomActiveDrawer _resolveEffectiveActiveDrawer(
    FilmicStudioState studioState, {
    required RollItem? selection,
    required bool isVideoSelected,
  }) {
    final session = studioState.filmRollSession;
    final shouldAutoOpenRoll =
        !isVideoSelected &&
        (session.arePreviewsHidden ||
            session.phase == FilmRollPhase.readyToRewind ||
            session.phase == FilmRollPhase.rewoundUndeveloped);
    final rawDrawer =
        _userActiveDrawer ??
        (shouldAutoOpenRoll
            ? DarkroomActiveDrawer.filmRoll
            : DarkroomActiveDrawer.none);
    if (_selectedCompositeIds.isNotEmpty &&
        _userActiveDrawer == null &&
        !isVideoSelected) {
      return DarkroomActiveDrawer.composite;
    }
    return switch (rawDrawer) {
      DarkroomActiveDrawer.none || DarkroomActiveDrawer.trashBin => rawDrawer,
      DarkroomActiveDrawer.info =>
        selection != null
            ? DarkroomActiveDrawer.info
            : DarkroomActiveDrawer.none,
      DarkroomActiveDrawer.photoFrame ||
      DarkroomActiveDrawer.composite ||
      DarkroomActiveDrawer.filmRoll =>
        isVideoSelected ? DarkroomActiveDrawer.none : rawDrawer,
    };
  }

  void _openInfoSheetFromOverview(RollItem? selection) {
    if (selection == null) {
      return;
    }
    setState(() {
      _setChromeHidden(false);
      _userActiveDrawer = DarkroomActiveDrawer.info;
      _selectedCompositeIds.clear();
    });
  }

  void _handleOverviewSwipeDown(
    FilmicStudioController controller,
    DarkroomActiveDrawer activeDrawer,
  ) {
    if (activeDrawer != DarkroomActiveDrawer.none ||
        _selectedCompositeIds.isNotEmpty) {
      _closeActiveDrawer();
      return;
    }
    controller.selectWorkspace(WorkspaceTab.viewfinder);
  }

  void _toggleDrawer(
    DarkroomActiveDrawer target, {
    required DarkroomActiveDrawer currentEffective,
  }) {
    setState(() {
      final next = currentEffective == target
          ? DarkroomActiveDrawer.none
          : target;
      _userActiveDrawer = next;
      _setChromeHidden(false);
      if (next != DarkroomActiveDrawer.composite) {
        _selectedCompositeIds.clear();
      }
    });
  }

  void _closeActiveDrawer() {
    setState(() {
      _userActiveDrawer = DarkroomActiveDrawer.none;
      _setChromeHidden(false);
      _selectedCompositeIds.clear();
    });
  }

  void _handleCanvasSingleTap(DarkroomActiveDrawer activeDrawer) {
    if (_isChromeHidden) {
      setState(() => _setChromeHidden(false));
      return;
    }
    final shouldCloseDrawerFirst =
        activeDrawer != DarkroomActiveDrawer.none &&
        !(activeDrawer == DarkroomActiveDrawer.composite &&
            _selectedCompositeIds.isNotEmpty);
    if (shouldCloseDrawerFirst) {
      setState(() => _userActiveDrawer = DarkroomActiveDrawer.none);
      return;
    }
    setState(() => _setChromeHidden(true));
  }

  bool _handleHardwareKeyEvent(KeyEvent event) {
    if (!mounted ||
        _openPopupMenuCount > 0 ||
        FilmicCameraApp.isTextInputActive() ||
        !(ModalRoute.of(context)?.isCurrent ?? true)) {
      return false;
    }
    if (ref.read(filmicStudioControllerProvider).activeWorkspace !=
        WorkspaceTab.darkroom) {
      return false;
    }
    if (event is KeyDownEvent &&
        !HardwareKeyboard.instance.isControlPressed &&
        !HardwareKeyboard.instance.isAltPressed &&
        !HardwareKeyboard.instance.isMetaPressed) {
      const keyboardPhotoZoomStep = 1.25;
      final key = event.logicalKey;
      if (key == LogicalKeyboardKey.tab ||
          (key == LogicalKeyboardKey.keyF &&
              !HardwareKeyboard.instance.isShiftPressed)) {
        setState(() => _setChromeHidden(!_isChromeHidden));
        return true;
      }
      final viewer = _interactiveViewerKey.currentState;
      if (viewer != null) {
        if (key == LogicalKeyboardKey.equal ||
            key == LogicalKeyboardKey.add ||
            key == LogicalKeyboardKey.numpadAdd) {
          viewer.stepZoomByFactor(keyboardPhotoZoomStep);
          return true;
        }
        if (key == LogicalKeyboardKey.minus ||
            key == LogicalKeyboardKey.numpadSubtract) {
          viewer.stepZoomByFactor(1.0 / keyboardPhotoZoomStep);
          return true;
        }
        if (key == LogicalKeyboardKey.digit0 ||
            key == LogicalKeyboardKey.numpad0) {
          viewer.resetZoomIfZoomed();
          return true;
        }
      }
    }
    return false;
  }

  void _handleMenuOpenChanged(bool isOpen) {
    if (!mounted) {
      return;
    }
    setState(() {
      _openPopupMenuCount = (_openPopupMenuCount + (isOpen ? 1 : -1)).clamp(
        0,
        _maxConcurrentPopupMenus,
      );
      if (isOpen &&
          _lastDarkroomIsLandscape &&
          _userActiveDrawer == DarkroomActiveDrawer.info) {
        _userActiveDrawer = DarkroomActiveDrawer.none;
      }
    });
  }

  void _handleSystemBack(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required DarkroomActiveDrawer activeDrawer,
  }) {
    if (studioState.focusExposureHud.darkroomOneToOneLoupeActive) {
      controller.setDarkroomOneToOneLoupe(active: false);
      return;
    }
    if (_interactiveViewerKey.currentState?.resetZoomIfZoomed() ?? false) {
      return;
    }
    if (_isChromeHidden) {
      setState(() => _setChromeHidden(false));
      return;
    }
    if (activeDrawer != DarkroomActiveDrawer.none ||
        _selectedCompositeIds.isNotEmpty) {
      _closeActiveDrawer();
      return;
    }
    if (studioState.splitCompareEnabled) {
      controller.toggleSplitCompare();
      return;
    }
    controller.selectWorkspace(WorkspaceTab.viewfinder);
  }

  void _rememberUngradedPreview(String frameId, Uint8List bytes) {
    if (bytes.isEmpty) {
      return;
    }
    _ungradedPreviewLru
      ..remove(frameId)
      ..[frameId] = bytes;
    while (_ungradedPreviewLru.length >
        LayoutConstants.ungradedPreviewLruCapacity) {
      _ungradedPreviewLru.remove(_ungradedPreviewLru.keys.first);
    }
  }

  void _ensureUngradedPreviewLoaded(
    FilmicStudioController controller,
    CapturedFrameRecord capture,
  ) {
    if (capture.isDeveloping || capture.summary.hasInMemoryUngradedPreview) {
      _loadedUngradedFrameId = capture.id;
      _loadedUngradedBmpBytes = capture.summary.ungradedBmpBytes;
      _rememberUngradedPreview(capture.id, capture.summary.ungradedBmpBytes);
      unawaited(GaplessBmpImage.prewarmCache(capture.summary.ungradedBmpBytes));
      return;
    }
    final cached = _ungradedPreviewLru.remove(capture.id);
    if (cached != null) {
      _ungradedPreviewLru[capture.id] = cached;
      if (_loadedUngradedFrameId != capture.id ||
          !identical(_loadedUngradedBmpBytes, cached)) {
        _loadedUngradedFrameId = capture.id;
        _loadedUngradedBmpBytes = cached;
        if (mounted) {
          setState(() {});
        }
      }
      return;
    }
    if (_loadingUngradedFrameId == capture.id) {
      return;
    }
    final requestedId = capture.id;
    _loadingUngradedFrameId = requestedId;
    _loadedUngradedFrameId = requestedId;
    controller
        .loadUngradedPreview(requestedId)
        .then(
          (bytes) {
            if (_loadingUngradedFrameId == requestedId) {
              _loadingUngradedFrameId = null;
            }
            _rememberUngradedPreview(requestedId, bytes);
            if (!mounted || _loadedUngradedFrameId != requestedId) {
              return;
            }
            unawaited(GaplessBmpImage.prewarmCache(bytes));
            setState(() {
              _loadedUngradedBmpBytes = bytes;
            });
          },
          onError: (Object error, StackTrace stackTrace) {
            if (_loadingUngradedFrameId == requestedId) {
              _loadingUngradedFrameId = null;
            }
            debugPrint(
              '[DarkroomWorkspace] Failed to load ungraded preview for capture ${capture.id}: $error\n$stackTrace',
            );
          },
        );
  }

  void _prewarmAdjacentRollPhotos(
    FilmicStudioState state,
    CapturedFrameRecord current,
  ) {
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    if ((!current.hasLoadedPreview ||
            !FilmicStudioController.hasHydratedScopes(
              current.summary.scopes,
            )) &&
        !current.isDeveloping) {
      unawaited(controller.ensureCapturePreviewLoaded(current.id));
    }
    if (current.hasLoadedPreview) {
      unawaited(GaplessBmpImage.prewarmCache(current.summary.previewBmpBytes));
    }
    final roll = state.capturedRoll;
    final idx = roll.indexWhere((r) => r.id == current.id);
    if (idx < 0) {
      return;
    }
    for (
      var delta = -_adjacentPrewarmRadius;
      delta <= _adjacentPrewarmRadius;
      delta++
    ) {
      if (delta == 0) {
        continue;
      }
      final neighborIdx = idx + delta;
      if (neighborIdx < 0 || neighborIdx >= roll.length) {
        continue;
      }
      final neighbor = roll[neighborIdx];
      if (!neighbor.hasLoadedPreview && !neighbor.isDeveloping) {
        unawaited(
          controller.ensureCapturePreviewLoaded(
            neighbor.id,
            hydrateScopes: false,
          ),
        );
      } else if (neighbor.hasLoadedPreview && delta.abs() == 1) {
        unawaited(
          GaplessBmpImage.prewarmCache(neighbor.summary.previewBmpBytes),
        );
      }
    }
  }

  void _scheduleSelectionAndDeepLinkSync({
    required FilmicStudioController controller,
    required String? selectedItemId,
    required bool? selectedIsDeveloping,
    required bool? selectedHasLoadedPreview,
    required bool wantsUngradedCompare,
    required String? activeRecipeDeepLink,
  }) {
    final selectedCaptureId = selectedItemId;
    final previewBecameUnloaded =
        selectedHasLoadedPreview == false &&
        _lastSyncedHasLoadedPreview != false;
    final compareActivated = wantsUngradedCompare && !_lastSyncedWantsUngraded;
    if (!previewBecameUnloaded &&
        !compareActivated &&
        selectedCaptureId == _lastSyncedCaptureId &&
        selectedIsDeveloping == _lastSyncedIsDeveloping &&
        activeRecipeDeepLink == _lastSyncedDeepLink) {
      _lastSyncedHasLoadedPreview = selectedHasLoadedPreview;
      _lastSyncedWantsUngraded = wantsUngradedCompare;
      return;
    }
    _lastSyncedCaptureId = selectedCaptureId;
    _lastSyncedIsDeveloping = selectedIsDeveloping;
    _lastSyncedHasLoadedPreview = selectedHasLoadedPreview;
    _lastSyncedWantsUngraded = wantsUngradedCompare;
    _lastSyncedDeepLink = activeRecipeDeepLink;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      final latestState = ref.read(filmicStudioControllerProvider);
      final latestSelection = latestState.selectedRollItem;
      final latestCapture = switch (latestSelection) {
        PhotoRollItem(:final photo) => photo,
        VideoRollItem() || null => null,
      };
      if (latestCapture != null) {
        _prewarmAdjacentRollPhotos(latestState, latestCapture);
        if (latestState.effectiveSplitCompareEnabled ||
            latestState.holdingOriginalCompare ||
            latestCapture.summary.hasInMemoryUngradedPreview) {
          _ensureUngradedPreviewLoaded(controller, latestCapture);
        }
      } else if (latestSelection case final VideoRollItem clip
          when clip.is10BitLog &&
              (latestState.effectiveSplitCompareEnabled ||
                  latestState.holdingOriginalCompare)) {
        _ensureUngradedVideoPreviewLoaded(controller, clip);
      }
      final latestDeepLink = latestState.lastExportedDeepLink;
      if (_deepLinkController.text.isEmpty && latestDeepLink != null) {
        _deepLinkController.text = latestDeepLink;
      }
    });
  }

  void _setupErrorListener() {
    ref.listen<CameraCaptureStatus>(
      filmicStudioControllerProvider.select((s) => s.captureStatus),
      (previous, next) {
        if (next is CaptureStatusFailed && next != previous) {
          final controller = ref.read(filmicStudioControllerProvider.notifier);
          _showErrorSnackBar(
            FilmicErrorSanitizer.sanitize(next.errorMessage),
            onClosed: controller.clearFailedCaptureStatus,
          );
        } else if (previous is CaptureStatusFailed &&
            next is! CaptureStatusFailed) {
          (_messengerKey.currentState ?? ScaffoldMessenger.maybeOf(context))
              ?.hideCurrentSnackBar();
        }
      },
    );
    ref.listen<Offset>(
      filmicStudioControllerProvider.select(
        (s) => s.focusExposureHud.darkroomLoupeNormalized,
      ),
      (_, nextPos) {
        final latest = ref.read(filmicStudioControllerProvider);
        if (!latest.focusExposureHud.darkroomOneToOneLoupeActive) {
          return;
        }
        final capture = switch (latest.selectedRollItem) {
          PhotoRollItem(:final photo) => photo,
          VideoRollItem() || null => null,
        };
        _syncDarkroomLoupeRoi(
          controller: ref.read(filmicStudioControllerProvider.notifier),
          selectedCapture: capture,
          loupeActive: true,
          viewportNormalized: nextPos,
        );
      },
    );
  }

  void _showErrorSnackBar(String message, {VoidCallback? onClosed}) {
    final messenger =
        _messengerKey.currentState ?? ScaffoldMessenger.maybeOf(context);
    if (messenger == null) {
      return;
    }
    messenger.hideCurrentSnackBar();
    final bottomSafeInset = MediaQuery.maybePaddingOf(context)?.bottom ?? 0.0;
    final snackBarController = messenger.showSnackBar(
      SnackBar(
        backgroundColor: FilmicColors.safelightRedAccent,
        behavior: SnackBarBehavior.floating,
        margin: EdgeInsets.fromLTRB(
          LayoutConstants.space16,
          0.0,
          LayoutConstants.space16,
          LayoutConstants.darkroomExifBarHeight +
              LayoutConstants.space12 +
              bottomSafeInset,
        ),
        duration: const Duration(
          seconds: LayoutConstants.errorSnackBarDurationSeconds,
        ),
        content: Text(
          message,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.silverHalidePrimary,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
    );
    if (onClosed != null) {
      snackBarController.closed.then((_) => onClosed());
    }
  }

  @override
  Widget build(BuildContext context) {
    _setupErrorListener();

    final studioState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice,
          ),
        )
        .state;
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final phase = studioState.filmRollSession.phase;
    if (_lastObservedRollPhase != phase) {
      _lastObservedRollPhase = phase;
      if (_userActiveDrawer == DarkroomActiveDrawer.filmRoll &&
          phase == FilmRollPhase.unloaded) {
        _userActiveDrawer = null;
      } else if (_userActiveDrawer == DarkroomActiveDrawer.none &&
          (phase == FilmRollPhase.readyToRewind ||
              phase == FilmRollPhase.rewoundUndeveloped)) {
        _userActiveDrawer = null;
      }
    }

    final selection = studioState.selectedRollItem;
    final selectedCapture = switch (selection) {
      PhotoRollItem(:final photo) => photo,
      VideoRollItem() || null => null,
    };
    final isVideoSelected = selection is VideoRollItem;
    final wantsUngradedCompare =
        studioState.effectiveSplitCompareEnabled ||
        studioState.holdingOriginalCompare;
    final loupeActive =
        studioState.focusExposureHud.darkroomOneToOneLoupeActive;
    final loupePos = studioState.focusExposureHud.darkroomLoupeNormalized;
    _lastDarkroomDpr = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1.0;
    if (loupeActive != _lastLoupeActive) {
      _lastLoupeActive = loupeActive;
      if (selectedCapture != null) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) {
            _syncFullResInspectionNeed(controller, selectedCapture);
          }
        });
      }
    }
    _syncDarkroomLoupeRoi(
      controller: controller,
      selectedCapture: selectedCapture,
      loupeActive: loupeActive,
      viewportNormalized: loupePos,
    );
    _scheduleSelectionAndDeepLinkSync(
      controller: controller,
      selectedItemId: selection?.id,
      selectedIsDeveloping:
          selectedCapture?.isDeveloping ??
          (selection is VideoRollItem ? selection.isDeveloping : null),
      selectedHasLoadedPreview: selectedCapture?.hasLoadedPreview,
      wantsUngradedCompare: wantsUngradedCompare,
      activeRecipeDeepLink: studioState.lastExportedDeepLink,
    );

    final activeDrawer = _resolveEffectiveActiveDrawer(
      studioState,
      selection: selection,
      isVideoSelected: isVideoSelected,
    );
    final infoInspectorColumn = activeDrawer == DarkroomActiveDrawer.info
        ? DarkroomInfoInspectorColumn(
            scrollController: _infoScrollController,
            studioState: studioState,
            controller: controller,
            selectedCapture: selectedCapture,
            deepLinkController: _deepLinkController,
            onShareOrReportFailure: _shareOrReportFailure,
            onShowError: (message) {
              if (mounted) {
                _showErrorSnackBar(message);
              }
            },
          )
        : const SizedBox.shrink();

    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && mounted) {
          _handleSystemBack(
            studioState,
            controller,
            activeDrawer: activeDrawer,
          );
        }
      },
      child: LayoutBuilder(
        builder: (context, hostConstraints) {
          final sidewaysQuarterTurns =
              StudioSidewaysRotationStage.resolveSidewaysQuarterTurns(
                hostConstraints: hostConstraints,
                captureOrientation: studioState.captureOrientation,
              );
          return StudioSidewaysRotationStage(
            quarterTurns: sidewaysQuarterTurns,
            messengerKey: _messengerKey,
            child: LayoutBuilder(
              builder: (context, studioConstraints) {
                final displayPosture = watchEffectiveDisplayPosture(
                  context,
                  ref,
                );
                final effectiveSafeInsets = displayPosture.mergeOcclusionInsets(
                  MediaQuery.paddingOf(context),
                  studioConstraints.biggest,
                );
                return _buildStudioLayout(
                  studioConstraints: studioConstraints,
                  safeInsets: effectiveSafeInsets,
                  displayPosture: displayPosture,
                  sidewaysQuarterTurns: sidewaysQuarterTurns,
                  studioState: studioState,
                  controller: controller,
                  selection: selection,
                  activeDrawer: activeDrawer,
                  infoInspectorColumn: infoInspectorColumn,
                );
              },
            ),
          );
        },
      ),
    );
  }

  void _mutateWorkspaceState(VoidCallback fn) => setState(fn);
}
