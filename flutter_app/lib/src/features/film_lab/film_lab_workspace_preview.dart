import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api.dart';
import '../../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import '../darkroom/darkroom_interactive_viewer.dart';
import '../darkroom/darkroom_loupe_overlay.dart';
import '../dials/tactile_dial_row.dart';
import '../viewfinder/live_preview_surface.dart';
import '../viewfinder/viewfinder_canvas.dart';
import '../viewfinder/viewfinder_canvas_overlays.dart';
import '../viewfinder/viewfinder_plate.dart';
import 'film_lab_canvas_tool_bar.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'film_lab_stock_banner.dart';
import 'optics_perspective_and_format_widgets.dart';
import 'video_timeline_scrubber.dart'
    show acquireVideoReframeAlignmentGrid, resetVideoReframeAlignmentGridSafely;

part 'film_lab_video_reframe_gesture_stage.dart';

/// Isolated `ConsumerWidget` + `RepaintBoundary` wrapper around
/// [FilmLabWorkspacePreviewStack] so 30 FPS `liveFrame` camera updates only
/// rebuild and repaint the preview canvas without touching the controls sheet.
class FilmLabLivePreviewConsumer extends ConsumerWidget {
  const FilmLabLivePreviewConsumer({
    super.key,
    required this.controller,
    required this.photoViewerKey,
    required this.loadedUngradedFrameId,
    required this.loadedUngradedBmpBytes,
    this.loadedFullResFrameId,
    this.loadedFullResBytes,
    required this.resolveLoupeRoiCrop,
    this.loupeRoiListenable,
    required this.stockBannerLabel,
    required this.onStepFilmStock,
    this.isChromeHidden = false,
    this.onSingleTap,
    this.overlayLeftInset = 0.0,
    this.overlayRightInset = 0.0,
    this.overlayBottomInset = 0.0,
    this.viewportQuarterTurns = 0,
    this.centerPreviewInStage = false,
  });

  final FilmicStudioController controller;
  final GlobalKey<DarkroomInteractiveViewerState> photoViewerKey;
  final String? loadedUngradedFrameId;
  final Uint8List? loadedUngradedBmpBytes;
  final String? loadedFullResFrameId;
  final Uint8List? loadedFullResBytes;
  final LoupeRoiCropResult? Function(
    FilmicStudioState studioState,
    CapturedFrameRecord? selectedCapture,
  )
  resolveLoupeRoiCrop;
  final ValueListenable<LoupeRoiCropResult?>? loupeRoiListenable;
  final String? stockBannerLabel;
  final ValueChanged<int> onStepFilmStock;
  final bool isChromeHidden;
  final VoidCallback? onSingleTap;
  final double overlayLeftInset;
  final double overlayRightInset;
  final double overlayBottomInset;
  final int viewportQuarterTurns;
  final bool centerPreviewInStage;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final previewState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice,
          ),
        )
        .state;
    return RepaintBoundary(
      child: FilmLabWorkspacePreviewStack(
        studioState: previewState,
        controller: controller,
        photoViewerKey: photoViewerKey,
        loadedUngradedFrameId: loadedUngradedFrameId,
        loadedUngradedBmpBytes: loadedUngradedBmpBytes,
        loadedFullResFrameId: loadedFullResFrameId,
        loadedFullResBytes: loadedFullResBytes,
        fullResLoupeRoiCrop: resolveLoupeRoiCrop(
          previewState,
          previewState.selectedCapture,
        ),
        fullResLoupeRoiListenable: loupeRoiListenable,
        stockBannerLabel: stockBannerLabel,
        isChromeHidden: isChromeHidden,
        viewportQuarterTurns: viewportQuarterTurns,
        overlayLeftInset: overlayLeftInset,
        overlayRightInset: overlayRightInset,
        overlayBottomInset: overlayBottomInset,
        centerPreviewInStage: centerPreviewInStage,
        onSingleTap: onSingleTap,
        onStepFilmStock: onStepFilmStock,
      ),
    );
  }
}

