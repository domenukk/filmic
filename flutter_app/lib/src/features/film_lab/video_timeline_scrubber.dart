import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/models/video_roll_and_recording_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_interactive_edit_scope.dart';
import 'optics_perspective_and_format_widgets.dart'
    show videoReframeAlignmentGridNotifier;

part 'video_motion_speed_strip.dart';

enum _TimelineDragTarget { playhead, trimStart, trimEnd }

int _activeVideoReframeGridOwners = 0;

/// Marks a video pinch/pan or zoom-slider gesture active on [videoReframeAlignmentGridNotifier].
void acquireVideoReframeAlignmentGrid() {
  _activeVideoReframeGridOwners += 1;
  videoReframeAlignmentGridNotifier.value = true;
}

/// Resets [videoReframeAlignmentGridNotifier] safely from gesture release or mid-frame `dispose()`.
void resetVideoReframeAlignmentGridSafely({bool releaseOwner = true}) {
  if (releaseOwner && _activeVideoReframeGridOwners > 0) {
    _activeVideoReframeGridOwners -= 1;
  }
  if (_activeVideoReframeGridOwners == 0) {
    _resetNotifierSafely(
      videoReframeAlignmentGridNotifier,
      guard: () => _activeVideoReframeGridOwners == 0,
    );
  }
}

void _resetNotifierSafely(
  ValueNotifier<bool> notifier, {
  bool Function()? guard,
}) {
  if (!notifier.value) return;
  if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.idle) {
    notifier.value = false;
    return;
  }
  SchedulerBinding.instance.addPostFrameCallback((_) {
    if (notifier.value && (guard?.call() ?? true)) {
      notifier.value = false;
    }
  });
}

/// Flush, pill-free analog film-ruler timeline docked inside the
/// Film Lab sheet when grading a video clip:
/// - Smooth continuous millisecond scrubbing (with vertical-pull `0.25×` fine scrub)
/// - Draggable `[` / `]` non-destructive cut handles + single-frame `◀` / `▶` step
/// - Inline brass `◆` look & motion keyframe pins
/// - Expandable compact speed (`0.5×`..`2×`) & crop/pan motion strip.
class VideoTimelineScrubberBar extends StatefulWidget {
  const VideoTimelineScrubberBar({
    super.key,
    required this.clip,
    required this.onSelectFrame,
    required this.onToggleKeyframe,
    this.onSeekTimeMs,
    this.onStepFrame,
    this.onDragTrimStartMs,
    this.onDragTrimEndMs,
    this.onSelectSpeed,
    this.onUpdateReframe,
    this.onReframeGestureActiveChanged,
    this.isKeyframeAtCurrentFrame = false,
    this.activeKeyframeEasing,
    this.onSelectKeyframeEasing,
    this.onToggleTrimStart,
    this.onToggleTrimEnd,
    this.isTrimStartAtCurrentFrame = false,
    this.isTrimEndAtCurrentFrame = false,
  });

  final VideoRollItem clip;
  final ValueChanged<int> onSelectFrame;
  final VoidCallback onToggleKeyframe;
  final ValueChanged<int>? onSeekTimeMs;
  final ValueChanged<int>? onStepFrame;
  final ValueChanged<int>? onDragTrimStartMs;
  final ValueChanged<int>? onDragTrimEndMs;
  final ValueChanged<double>? onSelectSpeed;
  final void Function({double? cropZoom, double? panX, double? panY})?
  onUpdateReframe;
  final ValueChanged<bool>? onReframeGestureActiveChanged;
  final bool isKeyframeAtCurrentFrame;
  final KeyframeEasing? activeKeyframeEasing;
  final ValueChanged<KeyframeEasing>? onSelectKeyframeEasing;
  final VoidCallback? onToggleTrimStart;
  final VoidCallback? onToggleTrimEnd;
  final bool isTrimStartAtCurrentFrame;
  final bool isTrimEndAtCurrentFrame;

  @override
  State<VideoTimelineScrubberBar> createState() =>
      _VideoTimelineScrubberBarState();
}

