import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api.dart';
import '../../state/filmic_controller.dart';
import '../film_lab/film_lab_stock_banner.dart';
import 'shutter_control_deck.dart';
import 'video_recording_hud_bar.dart';
import 'viewfinder_bottom_deck.dart';
import 'viewfinder_canvas.dart';
import 'viewfinder_canvas_overlays.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_filter_strips.dart';
import 'viewfinder_grid_painter.dart';

part 'viewfinder_floating_side_controls_stack.dart';

/// Side-shutter landscape/tablet layout solver and viewfinder banner/filter
/// overlays extracted from `ViewfinderWorkspaceBuilders` for clean modularity.
abstract final class ViewfinderSideDockAndBanners {
  static const Alignment stockBannerAlignment = Alignment(
    0.0,
    LayoutConstants.stockBannerAlignmentY,
  );

  /// Vertical slot reserved at the frame bottom for the over-frame zoom chrome
  /// when the film sim or filter strip floats above it.
  static const double overFrameZoomReserveHeight =
      LayoutConstants.space12 +
      LayoutConstants.focalSelectorTrackHeight +
      LayoutConstants.space6;

  static Widget buildTabletSideZoomDock({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required Widget? dofBadge,
    bool showFrostedBacking = false,
  }) {
    return Builder(
      builder: (context) {
        final uiCounterRotationTurns =
            resolveViewfinderUiCounterRotationTurnsForContext(
              context,
              studioState,
            );
        final strip = ViewfinderCanvas.buildBelowFrameChromeStrip(
          dofBadge: dofBadge != null
              ? FittedBox(fit: BoxFit.scaleDown, child: dofBadge)
              : null,
          focalStops: studioState.focalStops,
          activeStop: studioState.activeLensRoute,
          onSelectStop: controller.selectFocalStop,
          apertureForStop: studioState.apertureFNumberForStop,
          counterRotationTurns: uiCounterRotationTurns,
          axis: Axis.vertical,
          hasCalibratedFocalLength: studioState.hasCalibratedFocalLength,
          mainBaseFocalMm: studioState.defaultFocalStop?.framedFocalMm,
        );
        return SizedBox(
          key: FilmicViewfinderKeys.viewfinderTabletSideZoomDock,
          width: AppConstants.sideZoomDockSlotWidth,
          child: showFrostedBacking
              ? FilmicFrostedOverlaySurface(
                  surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
                  useBlur: false,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space2,
                    vertical: LayoutConstants.space6,
                  ),
                  child: strip,
                )
              : Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space2,
                    vertical: LayoutConstants.space6,
                  ),
                  child: strip,
                ),
        );
      },
    );
  }

  static Widget buildTabletSideShutterStack({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required LiveViewfinderFrame? liveFrame,
    required double effectiveAspect,
    required bool showLiveScopes,
    required bool showToolsBar,
    required bool showManualDials,
    required bool showSideZoomDock,
    required Widget Function(
      bool externalBelowFrameChrome,
      double overlayBottomInset,
      EdgeInsets overlaySafeInsets,
    )
    viewfinderBuilder,
    required Widget sideShutter,
    required Widget? sideZoomDock,
    required Widget sideControls,
    bool showFormatSheet = false,
    bool isPhoneLandscapeDock = false,
    EdgeInsets safeInsets = EdgeInsets.zero,
  }) {
    return _FloatingSideControlsStack(
      constraints: constraints,
      studioState: studioState,
      liveFrame: liveFrame,
      effectiveAspect: effectiveAspect,
      showLiveScopes: showLiveScopes,
      showToolsBar: showToolsBar,
      showManualDials: showManualDials,
      showFormatSheet: showFormatSheet,
      showSideZoomDock: showSideZoomDock,
      viewfinderBuilder: viewfinderBuilder,
      sideShutter: sideShutter,
      sideZoomDock: sideZoomDock,
      sideControls: sideControls,
      isPhoneLandscapeDock: isPhoneLandscapeDock,
      safeInsets: safeInsets,
    );
  }

  static List<Widget> buildTopToastAndVideoHud({
    required BoxConstraints slotConstraints,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required String? stockBannerLabel,
    required bool isShutterSnapBadgeActive,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
    double? uiCounterRotationTurns,
  }) {
    final resolvedTurns =
        uiCounterRotationTurns ??
        resolveViewfinderUiCounterRotationTurns(
          captureOrientation: studioState.captureOrientation,
          displayRotationDegrees: studioState.displayRotationDegrees,
          viewportSize: slotConstraints.biggest,
        );
    final hasVideoHud = VideoRecordingHudBar.hasContent(studioState);
    final showRewindBanner =
        studioState.showRewindRollPromptBanner && !isShutterSnapBadgeActive;
    final rawCaptureFailure = studioState.captureStatus is CaptureStatusFailed
        ? studioState.captureStatus as CaptureStatusFailed
        : null;
    final captureFailure =
        (showRewindBanner &&
            rawCaptureFailure?.errorMessage ==
                StringConstants.rollFinishedRewindFirst)
        ? null
        : rawCaptureFailure;
    final showStockToast =
        !studioState.splitCompareEnabled &&
        !hasVideoHud &&
        !showRewindBanner &&
        captureFailure == null &&
        !isShutterSnapBadgeActive;
    final isLandscapeSlot =
        studioState.isLandscape ||
        (slotConstraints.maxWidth.isFinite &&
            slotConstraints.maxHeight.isFinite &&
            slotConstraints.maxWidth > slotConstraints.maxHeight);
    final rawVideoHudTop =
        overlaySafeInsets.top +
        LayoutConstants.rangefinderBrightlineInset +
        (isLandscapeSlot ? LayoutConstants.space6 : LayoutConstants.space8);
    final double videoHudTop = slotConstraints.maxHeight.isFinite
        ? rawVideoHudTop
              .clamp(
                0.0,
                math.max(
                  0.0,
                  slotConstraints.maxHeight -
                      LayoutConstants.minTouchTargetSize,
                ),
              )
              .toDouble()
        : rawVideoHudTop;
    final double rewindBannerTop = hasVideoHud
        ? videoHudTop + LayoutConstants.topAssistRowHeight
        : videoHudTop;
    final double errorBannerTop = showRewindBanner
        ? rewindBannerTop + LayoutConstants.topAssistRowHeight
        : rewindBannerTop;
    final Widget stockBanner = FilmLabStockBanner(
      bannerKey: FilmicViewfinderKeys.viewfinderStockBanner,
      alignment: stockBannerAlignment,
      activePreset: studioState.activeStockPreset,
      counterRotationTurns: resolvedTurns,
      bannerLabel: showStockToast && stockBannerLabel != null
          ? studioState.activeStockPreset.name
          : null,
    );
    return <Widget>[
      if (overlaySafeInsets != EdgeInsets.zero)
        Padding(
          padding: EdgeInsets.only(
            left: overlaySafeInsets.left,
            top: overlaySafeInsets.top,
            right: overlaySafeInsets.right,
          ),
          child: stockBanner,
        )
      else
        stockBanner,
      if (hasVideoHud && !isShutterSnapBadgeActive)
        Positioned(
          top: videoHudTop,
          left:
              LayoutConstants.rangefinderBrightlineInset +
              LayoutConstants.space8 +
              overlaySafeInsets.left,
          right:
              LayoutConstants.rangefinderBrightlineInset +
              LayoutConstants.space8 +
              overlaySafeInsets.right,
          child: Center(
            child: VideoRecordingHudBar(
              studioState: studioState,
              controller: controller,
            ),
          ),
        ),
      if (showRewindBanner)
        Positioned(
          top: rewindBannerTop,
          left: LayoutConstants.space12 + overlaySafeInsets.left,
          right: LayoutConstants.space12 + overlaySafeInsets.right,
          child: Center(
            child: ViewfinderRewindRollBanner(
              rollCounterLabel:
                  '${studioState.filmRollSession.exposuresTaken}${StringConstants.rollCounterCapacitySeparator}${studioState.filmRollSession.capacity.exposures}',
              counterRotationTurns: resolvedTurns,
              onRewindAndLoadNewRoll: () =>
                  unawaited(controller.rewindAndLoadNewRoll()),
              onDismiss: controller.dismissRewindRollPromptBanner,
            ),
          ),
        ),
      if (captureFailure != null && !isShutterSnapBadgeActive)
        Positioned(
          top: errorBannerTop,
          left: LayoutConstants.space16 + overlaySafeInsets.left,
          right: LayoutConstants.space16 + overlaySafeInsets.right,
          child: Center(
            child: MouseRegion(
              cursor: SystemMouseCursors.click,
              child: GestureDetector(
                key: FilmicViewfinderKeys.viewfinderCaptureErrorBanner,
                behavior: HitTestBehavior.opaque,
                onTap: controller.clearFailedCaptureStatus,
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: FilmicColors.obsidianChassis.withValues(
                      alpha: LayoutConstants.frostedOverlaySurfaceAlpha,
                    ),
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.radiusPill,
                    ),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space12,
                      vertical: LayoutConstants.space6,
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        const HudAuxiliaryVectorIcon(
                          kind: HudAuxiliaryVectorKind.alertTriangle,
                          size: LayoutConstants.space14,
                          color: FilmicColors.safelightRedAccent,
                        ),
                        const SizedBox(width: LayoutConstants.space6),
                        Flexible(
                          child: Text(
                            FilmicErrorSanitizer.sanitize(
                              captureFailure.errorMessage,
                            ),
                            textAlign: TextAlign.center,
                            maxLines:
                                LayoutConstants.captureErrorBannerMaxLines,
                            overflow: TextOverflow.ellipsis,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: FilmicColors.silverHalidePrimary,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
    ];
  }

  static double _computeActiveCropBottomInSlot({
    required BoxConstraints slotConstraints,
    required FilmicStudioState studioState,
    double? uiCounterRotationTurns,
  }) {
    final slotW = slotConstraints.maxWidth;
    final slotH = slotConstraints.maxHeight;
    if (!slotW.isFinite || !slotH.isFinite || slotW <= 0.0 || slotH <= 0.0) {
      return slotH;
    }
    final (rawW, rawH) = studioState.resolvedLiveViewfinderDimensions(
      studioState.effectiveLiveViewfinderFrame,
    );
    final sensorAspect = (rawW > 0 && rawH > 0)
        ? rawW / rawH
        : (slotW > slotH
              ? LayoutConstants.defaultSensorLandscapeAspectRatio
              : LayoutConstants.defaultSensorAspectRatio);
    final frameW = math.min(slotW, slotH * sensorAspect);
    final frameH = sensorAspect > 0.0 ? frameW / sensorAspect : slotH;
    final frameTop = (slotH - frameH) * 0.5;
    final mask = studioState.isRecordingVideo
        ? FramingAspectRatio.openGate
        : studioState.activeRecipe.typedFramingMask;
    if (mask != FramingAspectRatio.openGate && mask.targetAspect > 0.0) {
      final resolvedTurns =
          uiCounterRotationTurns ??
          resolveViewfinderUiCounterRotationTurns(
            captureOrientation: studioState.captureOrientation,
            displayRotationDegrees: studioState.displayRotationDegrees,
            viewportSize: Size(slotW, slotH),
          );
      final innerAspect =
          ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
            constraints: BoxConstraints.tightFor(width: frameW, height: frameH),
            framingAspectRatio: mask,
            desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
            frameWidth: rawW,
            frameHeight: rawH,
            counterRotationTurns: resolvedTurns,
          );
      final frameAspect = frameH > 0.0 ? frameW / frameH : sensorAspect;
      final innerH = innerAspect > frameAspect ? frameW / innerAspect : frameH;
      return frameTop + (frameH + innerH) * 0.5;
    }
    return frameTop + frameH;
  }

  static List<Widget> buildFloatingFilterOverlays({
    required BoxConstraints slotConstraints,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required bool showManualDials,
    required bool overlayFilmStockStrip,
    required bool externalBelowFrameChrome,
    double overlayBottomInset = 0.0,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
    double? uiCounterRotationTurns,
  }) {
    if (showManualDials || studioState.effectiveLiveViewfinderFrame == null) {
      return const <Widget>[];
    }
    final hasMono = studioState.activeRecipe.monochromeMode;
    final hasIr =
        studioState.activeRecipe.typedInfraredMode != InfraredMode.none;
    if (!hasMono && !hasIr) {
      return const <Widget>[];
    }
    final slotH = slotConstraints.maxHeight;
    final minBottom =
        (overlayFilmStockStrip
            ? LayoutConstants.filmStockStripHeight + LayoutConstants.space8
            : LayoutConstants.space24) +
        overlayBottomInset +
        (!externalBelowFrameChrome ? overFrameZoomReserveHeight : 0.0);
    final activeCropBottom = _computeActiveCropBottomInSlot(
      slotConstraints: slotConstraints,
      studioState: studioState,
      uiCounterRotationTurns: uiCounterRotationTurns,
    );
    final totalStripsHeight =
        LayoutConstants.topAssistRowHeight +
        (hasMono && hasIr ? LayoutConstants.topAssistRowHeight : 0.0);
    final matteBelowCrop = slotH - activeCropBottom - overlayBottomInset;
    final double baseBottom;
    if (slotH.isFinite &&
        matteBelowCrop >= totalStripsHeight + LayoutConstants.space8) {
      // Center the glass-filter strip cleanly inside the lower matte band
      // below the crop border / center tick (12dp clearance when spacious,
      // 4dp clearance in compact matte bands).
      final cropClearance =
          matteBelowCrop >= totalStripsHeight + LayoutConstants.space16
          ? LayoutConstants.space12
          : LayoutConstants.space4;
      final maxBottomClearingCrop =
          slotH - activeCropBottom - totalStripsHeight - cropClearance;
      final centeredInMatte =
          overlayBottomInset + (matteBelowCrop - totalStripsHeight) * 0.5;
      baseBottom = centeredInMatte.clamp(
        overlayBottomInset + LayoutConstants.space4,
        math.max(
          overlayBottomInset + LayoutConstants.space4,
          maxBottomClearingCrop,
        ),
      );
    } else if (slotH.isFinite) {
      // Clear both bottom rangefinder corner L-brackets and the bottom-center
      // `┴` reticle tick (including any bottom gesture/safe inset inside the
      // open-gate frame) without encroaching into the lower-third rule line.
      final cropRelativeBottom =
          math.max(0.0, slotH - activeCropBottom) +
          overlaySafeInsets.bottom +
          LayoutConstants.viewfinderFilterStripOverFrameBottomInset;
      baseBottom = math.max(minBottom, cropRelativeBottom);
    } else {
      baseBottom = minBottom;
    }
    return <Widget>[
      if (hasMono)
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom:
              baseBottom + (hasIr ? LayoutConstants.topAssistRowHeight : 0.0),
          child: Center(
            child: MonoContrastFilterStrip(
              activeFilter: studioState.monoContrastFilter,
              onSelectFilter: controller.setMonoContrastFilter,
            ),
          ),
        ),
      if (hasIr)
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom: baseBottom,
          child: Center(
            child: InfraredFilterGlassStrip(
              activeMode: studioState.activeRecipe.typedInfraredMode,
              onSelectMode: controller.setInfraredMode,
            ),
          ),
        ),
    ];
  }
}
