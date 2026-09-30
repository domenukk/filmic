import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/api.dart';
import '../../rust/presets.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../../state/filmic_controller.dart';
import '../dials/manual_dials_strip.dart';
import '../scopes/scopes_hud_panel.dart';
import 'focus_exposure_hud_overlay.dart';
import 'shutter_control_deck.dart';
import 'shutter_snap_overlay.dart';
import 'top_telemetry_plate.dart';
import 'video_recording_hud_bar.dart';
import 'viewfinder_canvas.dart';
import 'viewfinder_plate.dart';

/// Primary Phone Camera Viewfinder screen:
/// - Minimal top bar (`1/125 · ISO 100`, `RAW+JPG`, `Grid`, `⋯`)
/// - Full-screen `Expanded` 3:4 viewfinder (~80% of vertical screen height)
/// - On-demand Pro Scopes HUD (256-bin RGB Parade Histogram + 64-col IRE Waveform + AWB Lock)
/// - Single compact film stock strip (or manual exposure dial when toggled)
/// - Clean 3-item bottom shutter deck (Roll Thumbnail | Shutter | Film Lab)
/// - Multi-stage hardware shutter curtain, optical flash, and flying contact-print animation
class ViewfinderWorkspace extends ConsumerStatefulWidget {
  const ViewfinderWorkspace({super.key});

  @override
  ConsumerState<ViewfinderWorkspace> createState() =>
      _ViewfinderWorkspaceState();
}

