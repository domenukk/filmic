import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../app.dart';
import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/display_posture.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_concept_preview_renderer.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_frosted_overlay_surface.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../core/widgets/studio_sideways_rotation_stage.dart';
import '../../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../../rust/presets.dart' show FilmStockId;
import '../../rust/recipe.dart' show FilmRecipe;
import '../../services/display_posture_service.dart';
import '../../services/filmic_capture_worker.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import '../darkroom/darkroom_interactive_viewer.dart';
import '../darkroom/darkroom_loupe_overlay.dart';
import '../dials/tactile_dial_row.dart';
import '../shortcuts/speed_key_scrub_controller.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'film_lab_header_action_widgets.dart';
import 'film_lab_history_panel.dart';
import 'film_lab_interactive_edit_scope.dart';
import 'film_lab_section_tabs.dart';
import 'film_lab_workspace_preview.dart';
import 'film_stock_carousel.dart';
import 'filter_stack_panel.dart';
import 'grain_and_optics_panel.dart';
import 'hsl_color_mixer_panel.dart';
import 'raw_sensor_panel.dart';
import 'recipe_qr_share_sheet.dart';
import 'split_toning_panel.dart';
import 'tone_curves_panel.dart';
import 'video_timeline_scrubber.dart';

export 'film_lab_workspace_preview.dart';

part 'film_lab_workspace_chrome.dart';
part 'film_lab_workspace_layouts.dart';
part 'film_lab_workspace_loupe.dart';
part 'film_lab_workspace_split_chrome.dart';

/// Phone-first Film Lab view:
/// - Top bar with `← Camera` back button, active stock name, photo/live source toggle,
///   `A/B` split, and `Reset`
/// - Upper half: Dominant live viewfinder OR selected photo preview (`StudioStageGeometry`),
///   with an active rangefinder Vernier scrubbing HUD (`VernierScaleOverlayBar`) overlaid on the
///   bottom edge of the image whenever the user drags a slider by hand
/// - Middle: Single-line category tabs (`Stocks`, `Tone`, `Color`, `Split`, `Grain`, `Sensor`)
/// - Lower half: Clean, box-free rangefinder parameter sliders and `FilmStockCatalogPanel`
class FilmLabWorkspace extends ConsumerStatefulWidget {
  const FilmLabWorkspace({super.key});

  @override
  ConsumerState<FilmLabWorkspace> createState() => _FilmLabWorkspaceState();
}

class _PersistingScrollController extends ScrollController {
  _PersistingScrollController() {
    addListener(_recordOffset);
  }

  double _savedOffset = 0.0;

  @override
  double get initialScrollOffset => _savedOffset;

  void _recordOffset() {
    if (hasClients) {
      _savedOffset = offset;
    }
  }

  @override
  void dispose() {
    removeListener(_recordOffset);
    super.dispose();
  }
}

