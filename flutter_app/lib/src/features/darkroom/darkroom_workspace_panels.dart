import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api/capture/metadata_edit.dart'
    show inspectEncodedImageHeader;
import '../../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../../rust/capture/header_inspect.dart' show EncodedImageHeaderInfo;
import '../../state/filmic_controller.dart';
import '../viewfinder/viewfinder_canvas.dart';
import '../viewfinder/viewfinder_plate.dart';
import 'darkroom_frame_style_bar.dart';
import 'darkroom_frosted_chrome.dart';
import 'darkroom_interactive_viewer.dart';
import 'darkroom_loupe_overlay.dart';
import 'darkroom_overview_info_sheet.dart';
import 'darkroom_trash_sheet.dart';
import 'film_roll_contact_sheet.dart';

export '../../core/widgets/studio_sideways_rotation_stage.dart'
    show DarkroomSidewaysRotationStage, StudioSidewaysRotationStage;
export 'darkroom_film_sim_quick_editor.dart';
export 'darkroom_frosted_chrome.dart';
export 'darkroom_overview_info_sheet.dart';
export 'darkroom_trash_sheet.dart';
export 'darkroom_zoom_hud_pill.dart';

/// Animated height + fade collapsible drawer panel in [DarkroomWorkspace].
class DarkroomCollapsiblePanel extends StatelessWidget {
  const DarkroomCollapsiblePanel({
    super.key,
    required this.panelKey,
    required this.visible,
    required this.builder,
  });

  final Key panelKey;
  final bool visible;
  final Widget Function() builder;

  @override
  Widget build(BuildContext context) {
    return AnimatedSwitcher(
      key: panelKey,
      duration: const Duration(
        milliseconds: LayoutConstants.darkroomCollapsiblePanelDurationMs,
      ),
      switchInCurve: Curves.easeOutCubic,
      switchOutCurve: Curves.easeInCubic,
      layoutBuilder: (currentChild, previousChildren) => Stack(
        alignment: Alignment.topCenter,
        children: <Widget>[
          if (currentChild != null) currentChild,
          ...previousChildren,
        ],
      ),
      transitionBuilder: (child, animation) => ClipRect(
        child: SizeTransition(
          sizeFactor: animation,
          axisAlignment: -1.0,
          child: FadeTransition(
            opacity: animation,
            child: child,
          ),
        ),
      ),
      child: visible
          ? KeyedSubtree(
              key: const ValueKey<bool>(true),
              child: builder(),
            )
          : const SizedBox.shrink(key: ValueKey<bool>(false)),
    );
  }
}

/// Translucent developing spinner overlay shown while a RAW frame is developing.
class DarkroomDevelopingOverlay extends StatelessWidget {
  const DarkroomDevelopingOverlay({super.key});

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: ColoredBox(
        key: FilmicDarkroomKeys.darkroomDevelopingOverlay,
        color: FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.darkroomDevelopingDimAlpha,
        ),
        child: Center(
          child: Container(
            width: LayoutConstants.darkroomDevelopingSpinnerSize,
            height: LayoutConstants.darkroomDevelopingSpinnerSize,
            padding: const EdgeInsets.all(
              LayoutConstants.darkroomDevelopingSpinnerPadding,
            ),
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.sprocketRebateAlpha,
              ),
            ),
            child: const CircularProgressIndicator(
              strokeWidth: LayoutConstants.darkroomDevelopingSpinnerStroke,
              color: FilmicColors.brassDialAccent,
            ),
          ),
        ),
      ),
    );
  }
}

/// Empty-roll state plate shown in [DarkroomWorkspace] when no active frame or
/// video is selected, including direct 1-tap Trash Bin access when items are trashed.
class DarkroomEmptyRollState extends StatelessWidget {
  const DarkroomEmptyRollState({
    super.key,
    required this.onImportPhoto,
    this.isRollRestoring = false,
    this.trashedCount = 0,
    this.showTrashBin = false,
    this.onOpenTrash,
  });