/// Live viewfinder or selected photo grading preview stack with stock banner
/// and Vernier dial-scrubbing HUD overlay for `FilmLabWorkspace`.
class FilmLabWorkspacePreviewStack extends StatelessWidget {
  const FilmLabWorkspacePreviewStack({
    super.key,
    required this.studioState,
    required this.controller,
    required this.photoViewerKey,
    required this.loadedUngradedFrameId,
    required this.loadedUngradedBmpBytes,
    this.loadedFullResFrameId,
    this.loadedFullResBytes,
    this.fullResLoupeRoiCrop,
    this.fullResLoupeRoiListenable,
    required this.stockBannerLabel,
    required this.onStepFilmStock,
    this.isChromeHidden = false,
    this.onSingleTap,
    this.overlayLeftInset = 0.0,
    this.overlayRightInset = 0.0,
    this.overlayBottomInset = 0.0,
    this.viewportQuarterTurns = 0,
    this.centerPreviewInStage = false,
  });

  static final Uint8List _emptyBmpBytes = Uint8List(0);

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final GlobalKey<DarkroomInteractiveViewerState> photoViewerKey;
  final String? loadedUngradedFrameId;
  final Uint8List? loadedUngradedBmpBytes;
  final String? loadedFullResFrameId;
  final Uint8List? loadedFullResBytes;
  final LoupeRoiCropResult? fullResLoupeRoiCrop;
  final ValueListenable<LoupeRoiCropResult?>? fullResLoupeRoiListenable;
  final String? stockBannerLabel;
  final ValueChanged<int> onStepFilmStock;
  final bool isChromeHidden;
  final VoidCallback? onSingleTap;
  final double overlayLeftInset;
  final double overlayRightInset;
  final double overlayBottomInset;
  final int viewportQuarterTurns;
  final bool centerPreviewInStage;

