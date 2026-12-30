import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../services/hardware_camera_models.dart';
import 'viewfinder_chrome_placement.dart';

/// Shared visual constants for focus/exposure HUD badges and reticles (`S5`).
abstract final class FocusExposureHudWidgetConstants {
  static const double reticleBoxSize = LayoutConstants.focusReticleBoxSize;
  static const double loupeWindowDiameter =
      LayoutConstants.focusLoupeWindowDiameter;
  static const double minTrackedBoxDimension = 48.0;
  static const double trackedBoxViewportMargin = 8.0;
  static const double reticleEdgeClampInset = 4.0;
  static const double hudBadgeBgAlpha =
      LayoutConstants.frostedOverlaySurfaceAlpha;
  static const double hudKeylineShadowAlpha = 0.88;
  static const double hudKeylineStrokeExpand = 2.0;
  static const double hudBadgeLetterSpacing = 0.3;
  static const double trackedBracketLength = 14.0;
  static const double defaultBracketLength = 12.0;
  static const double defaultBracketStrokeWidth = 1.6;
  static const double reticleEntranceStartScale = 1.15;
  static const int reticleAndLoupeAnimDurationMs =
      LayoutConstants.focusReticleScaleDurationMs;
  static const double insetCropDetectionEpsilon = 1.5;

  static bool shouldShowStandaloneEvBadge(
    FocusExposureHudState hud, {
    bool isDraggingEv = false,
  }) =>
      isDraggingEv ||
      hud.exposureBiasEv.abs() > LayoutConstants.exposureCompVisibleThresholdEv;

  static bool shouldShowEvBadge(
    FocusExposureHudState hud, {
    bool isDraggingEv = false,
  }) => shouldShowStandaloneEvBadge(hud, isDraggingEv: isDraggingEv);
}

/// Pill readout badge used for focus distance (`1.2 m`) and EV bias (`+0.3 EV`).
class HudReticleReadoutPill extends StatelessWidget {
  const HudReticleReadoutPill({
    super.key,
    required this.label,
    required this.textColor,
    this.fontWeight,
    this.textKey,
  });

  final String label;
  final Color textColor;
  final FontWeight? fontWeight;
  final Key? textKey;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space2,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(
          alpha: FocusExposureHudWidgetConstants.hudBadgeBgAlpha,
        ),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      ),
      child: Text(
        label,
        key: textKey,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: textColor,
          fontWeight: fontWeight,
          fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
        ),
      ),
    );
  }
}

/// Top-left standalone exposure bias badge when no focus reticle is active.
class HudExposureBiasBadge extends StatelessWidget {
  const HudExposureBiasBadge({
    super.key,
    required this.hud,
    this.counterRotationTurns = 0.0,
    this.activeCropRect,
    this.onResetExposureBias,
    this.defaultExposureEv = 0.0,
  });

  final FocusExposureHudState hud;
  final double counterRotationTurns;
  final Rect? activeCropRect;
  final VoidCallback? onResetExposureBias;
  final double defaultExposureEv;

  @override
  Widget build(BuildContext context) {
    final crop = activeCropRect;
    final hasInsetCrop =
        crop != null &&
        (crop.top > FocusExposureHudWidgetConstants.insetCropDetectionEpsilon ||
            crop.left >
                FocusExposureHudWidgetConstants.insetCropDetectionEpsilon);
    final left = hasInsetCrop
        ? crop.left + LayoutConstants.space44
        : LayoutConstants.space44;
    final top = hasInsetCrop
        ? crop.top + LayoutConstants.space12
        : LayoutConstants.space12;
    final badge = AnimatedRotation(
      key: FilmicViewfinderKeys.viewfinderEvBiasBadgeRotation,
      turns: counterRotationTurns,
      duration: const Duration(
        milliseconds: LayoutConstants.counterRotationDurationMs,
      ),
      child: HudReticleReadoutPill(
        label: AppConstants.formatSignedEv(hud.exposureBiasEv),
        textKey: FilmicViewfinderKeys.viewfinderEvBiasLabel,
        textColor: FilmicColors.silverHalidePrimary,
        fontWeight: FontWeight.w600,
      ),
    );
    final resetLabel = StringConstants.formatFocusHudEvResetTooltip(
      AppConstants.formatSignedEv(defaultExposureEv),
    );
    return Positioned(
      left: left,
      top: top,
      child: onResetExposureBias == null
          ? IgnorePointer(child: badge)
          : Semantics(
              button: true,
              label: resetLabel,
              child: Tooltip(
                message: resetLabel,
                excludeFromSemantics: true,
                waitDuration: const Duration(
                  milliseconds: LayoutConstants.tooltipWaitDurationMs,
                ),
                child: MouseRegion(
                  cursor: onResetExposureBias != null
                      ? SystemMouseCursors.click
                      : MouseCursor.defer,
                  child: GestureDetector(
                    key: FilmicViewfinderKeys.resetExposureBiasBadgeButton,
                    behavior: HitTestBehavior.opaque,
                    onTap: onResetExposureBias,
                    child: badge,
                  ),
                ),
              ),
            ),
    );
  }
}

