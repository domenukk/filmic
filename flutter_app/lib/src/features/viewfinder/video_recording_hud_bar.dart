import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';

/// Compact S7 / S7b Viewfinder HUD bar providing:
/// - `PHOTO` / `VIDEO` mode toggle pill (`capture_mode_toggle_button`)
/// - Active recording telemetry (`● REC 00:12` badge `video_rec_elapsed_badge`,
///   `DROP <N>` counter `video_rec_dropped_frames_badge`, and stop button `video_stop_recording_button`)
/// - Capability-gated 10-bit `LOG` recording toggle (`toggle_log_recording_button`),
///   `LOG` monitoring badge (`viewfinder_log_monitoring_badge`), and one-tap `'FLAT'`
///   monitoring toggle (`toggle_log_flat_view_button`).
class VideoRecordingHudBar extends StatelessWidget {
  const VideoRecordingHudBar({
    super.key = const Key('video_recording_hud_bar'),
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final isVideo = studioState.captureMode == CaptureMode.video;
    final recState = studioState.recordingState;

    return Container(
      height: 32.0,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
      ),
      decoration: const BoxDecoration(
        color: FilmicColors.obsidianChassis,
        border: Border(
          bottom: BorderSide(color: FilmicColors.hairlineDivider),
        ),
      ),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: <Widget>[
            InkWell(
              key: const Key('capture_mode_toggle_button'),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: () => controller.setCaptureMode(
                isVideo ? CaptureMode.photo : CaptureMode.video,
              ),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: 3.0,
                ),
                decoration: BoxDecoration(
                  color: isVideo
                      ? FilmicColors.safelightRedAccent.withValues(alpha: 0.20)
                      : FilmicColors.elevatedRowSurface,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  border: Border.all(
                    color: isVideo
                        ? FilmicColors.safelightRedAccent
                        : FilmicColors.brassDialAccent,
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Icon(
                      isVideo
                          ? Icons.videocam_outlined
                          : Icons.camera_alt_outlined,
                      size: 12.0,
                      color: isVideo
                          ? FilmicColors.safelightRedAccent
                          : FilmicColors.silverHalidePrimary,
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    Text(
                      isVideo ? 'VIDEO' : 'PHOTO',
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: isVideo
                            ? FilmicColors.safelightRedAccent
                            : FilmicColors.silverHalidePrimary,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            if (isVideo && studioState.canEnableLogRecording) ...<Widget>[
              const SizedBox(width: LayoutConstants.space6),
              InkWell(
                key: const Key('toggle_log_recording_button'),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: controller.toggleLogRecording,
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: 3.0,
                  ),
                  decoration: BoxDecoration(
                    color: studioState.logRecordingEnabled
                        ? FilmicColors.brassDialAccent.withValues(alpha: 0.22)
                        : FilmicColors.vulcaniteSurface,
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                    border: Border.all(
                      color: studioState.logRecordingEnabled
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.hairlineDivider,
                    ),
                  ),
                  child: Text(
                    '10-BIT LOG',
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: studioState.logRecordingEnabled
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.seleniumSecondary,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
              ),
              if (studioState.logRecordingEnabled) ...<Widget>[
                const SizedBox(width: LayoutConstants.space6),
                Container(
                  key: const Key('viewfinder_log_monitoring_badge'),
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                    vertical: 2.0,
                  ),
                  decoration: BoxDecoration(
                    color: FilmicColors.tungstenBlueInfo.withValues(alpha: 0.2),
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusSmall),
                    border: Border.all(color: FilmicColors.tungstenBlueInfo),
                  ),
                  child: Text(
                    'LOG',
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.tungstenBlueInfo,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                InkWell(
                  key: const Key('toggle_log_flat_view_button'),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  onTap: controller.toggleLogFlatView,
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: 3.0,
                    ),
                    decoration: BoxDecoration(
                      color: studioState.logFlatViewEnabled
                          ? FilmicColors.elevatedRowSurface
                          : Colors.transparent,
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusPill),
                      border: Border.all(
                        color: studioState.logFlatViewEnabled
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.hairlineDivider,
                      ),
                    ),
                    child: Text(
                      'FLAT',
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: studioState.logFlatViewEnabled
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.seleniumSecondary,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ],
            ],
            if (recState case final RecordingActive active) ...<Widget>[
              const SizedBox(width: LayoutConstants.space8),
              Container(
                key: const Key('video_rec_elapsed_badge'),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: 2.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.safelightRedAccent.withValues(alpha: 0.2),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  border: Border.all(color: FilmicColors.safelightRedAccent),
                ),
                child: Text(
                  '● REC ${active.formattedElapsed}',
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.safelightRedAccent,
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              Container(
                key: const Key('video_rec_dropped_frames_badge'),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: 2.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.vulcaniteSurface,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusSmall),
                  border: Border.all(color: FilmicColors.hairlineDivider),
                ),
                child: Text(
                  'DROP ${active.droppedFrames}',
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: active.droppedFrames > 0
                        ? FilmicColors.safelightRedAccent
                        : FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              InkWell(
                key: const Key('video_stop_recording_button'),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: () => unawaited(controller.stopVideoCapture()),
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: 2.0,
                  ),
                  decoration: BoxDecoration(
                    color: FilmicColors.safelightRedAccent,
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                  ),
                  child: Text(
                    'STOP',
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.obsidianChassis,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
              ),
            ],
            if (recState is RecordingArming) ...<Widget>[
              const SizedBox(width: LayoutConstants.space8),
              Container(
                key: const Key('video_rec_arming_badge'),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: 2.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.brassDialAccent.withValues(alpha: 0.2),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  border: Border.all(color: FilmicColors.brassDialAccent),
                ),
                child: Text(
                  '● ARMING',
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.brassDialAccent,
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
            if (recState is RecordingFinalizing) ...<Widget>[
              const SizedBox(width: LayoutConstants.space8),
              Container(
                key: const Key('video_rec_finalizing_badge'),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: 2.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.tungstenBlueInfo.withValues(alpha: 0.2),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  border: Border.all(color: FilmicColors.tungstenBlueInfo),
                ),
                child: Text(
                  'SAVING...',
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.tungstenBlueInfo,
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
            if (recState case final RecordingFailed failed) ...<Widget>[
              const SizedBox(width: LayoutConstants.space8),
              Container(
                key: const Key('video_rec_failed_badge'),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: 2.0,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.safelightRedAccent.withValues(alpha: 0.2),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  border: Border.all(color: FilmicColors.safelightRedAccent),
                ),
                child: Text(
                  'REC ERR: ${failed.reason}',
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.safelightRedAccent,
                    fontSize: 9.5,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
