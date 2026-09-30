import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';

/// Darkroom video clip card (`S7` & `S7b`) rendering:
/// - Poster frame thumbnail (`clip.posterBmpBytes`)
/// - Duration (`00:12`), resolution (`1920×1080`), frame rate (`30fps`), and stock/log badge
/// - Inline play/pause toggle (`video_clip_inline_play_button`)
/// - Non-destructive `'Develop Clip'` action (`darkroom_develop_log_clip_button`) when `clip.is10BitLog` is `true`.
class VideoClipPlayerCard extends StatelessWidget {
  const VideoClipPlayerCard({
    super.key = const Key('darkroom_video_clip_card'),
    required this.clip,
    required this.controller,
    this.allClips = const <VideoRollItem>[],
  });

  final VideoRollItem clip;
  final FilmicStudioController controller;
  final List<VideoRollItem> allClips;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space4,
      ),
      padding: const EdgeInsets.all(LayoutConstants.space8),
      decoration: BoxDecoration(
        color: FilmicColors.vulcaniteSurface,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        border: Border.all(
          color: clip.is10BitLog
              ? FilmicColors.tungstenBlueInfo
              : FilmicColors.brassDialAccent.withValues(alpha: 0.65),
        ),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              SizedBox(
                width: 68.0,
                height: 44.0,
                child: ClipRRect(
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusSmall),
                  child: Stack(
                    fit: StackFit.expand,
                    children: <Widget>[
                      if (clip.posterBmpBytes.isNotEmpty)
                        Image.memory(
                          clip.posterBmpBytes,
                          key: const Key('video_clip_poster_image'),
                          fit: BoxFit.cover,
                          gaplessPlayback: true,
                        )
                      else
                        const ColoredBox(
                          color: FilmicColors.obsidianChassis,
                        ),
                      if (clip.isPlayingInline)
                        Container(
                          key: const Key('video_clip_playing_overlay'),
                          color:
                              FilmicColors.obsidianChassis.withValues(alpha: 0.4),
                          alignment: Alignment.center,
                          child: const Icon(
                            Icons.graphic_eq,
                            size: 18.0,
                            color: FilmicColors.brassDialAccent,
                          ),
                        ),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space8),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Wrap(
                      spacing: LayoutConstants.space6,
                      runSpacing: 2.0,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: <Widget>[
                        Text(
                          clip.id,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.silverHalidePrimary,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        if (clip.is10BitLog)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: LayoutConstants.space6,
                              vertical: 1.0,
                            ),
                            decoration: BoxDecoration(
                              color: FilmicColors.tungstenBlueInfo
                                  .withValues(alpha: 0.2),
                              borderRadius: BorderRadius.circular(
                                LayoutConstants.radiusSmall,
                              ),
                              border: Border.all(
                                color: FilmicColors.tungstenBlueInfo,
                              ),
                            ),
                            child: Text(
                              '10-BIT ${clip.logSourceLabel}',
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: FilmicColors.tungstenBlueInfo,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          )
                        else
                          Text(
                            clip.recipeSnapshot.name,
                            overflow: TextOverflow.ellipsis,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: FilmicColors.brassDialAccent,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                      ],
                    ),
                    const SizedBox(height: 3.0),
                    Wrap(
                      spacing: LayoutConstants.space6,
                      children: <Widget>[
                        Text(
                          clip.durationLabel,
                          key: const Key('video_clip_duration_label'),
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.silverHalidePrimary,
                          ),
                        ),
                        Text(
                          clip.resolutionLabel,
                          key: const Key('video_clip_resolution_label'),
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.seleniumSecondary,
                          ),
                        ),
                        Text(
                          clip.fpsLabel,
                          key: const Key('video_clip_fps_label'),
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.seleniumSecondary,
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
              InkWell(
                key: const Key('video_clip_inline_play_button'),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: () => controller.toggleVideoClipInlinePlayback(clip.id),
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: LayoutConstants.space4,
                  ),
                  decoration: BoxDecoration(
                    color: clip.isPlayingInline
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.elevatedRowSurface,
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                    border: Border.all(color: FilmicColors.brassDialAccent),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Icon(
                        clip.isPlayingInline
                            ? Icons.pause_rounded
                            : Icons.play_arrow_rounded,
                        size: 14.0,
                        color: clip.isPlayingInline
                            ? FilmicColors.obsidianChassis
                            : FilmicColors.brassDialAccent,
                      ),
                      const SizedBox(width: 2.0),
                      Text(
                        clip.isPlayingInline ? 'PAUSE' : 'PLAY',
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: clip.isPlayingInline
                              ? FilmicColors.obsidianChassis
                              : FilmicColors.brassDialAccent,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (clip.is10BitLog) ...<Widget>[
                const SizedBox(width: LayoutConstants.space6),
                InkWell(
                  key: const Key('darkroom_develop_log_clip_button'),
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  onTap: () =>
                      unawaited(controller.developSelectedLogVideoClip()),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space4,
                    ),
                    decoration: BoxDecoration(
                      color: FilmicColors.tungstenBlueInfo,
                      borderRadius:
                          BorderRadius.circular(LayoutConstants.radiusPill),
                    ),
                    child: Text(
                      'Develop Clip',
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.obsidianChassis,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
          if (allClips.length > 1) ...<Widget>[
            const SizedBox(height: LayoutConstants.space4),
            SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: <Widget>[
                  for (final candidate in allClips)
                    Padding(
                      padding:
                          const EdgeInsets.only(right: LayoutConstants.space6),
                      child: InkWell(
                        key: Key('darkroom_video_clip_chip_${candidate.id}'),
                        borderRadius:
                            BorderRadius.circular(LayoutConstants.radiusPill),
                        onTap: () => controller.selectVideoClip(candidate.id),
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space6,
                            vertical: 2.0,
                          ),
                          decoration: BoxDecoration(
                            color: candidate.id == clip.id
                                ? FilmicColors.elevatedRowSurface
                                : Colors.transparent,
                            borderRadius: BorderRadius.circular(
                              LayoutConstants.radiusPill,
                            ),
                            border: Border.all(
                              color: candidate.id == clip.id
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.hairlineDivider,
                            ),
                          ),
                          child: Text(
                            candidate.is10BitLog
                                ? '${candidate.id} (LOG)'
                                : candidate.id,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: candidate.id == clip.id
                                  ? FilmicColors.silverHalidePrimary
                                  : FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
