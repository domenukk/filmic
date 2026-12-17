import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/studio_sideways_rotation_stage.dart';
import '../../rust/api.dart';
import '../../rust/scopes.dart';
import '../../services/hardware_camera_models.dart';
import 'focus_exposure_hud_overlay.dart';
import 'viewfinder_canvas_chrome.dart';
import 'viewfinder_canvas_overlays.dart';
import 'viewfinder_chrome_placement.dart';
import 'viewfinder_grid_painter.dart';
import 'viewfinder_rangefinder_top_plate.dart';

export 'viewfinder_canvas_chrome.dart';

const int _quarterTurnsPerRevolution = 4;

/// Full-bleed phone/tablet camera viewfinder viewport with aspect-accurate framing,
/// front-camera selfie horizontal mirroring, optional framing grid, electronic
/// horizon level, interactive A/B split curtain, floating focal-length pills,
/// and optional corner mini-histogram.
class ViewfinderCanvas extends StatelessWidget {
  const ViewfinderCanvas({
    super.key,
    required this.gradedBmpBytes,
    required this.ungradedBmpBytes,
    required this.gridMode,
    this.focalStops = const <LensRoute>[],
    this.activeStop,
    this.apertureForStop,
    this.hasCalibratedFocalLength = true,
    this.mainBaseFocalMm,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    required this.falseColorEnabled,
    required this.focusDistanceM,
    this.focusSharpnessScore = 0.0,
    required this.stockCode,
    required this.onUpdateSplitRatio,
    this.rangefinderPatch,
    this.framingViewMode = FramingViewMode.cropView,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.frameCropFactor = LayoutConstants.unscaledCropFactor,
    this.streamingSensorEquivalentFocalMm,
    this.lensFacing = CameraLensFacing.back,
    this.frameWidth = 0,
    this.frameHeight = 0,
    this.stockName,
    this.scopes,
    this.showMiniHistogram = false,
    this.showLevelIndicator = true,
    this.levelAngleDegrees = 0.0,
    this.horizonLevelMode = HorizonLevelMode.unavailable,
    this.isHorizonLevel = false,
    this.isHorizonLevelSettled = false,
    this.plumbXNorm = 0.0,
    this.plumbYNorm = 0.0,
    this.suppressLevelIndicator = false,
    this.framingAspectRatio = FramingAspectRatio.openGate,
    this.desqueezeFactor = AnamorphicDesqueezeFactor.spherical1_0x,
    this.onSelectStop,
    this.hudOverlayBuilder,
    this.dofBadge,
    this.tapFocusPointActive = false,
    this.focusLoupeActive = false,
    this.multiExposureOverlay,
    this.aspectRatioFrameKey,
    this.liveSurface,
    this.overlayBottomInset = 0.0,
    this.overlaySafeInsets = EdgeInsets.zero,
    this.interactiveSplitDrag = true,
    this.counterRotationTurns = 0.0,
    this.captureOrientation,
    this.displayRotationDegrees = 0,
    this.externalBelowFrameChrome = false,
    this.forceOverFrameChrome = false,
    this.pinFrameToTop = false,
    this.centerFrame = false,
    this.holdingOriginalCompare = false,
    this.beforeCompareLabel,
    this.isRecipeModified = false,
    this.suppressBeforeComparePill = false,
    this.instantCropTransition = false,
    this.onDragEvThirdStops,
    this.exposureBiasEv = 0.0,
    this.showRangefinderHistogram,
    this.showLiveScopes = false,
    this.onToggleRangefinderHistogram,
    this.opticalAspectMaskInFullSensor = false,
    this.contentScale = LayoutConstants.unscaledCropFactor,
    this.contentScaleAlignment = Alignment.center,
    this.imageQuarterTurns = 0,
    this.horizonOverlay,
  });

  /// Optional isolated `RepaintBoundary` leaf painting only the 60 Hz horizon /
  /// plumb spirit level so IMU updates never rebuild [ViewfinderCanvas].
  final Widget? horizonOverlay;

  /// Clockwise quarter turns applied strictly to the rendered image layers
  /// (bitmap frames and the live surface), leaving the split-compare curtain,
  /// framing mask, and corner badges in canvas coordinates.
  ///
  /// A host that rotates its whole stage (a portrait-locked phone held
  /// sideways) passes the opposite turns here so a live camera frame stays
  /// registered with the real world, together with [frameWidth] and
  /// [frameHeight] already swapped to the displayed orientation.
  final int imageQuarterTurns;

