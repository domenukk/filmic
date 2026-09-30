import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Full-bleed plate shown in place of an image when there is nothing honest to
/// show: the camera is starting, missing, or silent, or the roll is empty.
///
/// Drawn like a dark rangefinder window with brightline corner brackets so it
/// reads as "the camera is here, but blind" rather than an error dialog.
class ViewfinderPlate extends StatelessWidget {
  const ViewfinderPlate({
    super.key,
    required this.kind,
    this.detail,
    this.onRetry,
  });

  /// Builds the plate a live surface shows while `state.liveFrame` is `null`.
  factory ViewfinderPlate.forLiveState(
    FilmicStudioState state, {
    required VoidCallback onRetry,
  }) {
    final kind = state.missingFramePlate;
    final detail = switch (state.liveCameraStatus) {
      LiveCameraUnavailable(:final reason) => reason,
      LiveCameraIdle() ||
      LiveCameraConnecting() ||
      LiveCameraStreaming() =>
        null,
    };
    return ViewfinderPlate(
      key: Key('viewfinder_plate_${kind.name}'),
      kind: kind,
      detail: detail,
      onRetry: onRetry,
    );
  }

  final ViewfinderPlateKind kind;
  final String? detail;

  /// Retry action; only shown on the [ViewfinderPlateKind.noCamera] plate.
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) {
    final retry = onRetry;
    final (IconData icon, Color tint, String title) = switch (kind) {
      ViewfinderPlateKind.connecting => (
          Icons.camera_outlined,
          FilmicColors.brassDialAccent,
          StringConstants.plateConnectingTitle,
        ),
      ViewfinderPlateKind.noCamera => (
          Icons.videocam_off_outlined,
          FilmicColors.safelightRedAccent,
          StringConstants.plateNoCameraTitle,
        ),
      ViewfinderPlateKind.waitingForFrame => (
          Icons.hourglass_empty,
          FilmicColors.seleniumSecondary,
          StringConstants.plateWaitingForFrameTitle,
        ),
      ViewfinderPlateKind.emptyRoll => (
          Icons.photo_library_outlined,
          FilmicColors.seleniumSecondary,
          StringConstants.plateEmptyRollTitle,
        ),
    };
    final shownDetail = detail ??
        (kind == ViewfinderPlateKind.emptyRoll
            ? StringConstants.plateEmptyRollDetail
            : null);

    return DecoratedBox(
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusViewfinder),
        border: Border.all(color: FilmicColors.hairlineDivider),
      ),
      child: CustomPaint(
        painter: _PlateBracketPainter(color: tint),
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              maxWidth: LayoutConstants.plateMaxTextWidth,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Icon(icon, size: LayoutConstants.plateIconSize, color: tint),
                const SizedBox(height: LayoutConstants.space12),
                Text(
                  title,
                  textAlign: TextAlign.center,
                  style: FilmicTheme.bodyMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                if (shownDetail != null) ...<Widget>[
                  const SizedBox(height: LayoutConstants.space6),
                  Text(
                    shownDetail,
                    textAlign: TextAlign.center,
                    style: FilmicTheme.microEngravedStyle,
                  ),
                ],
                if (kind == ViewfinderPlateKind.connecting) ...<Widget>[
                  const SizedBox(height: LayoutConstants.space12),
                  const SizedBox.square(
                    dimension: LayoutConstants.plateProgressSize,
                    child: CircularProgressIndicator(
                      strokeWidth: LayoutConstants.plateProgressStroke,
                      color: FilmicColors.brassDialAccent,
                    ),
                  ),
                ],
                if (kind == ViewfinderPlateKind.noCamera &&
                    retry != null) ...<Widget>[
                  const SizedBox(height: LayoutConstants.space16),
                  OutlinedButton.icon(
                    key: const Key('live_camera_retry_button'),
                    onPressed: retry,
                    icon: const Icon(Icons.refresh,
                        size: LayoutConstants.space16),
                    label: const Text(StringConstants.plateRetryLabel),
                    style: OutlinedButton.styleFrom(
                      foregroundColor: FilmicColors.brassDialAccent,
                      side: const BorderSide(
                        color: FilmicColors.brassDialAccent,
                      ),
                      shape: const StadiumBorder(),
                      textStyle: FilmicTheme.captionMonoStyle,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.space12),
                  Text(
                    StringConstants.plateBenchHint,
                    textAlign: TextAlign.center,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.engravingMuted,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Paints four brightline corner brackets inset from the plate edge.
class _PlateBracketPainter extends CustomPainter {
  const _PlateBracketPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color.withValues(alpha: LayoutConstants.plateBracketAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.plateBracketStroke;
    const inset = LayoutConstants.rangefinderBrightlineInset;
    const arm = LayoutConstants.rangefinderCornerBracketLength;
    final left = inset;
    final top = inset;
    final right = size.width - inset;
    final bottom = size.height - inset;
    final path = Path()
      ..moveTo(left, top + arm)
      ..lineTo(left, top)
      ..lineTo(left + arm, top)
      ..moveTo(right - arm, top)
      ..lineTo(right, top)
      ..lineTo(right, top + arm)
      ..moveTo(right, bottom - arm)
      ..lineTo(right, bottom)
      ..lineTo(right - arm, bottom)
      ..moveTo(left + arm, bottom)
      ..lineTo(left, bottom)
      ..lineTo(left, bottom - arm);
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(covariant _PlateBracketPainter oldDelegate) =>
      oldDelegate.color != color;
}
