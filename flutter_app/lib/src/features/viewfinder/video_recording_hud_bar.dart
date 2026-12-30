import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../state/filmic_controller.dart';
import 'capture_format_menu.dart';
import 'pro_av_hud_controls.dart';

/// Sleek, borderless smoked-glass live video recording HUD strip under the top
/// rangefinder brightline margin:
/// - Glowing safelight-red dot + fixed-width tabular timecode (`00:40`,
///   `video_rec_elapsed_badge`) and optional `DROP <N>` (`video_rec_dropped_frames_badge`).
/// - Clean format tag (`30p` or `30p · LOG · ACEScct`) without redundant `AUTO`
///   or nested pill-in-pill outlines.
/// - One-tap `FLAT` monitoring toggle (`toggle_log_flat_view_button`) when Log
///   is active.
/// - Compact microphone input toggle (`pro_audio_input_mode_chip`) and peak-hold
///   VU meter bars (`pro_audio_vu_meter`).
class VideoRecordingHudBar extends StatelessWidget {
  const VideoRecordingHudBar({
    super.key = FilmicViewfinderKeys.videoRecordingHudBar,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  static const String _elapsedMinutesTemplate = '88:88';
  static const String _elapsedHoursTemplate = '88:88:88';
  static const int _minutesFormatMaxChars = 5;
  static const double _elapsedSafetySlackPx = 4.0;
  static const double _separatorAlpha = 0.45;

  static double _reservedElapsedWidth(
    BuildContext context,
    TextStyle style, {
    required String formattedElapsed,
  }) {
    final useHoursTemplate = formattedElapsed.length > _minutesFormatMaxChars;
    final template = useHoursTemplate
        ? _elapsedHoursTemplate
        : _elapsedMinutesTemplate;
    final painter = TextPainter(
      text: TextSpan(text: template, style: style),
      textDirection: TextDirection.ltr,
      textScaler: MediaQuery.textScalerOf(context),
      maxLines: 1,
    )..layout();
    final width = painter.width + _elapsedSafetySlackPx;
    painter.dispose();
    return width;
  }

  /// Whether the bar has anything to show; the workspace hides it otherwise.
  static bool hasContent(FilmicStudioState studioState) =>
      _showsLogControls(studioState) ||
      _hasRecordingTelemetry(studioState.recordingState) ||
      (studioState.captureMode == CaptureMode.video &&
          studioState.liveAudioTelemetry != LiveAudioLevelTelemetry.silent);

  static bool _showsLogControls(FilmicStudioState studioState) =>
      (studioState.captureMode == CaptureMode.video ||
          _hasRecordingTelemetry(studioState.recordingState)) &&
      studioState.canEnableLogRecording &&
      studioState.logRecordingEnabled;

  static bool _hasRecordingTelemetry(RecordingState recState) =>
      switch (recState) {
        RecordingActive() ||
        RecordingArming() ||
        RecordingFinalizing() ||
        RecordingFailed() => true,
        RecordingIdle() || RecordingSaved() => false,
      };

  static bool _isCapturing(RecordingState recState) =>
      recState is RecordingActive || recState is RecordingArming;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<int>(
      valueListenable: CaptureFormatSheet.openSheetCount,
      builder: (context, openFormatSheets, _) =>
          _buildBar(context, suppressProAvControls: openFormatSheets > 0),
    );
  }

  Widget _buildBar(
    BuildContext context, {
    required bool suppressProAvControls,
  }) {
    final showProAvControls =
        !suppressProAvControls &&
        (studioState.captureMode == CaptureMode.video ||
            _hasRecordingTelemetry(studioState.recordingState)) &&
        ProVideoHudControlRow.hasVisibleControlsFor(
          studioState,
          compactLiveHud: true,
        );
    final logWidgets = <Widget>[
      if (_showsLogControls(studioState)) ...<Widget>[
        if (_isCapturing(studioState.recordingState)) _buildLogBadge(),
        _buildLogFlatToggle(),
      ],
    ];
    final telemetryItems = _buildRecordingTelemetry(
      context,
      studioState.recordingState,
    );
    final hasLeading = telemetryItems.isNotEmpty || logWidgets.isNotEmpty;
    final items = <Widget>[
      ...telemetryItems,
      ...logWidgets,
      if (showProAvControls)
        Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            if (hasLeading) _buildDotSeparator(),
            ProVideoHudControlRow(
              studioState: studioState,
              controller: controller,
              compactLiveHud: true,
            ),
          ],
        ),
    ];
    if (items.isEmpty) {
      return const SizedBox.shrink();
    }

