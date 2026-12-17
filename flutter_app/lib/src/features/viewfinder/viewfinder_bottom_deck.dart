import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_frosted_overlay_surface.dart';
import '../../rust/api.dart';
import '../../state/filmic_controller.dart';
import '../dials/manual_dials_strip.dart';
import '../scopes/scopes_hud_panel.dart';
import 'deck_panel_sheet.dart';
import 'top_telemetry_plate.dart';
import 'viewfinder_canvas.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_filter_strips.dart';

/// Scope providing an optional top drag handle inside [ViewfinderBottomDeck]
/// when mounted as a movable floating cluster on desktop/tablet viewports.
class ViewfinderFloatingDragHandleScope extends InheritedWidget {
  const ViewfinderFloatingDragHandleScope({
    super.key,
    required this.dragHandle,
    required super.child,
  });

  final Widget dragHandle;

  static Widget? maybeOf(BuildContext context) => context
      .dependOnInheritedWidgetOfExactType<ViewfinderFloatingDragHandleScope>()
      ?.dragHandle;

  @override
  bool updateShouldNotify(ViewfinderFloatingDragHandleScope oldWidget) =>
      dragHandle != oldWidget.dragHandle;
}

/// Bottom control deck and floating telemetry/scopes/dials overlay for [ViewfinderWorkspace].
class ViewfinderBottomDeck extends StatelessWidget {
  const ViewfinderBottomDeck({
    super.key,
    required this.studioState,
    required this.controller,
    required this.liveFrame,
    required this.showManualDials,
    required this.showToolsBar,
    required this.showLiveScopes,
    required this.onToggleManualDials,
    required this.onToggleToolsBar,
    required this.onToggleLiveScopes,
    required this.onCloseLiveScopes,
    this.dofBadge,
    required this.shutterDeck,
    this.hideFilmStockStrip = false,
    this.showDeckLensChrome = false,
    this.hideShutterControlDeck = false,
    this.isFloatingOverlay = false,
    this.isSideCluster = false,
    this.bottomSafeInset = 0.0,
    this.restingMetrics,
    this.isAspectPickerOpen,
    this.onAspectPickerOpenChanged,
    this.showFormatSheet = false,
    this.onOpenFormatSheet,
    this.onCloseFormatSheet,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final LiveViewfinderFrame? liveFrame;
  final bool showManualDials;
  final bool showToolsBar;
  final bool showLiveScopes;
  final VoidCallback onToggleManualDials;
  final VoidCallback onToggleToolsBar;
  final VoidCallback onToggleLiveScopes;
  final VoidCallback onCloseLiveScopes;
  final Widget? dofBadge;
  final Widget shutterDeck;
  final bool hideFilmStockStrip;
  final bool showDeckLensChrome;
  final bool hideShutterControlDeck;
  final bool isFloatingOverlay;
  final bool isSideCluster;
  final double bottomSafeInset;
  final RestingPortraitDeckMetrics? restingMetrics;

  /// Controlled aspect-picker state lifted into [ViewfinderWorkspace] so that
  /// only one viewfinder pop-out is open at a time.
  final bool? isAspectPickerOpen;
  final ValueChanged<bool>? onAspectPickerOpenChanged;
  final bool showFormatSheet;
  final VoidCallback? onOpenFormatSheet;
  final VoidCallback? onCloseFormatSheet;

  /// Estimates the vertical height of the active [ViewfinderBottomDeck] for
  /// overlay overlap calculation in [ViewfinderWorkspace].
  static double estimateActiveBottomDeckHeight({
    required FilmicStudioState studioState,
    required LiveViewfinderFrame? liveFrame,
    required bool showLiveScopes,
    required bool showToolsBar,
    required bool showManualDials,
    required bool hideFilmStockStrip,
    required bool showDeckLensChrome,
    required double shutterBarHeight,
    double bottomSafeInset = 0.0,
    bool isAspectPickerOpen = false,
    bool showFormatSheet = false,
    bool compactGrabber = false,
    RestingPortraitDeckMetrics? restingMetrics,
  }) {
    final panelKind = activePanelKind(
      showManualDials: showManualDials,
      showToolsBar: showToolsBar,
      showLiveScopes: showLiveScopes,
      liveFrame: liveFrame,
      isAspectPickerOpen: isAspectPickerOpen,
      showFormatSheet: showFormatSheet,
    );
    if (panelKind == DeckPanelKind.none && restingMetrics != null) {
      return restingMetrics.totalControlsHeight + bottomSafeInset;
    }
    final showDialGuardrailStrip = studioState.isAutoExposure &&
        (studioState.activeDial == ManualDialParameter.shutterSpeed ||
            studioState.activeDial == ManualDialParameter.isoSensitivity);
    final manualDialsHeight = switch (studioState.activeDial) {
      ManualDialParameter.shutterSpeed ||
      ManualDialParameter.isoSensitivity =>
        LayoutConstants.viewfinderOverlayDialsHeight +
            (showDialGuardrailStrip
                ? LayoutConstants.dialGuardrailRowHeight
                : 0.0),
      ManualDialParameter.exposureComp ||
      ManualDialParameter.focusDistance ||
      ManualDialParameter.whiteBalanceK ||
      ManualDialParameter.whiteBalanceTint =>
        LayoutConstants.viewfinderOverlayDialsHeight,
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount =>
        LayoutConstants.viewfinderOverlayDialsCompactHeight,
    };
    final grabberHeight = DeckPanelSheet.headerHeight(
      showGrabberPill: !compactGrabber,
      hasTitle: panelKind.title != null,
    );
    final panelSlotHeight = switch (panelKind) {
      DeckPanelKind.aspectPicker =>
        LayoutConstants.topAssistRowHeight + grabberHeight,
      DeckPanelKind.formatMenu =>
        CaptureFormatSheet.estimateHeightFor(studioState) + grabberHeight,
      DeckPanelKind.manualDials => manualDialsHeight + grabberHeight,
      DeckPanelKind.cameraTools =>
        ProToolsHudBar.estimateDeckHeight(studioState: studioState) +
            grabberHeight,
      DeckPanelKind.liveScopes =>
        LayoutConstants.viewfinderOverlayScopesHeight + grabberHeight,
      DeckPanelKind.none =>
        hideFilmStockStrip ? 0.0 : LayoutConstants.filmStockStripHeight,
    };
    final hasRenderedLensChrome = showDeckLensChrome && liveFrame != null;
    final lensChromeTopPad = panelSlotHeight > 0.0
        ? (panelKind == DeckPanelKind.none
            ? LayoutConstants.deckLensChromeRestingTopPadding
            : LayoutConstants.deckLensChromeWithStripBottomPadding)
        : LayoutConstants.deckLensChromeTopPadding;
    final deckLensChromeHeight = lensChromeTopPad +
        LayoutConstants.deckLensChromeRestingRowHeight +
        LayoutConstants.zoomToShutterClearance;
    return LayoutConstants.topTelemetryPlateHeight +
        panelSlotHeight +
        (hasRenderedLensChrome ? deckLensChromeHeight : 0.0) +
        shutterBarHeight +
        bottomSafeInset;
  }

  /// Builds the studio-bound [QuickFilmStockStrip] shared between the bottom
  /// control deck and compact-height viewfinder overlay mode.
  static Widget buildStudioFilmStockStrip({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    bool transparentSurface = false,
    double stripHeight = LayoutConstants.filmStockStripHeight,
  }) {
    return KeyedSubtree(
      key: FilmicViewfinderKeys.viewfinderQuickFilmStockStrip,
      child: QuickFilmStockStrip(
        catalog: studioState.filmStockCatalog,
        activeStockId: studioState.activeStockId,
        savedFilmicRecipes: studioState.savedFilmicRecipes,
        activeRecipeName: studioState.activeRecipe.name,
        transparentSurface: transparentSurface,
        stripHeight: stripHeight,
        onSelectStock: controller.selectFilmStock,
        onLongPressStock: (stockId) {
          controller.selectFilmStock(stockId);
          controller.selectWorkspace(WorkspaceTab.filmLab);
        },
        onSelectSavedFilmicRecipe: controller.loadSavedFilmicRecipe,
      ),
    );
  }

  static const double _maxDeckFrameOverlapFraction = 0.45;

  static const String proToolsSemanticsLabel =
      StringConstants.deckPanelTitleCameraTools;

  /// Computes `(deckTopY, effectiveOverlayBottomInset)` for the bottom control
  /// deck relative to `viewfinderSlotHeight`.
  static (double deckTopY, double effectiveOverlayBottomInset)
      computeOverlayDeckGeometry({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required LiveViewfinderFrame? liveFrame,
    required bool showLiveScopes,
    required bool showToolsBar,
    required bool showManualDials,
    required double viewfinderSlotHeight,
    required bool canOverlayFilmStrip,
    required bool canPlaceLensChromeInDeck,
    required double shutterBarHeight,
    required bool forceOverFrameChrome,
    double bottomSafeInset = 0.0,
    bool isAspectPickerOpen = false,
    bool showFormatSheet = false,
  }) {
    final activeBottomDeckHeight = estimateActiveBottomDeckHeight(
      studioState: studioState,
      liveFrame: liveFrame,
      showLiveScopes: showLiveScopes,
      showToolsBar: showToolsBar,
      showManualDials: showManualDials,
      hideFilmStockStrip: canOverlayFilmStrip,
      showDeckLensChrome: canPlaceLensChromeInDeck,
      shutterBarHeight: shutterBarHeight,
      bottomSafeInset: bottomSafeInset,
      isAspectPickerOpen: isAspectPickerOpen,
      showFormatSheet: showFormatSheet,
    );
    final deckTopY = constraints.maxHeight - activeBottomDeckHeight;
    final deckFrameOverlap = (viewfinderSlotHeight - deckTopY).clamp(
      0.0,
      viewfinderSlotHeight * _maxDeckFrameOverlapFraction,
    );
    final hasOverFrameChrome = !canPlaceLensChromeInDeck ||
        forceOverFrameChrome ||
        studioState.activeRecipe.monochromeMode ||
        studioState.activeRecipe.typedInfraredMode != InfraredMode.none;
    final effectiveOverlayBottomInset = canOverlayFilmStrip
        ? math.max(LayoutConstants.filmStockStripHeight, deckFrameOverlap)
        : (hasOverFrameChrome ? deckFrameOverlap : 0.0);
    return (deckTopY, effectiveOverlayBottomInset);
  }

  @override
  Widget build(BuildContext context) {
    if (isSideCluster) {
      final isDesktopWidth = MediaQuery.sizeOf(context).width >
          LayoutConstants.tabletMaxViewportWidth;
      final hasExpandedPanel = activePanelKind(
            showManualDials: showManualDials,
            showToolsBar: showToolsBar,
            showLiveScopes: showLiveScopes,
            liveFrame: liveFrame,
            isAspectPickerOpen: isAspectPickerOpen ?? false,
            showFormatSheet: showFormatSheet,
          ) !=
          DeckPanelKind.none;
      final restingClusterMaxWidth = isDesktopWidth
          ? LayoutConstants.desktopSideControlsMaxWidth
          : (hasExpandedPanel
              ? LayoutConstants.tabletSideControlsMaxWidth
              : LayoutConstants.tabletRestingControlsMaxWidth);
      final maxClusterWidth = (showToolsBar || showFormatSheet)
          ? LayoutConstants.landscapeProToolsMaxWidth
          : restingClusterMaxWidth;
      final dragHandle = ViewfinderFloatingDragHandleScope.maybeOf(context);
      return ConstrainedBox(
        key: FilmicViewfinderKeys.viewfinderTabletControlDeck,
        constraints: BoxConstraints(maxWidth: maxClusterWidth),
        child: FilmicFrostedOverlaySurface(
          surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
          useBlur: false,
          borderRadius: BorderRadius.circular(
            LayoutConstants.sleekHudFrameRadius,
          ),
          child: _buildBottomDeckContent(
            context,
            floatingDragHandle: dragHandle,
          ),
        ),
      );
    }
    return LayoutBuilder(
      builder: (context, bottomConstraints) {
        final isTablet = bottomConstraints.maxWidth >=
            LayoutConstants.tabletViewportBreakpoint;
        final Widget bottomDeck = _buildBottomDeckContent(context);
        if (!isTablet) {
          return bottomDeck;
        }
        final maxDeckWidth = (showToolsBar || showFormatSheet)
            ? LayoutConstants.landscapeProToolsMaxWidth
            : LayoutConstants.tabletControlDeckMaxWidth;
        return Align(
          alignment: Alignment.bottomCenter,
          child: ConstrainedBox(
            key: FilmicViewfinderKeys.viewfinderTabletControlDeck,
            constraints: BoxConstraints(maxWidth: maxDeckWidth),
            child: bottomDeck,
          ),
        );
      },
    );
  }

  Widget _buildBottomDeckContent(
    BuildContext context, {
    Widget? floatingDragHandle,
  }) {
    final uiCounterRotationTurns =
        resolveViewfinderUiCounterRotationTurnsForContext(context, studioState);
    final peakingActive = studioState.activeRecipe.peakingSensitivity >
        LayoutConstants.peakingSensitivityThreshold;
    // While the deck floats over the live image (an open sheet pushes it up
    // into the frame), its upper part becomes a translucent smoked-glass
    // layer so the framing stays visible underneath — like the settings
    // overlay in a rangefinder EVF. The shutter row stays solid.
    final panelKind = activePanelKind(
      showManualDials: showManualDials,
      showToolsBar: showToolsBar,
      showLiveScopes: showLiveScopes,
      liveFrame: liveFrame,
      isAspectPickerOpen: isAspectPickerOpen ?? false,
      showFormatSheet: showFormatSheet,
    );
    final activeRestingMetrics =
        panelKind == DeckPanelKind.none ? restingMetrics : null;
    final overImage = _isTranslucentOverImage;
    final deckSurfaceColor = (isSideCluster || overImage)
        ? Colors.transparent
        : FilmicColors.obsidianChassis;
    final isCompactRestingSideCluster =
        isSideCluster && panelKind == DeckPanelKind.none;
    final panelSlot = _buildPanelSlot(
      kind: panelKind,
      peakingActive: peakingActive,
      counterRotationTurns: uiCounterRotationTurns,
      showGrabberPill: floatingDragHandle == null,
      restingStripHeight: activeRestingMetrics?.filmStockStripHeight ??
          (isCompactRestingSideCluster
              ? LayoutConstants.floatingRestingStockStripHeight
              : LayoutConstants.filmStockStripHeight),
    );
    final Widget? lensChromeStrip = (showDeckLensChrome && liveFrame != null)
        ? ViewfinderCanvas.buildBelowFrameChromeStrip(
            dofBadge: dofBadge,
            focalStops: studioState.focalStops,
            activeStop: studioState.activeLensRoute,
            onSelectStop: controller.selectFocalStop,
            apertureForStop: studioState.apertureFNumberForStop,
            counterRotationTurns: uiCounterRotationTurns,
            hasCalibratedFocalLength: studioState.hasCalibratedFocalLength,
            mainBaseFocalMm: studioState.defaultFocalStop?.framedFocalMm,
          )
        : null;
    final deckColumn = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (floatingDragHandle != null) floatingDragHandle,
        _buildTopTelemetry(
          panelKind: panelKind,
          plateHeight: activeRestingMetrics?.telemetryHeight ??
              (isCompactRestingSideCluster
                  ? LayoutConstants.floatingRestingTelemetryHeight
                  : LayoutConstants.topTelemetryPlateHeight),
        ),
        ColoredBox(
          color: deckSurfaceColor,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              // Exactly one panel occupies the slot between the telemetry row and
              // the lens chrome: the film stock strip at rest, or the open manual
              // dials / camera tools / live scopes sheet. Film sims sit above the
              // lens chrome so the zoom stops stay in the thumb zone right above
              // the shutter release.
              if (panelSlot != null)
                KeyedSubtree(
                  key: ValueKey<DeckPanelKind>(panelKind),
                  child: panelSlot,
                ),
              if (lensChromeStrip != null)
                Padding(
                  padding: EdgeInsets.only(
                    left: LayoutConstants.space2,
                    right: LayoutConstants.space2,
                    top: activeRestingMetrics != null
                        ? activeRestingMetrics.lensChromeTopPadding
                        : (panelSlot != null
                            ? (panelKind == DeckPanelKind.none
                                ? LayoutConstants
                                    .deckLensChromeRestingTopPadding
                                : LayoutConstants
                                    .deckLensChromeWithStripBottomPadding)
                            : LayoutConstants.deckLensChromeTopPadding),
                    bottom: activeRestingMetrics != null
                        ? activeRestingMetrics.lensChromeBottomPadding
                        : LayoutConstants.zoomToShutterClearance,
                  ),
                  child: SizedBox(
                    height: activeRestingMetrics?.lensChromeRowHeight ??
                        LayoutConstants.deckLensChromeRestingRowHeight,
                    child: lensChromeStrip,
                  ),
                ),
              if (!hideShutterControlDeck) shutterDeck,
              if (bottomSafeInset > 0.0) SizedBox(height: bottomSafeInset),
            ],
          ),
        ),
      ],
    );
    if (!overImage) {
      return deckColumn;
    }
    return ClipRect(
      child: ColoredBox(
        color: FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.deckOverImageAlpha,
        ),
        child: deckColumn,
      ),
    );
  }

  bool get _isTranslucentOverImage => isFloatingOverlay && !isSideCluster;

  bool get _hasTransparentPanels => isSideCluster || _isTranslucentOverImage;

  /// Which sheet currently owns the single deck panel slot.
  static DeckPanelKind activePanelKind({
    required bool showManualDials,
    required bool showToolsBar,
    required bool showLiveScopes,
    required LiveViewfinderFrame? liveFrame,
    bool isAspectPickerOpen = false,
    bool showFormatSheet = false,
  }) {
    if (showFormatSheet) {
      return DeckPanelKind.formatMenu;
    }
    if (isAspectPickerOpen) {
      return DeckPanelKind.aspectPicker;
    }
    if (showManualDials) {
      return DeckPanelKind.manualDials;
    }
    if (showToolsBar) {
      return DeckPanelKind.cameraTools;
    }
    if (showLiveScopes && liveFrame != null) {
      return DeckPanelKind.liveScopes;
    }
    return DeckPanelKind.none;
  }

  Widget? _buildPanelSlot({
    required DeckPanelKind kind,
    required bool peakingActive,
    required double counterRotationTurns,
    bool showGrabberPill = true,
    double restingStripHeight = LayoutConstants.filmStockStripHeight,
  }) {
    final panelSurface = _hasTransparentPanels
        ? Colors.transparent
        : FilmicColors.dialDeckSurface;
    return switch (kind) {
      DeckPanelKind.formatMenu => DeckPanelSheet(
          key: FilmicViewfinderKeys.deckPanelFormatMenu,
          grabberKey: FilmicViewfinderKeys.deckPanelGrabber,
          title: kind.title,
          surfaceColor: panelSurface,
          showGrabberPill: showGrabberPill,
          onDismiss: onCloseFormatSheet ?? onToggleToolsBar,
          child: CaptureFormatSheet(
            studioState: studioState,
            transparentSurface: _hasTransparentPanels,
            counterRotationTurns: counterRotationTurns,
            onSelectCaptureMode: controller.setCaptureMode,
            onReturnToSinglePhoto: controller.returnToSinglePhotoMode,
            onToggleMaxResolution: () =>
                controller.setMaxResolutionCaptureEnabled(
              !studioState.maxResolutionCaptureEnabled,
            ),
            onToggleLogRecording: controller.toggleLogRecording,
            onSelectProVideoFrameRate: controller.setProVideoFrameRate,
            onSelectProVideoShutterAngle: controller.setProVideoShutterAngle,
            onSelectVideoStabilizationMode:
                controller.setVideoStabilizationMode,
            onSelectProAudioInputMode: controller.setProAudioInputMode,
            onClose: onCloseFormatSheet,
          ),
        ),
      DeckPanelKind.aspectPicker => DeckPanelSheet(
          key: FilmicViewfinderKeys.deckPanelAspectPicker,
          grabberKey: FilmicViewfinderKeys.deckPanelGrabber,
          title: kind.title,
          surfaceColor: panelSurface,
          showGrabberPill: showGrabberPill,
          onDismiss: () => onAspectPickerOpenChanged?.call(false),
          child: ColoredBox(
            color: panelSurface,
            child: RangefinderAspectPickerStrip(
              activeAspect: studioState.activeRecipe.typedFramingMask,
              onSelectAspect: (ratio) {
                controller.setFramingAspectRatio(ratio);
                onAspectPickerOpenChanged?.call(false);
              },
            ),
          ),
        ),
      DeckPanelKind.manualDials => DeckPanelSheet(
          key: FilmicViewfinderKeys.deckPanelManualDials,
          grabberKey: FilmicViewfinderKeys.deckPanelGrabber,
          title: kind.title,
          surfaceColor: panelSurface,
          showGrabberPill: showGrabberPill,
          onDismiss: onToggleManualDials,
          child: ColoredBox(
            color: panelSurface,
            child: _buildManualDialsStrip(),
          ),
        ),
      DeckPanelKind.cameraTools => DeckPanelSheet(
          key: FilmicViewfinderKeys.deckPanelCameraTools,
          grabberKey: FilmicViewfinderKeys.deckPanelGrabber,
          title: kind.title,
          surfaceColor: panelSurface,
          showGrabberPill: showGrabberPill,
          onDismiss: onToggleToolsBar,
          child: _buildBottomProToolsBar(peakingActive: peakingActive),
        ),
      DeckPanelKind.liveScopes => DeckPanelSheet(
          key: FilmicViewfinderKeys.deckPanelLiveScopes,
          grabberKey: FilmicViewfinderKeys.deckPanelGrabber,
          title: kind.title,
          surfaceColor: panelSurface == FilmicColors.dialDeckSurface
              ? FilmicColors.obsidianChassis
              : panelSurface,
          showGrabberPill: showGrabberPill,
          onDismiss: onCloseLiveScopes,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(
              LayoutConstants.space10,
              0.0,
              LayoutConstants.space10,
              LayoutConstants.space4,
            ),
            child: ScopesHudPanel(
              scopes: liveFrame!.scopes,
              activeRecipe: studioState.activeRecipe,
              displayMode: studioState.scopeDisplayMode,
              onSelectDisplayMode: controller.selectScopeDisplayMode,
              onCalibrateOneShotAwb: controller.toggleWhiteBalanceLock,
              compact: true,
            ),
          ),
        ),
      DeckPanelKind.none => hideFilmStockStrip
          ? null
          : Padding(
              padding: isSideCluster
                  ? const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                    )
                  : EdgeInsets.zero,
              child: buildStudioFilmStockStrip(
                studioState: studioState,
                controller: controller,
                transparentSurface: _hasTransparentPanels,
                stripHeight: restingStripHeight,
              ),
            ),
    };
  }

  Widget _buildTopTelemetry({
    required DeckPanelKind panelKind,
    double plateHeight = LayoutConstants.topTelemetryPlateHeight,
  }) {
    final topBar = TopTelemetryPlate(
      studioState: studioState,
      showManualDials: showManualDials,
      showToolsBar: showToolsBar,
      showFormatSheet: showFormatSheet,
      showLiveScopes: showLiveScopes,
      transparentSurface: _hasTransparentPanels,
      plateHeight: plateHeight,
      renderInlineAspectPicker: false,
      onToggleManualDials: onToggleManualDials,
      onToggleToolsBar: onToggleToolsBar,
      onToggleLiveScopes: onToggleLiveScopes,
      onToggleZebra: controller.toggleZebraStripes,
      onToggleFocusPeaking: _toggleFocusPeaking,
      onCycleCaptureMode: () {
        if (studioState.captureMode == CaptureMode.video) {
          controller.returnToSinglePhotoMode();
        } else {
          controller.cycleDriveCaptureMode();
        }
      },
      onOpenFormatSheet: onOpenFormatSheet,
      onReturnToSinglePhoto: controller.returnToSinglePhotoMode,
      onCycleSelfTimer: controller.cycleSelfTimer,
      onOpenSettings: _openDiagnostics,
      onSelectFramingAspectRatio: controller.setFramingAspectRatio,
      onToggleSquareMode: controller.toggleSquareFramingMode,
      onCycleFlashMode: controller.cycleFlashMode,
      onDisableFlashMode: () => controller.setFlashMode(FlashMode.off),
      onSelectPhotoFramePreset: controller.setPhotoFramePreset,
      onResetExposureBias: controller.resetEvToFilmSimDefault,
      renderInlineToolsBar: false,
      isAspectPickerOpen: isAspectPickerOpen,
      onAspectPickerOpenChanged: onAspectPickerOpenChanged,
    );
    final toolsToggleLabel = switch (panelKind) {
      DeckPanelKind.cameraTools ||
      DeckPanelKind.formatMenu =>
        StringConstants.shortcutsDismissLabel,
      DeckPanelKind.none ||
      DeckPanelKind.liveScopes ||
      DeckPanelKind.manualDials ||
      DeckPanelKind.aspectPicker =>
        proToolsSemanticsLabel,
    };
    final annotatedTopBar = Stack(
      children: <Widget>[
        topBar,
        Positioned(
          right: LayoutConstants.space10,
          bottom: 0.0,
          height: plateHeight,
          width: LayoutConstants.minTouchTargetSize,
          child: Semantics(
            container: true,
            button: true,
            toggled: showToolsBar || showFormatSheet,
            label: toolsToggleLabel,
            onTap: showFormatSheet
                ? (onCloseFormatSheet ?? onToggleToolsBar)
                : onToggleToolsBar,
            child: const SizedBox.expand(),
          ),
        ),
      ],
    );
    return annotatedTopBar;
  }

  Widget _buildBottomProToolsBar({required bool peakingActive}) {
    return ProToolsHudBar(
      studioState: studioState,
      peakingActive: peakingActive,
      showLiveScopes: showLiveScopes,
      transparentSurface: _hasTransparentPanels,
      onToggleZebra: controller.toggleZebraStripes,
      onToggleFocusPeaking: _toggleFocusPeaking,
      onToggleLiveScopes: onToggleLiveScopes,
      onCycleCaptureMode: () {
        if (studioState.captureMode == CaptureMode.video) {
          controller.returnToSinglePhotoMode();
        } else {
          controller.cycleDriveCaptureMode();
        }
      },
      onOpenFormatSheet: onOpenFormatSheet,
      onReturnToSinglePhoto: controller.returnToSinglePhotoMode,
      onCycleSelfTimer: controller.cycleSelfTimer,
      onOpenSettings: _openDiagnostics,
      onCycleFlashMode: controller.cycleFlashMode,
      onDisableFlashMode: () => controller.setFlashMode(FlashMode.off),
    );
  }

  void _toggleAutoExposure() => unawaited(controller.toggleAutoExposure());

  void _openDiagnostics() =>
      controller.selectWorkspace(WorkspaceTab.diagnostics);

  void _toggleFocusPeaking() {
    final current = studioState.activeRecipe.peakingSensitivity;
    controller.setFocusPeakingSensitivity(
      current > LayoutConstants.peakingSensitivityThreshold
          ? LayoutConstants.peakingDisabledSensitivity
          : LayoutConstants.peakingDefaultSensitivity,
    );
  }

  Widget _buildManualDialsStrip() {
    return ManualDialsStrip(
      studioState: studioState,
      onSelectDial: controller.selectManualDial,
      onStepDial: controller.stepActiveManualDial,
      onChangedNormalized: controller.setActiveManualDialNormalized,
      onResetActiveDial: () =>
          controller.resetManualDial(studioState.activeDial),
      onToggleAutoExposure: _toggleAutoExposure,
      onToggleAutoFocus: () {
        if (studioState.isAutoFocus) {
          controller.selectManualDial(ManualDialParameter.focusDistance);
          controller.setFocusDistance(studioState.focusDistanceM);
        } else {
          controller.setAutoFocus();
        }
      },
      onSelectIso: controller.setIso,
      onSelectShutterSpeed: controller.setShutterSpeed,
      onSelectFocusDistance: controller.setFocusDistance,
      onSelectExposureComp: controller.setExposureCompensation,
      onSelectWhiteBalanceK: controller.setWhiteBalanceTemperature,
      onSelectWhiteBalanceTint: controller.setWhiteBalanceTint,
      onSelectAwbShiftK: controller.setAwbShiftKelvin,
      onSelectAwbShiftTint: controller.setAwbShiftTint,
      onSelectAutoWhiteBalance: controller.enableSmartAutoWhiteBalance,
      onToggleSmartAwbMode: controller.toggleSmartAwbMode,
      onOpenAutoExposureLimits: _openDiagnostics,
      onSelectMaxIsoPreset: controller.setMaxIsoPreset,
      onSelectMinIsoPreset: controller.setMinIsoPreset,
      onSelectMinShutterPreset: controller.setMinShutterPreset,
      onSelectMaxShutterPreset: controller.setMaxShutterPreset,
      onSelectExposureControlMode: (mode) =>
          unawaited(controller.setExposureControlMode(mode)),
    );
  }
}

