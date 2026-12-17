import 'dart:typed_data';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/layout/studio_stage_geometry.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../../state/filmic_controller.dart';

/// Narrow leaf [ConsumerWidget] wrapping [DarkroomOneToOneLoupeOverlay] so
/// 60–120 Hz loupe position drags and async full-res ROI completions rebuild
/// ONLY this overlay with zero parent workspace rebuilds.
class DarkroomOneToOneLoupeConsumer extends ConsumerWidget {
  const DarkroomOneToOneLoupeConsumer({
    super.key,
    required this.previewBmpBytes,
    this.fullResRoiListenable,
    this.fullResRoiCrop,
    this.suppressFullResRoi = false,
    this.frameAspectRatio = 1.0,
    this.nativeImageWidth = 0,
    this.nativeImageHeight = 0,
    this.isChromeHidden = true,
    this.viewportQuarterTurns = 0,
    this.imageQuarterTurns = 0,
  });

  final Uint8List previewBmpBytes;
  final ValueListenable<LoupeRoiCropResult?>? fullResRoiListenable;
  final LoupeRoiCropResult? fullResRoiCrop;
  final bool suppressFullResRoi;
  final double frameAspectRatio;
  final int nativeImageWidth;
  final int nativeImageHeight;
  final bool isChromeHidden;
  final int viewportQuarterTurns;

  /// See [DarkroomOneToOneLoupeOverlay.imageQuarterTurns].
  final int imageQuarterTurns;

  Widget _buildOverlay(Offset normalizedPosition, LoupeRoiCropResult? roi) {
    return DarkroomOneToOneLoupeOverlay(
      normalizedPosition: normalizedPosition,
      previewBmpBytes: previewBmpBytes,
      fullResRoiCrop: suppressFullResRoi ? null : roi,
      frameAspectRatio: frameAspectRatio,
      nativeImageWidth: nativeImageWidth,
      nativeImageHeight: nativeImageHeight,
      isChromeHidden: isChromeHidden,
      viewportQuarterTurns: viewportQuarterTurns,
      imageQuarterTurns: imageQuarterTurns,
    );
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final normalizedPosition = ref.watch(
      filmicStudioControllerProvider.select(
        (s) => s.focusExposureHud.darkroomLoupeNormalized,
      ),
    );
    final listenable = fullResRoiListenable;
    if (listenable == null) {
      return _buildOverlay(normalizedPosition, fullResRoiCrop);
    }
    return ValueListenableBuilder<LoupeRoiCropResult?>(
      valueListenable: listenable,
      builder: (context, liveRoi, _) =>
          _buildOverlay(normalizedPosition, liveRoi ?? fullResRoiCrop),
    );
  }
}

/// Darkroom 1:1 100% inspection loupe overlay rendered on press-and-hold (`S5`).
///
/// Renders a true native-resolution ROI pixel crop ([fullResRoiCrop]) when
/// available, seamlessly falling back to the magnified [previewBmpBytes] while
/// the full-resolution crop develops off the UI thread.
class DarkroomOneToOneLoupeOverlay extends StatelessWidget {
  const DarkroomOneToOneLoupeOverlay({
    super.key = FilmicDarkroomKeys.darkroomOneToOneLoupeOverlay,
    required this.normalizedPosition,
    required this.previewBmpBytes,
    this.fullResRoiCrop,
    this.frameAspectRatio = 1.0,
    this.nativeImageWidth = 0,
    this.nativeImageHeight = 0,
    this.isChromeHidden = true,
    this.viewportQuarterTurns = 0,
    this.imageQuarterTurns = 0,
  });

  final Offset normalizedPosition;
  final Uint8List previewBmpBytes;
  final LoupeRoiCropResult? fullResRoiCrop;
  final double frameAspectRatio;
  final int nativeImageWidth;
  final int nativeImageHeight;
  final bool isChromeHidden;
  final int viewportQuarterTurns;

  /// Clockwise quarter turns from the [previewBmpBytes] buffer to how the
  /// image is displayed (a live frame turned back inside a rotated stage).
  /// [frameAspectRatio] is the displayed aspect.
  final int imageQuarterTurns;

  static const double _loupeEnterInitialScale = 0.85;
  static const double _loupeScaleSpan = 0.15;
  static const double _loupeBaseOpacity = 0.72;
  static const double _loupeOpacitySpan = 0.28;
  static const Duration _loupeEnterDuration = Duration(milliseconds: 150);

  static double get _innerLoupeDiameter =>
      LayoutConstants.darkroomLoupeDiameter -
      2.0 * LayoutConstants.darkroomLoupeRingBorderWidth;

  /// Inner loupe edge diameter in logical pixels, exported for ROI crop sizing.
  static double get innerLoupeDiameterLogicalPx => _innerLoupeDiameter;

