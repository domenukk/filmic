import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';
import 'speed_key_scrub_controller.dart';

/// Borderless, translucent frosted-vulcanite HUD badge surfaced while a Speed
/// Key (`1–4`, `Q W E R`, `A S D F`) is held down.
///
/// Uses monochrome silver/selenium typography for the keycap and parameter name,
/// reserving [FilmicColors.brassDialAccent] strictly for the fixed-width tabular
/// numeric readout so scrubbing never jitters or draws outlines.
class SpeedKeyHudBadge extends StatelessWidget {
  const SpeedKeyHudBadge({super.key, required this.snapshot});

  final SpeedKeyScrubSnapshot snapshot;

  static const double _fineCueSlotWidth = 34.0;
  static const double _progressSlotHeight = 5.0;

  @override
  Widget build(BuildContext context) {
    final target = snapshot.target;
    final radius = BorderRadius.circular(LayoutConstants.radiusMedium);
    return IgnorePointer(
      child: Semantics(
        liveRegion: true,
        label: '${target.label} ${snapshot.formattedValue}',
        hint: StringConstants.speedKeyGesturePrompt,
        child: ClipRRect(
          key: FilmicViewfinderKeys.speedKeyHudBadge,
          borderRadius: radius,
          child: BackdropFilter(
            filter: ui.ImageFilter.blur(
              sigmaX: LayoutConstants.speedKeyBadgeBlurSigma,
              sigmaY: LayoutConstants.speedKeyBadgeBlurSigma,
              tileMode: ui.TileMode.clamp,
            ),
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: FilmicColors.vulcaniteSurface.withValues(
                  alpha: LayoutConstants.speedKeyBadgeSurfaceAlpha,
                ),
                borderRadius: radius,
              ),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(
                  LayoutConstants.space10,
                  LayoutConstants.space8,
                  LayoutConstants.space12,
                  LayoutConstants.space8,
                ),
                child: IntrinsicWidth(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          _buildKeyCap(target.keyCap),
                          const SizedBox(width: LayoutConstants.space8),
                          Text(
                            target.label,
                            maxLines: 1,
                            softWrap: false,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: FilmicColors.silverHalidePrimary,
                              fontWeight: FontWeight.w600,
                              letterSpacing: LayoutConstants.titleLetterSpacing,
                            ),
                          ),
                          const SizedBox(width: LayoutConstants.space6),
                          SizedBox(
                            width: _fineCueSlotWidth,
                            child: snapshot.isFineMode
                                ? Align(
                                    alignment: Alignment.centerLeft,
                                    child: Text(
                                      StringConstants.speedKeyFineModeBadge,
                                      key: FilmicViewfinderKeys
                                          .speedKeyHudFineBadge,
                                      maxLines: 1,
                                      softWrap: false,
                                      style: FilmicTheme.microEngravedStyle
                                          .copyWith(
                                            color: FilmicColors
                                                .seleniumSecondary
                                                .withValues(
                                                  alpha: LayoutConstants
                                                      .speedKeyFineCueAlpha,
                                                ),
                                            fontWeight: FontWeight.w600,
                                            fontFeatures: FilmicTheme
                                                .tabularFigureFeatures,
                                          ),
                                    ),
                                  )
                                : const SizedBox.shrink(),
                          ),
                          const SizedBox(width: LayoutConstants.space6),
                          SizedBox(
                            width: LayoutConstants.speedKeyReadoutWidth,
                            child: Text(
                              snapshot.formattedValue,
                              key: FilmicViewfinderKeys.speedKeyHudReadout,
                              maxLines: 1,
                              softWrap: false,
                              textAlign: TextAlign.right,
                              style: FilmicTheme.dialValueReadoutStyle.copyWith(
                                fontSize: LayoutConstants.fontBody,
                                color: FilmicColors.brassDialAccent,
                                fontWeight: FontWeight.w700,
                                fontFeatures: FilmicTheme.tabularFigureFeatures,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: LayoutConstants.space6),
                      _buildProgressHairline(
                        snapshot.normalizedValue,
                        originNormalized: snapshot.originNormalized,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildKeyCap(String keyCap) {
    return DecoratedBox(
      key: FilmicViewfinderKeys.speedKeyHudKeyCap,
      decoration: BoxDecoration(
        color: FilmicColors.silverHalidePrimary.withValues(
          alpha: LayoutConstants.speedKeyKeyCapFillAlpha,
        ),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      ),
      child: SizedBox.square(
        dimension: LayoutConstants.speedKeyKeyCapSize,
        child: Center(
          child: Text(
            keyCap,
            maxLines: 1,
            softWrap: false,
            style: FilmicTheme.captionMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w700,
              fontFeatures: FilmicTheme.tabularFigureFeatures,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildProgressHairline(double normalized, {double? originNormalized}) {
    final clamped = normalized.clamp(0.0, 1.0);
    final clampedOrigin = originNormalized?.clamp(0.0, 1.0);
    return SizedBox(
      height: clampedOrigin != null
          ? _progressSlotHeight
          : LayoutConstants.speedKeyProgressBarHeight,
      child: CustomPaint(
        painter: SpeedKeyProgressPainter(
          normalized: clamped,
          originNormalized: clampedOrigin,
        ),
      ),
    );
  }
}

/// Paints the borderless progress hairline for [SpeedKeyHudBadge]:
/// - Origin-anchored bipolar fill with a subtle 3px monochrome origin tick
///   when [originNormalized] is non-null (expanding left/right from baseline).
/// - Left-anchored `0..1` fill when [originNormalized] is `null` (unipolar).
class SpeedKeyProgressPainter extends CustomPainter {
  const SpeedKeyProgressPainter({
    required this.normalized,
    this.originNormalized,
  });

  static const double _originTickWidth = 1.2;
  static const double _originTickHeight = 3.0;
  static const double _originTickAlpha = 0.62;
  static const double _bipolarFillAlpha = 0.85;
  static const double _deviationEpsilon = 0.002;

  final double normalized;
  final double? originNormalized;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final barHeight = LayoutConstants.speedKeyProgressBarHeight.clamp(
      1.0,
      size.height,
    );
    final barTop = (size.height - barHeight) * 0.5;
    final barRect = Rect.fromLTWH(0.0, barTop, size.width, barHeight);
    final trackPaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(
        alpha: LayoutConstants.speedKeyProgressTrackAlpha,
      );
    canvas.drawRect(barRect, trackPaint);

    final origin = originNormalized;
    if (origin != null) {
      final originX = (size.width * origin).clamp(0.0, size.width);
      final valueX = (size.width * normalized).clamp(0.0, size.width);
      final left = originX < valueX ? originX : valueX;
      final right = originX < valueX ? valueX : originX;
      if ((normalized - origin).abs() > _deviationEpsilon && right > left) {
        final fillPaint = Paint()
          ..color = FilmicColors.brassDialAccent.withValues(
            alpha: _bipolarFillAlpha,
          );
        canvas.drawRect(
          Rect.fromLTRB(left, barTop, right, barTop + barHeight),
          fillPaint,
        );
      }
      final tickTop = ((size.height - _originTickHeight) * 0.5).clamp(
        0.0,
        size.height,
      );
      final tickPaint = Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: _originTickAlpha,
        );
      canvas.drawRect(
        Rect.fromLTWH(
          (originX - _originTickWidth * 0.5).clamp(
            0.0,
            (size.width - _originTickWidth).clamp(0.0, size.width),
          ),
          tickTop,
          _originTickWidth,
          _originTickHeight.clamp(0.0, size.height),
        ),
        tickPaint,
      );
      return;
    }

    final fillWidth = (size.width * normalized).clamp(0.0, size.width);
    if (fillWidth > 0.0) {
      final fillPaint = Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: LayoutConstants.speedKeyProgressFillAlpha,
        );
      canvas.drawRect(
        Rect.fromLTWH(0.0, barTop, fillWidth, barHeight),
        fillPaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant SpeedKeyProgressPainter oldDelegate) =>
      oldDelegate.normalized != normalized ||
      oldDelegate.originNormalized != originNormalized;
}

/// Shell overlay mounting the active Speed Key gesture capture layer and
/// borderless [SpeedKeyHudBadge] strictly while a Speed Key is held down.
class SpeedKeyShellOverlay extends StatelessWidget {
  const SpeedKeyShellOverlay({
    super.key,
    required this.controller,
    required this.child,
  });

  final SpeedKeyScrubController controller;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: controller,
      child: child,
      builder: (context, staticChild) {
        if (!controller.isHoldingKey) {
          return staticChild!;
        }
        final topSafeInset = MediaQuery.paddingOf(context).top;
        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            staticChild!,
            Positioned.fill(
              child: MouseRegion(
                cursor: SystemMouseCursors.resizeLeftRight,
                child: Listener(
                  key: FilmicViewfinderKeys.speedKeyGestureLayer,
                  behavior: HitTestBehavior.opaque,
                  onPointerDown: controller.handlePointerDown,
                  onPointerMove: controller.handlePointerMove,
                  onPointerUp: controller.handlePointerUp,
                  onPointerCancel: controller.handlePointerCancel,
                  onPointerSignal: controller.handlePointerSignal,
                  child: const SizedBox.expand(),
                ),
              ),
            ),
            Positioned(
              top: topSafeInset + LayoutConstants.space12,
              left: LayoutConstants.space12,
              right: LayoutConstants.space12,
              child: Center(
                child: Consumer(
                  builder: (context, ref, _) {
                    final activeRecipe = ref.watch(
                      filmicStudioControllerProvider.select(
                        (state) => state.activeRecipe,
                      ),
                    );
                    final snapshot = controller.snapshotFor(activeRecipe);
                    if (snapshot == null) {
                      return const SizedBox.shrink();
                    }
                    return SpeedKeyHudBadge(snapshot: snapshot);
                  },
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