/// Counter-rotated capsule badge used for `AE·AF L` and camera shake hints.
class HudCounterRotatedCapsuleBadge extends StatelessWidget {
  const HudCounterRotatedCapsuleBadge({
    super.key,
    required this.badgeKey,
    required this.counterRotationTurns,
    required this.child,
  });

  final Key badgeKey;
  final double counterRotationTurns;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return AnimatedRotation(
      turns: counterRotationTurns,
      duration: const Duration(
        milliseconds: LayoutConstants.counterRotationDurationMs,
      ),
      child: Container(
        key: badgeKey,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: FocusExposureHudWidgetConstants.hudBadgeBgAlpha,
          ),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        ),
        child: child,
      ),
    );
  }
}

/// Top-center AE/AF lock badge (`viewfinder_ae_af_lock_badge`) rendered with
/// a minimalist padlock + reticle brackets SVG (`AeAfLockVectorIcon`).
class HudAeAfLockBadge extends StatelessWidget {
  const HudAeAfLockBadge({
    super.key,
    required this.counterRotationTurns,
    this.onUnlockAeAf,
  });

  final double counterRotationTurns;
  final VoidCallback? onUnlockAeAf;

  @override
  Widget build(BuildContext context) {
    final capsule = HudCounterRotatedCapsuleBadge(
      badgeKey: FilmicViewfinderKeys.viewfinderAeAfLockBadge,
      counterRotationTurns: counterRotationTurns,
      child: const AeAfLockVectorIcon(
        size: LayoutConstants.space16,
        color: FilmicColors.brassDialAccent,
      ),
    );
    return Positioned(
      top: LayoutConstants.space24,
      left: 0,
      right: 0,
      child: Center(
        child: onUnlockAeAf == null
            ? IgnorePointer(child: capsule)
            : Semantics(
                button: true,
                label: StringConstants.focusHudAeAfUnlockTooltip,
                child: Tooltip(
                  message: StringConstants.focusHudAeAfUnlockTooltip,
                  excludeFromSemantics: true,
                  preferBelow: false,
                  waitDuration: const Duration(
                    milliseconds: LayoutConstants.tooltipWaitDurationMs,
                  ),
                  child: MouseRegion(
                    cursor: onUnlockAeAf != null
                        ? SystemMouseCursors.click
                        : MouseCursor.defer,
                    child: GestureDetector(
                      key: FilmicViewfinderKeys.unlockAeAfBadgeButton,
                      behavior: HitTestBehavior.opaque,
                      onTap: onUnlockAeAf,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minWidth: LayoutConstants.minTouchTargetSize,
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Center(child: capsule),
                      ),
                    ),
                  ),
                ),
              ),
      ),
    );
  }
}