class _ViewfinderWorkspaceState extends ConsumerState<ViewfinderWorkspace>
    with SingleTickerProviderStateMixin {
  final GlobalKey _workspaceStackKey = GlobalKey();
  final GlobalKey _viewfinderBoxKey = GlobalKey();
  final GlobalKey _rollThumbBoxKey = GlobalKey();
  final FocusNode _hardwareKeyFocusNode = FocusNode(
    debugLabel: 'viewfinder_hardware_key_listener',
  );

  late final AnimationController _shutterAnimController;
  CapturedFrameRecord? _snappedRecord;
  CapturedFrameRecord? _previousCaptureBeforeSnap;
  int? _previousRollCountBeforeSnap;
  Rect _viewfinderRect = const Rect.fromLTWH(0.0, 42.0, 430.0, 768.0);
  Rect _rollThumbRect = const Rect.fromLTWH(24.0, 868.0, 46.0, 46.0);

  bool _showManualDials = false;
  bool _showToolsBar = false;
  bool _showMiniHistogram = false;
  bool _showLiveScopes = false;
  bool _showLevel = false;
  Offset? _focusReticlePoint;
  Timer? _focusReticleTimer;

  @override
  void initState() {
    super.initState();
    _shutterAnimController = AnimationController(
      vsync: this,
      duration: const Duration(
        milliseconds: LayoutConstants.shutterSnapDurationMs,
      ),
    );
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && !_hardwareKeyFocusNode.hasFocus) {
        _hardwareKeyFocusNode.requestFocus();
      }
    });
  }

  @override
  void dispose() {
    _focusReticleTimer?.cancel();
    _hardwareKeyFocusNode.dispose();
    _shutterAnimController.dispose();
    super.dispose();
  }

  Rect? _measureRectRelativeToStack(GlobalKey targetKey) {
    final stackObj = _workspaceStackKey.currentContext?.findRenderObject();
    final targetObj = targetKey.currentContext?.findRenderObject();
    if (stackObj is RenderBox &&
        targetObj is RenderBox &&
        stackObj.hasSize &&
        targetObj.hasSize) {
      final topLeft = targetObj.localToGlobal(Offset.zero, ancestor: stackObj);
      return topLeft & targetObj.size;
    }
    return null;
  }

  void _startShutterSnapAnimation(FilmicStudioState nextState) {
    if (nextState.capturedRoll.isEmpty) {
      return;
    }
    final measuredViewfinder = _measureRectRelativeToStack(_viewfinderBoxKey);
    final measuredRollThumb = _measureRectRelativeToStack(_rollThumbBoxKey);
    setState(() {
      _snappedRecord = nextState.capturedRoll.first;
      _previousCaptureBeforeSnap = nextState.capturedRoll.length > 1
          ? nextState.capturedRoll[1]
          : null;
      _previousRollCountBeforeSnap = nextState.capturedRoll.length - 1;
      if (measuredViewfinder != null) {
        _viewfinderRect = measuredViewfinder;
      }
      if (measuredRollThumb != null) {
        _rollThumbRect = measuredRollThumb;
      }
    });
    _shutterAnimController.forward(from: 0.0);
  }

  KeyEventResult _dispatchHardwareKeyEvent(
    KeyEvent event,
    FilmicStudioController controller,
  ) {
    if (event is! KeyDownEvent) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.space ||
        key == LogicalKeyboardKey.audioVolumeUp ||
        key == LogicalKeyboardKey.audioVolumeDown ||
        key == LogicalKeyboardKey.camera) {
      unawaited(controller.triggerShutterCapture());
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyF ||
        key == LogicalKeyboardKey.cameraFocus) {
      controller.triggerFocusAction();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    if (!_hardwareKeyFocusNode.hasFocus) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && !_hardwareKeyFocusNode.hasFocus) {
          _hardwareKeyFocusNode.requestFocus();
        }
      });
    }
    ref.listen<FilmicStudioState>(
      filmicStudioControllerProvider,
      (previous, next) {
        if (previous != null &&
            next.capturedRoll.isNotEmpty &&
            (previous.capturedRoll.isEmpty ||
                previous.capturedRoll.first.id != next.capturedRoll.first.id)) {
          _startShutterSnapAnimation(next);
        }
      },
    );

    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final liveFrame = studioState.liveFrame;

    return Focus(
      key: const Key('viewfinder_hardware_key_listener'),
      focusNode: _hardwareKeyFocusNode,
      autofocus: true,
      onKeyEvent: (_, event) => _dispatchHardwareKeyEvent(event, controller),
      child: Stack(
        key: _workspaceStackKey,
        fit: StackFit.expand,
        children: <Widget>[
          Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              TopTelemetryPlate(
                studioState: studioState,
                showManualDials: _showManualDials,
                showToolsBar: _showToolsBar,
                showMiniHistogram: _showMiniHistogram,
                showLiveScopes: _showLiveScopes,
                showLevel: _showLevel,
                onToggleManualDials: () =>
                    setState(() => _showManualDials = !_showManualDials),
                onToggleToolsBar: () =>
                    setState(() => _showToolsBar = !_showToolsBar),
                onToggleMiniHistogram: () =>
                    setState(() => _showMiniHistogram = !_showMiniHistogram),
                onToggleLiveScopes: () =>
                    setState(() => _showLiveScopes = !_showLiveScopes),
                onToggleLevel: () => setState(() => _showLevel = !_showLevel),
                onToggleBayerRaw: controller.toggleBayerRawPipeline,
                onToggleFalseColor: controller.toggleFalseColor,
                onToggleZebra: controller.toggleZebraStripes,
                onToggleFocusPeaking: () {
                  final current = studioState.activeRecipe.peakingSensitivity;
                  controller.setFocusPeakingSensitivity(
                    current > 0.01 ? 0.0 : 0.75,
                  );
                },
                onCycleGridMode: controller.cycleGridMode,
                onToggleSplitCompare: controller.toggleSplitCompare,
                onToggleFramingViewMode: controller.toggleFramingViewMode,
                onCycleCaptureMode: () {
                  final nextMode = studioState.captureMode == CaptureMode.video
                      ? CaptureMode.photo
                      : CaptureMode.video;
                  controller.setCaptureMode(nextMode);
                },
                onSelectScene: controller.selectScenePreset,
                onToggleCameraSource: controller.toggleFeedSourceMode,
              ),
              if (studioState.captureMode == CaptureMode.video ||
                  studioState.recordingState is! RecordingIdle)
                VideoRecordingHudBar(
                  studioState: studioState,
                  controller: controller,
                ),
              Expanded(
                child: RepaintBoundary(
                  key: _viewfinderBoxKey,
                  child: switch (liveFrame) {
                    final LiveViewfinderFrame frame =>
                      _buildLiveCanvas(studioState, controller, frame),
                    null => ViewfinderPlate.forLiveState(
                        studioState,
                        onRetry: controller.connectLiveCamera,
                      ),
                  },
                ),
              ),
              if (_showLiveScopes && liveFrame != null)
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    LayoutConstants.space10,
                    0.0,
                    LayoutConstants.space10,
                    LayoutConstants.space4,
                  ),
                  child: ScopesHudPanel(
                    scopes: liveFrame.scopes,
                    displayMode: studioState.scopeDisplayMode,
                    awbAlgorithm: studioState.awbAlgorithm,
                    onSelectDisplayMode: controller.selectScopeDisplayMode,
                    onSelectAwbAlgorithm: controller.selectAwbAlgorithm,
                    onCalibrateOneShotAwb:
                        controller.triggerOneShotAwbCalibration,
                    compact: true,
                  ),
                ),
              if (studioState.activeRecipe.monochromeMode)
                _MonoContrastFilterStrip(
                  activeFilter: studioState.monoContrastFilter,
                  onSelectFilter: controller.setMonoContrastFilter,
                ),
              if (_showManualDials)
                ManualDialsStrip(
                  studioState: studioState,
                  onSelectDial: controller.selectManualDial,
                  onStepDial: controller.stepActiveManualDial,
                  onChangedNormalized: controller.setActiveManualDialNormalized,
                  onResetActiveDial: () =>
                      controller.resetManualDial(studioState.activeDial),
                )
              else
                _QuickFilmStockStrip(
                  catalog: studioState.filmStockCatalog,
                  activeStockId: studioState.activeStockId,
                  savedFilmicRecipes: studioState.savedFilmicRecipes,
                  activeRecipeName: studioState.activeRecipe.name,
                  onSelectStock: controller.selectFilmStock,
                  onSelectSavedFilmicRecipe: controller.loadSavedFilmicRecipe,
                ),
              ShutterControlDeck(
                studioState: studioState,
                shutterAnimation: _shutterAnimController,
                rollThumbnailKey: _rollThumbBoxKey,
                previousCaptureBeforeSnap: _previousCaptureBeforeSnap,
                previousRollCountBeforeSnap: _previousRollCountBeforeSnap,
                onOpenDarkroom: () =>
                    controller.selectWorkspace(WorkspaceTab.darkroom),
                onTriggerShutter: studioState.canReleaseShutter
                    ? controller.triggerShutterCapture
                    : null,
                onOpenFilmLab: () =>
                    controller.selectWorkspace(WorkspaceTab.filmLab),
              ),
            ],
          ),
          ShutterSnapOverlay(
            animation: _shutterAnimController,
            viewfinderRect: _viewfinderRect,
            rollThumbRect: _rollThumbRect,
            snappedRecord: _snappedRecord,
          ),
        ],
      ),
    );
  }

  Widget _buildLiveCanvas(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame frame,
  ) {
    final activeRoute = studioState.routeForPreset(studioState.lensPreset);
    final displayedBmp = studioState.logFlatViewEnabled
        ? frame.ungradedBmpBytes
        : frame.gradedBmpBytes;
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        ViewfinderCanvas(
          gradedBmpBytes: displayedBmp,
          ungradedBmpBytes: frame.ungradedBmpBytes,
          gridMode: studioState.gridMode,
          lensPreset: studioState.lensPreset,
          framingViewMode: studioState.framingViewMode,
          cropFactor:
              activeRoute?.cropFactor ?? LayoutConstants.unscaledCropFactor,
          splitCompareEnabled: studioState.splitCompareEnabled,
          splitCompareRatio: studioState.splitCompareRatio,
          falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
          focusDistanceM: studioState.focusDistanceM,
          focusSharpnessScore: frame.scopes.focusSharpnessScore,
          stockCode: studioState.activeStockPreset.code,
          stockName: studioState.activeStockPreset.name,
          scopes: frame.scopes,
          showMiniHistogram: _showMiniHistogram &&
              !(_showLiveScopes &&
                  (studioState.scopeDisplayMode ==
                          ScopeDisplayMode.dualScopes ||
                      studioState.scopeDisplayMode ==
                          ScopeDisplayMode.rgbParadeHistogram)),
          showLevelIndicator: _showLevel,
          levelAngleDegrees: studioState.horizonRollDegrees,
          routeForPreset: studioState.routeForPreset,
          onUpdateSplitRatio: controller.setSplitCompareRatio,
          onSelectLens: controller.selectLensPreset,
          focusTapPoint: _focusReticlePoint,
          onTapFocusPoint: (offset) {
            setState(() {
              _focusReticlePoint = offset;
            });
            _focusReticleTimer?.cancel();
            _focusReticleTimer =
                Timer(const Duration(milliseconds: 1500), () {
              if (mounted) {
                setState(() => _focusReticlePoint = null);
              }
            });
            controller.setFocusPoint(offset.dx, offset.dy);
          },
        ),
        FocusExposureHudOverlay(
          hudState: studioState.focusExposureHud,
          previewBmpBytes: frame.gradedBmpBytes,
          onTapFocusAndMeter: (norm, size) => unawaited(
            controller.tapFocusAndMeterAt(norm, viewportSize: size),
          ),
          onDragEvThirdStops: (delta) => unawaited(
            controller.dragExposureBiasByThirdStops(delta),
          ),
          onLongPressAeAfLock: (norm) => unawaited(
            controller.toggleAeAfLock(atPoint: norm),
          ),
          onPinchScale: (scale) => unawaited(
            controller.pinchStepFocalLens(scale),
          ),
          onToggleLoupeMagnification: controller.toggleFocusLoupeMagnification,
          onSnapHyperfocal: () => unawaited(
            controller.snapFocusToHyperfocal(),
          ),
        ),
      ],
    );
  }
}

