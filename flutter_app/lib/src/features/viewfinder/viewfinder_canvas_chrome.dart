import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/focus_exposure_hud_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../rust/api.dart';
import '../../rust/api/capture/metadata_edit.dart'
    show inspectEncodedImageHeader;
import '../../rust/capture/header_inspect.dart' show EncodedImageHeaderInfo;
import '../../rust/scopes.dart';
import '../../services/hardware_camera_models.dart';
import '../scopes/histogram_painter.dart';
import '../scopes/scopes_hud_panel.dart';
import 'smooth_lens_crop_transform.dart';
import 'viewfinder_canvas_overlays.dart';
import 'viewfinder_rangefinder_top_plate.dart';

/// Shared geometry and chrome builders for `ViewfinderCanvas`.
abstract final class ViewfinderCanvasChrome {
  static final Expando<EncodedImageHeaderInfo> _headerInfoCache =
      Expando<EncodedImageHeaderInfo>('viewfinderHeaderInfo');

  static EncodedImageHeaderInfo _cachedImageHeader(Uint8List bytes) {
    final cached = _headerInfoCache[bytes];
    if (cached != null) {
      return cached;
    }
    final inspected = inspectEncodedImageHeader(photoBytes: bytes);
    _headerInfoCache[bytes] = inspected;
    return inspected;
  }

  /// Whether [counterRotationTurns] (the chrome counter-rotation for the capture
  /// orientation) describes a phone held sideways (an odd number of quarter turns).
  static bool isSidewaysCapture(double counterRotationTurns) =>
      (counterRotationTurns.abs() * 4).round().isOdd;

  /// Frame aspect (width / height) of the viewfinder for the active framing.
  ///
  /// Mirrors the Rust capture crop (`display_crop_rect`) so the framed preview is
  /// exactly what gets delivered: ordinary masks follow the long edge of the
  /// upright photo, while scope formats (≥ 2:1) always stay a horizontal band from
  /// the photographer's point of view — in a portrait-locked UI held sideways
  /// ([counterRotationTurns] an odd quarter turn) that band runs along the
  /// screen's long edge.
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
  }) {
    var resolvedWidth = frameWidth;
    var resolvedHeight = frameHeight;
    if ((resolvedWidth <= 0 || resolvedHeight <= 0) &&
        gradedBmpBytes != null &&
        gradedBmpBytes.isNotEmpty) {
      final hdr = _cachedImageHeader(gradedBmpBytes);
      if (hdr.width > 0 && hdr.height > 0) {
        resolvedWidth = hdr.width;
        resolvedHeight = hdr.height;
      }
    }

    var baseAspect = LayoutConstants.defaultSensorAspectRatio;
    if (!opticalAspectMaskInFullSensor &&
        framingViewMode == FramingViewMode.cropView &&
        framingAspectRatio != FramingAspectRatio.openGate &&
        framingAspectRatio.targetAspect > 0.0) {
      baseAspect = maskAspectForConstraints(
        constraints: constraints,
        framingAspectRatio: framingAspectRatio,
        counterRotationTurns: counterRotationTurns,
        frameWidth: resolvedWidth,
        frameHeight: resolvedHeight,
      );
    } else if (resolvedWidth > 0 && resolvedHeight > 0) {
      baseAspect = resolvedWidth / resolvedHeight;
    } else if (constraints != null &&
        constraints.hasBoundedWidth &&
        constraints.hasBoundedHeight &&
        constraints.maxWidth > constraints.maxHeight) {
      baseAspect = LayoutConstants.defaultSensorLandscapeAspectRatio;
    }
    if (desqueezeFactor != AnamorphicDesqueezeFactor.spherical1_0x) {
      baseAspect *= desqueezeFactor.factor;
    }
    return baseAspect;
  }

  /// Width / height of the [framingAspectRatio] mask inside a viewfinder box with
  /// [constraints] (see [effectiveFrameAspectRatioForConstraints]).
  static double maskAspectForConstraints({
    required BoxConstraints? constraints,
    required FramingAspectRatio framingAspectRatio,
    double counterRotationTurns = 0.0,
    int frameWidth = 0,
    int frameHeight = 0,
  }) {
    final bool isLandscapeBox;
    if (frameWidth > 0 &&
        frameHeight > 0 &&
        frameWidth != frameHeight &&
        !isSidewaysCapture(counterRotationTurns)) {
      isLandscapeBox = frameWidth > frameHeight;
    } else {
      isLandscapeBox =
          constraints != null &&
          constraints.hasBoundedWidth &&
          constraints.hasBoundedHeight &&
          constraints.maxWidth >= constraints.maxHeight;
    }
    final rawTarget = framingAspectRatio.targetAspect;
    final longShort = rawTarget < 1.0 ? 1.0 / rawTarget : rawTarget;
    final isScopeFormat = longShort >= LayoutConstants.scopeFormatMinAspect;
    final bool wide;
    if (isScopeFormat) {
      // Horizontal for the photographer: along the box width unless a portrait box is
      // held sideways, where the photographer's horizontal is the box height.
      wide = isLandscapeBox || !isSidewaysCapture(counterRotationTurns);
    } else {
      wide = isLandscapeBox;
    }
    return wide ? longShort : 1.0 / longShort;
  }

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
  }) {
    final isVertical = axis == Axis.vertical;
    return Flex(
      key: FilmicViewfinderKeys.viewfinderBelowFrameChrome,
      direction: axis,
      mainAxisSize: MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: <Widget>[
        if (dofBadge case final Widget badge) ...<Widget>[
          badge,
          if (onSelectStop != null)
            SizedBox(
              width: isVertical ? 0.0 : LayoutConstants.space4,
              height: isVertical ? LayoutConstants.space4 : 0.0,
            ),
        ],
        if (onSelectStop case final ValueChanged<LensRoute> select)
          Flexible(
            child: FloatingFocalLengthSelector(
              stops: focalStops,
              activeStop: activeStop,
              onSelectStop: select,
              apertureForStop: apertureForStop,
              counterRotationTurns: counterRotationTurns,
              axis: axis,
              hasCalibratedFocalLength: hasCalibratedFocalLength,
              mainBaseFocalMm: mainBaseFocalMm,
            ),
          ),
      ],
    );
  }

  static Widget buildBottomAlignedFrameWithTopPlate({
    required Widget clippedFrame,
    required FrameScopes? scopes,
    LensRoute? activeStop,
    double? apertureFNumber,
    bool? showRangefinderHistogram,
    bool showLiveScopes = false,
    VoidCallback? onToggleRangefinderHistogram,
  }) {
    return Column(
      mainAxisAlignment: MainAxisAlignment.end,
      children: <Widget>[
        Expanded(
          child: ViewfinderRangefinderTopPlateBand(
            activeStop: activeStop,
            apertureFNumber: apertureFNumber,
            scopes: scopes,
            showHistogramMode: showRangefinderHistogram,
            showLiveScopes: showLiveScopes,
            onToggleMode: onToggleRangefinderHistogram,
          ),
        ),
        clippedFrame,
      ],
    );
  }
}