  /// Non-destructive zoom scale applied strictly to the rendered image layers
  /// (leaving split-compare divider, handle, and corner curtain badges unscaled).
  final double contentScale;

  /// Pan anchor alignment paired with [contentScale] (`Alignment(panX, panY)`).
  final Alignment contentScaleAlignment;

  /// When `true` (live Viewfinder and Film Lab live preview), keeps the outer
  /// canvas at full native sensor aspect ratio and paints a darkened optical
  /// rangefinder crop mask around any active [framingAspectRatio].
  final bool opticalAspectMaskInFullSensor;

  /// Optional controlled flag hiding the top-plate `HIST` toggle when full
  /// live scopes (`ScopesHudPanel`) are already open.
  final bool showLiveScopes;

  /// Optional rotation-aware EV brightness step callback invoked when swiping
  /// up/down on outer letterbox bars or the rangefinder top-plate area.
  final ValueChanged<int>? onDragEvThirdStops;

  /// Current exposure bias forwarded to the outer EV swipe region's `0 EV` detent.
  final double exposureBiasEv;

  /// Optional controlled histogram mode for [ViewfinderRangefinderTopPlateBand].
  final bool? showRangefinderHistogram;

  /// Optional callback when toggling [ViewfinderRangefinderTopPlateBand] mode.
  final VoidCallback? onToggleRangefinderHistogram;

  /// When `true` (e.g. during an active continuous pinch gesture), updates crop
  /// scale synchronously without the discrete lens-switch easing tween.
  final bool instantCropTransition;

  /// When `true`, the user is holding to preview 100% of the ungraded `Before`
  /// frame; hides the split divider line and the right-hand graded stock pill.
  final bool holdingOriginalCompare;

  /// Optional contextual label for the ungraded curtain side (e.g. `RAW` or `LOG`).
  final String? beforeCompareLabel;

  /// Whether the active recipe differs from its base film stock preset.
  final bool isRecipeModified;

  /// Suppresses the inert top-left `Before` pill when the parent stack renders
  /// an interactive baseline-switching pill in its exact slot.
  final bool suppressBeforeComparePill;

  /// Counter-rotation turns (`0.0`, `±0.25`, `0.5`) applied to focal-length
  /// lens pills and floating HUD badges when device orientation changes.
  final double counterRotationTurns;

  /// Optional physical gravity orientation forwarded to [ViewfinderGridPainter]
  /// for exact residual horizon calculation against [displayRotationDegrees].
  final CaptureOrientation? captureOrientation;

  /// Live OS display surface rotation (`0`, `90`, `180`, `270` CCW).
  final int displayRotationDegrees;

  /// When `true`, portrait/square frames (`aspect <= 1.0`) are pinned to
  /// `Alignment.topCenter` so bottom overlay sheets sit in the lower band
  /// without leaving dead black space above the image.
  final bool pinFrameToTop;

  /// When `true` (opt-in for Darkroom & Film Lab studios), unconditionally
  /// centers the frame across 100% of the viewport (`Alignment.center`) for
  /// both portrait/square (`aspect <= 1.0`) and landscape (`aspect > 1.0`)
  /// images while suppressing the rangefinder top-plate band.
  final bool centerFrame;

  /// When `true`, forces `ViewfinderChromePlacement.overFrame` even when free
  /// vertical space exists below the frame.
  final bool forceOverFrameChrome;

  /// When `true`, the caller (`ViewfinderWorkspace`) renders
  /// [buildBelowFrameChromeStrip] at the bottom of the control deck directly
  /// above `ShutterControlDeck` (closest to the thumb).
  final bool externalBelowFrameChrome;

  /// Whether [ViewfinderCanvas] registers its own horizontal drag recognizer
  /// for the A/B split curtain.
  final bool interactiveSplitDrag;

  /// GPU-rendered live surface replacing the BMP frames; it applies the selfie
  /// mirror, A/B split and crop zoom itself.
  final Widget? liveSurface;

  /// Extra bottom inset applied to over-frame bottom chrome when a compact
  /// bottom strip overlays the lower edge of the viewfinder slot.
  final double overlayBottomInset;

