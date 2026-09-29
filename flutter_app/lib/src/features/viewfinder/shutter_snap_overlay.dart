import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// High-efficiency, `RepaintBoundary`-isolated shutter capture animation overlay.
///
/// Renders three coordinated stages driven by a single [Animation<double>]:
/// 1. Dual-blade focal-plane mechanical shutter curtain + silver-halide optical flash
///    painted directly via [_ShutterCurtainAndFlashPainter] (`repaint: animation`,
///    reusing a single [Paint] instance for zero per-tick heap allocations).
/// 2. Rangefinder exposure confirmation badge (`SNAPPED · FRM-xxxx · <Stock>`).
/// 3. Parabolic flying darkroom contact-print card that detaches from the
///    viewfinder and arcs into the bottom-left roll thumbnail slot.
class ShutterSnapOverlay extends StatefulWidget {
  const ShutterSnapOverlay({
    super.key,
    required this.animation,
    required this.viewfinderRect,
    required this.rollThumbRect,
    required this.snappedRecord,
  });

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
    final previewBytes = record?.developedResult.previewBmpBytes;

    // Pre-build the static bitmap child once per capture so AnimatedBuilder
    // never re-instantiates or re-decodes Image.memory during 60fps ticks.
    final Widget? staticPrintImage =
        (previewBytes != null && previewBytes.isNotEmpty)
            ? Image.memory(
                previewBytes,
                fit: BoxFit.cover,
                gaplessPlayback: true,
                filterQuality: FilterQuality.medium,
              )
            : null;

    final innerViewfinderRect = Rect.fromLTRB(
      widget.viewfinderRect.left + LayoutConstants.space6,
      widget.viewfinderRect.top + LayoutConstants.space4,
      widget.viewfinderRect.right - LayoutConstants.space6,
      widget.viewfinderRect.bottom - LayoutConstants.space4,
    );