class _FilmLabWorkspaceState extends ConsumerState<FilmLabWorkspace>
    with WidgetsBindingObserver {
  static const List<double> _controlsScrollFadeStops = <double>[
    0.0,
    0.03,
    0.91,
    1.0,
  ];
  static const String _historyScrollCode = 'HIST';

  final GlobalKey<DarkroomInteractiveViewerState> _photoViewerKey =
      GlobalKey<DarkroomInteractiveViewerState>();
  final GlobalKey _scrollableControlsSubtreeKey = GlobalKey();
  final GlobalKey _phoneSheetSubtreeKey = GlobalKey();
  final GlobalKey _tabletSheetSubtreeKey = GlobalKey();
  final GlobalKey _tabletSideDockInteriorKey = GlobalKey();
  late final Map<FilmLabSection, ScrollController> _sectionScrollControllers =
      <FilmLabSection, ScrollController>{
        for (final section in FilmLabSection.values)
          section: _PersistingScrollController(),
      };
  final ScrollController _historyPanelScrollController =
      _PersistingScrollController();
  double _sheetDragOffset = 0.0;
  double _sideDockDragOffset = 0.0;
  double? _sideDockWidthOverride;
  double? _bookControlsWidthOverride;
  bool _isResizingSideDock = false;
  bool _sideDockOverlayMode = false;

  /// Quarter turns of the sideways stage in the latest build (see
  /// `StudioSidewaysRotationStage.resolveSidewaysQuarterTurns`).
  int _sidewaysQuarterTurns = 0;
  double _sheetExpandFraction = 0.0;
  double _lastExpandTravelPx = 220.0;
  bool _isDraggingSheet = false;
  bool _dragStartedExpanded = false;
  FilmStockActiveShelf _activeStockShelf = FilmStockActiveShelf.none;
  bool _showHistoryPanel = false;
  bool _isChromeHidden = false;
  String? _loadingUngradedFrameId;
  String? _loadedUngradedFrameId;
  String? _evictedUngradedFrameId;
  Uint8List? _loadedUngradedBmpBytes;
  String? _loadingFullResFrameId;
  String? _loadedFullResFrameId;
  Uint8List? _loadedFullResBytes;
  bool _lastLoupeActive = false;
  int _loupeRoiGeneration = 0;
  bool _loupeRoiInFlight = false;
  bool _loupeRoiPendingRefresh = false;
  String? _loupeRoiFrameId;
  LoupeRoiCropResult? _loupeRoiCrop;
  final ValueNotifier<LoupeRoiCropResult?> _loupeRoiNotifier =
      ValueNotifier<LoupeRoiCropResult?>(null);
  Offset? _lastLoupeRoiPosition;
  FilmRecipe? _lastLoupeRoiRecipe;
  FilmStockId? _lastLoupeRoiStockId;
  FilmRecipe? _loupeRoiRenderedRecipe;
  FilmStockId? _loupeRoiRenderedStockId;
  Size _lastFilmLabViewportSize = Size.zero;
  Size _lastFilmLabPreviewViewportSize = Size.zero;
  bool _lastFilmLabLoupeChromeHidden = false;
  double _lastFilmLabDpr = 1.0;
  String? _stockBannerLabel;
  Timer? _stockBannerTimer;
  FilmicStudioController? _studioController;

  void _mutateFilmLabState(VoidCallback fn) => setState(fn);

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _studioController = ref.read(filmicStudioControllerProvider.notifier);
    filmLabChromeToggleSignal.addListener(_handleExternalChromeToggle);
    HardwareKeyboard.instance.addHandler(_handleHardwareKeyEvent);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        unawaited(
          ref
              .read(filmicStudioControllerProvider.notifier)
              .refreshSavedCubeLutLibraryAsync(),
        );
      }
    });
  }

  void _handleExternalChromeToggle() {
    if (!mounted ||
        ref.read(filmicStudioControllerProvider).activeWorkspace !=
            WorkspaceTab.filmLab) {
      return;
    }
    setState(() => _isChromeHidden = !_isChromeHidden);
  }

  @override
  void didHaveMemoryPressure() {
    super.didHaveMemoryPressure();
    if (!mounted) {
      return;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    final selectedId = studioState.selectedCapture?.id;
    final loupeActive =
        studioState.focusExposureHud.darkroomOneToOneLoupeActive &&
        studioState.filmLabGradesSelectedPhoto;
    final wantsUngraded =
        studioState.filmLabGradesSelectedPhoto &&
        (studioState.effectiveSplitCompareEnabled ||
            studioState.holdingOriginalCompare);
    var changed = false;
    final prevFullRes = _loadedFullResBytes;
    if (!loupeActive || _loadedFullResFrameId != selectedId) {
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
        _evictedUngradedFrameId = selectedId;
        _loadingUngradedFrameId = null;
        _loadedUngradedFrameId = null;
        _loadedUngradedBmpBytes = null;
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
    clearFilmLabCanvasTool();
    _loupeRoiGeneration += 1;
    _loupeRoiNotifier.dispose();
    filmLabChromeToggleSignal.removeListener(_handleExternalChromeToggle);
    HardwareKeyboard.instance.removeHandler(_handleHardwareKeyEvent);
    _stockBannerTimer?.cancel();
    _studioController?.cancelPendingVideoPreviewTimers();
    _studioController = null;
    for (final scrollController in _sectionScrollControllers.values) {
      scrollController.dispose();
    }
    _historyPanelScrollController.dispose();
    super.dispose();
  }

  void _flashStockBanner(FilmicStudioState next) {
    _stockBannerTimer?.cancel();
    setState(() => _stockBannerLabel = next.activeStockPreset.name);
    _stockBannerTimer = Timer(
      const Duration(
        milliseconds: LayoutConstants.filmLabStockBannerVisibleDurationMs,
      ),
      () {
        if (mounted) {
          setState(() => _stockBannerLabel = null);
        }
      },
    );
  }

  void _stepFilmStockWithBanner(FilmicStudioController controller, int delta) {
    controller.stepFilmStock(delta);
    if (mounted) {
      _flashStockBanner(ref.read(filmicStudioControllerProvider));
    }
  }

  void _handleTapHeaderTitle(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (studioState.activeFilmLabSection != FilmLabSection.filmStocks) {
      setState(() {
        _showHistoryPanel = false;
        _isChromeHidden = false;
      });
      clearFilmLabCanvasToolIfUnownedBy(FilmLabSection.filmStocks);
      controller.selectFilmLabSection(FilmLabSection.filmStocks);
      return;
    }
    setState(() {
      _showHistoryPanel = false;
      _isChromeHidden = false;
      _activeStockShelf = _activeStockShelf == FilmStockActiveShelf.saveRecipe
          ? FilmStockActiveShelf.none
          : FilmStockActiveShelf.saveRecipe;
    });
  }

  void _setActiveStockShelf(FilmStockActiveShelf next) {
    setState(() {
      _activeStockShelf = next;
      _isChromeHidden = false;
      if (next != FilmStockActiveShelf.none) {
        _showHistoryPanel = false;
      }
    });
  }

  void _toggleHistoryPanel() {
    setState(() {
      _showHistoryPanel = !_showHistoryPanel;
      _isChromeHidden = false;
      if (_showHistoryPanel) {
        _activeStockShelf = FilmStockActiveShelf.none;
      }
    });
  }

  void _handleCanvasSingleTap() {
    if (_isChromeHidden) {
      setState(() => _isChromeHidden = false);
      return;
    }
    final activeSection = ref
        .read(filmicStudioControllerProvider)
        .activeFilmLabSection;
    final hasOpenShelf =
        activeSection == FilmLabSection.filmStocks &&
        _activeStockShelf != FilmStockActiveShelf.none;
    if (_showHistoryPanel || hasOpenShelf) {
      setState(() {
        _showHistoryPanel = false;
        _activeStockShelf = FilmStockActiveShelf.none;
      });
      return;
    }
    setState(() => _isChromeHidden = true);
  }

  bool _handleHardwareKeyEvent(KeyEvent event) {
    if (!mounted ||
        FilmicCameraApp.isTextInputActive() ||
        !(ModalRoute.of(context)?.isCurrent ?? true)) {
      return false;
    }
    if (ref.read(filmicStudioControllerProvider).activeWorkspace !=
        WorkspaceTab.filmLab) {
      return false;
    }
    if (event is KeyDownEvent &&
        !HardwareKeyboard.instance.isControlPressed &&
        !HardwareKeyboard.instance.isAltPressed &&
        !HardwareKeyboard.instance.isMetaPressed) {
      final key = event.logicalKey;
      if (key == LogicalKeyboardKey.tab ||
          (!SpeedKeyScrubController.hasActiveShellHandler &&
              key == LogicalKeyboardKey.keyF &&
              !HardwareKeyboard.instance.isShiftPressed)) {
        setState(() => _isChromeHidden = !_isChromeHidden);
        return true;
      }
    }
    return false;
  }

  bool _exitSheetOpen = false;

  void _commitFilmLabEditAndReturn(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (studioState.filmLabGradesSelectedPhoto) {
      controller.finishPhotoEdit(keepChanges: true);
      return;
    }
    controller.selectWorkspace(WorkspaceTab.viewfinder);
  }

  Future<void> _navigateBackFromFilmLab(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    bool isSystemBack = false,
  }) async {
    if (_exitSheetOpen) {
      return;
    }
    if (isSystemBack) {
      if (studioState.focusExposureHud.darkroomOneToOneLoupeActive) {
        controller.setDarkroomOneToOneLoupe(active: false);
        return;
      }
      if (_photoViewerKey.currentState?.resetZoomIfZoomed() ?? false) {
        return;
      }
      if (_isChromeHidden) {
        setState(() => _isChromeHidden = false);
        return;
      }
      if (_showHistoryPanel) {
        setState(() => _showHistoryPanel = false);
        return;
      }
      if (studioState.activeFilmLabSection == FilmLabSection.filmStocks &&
          _activeStockShelf != FilmStockActiveShelf.none) {
        setState(() => _activeStockShelf = FilmStockActiveShelf.none);
        return;
      }
      if (studioState.splitCompareEnabled) {
        controller.toggleSplitCompare();
        return;
      }
    }
    if (!studioState.filmLabGradesSelectedPhoto) {
      controller.selectWorkspace(WorkspaceTab.viewfinder);
      return;
    }
    if (!controller.hasUnsavedEditSessionChanges) {
      controller.finishPhotoEdit(keepChanges: false);
      return;
    }
    final clip = studioState.selectedVideoClip;
    final photo = clip == null ? studioState.selectedCapture : null;
    final canSaveCopy =
        (clip != null && !clip.isLogOnly && !clip.isDeveloping) ||
        (photo != null && !photo.isRawOnly && !photo.isDeveloping);
    _exitSheetOpen = true;
    final FilmLabExitDecision decision;
    try {
      decision = await showFilmLabExitEditSheet(
        context,
        isLogVideo: clip?.is10BitLog ?? false,
        isRawPhoto: photo?.summary.hasNegative ?? false,
        canSaveAsCopy: canSaveCopy,
      );
    } finally {
      _exitSheetOpen = false;
    }
    if (!mounted) {
      return;
    }
    switch (decision) {
      case FilmLabExitDecision.saveAsCopy:
        await controller.saveActiveEditAsNewCopy();
      case FilmLabExitDecision.overwrite:
        controller.finishPhotoEdit(keepChanges: true);
      case FilmLabExitDecision.discard:
        controller.finishPhotoEdit(keepChanges: false);
      case FilmLabExitDecision.keepEditing:
        break;
    }
  }

  @override
  Widget build(BuildContext context) {
    ref.listen<CameraCaptureStatus>(
      filmicStudioControllerProvider.select((s) => s.captureStatus),
      (previous, next) {
        if (next is CaptureStatusFailed && next != previous) {
          final messenger = ScaffoldMessenger.maybeOf(context);
          if (messenger == null) {
            return;
          }
          messenger.hideCurrentSnackBar();
          final controller = ref.read(filmicStudioControllerProvider.notifier);
          final snackBar = messenger.showSnackBar(
            SnackBar(
              backgroundColor: FilmicColors.safelightRedAccent,
              behavior: SnackBarBehavior.floating,
              duration: const Duration(
                seconds: LayoutConstants.errorSnackBarDurationSeconds,
              ),
              content: Text(
                FilmicErrorSanitizer.sanitize(next.errorMessage),
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          );
          unawaited(
            snackBar.closed.then((_) {
              if (mounted) {
                controller.clearFailedCaptureStatus();
              }
            }),
          );
        } else if (previous is CaptureStatusFailed &&
            next is! CaptureStatusFailed) {
          ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar();
        }
      },
    );
    ref.listen<Offset>(
      filmicStudioControllerProvider.select(
        (s) => s.focusExposureHud.darkroomLoupeNormalized,
      ),
      (_, nextPos) {
        final latest = ref.read(filmicStudioControllerProvider);
        final active =
            latest.focusExposureHud.darkroomOneToOneLoupeActive &&
            latest.filmLabGradesSelectedPhoto;
        if (!active) {
          return;
        }
        _syncFilmLabLoupeRoi(
          controller: ref.read(filmicStudioControllerProvider.notifier),
          studioState: latest,
          selectedCapture: latest.selectedCapture,
          loupeActive: true,
          viewportNormalizedOverride: nextPos,
        );
      },
    );

    final studioState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice,
          ),
        )
        .state;
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final selectedCapture = studioState.selectedCapture;
    _lastFilmLabDpr = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1.0;
    if (studioState.filmLabGradesSelectedPhoto &&
        selectedCapture != null &&
        !selectedCapture.hasLoadedPreview &&
        !selectedCapture.isDeveloping) {
      unawaited(controller.ensureCapturePreviewLoaded(selectedCapture.id));
    }
    final wantsUngradedCompare =
        studioState.filmLabGradesSelectedPhoto &&
        (studioState.effectiveSplitCompareEnabled ||
            studioState.holdingOriginalCompare);
    if (_evictedUngradedFrameId != null &&
        (wantsUngradedCompare ||
            _evictedUngradedFrameId != selectedCapture?.id)) {
      _evictedUngradedFrameId = null;
    }
    if (studioState.filmLabGradesSelectedPhoto &&
        selectedCapture != null &&
        _evictedUngradedFrameId != selectedCapture.id &&
        _loadingUngradedFrameId != selectedCapture.id &&
        _loadedUngradedFrameId != selectedCapture.id) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _ensureUngradedPreviewLoaded(controller, selectedCapture);
        }
      });
    }
    final loupeActive =
        studioState.focusExposureHud.darkroomOneToOneLoupeActive &&
        studioState.filmLabGradesSelectedPhoto;
    final hasLivePhotoEdits =
        selectedCapture != null &&
        (controller.hasUncommittedFilmLabEdits(selectedCapture) ||
            studioState.editHistory.canUndo ||
            studioState.activeRecipe != selectedCapture.recipeSnapshot ||
            studioState.activeStockId != selectedCapture.stockPreset.id);
    if (loupeActive != _lastLoupeActive ||
        (_loadedFullResFrameId != null &&
            (_loadedFullResFrameId != selectedCapture?.id ||
                hasLivePhotoEdits))) {
      _lastLoupeActive = loupeActive;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          final latest = ref.read(filmicStudioControllerProvider);
          _syncFullResLoupeNeed(
            controller,
            latest,
            latest.selectedCapture,
            latest.focusExposureHud.darkroomOneToOneLoupeActive &&
                latest.filmLabGradesSelectedPhoto,
          );
        }
      });
    }
    _syncFilmLabLoupeRoi(
      controller: controller,
      studioState: studioState,
      selectedCapture: selectedCapture,
      loupeActive: loupeActive,
    );

    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && mounted) {
          unawaited(
            _navigateBackFromFilmLab(
              studioState,
              controller,
              isSystemBack: true,
            ),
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
          _sidewaysQuarterTurns = sidewaysQuarterTurns;
          return StudioSidewaysRotationStage(
            quarterTurns: sidewaysQuarterTurns,
            child: LayoutBuilder(
              builder: (context, studioConstraints) {
                final displayPosture = watchEffectiveDisplayPosture(
                  context,
                  ref,
                );
                final safeInsets = displayPosture.mergeOcclusionInsets(
                  MediaQuery.paddingOf(context),
                  studioConstraints.biggest,
                );
                _lastFilmLabViewportSize = Size(
                  studioConstraints.maxWidth,
                  studioConstraints.maxHeight,
                );
                final foldMode = displayPosture.resolveFoldLayoutMode(
                  studioConstraints.biggest,
                );
                if (foldMode == DisplayFoldLayoutMode.tabletop) {
                  final crease = displayPosture.primaryHorizontalCrease(
                    studioConstraints.biggest,
                  );
                  if (crease != null) {
                    return _buildTabletopLayout(
                      studioState,
                      controller,
                      studioConstraints: studioConstraints,
                      horizontalCrease: crease,
                      safeInsets: safeInsets,
                      sidewaysQuarterTurns: sidewaysQuarterTurns,
                    );
                  }
                }
                if (foldMode == DisplayFoldLayoutMode.book) {
                  final crease = displayPosture.primaryVerticalCrease(
                    studioConstraints.biggest,
                  );
                  if (crease != null) {
                    return _buildBookLayout(
                      studioState,
                      controller,
                      studioConstraints: studioConstraints,
                      verticalCrease: crease,
                      safeInsets: safeInsets,
                      sidewaysQuarterTurns: sidewaysQuarterTurns,
                    );
                  }
                }
                if (StudioLayoutGeometry.isLandscapeStudio(studioConstraints)) {
                  final defaultDockWidth =
                      StudioLayoutGeometry.resolveSideDockWidth(
                        studioConstraints.maxWidth,
                      );
                  final sideDockWidth = _resolveEffectiveSideDockWidth(
                    defaultWidth: defaultDockWidth,
                    viewportWidth: studioConstraints.maxWidth,
                  );
                  return _buildTabletLayout(
                    studioState,
                    controller,
                    safeInsets: safeInsets,
                    sidewaysQuarterTurns: sidewaysQuarterTurns,
                    sideDockWidth: sideDockWidth,
                    defaultSideDockWidth: defaultDockWidth,
                    viewportWidth: studioConstraints.maxWidth,
                  );
                }
                return _buildPhoneLayout(
                  studioState,
                  controller,
                  safeInsets: safeInsets,
                  studioConstraints: studioConstraints,
                  sidewaysQuarterTurns: sidewaysQuarterTurns,
                );
              },
            ),
          );
        },
      ),
    );
  }
}
