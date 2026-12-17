import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// 35mm sprocketed film-gate thumbnail + simulated film-roll exposure counter (`1/24` / `REWIND`).
class RollThumbnailButton extends StatelessWidget {
  const RollThumbnailButton({
    super.key,
    required this.latestCapture,
    required this.rollCount,
    required this.filmRollSession,
    required this.onTap,
    required this.onRewindRoll,
    this.isRollRestoring = false,
    this.counterRotationTurns = 0.0,
    this.previousCapture,
    this.previousRollCount,
    this.shutterAnimation,
    this.thumbnailBoxKey,
    this.axis = Axis.horizontal,
  });

  final CapturedFrameRecord? latestCapture;
  final int rollCount;
  final bool isRollRestoring;
  final FilmRollSession filmRollSession;
  final double counterRotationTurns;
  final CapturedFrameRecord? previousCapture;
  final int? previousRollCount;
  final Animation<double>? shutterAnimation;
  final GlobalKey? thumbnailBoxKey;
  final Axis axis;
  final VoidCallback onTap;
  final VoidCallback onRewindRoll;

  static const double _developingScrimAlpha = 0.36;
  static const double _developingRingTrackAlpha = 0.28;
  static const double _counterTargetGap = 1.0;
  static const double _thumbFramePadding = 1.5;
  static const double _minGateBorderWidth = 0.8;
  static const double _maxGateBorderWidth = 1.4;
  static const double _jewelHorizontalPadding = 4.0;
  static const double _jewelVerticalPadding = 2.0;
  static const double _jewelBorderWidth = 0.8;
  static const double _activeRollBorderAlpha = 0.72;
  static const double _jewelFontSize = 8.5;
  static const double _rewindIconSize = 12.0;