/// Top-left viewfinder overlays (A/B split `Before` pill and false-color IRE legend).
class ViewfinderTopLeftOverlays extends StatelessWidget {
  const ViewfinderTopLeftOverlays({
    super.key,
    required this.falseColorEnabled,
    required this.splitCompareEnabled,
    required this.holdingOriginalCompare,
    this.beforeCompareLabel,
    this.showBeforeComparePill = true,
    this.overlaySafeInsets = EdgeInsets.zero,
    this.clearBrightlineBrackets = true,
  });

  final bool falseColorEnabled;
  final bool splitCompareEnabled;
  final bool holdingOriginalCompare;
  final String? beforeCompareLabel;
  final bool showBeforeComparePill;
  final EdgeInsets overlaySafeInsets;
  final bool clearBrightlineBrackets;

  @override
  Widget build(BuildContext context) {
    final showBeforePill =
        showBeforeComparePill &&
        (splitCompareEnabled || holdingOriginalCompare);
    if (!falseColorEnabled && !showBeforePill) {
      return const SizedBox.shrink();
    }
    final horizontalInset = clearBrightlineBrackets
        ? LayoutConstants.viewfinderCornerOverlayHorizontalInset
        : LayoutConstants.space28;
    final topInset = clearBrightlineBrackets
        ? LayoutConstants.viewfinderCornerOverlayTopInset
        : LayoutConstants.space28;
    return Positioned(
      left: horizontalInset + overlaySafeInsets.left,
      top: topInset + overlaySafeInsets.top,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          if (showBeforePill)
            ViewfinderCurtainPill(
              label:
                  beforeCompareLabel ??
                  StringConstants.splitCompareUngradedLabel,
              isHighlighted: holdingOriginalCompare,
            ),
          if (showBeforePill && falseColorEnabled)
            const SizedBox(height: LayoutConstants.space6),
          if (falseColorEnabled) const CompactIreLegendPill(),
        ],
      ),
    );
  }
}

/// Top-right viewfinder overlays (A/B split active stock pill and corner mini-histogram).
///
/// The corner mini-histogram is automatically suppressed whenever
/// [ScopesHudPanel] or [ViewfinderRangefinderTopPlateBand]'s histogram is
/// already visible so two histograms never appear simultaneously.
class ViewfinderTopRightOverlays extends StatelessWidget {
  const ViewfinderTopRightOverlays({
    super.key,
    required this.splitCompareEnabled,
    required this.holdingOriginalCompare,
    required this.showMiniHistogram,
    required this.stockCode,
    this.stockName,
    this.afterCompareLabel,
    this.isRecipeModified = false,
    this.scopes,
    this.overlaySafeInsets = EdgeInsets.zero,
    this.clearBrightlineBrackets = true,
    this.suppressMiniHistogram = false,
  });

