import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Clean phone camera bottom bar containing:
/// - Left: Last captured photo thumbnail (opens Darkroom) with landing bounce on capture
/// - Center: Tactile concentric shutter button with mechanical compression & brass ripple
/// - Right: Active film stock / Film Lab button (opens Film Lab)
class ShutterControlDeck extends StatelessWidget {
  const ShutterControlDeck({
    super.key,
    required this.studioState,
    required this.onOpenDarkroom,
    required this.onTriggerShutter,
    required this.onOpenFilmLab,
    this.shutterAnimation,
    this.rollThumbnailKey,
    this.previousCaptureBeforeSnap,
    this.previousRollCountBeforeSnap,
  });

  final FilmicStudioState studioState;
  final VoidCallback onOpenDarkroom;
  final VoidCallback onTriggerShutter;
  final VoidCallback onOpenFilmLab;
  final Animation<double>? shutterAnimation;
  final GlobalKey? rollThumbnailKey;
  final CapturedFrameRecord? previousCaptureBeforeSnap;
  final int? previousRollCountBeforeSnap;

  @override
  Widget build(BuildContext context) {
    final latestCapture = studioState.capturedRoll.isNotEmpty
        ? studioState.capturedRoll.first
        : null;
    final preset = studioState.activeStockPreset;

    return Container(
      height: LayoutConstants.bottomDeckHeight,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space24,
        vertical: LayoutConstants.space6,
      ),
      color: FilmicColors.obsidianChassis,
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: <Widget>[
          _RollThumbnailButton(
            latestCapture: latestCapture,
            rollCount: studioState.capturedRoll.length,
            previousCapture: previousCaptureBeforeSnap,
            previousRollCount: previousRollCountBeforeSnap,
            shutterAnimation: shutterAnimation,
            thumbnailBoxKey: rollThumbnailKey,
            onTap: onOpenDarkroom,
          ),
          _ShutterReleaseButton(
            onPressed: onTriggerShutter,
            shutterAnimation: shutterAnimation,
          ),
          _FilmLabLauncherButton(
            stockCode: preset.code,
            accentColor: Color(0xFF000000 | preset.accentHex),
            onTap: onOpenFilmLab,
          ),
        ],
      ),
    );
  }
}

class _RollThumbnailButton extends StatelessWidget {
  const _RollThumbnailButton({
    required this.latestCapture,
    required this.rollCount,
    required this.onTap,
    this.previousCapture,
    this.previousRollCount,
    this.shutterAnimation,
    this.thumbnailBoxKey,
  });

  final CapturedFrameRecord? latestCapture;
  final int rollCount;
  final CapturedFrameRecord? previousCapture;
  final int? previousRollCount;
  final Animation<double>? shutterAnimation;
  final GlobalKey? thumbnailBoxKey;
  final VoidCallback onTap;

  Widget _buildThumbContent(CapturedFrameRecord? capture) {
    final thumbBytes = capture?.developedResult.previewBmpBytes;
    if (thumbBytes != null && thumbBytes.isNotEmpty) {
      return Image.memory(
        thumbBytes,
        fit: BoxFit.cover,
        gaplessPlayback: true,
      );
    }
    return const Icon(
      Icons.photo_library_outlined,
      size: 20.0,
      color: FilmicColors.seleniumSecondary,
    );
  }

  @override
  Widget build(BuildContext context) {
    final latestThumbWidget = _buildThumbContent(latestCapture);
    final previousThumbWidget = previousCapture != null
        ? _buildThumbContent(previousCapture)
        : latestThumbWidget;
    final anim = shutterAnimation;

    return SizedBox(
      width: 108.0,
      child: Align(
        alignment: Alignment.centerLeft,
        child: InkWell(
          key: const Key('workspace_nav_darkroom'),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
          onTap: onTap,
          child: RepaintBoundary(
            child: anim == null
                ? _buildAnimatedStack(
                    scale: 1.0,
                    landingGlow: 0.0,
                    thumbChild: latestThumbWidget,
                    displayedCount: rollCount,
                  )
                : AnimatedBuilder(
                    animation: anim,
                    builder: (context, _) {
                      final t = anim.value;
                      final isInFlightBeforeLanding = t > 0.0 &&
                          t < LayoutConstants.shutterFlightLandT &&
                          previousCapture != null;

                      double scale = 1.0;
                      double landingGlow = 0.0;
                      double impactRingScale = 1.0;
                      double impactRingAlpha = 0.0;
                      if (t >= LayoutConstants.shutterFlightLandT && t < 1.0) {
                        final landP = ((t - LayoutConstants.shutterFlightLandT) /
                                (1.0 - LayoutConstants.shutterFlightLandT))
                            .clamp(0.0, 1.0);
                        // Damped spring pulse on impact: 1.0 -> 1.24 -> 0.96 -> 1.0
                        final wave = math.sin(landP * math.pi * 1.35) *
                            (1.0 - (landP * 0.62));
                        scale = 1.0 +
                            (wave *
                                (LayoutConstants.shutterRollBouncePeakScale -
                                    1.0));
                        landingGlow = (1.0 - Curves.easeOut.transform(landP))
                            .clamp(0.0, 1.0);
                        impactRingScale = ui.lerpDouble(
                          1.0,
                          LayoutConstants.shutterRollImpactRingMaxScale,
                          Curves.easeOutCubic.transform(landP),
                        )!;
                        impactRingAlpha =
                            (1.0 - landP).clamp(0.0, 1.0) * 0.82;
                      }

                      return _buildAnimatedStack(
                        scale: scale,
                        landingGlow: landingGlow,
                        impactRingScale: impactRingScale,
                        impactRingAlpha: impactRingAlpha,
                        thumbChild: isInFlightBeforeLanding
                            ? previousThumbWidget
                            : latestThumbWidget,
                        displayedCount: isInFlightBeforeLanding
                            ? (previousRollCount ?? rollCount)
                            : rollCount,
                      );
                    },
                  ),
          ),
        ),
      ),
    );
  }