/// Sheet occupying the single viewfinder deck panel slot.
///
/// Every sheet carries the short [title] its header row shows when it opens;
/// [none] is the resting film stock strip and has no title.
enum DeckPanelKind {
  none,
  manualDials(title: StringConstants.deckPanelTitleManualDials),
  cameraTools(title: StringConstants.deckPanelTitleCameraTools),
  liveScopes(title: StringConstants.deckPanelTitleLiveScopes),
  aspectPicker(title: StringConstants.deckPanelTitleAspectPicker),
  formatMenu(title: StringConstants.deckPanelTitleFormatMenu);

  const DeckPanelKind({this.title});

  final String? title;
}

/// Proportional band metrics for a resting portrait [ViewfinderBottomDeck].
///
/// Spacious phones (`availableBelowFrame >= fullTotal`) preserve exact default
/// heights. Compact and fold-cover portrait phones with `availableBelowFrame`
/// inside `[minTotal, fullTotal)` smoothly compact all four
/// resting bands so the deck clears the `3:4` frame and all four brightline
/// corners with `0.0 dp` overlap and zero horizontal daylight split seam.
@immutable
final class RestingPortraitDeckMetrics {
  const RestingPortraitDeckMetrics({
    required this.telemetryHeight,
    required this.filmStockStripHeight,
    required this.lensChromeTopPadding,
    required this.lensChromeRowHeight,
    required this.lensChromeBottomPadding,
    required this.shutterDeckHeight,
    required this.shutterOuterDiameter,
  });