  /// Resolves the right-side A/B split curtain pill label so neutral/default
  /// `Standard` displays `After` instead of misleadingly labeling heavily
  /// graded output `Standard`, while modified named stocks show `<Stock> · Edited`.
  static String resolveAfterCompareLabel({
    required String stockCode,
    String? stockName,
    String? explicitLabel,
    bool isRecipeModified = false,
  }) {
    if (explicitLabel != null && explicitLabel.isNotEmpty) {
      return explicitLabel;
    }
    final raw = (stockName ?? stockCode).trim();
    if (raw.isEmpty || raw == S92UiPolishStrings.standardStockCanonicalName) {
      return S92UiPolishStrings.splitCompareAfterLabel;
    }
    return isRecipeModified
        ? '$raw${S92UiPolishStrings.splitCompareEditedSuffix}'
        : raw;
  }

  static final Listenable _externalHistogramActivity =
      Listenable.merge(<Listenable>[
        ScopesHudPanel.openLivePanelCount,
        ViewfinderRangefinderTopPlateBand.activeHistogramCount,
      ]);

  final bool splitCompareEnabled;
  final bool holdingOriginalCompare;
  final bool showMiniHistogram;
  final String stockCode;
  final String? stockName;
  final String? afterCompareLabel;
  final bool isRecipeModified;
  final FrameScopes? scopes;
  final EdgeInsets overlaySafeInsets;
  final bool clearBrightlineBrackets;
  final bool suppressMiniHistogram;

  @override
  Widget build(BuildContext context) {
    final showRightStockPill = splitCompareEnabled && !holdingOriginalCompare;
    final canConsiderMiniHistogram =
        showMiniHistogram && !suppressMiniHistogram && scopes != null;
    if (!showRightStockPill && !canConsiderMiniHistogram) {
      return const SizedBox.shrink();
    }
    return ListenableBuilder(
      listenable: _externalHistogramActivity,
      builder: (context, _) {
        final hasPrimaryHistogramVisible =
            ScopesHudPanel.openLivePanelCount.value > 0 ||
            ViewfinderRangefinderTopPlateBand.activeHistogramCount.value > 0;
        final effectiveMiniHistogram =
            canConsiderMiniHistogram && !hasPrimaryHistogramVisible;
        if (!showRightStockPill && !effectiveMiniHistogram) {
          return const SizedBox.shrink();
        }
        final useBracketClearance =
            clearBrightlineBrackets || effectiveMiniHistogram;
        final horizontalInset = useBracketClearance
            ? LayoutConstants.viewfinderCornerOverlayHorizontalInset
            : LayoutConstants.space28;
        final topInset = useBracketClearance
            ? LayoutConstants.viewfinderCornerOverlayTopInset
            : LayoutConstants.space28;
        return Positioned(
          right: horizontalInset + overlaySafeInsets.right,
          top: topInset + overlaySafeInsets.top,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.end,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              if (showRightStockPill)
                ViewfinderCurtainPill(
                  label: resolveAfterCompareLabel(
                    stockCode: stockCode,
                    stockName: stockName,
                    explicitLabel: afterCompareLabel,
                    isRecipeModified: isRecipeModified,
                  ),
                ),
              if (showRightStockPill && effectiveMiniHistogram)
                const SizedBox(height: LayoutConstants.space6),
              if (effectiveMiniHistogram)
                Container(
                  key: FilmicViewfinderKeys.viewfinderCornerMiniHistogram,
                  width: LayoutConstants.miniHistogramWidth,
                  height: LayoutConstants.miniHistogramHeight,
                  padding: const EdgeInsets.all(LayoutConstants.space4),
                  decoration: BoxDecoration(
                    color: FilmicColors.obsidianChassis.withValues(
                      alpha: LayoutConstants.miniHistogramBgAlpha,
                    ),
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.radiusSmall,
                    ),
                  ),
                  child: RepaintBoundary(
                    child: CustomPaint(
                      painter: HistogramPainter(scopes: scopes!),
                      child: const SizedBox.expand(),
                    ),
                  ),
                ),
            ],
          ),
        );
      },
    );
  }
}

/// Over-frame bottom chrome capsule containing the DoF badge and focal-length selector.
class ViewfinderOverlayBottomChrome extends StatelessWidget {
  const ViewfinderOverlayBottomChrome({
    super.key,
    required this.overlayBottomInset,
    required this.focalStops,
    required this.activeStop,
    required this.onSelectStop,
    this.dofBadge,
    this.apertureForStop,
    this.counterRotationTurns = 0.0,
    this.hasCalibratedFocalLength = true,
    this.mainBaseFocalMm,
  });