class _QuickFilmStockStrip extends StatefulWidget {
  const _QuickFilmStockStrip({
    required this.catalog,
    required this.activeStockId,
    required this.onSelectStock,
    this.savedFilmicRecipes = const <SavedFilmicRecipeEntry>[],
    this.activeRecipeName = '',
    this.onSelectSavedFilmicRecipe,
  });

  final List<FilmStockPreset> catalog;
  final FilmStockId activeStockId;
  final ValueChanged<FilmStockId> onSelectStock;
  final List<SavedFilmicRecipeEntry> savedFilmicRecipes;
  final String activeRecipeName;
  final ValueChanged<SavedFilmicRecipeEntry>? onSelectSavedFilmicRecipe;

  @override
  State<_QuickFilmStockStrip> createState() => _QuickFilmStockStripState();
}

class _QuickFilmStockStripState extends State<_QuickFilmStockStrip> {
  final Map<FilmStockId, GlobalKey> _itemKeys = <FilmStockId, GlobalKey>{
    for (final id in FilmStockId.values) id: GlobalKey(),
  };

  @override
  void initState() {
    super.initState();
    _scheduleScrollToActive();
  }

  @override
  void didUpdateWidget(covariant _QuickFilmStockStrip oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.activeStockId != widget.activeStockId) {
      _scheduleScrollToActive();
    }
  }

  void _scheduleScrollToActive() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      final targetContext = _itemKeys[widget.activeStockId]?.currentContext;
      if (targetContext != null) {
        Scrollable.ensureVisible(
          targetContext,
          alignment: 0.5,
        );
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: LayoutConstants.filmStockStripHeight,
      child: ShaderMask(
        shaderCallback: (Rect bounds) {
          return const LinearGradient(
            begin: Alignment.centerLeft,
            end: Alignment.centerRight,
            colors: <Color>[
              Colors.transparent,
              Colors.black,
              Colors.black,
              Colors.transparent,
            ],
            stops: <double>[0.0, 0.03, 0.97, 1.0],
          ).createShader(bounds);
        },
        blendMode: BlendMode.dstIn,
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space12),
          child: Row(
            children: <Widget>[
            for (final preset in widget.catalog)
              Padding(
                key: _itemKeys[preset.id],
                padding: const EdgeInsets.only(right: LayoutConstants.space6),
                child: InkWell(
                  key: Key('quick_stock_${preset.slug}'),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  onTap: () => widget.onSelectStock(preset.id),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space10,
                      vertical: LayoutConstants.space6,
                    ),
                    decoration: BoxDecoration(
                      color: preset.id == widget.activeStockId
                          ? FilmicColors.elevatedRowSurface
                          : Colors.transparent,
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusPill),
                      border: Border.all(
                        color: preset.id == widget.activeStockId
                            ? FilmicColors.brassDialAccent
                            : Colors.transparent,
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        Container(
                          width: 6.0,
                          height: 6.0,
                          decoration: BoxDecoration(
                            color: preset.accentColor,
                            shape: BoxShape.circle,
                          ),
                        ),
                        const SizedBox(width: LayoutConstants.space6),
                        Text(
                          preset.name,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: preset.id == widget.activeStockId
                                ? FilmicColors.silverHalidePrimary
                                : FilmicColors.seleniumSecondary,
                            fontWeight: preset.id == widget.activeStockId
                                ? FontWeight.w600
                                : FontWeight.w400,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            if (widget.savedFilmicRecipes.isNotEmpty) ...<Widget>[
              Container(
                width: 1.0,
                height: 18.0,
                margin: const EdgeInsets.symmetric(horizontal: LayoutConstants.space6),
                color: FilmicColors.hairlineDivider,
              ),
              for (final entry in widget.savedFilmicRecipes)
                Padding(
                  padding: const EdgeInsets.only(right: LayoutConstants.space6),
                  child: InkWell(
                    key: Key('quick_saved_filmic_${entry.fileName}'),
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                    onTap: () => widget.onSelectSavedFilmicRecipe?.call(entry),
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space10,
                        vertical: LayoutConstants.space6,
                      ),
                      decoration: BoxDecoration(
                        color: entry.recipe.name == widget.activeRecipeName
                            ? FilmicColors.elevatedRowSurface
                            : Colors.transparent,
                        borderRadius:
                            BorderRadius.circular(LayoutConstants.radiusPill),
                        border: Border.all(
                          color: entry.recipe.name == widget.activeRecipeName
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.hairlineDivider,
                        ),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          const Icon(
                            Icons.movie_filter_outlined,
                            size: 11.0,
                            color: FilmicColors.brassDialAccent,
                          ),
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            entry.recipe.name,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: entry.recipe.name == widget.activeRecipeName
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.silverHalidePrimary,
                              fontWeight: entry.recipe.name == widget.activeRecipeName
                                  ? FontWeight.w600
                                  : FontWeight.w400,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
            ],
          ],
        ),
      ),
    ),
  );
}
}

class _MonoContrastFilterStrip extends StatelessWidget {
  const _MonoContrastFilterStrip({
    required this.activeFilter,
    required this.onSelectFilter,
  });

  final MonoContrastGlassFilter activeFilter;
  final ValueChanged<MonoContrastGlassFilter> onSelectFilter;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      key: const Key('mono_contrast_filter_strip'),
      height: LayoutConstants.tactileDialRowHeight,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
        ),
        child: Row(
          children: <Widget>[
            for (final filter in MonoContrastGlassFilter.values)
              Padding(
                padding: const EdgeInsets.only(right: LayoutConstants.space6),
                child: InkWell(
                  key: Key('mono_filter_chip_${filter.name}'),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  onTap: () => onSelectFilter(filter),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space4,
                    ),
                    decoration: BoxDecoration(
                      color: filter == activeFilter
                          ? FilmicColors.elevatedRowSurface
                          : Colors.transparent,
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusPill),
                      border: Border.all(
                        color: filter == activeFilter
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.hairlineDivider,
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        Container(
                          width: LayoutConstants.space6,
                          height: LayoutConstants.space6,
                          decoration: BoxDecoration(
                            color: filter.glassColor,
                            shape: BoxShape.circle,
                          ),
                        ),
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          filter.label,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: filter == activeFilter
                                ? FilmicColors.silverHalidePrimary
                                : FilmicColors.seleniumSecondary,
                            fontWeight: filter == activeFilter
                                ? FontWeight.w600
                                : FontWeight.w400,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
