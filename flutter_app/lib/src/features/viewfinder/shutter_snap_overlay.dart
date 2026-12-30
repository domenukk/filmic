import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';

/// Crisp, non-obscuring rangefinder optical shutter blink and compact flying
/// contact-print frame: the single shutter feedback, like a mechanical camera.
///
/// Designed for zero GPU/UI thread contention and uninterrupted live viewfinder
/// visibility during still photo capture:
/// 1. Subtle optical leaf-shutter blink (`_OpticalShutterBlinkPainter`,
///    [_blinkPeakAlpha] = `0.28`, `repaint: animation`, reusing a single [Paint]
///    instance with zero per-tick allocations and zero bitmap decoding).
/// 2. Compact gliding contact-print outline (`shutter_flying_capture_card`)
///    starting at `0.42` scale with low initial opacity so the live viewfinder
///    center remains clear as the frame glides into the bottom-left film gate.
///
/// There is deliberately no text confirmation: the frame landing in the film
/// gate is the confirmation, so the shutter reads as one motion, not two.
class ShutterSnapOverlay extends StatefulWidget {
  const ShutterSnapOverlay({
    super.key,
    required this.animation,
    required this.viewfinderRect,
    required this.rollThumbRect,
    required this.snappedRecord,
  });

  static const double _blinkPeakAlpha = 0.28;
  static const double _flightStartScale = 0.42;
  static const double _flightPeakScale = 0.46;
  static const double _flightPeakFraction = 0.22;
  static const double _flightStartOpacity = 0.26;
  static const double _flightMidOpacity = 0.68;
  static const double _flightEndOpacity = 0.84;
  static const double _flightFillAlpha = 0.14;
  static const double _flightBorderWidth = 1.25;
  static const double _centerFactor = 0.5;

  final Animation<double> animation;
  final Rect viewfinderRect;
  final Rect rollThumbRect;
  final CapturedFrameRecord? snappedRecord;

  @override
  State<ShutterSnapOverlay> createState() => _ShutterSnapOverlayState();
}

class _ShutterSnapOverlayState extends State<ShutterSnapOverlay> {
  final Paint _painterWorkPaint = Paint();