class _VideoTimelineScrubberBarState extends State<VideoTimelineScrubberBar> {
  static const double _chevronIconSize = 11.0;
  static const double _readoutWidth = 58.0;
  static const double _compactReadoutWidth = 44.0;
  static const double _stackedRulerBreakpointDp = 360.0;
  static const double _inlineTrimMinWidthDp = 400.0;
  static const double _roomyButtonMinWidthDp = 500.0;
  static const double _wheelCoarseFractionStep = 0.05;
  static const double _wheelFineFractionStep = 0.01;
  static const double _keyframeIconSize = LayoutConstants.settingsIconSize;
  static const double _trimIconSize = LayoutConstants.inlineIconSize;
  static const double _motionIconSize = LayoutConstants.inlineIconSize;
  static const double _stepperWidth = 34.0;
  static const double _trimButtonWidth = 36.0;
  static const int _minFramesForScrub = 2;
  static const int _timecodeSecondDigits = 2;
  static const int _maxDisplayFps = 240;
  static const String _timecodePadZero = '0';
  static const String _timecodeSeparator = ':';
  static const String _frameSeparator = '.';
  static const double _trimHandleHitRadiusPx = 16.0;
  static const double _keyframeTapSnapRadiusPx = 12.0;
  static const double _trimEndpointEpsilon = 0.005;
  static const double _fineScrubVerticalThresholdPx = 28.0;
  static const double _fineScrubSensitivity = 0.25;
  static const double _keyframeHapticSnapEpsilon = 0.015;

  bool _isMotionDrawerOpen = false;
  bool _ownsScrubFade = false;
  bool _ownsAlignmentGrid = false;
  _TimelineDragTarget _dragTarget = _TimelineDragTarget.playhead;
  double _dragAnchorFraction = 0.0;
  double _lastDragDx = 0.0;
  double _lastHapticFraction = -1.0;