  /// Safe-area insets (status bar / display cutouts) intruding into the frame
  /// when full-screen content bleeds behind system bars.
  final EdgeInsets overlaySafeInsets;

  /// Depth-of-field badge shown with the lens pills.
  final Widget? dofBadge;

  /// Whether a tap AF/AE point is active; hides the static centre rangefinder
  /// patch so only one reticle shows.
  final bool tapFocusPointActive;

  /// Whether the manual-focus magnifier loupe is active; suppresses the
  /// coupled rangefinder patch and over-frame bottom lens chrome while active.
  final bool focusLoupeActive;

  final Key? aspectRatioFrameKey;
  final RangefinderPatchState? rangefinderPatch;
  final Uint8List gradedBmpBytes;
  final Uint8List ungradedBmpBytes;
  final ViewfinderGridMode gridMode;
  final List<LensRoute> focalStops;
  final LensRoute? activeStop;
  final double? Function(LensRoute stop)? apertureForStop;
  final bool hasCalibratedFocalLength;
  final double? mainBaseFocalMm;
  final FramingViewMode framingViewMode;
  final double cropFactor;
  final double frameCropFactor;
  final double? streamingSensorEquivalentFocalMm;
  final CameraLensFacing lensFacing;
  final int frameWidth;
  final int frameHeight;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final bool falseColorEnabled;
  final double focusDistanceM;
  final double focusSharpnessScore;
  final String stockCode;
  final String? stockName;
  final FrameScopes? scopes;
  final bool showMiniHistogram;
  final bool showLevelIndicator;
  final double levelAngleDegrees;
  final HorizonLevelMode horizonLevelMode;
  final bool isHorizonLevel;
  final bool isHorizonLevelSettled;
  final double plumbXNorm;
  final double plumbYNorm;
  final bool suppressLevelIndicator;
  final FramingAspectRatio framingAspectRatio;
  final AnamorphicDesqueezeFactor desqueezeFactor;
  final ValueChanged<double> onUpdateSplitRatio;
  final ValueChanged<LensRoute>? onSelectStop;
  final Widget Function(ViewfinderChromePlacement placement)? hudOverlayBuilder;
  final Widget? multiExposureOverlay;

  static double effectiveFrameAspectRatioForConstraints({
    BoxConstraints? constraints,
    FramingViewMode framingViewMode = FramingViewMode.cropView,
    FramingAspectRatio framingAspectRatio = FramingAspectRatio.openGate,
    AnamorphicDesqueezeFactor desqueezeFactor =
        AnamorphicDesqueezeFactor.spherical1_0x,
    int frameWidth = 0,
    int frameHeight = 0,
    Uint8List? gradedBmpBytes,
    double counterRotationTurns = 0.0,
    bool opticalAspectMaskInFullSensor = false,
  }) =>
      ViewfinderCanvasChrome.effectiveFrameAspectRatioForConstraints(
        constraints: constraints,
        framingViewMode: framingViewMode,
        framingAspectRatio: framingAspectRatio,
        desqueezeFactor: desqueezeFactor,
        frameWidth: frameWidth,
        frameHeight: frameHeight,
        gradedBmpBytes: gradedBmpBytes,
        counterRotationTurns: counterRotationTurns,
        opticalAspectMaskInFullSensor: opticalAspectMaskInFullSensor,
      );

  @override
  Widget build(BuildContext context) {
    return ViewfinderBrightnessSwipeRegion(
      onDragEvThirdStops: onDragEvThirdStops,
      exposureBiasEv: exposureBiasEv,
      counterRotationTurns: counterRotationTurns,
      child: ColoredBox(
        color: FilmicColors.obsidianChassis,
        child: LayoutBuilder(
          builder: (context, constraints) => _buildCanvasBody(constraints),
        ),
      ),
    );
  }

  double get _minBelowChromeHeight => !opticalAspectMaskInFullSensor &&
          framingAspectRatio == FramingAspectRatio.ratio1x1 &&
          framingViewMode == FramingViewMode.cropView
      ? LayoutConstants.viewfinderSquareBelowFrameChromeMinHeight
      : LayoutConstants.viewfinderBelowFrameChromeMinHeight;