  /// Canonical flag determining whether both the magnified preview loupe and
  /// the async native 1:1 Rust ROI crop center inside `previewArea` bounds
  /// instead of subtracting portrait bottom chrome clearance.
  static bool resolveLoupeChromeHidden({
    required bool isChromeHidden,
    required bool expandStageWhenChromeHidden,
    required bool centerInAvailableBounds,
  }) =>
      (isChromeHidden && expandStageWhenChromeHidden) ||
      centerInAvailableBounds;

  /// Maps a viewport-normalized touch coordinate into image-normalized `[0, 1]`
  /// space matching the staged Darkroom photo rect.
  static Offset resolveImageNormalizedPosition({
    required Offset viewportNormalized,
    required Size viewportSize,
    required double frameAspectRatio,
    required bool isChromeHidden,
  }) {
    final w = viewportSize.width > 0.0
        ? viewportSize.width
        : LayoutConstants.darkroomFallbackViewportWidth;
    final h = viewportSize.height > 0.0
        ? viewportSize.height
        : LayoutConstants.darkroomFallbackViewportHeight;
    final px = viewportNormalized.dx * w;
    final py = viewportNormalized.dy * h;
    final ar = frameAspectRatio > 0.0 ? frameAspectRatio : 1.0;
    final Rect contentRect;
    if (isChromeHidden) {
      final viewportRect = Rect.fromLTWH(0.0, 0.0, w, h);
      final fitW = ar > w / h ? w : h * ar;
      final fitH = ar > w / h ? w / ar : h;
      contentRect = Rect.fromCenter(
        center: viewportRect.center,
        width: fitW,
        height: fitH,
      );
    } else {
      contentRect =
          StudioStageGeometry.solve(Size(w, h)).contentRectForAspect(ar);
    }
    final normX = contentRect.width > 0.0
        ? ((px - contentRect.left) / contentRect.width).clamp(0.0, 1.0)
        : 0.5;
    final normY = contentRect.height > 0.0
        ? ((py - contentRect.top) / contentRect.height).clamp(0.0, 1.0)
        : 0.5;
    return Offset(normX, normY);
  }

  static double _clampLoupeOrigin(
    double centerCoord,
    double viewportSpan,
    double edgeInset,
  ) {
    final maxOrigin =
        (viewportSpan - LayoutConstants.darkroomLoupeDiameter - edgeInset)
            .clamp(edgeInset, double.infinity);
    return (centerCoord - LayoutConstants.darkroomLoupeDiameter * 0.5)
        .clamp(edgeInset, maxOrigin);
  }

  ({
    double left,
    double top,
    double imageWidth,
    double imageHeight,
    double translateX,
    double translateY,
  }) _calculateGeometry(
    BoxConstraints constraints,
    double devicePixelRatio,
  ) {
    final w = constraints.maxWidth > 0
        ? constraints.maxWidth
        : LayoutConstants.darkroomFallbackViewportWidth;
    final h = constraints.maxHeight > 0
        ? constraints.maxHeight
        : LayoutConstants.darkroomFallbackViewportHeight;

    final edgeInset = viewportQuarterTurns != 0
        ? LayoutConstants.space16
        : LayoutConstants.darkroomLoupeEdgeInset;
    final yOffset =
        normalizedPosition.dy <= LayoutConstants.darkroomLoupeFlipThresholdY
            ? LayoutConstants.darkroomLoupeOffsetDy
            : -LayoutConstants.darkroomLoupeOffsetDy;

    final px = normalizedPosition.dx * w;
    final py = normalizedPosition.dy * h;
    final left = _clampLoupeOrigin(px, w, edgeInset);
    final top = _clampLoupeOrigin(py + yOffset, h, edgeInset);

    final ar = frameAspectRatio > 0 ? frameAspectRatio : 1.0;
    final Rect contentRect;
    if (isChromeHidden) {
      final viewportRect = Rect.fromLTWH(0.0, 0.0, w, h);
      final fitW = ar > w / h ? w : h * ar;
      final fitH = ar > w / h ? w / ar : h;
      contentRect = Rect.fromCenter(
        center: viewportRect.center,
        width: fitW,
        height: fitH,
      );
    } else {
      contentRect =
          StudioStageGeometry.solve(Size(w, h)).contentRectForAspect(ar);
    }
    final imageNorm = resolveImageNormalizedPosition(
      viewportNormalized: normalizedPosition,
      viewportSize: Size(w, h),
      frameAspectRatio: ar,
      isChromeHidden: isChromeHidden,
    );
    final normInImageX = imageNorm.dx;
    final normInImageY = imageNorm.dy;

    final dpr = devicePixelRatio > 0.0 ? devicePixelRatio : 1.0;
    final double imageWidth;
    final double imageHeight;
    if (nativeImageWidth > 0 && nativeImageHeight > 0) {
      // Exact 1:1 native pixel mapping: 1 native pixel = 1 physical display pixel.
      imageWidth = nativeImageWidth / dpr;
      imageHeight = nativeImageHeight / dpr;
    } else {
      imageWidth =
          contentRect.width * LayoutConstants.darkroomLoupeMagnificationScale;
      imageHeight =
          contentRect.height * LayoutConstants.darkroomLoupeMagnificationScale;
    }
    final innerHalf = _innerLoupeDiameter * 0.5;
    final translateX = innerHalf - normInImageX * imageWidth;
    final translateY = innerHalf - normInImageY * imageHeight;

    return (
      left: left,
      top: top,
      imageWidth: imageWidth,
      imageHeight: imageHeight,
      translateX: translateX,
      translateY: translateY,
    );
  }

