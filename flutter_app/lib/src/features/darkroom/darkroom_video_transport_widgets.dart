import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import 'darkroom_video_preview.dart' show DarkroomVideoOverlayScope;

const int _secondsPerMinute = 60;
const int _tenthsPerSecond = 10;
const int _millisPerTenth = 100;
const int _timecodeSecondsWidth = 2;
const String _timecodePadChar = '0';

/// Formats a playback [Duration] as `M:SS` for the Darkroom video transport bar.
String formatDarkroomVideoTimecode(Duration duration) {
  final clampedSeconds = duration.inSeconds < 0 ? 0 : duration.inSeconds;
  final minutes = clampedSeconds ~/ _secondsPerMinute;
  final seconds = (clampedSeconds % _secondsPerMinute).toString().padLeft(
    _timecodeSecondsWidth,
    _timecodePadChar,
  );
  return '$minutes:$seconds';
}

/// Formats a playback [Duration] with tenth-of-a-second precision (`M:SS.d`)
/// while actively scrubbing a clip in Darkroom.
String formatDarkroomVideoTimecodePrecise(Duration duration) {
  final clampedMs = duration.inMilliseconds < 0 ? 0 : duration.inMilliseconds;
  final totalSeconds = clampedMs ~/ Duration.millisecondsPerSecond;
  final minutes = totalSeconds ~/ _secondsPerMinute;
  final seconds = (totalSeconds % _secondsPerMinute).toString().padLeft(
    _timecodeSecondsWidth,
    _timecodePadChar,
  );
  final tenths =
      ((clampedMs % Duration.millisecondsPerSecond) ~/ _millisPerTenth).clamp(
        0,
        _tenthsPerSecond - 1,
      );
  return '$minutes:$seconds.$tenths';
}

/// Centered circular play/replay trigger overlay for [DarkroomVideoPreview].
class DarkroomVideoCenterPlayOverlay extends StatelessWidget {
  const DarkroomVideoCenterPlayOverlay({
    super.key,
    required this.hidden,
    required this.iconKind,
    required this.onPressed,
  });

  static const double _centerPlayIconSize = 44.0;
  static const double _centerPlayCircleSize = 68.0;
  static const double _centerPlayScrimAlpha = 0.46;
  static const Duration _chromeFadeDuration = Duration(
    milliseconds: LayoutConstants.studioImmersiveChromeDurationMs,
  );