  final double telemetryHeight;
  final double filmStockStripHeight;
  final double lensChromeTopPadding;
  final double lensChromeRowHeight;
  final double lensChromeBottomPadding;
  final double shutterDeckHeight;
  final double shutterOuterDiameter;

  double get lensChromeBandHeight =>
      lensChromeTopPadding + lensChromeRowHeight + lensChromeBottomPadding;

  double get totalControlsHeight =>
      telemetryHeight +
      filmStockStripHeight +
      lensChromeBandHeight +
      shutterDeckHeight;

  static RestingPortraitDeckMetrics standard({
    required bool hideFilmStockStrip,
    required bool showDeckLensChrome,
    double shutterBarHeight = LayoutConstants.bottomDeckHeight,
  }) {
    final stripHeight =
        hideFilmStockStrip ? 0.0 : LayoutConstants.filmStockStripHeight;
    final lensTop = showDeckLensChrome
        ? (stripHeight > 0.0
            ? LayoutConstants.deckLensChromeRestingTopPadding
            : LayoutConstants.deckLensChromeTopPadding)
        : 0.0;
    return RestingPortraitDeckMetrics(
      telemetryHeight: LayoutConstants.topTelemetryPlateHeight,
      filmStockStripHeight: stripHeight,
      lensChromeTopPadding: lensTop,
      lensChromeRowHeight: showDeckLensChrome
          ? LayoutConstants.deckLensChromeRestingRowHeight
          : 0.0,
      lensChromeBottomPadding:
          showDeckLensChrome ? LayoutConstants.zoomToShutterClearance : 0.0,
      shutterDeckHeight: shutterBarHeight,
      shutterOuterDiameter: LayoutConstants.shutterButtonOuterDiameter,
    );
  }