  Widget _buildThumbContent(
    CapturedFrameRecord? capture, {
    required int displayedCount,
  }) {
    final thumbBytes = capture?.summary.previewBmpBytes;
    final hasBytes = thumbBytes != null && thumbBytes.isNotEmpty;
    final isDeveloping = capture != null && capture.isDeveloping;
    if (!hasBytes && !isDeveloping) {
      if (isRollRestoring && displayedCount == 0) {
        return const Tooltip(
          message: StringConstants.plateRestoringRollTitle,
          child: Center(
            child: SizedBox(
              key: FilmicViewfinderKeys.rollThumbnailRestoringIndicator,
              width: LayoutConstants.rollProgressIndicatorSize,
              height: LayoutConstants.rollProgressIndicatorSize,
              child: CircularProgressIndicator(
                strokeWidth: LayoutConstants.rollProgressStrokeWidth,
                color: FilmicColors.seleniumSecondary,
              ),
            ),
          ),
        );
      }
      return const Center(
        child: FrameStackVectorIcon(
          size: LayoutConstants.rollCanisterIconSize,
          color: FilmicColors.silverHalidePrimary,
        ),
      );
    }
    // One stable tree for "developing" and "developed": the image stays at the same
    // element slot (only the overlay changes), so `gaplessPlayback` keeps the previous
    // frame on screen while the developed preview decodes instead of flashing an empty
    // gate a few seconds after every shot. Avoid wrapping in a zero-sigma `ImageFiltered`
    // because CanvasKit/SkWasm blanks nested `ImageFilter.blur(0, 0)` inside frosted
    // `BackdropFilter` rails on Web.
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        if (hasBytes)
          Image.memory(
            thumbBytes,
            fit: BoxFit.cover,
            gaplessPlayback: true,
            cacheWidth: LayoutConstants.contactSheetThumbCacheWidth,
            filterQuality: FilterQuality.medium,
            errorBuilder: (context, error, stackTrace) {
              debugPrint(
                '[RollThumbnailButton] Preview decode failed for ${capture?.id}: $error\n$stackTrace',
              );
              return const ColoredBox(color: FilmicColors.obsidianChassis);
            },
          )
        else
          ColoredBox(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: LayoutConstants.contactDevelopingDimAlpha,
            ),
          ),
        if (isDeveloping)
          ColoredBox(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: _developingScrimAlpha,
            ),
            child: Center(
              child: SizedBox(
                width: LayoutConstants.rollProgressIndicatorSize,
                height: LayoutConstants.rollProgressIndicatorSize,
                child: CircularProgressIndicator(
                  strokeWidth: LayoutConstants.rollProgressStrokeWidth,
                  backgroundColor: FilmicColors.silverHalidePrimary.withValues(
                    alpha: _developingRingTrackAlpha,
                  ),
                  color: FilmicColors.brassDialAccent,
                ),
              ),
            ),
          )
        else
          const IgnorePointer(
            child: RepaintBoundary(
              child: CustomPaint(
                painter: FilmGateSprocketPainter(),
              ),
            ),
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final latestThumbWidget = _buildThumbContent(
      latestCapture,
      displayedCount: rollCount,
    );
    final anim = shutterAnimation;

    return InkWell(
      key: FilmicViewfinderKeys.workspaceNavDarkroom,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
      onTap: onTap,
      child: RepaintBoundary(
        child: anim == null
            ? _buildAnimatedStack(
                landingGlow: 0.0,
                thumbChild: latestThumbWidget,
              )
            : AnimatedBuilder(
                animation: anim,
                builder: (context, _) {
                  final t = anim.value;
                  final previousThumbWidget = (t > 0.0 && t < 1.0)
                      ? _buildThumbContent(
                          previousCapture,
                          displayedCount: previousRollCount ?? rollCount,
                        )
                      : null;
                  final isInFlightBeforeLanding =
                      t > 0.0 && t < LayoutConstants.shutterFlightLandT;

                  double landingGlow = 0.0;
                  if (t >= LayoutConstants.shutterFlightLandT && t < 1.0) {
                    final landP = ((t - LayoutConstants.shutterFlightLandT) /
                            (1.0 - LayoutConstants.shutterFlightLandT))
                        .clamp(0.0, 1.0);
                    landingGlow = (1.0 - Curves.easeOutCubic.transform(landP))
                        .clamp(0.0, 1.0);
                  }

                  return _buildAnimatedStack(
                    landingGlow: landingGlow,
                    thumbChild: isInFlightBeforeLanding
                        ? (previousThumbWidget ?? latestThumbWidget)
                        : latestThumbWidget,
                  );
                },
              ),
      ),
    );
  }

  Widget _buildAnimatedStack({
    required double landingGlow,
    required Widget thumbChild,
  }) {
    final borderColor = Color.lerp(
      FilmicColors.hairlineDivider,
      FilmicColors.silverHalidePrimary,
      landingGlow,
    )!;
    final showCounter = filmRollSession.isLoaded;
    final isVertical = axis == Axis.vertical;
    final expandedExtent =
        (LayoutConstants.minTouchTargetSize * 2) + _counterTargetGap;

    return SizedBox(
      width: showCounter && !isVertical
          ? expandedExtent
          : LayoutConstants.bottomBarActionSize,
      height: showCounter && isVertical
          ? expandedExtent
          : LayoutConstants.bottomBarActionSize,
      child: Stack(
        alignment: isVertical ? Alignment.topCenter : Alignment.centerLeft,
        clipBehavior: Clip.none,
        children: <Widget>[
          _buildFilmGateFrame(
            borderColor: borderColor,
            landingGlow: landingGlow,
            thumbChild: thumbChild,
          ),
          if (showCounter)
            Positioned(
              right: isVertical ? -LayoutConstants.space6 : 0.0,
              bottom: 0.0,
              top: isVertical ? null : 0.0,
              left: isVertical ? -LayoutConstants.space6 : null,
              child: _buildActiveRollCounterJewel(landingGlow),
            ),
        ],
      ),
    );
  }

  Widget _buildFilmGateFrame({
    required Color borderColor,
    required double landingGlow,
    required Widget thumbChild,
  }) {
    return Container(
      key: thumbnailBoxKey,
      width: LayoutConstants.bottomBarActionSize,
      height: LayoutConstants.bottomBarActionSize,
      padding: const EdgeInsets.all(_thumbFramePadding),
      decoration: BoxDecoration(
        color: FilmicColors.matteCapsuleSurface,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        border: landingGlow > 0.0
            ? Border.all(
                color: borderColor,
                width: ui.lerpDouble(
                  _minGateBorderWidth,
                  _maxGateBorderWidth,
                  landingGlow,
                )!,
              )
            : null,
      ),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(
          LayoutConstants.radiusMedium - _thumbFramePadding,
        ),
        child: ColoredBox(
          color: FilmicColors.vulcaniteSurface,
          child: AnimatedRotation(
            key: FilmicViewfinderKeys.viewfinderRollThumbCounterRotation,
            turns: counterRotationTurns,
            duration: const Duration(
              milliseconds: LayoutConstants.counterRotationDurationMs,
            ),
            child: thumbChild,
          ),
        ),
      ),
    );
  }

  Widget _buildCounterJewelContainer({
    required Color baseBorderColor,
    required double landingGlow,
    required Widget child,
    bool rotateInPlace = true,
  }) {
    return Container(
      constraints: const BoxConstraints(
        minWidth: LayoutConstants.mechanicalCounterJewelMinWidth,
        minHeight: LayoutConstants.mechanicalCounterJewelMinHeight,
      ),
      padding: const EdgeInsets.symmetric(
        horizontal: _jewelHorizontalPadding,
        vertical: _jewelVerticalPadding,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.matteCapsuleSurface,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        border: landingGlow > 0.0
            ? Border.all(
                color: Color.lerp(
                  baseBorderColor,
                  FilmicColors.silverHalidePrimary,
                  landingGlow,
                )!,
                width: _jewelBorderWidth,
              )
            : null,
      ),
      child: Center(
        widthFactor: LayoutConstants.unscaledCropFactor,
        heightFactor: LayoutConstants.unscaledCropFactor,
        child: AnimatedRotation(
          key: FilmicViewfinderKeys.viewfinderRollCounterRotation,
          turns: rotateInPlace ? counterRotationTurns : 0.0,
          duration: const Duration(
            milliseconds: LayoutConstants.counterRotationDurationMs,
          ),
          child: child,
        ),
      ),
    );
  }

  Widget _buildActiveRollCounterJewel(double landingGlow) {
    final isReadyToRewind =
        filmRollSession.phase == FilmRollPhase.readyToRewind;
    final jewel = _buildCounterJewelContainer(
      baseBorderColor: FilmicColors.brassDialAccent.withValues(
        alpha: _activeRollBorderAlpha,
      ),
      landingGlow: landingGlow,
      rotateInPlace: !isReadyToRewind,
      child: isReadyToRewind
          ? AnimatedRotation(
              turns: counterRotationTurns,
              duration: const Duration(
                milliseconds: LayoutConstants.counterRotationDurationMs,
              ),
              child: const VideoTransportVectorIcon(
                kind: VideoTransportIconKind.replay,
                size: _rewindIconSize,
                color: FilmicColors.brassDialAccent,
              ),
            )
          : FittedBox(
              fit: BoxFit.scaleDown,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    '${filmRollSession.exposuresTaken}',
                    key: FilmicViewfinderKeys.rollRemainingCounterDrum,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontSize: _jewelFontSize,
                      fontWeight: FontWeight.w600,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
                  Text(
                    '${StringConstants.rollCounterCapacitySeparator}${filmRollSession.capacity.exposures}',
                    key: FilmicViewfinderKeys.rollCapacityDenominatorLabel,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontSize: _jewelFontSize,
                      fontWeight: FontWeight.w500,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
                ],
              ),
            ),
    );
    final jewelAlignment =
        axis == Axis.vertical ? Alignment.topCenter : Alignment.centerLeft;
    if (isReadyToRewind) {
      return Semantics(
        container: true,
        button: true,
        label: StringConstants.rollRewindSemanticsLabel,
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(
            key: FilmicViewfinderKeys.rewindFilmRollButton,
            behavior: HitTestBehavior.opaque,
            onTap: onRewindRoll,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Align(
                alignment: jewelAlignment,
                child: jewel,
              ),
            ),
          ),
        ),
      );
    }
    return ConstrainedBox(
      constraints: const BoxConstraints(
        minWidth: LayoutConstants.minTouchTargetSize,
        minHeight: LayoutConstants.minTouchTargetSize,
      ),
      child: Align(
        alignment: jewelAlignment,
        child: jewel,
      ),
    );
  }
}