  final bool hidden;
  final VideoTransportIconKind iconKind;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final tooltip = iconKind == VideoTransportIconKind.replay
        ? FilmicDarkroomStrings.videoTransportReplayTooltip
        : FilmicDarkroomStrings.videoTransportPlayTooltip;
    return IgnorePointer(
      ignoring: hidden,
      child: ExcludeSemantics(
        excluding: hidden,
        child: AnimatedOpacity(
          opacity: hidden ? 0.0 : 1.0,
          duration: _chromeFadeDuration,
          curve: Curves.easeOutCubic,
          child: Center(
            child: Semantics(
              button: true,
              label: tooltip,
              child: MouseRegion(
                cursor: SystemMouseCursors.click,
                child: GestureDetector(
                  key: FilmicDarkroomKeys.darkroomVideoCenterPlayButton,
                  behavior: HitTestBehavior.opaque,
                  onTap: onPressed,
                  child: Container(
                    width: _centerPlayCircleSize,
                    height: _centerPlayCircleSize,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: FilmicColors.obsidianChassis.withValues(
                        alpha: _centerPlayScrimAlpha,
                      ),
                    ),
                    child: VideoTransportVectorIcon(
                      kind: iconKind,
                      size: _centerPlayIconSize,
                      color: FilmicColors.silverHalidePrimary,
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

/// Lightweight bridge allowing [DarkroomPortraitFrostedBottomStack] to host a
/// video's transport strip seamlessly inside the single unified rounded bottom
/// deck while [DarkroomVideoPreview] drives live playback ticks.
class DarkroomVideoTransportBridge extends ChangeNotifier {
  Object? _owner;
  Widget? Function()? _builder;
  bool _disposed = false;
  bool _pendingPostFrameNotify = false;

  bool get hasAttachedSource => _builder != null;

  void attachSource(Object owner, Widget? Function() builder) {
    _owner = owner;
    _builder = builder;
  }

  void detachSource(Object owner) {
    if (identical(_owner, owner)) {
      _owner = null;
      _builder = null;
    }
  }

  void notifyPlaybackChanged() {
    if (_disposed) {
      return;
    }
    final phase = SchedulerBinding.instance.schedulerPhase;
    if (phase == SchedulerPhase.persistentCallbacks ||
        phase == SchedulerPhase.midFrameMicrotasks) {
      if (_pendingPostFrameNotify) {
        return;
      }
      _pendingPostFrameNotify = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _pendingPostFrameNotify = false;
        if (!_disposed) {
          notifyListeners();
        }
      });
      return;
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  Widget? buildTransportRow() => _builder?.call();
}

/// Unified transport bar shared by native and flipbook Darkroom video players.
class DarkroomVideoTransportCapsule extends StatefulWidget {
  const DarkroomVideoTransportCapsule({
    super.key,
    required this.playTooltip,
    required this.playIconKind,
    required this.onTogglePlayPause,
    required this.elapsedLabel,
    required this.durationLabel,
    required this.progressFraction,
    required this.keyframeFractions,
    this.trimStartFraction = 0.0,
    this.trimEndFraction = 1.0,
    this.embeddedInSheet = false,
    this.onScrubFraction,
    this.onScrubEnd,
    this.isMuted,
    this.onToggleMute,
  });

  static const double _transportIconSize = 20.0;
  static const double _timecodeFixedWidth = 52.0;
  static const double _fineScrubVerticalThresholdPx = 28.0;
  static const double _fineScrubSensitivity = 0.25;
  static const double _wheelCoarseStepFraction = 0.05;
  static const double _wheelFineStepFraction = 0.01;

  final String playTooltip;
  final VideoTransportIconKind playIconKind;
  final VoidCallback onTogglePlayPause;
  final String elapsedLabel;
  final String durationLabel;
  final double progressFraction;
  final List<double> keyframeFractions;
  final double trimStartFraction;
  final double trimEndFraction;
  final bool embeddedInSheet;
  final ValueChanged<double>? onScrubFraction;
  final VoidCallback? onScrubEnd;
  final bool? isMuted;
  final VoidCallback? onToggleMute;

  @override
  State<DarkroomVideoTransportCapsule> createState() =>
      _DarkroomVideoTransportCapsuleState();
}

class _DarkroomVideoTransportCapsuleState
    extends State<DarkroomVideoTransportCapsule> {
  double _dragFraction = 0.0;
  double _lastDragDx = 0.0;

  Widget _buildTransportButton(
    Key buttonKey,
    String tooltip,
    VideoTransportIconKind kind,
    VoidCallback onPressed,
  ) {
    return IconButton(
      key: buttonKey,
      tooltip: tooltip,
      iconSize: DarkroomVideoTransportCapsule._transportIconSize,
      color: FilmicColors.silverHalidePrimary,
      onPressed: onPressed,
      icon: VideoTransportVectorIcon(
        kind: kind,
        size: DarkroomVideoTransportCapsule._transportIconSize,
        color: FilmicColors.silverHalidePrimary,
      ),
    );
  }

  TextStyle _tabularTimecodeStyle() => FilmicTheme.captionMonoStyle.copyWith(
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
  );

  void _handleTrackWheelSignal(PointerSignalEvent event) {
    final handler = widget.onScrubFraction;
    if (handler == null || event is! PointerScrollEvent) {
      return;
    }
    final rawDelta = event.scrollDelta.dy != 0.0
        ? -event.scrollDelta.dy
        : event.scrollDelta.dx;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      final activeHandler = widget.onScrubFraction;
      if (!mounted ||
          activeHandler == null ||
          resolved is! PointerScrollEvent) {
        return;
      }
      final delta = resolved.scrollDelta.dy != 0.0
          ? -resolved.scrollDelta.dy
          : resolved.scrollDelta.dx;
      if (delta == 0.0) {
        return;
      }
      final step = HardwareKeyboard.instance.isShiftPressed
          ? DarkroomVideoTransportCapsule._wheelFineStepFraction
          : DarkroomVideoTransportCapsule._wheelCoarseStepFraction;
      final next = (widget.progressFraction + (delta > 0.0 ? step : -step))
          .clamp(0.0, 1.0);
      activeHandler(next);
      widget.onScrubEnd?.call();
    });
  }

  Widget _buildAnalogScrubTrack() {
    final clamped = widget.progressFraction.clamp(0.0, 1.0);
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = constraints.maxWidth.clamp(1.0, double.infinity);
        final handler = widget.onScrubFraction;
        return MouseRegion(
          cursor: handler != null
              ? SystemMouseCursors.resizeLeftRight
              : MouseCursor.defer,
          child: Listener(
            onPointerSignal: _handleTrackWheelSignal,
            child: GestureDetector(
              key: FilmicDarkroomKeys.darkroomVideoTransportProgress,
              behavior: HitTestBehavior.opaque,
              onTapDown: handler == null
                  ? null
                  : (d) {
                      handler((d.localPosition.dx / width).clamp(0.0, 1.0));
                      widget.onScrubEnd?.call();
                    },
              onHorizontalDragStart: handler == null
                  ? null
                  : (d) {
                      _lastDragDx = d.localPosition.dx;
                      _dragFraction = (d.localPosition.dx / width).clamp(
                        0.0,
                        1.0,
                      );
                      handler(_dragFraction);
                    },
              onHorizontalDragUpdate: handler == null
                  ? null
                  : (d) {
                      final dyFromCenter =
                          (d.localPosition.dy -
                                  LayoutConstants.minTouchTargetSize * 0.5)
                              .abs();
                      final scale =
                          dyFromCenter >
                              DarkroomVideoTransportCapsule
                                  ._fineScrubVerticalThresholdPx
                          ? DarkroomVideoTransportCapsule._fineScrubSensitivity
                          : 1.0;
                      final deltaDx = d.localPosition.dx - _lastDragDx;
                      _lastDragDx = d.localPosition.dx;
                      _dragFraction =
                          (_dragFraction + (deltaDx / width) * scale).clamp(
                            0.0,
                            1.0,
                          );
                      handler(_dragFraction);
                    },
              onHorizontalDragEnd: handler == null
                  ? null
                  : (_) => widget.onScrubEnd?.call(),
              onHorizontalDragCancel: handler == null
                  ? null
                  : () => widget.onScrubEnd?.call(),
              child: SizedBox(
                height: LayoutConstants.minTouchTargetSize,
                child: CustomPaint(
                  painter: AnalogVideoTransportTrackPainter(
                    fraction: clamped,
                    keyframeFractions: widget.keyframeFractions,
                    trimStartFraction: widget.trimStartFraction,
                    trimEndFraction: widget.trimEndFraction,
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final timeStyle = _tabularTimecodeStyle();
    final muteHandler = widget.onToggleMute;
    final muted = widget.isMuted ?? false;
    final rowContent = Padding(
      padding: muteHandler != null
          ? const EdgeInsets.symmetric(horizontal: LayoutConstants.space6)
          : const EdgeInsets.only(
              left: LayoutConstants.space6,
              right: LayoutConstants.space12,
            ),
      child: Row(
        children: <Widget>[
          _buildTransportButton(
            FilmicDarkroomKeys.darkroomVideoTransportPlay,
            widget.playTooltip,
            widget.playIconKind,
            widget.onTogglePlayPause,
          ),
          SizedBox(
            width: DarkroomVideoTransportCapsule._timecodeFixedWidth,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerRight,
              child: Text(
                widget.elapsedLabel,
                textAlign: TextAlign.right,
                maxLines: 1,
                softWrap: false,
                style: timeStyle,
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(child: _buildAnalogScrubTrack()),
          const SizedBox(width: LayoutConstants.space8),
          SizedBox(
            width: DarkroomVideoTransportCapsule._timecodeFixedWidth,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerLeft,
              child: Text(
                widget.durationLabel,
                textAlign: TextAlign.left,
                maxLines: 1,
                softWrap: false,
                style: timeStyle,
              ),
            ),
          ),
          if (muteHandler != null)
            _buildTransportButton(
              FilmicDarkroomKeys.darkroomVideoTransportMute,
              muted
                  ? FilmicDarkroomStrings.videoTransportUnmuteTooltip
                  : FilmicDarkroomStrings.videoTransportMuteTooltip,
              muted
                  ? VideoTransportIconKind.volumeMuted
                  : VideoTransportIconKind.volumeOn,
              muteHandler,
            ),
        ],
      ),
    );
    if (widget.embeddedInSheet) {
      return rowContent;
    }
    return DecoratedBox(
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.frostedOverlaySurfaceAlpha,
        ),
      ),
      child: rowContent,
    );
  }
}

/// Self-explaining inline video rendering progress row ("Rendering video  42%"
/// paired directly with its horizontal brass progress track). Embeds flush
/// inside the unified Darkroom bottom dock in portrait or top-docked when
/// [DarkroomVideoPreview] renders standalone.
class DarkroomVideoDevelopingBadge extends StatelessWidget {
  const DarkroomVideoDevelopingBadge({
    super.key,
    required this.progress,
    this.embeddedInSheet = false,
  });

  static const Key badgeKey = FilmicDarkroomKeys.darkroomVideoDevelopingBadge;
  static const double _barHeight = 2.0;
  static const double _percent = 100.0;
  static const double _trackAlpha = 0.14;
  static const double _standaloneBgAlpha = 0.76;

  final double progress;
  final bool embeddedInSheet;

  @override
  Widget build(BuildContext context) {
    if (!embeddedInSheet &&
        (DarkroomVideoOverlayScope.isCenterPlaySuppressedOf(context) ||
            DarkroomVideoOverlayScope.isTopDevelopingBadgeSuppressedOf(
              context,
            ))) {
      return const SizedBox.shrink();
    }
    final clamped = progress.clamp(0.0, 1.0);
    final pctLabel = '${(clamped * _percent).round()}%';
    final content = Column(
      key: badgeKey,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.fromLTRB(
            LayoutConstants.space14,
            LayoutConstants.space8,
            LayoutConstants.space14,
            LayoutConstants.space6,
          ),
          child: Row(
            children: <Widget>[
              const RedevelopSparkVectorIcon(
                size: LayoutConstants.space14,
                isActive: false,
                color: FilmicColors.brassDialAccent,
                accentColor: FilmicColors.brassDialAccent,
              ),
              const SizedBox(width: LayoutConstants.space8),
              Expanded(
                child: Text(
                  FilmicDarkroomStrings.videoRenderingProgressLabel,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w500,
                  ),
                ),
              ),
              SizedBox(
                width: LayoutConstants.videoRenderPercentReservedWidth,
                child: Text(
                  pctLabel,
                  textAlign: TextAlign.right,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.brassDialAccent,
                    fontWeight: FontWeight.w600,
                    fontFeatures: const <FontFeature>[
                      FontFeature.tabularFigures(),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(
            LayoutConstants.space14,
            0.0,
            LayoutConstants.space14,
            LayoutConstants.space6,
          ),
          child: ClipRRect(
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            child: SizedBox(
              height: _barHeight,
              child: LinearProgressIndicator(
                value: clamped,
                backgroundColor: FilmicColors.silverHalidePrimary.withValues(
                  alpha: _trackAlpha,
                ),
                valueColor: const AlwaysStoppedAnimation<Color>(
                  FilmicColors.brassDialAccent,
                ),
              ),
            ),
          ),
        ),
      ],
    );
    if (embeddedInSheet) {
      return IgnorePointer(child: content);
    }
    final topInset = MediaQuery.paddingOf(context).top;
    return IgnorePointer(
      child: Align(
        alignment: Alignment.topCenter,
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: _standaloneBgAlpha,
            ),
          ),
          child: Padding(
            padding: EdgeInsets.only(top: topInset),
            child: content,
          ),
        ),
      ),
    );
  }
}

/// Tactile engraved analog ruler track for Darkroom video scrubbing:
/// subtle graduation ticks, silver progress hairline, optional trim brackets,
/// brass keyframe diamonds, and crisp brass playhead needle.
class AnalogVideoTransportTrackPainter extends CustomPainter {
  const AnalogVideoTransportTrackPainter({
    required this.fraction,
    this.keyframeFractions = const <double>[],
    this.trimStartFraction = 0.0,
    this.trimEndFraction = 1.0,
  });

  static const int _tickCount = 24;
  static const int _majorTickInterval = 6;
  static const double _minorTickHalfHeight = 3.0;
  static const double _majorTickHalfHeight = 5.5;
  static const double _needleHalfHeight = 8.0;
  static const double _needleStrokeWidth = 2.0;
  static const double _trackStrokeWidth = 1.6;
  static const double _tickStrokeWidth = 1.0;
  static const double _unplayedTickAlpha = 0.28;
  static const double _playedTickAlpha = 0.72;
  static const double _trimmedOutTickAlpha = 0.14;
  static const double _keyframeDiamondRadius = 3.6;
  static const double _trimBracketHalfHeight = 6.5;
  static const double _trimBracketWidth = 3.5;
  static const double _trimBracketStroke = 1.6;
  static const double _trimEndpointEpsilon = 0.005;

  final double fraction;
  final List<double> keyframeFractions;
  final double trimStartFraction;
  final double trimEndFraction;

  bool get _hasTrim =>
      trimStartFraction > _trimEndpointEpsilon ||
      trimEndFraction < 1.0 - _trimEndpointEpsilon;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final midY = size.height * 0.5;
    final playX = (size.width * fraction.clamp(0.0, 1.0)).clamp(
      0.0,
      size.width,
    );
    final trimIn = trimStartFraction.clamp(0.0, 1.0);
    final trimOut = trimEndFraction.clamp(trimIn, 1.0);

    final basePaint = Paint()
      ..color = FilmicColors.matteHairlineBorder
      ..strokeWidth = _trackStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(0.0, midY), Offset(size.width, midY), basePaint);

    final tickPaint = Paint()
      ..strokeWidth = _tickStrokeWidth
      ..strokeCap = StrokeCap.round;
    for (var i = 0; i <= _tickCount; i++) {
      final t = i / _tickCount;
      final x = t * size.width;
      final isMajor = i % _majorTickInterval == 0;
      final halfH = isMajor ? _majorTickHalfHeight : _minorTickHalfHeight;
      final outsideTrim = _hasTrim && (t < trimIn || t > trimOut);
      tickPaint.color = FilmicColors.silverHalidePrimary.withValues(
        alpha: outsideTrim
            ? _trimmedOutTickAlpha
            : (t <= fraction ? _playedTickAlpha : _unplayedTickAlpha),
      );
      canvas.drawLine(
        Offset(x, midY - halfH),
        Offset(x, midY + halfH),
        tickPaint,
      );
    }

    if (playX > 0.0) {
      final playedPaint = Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..strokeWidth = _trackStrokeWidth
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(Offset(0.0, midY), Offset(playX, midY), playedPaint);
    }

    if (_hasTrim) {
      final bracketPaint = Paint()
        ..color = FilmicColors.brassDialAccent
        ..strokeWidth = _trimBracketStroke
        ..style = PaintingStyle.stroke
        ..strokeCap = StrokeCap.round;
      final inX = (size.width * trimIn).clamp(0.0, size.width);
      final outX = (size.width * trimOut).clamp(0.0, size.width);
      final inPath = Path()
        ..moveTo(inX + _trimBracketWidth, midY - _trimBracketHalfHeight)
        ..lineTo(inX, midY - _trimBracketHalfHeight)
        ..lineTo(inX, midY + _trimBracketHalfHeight)
        ..lineTo(inX + _trimBracketWidth, midY + _trimBracketHalfHeight);
      final outPath = Path()
        ..moveTo(outX - _trimBracketWidth, midY - _trimBracketHalfHeight)
        ..lineTo(outX, midY - _trimBracketHalfHeight)
        ..lineTo(outX, midY + _trimBracketHalfHeight)
        ..lineTo(outX - _trimBracketWidth, midY + _trimBracketHalfHeight);
      canvas
        ..drawPath(inPath, bracketPaint)
        ..drawPath(outPath, bracketPaint);
    }

    if (keyframeFractions.isNotEmpty) {
      final kfPaint = Paint()
        ..color = FilmicColors.brassDialAccent
        ..style = PaintingStyle.fill;
      for (final kf in keyframeFractions) {
        final kx = (size.width * kf.clamp(0.0, 1.0)).clamp(0.0, size.width);
        final diamond = Path()
          ..moveTo(kx, midY - _keyframeDiamondRadius)
          ..lineTo(kx + _keyframeDiamondRadius, midY)
          ..lineTo(kx, midY + _keyframeDiamondRadius)
          ..lineTo(kx - _keyframeDiamondRadius, midY)
          ..close();
        canvas.drawPath(diamond, kfPaint);
      }
    }

    final needlePaint = Paint()
      ..color = FilmicColors.brassDialAccent
      ..strokeWidth = _needleStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(
      Offset(playX, midY - _needleHalfHeight),
      Offset(playX, midY + _needleHalfHeight),
      needlePaint,
    );
  }

  @override
  bool shouldRepaint(covariant AnalogVideoTransportTrackPainter oldDelegate) {
    if (oldDelegate.fraction != fraction ||
        oldDelegate.trimStartFraction != trimStartFraction ||
        oldDelegate.trimEndFraction != trimEndFraction ||
        oldDelegate.keyframeFractions.length != keyframeFractions.length) {
      return true;
    }
    for (var i = 0; i < keyframeFractions.length; i++) {
      if (oldDelegate.keyframeFractions[i] != keyframeFractions[i]) {
        return true;
      }
    }
    return false;
  }
}