  Widget _buildMagnifiedView({
    required double imageWidth,
    required double imageHeight,
    required double translateX,
    required double translateY,
    required double devicePixelRatio,
  }) {
    final roi = fullResRoiCrop;
    final hasNativeRoi = roi != null &&
        roi.bmpBytes.isNotEmpty &&
        roi.width > 0 &&
        roi.height > 0;
    final dpr = devicePixelRatio > 0.0 ? devicePixelRatio : 1.0;
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        if (hasNativeRoi)
          Center(
            child: OverflowBox(
              maxWidth: double.infinity,
              maxHeight: double.infinity,
              child: SizedBox(
                width: roi.width / dpr,
                height: roi.height / dpr,
                child: GaplessBmpImage(
                  bmpBytes: roi.bmpBytes,
                  fit: BoxFit.fill,
                  filterQuality: FilterQuality.none,
                  checkImageCache: false,
                ),
              ),
            ),
          )
        else if (previewBmpBytes.isNotEmpty)
          OverflowBox(
            alignment: Alignment.topLeft,
            minWidth: imageWidth,
            maxWidth: imageWidth,
            minHeight: imageHeight,
            maxHeight: imageHeight,
            child: Transform.translate(
              offset: Offset(translateX, translateY),
              child: SizedBox(
                width: imageWidth,
                height: imageHeight,
                child: RotatedBox(
                  quarterTurns: imageQuarterTurns,
                  child: GaplessBmpImage(
                    bmpBytes: previewBmpBytes,
                    fit: BoxFit.fill,
                    filterQuality: FilterQuality.none,
                    checkImageCache: true,
                  ),
                ),
              ),
            ),
          ),
        _buildMagnificationBadge(),
      ],
    );
  }

  Widget _buildMagnificationBadge() {
    return Positioned(
      bottom: LayoutConstants.space10,
      left: 0,
      right: 0,
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space6,
            vertical: LayoutConstants.space2,
          ),
          decoration: BoxDecoration(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: LayoutConstants.darkroomLoupeBadgeAlpha,
            ),
            borderRadius: BorderRadius.circular(
              LayoutConstants.radiusPill,
            ),
          ),
          child: Text(
            StringConstants.darkroomLoupe100PercentBadge,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w600,
              letterSpacing: LayoutConstants.titleLetterSpacing,
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final dpr = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1.0;
    return IgnorePointer(
      child: LayoutBuilder(
        builder: (context, constraints) {
          final geom = _calculateGeometry(constraints, dpr);
          return Stack(
            fit: StackFit.expand,
            children: <Widget>[
              Positioned(
                left: geom.left,
                top: geom.top,
                child: TweenAnimationBuilder<double>(
                  tween: Tween<double>(
                    begin: _loupeEnterInitialScale,
                    end: 1.0,
                  ),
                  duration: _loupeEnterDuration,
                  curve: Curves.easeOutCubic,
                  builder: (context, scale, child) {
                    final opacity =
                        ((scale - _loupeEnterInitialScale) / _loupeScaleSpan)
                            .clamp(0.0, 1.0);
                    return Opacity(
                      opacity: _loupeBaseOpacity + _loupeOpacitySpan * opacity,
                      child: Transform.scale(
                        scale: scale,
                        child: child,
                      ),
                    );
                  },
                  child: Container(
                    width: LayoutConstants.darkroomLoupeDiameter,
                    height: LayoutConstants.darkroomLoupeDiameter,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: FilmicColors.obsidianChassis,
                      border: Border.all(
                        color: FilmicColors.silverHalidePrimary.withValues(
                          alpha: LayoutConstants.darkroomLoupeRingAlpha,
                        ),
                        width: LayoutConstants.darkroomLoupeRingBorderWidth,
                      ),
                    ),
                    child: ClipOval(
                      child: _buildMagnifiedView(
                        imageWidth: geom.imageWidth,
                        imageHeight: geom.imageHeight,
                        translateX: geom.translateX,
                        translateY: geom.translateY,
                        devicePixelRatio: dpr,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}