    return IgnorePointer(
      child: RepaintBoundary(
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            CustomPaint(
              painter: _ShutterCurtainAndFlashPainter(
                animation: widget.animation,
                viewportRect: innerViewfinderRect,
                workPaint: _painterWorkPaint,
              ),
            ),
            if (record != null && staticPrintImage != null)
              AnimatedBuilder(
                animation: widget.animation,
                child: staticPrintImage,
                builder: (context, imageChild) {
                  final t = widget.animation.value;
                  if (t <= 0.0 || t >= 1.0) {
                    return const SizedBox.shrink();
                  }
                  return Stack(
                    fit: StackFit.expand,
                    children: <Widget>[
                      if (t >= LayoutConstants.shutterFlightStartT &&
                          t <= LayoutConstants.shutterFlightFadeEndT)
                        _buildFlyingPrint(
                          t: t,
                          sourceRect: innerViewfinderRect,
                          targetRect: widget.rollThumbRect,
                          record: record,
                          imageChild: imageChild!,
                        ),
                      if (t >= LayoutConstants.shutterBadgeStartT &&
                          t <= LayoutConstants.shutterBadgeEndT)
                        _buildExposureLockBadge(
                          t: t,
                          sourceRect: innerViewfinderRect,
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

  Widget _buildFlyingPrint({
    required double t,
    required Rect sourceRect,
    required Rect targetRect,
    required CapturedFrameRecord record,
    required Widget imageChild,
  }) {
    final rawFlight = ((t - LayoutConstants.shutterFlightStartT) /
            (LayoutConstants.shutterFlightLandT -
                LayoutConstants.shutterFlightStartT))
        .clamp(0.0, 1.0);
    final posU = Curves.easeInOutCubic.transform(rawFlight);
    final sizeU = Curves.easeOutCubic.transform(rawFlight);

    final p0 = sourceRect.center;
    final p2 = targetRect.center;
    final p1 = Offset(
      ui.lerpDouble(p0.dx, p2.dx, 0.28)!,
      math.min(p0.dy, p2.dy) - LayoutConstants.shutterFlightArcLiftPx,
    );

    final omt = 1.0 - posU;
    final currentCenter = Offset(
      (omt * omt * p0.dx) + (2.0 * omt * posU * p1.dx) + (posU * posU * p2.dx),
      (omt * omt * p0.dy) + (2.0 * omt * posU * p1.dy) + (posU * posU * p2.dy),
    );

    final startWidth =
        sourceRect.width * LayoutConstants.shutterFlightStartScale;
    final startHeight =
        sourceRect.height * LayoutConstants.shutterFlightStartScale;
    final currentWidth = ui.lerpDouble(startWidth, targetRect.width, sizeU)!;
    final currentHeight = ui.lerpDouble(startHeight, targetRect.height, sizeU)!;

    // Fade in swiftly upon shutter parting, hold solid across trajectory,
    // and cross-fade out as the roll thumbnail springs at impact.
    double opacity = 1.0;
    const fadeInSpan = 0.05;
    if (t < LayoutConstants.shutterFlightStartT + fadeInSpan) {
      opacity = ((t - LayoutConstants.shutterFlightStartT) / fadeInSpan)
          .clamp(0.0, 1.0);
    } else if (t > LayoutConstants.shutterFlightLandT - 0.02) {
      final fadeOutSpan = LayoutConstants.shutterFlightFadeEndT -
          (LayoutConstants.shutterFlightLandT - 0.02);
      opacity = (1.0 -
              ((t - (LayoutConstants.shutterFlightLandT - 0.02)) / fadeOutSpan))
          .clamp(0.0, 1.0);
    }

    // Dissolve the contact-sheet rebate footer cleanly while the card is still large
    // (> 180px wide) so it never clips or crowds as the card approaches 46x46 px.
    final footerAlpha = (1.0 -
            (sizeU / LayoutConstants.shutterFlightFooterFadeEndU))
        .clamp(0.0, 1.0);

    final tiltAngle =
        math.sin(posU * math.pi) * LayoutConstants.shutterFlightMaxTiltRad;
    final cornerRadius = ui.lerpDouble(
      LayoutConstants.radiusViewfinder,
      LayoutConstants.radiusMedium,
      sizeU,
    )!;

    return Positioned(
      left: currentCenter.dx - (currentWidth * 0.5),
      top: currentCenter.dy - (currentHeight * 0.5),
      width: currentWidth,
      height: currentHeight,
      child: Opacity(
        opacity: opacity,
        child: Transform.rotate(
          angle: tiltAngle,
          child: Container(
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis,
              borderRadius: BorderRadius.circular(cornerRadius),
              border: Border.all(
                color: Color.lerp(
                  FilmicColors.silverHalidePrimary,
                  FilmicColors.brassDialAccent,
                  posU * 0.75,
                )!,
                width: ui.lerpDouble(2.4, 1.6, sizeU)!,
              ),
              boxShadow: <BoxShadow>[
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.58 * opacity),
                  blurRadius: ui.lerpDouble(24.0, 8.0, sizeU)!,
                  offset: Offset(0.0, ui.lerpDouble(10.0, 3.0, sizeU)!),
                ),
              ],
            ),
            clipBehavior: Clip.antiAlias,
            child: Stack(
              fit: StackFit.expand,
              children: <Widget>[
                imageChild,
                if (footerAlpha > 0.02)
                  Positioned(
                    left: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    child: Opacity(
                      opacity: footerAlpha,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space8,
                          vertical: LayoutConstants.space4,
                        ),
                        color:
                            FilmicColors.obsidianChassis.withValues(alpha: 0.82),
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          alignment: Alignment.centerLeft,
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              Text(
                                record.id,
                                style: FilmicTheme.microEngravedStyle.copyWith(
                                  color: FilmicColors.brassDialAccent,
                                  fontSize: 9.5,
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                              const SizedBox(width: LayoutConstants.space8),
                              Text(
                                '${record.captureMode.code} · ${record.stockPreset.code}',
                                style: FilmicTheme.microEngravedStyle.copyWith(
                                  color: FilmicColors.silverHalidePrimary,
                                  fontSize: 9.0,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildExposureLockBadge({
    required double t,
    required Rect sourceRect,
    required CapturedFrameRecord record,
  }) {
    double alpha = 1.0;
    double slideY = 0.0;
    if (t < LayoutConstants.shutterBadgeFadeInEndT) {
      final p = ((t - LayoutConstants.shutterBadgeStartT) /
              (LayoutConstants.shutterBadgeFadeInEndT -
                  LayoutConstants.shutterBadgeStartT))
          .clamp(0.0, 1.0);
      alpha = Curves.easeOut.transform(p);
      slideY = (1.0 - alpha) * -6.0;
    } else if (t > LayoutConstants.shutterBadgeHoldEndT) {
      final p = ((t - LayoutConstants.shutterBadgeHoldEndT) /
              (LayoutConstants.shutterBadgeEndT -
                  LayoutConstants.shutterBadgeHoldEndT))
          .clamp(0.0, 1.0);
      alpha = 1.0 - Curves.easeIn.transform(p);
      slideY = p * -4.0;
    }

    return Positioned(
      left: sourceRect.left,
      right: sourceRect.width > 0 ? null : 0.0,
      width: sourceRect.width > 0 ? sourceRect.width : null,
      top: sourceRect.top + LayoutConstants.space12 + slideY,
      child: Opacity(
        opacity: alpha,
        child: Center(
          child: Container(
            key: const Key('shutter_snap_confirmation_pill'),
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
              vertical: LayoutConstants.space4,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(alpha: 0.88),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              border: Border.all(
                color: FilmicColors.brassDialAccent.withValues(alpha: 0.80),
              ),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Container(
                  width: 6.0,
                  height: 6.0,
                  decoration: BoxDecoration(
                    color: Color(0xFF000000 | record.stockPreset.accentHex),
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                Text(
                  'SNAPPED · ${record.id} · ${record.stockPreset.name}',
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.6,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _ShutterCurtainAndFlashPainter extends CustomPainter {
  const _ShutterCurtainAndFlashPainter({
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
    if (t <= 0.0 ||
        t > LayoutConstants.shutterFlashEndT ||
        viewportRect.isEmpty) {
      return;
    }

    final rrect = RRect.fromRectAndRadius(
      viewportRect,
      const Radius.circular(LayoutConstants.radiusViewfinder),
    );

    canvas.save();
    canvas.clipRRect(rrect);

    // 1. Dual-blade vertical focal-plane mechanical shutter curtain (drawn first).
    if (t <= LayoutConstants.shutterCurtainOpenEnd) {
      final double closure;
      if (t <= LayoutConstants.shutterCurtainCloseEnd) {
        final p =
            (t / LayoutConstants.shutterCurtainCloseEnd).clamp(0.0, 1.0);
        closure = Curves.easeInQuad.transform(p) *
            LayoutConstants.shutterCurtainPeakCoverage;
      } else {
        final p = ((t - LayoutConstants.shutterCurtainCloseEnd) /
                (LayoutConstants.shutterCurtainOpenEnd -
                    LayoutConstants.shutterCurtainCloseEnd))
            .clamp(0.0, 1.0);
        closure = (1.0 - Curves.easeOutCubic.transform(p)) *
            LayoutConstants.shutterCurtainPeakCoverage;
      }

      final bladeHeight = (viewportRect.height * 0.5) * closure;
      if (bladeHeight > 0.5) {
        final topBladeRect = Rect.fromLTWH(
          viewportRect.left,
          viewportRect.top,
          viewportRect.width,
          bladeHeight,
        );
        final bottomBladeRect = Rect.fromLTWH(
          viewportRect.left,
          viewportRect.bottom - bladeHeight,
          viewportRect.width,
          bladeHeight,
        );

        workPaint
          ..style = PaintingStyle.fill
          ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.94);
        canvas.drawRect(topBladeRect, workPaint);
        canvas.drawRect(bottomBladeRect, workPaint);

        // Subtle horizontal titanium shutter leaf slat lines.
        workPaint
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.0
          ..color = FilmicColors.hairlineDivider.withValues(alpha: 0.45);
        for (final frac in const <double>[0.33, 0.66]) {
          final topSlatY = topBladeRect.top + (bladeHeight * frac);
          final bottomSlatY = bottomBladeRect.bottom - (bladeHeight * frac);
          canvas.drawLine(
            Offset(viewportRect.left, topSlatY),
            Offset(viewportRect.right, topSlatY),
            workPaint,
          );
          canvas.drawLine(
            Offset(viewportRect.left, bottomSlatY),
            Offset(viewportRect.right, bottomSlatY),
            workPaint,
          );
        }

        // Brushed-brass leading edges along the exposure slit.
        workPaint
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.8
          ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.92);
        canvas.drawLine(
          Offset(viewportRect.left, topBladeRect.bottom),
          Offset(viewportRect.right, topBladeRect.bottom),
          workPaint,
        );
        canvas.drawLine(
          Offset(viewportRect.left, bottomBladeRect.top),
          Offset(viewportRect.right, bottomBladeRect.top),
          workPaint,
        );
      }
    }

    // 2. Silver-halide optical afterglow & rangefinder frame-line flash (drawn on top).
    if (t <= LayoutConstants.shutterFlashEndT) {
      final double flashAlpha;
      if (t <= LayoutConstants.shutterFlashPeakT) {
        flashAlpha = (t / LayoutConstants.shutterFlashPeakT).clamp(0.0, 1.0);
      } else {
        final decay = (t - LayoutConstants.shutterFlashPeakT) /
            (LayoutConstants.shutterFlashEndT -
                LayoutConstants.shutterFlashPeakT);
        flashAlpha = 1.0 - Curves.easeOutQuad.transform(decay.clamp(0.0, 1.0));
      }

      if (flashAlpha > 0.0) {
        workPaint
          ..style = PaintingStyle.fill
          ..color = FilmicColors.silverHalidePrimary
              .withValues(alpha: flashAlpha * 0.18);
        canvas.drawRect(viewportRect, workPaint);

        workPaint
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.6
          ..color = Color.lerp(
            FilmicColors.brassDialAccent,
            FilmicColors.silverHalidePrimary,
            flashAlpha * 0.65,
          )!
              .withValues(alpha: flashAlpha * 0.92);
        canvas.drawRRect(rrect.deflate(1.3), workPaint);
      }
    }

    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _ShutterCurtainAndFlashPainter oldDelegate) =>
      oldDelegate.viewportRect != viewportRect ||
      oldDelegate.animation != animation;
}