  bool _canFitChromeBelowFrame({
    required BoxConstraints constraints,
    required double frameHeight,
  }) {
    final hasChrome = onSelectStop != null || dofBadge != null;
    return !forceOverFrameChrome &&
        (externalBelowFrameChrome ||
            (hasChrome &&
                constraints.hasBoundedWidth &&
                constraints.hasBoundedHeight &&
                constraints.maxHeight - frameHeight >= _minBelowChromeHeight));
  }

  Widget _buildCanvasBody(BoxConstraints constraints) {
    final aspect = this.effectiveFrameAspectRatioForConstraints(constraints);
    final frameWidth =
        math.min(constraints.maxWidth, constraints.maxHeight * aspect);
    final frameHeight = frameWidth / aspect;
    final chromeFitsBelowFrame = _canFitChromeBelowFrame(
      constraints: constraints,
      frameHeight: frameHeight,
    );
    final frame = _buildFrame(
      chromeFitsBelowFrame
          ? ViewfinderChromePlacement.belowFrame
          : ViewfinderChromePlacement.overFrame,
      aspect,
    );
    final clippedFrame = SizedBox(
      width: frameWidth,
      height: frameHeight,
      child: frame,
    );
    final canShowDirectTopPlate = _canFitRangefinderTopPlate(
      constraints,
      aspect,
      frameHeight,
    );
    if (!chromeFitsBelowFrame) {
      return _buildOverFrameLayout(
        frame: frame,
        clippedFrame: clippedFrame,
        aspect: aspect,
        canShowDirectTopPlate: canShowDirectTopPlate,
      );
    }
    if (externalBelowFrameChrome) {
      return _buildExternalBelowChromeLayout(
        clippedFrame: clippedFrame,
        aspect: aspect,
        canShowDirectTopPlate: canShowDirectTopPlate,
      );
    }
    return _buildInternalBelowChromeLayout(
      constraints: constraints,
      clippedFrame: clippedFrame,
      aspect: aspect,
      frameHeight: frameHeight,
    );
  }

  Widget _buildOverFrameLayout({
    required Widget frame,
    required Widget clippedFrame,
    required double aspect,
    required bool canShowDirectTopPlate,
  }) {
    if (centerFrame) {
      return Align(alignment: Alignment.center, child: frame);
    }
    if (forceOverFrameChrome && aspect <= 1.0) {
      if (canShowDirectTopPlate) {
        return _buildBottomAlignedFrameWithTopPlate(clippedFrame);
      }
      return Align(
        alignment: pinFrameToTop ? Alignment.topCenter : Alignment.bottomCenter,
        child: frame,
      );
    }
    if (pinFrameToTop && aspect <= 1.0) {
      return Align(alignment: Alignment.topCenter, child: frame);
    }
    return Align(alignment: Alignment.center, child: frame);
  }

  Widget _buildExternalBelowChromeLayout({
    required Widget clippedFrame,
    required double aspect,
    required bool canShowDirectTopPlate,
  }) {
    if (centerFrame) {
      return Align(alignment: Alignment.center, child: clippedFrame);
    }
    if (canShowDirectTopPlate) {
      return _buildBottomAlignedFrameWithTopPlate(clippedFrame);
    }
    return Align(
      alignment: aspect > 1.0
          ? Alignment.center
          : (pinFrameToTop ? Alignment.topCenter : Alignment.bottomCenter),
      child: clippedFrame,
    );
  }

  Widget _buildInternalBelowChromeLayout({
    required BoxConstraints constraints,
    required Widget clippedFrame,
    required double aspect,
    required double frameHeight,
  }) {
    if (centerFrame || aspect > 1.0) {
      return Column(
        children: <Widget>[
          Expanded(child: Center(child: clippedFrame)),
          _buildPaddedBelowFrameChrome(),
        ],
      );
    }
    final reservedBelowHeight = dofBadge != null && onSelectStop != null
        ? _minBelowChromeHeight
        : LayoutConstants.viewfinderSquareBelowFrameChromeMinHeight;
    final showTopPlateInColumn = _canFitRangefinderTopPlate(
      constraints,
      aspect,
      frameHeight + reservedBelowHeight,
    );
    return Column(
      mainAxisAlignment:
          pinFrameToTop ? MainAxisAlignment.start : MainAxisAlignment.end,
      children: <Widget>[
        if (showTopPlateInColumn)
          Expanded(
            child: ViewfinderRangefinderTopPlateBand(
              activeStop: activeStop,
              apertureFNumber: activeStop != null
                  ? apertureForStop?.call(activeStop!)
                  : null,
              scopes: scopes,
              showHistogramMode: showRangefinderHistogram,
              showLiveScopes: showLiveScopes,
              onToggleMode: onToggleRangefinderHistogram,
            ),
          ),
        clippedFrame,
        if (pinFrameToTop)
          Expanded(child: _buildPaddedBelowFrameChrome())
        else
          _buildPaddedBelowFrameChrome(),
      ],
    );
  }

