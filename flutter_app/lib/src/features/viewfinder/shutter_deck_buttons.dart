import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/constants/string_constants_viewfinder.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Fine, flat, tactile Video Record button positioned to the left of the main shutter release.
///
/// While recording it grows in place into a larger stop button (solid safelight
/// ring, soft glow, rounded stop square) so stopping is an easy, unmistakable
/// tap. Its layout footprint never changes: the button stays centered on the
/// same spot and the neighbouring deck controls do not move.
class QuickVideoRecordButton extends StatelessWidget {
  const QuickVideoRecordButton({
    super.key,
    required this.isRecording,
    required this.isVideoMode,
    required this.onTap,
    this.hideAsRedundantStop = false,
    this.counterRotationTurns = 0.0,
  });

  final bool isRecording;
  final bool isVideoMode;
  final VoidCallback? onTap;

  /// True while the main shutter release itself displays the stop-video square
  /// (e.g. 10-bit Log/HLG recording without mid-recording stills), avoiding two
  /// side-by-side red stop buttons while preserving the fixed deck slot.
  final bool hideAsRedundantStop;
  final double counterRotationTurns;

  static const Duration _morphDuration = Duration(
    milliseconds: LayoutConstants.videoRecordIndicatorDurationMs,
  );
  static const Curve _morphCurve = Curves.easeOutCubic;

