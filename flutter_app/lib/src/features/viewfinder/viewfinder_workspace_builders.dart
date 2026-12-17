import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_frosted_overlay_surface.dart';
import '../../rust/api.dart';
import '../../state/filmic_controller.dart';
import 'focus_exposure_hud_overlay.dart';
import 'live_preview_surface.dart';
import 'multi_exposure_hud_bar.dart';
import 'shutter_control_deck.dart';
import 'viewfinder_bottom_deck.dart';
import 'viewfinder_canvas.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_horizon_overlay.dart';
import 'viewfinder_plate.dart';
import 'viewfinder_qr_overlay.dart';
import 'viewfinder_rangefinder_top_plate.dart';
import 'viewfinder_side_dock_and_banners.dart';
import 'zone_focus_dof_badge.dart';

export 'viewfinder_side_dock_and_banners.dart';

part 'viewfinder_live_preview_consumer.dart';

/// Stateless layout calculations and widget builders extracted from
/// `ViewfinderWorkspace` so the workspace state file stays concise.
abstract final class ViewfinderWorkspaceBuilders {
  static const Alignment stockBannerAlignment =
      ViewfinderSideDockAndBanners.stockBannerAlignment;
  static const double overFrameZoomReserveHeight =
      ViewfinderSideDockAndBanners.overFrameZoomReserveHeight;
  static const double _maxStageOverlayFraction = 0.45;

  static Rect effectiveViewfinderRect(BuildContext context, Rect? measured) {
    if (measured != null) {
      return measured;
    }
    return StudioStageGeometry.solve(MediaQuery.sizeOf(context))
        .sensorStageRect;
  }

  static Rect effectiveRollThumbRect(BuildContext context, Rect? measured) {
    if (measured != null) {
      return measured;
    }
    final size = MediaQuery.sizeOf(context);
    return Rect.fromLTWH(
      LayoutConstants.space24,
      (size.height - LayoutConstants.bottomDeckHeight).clamp(0.0, size.height),
      LayoutConstants.space48,
      LayoutConstants.space48,
    );
  }

  static Rect? measureRectRelativeToStack({
    required GlobalKey stackKey,
    required GlobalKey targetKey,
  }) {
    final stackObj = stackKey.currentContext?.findRenderObject();
    final targetObj = targetKey.currentContext?.findRenderObject();
    if (stackObj is RenderBox &&
        targetObj is RenderBox &&
        stackObj.hasSize &&
        targetObj.hasSize) {
      return targetObj.localToGlobal(Offset.zero, ancestor: stackObj) &
          targetObj.size;
    }
    return null;
  }

  static FramingAspectRatio effectiveLiveFramingMask(
    FilmicStudioState studioState,
  ) =>
      studioState.isRecordingVideo
          ? FramingAspectRatio.openGate
          : studioState.activeRecipe.typedFramingMask;