  static const Key openTrashButtonKey =
      FilmicDarkroomKeys.darkroomOpenTrashButton;
  static const double _openTrashIconSize = 14.0;

  final VoidCallback onImportPhoto;
  final bool isRollRestoring;
  final int trashedCount;
  final bool showTrashBin;
  final VoidCallback? onOpenTrash;

  @override
  Widget build(BuildContext context) {
    final basePlate = ViewfinderPlate(
      key: FilmicWidgetKeys.viewfinderPlateEmptyRoll,
      kind: ViewfinderPlateKind.emptyRoll,
      isRollRestoring: isRollRestoring,
      onImportPhoto: isRollRestoring ? null : onImportPhoto,
    );
    if (trashedCount <= 0 || onOpenTrash == null) {
      return basePlate;
    }
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        basePlate,
        Align(
          alignment: Alignment.topCenter,
          child: Padding(
            padding: const EdgeInsets.only(top: LayoutConstants.space24),
            child: TextButton.icon(
              key: openTrashButtonKey,
              onPressed: onOpenTrash,
              icon: TrashCanVectorIcon(
                size: _openTrashIconSize,
                isActive: showTrashBin,
                color: showTrashBin
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.seleniumSecondary,
              ),
              label: Text(
                '${FilmicDarkroomStrings.darkroomOpenTrashPrefix}'
                '$trashedCount'
                '${FilmicDarkroomStrings.darkroomOpenTrashSuffix}',
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: showTrashBin
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                  fontWeight: showTrashBin ? FontWeight.w700 : FontWeight.w500,
                  fontFeatures: const <ui.FontFeature>[
                    ui.FontFeature.tabularFigures(),
                  ],
                ),
              ),
              style: TextButton.styleFrom(
                foregroundColor: showTrashBin
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.seleniumSecondary,
                backgroundColor: Colors.transparent,
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space14,
                  vertical: LayoutConstants.space8,
                ),
                minimumSize: const Size(
                  LayoutConstants.minTouchTargetSize,
                  LayoutConstants.minTouchTargetSize,
                ),
                shape: const StadiumBorder(),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// Sleek, non-blocking floating Quick Undo banner shown after Darkroom soft-deletes,
/// restores, or quick photo look/frame edits.
class DarkroomQuickUndoBanner extends StatelessWidget {
  const DarkroomQuickUndoBanner({
    super.key,
    required this.banner,
    required this.onUndo,
    required this.onDismiss,
    this.embeddedInSheet = false,
  });

  static const Key bannerKey = FilmicDarkroomKeys.darkroomQuickUndoBanner;
  static const Key undoButtonKey = FilmicDarkroomKeys.darkroomQuickUndoButton;
  static const Key dismissButtonKey =
      FilmicDarkroomKeys.darkroomQuickUndoDismissButton;

  static const double _bannerBgAlpha = 0.94;
  static const double _leadingIconSize = 15.0;
  static const double _undoIconSize = 13.0;
  static const double _dismissIconSize = 11.0;

  final QuickUndoBannerState banner;
  final VoidCallback onUndo;
  final VoidCallback onDismiss;
  final bool embeddedInSheet;

  Widget _buildLeadingIcon() {
    return switch (banner.actionKind) {
      QuickUndoActionKind.trashPhoto ||
      QuickUndoActionKind.trashVideo =>
        const TrashCanVectorIcon(
          size: _leadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      QuickUndoActionKind.restorePhoto ||
      QuickUndoActionKind.restoreVideo =>
        const RestoreFromTrashVectorIcon(
          size: _leadingIconSize,
          color: FilmicColors.rangefinderGreenOk,
        ),
      QuickUndoActionKind.photoLookOrFrameEdit =>
        const RedevelopSparkVectorIcon(
          size: _leadingIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      QuickUndoActionKind.pruneRaw ||
      QuickUndoActionKind.pruneAllRaws =>
        const RawNegativePruneVectorIcon(
          size: _leadingIconSize,
          color: FilmicColors.brassDialAccent,
        ),
    };
  }

  @override
  Widget build(BuildContext context) {
    return Container(
      key: bannerKey,
      padding: const EdgeInsets.only(
        left: LayoutConstants.space14,
        right: LayoutConstants.space6,
      ),
      decoration: embeddedInSheet
          ? null
          : BoxDecoration(
              color: FilmicColors.obsidianChassis
                  .withValues(alpha: _bannerBgAlpha),
            ),
      child: Row(
        children: <Widget>[
          _buildLeadingIcon(),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: Text(
              banner.label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space6),
          Semantics(
            button: true,
            label: FilmicDarkroomStrings.darkroomUndoActionLabel,
            child: Tooltip(
              message: FilmicDarkroomStrings.darkroomUndoActionLabel,
              excludeFromSemantics: true,
              preferBelow: false,
              child: InkWell(
                key: undoButtonKey,
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                onTap: onUndo,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        const HistoryArrowVectorIcon(
                          isUndo: true,
                          size: _undoIconSize,
                          color: FilmicColors.brassDialAccent,
                        ),
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          FilmicDarkroomStrings.darkroomUndoActionLabel,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
          Semantics(
            button: true,
            label: FilmicDarkroomStrings.darkroomQuickUndoDismissTooltip,
            child: Tooltip(
              message: FilmicDarkroomStrings.darkroomQuickUndoDismissTooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              child: InkWell(
                key: dismissButtonKey,
                customBorder: const CircleBorder(),
                onTap: onDismiss,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: const Center(
                    child: ClosePanelVectorIcon(
                      size: _dismissIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Scrollable column of bottom collapsible drawers in portrait [DarkroomWorkspace].
class DarkroomBottomCollapsibleDrawers extends StatelessWidget {
  const DarkroomBottomCollapsibleDrawers({
    super.key,
    required this.outerConstraints,
    required this.maxInfoSheetHeight,
    required this.studioState,
    required this.controller,
    required this.infoInspectorColumn,
    required this.activeDrawer,
    required this.onCloseDrawer,
    required this.compositeBarBuilder,
    this.onTogglePhotoFrame,
    this.infoExpandFraction = 0.0,
    this.infoExpandTravelPx = 240.0,
    this.onInfoExpandFractionChanged,
  });

  static const double _maxDrawerHeightFactor = 0.65;

  final BoxConstraints outerConstraints;
  final double maxInfoSheetHeight;
  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final Widget infoInspectorColumn;
  final DarkroomActiveDrawer activeDrawer;
  final VoidCallback onCloseDrawer;
  final Widget Function() compositeBarBuilder;
  final VoidCallback? onTogglePhotoFrame;
  final double infoExpandFraction;
  final double infoExpandTravelPx;
  final ValueChanged<double>? onInfoExpandFractionChanged;

  @override
  Widget build(BuildContext context) {
    final baseMaxDrawer = outerConstraints.maxHeight > 0.0
        ? outerConstraints.maxHeight * _maxDrawerHeightFactor
        : LayoutConstants.darkroomInfoSheetMaxHeight;
    final maxDrawerHeight = activeDrawer == DarkroomActiveDrawer.info
        ? math.max(baseMaxDrawer, maxInfoSheetHeight)
        : baseMaxDrawer;
    return ConstrainedBox(
      constraints: BoxConstraints(maxHeight: maxDrawerHeight),
      child: SingleChildScrollView(
        primary: false,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            DarkroomCollapsiblePanel(
              panelKey: FilmicDarkroomKeys.darkroomTrashAnimatedPanel,
              visible: activeDrawer == DarkroomActiveDrawer.trashBin,
              builder: () => DarkroomTrashSheet(
                studioState: studioState,
                controller: controller,
                onClose: onCloseDrawer,
              ),
            ),
            DarkroomCollapsiblePanel(
              panelKey: FilmicDarkroomKeys.darkroomRollControlsAnimatedPanel,
              visible: activeDrawer == DarkroomActiveDrawer.filmRoll,
              builder: () => DarkroomCompactDrawerDismissRow(
                onClose: onCloseDrawer,
                child: FilmRollModeControls(
                  studioState: studioState,
                  controller: controller,
                ),
              ),
            ),
            DarkroomCollapsiblePanel(
              panelKey: FilmicDarkroomKeys.darkroomInfoSheetAnimatedPanel,
              visible: activeDrawer == DarkroomActiveDrawer.info,
              builder: () => ConstrainedBox(
                constraints: BoxConstraints(maxHeight: maxInfoSheetHeight),
                child: DarkroomInfoInspectorHeaderAndBody(
                  infoInspectorColumn: infoInspectorColumn,
                  onClose: onCloseDrawer,
                  onTogglePhotoFrame: onTogglePhotoFrame,
                  isPhotoFrameEnabled: studioState.photoFrameConfig.isEnabled,
                  expandFraction: infoExpandFraction,
                  expandTravelPx: infoExpandTravelPx,
                  onExpandFractionChanged: onInfoExpandFractionChanged,
                ),
              ),
            ),
            DarkroomCollapsiblePanel(
              panelKey: FilmicDarkroomKeys.darkroomPhotoFrameAnimatedPanel,
              visible: activeDrawer == DarkroomActiveDrawer.photoFrame,
              builder: () => DarkroomCompactDrawerDismissRow(
                onClose: onCloseDrawer,
                child: DarkroomFrameStyleBar(
                  studioState: studioState,
                  controller: controller,
                ),
              ),
            ),
            DarkroomCollapsiblePanel(
              panelKey: FilmicDarkroomKeys.darkroomCompositeAnimatedPanel,
              visible: activeDrawer == DarkroomActiveDrawer.composite,
              builder: () => DarkroomCompactDrawerDismissRow(
                onClose: onCloseDrawer,
                child: compositeBarBuilder(),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Scrollable unified Overview, Film Sim, Location, DNG/CFA metadata & scopes sheet.
class DarkroomInfoInspectorColumn extends StatelessWidget {
  const DarkroomInfoInspectorColumn({
    super.key,
    required this.scrollController,
    required this.studioState,
    required this.controller,
    required this.selectedCapture,
    this.deepLinkController,
    this.onShareOrReportFailure,
    this.onShowError,
  });

  final ScrollController scrollController;
  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final CapturedFrameRecord? selectedCapture;
  final TextEditingController? deepLinkController;
  final Future<void> Function(Future<bool> share, String failureMessage)?
      onShareOrReportFailure;
  final ValueChanged<String>? onShowError;

  @override
  Widget build(BuildContext context) {
    return DarkroomOverviewInfoSheet(
      scrollController: scrollController,
      studioState: studioState,
      controller: controller,
      selectedCapture: selectedCapture,
      deepLinkController: deepLinkController,
      onShareOrReportFailure: onShareOrReportFailure,
      onShowError: onShowError,
    );
  }
}

/// Interactive photo canvas with pinch/double-tap zoom, developing blur overlay,
/// and 1:1 pixel loupe inspection.
class DarkroomInteractivePhotoArea extends StatelessWidget {
  const DarkroomInteractivePhotoArea({
    super.key,
    required this.interactiveViewerKey,
    required this.studioState,
    required this.controller,
    required this.selectedCapture,
    required this.ungradedBytes,
    this.fullResZoomBytes,
    this.fullResLoupeRoiCrop,
    this.fullResLoupeRoiListenable,
    this.onZoomedChanged,
    this.pinFrameToTop = false,
    this.isChromeHidden = false,
    this.expandStageWhenChromeHidden = false,
    this.rightOverlayClearance = 0.0,
    this.centerInAvailableBounds = false,
    this.onSwipeUpInfo,
    this.onSwipeDownDismiss,
    this.onSingleTap,
    this.viewportQuarterTurns = 0,
  });

  static const double _developingCanvasBlurSigma = 3.0;

  /// Canonical flag determining whether both the magnified preview loupe and
  /// the async native 1:1 Rust ROI crop center inside `previewArea` bounds
  /// instead of subtracting portrait bottom chrome clearance.
  static bool resolveLoupeChromeHidden({
    required bool isChromeHidden,
    required bool expandStageWhenChromeHidden,
    required bool centerInAvailableBounds,
  }) =>
      DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
        isChromeHidden: isChromeHidden,
        expandStageWhenChromeHidden: expandStageWhenChromeHidden,
        centerInAvailableBounds: centerInAvailableBounds,
      );

  final GlobalKey<DarkroomInteractiveViewerState> interactiveViewerKey;
  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final CapturedFrameRecord selectedCapture;
  final Uint8List ungradedBytes;
  final Uint8List? fullResZoomBytes;
  final LoupeRoiCropResult? fullResLoupeRoiCrop;
  final ValueListenable<LoupeRoiCropResult?>? fullResLoupeRoiListenable;
  final ValueChanged<bool>? onZoomedChanged;
  final bool pinFrameToTop;
  final bool isChromeHidden;
  final bool expandStageWhenChromeHidden;
  final double rightOverlayClearance;
  final bool centerInAvailableBounds;
  final VoidCallback? onSwipeUpInfo;
  final VoidCallback? onSwipeDownDismiss;
  final VoidCallback? onSingleTap;
  final int viewportQuarterTurns;

  static final Expando<EncodedImageHeaderInfo> _headerInfoCache =
      Expando<EncodedImageHeaderInfo>('darkroomHeaderInfo');

  static EncodedImageHeaderInfo _cachedHeader(Uint8List bytes) {
    final cached = _headerInfoCache[bytes];
    if (cached != null) {
      return cached;
    }
    final inspected = inspectEncodedImageHeader(photoBytes: bytes);
    _headerInfoCache[bytes] = inspected;
    return inspected;
  }

  static (int, int) _resolveBmpOrSummaryDimensions(
    Uint8List bytes,
    int fallbackW,
    int fallbackH,
  ) {
    if (bytes.isNotEmpty) {
      final hdr = _cachedHeader(bytes);
      if (hdr.width > 0 && hdr.height > 0) {
        return (hdr.width, hdr.height);
      }
    }
    return (fallbackW, fallbackH);
  }

  static bool _needsDarkFrameMatte(PhotoFramePreset preset) =>
      preset == PhotoFramePreset.obsidianMatte ||
      preset == PhotoFramePreset.filmRebate35mm;

  Widget _buildFramedPreviewOverlay({
    required Uint8List displayPreviewBytes,
    required int displayW,
    required int displayH,
    required PhotoFramePreset activePreset,
  }) {
    final aspect = displayW > 0 && displayH > 0
        ? displayW / displayH
        : LayoutConstants.defaultSensorAspectRatio;
    final showTonalMatte = _needsDarkFrameMatte(activePreset);
    return ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: Align(
        alignment: Alignment.center,
        child: AspectRatio(
          aspectRatio: aspect,
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: showTonalMatte
                  ? FilmicColors.matteElevatedSurface
                  : Colors.transparent,
              boxShadow: showTonalMatte
                  ? <BoxShadow>[
                      BoxShadow(
                        color: FilmicColors.obsidianChassis.withValues(
                          alpha: LayoutConstants.compositeBarShadowAlpha,
                        ),
                        blurRadius:
                            LayoutConstants.compositeBarShadowBlurRadius,
                      ),
                    ]
                  : null,
            ),
            child: Image.memory(
              displayPreviewBytes,
              key: ValueKey<int>(
                Object.hash(
                  selectedCapture.id,
                  activePreset,
                  displayPreviewBytes.length,
                ),
              ),
              fit: BoxFit.contain,
              gaplessPlayback: true,
              filterQuality: FilterQuality.medium,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildPhotoCanvas({
    required Uint8List displayPreviewBytes,
    required int displayW,
    required int displayH,
  }) {
    final frameConfig = controller.effectivePhotoFrameConfig;
    final splitActive = !selectedCapture.isDeveloping &&
        studioState.effectiveSplitCompareEnabled;
    final holdingOriginal =
        !selectedCapture.isDeveloping && studioState.holdingOriginalCompare;
    final showFramedOnly = displayPreviewBytes.isNotEmpty &&
        !splitActive &&
        !holdingOriginal &&
        !selectedCapture.showFullNegative &&
        frameConfig.isEnabled;
    if (showFramedOnly) {
      return _buildFramedPreviewOverlay(
        displayPreviewBytes: displayPreviewBytes,
        displayW: displayW,
        displayH: displayH,
        activePreset: frameConfig.preset,
      );
    }
    return ViewfinderCanvas(
      gradedBmpBytes: displayPreviewBytes,
      ungradedBmpBytes: ungradedBytes,
      gridMode: ViewfinderGridMode.none,
      framingViewMode: selectedCapture.showFullNegative
          ? FramingViewMode.frameLines
          : FramingViewMode.cropView,
      opticalAspectMaskInFullSensor: selectedCapture.showFullNegative,
      cropFactor: LayoutConstants.unscaledCropFactor,
      frameWidth: displayW,
      frameHeight: displayH,
      splitCompareEnabled: splitActive,
      splitCompareRatio: studioState.effectiveSplitCompareRatio,
      holdingOriginalCompare: studioState.holdingOriginalCompare,
      beforeCompareLabel: selectedCapture.summary.hasNegative
          ? StringConstants.splitCompareOriginalRawBadge
          : null,
      interactiveSplitDrag: false,
      falseColorEnabled: false,
      focusDistanceM: selectedCapture.focusDistanceM,
      focusSharpnessScore: selectedCapture.summary.scopes.focusSharpnessScore,
      stockCode: selectedCapture.stockPreset.code,
      stockName: selectedCapture.stockPreset.name,
      framingAspectRatio:
          frameConfig.isEnabled || !selectedCapture.showFullNegative
              ? FramingAspectRatio.openGate
              : selectedCapture.recipeSnapshot.typedFramingMask,
      desqueezeFactor: frameConfig.isEnabled
          ? AnamorphicDesqueezeFactor.spherical1_0x
          : selectedCapture.recipeSnapshot.typedDesqueezeRatio,
      pinFrameToTop: false,
      centerFrame: true,
      onUpdateSplitRatio: controller.setSplitCompareRatio,
    );
  }

  @override
  Widget build(BuildContext context) {
    final rollItems = studioState.unifiedRollItems;
    final currentIndex = rollItems.indexWhere(
      (item) => item is PhotoRollItem
          ? item.stackId == selectedCapture.effectiveStackId
          : item.id == selectedCapture.id,
    );
    final canSwipePrevious = currentIndex > 0;
    final canSwipeNext =
        currentIndex >= 0 && currentIndex < rollItems.length - 1;
    final basePreviewBytes =
        controller.resolveDarkroomDisplayPreviewBytes(selectedCapture);
    final frameConfig = controller.effectivePhotoFrameConfig;
    final zoomBytes = fullResZoomBytes;
    final useFullResZoom = zoomBytes != null &&
        zoomBytes.isNotEmpty &&
        !frameConfig.isEnabled &&
        !selectedCapture.isDeveloping &&
        !selectedCapture.showFullNegative;
    final displayPreviewBytes = useFullResZoom ? zoomBytes : basePreviewBytes;
    final (displayW, displayH) = _resolveBmpOrSummaryDimensions(
      displayPreviewBytes,
      selectedCapture.summary.width,
      selectedCapture.summary.height,
    );
    final canvas = _buildPhotoCanvas(
      displayPreviewBytes: displayPreviewBytes,
      displayW: displayW,
      displayH: displayH,
    );
    final loupeGradedBytes = displayPreviewBytes;
    final loupeW = displayW;
    final loupeH = displayH;

    final contentAspect =
        displayW > 0 && displayH > 0 ? displayW / displayH : null;
    final isStageExpanded = isChromeHidden && expandStageWhenChromeHidden;
    final stagedCanvas = StudioStagePositionedFrame(
      isChromeHidden: isStageExpanded,
      rightOverlayClearance: rightOverlayClearance,
      contentAspectRatio: contentAspect,
      centerInAvailableBounds: centerInAvailableBounds,
      child: canvas,
    );

    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        DarkroomInteractiveViewer(
          key: interactiveViewerKey,
          gestureDetectorKey: FilmicDarkroomKeys.darkroomLoupeGestureDetector,
          contentId: selectedCapture.effectiveStackId,
          canSwipePrevious: canSwipePrevious,
          canSwipeNext: canSwipeNext,
          currentItemIndex: currentIndex >= 0 ? currentIndex : null,
          totalItemCount: rollItems.isNotEmpty ? rollItems.length : null,
          splitCompareEnabled: !selectedCapture.isDeveloping &&
              studioState.effectiveSplitCompareEnabled,
          splitCompareRatio: studioState.effectiveSplitCompareRatio,
          onUpdateSplitRatio: controller.setSplitCompareRatio,
          onHoldOriginalCompareChanged: controller.setHoldingOriginalCompare,
          onLongPressLoupeChanged: controller.setDarkroomOneToOneLoupe,
          onZoomedChanged: onZoomedChanged,
          onSwipeNext: controller.selectNextRollItem,
          onSwipePrevious: controller.selectPreviousRollItem,
          onSwipeUpInfo: onSwipeUpInfo,
          onSwipeDownDismiss: onSwipeDownDismiss ??
              () => controller.selectWorkspace(WorkspaceTab.viewfinder),
          onSingleTap: onSingleTap,
          viewportQuarterTurns: viewportQuarterTurns,
          child: selectedCapture.isDeveloping
              ? ClipRect(
                  child: ImageFiltered(
                    imageFilter: ui.ImageFilter.blur(
                      sigmaX: _developingCanvasBlurSigma,
                      sigmaY: _developingCanvasBlurSigma,
                      tileMode: TileMode.clamp,
                    ),
                    child: stagedCanvas,
                  ),
                )
              : stagedCanvas,
        ),
        if (selectedCapture.isDeveloping) const DarkroomDevelopingOverlay(),
        if (!selectedCapture.isDeveloping &&
            studioState.focusExposureHud.darkroomOneToOneLoupeActive)
          DarkroomOneToOneLoupeConsumer(
            previewBmpBytes:
                studioState.holdingOriginalCompare && ungradedBytes.isNotEmpty
                    ? ungradedBytes
                    : loupeGradedBytes,
            fullResRoiListenable: fullResLoupeRoiListenable,
            fullResRoiCrop: fullResLoupeRoiCrop,
            suppressFullResRoi: studioState.holdingOriginalCompare,
            frameAspectRatio: loupeH > 0
                ? loupeW / loupeH
                : LayoutConstants.unscaledCropFactor,
            nativeImageWidth:
                useFullResZoom && !studioState.holdingOriginalCompare
                    ? loupeW
                    : 0,
            nativeImageHeight:
                useFullResZoom && !studioState.holdingOriginalCompare
                    ? loupeH
                    : 0,
            isChromeHidden: resolveLoupeChromeHidden(
              isChromeHidden: isChromeHidden,
              expandStageWhenChromeHidden: expandStageWhenChromeHidden,
              centerInAvailableBounds: centerInAvailableBounds,
            ),
            viewportQuarterTurns: viewportQuarterTurns,
          ),
      ],
    );
  }
}