    final pillRadius = BorderRadius.circular(LayoutConstants.radiusPill);
    return ClipRRect(
      borderRadius: pillRadius,
      child: Container(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
        ),
        decoration: BoxDecoration(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: LayoutConstants.viewfinderMatteOverlayAlpha,
          ),
          borderRadius: pillRadius,
        ),
        // Scrolls instead of scaling so interactive chips keep their full
        // 44dp hit area on narrow cover screens with soft edge fading.
        child: HorizontalEdgeFadeMask(
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                for (var i = 0; i < items.length; i++) ...<Widget>[
                  if (i > 0) const SizedBox(width: LayoutConstants.space4),
                  items[i],
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildDotSeparator() {
    return Text(
      StringConstants.readoutSeparator.trim(),
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: FilmicColors.seleniumSecondary.withValues(
          alpha: _separatorAlpha,
        ),
      ),
    );
  }

  Widget _buildGlowingRecDot() {
    return Container(
      width: LayoutConstants.videoHudRecDotDiameter,
      height: LayoutConstants.videoHudRecDotDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: FilmicColors.safelightRedAccent,
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: FilmicColors.safelightRedAccent.withValues(
              alpha: LayoutConstants.videoHudRecDotGlowAlpha,
            ),
            blurRadius: LayoutConstants.videoHudRecDotGlowBlur,
          ),
        ],
      ),
    );
  }

  Widget _buildLogBadge() {
    final profile = studioState.logSourceLabel;
    final label = profile == StringConstants.hlg10SourceCode
        ? StringConstants.settingsHlgLogLabel
        : (profile.isNotEmpty
              ? '${StringConstants.videoHudLogLabel}'
                    '${StringConstants.readoutSeparator}$profile'
              : StringConstants.videoHudLogLabel);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space2),
      child: Text(
        label,
        key: FilmicViewfinderKeys.viewfinderLogMonitoringBadge,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.brassDialAccent,
          fontWeight: FontWeight.w700,
        ),
      ),
    );
  }

  Widget _buildLogFlatToggle() {
    return _HudToggleChip(
      chipKey: FilmicViewfinderKeys.toggleLogFlatViewButton,
      label: studioState.logFlatViewEnabled
          ? StringConstants.videoHudFlatLabel
          : StringConstants.videoHudLutMonitoringLabel,
      isActive: studioState.logFlatViewEnabled,
      onTap: controller.toggleLogFlatView,
    );
  }

  List<Widget> _buildRecordingTelemetry(
    BuildContext context,
    RecordingState recState,
  ) {
    return switch (recState) {
      RecordingActive active => _buildActiveTelemetry(context, active),
      RecordingArming() => <Widget>[_buildArmingBadge()],
      RecordingFinalizing() => <Widget>[_buildFinalizingBadge()],
      RecordingFailed failed => <Widget>[_buildFailedBadge(failed)],
      RecordingIdle() || RecordingSaved() => const <Widget>[],
    };
  }

  Widget _buildInlineStatusLabel({
    required Key badgeKey,
    required String text,
    required TextStyle textStyle,
    bool singleLineEllipsis = false,
  }) {
    return Padding(
      key: badgeKey,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space4),
      child: Text(
        text,
        maxLines: singleLineEllipsis ? 1 : null,
        softWrap: singleLineEllipsis ? false : null,
        overflow: singleLineEllipsis ? TextOverflow.ellipsis : null,
        style: textStyle,
      ),
    );
  }

  List<Widget> _buildActiveTelemetry(
    BuildContext context,
    RecordingActive active,
  ) {
    final elapsedStyle = FilmicTheme.captionMonoStyle.copyWith(
      color: FilmicColors.silverHalidePrimary,
      fontSize: LayoutConstants.videoHudTelemetryFontSize,
      fontWeight: FontWeight.w700,
      fontFeatures: const <ui.FontFeature>[ui.FontFeature.tabularFigures()],
    );
    return <Widget>[
      Semantics(
        key: FilmicViewfinderKeys.videoRecElapsedBadge,
        container: true,
        label: '${StringConstants.videoHudRecPrefix}${active.formattedElapsed}',
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space2,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              _buildGlowingRecDot(),
              const SizedBox(width: LayoutConstants.space6),
              ConstrainedBox(
                constraints: BoxConstraints(
                  minWidth: _reservedElapsedWidth(
                    context,
                    elapsedStyle,
                    formattedElapsed: active.formattedElapsed,
                  ),
                ),
                child: Text(
                  active.formattedElapsed,
                  maxLines: 1,
                  softWrap: false,
                  overflow: TextOverflow.visible,
                  style: elapsedStyle,
                ),
              ),
            ],
          ),
        ),
      ),
      if (active.droppedFrames > 0)
        _buildInlineStatusLabel(
          badgeKey: FilmicViewfinderKeys.videoRecDroppedFramesBadge,
          text: '${StringConstants.videoHudDropPrefix}${active.droppedFrames}',
          textStyle: FilmicTheme.microEngravedStyle.copyWith(
            color: FilmicColors.safelightRedAccent,
            fontWeight: FontWeight.w700,
            fontFeatures: const <ui.FontFeature>[
              ui.FontFeature.tabularFigures(),
            ],
          ),
        ),
    ];
  }

  Widget _buildArmingBadge() {
    return _buildInlineStatusLabel(
      badgeKey: FilmicViewfinderKeys.videoRecArmingBadge,
      text: StringConstants.videoHudArmingLabel,
      textStyle: FilmicTheme.captionMonoStyle.copyWith(
        color: FilmicColors.silverHalidePrimary,
        fontSize: LayoutConstants.videoHudTelemetryFontSize,
        fontWeight: FontWeight.w700,
      ),
    );
  }

  Widget _buildFinalizingBadge() {
    return _buildInlineStatusLabel(
      badgeKey: FilmicViewfinderKeys.videoRecFinalizingBadge,
      text: StringConstants.videoHudSavingLabel,
      textStyle: FilmicTheme.captionMonoStyle.copyWith(
        color: FilmicColors.silverHalidePrimary,
        fontSize: LayoutConstants.videoHudTelemetryFontSize,
        fontWeight: FontWeight.w700,
      ),
    );
  }

  Widget _buildFailedBadge(RecordingFailed failed) {
    return _buildInlineStatusLabel(
      badgeKey: FilmicViewfinderKeys.videoRecFailedBadge,
      text:
          '${StringConstants.videoHudErrorPrefix}${FilmicErrorSanitizer.sanitize(failed.reason)}',
      singleLineEllipsis: true,
      textStyle: FilmicTheme.captionMonoStyle.copyWith(
        color: FilmicColors.safelightRedAccent,
        fontSize: LayoutConstants.fontCaptionSmall,
        fontWeight: FontWeight.w700,
      ),
    );
  }
}

/// Borderless brass-tally toggle with a 44dp touch target used by `FLAT`.
class _HudToggleChip extends StatelessWidget {
  const _HudToggleChip({
    required this.chipKey,
    required this.label,
    required this.isActive,
    required this.onTap,
  });

  final Key chipKey;
  final String label;
  final bool isActive;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: chipKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space6,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              const SizedBox(
                height:
                    LayoutConstants.proToolsTallyGap +
                    LayoutConstants.proToolsTallyThickness,
              ),
              Text(
                label,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: isActive
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                  fontWeight: isActive ? FontWeight.w700 : FontWeight.w600,
                ),
              ),
              const SizedBox(height: LayoutConstants.proToolsTallyGap),
              FilmicBrassTally(isActive: isActive),
            ],
          ),
        ),
      ),
    );
  }
}