/// Top-left camera shake warning badge (`viewfinder_shake_hint_badge`) rendered
/// as an icon-only amber `cameraShake` vector glyph.
class HudShakeWarningBadge extends StatelessWidget {
  const HudShakeWarningBadge({super.key, required this.counterRotationTurns});

  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    return Positioned(
      top: LayoutConstants.space44,
      left: LayoutConstants.space10,
      child: IgnorePointer(
        child: Semantics(
          label: StringConstants.focusHudShakeWarningSemantics,
          child: HudCounterRotatedCapsuleBadge(
            badgeKey: FilmicViewfinderKeys.viewfinderShakeHintBadge,
            counterRotationTurns: counterRotationTurns,
            child: const HudAuxiliaryVectorIcon(
              kind: HudAuxiliaryVectorKind.cameraShake,
              size: LayoutConstants.space16,
              color: FilmicColors.brassDialAccent,
            ),
          ),
        ),
      ),
    );
  }
}

/// Tracked subject AF bounding box and distance badge (`viewfinder_tracked_subject_box`).
class TrackedSubjectOverlayWidget extends StatelessWidget {
  const TrackedSubjectOverlayWidget({
    super.key,
    required this.tracked,
    required this.viewportSize,
    required this.hud,
    required this.lensFacing,
    required this.chromePlacement,
    this.counterRotationTurns = 0.0,
    this.isDraggingEv = false,
    this.suppressRestingEvBadge = false,
  });

  final AfTrackingUpdate tracked;
  final Size viewportSize;
  final FocusExposureHudState hud;
  final CameraLensFacing lensFacing;
  final ViewfinderChromePlacement chromePlacement;
  final double counterRotationTurns;
  final bool isDraggingEv;
  final bool suppressRestingEvBadge;

