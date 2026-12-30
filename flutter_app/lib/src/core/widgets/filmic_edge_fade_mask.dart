import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../constants/layout_constants.dart';

/// Shared horizontal edge-fade `ShaderMask` (`Single Source of Truth` across
/// Viewfinder filter strips, Manual Dials, Pro Tools HUD, Film Lab panels,
/// and Darkroom strips).
///
/// Automatically tracks descendant horizontal [ScrollMetrics] so leading/trailing
/// edges only fade when scrollable overflow exists past that edge (preventing
/// dimmed first chips at scroll offset `0` and cleanly fading overflowing chips).
class HorizontalEdgeFadeMask extends StatefulWidget {
  const HorizontalEdgeFadeMask({
    super.key,
    required this.child,
    this.stops = LayoutConstants.filmRollModeEdgeFadeShaderStops,
  });

  final Widget child;
  final List<double> stops;

  @override
  State<HorizontalEdgeFadeMask> createState() => _HorizontalEdgeFadeMaskState();
}

class _HorizontalEdgeFadeMaskState extends State<HorizontalEdgeFadeMask> {
  static const double _scrollEdgeEpsilonPx = 0.5;

  bool _hasScrollMetrics = false;
  bool _fadeStart = false;
  bool _fadeEnd = false;
  bool _postFrameSyncScheduled = false;
  bool _pendingFadeStart = false;
  bool _pendingFadeEnd = false;

  void _updateFromMetrics(ScrollMetrics metrics) {
    if (metrics.axis != Axis.horizontal) {
      return;
    }
    final nextStart = metrics.pixels > _scrollEdgeEpsilonPx;
    final nextEnd =
        metrics.pixels < metrics.maxScrollExtent - _scrollEdgeEpsilonPx;
    if (_hasScrollMetrics && nextStart == _fadeStart && nextEnd == _fadeEnd) {
      return;
    }
    final inBuildOrLayout =
        SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks;
    if (inBuildOrLayout) {
      _pendingFadeStart = nextStart;
      _pendingFadeEnd = nextEnd;
      if (!_postFrameSyncScheduled) {
        _postFrameSyncScheduled = true;
        WidgetsBinding.instance.addPostFrameCallback((_) {
          _postFrameSyncScheduled = false;
          if (!mounted) {
            return;
          }
          if (!_hasScrollMetrics ||
              _fadeStart != _pendingFadeStart ||
              _fadeEnd != _pendingFadeEnd) {
            setState(() {
              _hasScrollMetrics = true;
              _fadeStart = _pendingFadeStart;
              _fadeEnd = _pendingFadeEnd;
            });
          }
        });
      }
      return;
    }
    setState(() {
      _hasScrollMetrics = true;
      _fadeStart = nextStart;
      _fadeEnd = nextEnd;
    });
  }

  @override
  Widget build(BuildContext context) {
    final fadeStart = _hasScrollMetrics && _fadeStart;
    final fadeEnd = _hasScrollMetrics && _fadeEnd;
    final colors = <Color>[
      fadeStart ? Colors.transparent : Colors.black,
      Colors.black,
      Colors.black,
      fadeEnd ? Colors.transparent : Colors.black,
    ];
    return NotificationListener<ScrollMetricsNotification>(
      onNotification: (notification) {
        _updateFromMetrics(notification.metrics);
        return false;
      },
      child: NotificationListener<ScrollNotification>(
        onNotification: (notification) {
          _updateFromMetrics(notification.metrics);
          return false;
        },
        child: ShaderMask(
          shaderCallback: (Rect bounds) {
            return LinearGradient(
              colors: colors,
              stops: widget.stops,
            ).createShader(bounds);
          },
          blendMode: BlendMode.dstIn,
          child: widget.child,
        ),
      ),
    );
  }
}

/// Shared vertical edge-fade `ShaderMask` (`Single Source of Truth` across
/// Film Lab and Edit History scrollable containers).
class VerticalEdgeFadeMask extends StatelessWidget {
  const VerticalEdgeFadeMask({
    super.key,
    required this.child,
    this.stops = LayoutConstants.verticalEdgeFadeShaderStops,
  });

  final Widget child;
  final List<double> stops;

  @override
  Widget build(BuildContext context) {
    return ShaderMask(
      shaderCallback: (Rect bounds) {
        return LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: const <Color>[
            Colors.transparent,
            Colors.black,
            Colors.black,
            Colors.transparent,
          ],
          stops: stops,
        ).createShader(bounds);
      },
      blendMode: BlendMode.dstIn,
      child: child,
    );
  }
}

/// Shared horizontal/vertical padding wrapper for `TactileDialRow` entries
/// across Tone, HSL Color, Grain & Optics, RAW Sensor, and Diagnostics panels.
class FilmicDialRowPadding extends StatelessWidget {
  const FilmicDialRowPadding({
    super.key,
    required this.child,
    this.verticalPadding = LayoutConstants.space2,
  });

  final Widget child;
  final double verticalPadding;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: verticalPadding,
      ),
      child: child,
    );
  }
}