  static RestingPortraitDeckMetrics solve({
    required bool isCompactEligible,
    required double availableBelowFrame,
    required bool hideFilmStockStrip,
    required bool showDeckLensChrome,
    double shutterBarHeight = LayoutConstants.bottomDeckHeight,
  }) {
    final full = standard(
      hideFilmStockStrip: hideFilmStockStrip,
      showDeckLensChrome: showDeckLensChrome,
      shutterBarHeight: shutterBarHeight,
    );
    if (!isCompactEligible || !availableBelowFrame.isFinite) {
      return full;
    }
    final minStripHeight =
        hideFilmStockStrip ? 0.0 : LayoutConstants.compactFilmStockStripHeight;
    final minLensRow =
        showDeckLensChrome ? LayoutConstants.compactLensChromeRowHeight : 0.0;
    final minLensBottomPad =
        showDeckLensChrome ? LayoutConstants.zoomToShutterClearance : 0.0;
    final minShutterHeight = math.min(
      shutterBarHeight,
      LayoutConstants.compactShutterDeckMinHeight,
    );
    final minTotal = LayoutConstants.compactTopTelemetryPlateHeight +
        minStripHeight +
        minLensRow +
        minLensBottomPad +
        minShutterHeight;
    final fullTotal = full.totalControlsHeight;
    if (availableBelowFrame >= fullTotal || fullTotal <= minTotal) {
      return full;
    }
    final compactFraction =
        ((fullTotal - availableBelowFrame) / (fullTotal - minTotal))
            .clamp(0.0, 1.0);
    return RestingPortraitDeckMetrics(
      telemetryHeight: ui.lerpDouble(
        full.telemetryHeight,
        LayoutConstants.compactTopTelemetryPlateHeight,
        compactFraction,
      )!,
      filmStockStripHeight: ui.lerpDouble(
        full.filmStockStripHeight,
        minStripHeight,
        compactFraction,
      )!,
      lensChromeTopPadding: ui.lerpDouble(
        full.lensChromeTopPadding,
        0.0,
        compactFraction,
      )!,
      lensChromeRowHeight: ui.lerpDouble(
        full.lensChromeRowHeight,
        minLensRow,
        compactFraction,
      )!,
      lensChromeBottomPadding: full.lensChromeBottomPadding,
      shutterDeckHeight: ui.lerpDouble(
        full.shutterDeckHeight,
        minShutterHeight,
        compactFraction,
      )!,
      shutterOuterDiameter: ui.lerpDouble(
        LayoutConstants.shutterButtonOuterDiameter,
        LayoutConstants.compactShutterButtonOuterDiameter,
        compactFraction,
      )!,
    );
  }
}