  @override
  Widget build(BuildContext context) {
    // Single-Mirror Contract (`A2`, `AF-02`): `tracked` coordinates are already in
    // canonical screen-space `[0..1]` for both rear and front cameras.
    final leftNorm = tracked.leftNorm;
    final rightNorm = tracked.rightNorm;
    const minDim = FocusExposureHudWidgetConstants.minTrackedBoxDimension;
    const margin = FocusExposureHudWidgetConstants.trackedBoxViewportMargin;
    const clampInset = FocusExposureHudWidgetConstants.reticleEdgeClampInset;
    final rawWidth = ((rightNorm - leftNorm) * viewportSize.width).clamp(
      minDim,
      (viewportSize.width - margin).clamp(minDim, double.infinity),
    );
    final rawHeight =
        ((tracked.bottomNorm - tracked.topNorm) * viewportSize.height).clamp(
          minDim,
          (viewportSize.height - margin).clamp(minDim, double.infinity),
        );
    final showEvBadge =
        (!suppressRestingEvBadge || isDraggingEv) &&
        FocusExposureHudWidgetConstants.shouldShowStandaloneEvBadge(
          hud,
          isDraggingEv: isDraggingEv,
        );
    final rightInset = showEvBadge
        ? LayoutConstants.focusReticleEvBadgeRightInset
        : clampInset;
    final maxLeft = (viewportSize.width - rawWidth - rightInset).clamp(
      clampInset,
      double.infinity,
    );
    final maxTop =
        (viewportSize.height -
                rawHeight -
                chromePlacement.imageBottomInset -
                clampInset)
            .clamp(clampInset, double.infinity);
    final left = (leftNorm * viewportSize.width).clamp(clampInset, maxLeft);
    final top = (tracked.topNorm * viewportSize.height).clamp(
      clampInset,
      maxTop,
    );
    final resolvedTrackDistanceM =
        hud.halFocusDistanceM ??
        ((tracked.estimatedFocusDistanceM - AppConstants.defaultFocusDistanceM)
                    .abs() >
                LayoutConstants.floatComparisonEpsilon
            ? tracked.estimatedFocusDistanceM
            : null);
    final badgeText = resolvedTrackDistanceM != null
        ? '${tracked.kind.badgeLabel} · ${AppConstants.formatHudFocusDistance(resolvedTrackDistanceM)}'
        : tracked.kind.badgeLabel;

    return Positioned(
      left: left,
      top: top,
      child: IgnorePointer(
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: <Widget>[
            _buildTrackedSubjectTarget(badgeText, rawWidth, rawHeight),
            if (showEvBadge) ...<Widget>[
              const SizedBox(width: LayoutConstants.space6),
              AnimatedRotation(
                turns: counterRotationTurns,
                duration: const Duration(
                  milliseconds: LayoutConstants.counterRotationDurationMs,
                ),
                child: HudReticleReadoutPill(
                  label: AppConstants.formatSignedEv(hud.exposureBiasEv),
                  textKey: FilmicViewfinderKeys.viewfinderEvBiasLabel,
                  textColor: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildTrackedSubjectTarget(
    String badgeText,
    double rawWidth,
    double rawHeight,
  ) {
    final Color trackedColor;
    if (hud.afFailed || hud.hardwareAfState.isFailedOrUnfocused) {
      trackedColor = FilmicColors.brassDialAccent;
    } else if (hud.hardwareAfState.isScanning) {
      trackedColor = FilmicColors.silverHalidePrimary;
    } else {
      trackedColor = FilmicColors.rangefinderGreenOk;
    }
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        AnimatedRotation(
          key: FilmicViewfinderKeys.viewfinderTrackedSubjectBadgeRotation,
          turns: counterRotationTurns,
          duration: const Duration(
            milliseconds: LayoutConstants.counterRotationDurationMs,
          ),
          child: Container(
            key: FilmicViewfinderKeys.viewfinderTrackedSubjectBadge,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
              vertical: LayoutConstants.space2,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(
                alpha: FocusExposureHudWidgetConstants.hudBadgeBgAlpha,
              ),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
            child: Text(
              badgeText,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: trackedColor,
                fontWeight: FontWeight.w700,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
                letterSpacing:
                    FocusExposureHudWidgetConstants.hudBadgeLetterSpacing,
              ),
            ),
          ),
        ),
        const SizedBox(height: LayoutConstants.space6),
        RepaintBoundary(
          child: CustomPaint(
            key: FilmicViewfinderKeys.viewfinderTrackedSubjectBox,
            size: Size(rawWidth, rawHeight),
            painter: _HighContrastReticleBracketPainter(
              color: trackedColor,
              bracketLength:
                  FocusExposureHudWidgetConstants.trackedBracketLength,
            ),
          ),
        ),
      ],
    );
  }
}

/// Propagates stage-relative OS safe-area [insets] from `ViewfinderCanvas`
/// down to HUD overlays such as [FocusReticleOverlayWidget].
class ViewfinderOverlaySafeInsetsScope extends InheritedWidget {
  const ViewfinderOverlaySafeInsetsScope({
    super.key,
    required this.insets,
    required super.child,
  });

  final EdgeInsets insets;

  static double bottomOf(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<
            ViewfinderOverlaySafeInsetsScope
          >()
          ?.insets
          .bottom ??
      0.0;

  @override
  bool updateShouldNotify(ViewfinderOverlaySafeInsetsScope oldWidget) =>
      oldWidget.insets != insets;
}

/// Tap-to-focus & spot-meter reticle box (`viewfinder_focus_reticle`) with
/// HAL focus distance badge and EV compensation readout.
class FocusReticleOverlayWidget extends StatelessWidget {
  const FocusReticleOverlayWidget({
    super.key,
    required this.reticleNorm,
    required this.viewportSize,
    required this.hud,
    required this.lensFacing,
    required this.chromePlacement,
    required this.counterRotationTurns,
    required this.opacityAnimation,
    this.isDraggingEv = false,
    this.suppressRestingEvBadge = false,
    this.onResetExposureBias,
    this.defaultExposureEv = 0.0,
    this.activeFramingGateRect,
    this.bottomSafeInset = 0.0,
  });

  final Offset reticleNorm;
  final Size viewportSize;
  final FocusExposureHudState hud;
  final CameraLensFacing lensFacing;
  final ViewfinderChromePlacement chromePlacement;
  final double counterRotationTurns;
  final Animation<double> opacityAnimation;
  final bool isDraggingEv;
  final bool suppressRestingEvBadge;
  final VoidCallback? onResetExposureBias;
  final double defaultExposureEv;
  final Rect? activeFramingGateRect;
  final double bottomSafeInset;

  @override
  Widget build(BuildContext context) {
    const boxSize = FocusExposureHudWidgetConstants.reticleBoxSize;
    const clampInset = FocusExposureHudWidgetConstants.reticleEdgeClampInset;
    final showEvBadge =
        (!suppressRestingEvBadge || isDraggingEv) &&
        FocusExposureHudWidgetConstants.shouldShowStandaloneEvBadge(
          hud,
          isDraggingEv: isDraggingEv,
        );
    final rightInset = showEvBadge
        ? LayoutConstants.focusReticleEvBadgeRightInset
        : clampInset;
    final isSideways = (counterRotationTurns.abs() * 4).round().isOdd;
    final distanceGap = isSideways
        ? LayoutConstants.space16
        : LayoutConstants.space8;
    // Single-Mirror Contract (`A2`, `AF-02`): `reticleNorm` is in screen-space `[0..1]`.
    final displayDx = reticleNorm.dx;
    final gate = activeFramingGateRect;
    final minLeft = gate != null ? gate.left + clampInset : clampInset;
    final maxLeftBound = gate != null
        ? gate.right - boxSize - rightInset
        : viewportSize.width - boxSize - rightInset;
    final left = (displayDx * viewportSize.width - boxSize * 0.5).clamp(
      minLeft,
      maxLeftBound.clamp(minLeft, double.infinity),
    );
    final minTop = gate != null ? gate.top + clampInset : clampInset;
    final effectiveBottomSafeInset = math.max(
      bottomSafeInset,
      ViewfinderOverlaySafeInsetsScope.bottomOf(context),
    );
    final viewportMaxTop =
        viewportSize.height -
        boxSize -
        LayoutConstants.space28 -
        math.max(chromePlacement.imageBottomInset, effectiveBottomSafeInset);
    final gateMaxTop = gate != null
        ? (gate.bottom - boxSize - clampInset).clamp(
            minTop,
            viewportMaxTop.clamp(minTop, double.infinity),
          )
        : viewportMaxTop;
    final top = (reticleNorm.dy * viewportSize.height - boxSize * 0.5).clamp(
      minTop,
      gateMaxTop.clamp(minTop, double.infinity),
    );
    final String semanticsLabel;
    final String pillLabel;
    final Color reticleColor;
    if (hud.spotMeterOnly) {
      reticleColor = FilmicColors.silverHalidePrimary;
      pillLabel = StringConstants.modeAutoExposureShort;
      semanticsLabel = StringConstants.focusHudAeSpotMeterSemantics;
    } else {
      final distanceLabel = hud.halFocusDistanceM != null
          ? AppConstants.formatHudFocusDistance(hud.halFocusDistanceM!)
          : null;
      pillLabel = distanceLabel ?? StringConstants.modeAutoFocusShort;
      if (hud.afLocked) {
        reticleColor = FilmicColors.rangefinderGreenOk;
        semanticsLabel = distanceLabel != null
            ? '${StringConstants.focusHudAfLockedPrefix}$distanceLabel'
            : StringConstants.focusHudAfLockedSemantics;
      } else if (hud.afFailed || hud.hardwareAfState.isFailedOrUnfocused) {
        reticleColor = FilmicColors.brassDialAccent;
        semanticsLabel = distanceLabel != null
            ? '${StringConstants.focusHudAfFailedPrefix}$distanceLabel'
            : StringConstants.focusHudAfFailedSemantics;
      } else {
        reticleColor = FilmicColors.silverHalidePrimary;
        semanticsLabel = distanceLabel != null
            ? '${StringConstants.focusHudAfScanningPrefix}$distanceLabel'
            : StringConstants.focusHudAfScanningSemantics;
      }
    }
    final evLabel = AppConstants.formatSignedEv(hud.exposureBiasEv);

    final evPill = AnimatedRotation(
      key: FilmicViewfinderKeys.viewfinderEvBiasBadgeRotation,
      turns: counterRotationTurns,
      duration: const Duration(
        milliseconds: LayoutConstants.counterRotationDurationMs,
      ),
      child: HudReticleReadoutPill(
        label: evLabel,
        textKey: FilmicViewfinderKeys.viewfinderEvBiasLabel,
        textColor: FilmicColors.silverHalidePrimary,
        fontWeight: FontWeight.w600,
      ),
    );

    return Positioned(
      left: left,
      top: top,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          IgnorePointer(
            child: FadeTransition(
              opacity: opacityAnimation,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Semantics(
                    label: semanticsLabel,
                    container: true,
                    child: _buildReticleBox(reticleColor),
                  ),
                  SizedBox(height: distanceGap),
                  AnimatedRotation(
                    key: FilmicViewfinderKeys.viewfinderFocusReticleRotation,
                    turns: counterRotationTurns,
                    duration: const Duration(
                      milliseconds: LayoutConstants.counterRotationDurationMs,
                    ),
                    child: HudReticleReadoutPill(
                      label: pillLabel,
                      textColor: reticleColor,
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (showEvBadge) ...<Widget>[
            const SizedBox(width: LayoutConstants.space8),
            SizedBox(
              height: boxSize,
              child: Center(
                child: onResetExposureBias == null
                    ? IgnorePointer(child: evPill)
                    : Semantics(
                        button: true,
                        label: StringConstants.formatFocusHudEvResetTooltip(
                          AppConstants.formatSignedEv(defaultExposureEv),
                        ),
                        child: Tooltip(
                          message: StringConstants.formatFocusHudEvResetTooltip(
                            AppConstants.formatSignedEv(defaultExposureEv),
                          ),
                          excludeFromSemantics: true,
                          waitDuration: const Duration(
                            milliseconds: LayoutConstants.tooltipWaitDurationMs,
                          ),
                          child: MouseRegion(
                            cursor: onResetExposureBias != null
                                ? SystemMouseCursors.click
                                : MouseCursor.defer,
                            child: GestureDetector(
                              key: FilmicViewfinderKeys
                                  .resetExposureBiasBadgeButton,
                              behavior: HitTestBehavior.opaque,
                              onTap: onResetExposureBias,
                              child: evPill,
                            ),
                          ),
                        ),
                      ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildReticleBox(Color reticleColor) {
    const boxSize = FocusExposureHudWidgetConstants.reticleBoxSize;
    return TweenAnimationBuilder<double>(
      key: ValueKey<(Offset?, int)>((
        hud.focusReticleNormalized,
        hud.focusTapSequence,
      )),
      tween: Tween<double>(
        begin: FocusExposureHudWidgetConstants.reticleEntranceStartScale,
        end: 1.0,
      ),
      duration: const Duration(
        milliseconds:
            FocusExposureHudWidgetConstants.reticleAndLoupeAnimDurationMs,
      ),
      curve: Curves.easeOutCubic,
      builder: (context, scale, child) =>
          Transform.scale(scale: scale, child: child),
      child: RepaintBoundary(
        child: CustomPaint(
          key: FilmicViewfinderKeys.viewfinderFocusReticle,
          size: const Size(boxSize, boxSize),
          painter: _HighContrastReticleBracketPainter(color: reticleColor),
        ),
      ),
    );
  }
}

/// Wraps [FocusReticleBracketPainter] with a crisp 1px dark keyline halo so
/// corner brackets and center crosshairs remain high-contrast over pure white scenes.
class _HighContrastReticleBracketPainter extends CustomPainter {
  const _HighContrastReticleBracketPainter({
    required this.color,
    this.bracketLength = FocusExposureHudWidgetConstants.defaultBracketLength,
  });

  final Color color;
  final double bracketLength;

  @override
  void paint(Canvas canvas, Size size) {
    const baseStroke =
        FocusExposureHudWidgetConstants.defaultBracketStrokeWidth;
    FocusReticleBracketPainter(
      color: FilmicColors.obsidianChassis.withValues(
        alpha: FocusExposureHudWidgetConstants.hudKeylineShadowAlpha,
      ),
      bracketLength: bracketLength,
      strokeWidth:
          baseStroke + FocusExposureHudWidgetConstants.hudKeylineStrokeExpand,
    ).paint(canvas, size);
    FocusReticleBracketPainter(
      color: color,
      bracketLength: bracketLength,
      strokeWidth: baseStroke,
    ).paint(canvas, size);
  }

  @override
  bool shouldRepaint(covariant _HighContrastReticleBracketPainter old) =>
      old.color != color || old.bracketLength != bracketLength;
}

/// Circular 5×/10× Focus Loupe punch-in window (`viewfinder_focus_loupe_overlay`).
class FocusLoupeWindowWidget extends StatelessWidget {
  const FocusLoupeWindowWidget({
    super.key,
    required this.hud,
    required this.previewBmpBytes,
    required this.lensFacing,
    required this.onToggleLoupeMagnification,
  });

  final FocusExposureHudState hud;
  final Uint8List previewBmpBytes;
  final CameraLensFacing lensFacing;
  final VoidCallback onToggleLoupeMagnification;

  static const double _minZoomScaleEpsilon = 1e-4;
  static const double _alignmentCoordScale = 2.0;

  /// Computes the [Transform.scale] `alignment` placing normalized screen-space
  /// [targetNormalized] (`[0..1]²`) at the center of the Focus Loupe window while
  /// clamping to `[-1, 1]` so outer edges never expose blank space (`AF-12`).
  static Alignment magnificationAlignmentForTarget(
    Offset targetNormalized,
    double scale,
  ) {
    if (!scale.isFinite || scale <= 1.0 + _minZoomScaleEpsilon) {
      return Alignment.center;
    }
    final nx = targetNormalized.dx.clamp(0.0, 1.0);
    final ny = targetNormalized.dy.clamp(0.0, 1.0);
    final factor = scale / (scale - 1.0);
    final ax = (factor * (_alignmentCoordScale * nx - 1.0)).clamp(-1.0, 1.0);
    final ay = (factor * (_alignmentCoordScale * ny - 1.0)).clamp(-1.0, 1.0);
    return Alignment(ax, ay);
  }

  @override
  Widget build(BuildContext context) {
    final effectiveLoupe = hud.activeLoupe == FocusLoupeMagnification.off
        ? FocusLoupeMagnification.x5
        : hud.activeLoupe;
    final scale = effectiveLoupe.scale;
    final loupeLabel = effectiveLoupe.label;
    final targetNorm = hud.effectiveLoupeCenterNormalized;
    const diameter = FocusExposureHudWidgetConstants.loupeWindowDiameter;

    return Container(
      key: FilmicViewfinderKeys.viewfinderFocusLoupeOverlay,
      width: diameter,
      height: diameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: FilmicColors.obsidianChassis,
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: LayoutConstants.compositeBarShadowAlpha,
            ),
            blurRadius: LayoutConstants.compositeBarShadowBlurRadius,
          ),
        ],
      ),
      child: ClipOval(
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            if (previewBmpBytes.isNotEmpty)
              TweenAnimationBuilder<double>(
                tween: Tween<double>(end: scale),
                duration: const Duration(
                  milliseconds: FocusExposureHudWidgetConstants
                      .reticleAndLoupeAnimDurationMs,
                ),
                curve: Curves.easeOutCubic,
                builder: (context, animatedScale, child) => Transform.scale(
                  key: FilmicViewfinderKeys.focusLoupeMagnifiedTransform,
                  scale: animatedScale,
                  alignment: magnificationAlignmentForTarget(
                    targetNorm,
                    animatedScale,
                  ),
                  child: child,
                ),
                child: Transform.flip(
                  flipX: lensFacing == CameraLensFacing.front,
                  child: GaplessBmpImage(
                    bmpBytes: previewBmpBytes,
                    filterQuality: FilterQuality.none,
                  ),
                ),
              ),
            Positioned(
              bottom: LayoutConstants.space6,
              left: 0,
              right: 0,
              child: Center(child: _buildLoupeMagnificationBadge(loupeLabel)),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildLoupeMagnificationBadge(String loupeLabel) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        key: FilmicViewfinderKeys.toggleFocusLoupeMagnificationButton,
        onTap: onToggleLoupeMagnification,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Center(
            child: Container(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space2,
              ),
              decoration: BoxDecoration(
                color: FilmicColors.obsidianChassis.withValues(
                  alpha: FocusExposureHudWidgetConstants.hudBadgeBgAlpha,
                ),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              ),
              child: Text(
                '$loupeLabel${StringConstants.focusHudPeakSuffix}',
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w600,
                  letterSpacing:
                      FocusExposureHudWidgetConstants.hudBadgeLetterSpacing,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