  static double effectiveViewfinderAspect(
    FilmicStudioState studioState,
    LiveViewfinderFrame? liveFrame,
    BoxConstraints constraints, {
    bool hasFoldableSplit = false,
  }) {
    final (frameW, frameH) =
        studioState.resolvedLiveViewfinderDimensions(liveFrame);
    return ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
      constraints: constraints,
      framingViewMode: studioState.framingViewMode,
      framingAspectRatio: effectiveLiveFramingMask(studioState),
      desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
      frameWidth: frameW,
      frameHeight: frameH,
      gradedBmpBytes: studioState.isHardwareFlutterTextureLive
          ? null
          : liveFrame?.gradedBmpBytes,
      counterRotationTurns: resolveViewfinderUiCounterRotationTurns(
        captureOrientation: studioState.captureOrientation,
        displayRotationDegrees: studioState.displayRotationDegrees,
        viewportSize: constraints.biggest,
        hasFoldableSplit: hasFoldableSplit,
      ),
      opticalAspectMaskInFullSensor: true,
    );
  }

  static bool canOverlayFilmStrip({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required bool isConstrainedHeight,
    required bool isTabletSideShutter,
    required bool showManualDials,
    required bool showLiveScopes,
    required bool showToolsBar,
    required double aspect,
    required double fullWidthFrameHeight,
  }) =>
      false;

  static bool canPlaceLensChromeInDeck({
    required BoxConstraints constraints,
    required LiveViewfinderFrame? liveFrame,
    required bool isConstrainedHeight,
    required bool isLandscape,
    required bool showLiveScopes,
    required bool showManualDials,
    required double fullWidthFrameHeight,
    required double restingControlsHeight,
  }) =>
      liveFrame != null &&
      !isConstrainedHeight &&
      (!isLandscape ||
          showLiveScopes ||
          constraints.maxHeight >= LayoutConstants.tabletViewportBreakpoint);

  static Widget? buildDofBadge({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required VoidCallback onOpenManualFocusDial,
  }) {
    if (!studioState.canControlManualFocus || studioState.isAutoFocus) {
      return null;
    }
    return Builder(
      builder: (context) => ZoneFocusDofBadge(
        dofZone: studioState.focusExposureHud.dofZone,
        counterRotationTurns: resolveViewfinderUiCounterRotationTurnsForContext(
          context,
          studioState,
        ),
        onSnapHyperfocal: () => unawaited(controller.snapFocusToHyperfocal()),
        onTapFocusBadge: () {
          controller.selectManualDial(ManualDialParameter.focusDistance);
          onOpenManualFocusDial();
        },
      ),
    );
  }

  static Widget buildShutterControlDeckWidget({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required bool showManualDials,
    required VoidCallback onToggleManualDials,
    required Animation<double> shutterAnimation,
    required GlobalKey rollThumbnailKey,
    required CapturedFrameRecord? inFlightSnappedRecord,
    required CapturedFrameRecord? previousCaptureBeforeSnap,
    required int? previousRollCountBeforeSnap,
    required double deckHeight,
    double shutterOuterDiameter = LayoutConstants.shutterButtonOuterDiameter,
    Axis axis = Axis.horizontal,
    bool isPhoneLandscapeDock = false,
    bool showFilmLabLauncher = true,
  }) =>
      ShutterControlDeck(
        studioState: studioState,
        deckHeight: deckHeight,
        shutterOuterDiameter: shutterOuterDiameter,
        axis: axis,
        isPhoneLandscapeDock: isPhoneLandscapeDock,
        showFilmLabLauncher: showFilmLabLauncher,
        showManualDials: showManualDials,
        onToggleManualDials: onToggleManualDials,
        onFlipCamera: () => unawaited(controller.flipCameraLensFacing()),
        shutterAnimation: shutterAnimation,
        rollThumbnailKey: rollThumbnailKey,
        inFlightSnappedRecord: inFlightSnappedRecord,
        previousCaptureBeforeSnap: previousCaptureBeforeSnap,
        previousRollCountBeforeSnap: previousRollCountBeforeSnap,
        onOpenDarkroom: () => controller.selectWorkspace(WorkspaceTab.darkroom),
        onTriggerShutter: studioState.canReleaseShutter
            ? controller.triggerShutterCapture
            : null,
        onBlockedShutterTap: () =>
            unawaited(controller.notifyBlockedShutterTap()),
        onHalfPressShutter: studioState.canReleaseShutter
            ? controller.prepareShutterHalfPress
            : null,
        onHalfPressCancelShutter: studioState.canReleaseShutter
            ? controller.cancelShutterHalfPress
            : null,
        onOpenFilmLab: () => controller.selectWorkspace(WorkspaceTab.filmLab),
      );

  static Widget buildOverlayStackLayout({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required LiveViewfinderFrame? liveFrame,
    required bool isLandscape,
    required bool showLiveScopes,
    required bool showToolsBar,
    required bool showManualDials,
    required double fullWidthFrameHeight,
    required bool canOverlayFilmStrip,
    required double shutterBarHeight,
    required double restingControlsHeight,
    required bool canPlaceLensChromeInDeck,
    required bool forceOverFrameChrome,
    double topSafeInset = 0.0,
    double bottomSafeInset = 0.0,
    bool isAspectPickerOpen = false,
    bool showFormatSheet = false,
    bool useLivePreviewConsumer = false,
    required Widget Function(
      double overlayBottomInset,
      EdgeInsets overlaySafeInsets,
    ) viewfinderBuilder,
    required Widget Function(
      bool isFloatingOverlay,
      RestingPortraitDeckMetrics? restingMetrics,
    ) bottomDeckBuilder,
  }) {
    final aspect =
        effectiveViewfinderAspect(studioState, liveFrame, constraints);
    final isWidePortrait = !isLandscape &&
        math.min(constraints.maxWidth, constraints.maxHeight) >=
            LayoutConstants.tabletViewportBreakpoint;
    final stage = StudioStageGeometry.solve(
      constraints.biggest,
      sensorPortraitAspect: aspect,
      sensorLandscapeAspect: aspect,
    );
    var stageRect = stage.sensorStageRect;
    if (isWidePortrait && aspect > 0.0) {
      final heroWidth =
          math.min(constraints.maxWidth, constraints.maxHeight * aspect);
      final heroHeight = heroWidth / aspect;
      stageRect = Rect.fromCenter(
        center: constraints.biggest.center(Offset.zero),
        width: heroWidth,
        height: heroHeight,
      );
    } else if (!isLandscape &&
        topSafeInset > 0.0 &&
        stageRect.top < topSafeInset &&
        aspect >= LayoutConstants.portraitCutoutShiftMinAspect) {
      final maxShift = math.max(0.0, constraints.maxHeight - stageRect.bottom);
      final shiftY = math.min(topSafeInset - stageRect.top, maxShift);
      stageRect = stageRect.translate(0.0, shiftY);
    }
    final panelKind = ViewfinderBottomDeck.activePanelKind(
      showManualDials: showManualDials,
      showToolsBar: showToolsBar,
      showLiveScopes: showLiveScopes,
      liveFrame: liveFrame,
      isAspectPickerOpen: isAspectPickerOpen,
      showFormatSheet: showFormatSheet,
    );
    final isPillarboxedPortrait = !isLandscape &&
        !isWidePortrait &&
        shutterBarHeight > 0.0 &&
        aspect >= LayoutConstants.portraitCutoutShiftMinAspect &&
        stageRect.width <
            constraints.maxWidth - LayoutConstants.deckStageOverlapEpsilon;
    final availableBelowBeforeFit =
        constraints.maxHeight - stageRect.bottom - bottomSafeInset;
    if (isPillarboxedPortrait &&
        availableBelowBeforeFit < LayoutConstants.compactRestingDeckMinHeight) {
      final maxRestingStageHeight = constraints.maxHeight -
          stageRect.top -
          bottomSafeInset -
          LayoutConstants.compactRestingDeckMinHeight;
      if (maxRestingStageHeight >= LayoutConstants.minStudioStageExtent &&
          maxRestingStageHeight < stageRect.height) {
        final fittedWidth = math.min(
          constraints.maxWidth,
          maxRestingStageHeight * aspect,
        );
        final fittedHeight = fittedWidth / aspect;
        stageRect = Rect.fromLTWH(
          (constraints.maxWidth - fittedWidth) * 0.5,
          stageRect.top,
          fittedWidth,
          fittedHeight,
        );
      }
    }
    final isCompactRestingEligible = !isLandscape &&
        !isWidePortrait &&
        shutterBarHeight > 0.0 &&
        panelKind == DeckPanelKind.none &&
        aspect >= LayoutConstants.portraitCutoutShiftMinAspect;
    final availableBelowFrame =
        constraints.maxHeight - stageRect.bottom - bottomSafeInset;
    final restingMetrics = isCompactRestingEligible
        ? RestingPortraitDeckMetrics.solve(
            isCompactEligible: true,
            availableBelowFrame: availableBelowFrame,
            hideFilmStockStrip: canOverlayFilmStrip,
            showDeckLensChrome: canPlaceLensChromeInDeck && liveFrame != null,
            shutterBarHeight: shutterBarHeight,
          )
        : null;
    final activeBottomDeckHeight =
        ViewfinderBottomDeck.estimateActiveBottomDeckHeight(
      studioState: studioState,
      liveFrame: liveFrame,
      showLiveScopes: showLiveScopes,
      showToolsBar: showToolsBar,
      showManualDials: showManualDials,
      hideFilmStockStrip: canOverlayFilmStrip,
      showDeckLensChrome: canPlaceLensChromeInDeck,
      shutterBarHeight: restingMetrics?.shutterDeckHeight ?? shutterBarHeight,
      bottomSafeInset: bottomSafeInset,
      isAspectPickerOpen: isAspectPickerOpen,
      showFormatSheet: showFormatSheet,
      restingMetrics: restingMetrics,
    );
    final deckTopY = constraints.maxHeight - activeBottomDeckHeight;
    final isFloatingOverlay =
        deckTopY < stageRect.bottom - LayoutConstants.deckStageOverlapEpsilon;
    final deckStageOverlap = isFloatingOverlay
        ? (stageRect.bottom - deckTopY).clamp(
            0.0,
            stageRect.height * _maxStageOverlayFraction,
          )
        : 0.0;
    final effectiveOverlayBottomInset = canOverlayFilmStrip
        ? math.max(LayoutConstants.filmStockStripHeight, deckStageOverlap)
        : deckStageOverlap;
    final overlaySafeInsets = EdgeInsets.only(
      top: math.max(0.0, topSafeInset - stageRect.top),
    );

    final topPlateTop = !isLandscape ? topSafeInset : 0.0;
    final topPlateHeight = stageRect.top - topPlateTop;
    final showTopPlateBand = !isLandscape &&
        liveFrame != null &&
        topPlateHeight >= LayoutConstants.rangefinderTopPlateMinBandHeight;
    final activeStop = studioState.activeLensRoute;

    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        if (showTopPlateBand)
          Positioned(
            top: topPlateTop,
            left: 0.0,
            right: 0.0,
            height: topPlateHeight,
            child: ViewfinderBrightnessSwipeRegion(
              onDragEvThirdStops: (delta) => unawaited(
                controller.dragExposureBiasByThirdStops(delta),
              ),
              counterRotationTurns: resolveViewfinderUiCounterRotationTurns(
                captureOrientation: studioState.captureOrientation,
                displayRotationDegrees: studioState.displayRotationDegrees,
                viewportSize: constraints.biggest,
              ),
              child: useLivePreviewConsumer
                  ? ViewfinderRangefinderTopPlateConsumer(
                      activeStop: activeStop,
                      apertureFNumber: activeStop != null
                          ? studioState.apertureFNumberForStop(activeStop)
                          : null,
                      showHistogramMode: studioState.showRangefinderHistogram,
                      showLiveScopes: showLiveScopes,
                      onToggleMode: controller.toggleRangefinderHistogram,
                    )
                  : ViewfinderRangefinderTopPlateBand(
                      activeStop: activeStop,
                      apertureFNumber: activeStop != null
                          ? studioState.apertureFNumberForStop(activeStop)
                          : null,
                      scopes: liveFrame.scopes,
                      showHistogramMode: studioState.showRangefinderHistogram,
                      showLiveScopes: showLiveScopes,
                      onToggleMode: controller.toggleRangefinderHistogram,
                    ),
            ),
          ),
        Positioned.fromRect(
          rect: stageRect,
          child: viewfinderBuilder(
            effectiveOverlayBottomInset,
            overlaySafeInsets,
          ),
        ),
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom: 0.0,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: constraints.maxHeight),
            child: SingleChildScrollView(
              primary: false,
              reverse: true,
              child: bottomDeckBuilder(isFloatingOverlay, restingMetrics),
            ),
          ),
        ),
      ],
    );
  }

  static Widget buildTabletSideZoomDock({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required Widget? dofBadge,
  }) =>
      ViewfinderSideDockAndBanners.buildTabletSideZoomDock(
        studioState: studioState,
        controller: controller,
        dofBadge: dofBadge,
      );

  static Widget buildTabletSideShutterStack({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required LiveViewfinderFrame? liveFrame,
    required bool showLiveScopes,
    required bool showToolsBar,
    required bool showManualDials,
    required bool showSideZoomDock,
    required Widget Function(
      bool externalBelowFrameChrome,
      double overlayBottomInset,
      EdgeInsets overlaySafeInsets,
    ) viewfinderBuilder,
    required Widget sideShutter,
    required Widget? sideZoomDock,
    required Widget sideControls,
    bool showFormatSheet = false,
    bool isPhoneLandscapeDock = false,
    EdgeInsets safeInsets = EdgeInsets.zero,
  }) =>
      ViewfinderSideDockAndBanners.buildTabletSideShutterStack(
        constraints: constraints,
        studioState: studioState,
        liveFrame: liveFrame,
        effectiveAspect:
            effectiveViewfinderAspect(studioState, liveFrame, constraints),
        showLiveScopes: showLiveScopes,
        showToolsBar: showToolsBar,
        showManualDials: showManualDials,
        showSideZoomDock: showSideZoomDock,
        viewfinderBuilder: viewfinderBuilder,
        sideShutter: sideShutter,
        sideZoomDock: sideZoomDock,
        sideControls: sideControls,
        showFormatSheet: showFormatSheet,
        isPhoneLandscapeDock: isPhoneLandscapeDock,
        safeInsets: safeInsets,
      );

  static Widget _buildViewfinderSurfaceOrPlate({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required LiveViewfinderFrame? liveFrame,
    required GlobalKey viewfinderBoxKey,
    required bool showMiniHistogram,
    required bool showLiveScopes,
    required Widget? dofBadge,
    required double canvasOverlayBottomInset,
    required bool externalBelowFrameChrome,
    required bool forceOverFrameChrome,
    required bool centerInStage,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
    bool pinFrameToTop = false,
    double? uiCounterRotationTurns,
    bool useHorizonConsumer = false,
  }) {
    final resolvedFrame = liveFrame ?? studioState.effectiveLiveViewfinderFrame;
    return RepaintBoundary(
      child: switch (resolvedFrame) {
        final LiveViewfinderFrame frame => buildLiveCanvas(
            studioState: studioState,
            controller: controller,
            frame: frame,
            viewfinderBoxKey: viewfinderBoxKey,
            showMiniHistogram: showMiniHistogram,
            showLiveScopes: showLiveScopes,
            dofBadge: dofBadge,
            overlayBottomInset: canvasOverlayBottomInset,
            overlaySafeInsets: overlaySafeInsets,
            externalBelowFrameChrome: externalBelowFrameChrome,
            forceOverFrameChrome: forceOverFrameChrome,
            pinFrameToTop: pinFrameToTop,
            centerInStage: centerInStage,
            uiCounterRotationTurns: uiCounterRotationTurns,
            useHorizonConsumer: useHorizonConsumer,
          ),
        null => KeyedSubtree(
            key: viewfinderBoxKey,
            child: ViewfinderPlate.forLiveState(
              studioState,
              onRetry: controller.connectLiveCamera,
              onOpenSettings:
                  kDebugMode ? controller.toggleFeedSourceMode : null,
              onImportPhoto: () => unawaited(
                controller.pickAndImportExternalPhoto().then((imported) {
                  if (imported) {
                    controller.selectWorkspace(WorkspaceTab.darkroom);
                  }
                }),
              ),
              onOpenDarkroom: () =>
                  controller.selectWorkspace(WorkspaceTab.darkroom),
              safeInsets: overlaySafeInsets,
            ),
          ),
      },
    );
  }

  static Widget buildExpandedViewfinder({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required LiveViewfinderFrame? liveFrame,
    required GlobalKey viewfinderBoxKey,
    required bool showManualDials,
    required bool showMiniHistogram,
    required bool showLiveScopes,
    required String? stockBannerLabel,
    required Widget? dofBadge,
    bool isShutterSnapBadgeActive = false,
    bool isConstrainedHeight = false,
    double? constrainedViewfinderHeight,
    bool overlayFilmStockStrip = false,
    bool externalBelowFrameChrome = false,
    bool forceOverFrameChrome = false,
    double overlayBottomInset = 0.0,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
    bool useLivePreviewConsumer = false,
  }) {
    final child = LayoutBuilder(
      builder: (context, slotConstraints) {
        final uiTurns = resolveViewfinderUiCounterRotationTurnsForContext(
          context,
          studioState,
        );
        final canvasOverlayBottomInset = overlayFilmStockStrip
            ? math.max(
                overlayBottomInset,
                LayoutConstants.filmStockStripHeight,
              )
            : overlayBottomInset;
        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            if (useLivePreviewConsumer)
              ViewfinderLivePreviewConsumer(
                controller: controller,
                viewfinderBoxKey: viewfinderBoxKey,
                showMiniHistogram: showMiniHistogram,
                showLiveScopes: showLiveScopes,
                dofBadge: dofBadge,
                canvasOverlayBottomInset: canvasOverlayBottomInset,
                overlaySafeInsets: overlaySafeInsets,
                externalBelowFrameChrome: externalBelowFrameChrome,
                forceOverFrameChrome: forceOverFrameChrome,
                pinFrameToTop: overlayFilmStockStrip,
                centerInStage: !isConstrainedHeight,
              )
            else
              _buildViewfinderSurfaceOrPlate(
                studioState: studioState,
                controller: controller,
                liveFrame: liveFrame,
                viewfinderBoxKey: viewfinderBoxKey,
                showMiniHistogram: showMiniHistogram,
                showLiveScopes: showLiveScopes,
                dofBadge: dofBadge,
                canvasOverlayBottomInset: canvasOverlayBottomInset,
                overlaySafeInsets: overlaySafeInsets,
                externalBelowFrameChrome: externalBelowFrameChrome,
                forceOverFrameChrome: forceOverFrameChrome,
                pinFrameToTop: overlayFilmStockStrip,
                centerInStage: !isConstrainedHeight,
                uiCounterRotationTurns: uiTurns,
              ),
            ...ViewfinderSideDockAndBanners.buildTopToastAndVideoHud(
              slotConstraints: slotConstraints,
              studioState: studioState,
              controller: controller,
              stockBannerLabel: stockBannerLabel,
              isShutterSnapBadgeActive: isShutterSnapBadgeActive,
              overlaySafeInsets: overlaySafeInsets,
              uiCounterRotationTurns: uiTurns,
            ),
            ...ViewfinderSideDockAndBanners.buildFloatingFilterOverlays(
              slotConstraints: slotConstraints,
              studioState: studioState,
              controller: controller,
              showManualDials: showManualDials,
              overlayFilmStockStrip: overlayFilmStockStrip,
              externalBelowFrameChrome: externalBelowFrameChrome,
              overlayBottomInset: overlayBottomInset,
              overlaySafeInsets: overlaySafeInsets,
              uiCounterRotationTurns: uiTurns,
            ),
            if (studioState.qrScannerEnabled &&
                studioState.detectedViewfinderQr != null)
              Positioned(
                left: LayoutConstants.space12,
                right: LayoutConstants.space12,
                bottom: math.max(
                      canvasOverlayBottomInset,
                      LayoutConstants.space12,
                    ) +
                    LayoutConstants.space8,
                child: Align(
                  alignment: Alignment.bottomCenter,
                  child: ViewfinderQrActionPill(
                    detection: studioState.detectedViewfinderQr!,
                    counterRotationTurns: uiTurns,
                    onActivate: () => unawaited(
                      controller.activateDetectedQrAction(),
                    ),
                    onDismiss: controller.dismissDetectedQr,
                  ),
                ),
              ),
            if (overlayFilmStockStrip)
              Positioned(
                left: 0.0,
                right: 0.0,
                bottom: 0.0,
                child: FilmicFrostedOverlaySurface(
                  borderRadius: BorderRadius.zero,
                  surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
                  useBlur: false,
                  border: Border(
                    top: BorderSide(
                      color: FilmicColors.silverHalidePrimary.withValues(
                        alpha: LayoutConstants.frostedOverlayBorderAlpha,
                      ),
                      width: LayoutConstants.fineHairlineThickness,
                    ),
                  ),
                  child: ViewfinderBottomDeck.buildStudioFilmStockStrip(
                    studioState: studioState,
                    controller: controller,
                    transparentSurface: true,
                  ),
                ),
              ),
          ],
        );
      },
    );
    if (isConstrainedHeight) {
      return SizedBox(
        height: constrainedViewfinderHeight ??
            LayoutConstants.constrainedViewfinderFallbackHeight,
        child: child,
      );
    }
    return child;
  }

  static Widget? _buildLiveGpuSurface(
    FilmicStudioState studioState, {
    required double effectiveCrop,
    required double streamingEquivMm,
  }) {
    final isVideoLogFlat = (studioState.captureMode == CaptureMode.video ||
            studioState.recordingState is RecordingActive) &&
        studioState.logFlatViewEnabled;
    final allowFlutterTexture = canRenderFlutterTextureLivePreview(
      splitCompareEnabled: studioState.effectiveSplitCompareEnabled,
      holdingOriginalCompare: studioState.holdingOriginalCompare,
      logFlatViewEnabled: isVideoLogFlat,
    );
    final isHardwareTextureGraded = allowFlutterTexture &&
        studioState.livePreviewSurface == LivePreviewSurface.flutterTexture &&
        studioState.previewTextureId != null;
    final cropScale = studioState.framingViewMode == FramingViewMode.cropView
        ? effectiveCrop
        : LayoutConstants.unscaledCropFactor;
    // When Vulkan/Metal hardware FlutterTexture owns the live viewfinder, the
    // native shader applies `cropFactor` and physical lens switches directly on
    // the texture while CPU scope readback (`liveFrameCropFactor`) lags at 1–11 Hz.
    // Match `frameCropFactor` to `cropScale` so `SmoothLensCropTransform` never
    // multiplies a second `target / staleLiveFrameCropFactor` (`4×` spike).
    final effectiveFrameCrop =
        isHardwareTextureGraded ? cropScale : studioState.liveFrameCropFactor;
    final effectiveStreamingEquivMm = isHardwareTextureGraded
        ? (studioState.activeLensRoute?.equivalentFocalMm ?? streamingEquivMm)
        : streamingEquivMm;
    return switch (studioState.livePreviewSurface) {
      LivePreviewSurface.bitmapFrames => null,
      LivePreviewSurface.gpuCanvas ||
      LivePreviewSurface.flutterTexture =>
        livePreviewSurfaceWidget(
          studioState.livePreviewSurface,
          previewTextureId: studioState.previewTextureId,
          renderMode: studioState.previewRenderMode,
          lensFacing: studioState.hardwareCapabilities.lensFacing,
          cropScale: cropScale,
          frameCropFactor: effectiveFrameCrop,
          framingViewMode: studioState.framingViewMode,
          targetFocalMm: studioState.effectiveLensFocalMm,
          streamingSensorEquivalentFocalMm: effectiveStreamingEquivMm,
          instantCropTransition: isHardwareTextureGraded ||
              studioState.focusExposureHud.isPinchZooming,
          allowFlutterTexture: allowFlutterTexture,
        ),
    };
  }

  static Widget buildLiveCanvas({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required LiveViewfinderFrame frame,
    required GlobalKey viewfinderBoxKey,
    required bool showMiniHistogram,
    required bool showLiveScopes,
    required Widget? dofBadge,
    double overlayBottomInset = 0.0,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
    bool externalBelowFrameChrome = false,
    bool forceOverFrameChrome = false,
    bool pinFrameToTop = false,
    bool centerInStage = true,
    double? uiCounterRotationTurns,
    bool useHorizonConsumer = false,
  }) {
    final displayedBmp = (studioState.captureMode == CaptureMode.video ||
                studioState.recordingState is RecordingActive) &&
            studioState.logFlatViewEnabled
        ? frame.ungradedBmpBytes
        : frame.gradedBmpBytes;

    final effectiveCrop = studioState.displayedViewfinderCropFactor;
    final streamingEquivMm =
        studioState.displayedViewfinderSensorEquivalentFocalMm;
    final (resolvedFrameW, resolvedFrameH) =
        studioState.resolvedLiveViewfinderDimensions(frame);
    Widget buildCanvasForTurns(double turns) => ViewfinderCanvas(
          aspectRatioFrameKey: viewfinderBoxKey,
          overlayBottomInset: overlayBottomInset,
          overlaySafeInsets: overlaySafeInsets,
          counterRotationTurns: turns,
          captureOrientation: studioState.captureOrientation,
          displayRotationDegrees: studioState.displayRotationDegrees,
          externalBelowFrameChrome: externalBelowFrameChrome,
          forceOverFrameChrome: forceOverFrameChrome,
          pinFrameToTop: pinFrameToTop,
          centerFrame: centerInStage,
          opticalAspectMaskInFullSensor: true,
          liveSurface: _buildLiveGpuSurface(
            studioState,
            effectiveCrop: effectiveCrop,
            streamingEquivMm: streamingEquivMm,
          ),
          gradedBmpBytes: displayedBmp,
          ungradedBmpBytes: frame.ungradedBmpBytes,
          gridMode: studioState.gridMode,
          focalStops: studioState.focalStops,
          activeStop: studioState.activeLensRoute,
          apertureForStop: studioState.apertureFNumberForStop,
          hasCalibratedFocalLength: studioState.hasCalibratedFocalLength,
          mainBaseFocalMm: studioState.defaultFocalStop?.framedFocalMm,
          lensFacing: studioState.hardwareCapabilities.lensFacing,
          framingViewMode: studioState.framingViewMode,
          cropFactor: effectiveCrop,
          frameCropFactor: studioState.liveFrameCropFactor,
          streamingSensorEquivalentFocalMm: streamingEquivMm,
          instantCropTransition: studioState.focusExposureHud.isPinchZooming,
          frameWidth: resolvedFrameW,
          frameHeight: resolvedFrameH,
          splitCompareEnabled: studioState.splitCompareEnabled,
          splitCompareRatio: studioState.splitCompareRatio,
          interactiveSplitDrag: false,
          falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
          focusDistanceM: studioState.focusDistanceM,
          rangefinderPatch:
              studioState.isAutoFocus ? null : studioState.rangefinderPatch,
          stockCode: studioState.activeStockPreset.code,
          stockName: studioState.activeStockPreset.name,
          isRecipeModified:
              studioState.activeRecipe != studioState.activeStockPreset.recipe,
          scopes: frame.scopes,
          showMiniHistogram: showMiniHistogram && !showLiveScopes,
          showLevelIndicator: !useHorizonConsumer &&
              studioState.showLevelIndicator &&
              studioState.canUseHorizonLevel,
          levelAngleDegrees: studioState.horizonRollDegrees,
          horizonLevelMode: studioState.horizonLevel.mode,
          isHorizonLevel: studioState.horizonLevel.isLevel,
          isHorizonLevelSettled: studioState.isHorizonLevelSettled,
          plumbXNorm: studioState.horizonLevel.plumbXNorm,
          plumbYNorm: studioState.horizonLevel.plumbYNorm,
          suppressLevelIndicator: studioState.focusExposureHud.isMfDialActive ||
              studioState.focusExposureHud.overlapsCentralHorizonRegion(
                isAutoFocus: studioState.isAutoFocus,
              ),
          horizonOverlay: useHorizonConsumer
              ? ViewfinderHorizonLevelConsumer(counterRotationTurns: turns)
              : null,
          framingAspectRatio: effectiveLiveFramingMask(studioState),
          desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
          onUpdateSplitRatio: controller.setSplitCompareRatio,
          onSelectStop: controller.selectFocalStop,
          onDragEvThirdStops: (delta) => unawaited(
            controller.dragExposureBiasByThirdStops(delta),
          ),
          exposureBiasEv: studioState.focusExposureHud.exposureBiasEv,
          showRangefinderHistogram: studioState.showRangefinderHistogram,
          showLiveScopes: showLiveScopes,
          onToggleRangefinderHistogram: controller.toggleRangefinderHistogram,
          tapFocusPointActive:
              studioState.focusExposureHud.focusReticleNormalized != null,
          focusLoupeActive: studioState.focusExposureHud.activeLoupe !=
              FocusLoupeMagnification.off,
          dofBadge: dofBadge,
          hudOverlayBuilder: (placement) => buildHudOverlay(
            placement: placement,
            studioState: studioState,
            controller: controller,
            frame: frame,
            uiCounterRotationTurns: turns,
          ),
          multiExposureOverlay: MultiExposureViewfinderOverlays(
            studioState: studioState,
            controller: controller,
            overlaySafeInsets: overlaySafeInsets,
          ),
        );
    if (uiCounterRotationTurns != null) {
      return buildCanvasForTurns(uiCounterRotationTurns);
    }
    return Builder(
      builder: (context) => buildCanvasForTurns(
        resolveViewfinderUiCounterRotationTurnsForContext(context, studioState),
      ),
    );
  }

  static Widget buildHudOverlay({
    required ViewfinderChromePlacement placement,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required LiveViewfinderFrame frame,
    double? uiCounterRotationTurns,
  }) {
    Widget buildOverlay(double turns) {
      final focusHud = FocusExposureHudOverlay(
        chromePlacement: placement,
        hudState: studioState.focusExposureHud,
        previewBmpBytes: frame.gradedBmpBytes,
        isAutoFocus: studioState.isAutoFocus,
        lensFacing: studioState.hardwareCapabilities.lensFacing,
        counterRotationTurns: turns,
        framingAspectRatio: effectiveLiveFramingMask(studioState),
        desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
        framingViewMode: studioState.framingViewMode,
        cropFactor: studioState.displayedViewfinderCropFactor,
        suppressIntrinsicStockEvBadge: !studioState.hasManualEvOverride,
        suppressRestingEvBadge: true,
        defaultExposureEv: studioState.activeRecipe.defaultExposureEv,
        showZoneFocusDofBadge: false,
        splitCompareEnabled: studioState.splitCompareEnabled,
        splitCompareRatio: studioState.splitCompareRatio,
        onUpdateSplitRatio: controller.setSplitCompareRatio,
        onTapFocusAndMeter: (norm, size) => unawaited(
          controller.tapFocusAndMeterAt(norm, viewportSize: size),
        ),
        onDragEvThirdStops: (delta) => unawaited(
          controller.dragExposureBiasByThirdStops(delta),
        ),
        onLongPressAeAfLock: studioState.canLockAeOrAf
            ? (norm) => unawaited(
                  controller.toggleAeAfLock(atPoint: norm),
                )
            : null,
        onPinchStart: controller.beginPinchZoom,
        onPinchScale: controller.updatePinchZoom,
        onPinchEnd: controller.endPinchZoom,
        onWheelZoom: (deltaDy) =>
            unawaited(controller.scrollViewfinderZoom(deltaDy)),
        onSwipeStock: controller.stepFilmStock,
        onDoubleTapZoom: () => unawaited(controller.toggleDoubleTapZoom()),
        onToggleLoupeMagnification: controller.toggleFocusLoupeMagnification,
        onSnapHyperfocal: () => unawaited(controller.snapFocusToHyperfocal()),
        onResetExposureBias: controller.resetEvToFilmSimDefault,
        onUnlockAeAf: () => unawaited(controller.clearTapFocusReticle()),
      );
      final qrDetection = studioState.qrScannerEnabled
          ? studioState.detectedViewfinderQr
          : null;
      if (qrDetection == null) {
        return focusHud;
      }
      return Stack(
        fit: StackFit.expand,
        children: <Widget>[
          focusHud,
          ViewfinderQrReticleOverlay(
            detection: qrDetection,
            lensFacing: studioState.hardwareCapabilities.lensFacing,
          ),
        ],
      );
    }

    if (uiCounterRotationTurns != null) {
      return buildOverlay(uiCounterRotationTurns);
    }
    return Builder(
      builder: (context) => buildOverlay(
        resolveViewfinderUiCounterRotationTurnsForContext(context, studioState),
      ),
    );
  }
}
