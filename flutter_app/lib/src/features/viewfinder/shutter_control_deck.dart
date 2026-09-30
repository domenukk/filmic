import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';

part 'shutter_control_deck_painters.dart';

/// Rangefinder bottom control deck containing:
/// - Left: 35mm sprocketed film-gate thumbnail + recessed mechanical frame counter (`EXP 1`)
/// - Center: Threaded cable-release shutter plunger + coupled Film-Advance Ratchet Thumb Lever
/// - Right: Recessed film canister reminder window (opens Film Lab)
class ShutterControlDeck extends StatelessWidget {
  const ShutterControlDeck({
    super.key,
    required this.studioState,
    required this.onOpenDarkroom,
    required this.onTriggerShutter,
    required this.onOpenFilmLab,
    this.onRewindRoll,
    this.shutterAnimation,
    this.rollThumbnailKey,
    this.previousCaptureBeforeSnap,
    this.previousRollCountBeforeSnap,
  });

  final FilmicStudioState studioState;
  final VoidCallback onOpenDarkroom;
  /// `null` while no camera is live: the release is drawn dimmed and inert.
  final VoidCallback? onTriggerShutter;
  final VoidCallback onOpenFilmLab;
  final VoidCallback? onRewindRoll;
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
        horizontal: LayoutConstants.space20,
        vertical: LayoutConstants.space6,
      ),
      color: FilmicColors.obsidianChassis,
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: <Widget>[
          Expanded(
            child: Align(
              alignment: Alignment.centerLeft,
              child: _RollThumbnailButton(
                latestCapture: latestCapture,
                rollCount: studioState.capturedRoll.length,
                filmRollSession: studioState.filmRollSession,
                counterRotationTurns:
                    studioState.captureOrientation.counterRotationTurns,
                previousCapture: previousCaptureBeforeSnap,
                previousRollCount: previousRollCountBeforeSnap,
                shutterAnimation: shutterAnimation,
                thumbnailBoxKey: rollThumbnailKey,
                onTap: onOpenDarkroom,
                onRewindRoll: onRewindRoll ??
                    () => unawaited(
                          ProviderScope.containerOf(context, listen: false)
                              .read(filmicStudioControllerProvider.notifier)
                              .rewindFilmRoll(),
                        ),
              ),
            ),
          ),
          _ShutterReleaseAssembly(
            isVideoMode: studioState.captureMode == CaptureMode.video,
            onPressed: studioState.captureMode == CaptureMode.video
                ? (studioState.canReleaseShutter
                    ? () => unawaited(
                          ProviderScope.containerOf(context, listen: false)
                              .read(filmicStudioControllerProvider.notifier)
                              .toggleVideoCapture(),
                        )
                    : null)
                : onTriggerShutter,
            shutterAnimation: shutterAnimation,
          ),
          Expanded(
            child: Align(
              alignment: Alignment.centerRight,
              child: _FilmLabLauncherButton(
                stockCode: preset.code,
                isoSpeed: studioState.activeRecipe.iso,
                accentColor: preset.accentColor,
                onTap: onOpenFilmLab,
              ),
            ),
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
    required this.filmRollSession,
    required this.onTap,
    required this.onRewindRoll,
    this.counterRotationTurns = 0.0,
    this.previousCapture,
    this.previousRollCount,
    this.shutterAnimation,
    this.thumbnailBoxKey,
  });

  final CapturedFrameRecord? latestCapture;
  final int rollCount;
  final FilmRollSession filmRollSession;
  final double counterRotationTurns;
  final CapturedFrameRecord? previousCapture;
  final int? previousRollCount;
  final Animation<double>? shutterAnimation;
  final GlobalKey? thumbnailBoxKey;
  final VoidCallback onTap;
  final VoidCallback onRewindRoll;

  Widget _buildThumbContent(CapturedFrameRecord? capture) {
    final thumbBytes = capture?.summary.previewBmpBytes;
    if (thumbBytes != null && thumbBytes.isNotEmpty) {
      return Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Image.memory(
            thumbBytes,
            fit: BoxFit.cover,
            gaplessPlayback: true,
          ),
          const IgnorePointer(
            child: CustomPaint(
              painter: _FilmGateSprocketPainter(),
            ),
          ),
        ],
      );
    }
    return const FilmCanisterIcon(
      size: 20.0,
      accentColor: FilmicColors.brassDialAccent,
    );
  }

  @override
  Widget build(BuildContext context) {
    final latestThumbWidget = _buildThumbContent(latestCapture);
    final previousThumbWidget = previousCapture != null
        ? _buildThumbContent(previousCapture)
        : latestThumbWidget;
    final anim = shutterAnimation;

    return InkWell(
      key: const Key('workspace_nav_darkroom'),
      borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
      onTap: onTap,
          child: RepaintBoundary(
            child: anim == null
                ? _buildAnimatedStack(
                    scale: 1.0,
                    landingGlow: 0.0,
                    counterTickShiftY: 0.0,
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
                      double counterTickShiftY = 0.0;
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
                        counterTickShiftY =
                            (1.0 - Curves.easeOutBack.transform(landP)) * 5.0;
                      }

                      return _buildAnimatedStack(
                        scale: scale,
                        landingGlow: landingGlow,
                        impactRingScale: impactRingScale,
                        impactRingAlpha: impactRingAlpha,
                        counterTickShiftY: counterTickShiftY,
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
    );
  }

  Widget _buildAnimatedStack({
    required double scale,
    required double landingGlow,
    required double counterTickShiftY,
    required Widget thumbChild,
    required int displayedCount,
    double impactRingScale = 1.0,
    double impactRingAlpha = 0.0,
  }) {
    final borderColor = Color.lerp(
      FilmicColors.silverHalidePrimary.withValues(alpha: 0.38),
      FilmicColors.brassDialAccent,
      landingGlow,
    )!;

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Stack(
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
              child: Container(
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
            ),
          ],
        ),
        if (displayedCount > 0 ||
            filmRollSession.phase != FilmRollPhase.unloaded) ...<Widget>[
          const SizedBox(width: LayoutConstants.space6),
          // Recessed Leica-style mechanical exposure frame counter window.
          Flexible(
            child: AnimatedRotation(
              key: const Key('viewfinder_roll_counter_rotation'),
              turns: counterRotationTurns,
              duration: const Duration(
                milliseconds: LayoutConstants.counterRotationDurationMs,
              ),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 6.0,
                  vertical: 3.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.obsidianChassis,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusSmall),
                  border: Border.all(
                    color: Color.lerp(
                      FilmicColors.hairlineDivider,
                      FilmicColors.brassDialAccent,
                      0.45 + (landingGlow * 0.55),
                    )!,
                  ),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: <Widget>[
                    if (filmRollSession.phase !=
                        FilmRollPhase.unloaded) ...<Widget>[
                      Text(
                        'REM ${filmRollSession.remainingExposures}',
                        key: const Key('roll_remaining_counter_drum'),
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.brassDialAccent,
                          fontSize: 9.5,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      if (filmRollSession.phase ==
                          FilmRollPhase.readyToRewind)
                        GestureDetector(
                          key: const Key('rewind_film_roll_button'),
                          behavior: HitTestBehavior.opaque,
                          onTap: onRewindRoll,
                          child: Padding(
                            padding: const EdgeInsets.only(top: 1.0),
                            child: Text(
                              'REWIND',
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: FilmicColors.brassDialAccent,
                                fontSize: 7.5,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ),
                        ),
                    ] else ...<Widget>[
                      Text(
                        'EXP',
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.seleniumSecondary,
                          fontSize: 7.5,
                          letterSpacing: 0.6,
                        ),
                      ),
                      ClipRect(
                        child: Transform.translate(
                          offset: Offset(0.0, counterTickShiftY),
                          child: Text(
                            '$displayedCount',
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: landingGlow > 0.35
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.silverHalidePrimary,
                              fontSize: 11.0,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// Paints subtle 35mm sprocket holes along the top & bottom rebate of the film gate thumbnail.
class _FilmGateSprocketPainter extends CustomPainter {
  const _FilmGateSprocketPainter();

  @override
  void paint(Canvas canvas, Size size) {
    const stripH = 4.2;
    final rebatePaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.72)
      ..style = PaintingStyle.fill;
    canvas.drawRect(Rect.fromLTWH(0.0, 0.0, size.width, stripH), rebatePaint);
    canvas.drawRect(
      Rect.fromLTWH(0.0, size.height - stripH, size.width, stripH),
      rebatePaint,
    );

    final holePaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.48)
      ..style = PaintingStyle.fill;
    const holeW = 3.2;
    const holeH = 1.8;
    const pitch = 7.2;
    for (double x = 4.0; x + holeW <= size.width - 2.0; x += pitch) {
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(x, (stripH - holeH) * 0.5, holeW, holeH),
          const Radius.circular(0.5),
        ),
        holePaint,
      );
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(
            x,
            size.height - stripH + ((stripH - holeH) * 0.5),
            holeW,
            holeH,
          ),
          const Radius.circular(0.5),
        ),
        holePaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _FilmGateSprocketPainter oldDelegate) => false;
}

/// Minimalist Leica M / Fujifilm X100 style tactile shutter release assembly.
///
/// Features:
/// - 72 pt diameter precision-machined satin aluminium outer bezel
/// - 58 pt diameter tactile matte center release disc with smooth spring micro-compression
/// - Concentric threaded cable-release recess detail in the center
/// - Responsive haptic feedback (HapticPattern.shutterThump) and clear visual pressed states
/// - Integrated tactile film advance gesture handler for mechanical winding feel
class _ShutterReleaseAssembly extends StatefulWidget {
  const _ShutterReleaseAssembly({
    required this.onPressed,
    this.isVideoMode = false,
    this.shutterAnimation,
  });

  final VoidCallback? onPressed;
  final bool isVideoMode;
  final Animation<double>? shutterAnimation;

  @override
  State<_ShutterReleaseAssembly> createState() =>
      _ShutterReleaseAssemblyState();
}

class _ShutterReleaseAssemblyState extends State<_ShutterReleaseAssembly> {
  bool _isPressed = false;
  double _manualLeverPull = 0.0;
  bool _firedDuringDrag = false;

  void _handleLeverDragUpdate(DragUpdateDetails details) {
    if (details.delta.dx.abs() > 0.0) {
      unawaited(
        FilmicHapticService.instance.trigger(
          HapticPattern.filmLeverTensionRamp,
        ),
      );
    }
    final onPressed = widget.onPressed;
    if (onPressed == null) {
      return;
    }
    setState(() {
      _manualLeverPull =
          (_manualLeverPull + (details.delta.dx / 40.0)).clamp(0.0, 1.0);
    });
    if (_manualLeverPull >= 0.48 && !_firedDuringDrag) {
      _firedDuringDrag = true;
      unawaited(
        FilmicHapticService.instance.trigger(
          HapticPattern.shutterThump,
        ),
      );
      onPressed();
    }
  }

  void _handleLeverDragEnd(DragEndDetails details) {
    final onPressed = widget.onPressed;
    if (onPressed != null && !_firedDuringDrag && _manualLeverPull >= 0.25) {
      unawaited(
        FilmicHapticService.instance.trigger(
          HapticPattern.shutterThump,
        ),
      );
      onPressed();
    }
    setState(() {
      _manualLeverPull = 0.0;
      _firedDuringDrag = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final anim = widget.shutterAnimation;
    final isEnabled = widget.onPressed != null;
    const buttonDiameter = LayoutConstants.shutterButtonOuterDiameter;

    return Opacity(
      opacity: isEnabled ? 1.0 : LayoutConstants.shutterDisabledOpacity,
      child: SizedBox(
        width: buttonDiameter,
        height: buttonDiameter,
        child: Semantics(
          button: true,
          enabled: isEnabled,
          label: 'Shutter Release',
          child: GestureDetector(
            key: const Key('film_advance_lever'),
            behavior: HitTestBehavior.opaque,
            onHorizontalDragUpdate: isEnabled ? _handleLeverDragUpdate : null,
            onHorizontalDragEnd: isEnabled ? _handleLeverDragEnd : null,
            child: GestureDetector(
              key: const Key('shutter_release_button'),
              behavior: HitTestBehavior.opaque,
              onTapDown: isEnabled
                  ? (_) => setState(() => _isPressed = true)
                  : null,
              onTapUp: isEnabled
                  ? (_) => setState(() => _isPressed = false)
                  : null,
              onTapCancel: () {
                if (_isPressed) {
                  setState(() => _isPressed = false);
                }
              },
              onTap: isEnabled
                  ? () {
                      unawaited(
                        FilmicHapticService.instance.trigger(
                          HapticPattern.shutterThump,
                        ),
                      );
                      widget.onPressed?.call();
                    }
                  : null,
              child: RepaintBoundary(
                  child: anim == null
                      ? _buildShutter(
                          innerScale: _isPressed ? 0.94 : 1.0,
                          rippleScale: 1.0,
                          rippleAlpha: 0.0,
                          isPressed: _isPressed,
                        )
                      : AnimatedBuilder(
                          animation: anim,
                          builder: (context, _) {
                            final t = anim.value;
                            if (t <= 0.0 ||
                                t >= LayoutConstants.shutterButtonReboundEndT) {
                              return _buildShutter(
                                innerScale: _isPressed ? 0.94 : 1.0,
                                rippleScale: 1.0,
                                rippleAlpha: 0.0,
                                isPressed: _isPressed,
                              );
                            }

                            double innerScale = 1.0;
                            if (t <= LayoutConstants.shutterButtonPressPeakT) {
                              final p =
                                  (t / LayoutConstants.shutterButtonPressPeakT)
                                      .clamp(0.0, 1.0);
                              final curved = Curves.easeOutQuad.transform(p);
                              innerScale = ui.lerpDouble(
                                1.0,
                                LayoutConstants.shutterButtonMinScale,
                                curved,
                              )!;
                            } else {
                              final p = ((t -
                                          LayoutConstants
                                              .shutterButtonPressPeakT) /
                                      (LayoutConstants
                                              .shutterButtonReboundEndT -
                                          LayoutConstants
                                              .shutterButtonPressPeakT))
                                  .clamp(0.0, 1.0);
                              final reboundCurve =
                                  Curves.easeOutBack.transform(p);
                              innerScale = ui.lerpDouble(
                                LayoutConstants.shutterButtonMinScale,
                                1.0,
                                reboundCurve,
                              )!;
                            }

                            final rippleProgress =
                                (t / LayoutConstants.shutterButtonReboundEndT)
                                    .clamp(0.0, 1.0);
                            final rippleScale = ui.lerpDouble(
                              1.0,
                              LayoutConstants.shutterRippleMaxScale,
                              Curves.easeOutCubic.transform(rippleProgress),
                            )!;
                            final rippleAlpha =
                                (1.0 - rippleProgress).clamp(0.0, 1.0) * 0.72;

                            return _buildShutter(
                              innerScale: innerScale,
                              rippleScale: rippleScale,
                              rippleAlpha: rippleAlpha,
                              isPressed: _isPressed,
                            );
                          },
                        ),
                ),
              ),
            ),
          ),
        ),
      );
  }

  Widget _buildShutter({
    required double innerScale,
    required double rippleScale,
    required double rippleAlpha,
    required bool isPressed,
  }) {
    return SizedBox(
      width: LayoutConstants.shutterButtonOuterDiameter,
      height: LayoutConstants.shutterButtonOuterDiameter,
      child: Stack(
        alignment: Alignment.center,
        clipBehavior: Clip.none,
        children: <Widget>[
          // Shutter actuation halo ripple wave
          if (rippleAlpha > 0.01)
            Transform.scale(
              scale: rippleScale,
              child: Container(
                width: LayoutConstants.shutterButtonOuterDiameter,
                height: LayoutConstants.shutterButtonOuterDiameter,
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

          // 72 pt Precision-Machined Satin Aluminium Outer Bezel
          Container(
            width: LayoutConstants.shutterButtonOuterDiameter,
            height: LayoutConstants.shutterButtonOuterDiameter,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              gradient: const LinearGradient(
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
                colors: <Color>[
                  Color(0xFFE8EAEF),
                  Color(0xFFB4B9C2),
                  Color(0xFFD6DAE2),
                  Color(0xFF888E98),
                ],
                stops: <double>[0.0, 0.35, 0.65, 1.0],
              ),
              boxShadow: <BoxShadow>[
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.55),
                  blurRadius: 6.0,
                  offset: const Offset(0.0, 2.5),
                ),
              ],
              border: Border.all(
                color: FilmicColors.obsidianChassis.withValues(alpha: 0.35),
                width: 0.8,
              ),
            ),
            alignment: Alignment.center,
            // Precision-milled concentric knurling groove
            child: Container(
              width: LayoutConstants.shutterButtonOuterDiameter - 6.0,
              height: LayoutConstants.shutterButtonOuterDiameter - 6.0,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(
                  color: const Color(0xFF6F747D).withValues(alpha: 0.45),
                  width: 0.8,
                ),
              ),
              alignment: Alignment.center,
              // 58 pt Tactile Matte Center Release Disc with Micro-Compression
              child: Transform.scale(
                scale: innerScale,
                child: Container(
                  key: widget.isVideoMode
                      ? const Key('video_red_shutter_indicator')
                      : null,
                  width: LayoutConstants.shutterButtonInnerDiameter,
                  height: LayoutConstants.shutterButtonInnerDiameter,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    gradient: widget.isVideoMode
                        ? const RadialGradient(
                            colors: <Color>[
                              Color(0xFFFF4848),
                              FilmicColors.safelightRedAccent,
                            ],
                          )
                        : RadialGradient(
                            colors: <Color>[
                              isPressed
                                  ? const Color(0xFFD4D7DC)
                                  : const Color(0xFFFAFBFD),
                              isPressed
                                  ? const Color(0xFFB8BCC4)
                                  : const Color(0xFFDEE1E6),
                            ],
                            stops: const <double>[0.65, 1.0],
                          ),
                    boxShadow: <BoxShadow>[
                      BoxShadow(
                        color: Colors.black
                            .withValues(alpha: isPressed ? 0.45 : 0.22),
                        blurRadius: isPressed ? 2.0 : 4.0,
                        offset: Offset(0.0, isPressed ? 0.5 : 1.5),
                      ),
                    ],
                  ),
                  alignment: Alignment.center,
                  // Concentric Threaded Cable-Release Recess Detail
                  child: Container(
                    width: 14.0,
                    height: 14.0,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: FilmicColors.obsidianChassis,
                      border: Border.all(
                        color: FilmicColors.brassDialAccent
                            .withValues(alpha: 0.78),
                        width: 1.2,
                      ),
                      boxShadow: <BoxShadow>[
                        BoxShadow(
                          color: Colors.black.withValues(alpha: 0.65),
                          blurRadius: 1.5,
                          offset: const Offset(0.0, 1.0),
                        ),
                      ],
                    ),
                    alignment: Alignment.center,
                    child: Container(
                      width: 5.5,
                      height: 5.5,
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        color: const Color(0xFF141517),
                        border: Border.all(
                          color: const Color(0xFF888B92).withValues(alpha: 0.7),
                          width: 0.8,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