  @override
  Widget build(BuildContext context) {
    final safeInsets = MediaQuery.paddingOf(context);
    final effectiveBottomInset = overlayBottomInset > 0.0
        ? overlayBottomInset
        : safeInsets.bottom;
    final frameConfig = studioState.filmLabGradesSelectedPhoto
        ? controller.effectivePhotoFrameConfig
        : studioState.photoFrameConfig;
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        _buildPreviewWidget(safeInsets),
        Positioned.fill(
          left: overlayLeftInset,
          right: overlayRightInset,
          bottom: effectiveBottomInset,
          child: FilmLabStockBanner(
            activePreset: studioState.activeStockPreset,
            bannerLabel: stockBannerLabel,
          ),
        ),
        if (frameConfig.isEnabled)
          Positioned(
            top:
                safeInsets.top +
                (studioState.effectiveSplitCompareEnabled
                    ? LayoutConstants.space48
                    : LayoutConstants.space8),
            left:
                (overlayLeftInset > 0.0 ? overlayLeftInset : safeInsets.left) +
                LayoutConstants.space8,
            child: _FilmLabActiveFrameBadge(
              preset: frameConfig.preset,
              onCyclePreset: () =>
                  controller.setPhotoFramePreset(frameConfig.preset.nextPreset),
              onDisableFrame: () =>
                  controller.setPhotoFramePreset(PhotoFramePreset.off),
            ),
          ),
        Positioned(
          left: overlayLeftInset,
          right: overlayRightInset,
          bottom: effectiveBottomInset,
          child: ValueListenableBuilder<ActiveDialScrubState?>(
            valueListenable: activeDialScrubNotifier,
            builder: (context, scrubState, _) {
              if (scrubState == null) {
                return const SizedBox.shrink();
              }
              return VernierScaleOverlayBar(scrubState: scrubState);
            },
          ),
        ),
      ],
    );
  }

  Widget _buildPreviewWidget(EdgeInsets safeInsets) {
    final selectedVideoClip = studioState.selectedVideoClip;
    if (studioState.filmLabGradesSelectedPhoto && selectedVideoClip != null) {
      return _buildVideoGradingPreview(selectedVideoClip, safeInsets);
    }
    final selectedCapture = studioState.selectedCapture;
    if (studioState.filmLabGradesSelectedPhoto && selectedCapture != null) {
      return _buildPhotoGradingPreview(selectedCapture, safeInsets);
    }
    if (studioState.filmLabGradesSelectedPhoto && studioState.isRollRestoring) {
      return const ViewfinderPlate(
        key: FilmicWidgetKeys.viewfinderPlateEmptyRoll,
        kind: ViewfinderPlateKind.emptyRoll,
        isRollRestoring: true,
      );
    }
    return switch (studioState.effectiveLiveViewfinderFrame) {
      final LiveViewfinderFrame frame => _buildLiveGradingPreview(
        frame,
        safeInsets,
      ),
      null => ViewfinderPlate.forLiveState(
        studioState,
        onRetry: controller.connectLiveCamera,
        onOpenSettings: controller.toggleFeedSourceMode,
        onImportPhoto: () => unawaited(
          controller.pickAndImportExternalPhoto(openInFilmLab: true),
        ),
        onOpenDarkroom: () => controller.selectWorkspace(WorkspaceTab.darkroom),
      ),
    };
  }

  Widget _buildVideoGradingPreview(
    VideoRollItem selectedVideoClip,
    EdgeInsets safeInsets,
  ) {
    final frameCount = selectedVideoClip.recordedFrameBmps.length;
    final clampedIdx = frameCount > 0
        ? selectedVideoClip.selectedPreviewFrameIndex.clamp(0, frameCount - 1)
        : 0;
    final gradedBytes = selectedVideoClip.posterBmpBytes.isNotEmpty
        ? selectedVideoClip.posterBmpBytes
        : (frameCount > 0
              ? selectedVideoClip.recordedFrameBmps[clampedIdx]
              : _emptyBmpBytes);
    final baselineBmp = selectedVideoClip.ungradedPosterBmpBytes;
    final ungradedBytes = (baselineBmp != null && baselineBmp.isNotEmpty)
        ? baselineBmp
        : (frameCount > 0
              ? selectedVideoClip.recordedFrameBmps[clampedIdx]
              : gradedBytes);
    final entryEditBytes = controller.entryEditCompareBytesForVideo(
      selectedVideoClip.id,
    );
    final compare = _resolveCompareState(
      ungradedBytes: ungradedBytes,
      entryEditBytes: entryEditBytes,
      sourceBadge: selectedVideoClip.is10BitLog
          ? StringConstants.splitCompareOriginalLogBadge
          : null,
    );
    final reframe = selectedVideoClip.reframe;
    final applyVideoReframe =
        !reframe.isIdentity && !studioState.holdingOriginalCompare;
    Widget videoCanvas = ViewfinderCanvas(
      key: FilmicFilmLabKeys.filmLabPhotoGradingCanvas,
      gradedBmpBytes: gradedBytes,
      ungradedBmpBytes: compare.bytes,
      gridMode: ViewfinderGridMode.none,
      framingViewMode: FramingViewMode.cropView,
      cropFactor: LayoutConstants.unscaledCropFactor,
      contentScale: applyVideoReframe
          ? reframe.cropZoom
          : LayoutConstants.unscaledCropFactor,
      contentScaleAlignment: applyVideoReframe
          ? Alignment(reframe.panX, reframe.panY)
          : Alignment.center,
      frameWidth: selectedVideoClip.width,
      frameHeight: selectedVideoClip.height,
      splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
      splitCompareRatio: studioState.effectiveSplitCompareRatio,
      holdingOriginalCompare: studioState.holdingOriginalCompare,
      beforeCompareLabel: compare.label,
      suppressBeforeComparePill: compare.showInteractivePill,
      interactiveSplitDrag: false,
      falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
      focusDistanceM: studioState.focusDistanceM,
      focusSharpnessScore: 0.0,
      stockCode: studioState.activeStockPreset.code,
      stockName: studioState.activeStockPreset.name,
      isRecipeModified:
          studioState.activeRecipe != studioState.activeStockPreset.recipe,
      framingAspectRatio: studioState.activeRecipe.typedFramingMask,
      desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
      pinFrameToTop: false,
      centerFrame: true,
      onUpdateSplitRatio: controller.setSplitCompareRatio,
    );
    if (!studioState.holdingOriginalCompare &&
        !studioState.effectiveSplitCompareEnabled) {
      videoCanvas = _VideoReframeGestureStage(
        reframe: reframe,
        onUpdateReframe: controller.setVideoReframe,
        onGestureActiveChanged: controller.setVideoReframeGestureActive,
        onSingleTap: onSingleTap,
        onStepFilmStock: onStepFilmStock,
        onResetViewerZoom: () {
          photoViewerKey.currentState?.resetZoomIfZoomed();
        },
        child: videoCanvas,
      );
    }
    return _buildInteractiveGradingStack(
      viewerKey: photoViewerKey,
      contentId: selectedVideoClip.id,
      gradedBytes: gradedBytes,
      ungradedBytes: ungradedBytes,
      compareBytes: compare.bytes,
      interactiveBaselineLabel: compare.showInteractivePill
          ? compare.pillText
          : null,
      frameWidth: selectedVideoClip.width,
      frameHeight: selectedVideoClip.height,
      safeInsets: safeInsets,
      canvas: videoCanvas,
    );
  }

  ({Uint8List bytes, String? label, String pillText, bool showInteractivePill})
  _resolveCompareState({
    required Uint8List ungradedBytes,
    required Uint8List? entryEditBytes,
    required String? sourceBadge,
  }) {
    final useEntryEdit =
        entryEditBytes != null &&
        studioState.splitCompareBaseline ==
            SplitCompareBaseline.sessionEntryEdit;
    final label = useEntryEdit
        ? StringConstants.splitCompareOriginalEditBadge
        : sourceBadge;
    return (
      bytes: useEntryEdit ? entryEditBytes : ungradedBytes,
      label: label,
      pillText: label ?? StringConstants.splitCompareUngradedLabel,
      showInteractivePill:
          entryEditBytes != null &&
          studioState.splitCompareEnabled &&
          !studioState.holdingOriginalCompare,
    );
  }

  Uint8List _resolveUngradedPhotoBytes(CapturedFrameRecord selectedCapture) {
    if (selectedCapture.summary.hasInMemoryUngradedPreview) {
      return selectedCapture.summary.ungradedBmpBytes;
    }
    return loadedUngradedFrameId == selectedCapture.id
        ? (loadedUngradedBmpBytes ?? _emptyBmpBytes)
        : _emptyBmpBytes;
  }

  Widget _buildInteractiveGradingStack({
    required String contentId,
    required Uint8List gradedBytes,
    required Uint8List ungradedBytes,
    required Uint8List compareBytes,
    required int frameWidth,
    required int frameHeight,
    required EdgeInsets safeInsets,
    required Widget canvas,
    String? interactiveBaselineLabel,
    bool clearBrightlineBrackets = false,
    Uint8List? fullResLoupeBytes,
    LoupeRoiCropResult? fullResLoupeRoiCrop,
    int nativeLoupeWidth = 0,
    int nativeLoupeHeight = 0,
    Key? viewerKey,
    int imageQuarterTurns = 0,
  }) {
    final contentAspect = frameWidth > 0 && frameHeight > 0
        ? frameWidth / frameHeight
        : null;
    final stagedCanvas = StudioStagePositionedFrame(
      isChromeHidden: false,
      leftOverlayClearance: overlayLeftInset,
      rightOverlayClearance: overlayRightInset,
      contentAspectRatio: contentAspect,
      centerInAvailableBounds: centerPreviewInStage,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          canvas,
          ListenableBuilder(
            listenable: Listenable.merge(<Listenable>[
              activeDialScrubNotifier,
              videoReframeAlignmentGridNotifier,
            ]),
            builder: (context, _) {
              final scrubState = activeDialScrubNotifier.value;
              final showGrid =
                  (scrubState?.showAlignmentGrid ?? false) ||
                  videoReframeAlignmentGridNotifier.value;
              if (!showGrid) {
                return const SizedBox.shrink();
              }
              if (contentAspect != null && contentAspect > 0.0) {
                return Center(
                  child: AspectRatio(
                    aspectRatio: contentAspect,
                    child: const PerspectiveAlignmentGridOverlay(),
                  ),
                );
              }
              return const PerspectiveAlignmentGridOverlay();
            },
          ),
        ],
      ),
    );
    final useFullResLoupe =
        fullResLoupeBytes != null && fullResLoupeBytes.isNotEmpty;
    final loupeGradedBytes = useFullResLoupe ? fullResLoupeBytes : gradedBytes;
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        DarkroomInteractiveViewer(
          key: viewerKey,
          gestureDetectorKey: FilmicFilmLabKeys.filmLabLoupeGestureDetector,
          interactiveViewerKey: FilmicFilmLabKeys.filmLabInteractiveViewer,
          contentId: contentId,
          splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
          splitCompareRatio: studioState.effectiveSplitCompareRatio,
          onUpdateSplitRatio: controller.setSplitCompareRatio,
          onHoldOriginalCompareChanged: controller.setHoldingOriginalCompare,
          onLongPressLoupeChanged: controller.setDarkroomOneToOneLoupe,
          onSwipeNext: () => onStepFilmStock(1),
          onSwipePrevious: () => onStepFilmStock(-1),
          onSingleTap: onSingleTap,
          viewportQuarterTurns: viewportQuarterTurns,
          child: stagedCanvas,
        ),
        ValueListenableBuilder<FilmLabCanvasToolState>(
          valueListenable: filmLabCanvasToolNotifier,
          builder: (context, toolState, _) {
            if (!toolState.isActive) {
              return const SizedBox.shrink();
            }
            final toolOverlay = FilmLabCanvasToolOverlay(
              recipe: studioState.activeRecipe,
              gradedBytes: gradedBytes,
              ungradedBytes: ungradedBytes,
              onUpdateRecipe: controller.updateRecipe,
              showFloatingBar: false,
              labelCounterQuarterTurns: -imageQuarterTurns,
            );
            // Picker and mask coordinates are normalized to the image buffer,
            // so the overlay turns with a counter-rotated live image.
            final overlay = imageQuarterTurns == 0
                ? toolOverlay
                : RotatedBox(
                    quarterTurns: imageQuarterTurns,
                    child: toolOverlay,
                  );
            return StudioStagePositionedFrame(
              isChromeHidden: false,
              leftOverlayClearance: overlayLeftInset,
              rightOverlayClearance: overlayRightInset,
              contentAspectRatio: contentAspect,
              transparentBackground: true,
              centerInAvailableBounds: centerPreviewInStage,
              child: contentAspect != null && contentAspect > 0.0
                  ? Center(
                      child: AspectRatio(
                        aspectRatio: contentAspect,
                        child: overlay,
                      ),
                    )
                  : overlay,
            );
          },
        ),
        Positioned(
          left:
              (overlayLeftInset > 0.0 ? overlayLeftInset : safeInsets.left) +
              LayoutConstants.space10,
          right:
              (overlayRightInset > 0.0 ? overlayRightInset : safeInsets.right) +
              LayoutConstants.space10,
          bottom:
              math.max(overlayBottomInset, safeInsets.bottom) +
              LayoutConstants.space12,
          child: ValueListenableBuilder<FilmLabCanvasToolState>(
            valueListenable: filmLabCanvasToolNotifier,
            builder: (context, toolState, _) {
              if (!toolState.isActive) {
                return const SizedBox.shrink();
              }
              return Center(
                child: FilmLabCanvasToolBar(
                  toolState: toolState,
                  recipe: studioState.activeRecipe,
                  toolNotifier: filmLabCanvasToolNotifier,
                  onUpdateRecipe: controller.updateRecipe,
                ),
              );
            },
          ),
        ),
        if (interactiveBaselineLabel != null)
          _buildInteractiveSplitBaselineOverlay(
            label: interactiveBaselineLabel,
            contentAspect: contentAspect,
            clearBrightlineBrackets: clearBrightlineBrackets,
          ),
        if (studioState.focusExposureHud.darkroomOneToOneLoupeActive)
          DarkroomOneToOneLoupeConsumer(
            previewBmpBytes:
                studioState.holdingOriginalCompare && compareBytes.isNotEmpty
                ? compareBytes
                : loupeGradedBytes,
            fullResRoiListenable: fullResLoupeRoiListenable,
            fullResRoiCrop: fullResLoupeRoiCrop,
            suppressFullResRoi: studioState.holdingOriginalCompare,
            frameAspectRatio: frameHeight > 0
                ? frameWidth / frameHeight
                : LayoutConstants.unscaledCropFactor,
            nativeImageWidth:
                useFullResLoupe && !studioState.holdingOriginalCompare
                ? nativeLoupeWidth
                : 0,
            nativeImageHeight:
                useFullResLoupe && !studioState.holdingOriginalCompare
                ? nativeLoupeHeight
                : 0,
            isChromeHidden:
                DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
                  isChromeHidden: isChromeHidden,
                  expandStageWhenChromeHidden: false,
                  centerInAvailableBounds: centerPreviewInStage,
                ),
            viewportQuarterTurns: viewportQuarterTurns,
            imageQuarterTurns: imageQuarterTurns,
          ),
      ],
    );
  }

  Widget _buildInteractiveSplitBaselineOverlay({
    required String label,
    required double? contentAspect,
    required bool clearBrightlineBrackets,
  }) {
    final pill = Align(
      alignment: Alignment.topLeft,
      child: Padding(
        padding: EdgeInsets.only(
          left: clearBrightlineBrackets
              ? LayoutConstants.viewfinderCornerOverlayHorizontalInset
              : LayoutConstants.space28,
          top: clearBrightlineBrackets
              ? LayoutConstants.viewfinderCornerOverlayTopInset
              : LayoutConstants.space28,
        ),
        child: Semantics(
          button: true,
          label: FilmicFilmLabStrings.filmLabSplitBaselineToggleTooltip,
          value: label,
          child: Tooltip(
            message: FilmicFilmLabStrings.filmLabSplitBaselineToggleTooltip,
            child: MouseRegion(
              cursor: SystemMouseCursors.click,
              child: GestureDetector(
                key: FilmicFilmLabKeys.filmLabSplitBaselinePill,
                behavior: HitTestBehavior.opaque,
                onTap: () {
                  unawaited(FilmicHapticService.instance.triggerDetent());
                  controller.toggleSplitCompareBaseline();
                },
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Align(
                    alignment: Alignment.topLeft,
                    widthFactor: 1.0,
                    heightFactor: 1.0,
                    child: ViewfinderCurtainPill(
                      label: label,
                      isHighlighted:
                          studioState.splitCompareBaseline ==
                          SplitCompareBaseline.sessionEntryEdit,
                      showCycleCue: true,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    return StudioStagePositionedFrame(
      isChromeHidden: false,
      leftOverlayClearance: overlayLeftInset,
      rightOverlayClearance: overlayRightInset,
      contentAspectRatio: contentAspect,
      transparentBackground: true,
      centerInAvailableBounds: centerPreviewInStage,
      child: contentAspect != null && contentAspect > 0.0
          ? Center(
              child: AspectRatio(aspectRatio: contentAspect, child: pill),
            )
          : pill,
    );
  }

  Widget _buildPhotoGradingPreview(
    CapturedFrameRecord selectedCapture,
    EdgeInsets safeInsets,
  ) {
    final ungradedBytes = _resolveUngradedPhotoBytes(selectedCapture);
    final entryEditBytes = controller.entryEditCompareBytesForPhoto(
      selectedCapture.id,
    );
    final compare = _resolveCompareState(
      ungradedBytes: ungradedBytes,
      entryEditBytes: entryEditBytes,
      sourceBadge: selectedCapture.summary.hasNegative
          ? StringConstants.splitCompareOriginalRawBadge
          : null,
    );
    final canUseSavedDiskLoupeBytes =
        !controller.hasUncommittedFilmLabEdits(selectedCapture) &&
        !studioState.editHistory.canUndo &&
        studioState.activeRecipe == selectedCapture.recipeSnapshot &&
        studioState.activeStockId == selectedCapture.stockPreset.id;
    final fullResBytes =
        canUseSavedDiskLoupeBytes && loadedFullResFrameId == selectedCapture.id
        ? loadedFullResBytes
        : null;
    return _buildInteractiveGradingStack(
      viewerKey: photoViewerKey,
      contentId: selectedCapture.id,
      gradedBytes: selectedCapture.summary.previewBmpBytes,
      ungradedBytes: ungradedBytes,
      compareBytes: compare.bytes,
      interactiveBaselineLabel: compare.showInteractivePill
          ? compare.pillText
          : null,
      clearBrightlineBrackets: selectedCapture.showFullNegative,
      frameWidth: selectedCapture.summary.width,
      frameHeight: selectedCapture.summary.height,
      safeInsets: safeInsets,
      fullResLoupeBytes: fullResBytes,
      fullResLoupeRoiCrop: fullResLoupeRoiCrop,
      nativeLoupeWidth: selectedCapture.summary.width,
      nativeLoupeHeight: selectedCapture.summary.height,
      canvas: ViewfinderCanvas(
        key: FilmicFilmLabKeys.filmLabPhotoGradingCanvas,
        gradedBmpBytes: selectedCapture.summary.previewBmpBytes,
        ungradedBmpBytes: compare.bytes,
        gridMode: ViewfinderGridMode.none,
        framingViewMode: selectedCapture.showFullNegative
            ? FramingViewMode.frameLines
            : FramingViewMode.cropView,
        opticalAspectMaskInFullSensor: selectedCapture.showFullNegative,
        cropFactor: selectedCapture.showFullNegative
            ? (studioState
                      .focalStopNearest(selectedCapture.lensFocalMm)
                      ?.cropFactor ??
                  LayoutConstants.unscaledCropFactor)
            : LayoutConstants.unscaledCropFactor,
        frameWidth: selectedCapture.summary.width,
        frameHeight: selectedCapture.summary.height,
        splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
        splitCompareRatio: studioState.effectiveSplitCompareRatio,
        holdingOriginalCompare: studioState.holdingOriginalCompare,
        beforeCompareLabel: compare.label,
        suppressBeforeComparePill: compare.showInteractivePill,
        interactiveSplitDrag: false,
        falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
        focusDistanceM: selectedCapture.focusDistanceM,
        focusSharpnessScore: selectedCapture.summary.scopes.focusSharpnessScore,
        stockCode: studioState.activeStockPreset.code,
        stockName: studioState.activeStockPreset.name,
        isRecipeModified:
            studioState.activeRecipe != studioState.activeStockPreset.recipe,
        framingAspectRatio: selectedCapture.showFullNegative
            ? studioState.activeRecipe.typedFramingMask
            : FramingAspectRatio.openGate,
        desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
        pinFrameToTop: false,
        centerFrame: true,
        onUpdateSplitRatio: controller.setSplitCompareRatio,
      ),
    );
  }

  Widget _buildLiveGradingPreview(
    LiveViewfinderFrame frame,
    EdgeInsets safeInsets,
  ) {
    final effectiveCrop = studioState.displayedViewfinderCropFactor;
    final streamingEquivMm =
        studioState.displayedViewfinderSensorEquivalentFocalMm;
    final isVideoLogFlat =
        (studioState.captureMode == CaptureMode.video ||
            studioState.recordingState is RecordingActive) &&
        studioState.logFlatViewEnabled;
    final allowFlutterTexture = canRenderFlutterTextureLivePreview(
      splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
      holdingOriginalCompare: studioState.holdingOriginalCompare,
      logFlatViewEnabled: isVideoLogFlat,
    );
    final displayedBmp = isVideoLogFlat && frame.ungradedBmpBytes.isNotEmpty
        ? frame.ungradedBmpBytes
        : frame.gradedBmpBytes;
    final liveSurface = switch (studioState.livePreviewSurface) {
      LivePreviewSurface.bitmapFrames => null,
      LivePreviewSurface.gpuCanvas ||
      LivePreviewSurface.flutterTexture => livePreviewSurfaceWidget(
        studioState.livePreviewSurface,
        previewTextureId: studioState.previewTextureId,
        renderMode: studioState.previewRenderMode,
        lensFacing: studioState.hardwareCapabilities.lensFacing,
        cropScale: studioState.framingViewMode == FramingViewMode.cropView
            ? effectiveCrop
            : LayoutConstants.unscaledCropFactor,
        frameCropFactor: studioState.liveFrameCropFactor,
        framingViewMode: studioState.framingViewMode,
        targetFocalMm: studioState.effectiveLensFocalMm,
        streamingSensorEquivalentFocalMm: streamingEquivMm,
        instantCropTransition: studioState.focusExposureHud.isPinchZooming,
        allowFlutterTexture: allowFlutterTexture,
      ),
    };
    // A portrait-locked phone held sideways rotates the whole stage so the
    // controls read upright. A captured photo should turn with it, but a live
    // camera frame must stay registered with the real world, so its image
    // layers are turned back and it is laid out with its axes swapped.
    final imageQuarterTurns = -viewportQuarterTurns;
    final swapsAxes = viewportQuarterTurns.isOdd;
    final displayedWidth = swapsAxes ? frame.height : frame.width;
    final displayedHeight = swapsAxes ? frame.width : frame.height;
    return _buildInteractiveGradingStack(
      contentId: 'film_lab_live_frame',
      gradedBytes: displayedBmp,
      ungradedBytes: frame.ungradedBmpBytes,
      compareBytes: frame.ungradedBmpBytes,
      frameWidth: displayedWidth,
      frameHeight: displayedHeight,
      imageQuarterTurns: imageQuarterTurns,
      safeInsets: safeInsets,
      canvas: ViewfinderCanvas(
        liveSurface: liveSurface,
        gradedBmpBytes: displayedBmp,
        ungradedBmpBytes: frame.ungradedBmpBytes,
        gridMode: ViewfinderGridMode.none,
        activeStop: studioState.activeLensRoute,
        framingViewMode: studioState.framingViewMode,
        opticalAspectMaskInFullSensor: true,
        cropFactor: effectiveCrop,
        frameCropFactor: studioState.liveFrameCropFactor,
        streamingSensorEquivalentFocalMm: streamingEquivMm,
        instantCropTransition: studioState.focusExposureHud.isPinchZooming,
        lensFacing: studioState.hardwareCapabilities.lensFacing,
        frameWidth: displayedWidth,
        frameHeight: displayedHeight,
        imageQuarterTurns: imageQuarterTurns,
        splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
        splitCompareRatio: studioState.effectiveSplitCompareRatio,
        holdingOriginalCompare: studioState.holdingOriginalCompare,
        interactiveSplitDrag: false,
        falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
        focusDistanceM: studioState.focusDistanceM,
        focusSharpnessScore: frame.scopes.focusSharpnessScore,
        stockCode: studioState.activeStockPreset.code,
        stockName: studioState.activeStockPreset.name,
        isRecipeModified:
            studioState.activeRecipe != studioState.activeStockPreset.recipe,
        framingAspectRatio: studioState.isRecordingVideo
            ? FramingAspectRatio.openGate
            : studioState.activeRecipe.typedFramingMask,
        desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
        pinFrameToTop: false,
        centerFrame: true,
        onUpdateSplitRatio: controller.setSplitCompareRatio,
      ),
    );
  }
}
