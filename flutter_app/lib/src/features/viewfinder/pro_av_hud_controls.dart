import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/constants/string_constants_viewfinder.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../state/filmic_controller.dart';

/// Fixed-width audio peak-hold VU meter bar strip (`pro_audio_vu_meter`)
/// with rangefinder-green, warm-brass, and safelight-red clip segments so live
/// audio monitoring stays compact and never jitters horizontally.
class ProAudioDbfsVuMeter extends StatelessWidget {
  const ProAudioDbfsVuMeter({
    super.key = FilmicViewfinderKeys.proAudioVuMeter,
    required this.telemetry,
  });

  static const double _barWidth = LayoutConstants.videoHudVuMeterWidth;
  static const double _barHeight = LayoutConstants.videoHudVuMeterHeight;
  static const int _segmentCount = 10;
  static const double _segmentGap = 1.5;
  static const double _segmentRadius = 1.0;
  static const double _peakVisibilityThreshold = 0.02;
  static const double _amberSegmentStartFraction = 0.72;
  static const double _redSegmentStartFraction = 0.90;
  static const double _inactiveSegmentAlpha = 0.22;

  final LiveAudioLevelTelemetry telemetry;

  @override
  Widget build(BuildContext context) {
    final activeSegments = (telemetry.normalizedRms * _segmentCount).round();
    final peakSegment = (telemetry.normalizedPeak * (_segmentCount - 1))
        .round();
    final semanticsReadout = telemetry.isClipping
        ? StringConstants.proAudioVuClipLabel
        : telemetry.formatCompactDbfs();
    return Semantics(
      label: semanticsReadout,
      excludeSemantics: true,
      child: SizedBox(
        width: _barWidth,
        height: _barHeight,
        child: Row(
          children: <Widget>[
            for (var i = 0; i < _segmentCount; i++) ...<Widget>[
              if (i > 0) const SizedBox(width: _segmentGap),
              Expanded(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(_segmentRadius),
                    color: _segmentColor(
                      index: i,
                      isLit:
                          telemetry.isClipping ||
                          i < activeSegments ||
                          (telemetry.normalizedPeak >
                                  _peakVisibilityThreshold &&
                              i == peakSegment),
                    ),
                  ),
                  child: const SizedBox.expand(),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }

  Color _segmentColor({required int index, required bool isLit}) {
    final frac = (index + 1) / _segmentCount;
    final base = (telemetry.isClipping || frac >= _redSegmentStartFraction)
        ? FilmicColors.safelightRedAccent
        : (frac >= _amberSegmentStartFraction
              ? FilmicColors.brassDialAccent
              : FilmicColors.rangefinderGreenOk);
    return isLit
        ? base
        : FilmicColors.seleniumSecondary.withValues(
            alpha: _inactiveSegmentAlpha,
          );
  }
}

/// Borderless capability-gated Pro Video & Audio HUD control strip (`FPS`,
/// `Shutter Angle`, `Stabilization`, `Audio Input`, and live tabular VU meter).
class ProVideoHudControlRow extends StatelessWidget {
  const ProVideoHudControlRow({
    super.key,
    required this.studioState,
    this.controller,
    this.onSelectFrameRate,
    this.onSelectShutterAngle,
    this.onSelectStabilizationMode,
    this.onSelectAudioInputMode,
    this.compactLiveHud = false,
    this.midSlotWidgets = const <Widget>[],
  });

  final FilmicStudioState studioState;
  final FilmicStudioController? controller;
  final ValueChanged<ProVideoFrameRate>? onSelectFrameRate;
  final ValueChanged<ProVideoShutterAngle>? onSelectShutterAngle;
  final ValueChanged<VideoStabilizationMode>? onSelectStabilizationMode;
  final ValueChanged<ProAudioInputMode>? onSelectAudioInputMode;
  final bool compactLiveHud;
  final List<Widget> midSlotWidgets;

  static List<ProVideoFrameRate> supportedFrameRatesFor(
    FilmicStudioState state,
  ) {
    if (!state.isLiveCapabilityGatedCamera) {
      return ProVideoFrameRate.values;
    }
    final maxFps = state.hardwareCapabilities.maxVideoFps;
    final filtered = ProVideoFrameRate.values
        .where((r) => maxFps <= 0 || r.fps <= maxFps)
        .toList(growable: false);
    return filtered.isEmpty
        ? const <ProVideoFrameRate>[ProVideoFrameRate.fps30]
        : filtered;
  }

  /// Desktop FFmpeg capture on Linux and Windows does not expose an
  /// unprocessed RAW microphone mode, so the mic input toggle is hidden there.
  static bool get supportsAudioInputModeSelection =>
      kIsWeb ||
      (defaultTargetPlatform != TargetPlatform.linux &&
          defaultTargetPlatform != TargetPlatform.windows);

  static bool supportsShutterAngleLock(FilmicStudioState state) =>
      state.canControlShutterSpeed;

  static List<VideoStabilizationMode> supportedStabilizationModesFor(
    FilmicStudioState state,
  ) {
    if (!state.isLiveCapabilityGatedCamera) {
      return VideoStabilizationMode.values;
    }
    final caps = state.hardwareCapabilities;
    return <VideoStabilizationMode>[
      VideoStabilizationMode.off,
      if (caps.supportsOpticalStabilization) VideoStabilizationMode.optical,
      if (caps.supportsVideoStabilization) VideoStabilizationMode.electronic,
    ];
  }

  static bool hasVisibleControlsFor(
    FilmicStudioState studioState, {
    bool compactLiveHud = false,
  }) {
    final prefs = studioState.proStudioPrefs;
    final supportedFps = supportedFrameRatesFor(studioState);
    final supportedStab = supportedStabilizationModesFor(studioState);
    final isRecording =
        studioState.recordingState is RecordingActive ||
        studioState.recordingState is RecordingArming;
    final hideDefaultLiveControls = compactLiveHud && isRecording;
    final showShutterAngle =
        supportsShutterAngleLock(studioState) &&
        (!hideDefaultLiveControls || prefs.proVideoShutterAngle.isLocked);
    final showStabilization =
        supportedStab.length > 1 &&
        (!hideDefaultLiveControls ||
            prefs.videoStabilizationMode != VideoStabilizationMode.off);
    final showVuMeter =
        isRecording ||
        studioState.liveAudioTelemetry != LiveAudioLevelTelemetry.silent;
    return supportedFps.length > 1 ||
        showShutterAngle ||
        showStabilization ||
        supportsAudioInputModeSelection ||
        showVuMeter;
  }

  void _cycleFps(List<ProVideoFrameRate> supported) {
    final current = studioState.proStudioPrefs.proVideoFrameRate;
    final idx = supported.indexOf(current);
    final next = supported[(idx + 1) % supported.length];
    (onSelectFrameRate ?? controller?.setProVideoFrameRate)?.call(next);
  }

  void _cycleShutterAngle() {
    final current = studioState.proStudioPrefs.proVideoShutterAngle;
    const all = ProVideoShutterAngle.values;
    final next = all[(all.indexOf(current) + 1) % all.length];
    (onSelectShutterAngle ?? controller?.setProVideoShutterAngle)?.call(next);
  }

  void _cycleStabilization(List<VideoStabilizationMode> supported) {
    final current = studioState.proStudioPrefs.videoStabilizationMode;
    final idx = supported.indexOf(current);
    final next = supported[(idx + 1) % supported.length];
    (onSelectStabilizationMode ?? controller?.setVideoStabilizationMode)?.call(
      next,
    );
  }

  void _toggleAudioInput() {
    final current = studioState.proStudioPrefs.proAudioInputMode;
    (onSelectAudioInputMode ?? controller?.setProAudioInputMode)?.call(
      current == ProAudioInputMode.standard
          ? ProAudioInputMode.unprocessed
          : ProAudioInputMode.standard,
    );
  }

  @override
  Widget build(BuildContext context) {
    final prefs = studioState.proStudioPrefs;
    final supportedFps = supportedFrameRatesFor(studioState);
    final supportedStab = supportedStabilizationModesFor(studioState);
    final isRecording =
        studioState.recordingState is RecordingActive ||
        studioState.recordingState is RecordingArming;
    final hideDefaultLiveControls = compactLiveHud && isRecording;
    final showShutterAngle =
        supportsShutterAngleLock(studioState) &&
        (!hideDefaultLiveControls || prefs.proVideoShutterAngle.isLocked);
    final showStabilization =
        supportedStab.length > 1 &&
        (!hideDefaultLiveControls ||
            prefs.videoStabilizationMode != VideoStabilizationMode.off);
    final isUnprocessedMic =
        prefs.proAudioInputMode == ProAudioInputMode.unprocessed;
    final showVuMeter =
        isRecording ||
        studioState.liveAudioTelemetry != LiveAudioLevelTelemetry.silent;

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (supportedFps.length > 1)
          _ProAvBorderlessChip(
            chipKey: FilmicViewfinderKeys.proVideoFpsChip,
            label: prefs.proVideoFrameRate.code,
            tooltip: isRecording
                ? FilmicViewfinderStrings.proVideoFpsLockedTooltip
                : StringConstants.proVideoFpsTooltip,
            isActive: prefs.proVideoFrameRate != ProVideoFrameRate.fps30,
            onTap: isRecording ? null : () => _cycleFps(supportedFps),
          ),
        if (showShutterAngle) ...<Widget>[
          const SizedBox(width: LayoutConstants.space2),
          _ProAvBorderlessChip(
            chipKey: FilmicViewfinderKeys.proVideoShutterAngleChip,
            label: prefs.proVideoShutterAngle.code,
            tooltip: StringConstants.proVideoShutterAngleTooltip,
            isActive: prefs.proVideoShutterAngle.isLocked,
            onTap: _cycleShutterAngle,
          ),
        ],
        if (showStabilization) ...<Widget>[
          const SizedBox(width: LayoutConstants.space2),
          _ProAvBorderlessChip(
            chipKey: FilmicViewfinderKeys.proVideoStabilizationChip,
            label: prefs.videoStabilizationMode.code,
            tooltip: isRecording
                ? FilmicViewfinderStrings.proVideoStabilizationLockedTooltip
                : StringConstants.proVideoStabilizationTooltip,
            isActive:
                prefs.videoStabilizationMode != VideoStabilizationMode.off,
            onTap: isRecording
                ? null
                : () => _cycleStabilization(supportedStab),
          ),
        ],
        for (final extra in midSlotWidgets) ...<Widget>[
          const SizedBox(width: LayoutConstants.space4),
          extra,
        ],
        if (supportsAudioInputModeSelection) ...<Widget>[
          const SizedBox(width: LayoutConstants.space2),
          _ProAvBorderlessChip(
            chipKey: FilmicViewfinderKeys.proAudioInputModeChip,
            icon: _ProAudioMicIcon(
              size: LayoutConstants.videoHudMicIconSize,
              color: !isRecording && isUnprocessedMic
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.seleniumSecondary,
            ),
            label: isUnprocessedMic ? prefs.proAudioInputMode.code : null,
            semanticsLabel:
                '${StringConstants.proAudioInputChipPrefix}${prefs.proAudioInputMode.code}',
            tooltip: isRecording
                ? FilmicViewfinderStrings.proAudioInputModeLockedTooltip
                : StringConstants.proAudioInputModeTooltip,
            isActive: isUnprocessedMic,
            onTap: isRecording ? null : _toggleAudioInput,
          ),
        ],
        if (showVuMeter) ...<Widget>[
          const SizedBox(width: LayoutConstants.space2),
          if (context
                  .findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
              null)
            Consumer(
              builder: (context, ref, _) => ProAudioDbfsVuMeter(
                telemetry: ref.watch(
                  filmicStudioControllerProvider.select(
                    (s) => s.liveAudioTelemetry,
                  ),
                ),
              ),
            )
          else
            ProAudioDbfsVuMeter(telemetry: studioState.liveAudioTelemetry),
        ],
      ],
    );
  }
}

class _ProAvBorderlessChip extends StatelessWidget {
  const _ProAvBorderlessChip({
    required this.chipKey,
    required this.tooltip,
    required this.isActive,
    required this.onTap,
    this.label,
    this.semanticsLabel,
    this.icon,
  });

  final Key chipKey;
  final String? label;
  final String? semanticsLabel;
  final Widget? icon;
  final String tooltip;
  final bool isActive;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final isReadOnlyLocked = onTap == null;
    final textColor = !isReadOnlyLocked && isActive
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    final fontWeight = isReadOnlyLocked
        ? FontWeight.w500
        : (isActive ? FontWeight.w700 : FontWeight.w600);
    final chipBody = Tooltip(
      message: tooltip,
      excludeFromSemantics: true,
      preferBelow: false,
      child: InkWell(
        key: chipKey,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        mouseCursor: isReadOnlyLocked ? SystemMouseCursors.basic : null,
        hoverColor: isReadOnlyLocked ? Colors.transparent : null,
        splashColor: isReadOnlyLocked ? Colors.transparent : null,
        highlightColor: isReadOnlyLocked ? Colors.transparent : null,
        onTap: onTap,
        child: Opacity(
          opacity: isReadOnlyLocked
              ? LayoutConstants.proAvHudLockedReadOnlyOpacity
              : 1.0,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space4,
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
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      if (icon case final Widget leading) leading,
                      if (icon != null && label != null)
                        const SizedBox(width: LayoutConstants.space4),
                      if (label case final String text)
                        Text(
                          text,
                          maxLines: 1,
                          softWrap: false,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: textColor,
                            fontWeight: fontWeight,
                            fontFeatures: const <ui.FontFeature>[
                              ui.FontFeature.tabularFigures(),
                            ],
                          ),
                        ),
                    ],
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: isActive && !isReadOnlyLocked),
                ],
              ),
            ),
          ),
        ),
      ),
    );
    if (semanticsLabel == null) {
      return chipBody;
    }
    return Semantics(
      button: true,
      enabled: !isReadOnlyLocked,
      readOnly: isReadOnlyLocked,
      label: semanticsLabel,
      child: chipBody,
    );
  }
}