  @override
  Widget build(BuildContext context) {
    final isEnabled = onTap != null;
    final isHidden = isVideoMode || hideAsRedundantStop;
    final tooltipLabel = isRecording
        ? StringConstants.shutterStopVideoTooltip
        : StringConstants.shutterRecordVideoTooltip;
    final diameter = isRecording
        ? LayoutConstants.videoRecordStopButtonSize
        : LayoutConstants.secondaryDeckActionSize;
    final glyphSize = isRecording
        ? LayoutConstants.videoRecordActiveIndicatorSize
        : LayoutConstants.videoRecordIdleIndicatorSize;
    return IgnorePointer(
      ignoring: isHidden,
      child: ExcludeSemantics(
        excluding: isHidden,
        child: Semantics(
          button: true,
          enabled: isEnabled && !isHidden,
          label: tooltipLabel,
          onTap: isHidden ? null : onTap,
          excludeSemantics: true,
          child: Opacity(
            opacity: isHidden
                ? 0.0
                : (isEnabled ? 1.0 : LayoutConstants.shutterDisabledOpacity),
            child: Tooltip(
              message: tooltipLabel,
              excludeFromSemantics: true,
              child: InkWell(
                key: FilmicViewfinderKeys.quickVideoRecordButton,
                customBorder: const CircleBorder(),
                onTap: isHidden ? null : onTap,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Center(
                    // Fixed footprint; the body grows around its center beyond it.
                    child: SizedBox.square(
                      dimension: LayoutConstants.secondaryDeckActionSize,
                      child: OverflowBox(
                        maxWidth: LayoutConstants.videoRecordStopButtonSize,
                        maxHeight: LayoutConstants.videoRecordStopButtonSize,
                        child: AnimatedContainer(
                          key: FilmicViewfinderKeys.quickVideoRecordButtonBody,
                          duration: _morphDuration,
                          curve: _morphCurve,
                          width: diameter,
                          height: diameter,
                          alignment: Alignment.center,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: isRecording
                                ? FilmicColors.obsidianChassis.withValues(
                                    alpha:
                                        LayoutConstants.frostedOverlayRailAlpha,
                                  )
                                : Colors.transparent,
                            border: isRecording
                                ? Border.all(
                                    color: FilmicColors.safelightRedAccent,
                                    width: LayoutConstants
                                        .videoRecordStopRingWidth,
                                  )
                                : null,
                            boxShadow: isRecording
                                ? <BoxShadow>[
                                    BoxShadow(
                                      color: FilmicColors.safelightRedAccent
                                          .withValues(
                                            alpha: LayoutConstants
                                                .videoRecordStopGlowAlpha,
                                          ),
                                      blurRadius: LayoutConstants
                                          .videoRecordStopGlowBlur,
                                    ),
                                  ]
                                : const <BoxShadow>[],
                          ),
                          child: CustomPaint(
                            painter: isRecording
                                ? null
                                : const _IdleRecordBezelPainter(),
                            child: Center(
                              child: AnimatedRotation(
                                turns: counterRotationTurns,
                                duration: const Duration(
                                  milliseconds:
                                      LayoutConstants.counterRotationDurationMs,
                                ),
                                child: AnimatedContainer(
                                  key: FilmicViewfinderKeys
                                      .quickVideoRecordButtonGlyph,
                                  duration: _morphDuration,
                                  curve: _morphCurve,
                                  width: glyphSize,
                                  height: glyphSize,
                                  decoration: BoxDecoration(
                                    color: FilmicColors.safelightRedAccent,
                                    borderRadius: BorderRadius.circular(
                                      isRecording
                                          ? LayoutConstants
                                                .videoRecordActiveRadius
                                          : LayoutConstants.radiusMedium,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Tactile monochrome circular still-photo shutter button rendered in the
/// secondary deck slot during active `CaptureMode.video` recording so users
/// can capture still snapshots mid-clip without stopping recording.
class StillSnapshotWhileRecordingButton extends StatelessWidget {
  const StillSnapshotWhileRecordingButton({
    super.key,
    required this.onTap,
    this.counterRotationTurns = 0.0,
  });

  final VoidCallback? onTap;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    final isEnabled = onTap != null;
    return _CircularDeckIconButton(
      buttonKey: FilmicViewfinderKeys.stillSnapshotWhileRecordingButton,
      rotationKey: FilmicViewfinderKeys.viewfinderStillSnapshotCounterRotation,
      tooltip: isEnabled
          ? FilmicViewfinderStrings.shutterTakePhotoTooltip
          : FilmicViewfinderStrings
                .shutterPhotoUnavailableWhileRecordingTooltip,
      isActive: false,
      turns: counterRotationTurns,
      onTap: onTap,
      icon: StillSnapshotVectorIcon(
        size: LayoutConstants.bottomDialsToggleIconSize,
        color: isEnabled
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary,
      ),
    );
  }
}

/// Thumb-reachable circular camera flip / selfie button on the bottom deck.
class FlipCameraDeckButton extends StatelessWidget {
  const FlipCameraDeckButton({
    super.key,
    required this.isFrontFacing,
    required this.onTap,
    this.disabledTooltip,
    this.counterRotationTurns = 0.0,
  });

  final bool isFrontFacing;
  final VoidCallback? onTap;
  final String? disabledTooltip;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    final isEnabled = onTap != null;
    final defaultTooltip = isFrontFacing
        ? StringConstants.shutterSwitchToRearCameraTooltip
        : StringConstants.shutterSwitchToSelfieCameraTooltip;
    return _CircularDeckIconButton(
      buttonKey: FilmicViewfinderKeys.topFlipCameraButton,
      rotationKey: FilmicViewfinderKeys.viewfinderFlipCameraCounterRotation,
      tooltip: !isEnabled && disabledTooltip != null
          ? disabledTooltip!
          : defaultTooltip,
      isActive: isFrontFacing && isEnabled,
      turns:
          counterRotationTurns +
          (isFrontFacing ? LayoutConstants.counterRotationHalfTurn : 0.0),
      onTap: onTap,
      icon: CameraFlipVectorIcon(
        size: LayoutConstants.bottomDialsToggleIconSize,
        isSelfieActive: isFrontFacing && isEnabled,
        color: isEnabled
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary,
        accentColor: isEnabled
            ? FilmicColors.brassDialAccent
            : FilmicColors.seleniumSecondary,
      ),
    );
  }
}

/// Fine, flat, tactile borderless Film Lab vector icon launcher button.
class FilmLabLauncherButton extends StatelessWidget {
  const FilmLabLauncherButton({
    super.key,
    required this.onTap,
    this.counterRotationTurns = 0.0,
  });

  final VoidCallback onTap;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    return _CircularDeckIconButton(
      buttonKey: FilmicViewfinderKeys.workspaceNavFilmLab,
      rotationKey: FilmicViewfinderKeys.viewfinderFilmLabCounterRotation,
      tooltip: StringConstants.shutterOpenFilmLabTooltip,
      isActive: false,
      turns: counterRotationTurns,
      onTap: onTap,
      icon: const FilmLabVectorIcon(
        size: LayoutConstants.bottomDialsToggleIconSize,
        color: FilmicColors.silverHalidePrimary,
        accentColor: FilmicColors.silverHalidePrimary,
      ),
    );
  }
}

class _IdleRecordBezelPainter extends CustomPainter {
  const _IdleRecordBezelPainter();

  static const double _ringRadius = 12.5;
  static const double _ringStrokeWidth = 1.1;
  static const double _ringAlpha = 0.34;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: _ringAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _ringStrokeWidth;
    canvas.drawCircle(size.center(Offset.zero), _ringRadius, paint);
  }

  @override
  bool shouldRepaint(covariant _IdleRecordBezelPainter oldDelegate) => false;
}

class _CircularDeckIconButton extends StatelessWidget {
  const _CircularDeckIconButton({
    required this.buttonKey,
    required this.rotationKey,
    required this.tooltip,
    required this.isActive,
    required this.turns,
    required this.onTap,
    required this.icon,
  });

  static const double _restingIconOpacity = 0.88;

  final Key buttonKey;
  final Key rotationKey;
  final String tooltip;
  final bool isActive;
  final double turns;
  final VoidCallback? onTap;
  final Widget icon;

  @override
  Widget build(BuildContext context) {
    final isEnabled = onTap != null;
    return Semantics(
      button: true,
      enabled: isEnabled,
      label: tooltip,
      onTap: onTap,
      excludeSemantics: true,
      child: Opacity(
        opacity: isEnabled
            ? (isActive ? 1.0 : _restingIconOpacity)
            : LayoutConstants.shutterDisabledOpacity,
        child: Tooltip(
          message: tooltip,
          excludeFromSemantics: true,
          child: InkWell(
            key: buttonKey,
            customBorder: const CircleBorder(),
            mouseCursor: isEnabled ? null : SystemMouseCursors.basic,
            hoverColor: isEnabled ? null : Colors.transparent,
            splashColor: isEnabled ? null : Colors.transparent,
            highlightColor: isEnabled ? null : Colors.transparent,
            onTap: onTap,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                child: Container(
                  width: LayoutConstants.secondaryDeckActionSize,
                  height: LayoutConstants.secondaryDeckActionSize,
                  decoration: const BoxDecoration(
                    shape: BoxShape.circle,
                    color: Colors.transparent,
                  ),
                  alignment: Alignment.center,
                  child: AnimatedRotation(
                    key: rotationKey,
                    turns: turns,
                    duration: const Duration(
                      milliseconds: LayoutConstants.counterRotationDurationMs,
                    ),
                    child: icon,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Minimalist monochrome camera body and lens aperture ring vector icon used
/// on [StillSnapshotWhileRecordingButton].
class StillSnapshotVectorIcon extends StatelessWidget {
  const StillSnapshotVectorIcon({
    super.key,
    required this.size,
    required this.color,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _StillSnapshotVectorPainter(color: color),
      ),
    );
  }
}

class _StillSnapshotVectorPainter extends CustomPainter {
  const _StillSnapshotVectorPainter({required this.color});

  static const double _bodyLeftFrac = 0.12;
  static const double _bodyRightFrac = 0.88;
  static const double _bodyTopFrac = 0.28;
  static const double _bodyBottomFrac = 0.86;
  static const double _bodyCornerRadiusFrac = 0.10;
  static const double _prismBaseLeftFrac = 0.33;
  static const double _prismTopLeftFrac = 0.38;
  static const double _prismTopRightFrac = 0.62;
  static const double _prismBaseRightFrac = 0.67;
  static const double _prismTopFrac = 0.16;
  static const double _lensCenterYFrac = 0.57;
  static const double _lensOuterRadiusFrac = 0.18;
  static const double _lensApertureRadiusFrac = 0.08;
  static const double _finderDotCenterXFrac = 0.77;
  static const double _finderDotCenterYFrac = 0.40;
  static const double _finderDotRadiusFrac = 0.035;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0.0 || h <= 0.0) {
      return;
    }
    final shortest = w < h ? w : h;
    final bodyStroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final detailStroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final dotFill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;

    final bodyRect = RRect.fromRectAndRadius(
      Rect.fromLTRB(
        w * _bodyLeftFrac,
        h * _bodyTopFrac,
        w * _bodyRightFrac,
        h * _bodyBottomFrac,
      ),
      Radius.circular(shortest * _bodyCornerRadiusFrac),
    );
    canvas.drawRRect(bodyRect, bodyStroke);

    final prismTopPath = Path()
      ..moveTo(w * _prismBaseLeftFrac, h * _bodyTopFrac)
      ..lineTo(w * _prismTopLeftFrac, h * _prismTopFrac)
      ..lineTo(w * _prismTopRightFrac, h * _prismTopFrac)
      ..lineTo(w * _prismBaseRightFrac, h * _bodyTopFrac);
    canvas.drawPath(prismTopPath, bodyStroke);

    final lensCenter = Offset(
      w * LayoutConstants.verticalCenterRatio,
      h * _lensCenterYFrac,
    );
    canvas.drawCircle(lensCenter, shortest * _lensOuterRadiusFrac, bodyStroke);
    canvas.drawCircle(
      lensCenter,
      shortest * _lensApertureRadiusFrac,
      detailStroke,
    );
    canvas.drawCircle(
      Offset(w * _finderDotCenterXFrac, h * _finderDotCenterYFrac),
      shortest * _finderDotRadiusFrac,
      dotFill,
    );
  }

  @override
  bool shouldRepaint(covariant _StillSnapshotVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}