  bool _canFitRangefinderTopPlate(
    BoxConstraints constraints,
    double aspect,
    double occupiedVerticalHeight,
  ) =>
      !centerFrame &&
      !pinFrameToTop &&
      aspect <= 1.0 &&
      constraints.hasBoundedHeight &&
      constraints.maxHeight - occupiedVerticalHeight >=
          LayoutConstants.rangefinderTopPlateMinBandHeight;

  Widget _buildBottomAlignedFrameWithTopPlate(Widget clippedFrame) =>
      ViewfinderCanvasChrome.buildBottomAlignedFrameWithTopPlate(
        clippedFrame: clippedFrame,
        activeStop: activeStop,
        apertureFNumber:
            activeStop != null ? apertureForStop?.call(activeStop!) : null,
        scopes: scopes,
        showRangefinderHistogram: showRangefinderHistogram,
        showLiveScopes: showLiveScopes,
        onToggleRangefinderHistogram: onToggleRangefinderHistogram,
      );

  Widget _buildPaddedBelowFrameChrome() => Padding(
        padding: const EdgeInsets.only(
          left: LayoutConstants.space2,
          right: LayoutConstants.space2,
          top: LayoutConstants.space4,
          bottom: LayoutConstants.space10,
        ),
        child: Align(
          alignment: Alignment.bottomCenter,
          child: _buildBelowFrameChrome(),
        ),
      );

  /// Builds the thumb-zone below-frame chrome bar (`Key('viewfinder_below_frame_chrome')`)
  /// pairing [dofBadge] with the device focal-stop selector.
  static Widget buildBelowFrameChromeStrip({
    required Widget? dofBadge,
    required List<LensRoute> focalStops,
    required LensRoute? activeStop,
    required ValueChanged<LensRoute>? onSelectStop,
    double? Function(LensRoute stop)? apertureForStop,
    double counterRotationTurns = 0.0,
    Axis axis = Axis.horizontal,
    bool hasCalibratedFocalLength = true,
    double? mainBaseFocalMm,
  }) =>
      ViewfinderCanvasChrome.buildBelowFrameChromeStrip(
        dofBadge: dofBadge,
        focalStops: focalStops,
        activeStop: activeStop,
        onSelectStop: onSelectStop,
        apertureForStop: apertureForStop,
        counterRotationTurns: counterRotationTurns,
        axis: axis,
        hasCalibratedFocalLength: hasCalibratedFocalLength,
        mainBaseFocalMm: mainBaseFocalMm,
      );

  Widget _buildBelowFrameChrome() => buildBelowFrameChromeStrip(
        dofBadge: dofBadge,
        focalStops: focalStops,
        activeStop: activeStop,
        onSelectStop: onSelectStop,
        apertureForStop: apertureForStop,
        counterRotationTurns: counterRotationTurns,
        hasCalibratedFocalLength: hasCalibratedFocalLength,
        mainBaseFocalMm: mainBaseFocalMm,
      );