class _ProAudioMicIcon extends StatelessWidget {
  const _ProAudioMicIcon({required this.size, required this.color});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size.square(size),
      painter: _ProAudioMicPainter(color: color),
    );
  }
}

class _ProAudioMicPainter extends CustomPainter {
  const _ProAudioMicPainter({required this.color});

  static const double _strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double _capsuleHalfWidthFrac = 0.16;
  static const double _capsuleTopFrac = 0.12;
  static const double _capsuleBottomFrac = 0.54;
  static const double _yokeRadiusFrac = 0.29;
  static const double _yokeCenterYFrac = 0.42;
  static const double _stemBottomFrac = 0.88;
  static const double _baseHalfWidthFrac = 0.18;
  static const double _halfCircleRad = 3.141592653589793;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final cx = w * LayoutConstants.verticalCenterRatio;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final capsuleHalfW = w * _capsuleHalfWidthFrac;
    final capsuleRect = RRect.fromRectAndRadius(
      Rect.fromLTRB(
        cx - capsuleHalfW,
        h * _capsuleTopFrac,
        cx + capsuleHalfW,
        h * _capsuleBottomFrac,
      ),
      Radius.circular(capsuleHalfW),
    );
    canvas.drawRRect(capsuleRect, stroke);

    final yokeRadius = w * _yokeRadiusFrac;
    final yokeCy = h * _yokeCenterYFrac;
    canvas.drawArc(
      Rect.fromCircle(center: Offset(cx, yokeCy), radius: yokeRadius),
      0.0,
      _halfCircleRad,
      false,
      stroke,
    );

    final stemTop = yokeCy + yokeRadius;
    final stemBottom = h * _stemBottomFrac;
    canvas.drawLine(Offset(cx, stemTop), Offset(cx, stemBottom), stroke);
    final baseHalfW = w * _baseHalfWidthFrac;
    canvas.drawLine(
      Offset(cx - baseHalfW, stemBottom),
      Offset(cx + baseHalfW, stemBottom),
      stroke,
    );
  }

  @override
  bool shouldRepaint(covariant _ProAudioMicPainter oldDelegate) =>
      oldDelegate.color != color;
}