/// Paints subtle 35mm sprocket holes along the top & bottom rebate of the film gate thumbnail.
class FilmGateSprocketPainter extends CustomPainter {
  const FilmGateSprocketPainter();

  static final Paint _rebatePaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.sprocketRebateAlpha,
    )
    ..style = PaintingStyle.fill;
  static final Paint _holePaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: LayoutConstants.sprocketHoleAlpha,
    )
    ..style = PaintingStyle.fill;

  @override
  void paint(Canvas canvas, Size size) {
    const stripH = LayoutConstants.filmGateSprocketStripHeight;
    canvas.drawRect(Rect.fromLTWH(0.0, 0.0, size.width, stripH), _rebatePaint);
    canvas.drawRect(
      Rect.fromLTWH(0.0, size.height - stripH, size.width, stripH),
      _rebatePaint,
    );

    const holeW = LayoutConstants.filmGateSprocketHoleWidth;
    const holeH = LayoutConstants.filmGateSprocketHoleHeight;
    const pitch = LayoutConstants.filmGateSprocketPitch;
    const topHoleY = (stripH - holeH) * LayoutConstants.verticalCenterRatio;
    final bottomHoleY = size.height - stripH + topHoleY;
    for (double x = LayoutConstants.sprocketHoleStartMargin;
        x + holeW <= size.width - LayoutConstants.sprocketHoleEndMargin;
        x += pitch) {
      for (final holeY in <double>[topHoleY, bottomHoleY]) {
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x, holeY, holeW, holeH),
            const Radius.circular(LayoutConstants.sprocketHoleCornerRadius),
          ),
          _holePaint,
        );
      }
    }
  }

  @override
  bool shouldRepaint(covariant FilmGateSprocketPainter oldDelegate) => false;
}