  Widget _buildFrame(ViewfinderChromePlacement placement, double aspect) {
    final overlayChrome = placement == ViewfinderChromePlacement.overFrame;
    Widget frame = AspectRatio(
      key: FilmicViewfinderKeys.viewfinderAspectRatioFrame,
      aspectRatio: aspect,
      child: LayoutBuilder(
        builder: (context, frameConstraints) => MouseRegion(
          cursor: splitCompareEnabled && interactiveSplitDrag
              ? SystemMouseCursors.resizeLeftRight
              : MouseCursor.defer,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onHorizontalDragUpdate: splitCompareEnabled && interactiveSplitDrag
                ? (details) {
                    if (frameConstraints.maxWidth > 0) {
                      final next =
                          details.localPosition.dx / frameConstraints.maxWidth;
                      onUpdateSplitRatio(next);
                    }
                  }
                : null,
            child: ClipRect(
              child: Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  if (liveSurface case final Widget surface)
                    RepaintBoundary(child: _orientImageLayer(surface))
                  else ...<Widget>[
                    RepaintBoundary(
                        child: _buildScaledImageLayer(gradedBmpBytes)),
                    if (splitCompareEnabled)
                      ClipRect(
                        clipper: LeftCurtainClipper(
                          splitFraction: splitCompareRatio,
                        ),
                        child: RepaintBoundary(
                          child: _buildScaledImageLayer(
                            ungradedBmpBytes.isNotEmpty
                                ? ungradedBmpBytes
                                : gradedBmpBytes,
                          ),
                        ),
                      ),
                  ],
                  IgnorePointer(
                    child: RepaintBoundary(
                      child: CustomPaint(
                        painter: _buildGridPainter(
                          overlayChrome: overlayChrome,
                          sideOcclusion:
                              ViewfinderSideOverlayOcclusionScope.of(context),
                        ),
                      ),
                    ),
                  ),
                  if (horizonOverlay != null) horizonOverlay!,
                  ViewfinderTopLeftOverlays(
                    falseColorEnabled: falseColorEnabled,
                    splitCompareEnabled: splitCompareEnabled,
                    holdingOriginalCompare: holdingOriginalCompare,
                    beforeCompareLabel: beforeCompareLabel,
                    showBeforeComparePill: !suppressBeforeComparePill,
                    overlaySafeInsets: overlaySafeInsets,
                    clearBrightlineBrackets: onSelectStop != null ||
                        framingViewMode == FramingViewMode.frameLines,
                  ),
                  ViewfinderTopRightOverlays(
                    splitCompareEnabled: splitCompareEnabled,
                    holdingOriginalCompare: holdingOriginalCompare,
                    showMiniHistogram: showMiniHistogram,
                    stockCode: stockCode,
                    stockName: stockName,
                    isRecipeModified: isRecipeModified,
                    scopes: scopes,
                    overlaySafeInsets: overlaySafeInsets,
                    clearBrightlineBrackets: onSelectStop != null ||
                        framingViewMode == FramingViewMode.frameLines,
                  ),
                  if (hudOverlayBuilder case final build?)
                    ViewfinderOverlaySafeInsetsScope(
                      insets: overlaySafeInsets,
                      child: build(placement),
                    ),
                  if (overlayChrome &&
                      !focusLoupeActive &&
                      (onSelectStop != null || dofBadge != null))
                    ViewfinderOverlayBottomChrome(
                      overlayBottomInset: overlayBottomInset,
                      dofBadge: dofBadge,
                      focalStops: focalStops,
                      activeStop: activeStop,
                      onSelectStop: onSelectStop,
                      apertureForStop: apertureForStop,
                      counterRotationTurns: counterRotationTurns,
                      hasCalibratedFocalLength: hasCalibratedFocalLength,
                      mainBaseFocalMm: mainBaseFocalMm,
                    ),
                  if (multiExposureOverlay != null) multiExposureOverlay!,
                ],
              ),
            ),
          ),
        ),
      ),
    );
    if (aspectRatioFrameKey != null) {
      frame = KeyedSubtree(
        key: aspectRatioFrameKey,
        child: frame,
      );
    }
    return frame;
  }

  ViewfinderGridPainter _buildGridPainter({
    required bool overlayChrome,
    ViewfinderSideOverlayOcclusion sideOcclusion =
        ViewfinderSideOverlayOcclusion.none,
  }) {
    final bakedCrop =
        (liveSurface != null && framingViewMode == FramingViewMode.frameLines)
            ? LayoutConstants.unscaledCropFactor
            : frameCropFactor.clamp(
                LayoutConstants.unscaledCropFactor,
                LayoutConstants.maxViewfinderCropScale,
              );
    final residualCrop = (cropFactor / bakedCrop).clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxViewfinderCropScale,
    );
    final effectiveShowLevel = showLevelIndicator &&
        !suppressLevelIndicator &&
        !falseColorEnabled &&
        !splitCompareEnabled &&
        !holdingOriginalCompare &&
        (horizonLevelMode == HorizonLevelMode.horizon ||
            horizonLevelMode == HorizonLevelMode.dutchAngle ||
            horizonLevelMode == HorizonLevelMode.plumb);
    return ViewfinderGridPainter(
      gridMode: gridMode,
      framingViewMode: framingViewMode,
      cropFactor: residualCrop,
      focusDistanceM: focusDistanceM,
      rangefinderPatch: rangefinderPatch,
      showRangefinderBrightlines:
          onSelectStop != null || framingViewMode == FramingViewMode.frameLines,
      showBottomCenterTick:
          !(overlayChrome && !focusLoupeActive && onSelectStop != null),
      showCoupledRangefinderPatch: !tapFocusPointActive &&
          !focusLoupeActive &&
          !falseColorEnabled &&
          !splitCompareEnabled,
      splitCompareEnabled: splitCompareEnabled && !holdingOriginalCompare,
      splitCompareRatio: splitCompareRatio,
      showLevel: effectiveShowLevel,
      rollAngleDegrees: levelAngleDegrees,
      horizonLevelMode: horizonLevelMode,
      isHorizonLevel: isHorizonLevel,
      isHorizonLevelSettled: isHorizonLevelSettled,
      plumbXNorm: plumbXNorm,
      plumbYNorm: plumbYNorm,
      baseOrientationTurns: counterRotationTurns,
      captureOrientation: captureOrientation,
      displayRotationDegrees: displayRotationDegrees,
      framingAspectRatio: framingAspectRatio,
      desqueezeFactor: desqueezeFactor,
      opticalAspectMaskInFullSensor: opticalAspectMaskInFullSensor,
      visibleBottomInset: overlayBottomInset,
      visibleLeftInset: sideOcclusion.leftInset,
      visibleRightInset: sideOcclusion.rightInset,
      visibleSideInsetTop: sideOcclusion.bandTop,
      visibleSideInsetBottom: sideOcclusion.bandBottom,
      visibleSafeInsets: overlaySafeInsets,
    );
  }

  Widget _buildScaledImageLayer(Uint8List bmpBytes) {
    final frame = _orientImageLayer(_buildBmpFrame(bmpBytes));
    final hasReframe =
        (contentScale - LayoutConstants.unscaledCropFactor).abs() >
            LayoutConstants.fineFloatComparisonEpsilon;
    if (!hasReframe) {
      return frame;
    }
    return ClipRect(
      child: Transform.scale(
        scale: contentScale,
        alignment: contentScaleAlignment,
        child: frame,
      ),
    );
  }

  /// Applies [imageQuarterTurns] to one image layer.
  Widget _orientImageLayer(Widget layer) =>
      imageQuarterTurns % _quarterTurnsPerRevolution == 0
          ? layer
          : StudioSidewaysWorldLockedBox(
              rotatedBoxKey: FilmicViewfinderKeys.viewfinderImageOrientationBox,
              quarterTurns: imageQuarterTurns,
              child: layer,
            );

  Widget _buildBmpFrame(Uint8List bmpBytes) => ViewfinderBmpFrame(
        bmpBytes: bmpBytes,
        lensFacing: lensFacing,
        framingViewMode: framingViewMode,
        cropFactor: cropFactor,
        frameCropFactor: frameCropFactor,
        activeStop: activeStop,
        streamingSensorEquivalentFocalMm: streamingSensorEquivalentFocalMm,
        instantCropTransition: instantCropTransition,
        enableImageCache: onSelectStop == null,
      );
}

/// Instance convenience accessors delegating to
/// [ViewfinderCanvas.effectiveFrameAspectRatioForConstraints].
extension ViewfinderCanvasAspectX on ViewfinderCanvas {
  double effectiveFrameAspectRatioForConstraints([
    BoxConstraints? constraints,
  ]) =>
      ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
        constraints: constraints,
        framingViewMode: framingViewMode,
        framingAspectRatio: framingAspectRatio,
        desqueezeFactor: desqueezeFactor,
        frameWidth: frameWidth,
        frameHeight: frameHeight,
        gradedBmpBytes: gradedBmpBytes,
        counterRotationTurns: counterRotationTurns,
        opticalAspectMaskInFullSensor: opticalAspectMaskInFullSensor,
      );

  double get effectiveFrameAspectRatio =>
      effectiveFrameAspectRatioForConstraints();
}