  Widget _buildAnimatedStack({
    required double scale,
    required double landingGlow,
    required Widget thumbChild,
    required int displayedCount,
    double impactRingScale = 1.0,
    double impactRingAlpha = 0.0,
  }) {
    final borderColor = Color.lerp(
      FilmicColors.silverHalidePrimary.withValues(alpha: 0.35),
      FilmicColors.brassDialAccent,
      landingGlow,
    )!;

    return Stack(
      alignment: Alignment.center,
      clipBehavior: Clip.none,
      children: <Widget>[
        if (impactRingAlpha > 0.01)
          Transform.scale(
            scale: impactRingScale,
            child: Container(
              width: LayoutConstants.bottomBarActionSize,
              height: LayoutConstants.bottomBarActionSize,
              decoration: BoxDecoration(
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusMedium),
                border: Border.all(
                  color: FilmicColors.brassDialAccent
                      .withValues(alpha: impactRingAlpha),
                  width: 1.6,
                ),
              ),
            ),
          ),
        Transform.scale(
          scale: scale,
          child: Stack(
            clipBehavior: Clip.none,
            children: <Widget>[
              Container(
                key: thumbnailBoxKey,
                width: LayoutConstants.bottomBarActionSize,
                height: LayoutConstants.bottomBarActionSize,
                decoration: BoxDecoration(
                  color: FilmicColors.vulcaniteSurface,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusMedium),
                  border: Border.all(
                    color: borderColor,
                    width: ui.lerpDouble(1.0, 2.2, landingGlow)!,
                  ),
                  boxShadow: landingGlow > 0.01
                      ? <BoxShadow>[
                          BoxShadow(
                            color: FilmicColors.brassDialAccent
                                .withValues(alpha: 0.50 * landingGlow),
                            blurRadius: 14.0 * landingGlow,
                          ),
                        ]
                      : null,
                ),
                clipBehavior: Clip.antiAlias,
                child: thumbChild,
              ),
              if (displayedCount > 0)
                Positioned(
                  right: -4.0,
                  top: -4.0,
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 5.0,
                      vertical: 1.5,
                    ),
                    decoration: BoxDecoration(
                      color: Color.lerp(
                        FilmicColors.elevatedRowSurface,
                        FilmicColors.brassDialAccent,
                        landingGlow * 0.90,
                      ),
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusPill),
                      border: Border.all(color: FilmicColors.hairlineDivider),
                    ),
                    child: Text(
                      '$displayedCount',
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: landingGlow > 0.40
                            ? FilmicColors.obsidianChassis
                            : FilmicColors.silverHalidePrimary,
                        fontSize: 9.0,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}

class _ShutterReleaseButton extends StatelessWidget {
  const _ShutterReleaseButton({
    required this.onPressed,
    this.shutterAnimation,
  });

  final VoidCallback onPressed;
  final Animation<double>? shutterAnimation;

  @override
  Widget build(BuildContext context) {
    final anim = shutterAnimation;
    return Semantics(
      button: true,
      label: 'Shutter Release',
      child: GestureDetector(
        key: const Key('shutter_release_button'),
        onTap: onPressed,
        child: RepaintBoundary(
          child: anim == null
              ? _buildStaticButton()
              : AnimatedBuilder(
                  animation: anim,
                  builder: (context, _) {
                    final t = anim.value;
                    if (t <= 0.0 ||
                        t >= LayoutConstants.shutterButtonReboundEndT) {
                      return _buildStaticButton();
                    }

                    // 1. Inner plunger compression & spring rebound
                    double innerScale = 1.0;
                    double brassHighlight = 0.0;
                    if (t <= LayoutConstants.shutterButtonPressPeakT) {
                      final p = (t / LayoutConstants.shutterButtonPressPeakT)
                          .clamp(0.0, 1.0);
                      final curved = Curves.easeOutQuad.transform(p);
                      innerScale = ui.lerpDouble(
                        1.0,
                        LayoutConstants.shutterButtonMinScale,
                        curved,
                      )!;
                      brassHighlight = curved;
                    } else {
                      final p = ((t - LayoutConstants.shutterButtonPressPeakT) /
                              (LayoutConstants.shutterButtonReboundEndT -
                                  LayoutConstants.shutterButtonPressPeakT))
                          .clamp(0.0, 1.0);
                      final reboundCurve = Curves.easeOutBack.transform(p);
                      innerScale = ui.lerpDouble(
                        LayoutConstants.shutterButtonMinScale,
                        1.0,
                        reboundCurve,
                      )!;
                      brassHighlight = (1.0 - p).clamp(0.0, 1.0);
                    }

                    // 2. Expanding concentric ripple ring
                    final rippleProgress = (t /
                            LayoutConstants.shutterButtonReboundEndT)
                        .clamp(0.0, 1.0);
                    final rippleScale = ui.lerpDouble(
                      1.0,
                      LayoutConstants.shutterRippleMaxScale,
                      Curves.easeOutCubic.transform(rippleProgress),
                    )!;
                    final rippleAlpha =
                        (1.0 - rippleProgress).clamp(0.0, 1.0) * 0.72;

                    final ringColor = Color.lerp(
                      FilmicColors.silverHalidePrimary,
                      FilmicColors.brassDialAccent,
                      brassHighlight * 0.85,
                    )!;

                    final innerColor = Color.lerp(
                      FilmicColors.silverHalidePrimary,
                      FilmicColors.brassDialAccent,
                      brassHighlight * 0.35,
                    )!;

                    return SizedBox(
                      width: LayoutConstants.shutterButtonOuterDiameter,
                      height: LayoutConstants.shutterButtonOuterDiameter,
                      child: Stack(
                        alignment: Alignment.center,
                        clipBehavior: Clip.none,
                        children: <Widget>[
                          if (rippleAlpha > 0.01)
                            Transform.scale(
                              scale: rippleScale,
                              child: Container(
                                width:
                                    LayoutConstants.shutterButtonOuterDiameter,
                                height:
                                    LayoutConstants.shutterButtonOuterDiameter,
                                decoration: BoxDecoration(
                                  shape: BoxShape.circle,
                                  border: Border.all(
                                    color: FilmicColors.brassDialAccent
                                        .withValues(alpha: rippleAlpha),
                                    width: 1.6,
                                  ),
                                ),
                              ),
                            ),
                          Container(
                            width: LayoutConstants.shutterButtonOuterDiameter,
                            height: LayoutConstants.shutterButtonOuterDiameter,
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              border: Border.all(
                                color: ringColor,
                                width: 3.0,
                              ),
                            ),
                            alignment: Alignment.center,
                            child: Transform.scale(
                              scale: innerScale,
                              child: Container(
                                width:
                                    LayoutConstants.shutterButtonInnerDiameter,
                                height:
                                    LayoutConstants.shutterButtonInnerDiameter,
                                decoration: BoxDecoration(
                                  shape: BoxShape.circle,
                                  color: innerColor,
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ),
    );
  }

  Widget _buildStaticButton() {
    return Container(
      width: LayoutConstants.shutterButtonOuterDiameter,
      height: LayoutConstants.shutterButtonOuterDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        border: Border.all(
          color: FilmicColors.silverHalidePrimary,
          width: 3.0,
        ),
      ),
      alignment: Alignment.center,
      child: Container(
        width: LayoutConstants.shutterButtonInnerDiameter,
        height: LayoutConstants.shutterButtonInnerDiameter,
        decoration: const BoxDecoration(
          shape: BoxShape.circle,
          color: FilmicColors.silverHalidePrimary,
        ),
      ),
    );
  }
}

class _FilmLabLauncherButton extends StatelessWidget {
  const _FilmLabLauncherButton({
    required this.stockCode,
    required this.accentColor,
    required this.onTap,
  });

  final String stockCode;
  final Color accentColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: 108.0,
      child: Align(
        alignment: Alignment.centerRight,
        child: InkWell(
          key: const Key('workspace_nav_filmLab'),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: Container(
            height: 38.0,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.vulcaniteSurface,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              border: Border.all(color: FilmicColors.hairlineDivider),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Container(
                  width: 7.0,
                  height: 7.0,
                  decoration: BoxDecoration(
                    color: accentColor,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                Flexible(
                  child: Text(
                    stockCode,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                const SizedBox(width: LayoutConstants.space4),
                const Icon(
                  Icons.tune,
                  size: 14.0,
                  color: FilmicColors.seleniumSecondary,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