  final double overlayBottomInset;
  final Widget? dofBadge;
  final List<LensRoute> focalStops;
  final LensRoute? activeStop;
  final ValueChanged<LensRoute>? onSelectStop;
  final double? Function(LensRoute stop)? apertureForStop;
  final double counterRotationTurns;
  final bool hasCalibratedFocalLength;
  final double? mainBaseFocalMm;

  @override
  Widget build(BuildContext context) {
    final pillRadius = BorderRadius.circular(LayoutConstants.radiusPill);
    return Positioned(
      left: LayoutConstants.space6,
      right: LayoutConstants.space6,
      bottom: LayoutConstants.space12 + overlayBottomInset,
      child: Center(
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Container(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.viewfinderMatteOverlayAlpha,
              ),
              borderRadius: pillRadius,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                if (dofBadge case final Widget badge) badge,
                if (onSelectStop case final ValueChanged<LensRoute> select)
                  FloatingFocalLengthSelector(
                    stops: focalStops,
                    activeStop: activeStop,
                    onSelectStop: select,
                    apertureForStop: apertureForStop,
                    counterRotationTurns: counterRotationTurns,
                    hasCalibratedFocalLength: hasCalibratedFocalLength,
                    mainBaseFocalMm: mainBaseFocalMm,
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

typedef _DisplayedBmpFrameMeta = ({double bakedCrop, double? sensorEquivMm});

/// Renders a BMP preview frame with selfie horizontal mirroring and smooth focal-stop crop tweening.
class ViewfinderBmpFrame extends StatelessWidget {
  const ViewfinderBmpFrame({
    super.key,
    required this.bmpBytes,
    required this.lensFacing,
    required this.framingViewMode,
    required this.cropFactor,
    required this.frameCropFactor,
    this.activeStop,
    this.streamingSensorEquivalentFocalMm,
    this.instantCropTransition = false,
    this.enableImageCache = true,
  });

  final Uint8List bmpBytes;
  final CameraLensFacing lensFacing;
  final FramingViewMode framingViewMode;
  final double cropFactor;
  final double frameCropFactor;
  final LensRoute? activeStop;
  final double? streamingSensorEquivalentFocalMm;
  final bool instantCropTransition;
  final bool enableImageCache;

  @override
  Widget build(BuildContext context) {
    if (bmpBytes.isEmpty) {
      return const ColoredBox(color: FilmicColors.obsidianChassis);
    }
    return GaplessBmpImage(
      bmpBytes: bmpBytes,
      checkImageCache: enableImageCache,
      frameMetadata: (
        bakedCrop: frameCropFactor,
        sensorEquivMm: streamingSensorEquivalentFocalMm,
      ),
      frameBuilder: (context, child, displayedMetadata) {
        final meta = displayedMetadata is _DisplayedBmpFrameMeta
            ? displayedMetadata
            : (
                bakedCrop: frameCropFactor,
                sensorEquivMm: streamingSensorEquivalentFocalMm,
              );
        Widget image = child;
        if (lensFacing == CameraLensFacing.front) {
          image = Transform.flip(
            key: FilmicViewfinderKeys.viewfinderSelfieMirrorFlip,
            flipX: true,
            child: image,
          );
        }
        final effectiveSensorEquivMm = meta.sensorEquivMm;
        final desiredFocalMm =
            activeStop?.framedFocalMm ?? effectiveSensorEquivMm ?? 0.0;
        final double rawTargetCrop;
        if (activeStop != null &&
            effectiveSensorEquivMm != null &&
            effectiveSensorEquivMm > 0.0 &&
            desiredFocalMm > 0.0) {
          rawTargetCrop = desiredFocalMm / effectiveSensorEquivMm;
        } else {
          rawTargetCrop = cropFactor;
        }
        final targetScale = framingViewMode == FramingViewMode.cropView
            ? rawTargetCrop.clamp(
                LayoutConstants.unscaledCropFactor,
                LayoutConstants.maxViewfinderCropScale,
              )
            : LayoutConstants.unscaledCropFactor;
        return SmoothLensCropTransform(
          key: FilmicViewfinderKeys.viewfinderLensCropTween,
          targetFocalMm: desiredFocalMm,
          targetCropFactor: targetScale,
          frameCropFactor: meta.bakedCrop,
          streamingSensorEquivalentFocalMm: effectiveSensorEquivMm,
          framingViewMode: framingViewMode,
          duration: instantCropTransition
              ? Duration.zero
              : const Duration(
                  milliseconds: LayoutConstants.lensCropTransitionDurationMs,
                ),
          child: image,
        );
      },
    );
  }
}