  void _setScrubbing(bool active) {
    if (_ownsScrubFade == active) return;
    _ownsScrubFade = active;
    if (active) {
      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.videoTimeline,
      );
    } else {
      FilmLabInteractiveEditTracker.end(
        FilmLabInteractiveEditKind.videoTimeline,
      );
    }
  }

  void _setReframeSliderScrubbing(bool active) {
    _setScrubbing(active);
    if (_ownsAlignmentGrid == active) {
      return;
    }
    _ownsAlignmentGrid = active;
    if (active) {
      acquireVideoReframeAlignmentGrid();
    } else {
      resetVideoReframeAlignmentGridSafely();
    }
    widget.onReframeGestureActiveChanged?.call(active);
  }

  @override
  void dispose() {
    if (_ownsAlignmentGrid) {
      _ownsAlignmentGrid = false;
      resetVideoReframeAlignmentGridSafely();
      widget.onReframeGestureActiveChanged?.call(false);
    }
    if (_isMotionDrawerOpen) {
      videoMotionDrawerOpenNotifier.value = false;
    }
    if (_ownsScrubFade) {
      _ownsScrubFade = false;
      FilmLabInteractiveEditTracker.end(
        FilmLabInteractiveEditKind.videoTimeline,
      );
    }
    super.dispose();
  }

  VideoRollItem get clip => widget.clip;

  String _formatReadout({
    required int activeIdx,
    required int stopCount,
    required double fraction,
  }) {
    if (!clip.supportsExactFrameTimecode &&
        clip.recordedFrameBmps.length >= _minFramesForScrub) {
      return '${FilmicFilmLabStrings.videoFrameScrubberPrefix}${activeIdx + 1}'
          '${StringConstants.rollCounterCapacitySeparator}$stopCount';
    }
    final totalMs = clip.duration.inMilliseconds;
    final posMs = (clip.selectedPreviewTimeMs ?? (totalMs * fraction).round())
        .clamp(0, totalMs > 0 ? totalMs : 0);
    final totalSec = posMs ~/ Duration.millisecondsPerSecond;
    final mins = totalSec ~/ Duration.secondsPerMinute;
    final secs = totalSec % Duration.secondsPerMinute;
    final paddedSecs = secs.toString().padLeft(
      _timecodeSecondDigits,
      _timecodePadZero,
    );
    if (clip.fps > 0) {
      final safeFps = clip.fps.clamp(1, _maxDisplayFps);
      final subMs = posMs % Duration.millisecondsPerSecond;
      final frameInSec = ((subMs * safeFps) ~/ Duration.millisecondsPerSecond)
          .clamp(0, safeFps - 1);
      final paddedFrame = frameInSec.toString().padLeft(
        _timecodeSecondDigits,
        _timecodePadZero,
      );
      return '$mins$_timecodeSeparator$paddedSecs$_frameSeparator$paddedFrame';
    }
    return '$mins$_timecodeSeparator$paddedSecs';
  }

  @override
  Widget build(BuildContext context) {
    final frameCount = clip.effectiveTimelineStopCount;
    if (frameCount < _minFramesForScrub) {
      return const SizedBox.shrink();
    }
    final activeIdx = clip.selectedPreviewFrameIndex.clamp(0, frameCount - 1);
    final fraction = clip.activePreviewFraction;
    final totalMs = clip.duration.inMilliseconds;
    final currentMs =
        clip.selectedPreviewTimeMs ?? (totalMs * fraction).round();
    final useExactStep =
        widget.onStepFrame != null && clip.supportsExactFrameTimecode;
    final canStepPrev = useExactStep ? currentMs > 0 : activeIdx > 0;
    final canStepNext = useExactStep
        ? currentMs < totalMs
        : activeIdx + 1 < frameCount;
    final readoutLabel = _formatReadout(
      activeIdx: activeIdx,
      stopCount: frameCount,
      fraction: fraction,
    );
    final keyframeFractions = <double>[
      for (final kf in clip.gradeKeyframes) kf.clampedFraction,
    ];
    final keyframeTooltip = widget.isKeyframeAtCurrentFrame
        ? FilmicFilmLabStrings.videoKeyframeRemoveTooltip
        : FilmicFilmLabStrings.videoKeyframePinTooltip;
    final canShowMotionToggle =
        widget.onSelectSpeed != null || widget.onUpdateReframe != null;
    final hasActiveMotionOrSpeed = clip.hasCustomSpeed || clip.hasCustomReframe;

    final hasTrimButtons =
        widget.onToggleTrimStart != null || widget.onToggleTrimEnd != null;

    return LayoutBuilder(
      builder: (context, constraints) {
        final maxW = constraints.maxWidth;
        final isStacked = maxW.isFinite && maxW < _stackedRulerBreakpointDp;
        final isCompact = maxW.isFinite && maxW < _inlineTrimMinWidthDp;
        final isRoomy = !maxW.isFinite || maxW >= _roomyButtonMinWidthDp;
        final actionWidth = isRoomy
            ? LayoutConstants.minTouchTargetSize
            : _trimButtonWidth;
        final stepWidth = isRoomy
            ? LayoutConstants.minTouchTargetSize
            : _stepperWidth;
        final canOpenDrawer =
            canShowMotionToggle || (isCompact && hasTrimButtons);
        final trimWidgets = <Widget>[
          if (widget.onToggleTrimStart != null)
            _buildTrimBracketButton(
              buttonKey: FilmicFilmLabKeys.videoTrimStartButton,
              tooltip: widget.isTrimStartAtCurrentFrame
                  ? FilmicFilmLabStrings.videoTrimStartClearTooltip
                  : FilmicFilmLabStrings.videoTrimStartTooltip,
              isStartBracket: true,
              isAtCurrentFrame: widget.isTrimStartAtCurrentFrame,
              hasBound: (clip.trimStartMs ?? 0) > 0,
              minWidth: actionWidth,
              onTap: widget.onToggleTrimStart!,
            ),
          if (widget.onToggleTrimEnd != null)
            _buildTrimBracketButton(
              buttonKey: FilmicFilmLabKeys.videoTrimEndButton,
              tooltip: widget.isTrimEndAtCurrentFrame
                  ? FilmicFilmLabStrings.videoTrimEndClearTooltip
                  : FilmicFilmLabStrings.videoTrimEndTooltip,
              isStartBracket: false,
              isAtCurrentFrame: widget.isTrimEndAtCurrentFrame,
              hasBound:
                  clip.trimEndMs != null &&
                  totalMs > 0 &&
                  clip.trimEndMs! < totalMs,
              minWidth: actionWidth,
              onTap: widget.onToggleTrimEnd!,
            ),
        ];
        final prevButton = _buildStepperButton(
          buttonKey: FilmicFilmLabKeys.videoFrameScrubberPrevButton,
          tooltip: FilmicFilmLabStrings.videoFrameScrubberPrevTooltip,
          enabled: canStepPrev,
          quarterTurns: 0,
          minWidth: stepWidth,
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            if (useExactStep) {
              widget.onStepFrame!(-1);
            } else {
              widget.onSelectFrame(activeIdx - 1);
            }
          },
        );
        final readoutWidget = SizedBox(
          width: isCompact ? _compactReadoutWidth : _readoutWidth,
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Text(
              readoutLabel,
              key: FilmicFilmLabKeys.videoFrameScrubberReadout,
              maxLines: 1,
              softWrap: false,
              textAlign: TextAlign.center,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
              ),
            ),
          ),
        );
        final rulerWidget = _buildContinuousRuler(
          frameCount: frameCount,
          activeIdx: activeIdx,
          fraction: fraction,
          keyframeFractions: keyframeFractions,
          trimStartFraction: clip.trimStartFraction,
          trimEndFraction: clip.trimEndFraction,
        );
        final nextButton = _buildStepperButton(
          buttonKey: FilmicFilmLabKeys.videoFrameScrubberNextButton,
          tooltip: FilmicFilmLabStrings.videoFrameScrubberNextTooltip,
          enabled: canStepNext,
          quarterTurns: 2,
          minWidth: stepWidth,
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            if (useExactStep) {
              widget.onStepFrame!(1);
            } else {
              widget.onSelectFrame(activeIdx + 1);
            }
          },
        );
        final keyframeButton = Semantics(
          button: true,
          toggled: widget.isKeyframeAtCurrentFrame,
          label: keyframeTooltip,
          excludeSemantics: true,
          child: Tooltip(
            message: keyframeTooltip,
            excludeFromSemantics: true,
            preferBelow: false,
            child: InkWell(
              key: FilmicFilmLabKeys.videoGradeKeyframeToggleButton,
              customBorder: const CircleBorder(),
              onTap: () {
                unawaited(FilmicHapticService.instance.triggerDetent());
                widget.onToggleKeyframe();
              },
              child: ConstrainedBox(
                constraints: BoxConstraints(
                  minWidth: actionWidth,
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Center(
                  child: CustomPaint(
                    size: const Size.square(_keyframeIconSize),
                    painter: _KeyframeDiamondIconPainter(
                      isPinned: widget.isKeyframeAtCurrentFrame,
                      hasAnyKeyframes: keyframeFractions.isNotEmpty,
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        final motionButton = canOpenDrawer
            ? _buildMotionToggleButton(
                hasActive:
                    hasActiveMotionOrSpeed || (isCompact && clip.hasTrim),
                minWidth: actionWidth,
              )
            : null;
        return Column(
          key: FilmicFilmLabKeys.videoFrameScrubber,
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            if (isStacked) ...<Widget>[
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                ),
                child: rulerWidget,
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space4,
                ),
                child: Row(
                  children: <Widget>[
                    prevButton,
                    readoutWidget,
                    nextButton,
                    const Spacer(),
                    ?motionButton,
                    keyframeButton,
                  ],
                ),
              ),
            ] else
              Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: isCompact
                      ? LayoutConstants.space4
                      : LayoutConstants.space6,
                ),
                child: Row(
                  children: <Widget>[
                    prevButton,
                    readoutWidget,
                    const SizedBox(width: LayoutConstants.space4),
                    Expanded(child: rulerWidget),
                    const SizedBox(width: LayoutConstants.space2),
                    nextButton,
                    if (!isCompact) ...trimWidgets,
                    ?motionButton,
                    keyframeButton,
                  ],
                ),
              ),
            if (widget.isKeyframeAtCurrentFrame &&
                widget.onSelectKeyframeEasing != null)
              _KeyframeEasingSelectorStrip(
                selectedEasing:
                    widget.activeKeyframeEasing ?? KeyframeEasing.smoothstep,
                onSelectEasing: widget.onSelectKeyframeEasing!,
              ),
            if (_isMotionDrawerOpen && canOpenDrawer)
              _VideoMotionAndSpeedDrawer(
                clip: clip,
                onSelectSpeed: widget.onSelectSpeed,
                onUpdateReframe: widget.onUpdateReframe,
                onScrubbingChanged: _setReframeSliderScrubbing,
                compactTrimActions: isCompact ? trimWidgets : const <Widget>[],
              ),
          ],
        );
      },
    );
  }

  Widget _buildMotionToggleButton({
    required bool hasActive,
    required double minWidth,
  }) {
    final color = _isMotionDrawerOpen || hasActive
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      toggled: _isMotionDrawerOpen || hasActive,
      label: FilmicFilmLabStrings.videoMotionSpeedTooltip,
      excludeSemantics: true,
      child: Tooltip(
        message: FilmicFilmLabStrings.videoMotionSpeedTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicFilmLabKeys.videoMotionSpeedToggleButton,
          customBorder: const CircleBorder(),
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            final nextOpen = !_isMotionDrawerOpen;
            if (!nextOpen && _ownsAlignmentGrid) {
              _setReframeSliderScrubbing(false);
            }
            setState(() => _isMotionDrawerOpen = nextOpen);
            videoMotionDrawerOpenNotifier.value = nextOpen;
          },
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: minWidth,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: CustomPaint(
                size: const Size.square(_motionIconSize),
                painter: _VideoMotionIconPainter(color: color),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildTrimBracketButton({
    required Key buttonKey,
    required String tooltip,
    required bool isStartBracket,
    required bool isAtCurrentFrame,
    required bool hasBound,
    required double minWidth,
    required VoidCallback onTap,
  }) {
    final color = isAtCurrentFrame
        ? FilmicColors.brassDialAccent
        : (hasBound
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary);
    return Semantics(
      button: true,
      toggled: isAtCurrentFrame || hasBound,
      label: tooltip,
      excludeSemantics: true,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          customBorder: const CircleBorder(),
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            onTap();
          },
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: minWidth,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: CustomPaint(
                size: const Size.square(_trimIconSize),
                painter: _TrimBracketIconPainter(
                  isStartBracket: isStartBracket,
                  color: color,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  void _maybeTriggerMarkerDetent(
    double nextFrac,
    List<double> keyframeFractions,
  ) {
    for (final kf in keyframeFractions) {
      if ((nextFrac - kf).abs() <= _keyframeHapticSnapEpsilon &&
          (_lastHapticFraction - kf).abs() > _keyframeHapticSnapEpsilon) {
        _lastHapticFraction = kf;
        unawaited(FilmicHapticService.instance.triggerDetent());
        return;
      }
    }
    if ((_lastHapticFraction - nextFrac).abs() >
        2.0 * _keyframeHapticSnapEpsilon) {
      _lastHapticFraction = -1.0;
    }
  }

  Widget _buildContinuousRuler({
    required int frameCount,
    required int activeIdx,
    required double fraction,
    required List<double> keyframeFractions,
    required double trimStartFraction,
    required double trimEndFraction,
  }) {
    final totalMs = clip.duration.inMilliseconds;
    final supportsMsSeek =
        widget.onSeekTimeMs != null && clip.supportsExactFrameTimecode;
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = constraints.maxWidth.clamp(1.0, double.infinity);

        void applyFraction(double norm) {
          final clamped = norm.clamp(0.0, 1.0);
          _maybeTriggerMarkerDetent(clamped, keyframeFractions);
          switch (_dragTarget) {
            case _TimelineDragTarget.trimStart:
              if (widget.onDragTrimStartMs != null && totalMs > 0) {
                widget.onDragTrimStartMs!((clamped * totalMs).round());
              }
            case _TimelineDragTarget.trimEnd:
              if (widget.onDragTrimEndMs != null && totalMs > 0) {
                widget.onDragTrimEndMs!((clamped * totalMs).round());
              }
            case _TimelineDragTarget.playhead:
              if (supportsMsSeek) {
                widget.onSeekTimeMs!((clamped * totalMs).round());
              } else {
                final targetIdx = (clamped * (frameCount - 1)).round().clamp(
                  0,
                  frameCount - 1,
                );
                if (targetIdx != activeIdx) {
                  widget.onSelectFrame(targetIdx);
                }
              }
          }
        }

        void handleTapDown(Offset local) {
          _dragTarget = _TimelineDragTarget.playhead;
          var targetFrac = local.dx / width;
          var bestDist = _keyframeTapSnapRadiusPx;
          for (final kf in keyframeFractions) {
            final d = (local.dx - kf * width).abs();
            if (d <= bestDist) {
              bestDist = d;
              targetFrac = kf;
            }
          }
          applyFraction(targetFrac);
        }

        void handleDragStart(Offset local) {
          final hasTrim =
              trimStartFraction > _trimEndpointEpsilon ||
              trimEndFraction < 1.0 - _trimEndpointEpsilon;
          final inX = trimStartFraction * width;
          final outX = trimEndFraction * width;
          final distIn = (local.dx - inX).abs();
          final distOut = (local.dx - outX).abs();
          if (hasTrim &&
              widget.onDragTrimStartMs != null &&
              distIn <= _trimHandleHitRadiusPx &&
              distIn <= distOut) {
            _dragTarget = _TimelineDragTarget.trimStart;
            _dragAnchorFraction = trimStartFraction;
            unawaited(FilmicHapticService.instance.triggerDetent());
          } else if (hasTrim &&
              widget.onDragTrimEndMs != null &&
              distOut <= _trimHandleHitRadiusPx) {
            _dragTarget = _TimelineDragTarget.trimEnd;
            _dragAnchorFraction = trimEndFraction;
            unawaited(FilmicHapticService.instance.triggerDetent());
          } else {
            _dragTarget = _TimelineDragTarget.playhead;
            _dragAnchorFraction = (local.dx / width).clamp(0.0, 1.0);
            applyFraction(_dragAnchorFraction);
          }
          _lastDragDx = local.dx;
        }

        void handleDragUpdate(Offset local) {
          final dyFromCenter =
              (local.dy - LayoutConstants.minTouchTargetSize * 0.5).abs();
          final scale = dyFromCenter > _fineScrubVerticalThresholdPx
              ? _fineScrubSensitivity
              : 1.0;
          final deltaDx = local.dx - _lastDragDx;
          _lastDragDx = local.dx;
          _dragAnchorFraction =
              (_dragAnchorFraction + (deltaDx / width) * scale).clamp(0.0, 1.0);
          applyFraction(_dragAnchorFraction);
        }

        void handleWheelSignal(PointerSignalEvent event) {
          if (event is! PointerScrollEvent) return;
          final raw = event.scrollDelta.dy != 0.0
              ? -event.scrollDelta.dy
              : event.scrollDelta.dx;
          if (raw == 0.0) return;
          GestureBinding.instance.pointerSignalResolver.register(event, (r) {
            if (!mounted || r is! PointerScrollEvent) return;
            final d = r.scrollDelta.dy != 0.0
                ? -r.scrollDelta.dy
                : r.scrollDelta.dx;
            if (d == 0.0) return;
            final dir = d > 0.0 ? 1 : -1;
            final fine = HardwareKeyboard.instance.isShiftPressed;
            unawaited(FilmicHapticService.instance.triggerDetent());
            if (fine &&
                widget.onStepFrame != null &&
                clip.supportsExactFrameTimecode) {
              widget.onStepFrame!(dir);
            } else if (supportsMsSeek) {
              final step = fine
                  ? _wheelFineFractionStep
                  : _wheelCoarseFractionStep;
              applyFraction((fraction + dir * step).clamp(0.0, 1.0));
            } else {
              widget.onSelectFrame((activeIdx + dir).clamp(0, frameCount - 1));
            }
          });
        }

        return Semantics(
          slider: true,
          label: FilmicFilmLabStrings.videoTimelineScrubSemantics,
          value: '${activeIdx + 1} / $frameCount',
          child: MouseRegion(
            cursor: SystemMouseCursors.resizeLeftRight,
            child: Listener(
              onPointerSignal: handleWheelSignal,
              child: GestureDetector(
                key: FilmicFilmLabKeys.videoTimelineScrubRuler,
                behavior: HitTestBehavior.opaque,
                onTapDown: (d) => handleTapDown(d.localPosition),
                onHorizontalDragStart: (d) {
                  _setScrubbing(true);
                  handleDragStart(d.localPosition);
                },
                onHorizontalDragUpdate: (d) =>
                    handleDragUpdate(d.localPosition),
                onHorizontalDragEnd: (_) {
                  _dragTarget = _TimelineDragTarget.playhead;
                  _setScrubbing(false);
                },
                onHorizontalDragCancel: () {
                  _dragTarget = _TimelineDragTarget.playhead;
                  _setScrubbing(false);
                },
                child: SizedBox(
                  height: LayoutConstants.minTouchTargetSize,
                  child: CustomPaint(
                    painter: _VideoTimelineRulerPainter(
                      fraction: fraction,
                      keyframeFractions: keyframeFractions,
                      trimStartFraction: trimStartFraction,
                      trimEndFraction: trimEndFraction,
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _buildStepperButton({
    required Key buttonKey,
    required String tooltip,
    required bool enabled,
    required int quarterTurns,
    required double minWidth,
    required VoidCallback onTap,
  }) {
    return Semantics(
      button: true,
      enabled: enabled,
      label: tooltip,
      excludeSemantics: true,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          customBorder: const CircleBorder(),
          onTap: enabled ? onTap : null,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: minWidth,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: RotatedBox(
                quarterTurns: quarterTurns,
                child: BackChevronVectorIcon(
                  size: _chevronIconSize,
                  color: enabled
                      ? FilmicColors.seleniumSecondary
                      : FilmicColors.engravingMuted,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