  @override
  Widget build(BuildContext context) {
    final record = widget.snappedRecord;
    final innerViewfinderRect = widget.viewfinderRect;
    final targetRollRect = widget.rollThumbRect;

    return IgnorePointer(
      child: RepaintBoundary(
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            CustomPaint(
              painter: _OpticalShutterBlinkPainter(
                animation: widget.animation,
                viewportRect: innerViewfinderRect,
                workPaint: _painterWorkPaint,
              ),
            ),
            if (record != null)
              AnimatedBuilder(
                animation: widget.animation,
                builder: (context, _) {
                  final t = widget.animation.value;
                  final showFlight =
                      !innerViewfinderRect.isEmpty &&
                      !targetRollRect.isEmpty &&
                      t >= LayoutConstants.shutterCurtainCloseEnd &&
                      t <= LayoutConstants.shutterFlightLandT;
                  if (!showFlight) {
                    return const SizedBox.shrink();
                  }
                  return Stack(
                    fit: StackFit.expand,
                    children: <Widget>[
                      _buildFlyingCaptureCard(
                        t: t,
                        sourceRect: innerViewfinderRect,
                        destinationRect: targetRollRect,
                        record: record,
                      ),
                    ],
                  );
                },
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildFlyingCaptureCard({
    required double t,
    required Rect sourceRect,
    required Rect destinationRect,
    required CapturedFrameRecord record,
  }) {
    final geometry = _FlyingCardGeometry.evaluate(
      t: t,
      sourceRect: sourceRect,
      destinationRect: destinationRect,
    );
    final borderColor = Color.lerp(
      FilmicColors.silverHalidePrimary,
      record.stockPreset.accentColor,
      geometry.flightProgress,
    )!;
    final cornerRadius =
        LayoutConstants.radiusViewfinder * (1.0 - geometry.flightProgress) +
        LayoutConstants.radiusSmall * geometry.flightProgress;

    return Positioned.fromRect(
      rect: geometry.rect,
      child: Opacity(
        opacity: geometry.opacity,
        child: DecoratedBox(
          key: FilmicViewfinderKeys.shutterFlyingCaptureCard,
          decoration: BoxDecoration(
            color: FilmicColors.obsidianChassis.withValues(
              alpha:
                  ShutterSnapOverlay._flightFillAlpha *
                  (1.0 - geometry.flightProgress),
            ),
            borderRadius: BorderRadius.circular(cornerRadius),
            border: Border.all(
              color: borderColor,
              width: ShutterSnapOverlay._flightBorderWidth,
            ),
          ),
        ),
      ),
    );
  }
}

class _OpticalShutterBlinkPainter extends CustomPainter {
  const _OpticalShutterBlinkPainter({
    required this.animation,
    required this.viewportRect,
    required this.workPaint,
  }) : super(repaint: animation);

  final Animation<double> animation;
  final Rect viewportRect;
  final Paint workPaint;

  @override
  void paint(Canvas canvas, Size size) {
    final t = animation.value;
    if (t <= 0.0 || viewportRect.isEmpty) {
      return;
    }

    if (t <= LayoutConstants.shutterCurtainOpenEnd) {
      _paintCurtainBlink(canvas, t);
    }
  }

  void _paintCurtainBlink(Canvas canvas, double t) {
    final double envelope;
    if (t <= LayoutConstants.shutterCurtainCloseEnd) {
      final p = (t / LayoutConstants.shutterCurtainCloseEnd).clamp(0.0, 1.0);
      envelope = Curves.easeOutQuad.transform(p);
    } else {
      final p =
          ((t - LayoutConstants.shutterCurtainCloseEnd) /
                  (LayoutConstants.shutterCurtainOpenEnd -
                      LayoutConstants.shutterCurtainCloseEnd))
              .clamp(0.0, 1.0);
      envelope = 1.0 - Curves.easeOutCubic.transform(p);
    }
    if (envelope > 0.0) {
      workPaint
        ..style = PaintingStyle.fill
        ..color = FilmicColors.obsidianChassis.withValues(
          alpha: (envelope * ShutterSnapOverlay._blinkPeakAlpha).clamp(
            0.0,
            1.0,
          ),
        );
      canvas.drawRect(viewportRect, workPaint);
    }
  }

  @override
  bool shouldRepaint(covariant _OpticalShutterBlinkPainter oldDelegate) =>
      oldDelegate.viewportRect != viewportRect ||
      oldDelegate.animation != animation;
}

final class _FlyingCardGeometry {
  const _FlyingCardGeometry({
    required this.rect,
    required this.opacity,
    required this.flightProgress,
  });

  final Rect rect;
  final double opacity;
  final double flightProgress;

  static _FlyingCardGeometry evaluate({
    required double t,
    required Rect sourceRect,
    required Rect destinationRect,
  }) {
    final rawProgress =
        ((t - LayoutConstants.shutterCurtainCloseEnd) /
                (LayoutConstants.shutterFlightLandT -
                    LayoutConstants.shutterCurtainCloseEnd))
            .clamp(0.0, 1.0);
    final curvedProgress = Curves.easeInOutCubic.transform(rawProgress);
    final double startScale;
    final double opacity;
    if (rawProgress <= ShutterSnapOverlay._flightPeakFraction) {
      final lift = (rawProgress / ShutterSnapOverlay._flightPeakFraction).clamp(
        0.0,
        1.0,
      );
      final easedLift = Curves.easeOutCubic.transform(lift);
      startScale =
          ShutterSnapOverlay._flightStartScale +
          (ShutterSnapOverlay._flightPeakScale -
                  ShutterSnapOverlay._flightStartScale) *
              easedLift;
      opacity =
          ShutterSnapOverlay._flightStartOpacity +
          (ShutterSnapOverlay._flightMidOpacity -
                  ShutterSnapOverlay._flightStartOpacity) *
              easedLift;
    } else {
      final glide =
          ((rawProgress - ShutterSnapOverlay._flightPeakFraction) /
                  (1.0 - ShutterSnapOverlay._flightPeakFraction))
              .clamp(0.0, 1.0);
      startScale = ShutterSnapOverlay._flightPeakScale;
      opacity =
          ShutterSnapOverlay._flightMidOpacity +
          (ShutterSnapOverlay._flightEndOpacity -
                  ShutterSnapOverlay._flightMidOpacity) *
              glide;
    }

    final initialWidth = sourceRect.width * startScale;
    final initialHeight = sourceRect.height * startScale;
    final initialRect = Rect.fromCenter(
      center: Offset(
        sourceRect.left + sourceRect.width * ShutterSnapOverlay._centerFactor,
        sourceRect.top + sourceRect.height * ShutterSnapOverlay._centerFactor,
      ),
      width: initialWidth,
      height: initialHeight,
    );
    final interpolatedRect = Rect.lerp(
      initialRect,
      destinationRect,
      curvedProgress,
    )!;
    return _FlyingCardGeometry(
      rect: interpolatedRect,
      opacity: opacity.clamp(0.0, 1.0),
      flightProgress: curvedProgress,
    );
  }
}
