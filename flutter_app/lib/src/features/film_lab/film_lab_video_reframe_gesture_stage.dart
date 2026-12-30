part of 'film_lab_workspace_preview.dart';

/// Direct two-finger pinch-to-zoom (`1.0×..2.0×`), single-finger drag-to-pan
/// (when zoomed), double-tap reset, and unzoomed horizontal swipe-to-step-stock
/// stage wrapped around the Film Lab video preview canvas.
class _VideoReframeGestureStage extends StatefulWidget {
  const _VideoReframeGestureStage({
    required this.reframe,
    required this.onUpdateReframe,
    required this.onGestureActiveChanged,
    required this.onStepFilmStock,
    required this.child,
    this.onSingleTap,
    this.onResetViewerZoom,
  });

  final VideoFrameReframe reframe;
  final void Function({double? cropZoom, double? panX, double? panY})
  onUpdateReframe;
  final ValueChanged<bool> onGestureActiveChanged;
  final ValueChanged<int> onStepFilmStock;
  final VoidCallback? onSingleTap;
  final VoidCallback? onResetViewerZoom;
  final Widget child;

  @override
  State<_VideoReframeGestureStage> createState() =>
      _VideoReframeGestureStageState();
}

class _VideoReframeGestureStageState extends State<_VideoReframeGestureStage> {
  static const int _multiTouchPointerCount = 2;
  static const double _singleFingerPanMinZoom = 1.01;
  static const double _pinchScaleDeadband = 0.006;
  static const double _minPanSlackPx = 1.0;
  static const double _unzoomedSwipeVelocityThreshold = 260.0;
  static const double _unzoomedSwipeMinDistancePx = 36.0;
  static const double _wheelZoomStep = 0.10;
  static const double _wheelZoomFineStep = 0.02;

  double _startZoom = VideoFrameReframe.minZoom;
  double _liveZoom = VideoFrameReframe.minZoom;
  double _livePanX = 0.0;
  double _livePanY = 0.0;
  bool _hadMultiTouch = false;
  bool _ownsGesture = false;
  Offset _unzoomedSwipeDelta = Offset.zero;

  void _setGestureActive(bool active) {
    if (_ownsGesture == active) {
      return;
    }
    if (mounted) {
      setState(() => _ownsGesture = active);
    } else {
      _ownsGesture = active;
    }
    if (active) {
      acquireVideoReframeAlignmentGrid();
    } else {
      resetVideoReframeAlignmentGridSafely();
    }
    widget.onGestureActiveChanged(active);
  }

  void _handleWheelZoom(PointerSignalEvent event) {
    if (event is! PointerScrollEvent) {
      return;
    }
    final rawDelta = event.scrollDelta.dy != 0.0
        ? -event.scrollDelta.dy
        : event.scrollDelta.dx;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      if (!mounted || resolved is! PointerScrollEvent) {
        return;
      }
      final delta = resolved.scrollDelta.dy != 0.0
          ? -resolved.scrollDelta.dy
          : resolved.scrollDelta.dx;
      if (delta == 0.0) {
        return;
      }
      final cur = widget.reframe.sanitized;
      final step = HardwareKeyboard.instance.isShiftPressed
          ? _wheelZoomFineStep
          : _wheelZoomStep;
      final nextZoom = (cur.cropZoom + (delta > 0.0 ? step : -step)).clamp(
        VideoFrameReframe.minZoom,
        VideoFrameReframe.maxZoom,
      );
      if ((nextZoom - cur.cropZoom).abs() <
          LayoutConstants.microFloatComparisonEpsilon) {
        return;
      }
      if (nextZoom <= _singleFingerPanMinZoom) {
        widget.onUpdateReframe(
          cropZoom: VideoFrameReframe.minZoom,
          panX: 0.0,
          panY: 0.0,
        );
      } else {
        widget.onUpdateReframe(
          cropZoom: nextZoom,
          panX: cur.panX,
          panY: cur.panY,
        );
      }
    });
  }

  @override
  void dispose() {
    if (_ownsGesture) {
      _ownsGesture = false;
      resetVideoReframeAlignmentGridSafely();
      widget.onGestureActiveChanged(false);
    }
    super.dispose();
  }

  void _handleScaleStart(ScaleStartDetails details) {
    final cur = widget.reframe.sanitized;
    _startZoom = cur.cropZoom;
    _liveZoom = cur.cropZoom;
    _livePanX = cur.panX;
    _livePanY = cur.panY;
    _hadMultiTouch = details.pointerCount >= _multiTouchPointerCount;
    _unzoomedSwipeDelta = Offset.zero;
    if (_hadMultiTouch) {
      _setGestureActive(true);
    }
  }

  void _handleScaleUpdate(
    ScaleUpdateDetails details,
    double boxW,
    double boxH,
  ) {
    final isPinch =
        details.pointerCount >= _multiTouchPointerCount ||
        (details.scale - 1.0).abs() > _pinchScaleDeadband;
    if (isPinch) {
      _hadMultiTouch = true;
      _setGestureActive(true);
      final nextZoom = (_startZoom * details.scale).clamp(
        VideoFrameReframe.minZoom,
        VideoFrameReframe.maxZoom,
      );
      final slackX = 0.5 * boxW * (nextZoom - 1.0);
      final slackY = 0.5 * boxH * (nextZoom - 1.0);
      final nextPanX = slackX > _minPanSlackPx
          ? (_livePanX - details.focalPointDelta.dx / slackX).clamp(
              -VideoFrameReframe.maxPan,
              VideoFrameReframe.maxPan,
            )
          : 0.0;
      final nextPanY = slackY > _minPanSlackPx
          ? (_livePanY - details.focalPointDelta.dy / slackY).clamp(
              -VideoFrameReframe.maxPan,
              VideoFrameReframe.maxPan,
            )
          : 0.0;
      _liveZoom = nextZoom;
      _livePanX = nextPanX;
      _livePanY = nextPanY;
      widget.onUpdateReframe(
        cropZoom: nextZoom,
        panX: nextPanX,
        panY: nextPanY,
      );
      return;
    }
    if (!_hadMultiTouch && _liveZoom > _singleFingerPanMinZoom) {
      _setGestureActive(true);
      final slackX = 0.5 * boxW * (_liveZoom - 1.0);
      final slackY = 0.5 * boxH * (_liveZoom - 1.0);
      final nextPanX = slackX > _minPanSlackPx
          ? (_livePanX - details.focalPointDelta.dx / slackX).clamp(
              -VideoFrameReframe.maxPan,
              VideoFrameReframe.maxPan,
            )
          : _livePanX;
      final nextPanY = slackY > _minPanSlackPx
          ? (_livePanY - details.focalPointDelta.dy / slackY).clamp(
              -VideoFrameReframe.maxPan,
              VideoFrameReframe.maxPan,
            )
          : _livePanY;
      _livePanX = nextPanX;
      _livePanY = nextPanY;
      widget.onUpdateReframe(panX: nextPanX, panY: nextPanY);
      return;
    }
    _unzoomedSwipeDelta += details.focalPointDelta;
  }

  void _handleScaleEnd(ScaleEndDetails details) {
    final wasActive = _ownsGesture;
    _setGestureActive(false);
    if (wasActive || _hadMultiTouch || _startZoom > _singleFingerPanMinZoom) {
      return;
    }
    final dx = _unzoomedSwipeDelta.dx;
    final dy = _unzoomedSwipeDelta.dy;
    final vx = details.velocity.pixelsPerSecond.dx;
    if (dx.abs() >= _unzoomedSwipeMinDistancePx &&
        dx.abs() > dy.abs() &&
        vx.abs() >= _unzoomedSwipeVelocityThreshold) {
      widget.onStepFilmStock(dx < 0.0 ? 1 : -1);
    }
  }

  void _handleDoubleTapReset() {
    unawaited(FilmicHapticService.instance.triggerDetent());
    widget.onUpdateReframe(
      cropZoom: VideoFrameReframe.minZoom,
      panX: 0.0,
      panY: 0.0,
    );
    final resetViewer = widget.onResetViewerZoom;
    if (resetViewer != null) {
      resetViewer();
      scheduleMicrotask(resetViewer);
    }
  }

  @override
  Widget build(BuildContext context) {
    final clean = widget.reframe.sanitized;
    final isZoomed = clean.cropZoom > _singleFingerPanMinZoom;
    final cursor = isZoomed
        ? (_ownsGesture ? SystemMouseCursors.grabbing : SystemMouseCursors.grab)
        : MouseCursor.defer;
    return LayoutBuilder(
      builder: (context, constraints) {
        final boxW = constraints.maxWidth.clamp(1.0, double.infinity);
        final boxH = constraints.maxHeight.clamp(1.0, double.infinity);
        return MouseRegion(
          cursor: cursor,
          child: Listener(
            onPointerSignal: _handleWheelZoom,
            child: GestureDetector(
              key: FilmicFilmLabKeys.videoReframeGestureStage,
              behavior: HitTestBehavior.translucent,
              onTap: widget.onSingleTap,
              onDoubleTap: isZoomed ? _handleDoubleTapReset : null,
              onScaleStart: _handleScaleStart,
              onScaleUpdate: (details) =>
                  _handleScaleUpdate(details, boxW, boxH),
              onScaleEnd: _handleScaleEnd,
              child: widget.child,
            ),
          ),
        );
      },
    );
  }
}

/// Unobtrusive icon-only active Photo Frame badge overlaid on the Film Lab preview
/// so photographers grading in Film Lab see when a border preset is active.
class _FilmLabActiveFrameBadge extends StatelessWidget {
  const _FilmLabActiveFrameBadge({
    required this.preset,
    required this.onCyclePreset,
    required this.onDisableFrame,
  });

  final PhotoFramePreset preset;
  final VoidCallback onCyclePreset;
  final VoidCallback onDisableFrame;

  @override
  Widget build(BuildContext context) {
    final semanticsLabel =
        '${StringConstants.proToolPhotoFramePrefix}${preset.label}';
    return Semantics(
      button: true,
      label: semanticsLabel,
      child: Tooltip(
        message: StringConstants.photoFrameBadgeTooltip,
        excludeFromSemantics: true,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: FilmicFilmLabKeys.filmLabActiveFrameBadge,
            customBorder: const CircleBorder(),
            onTap: onCyclePreset,
            onLongPress: onDisableFrame,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                widthFactor: LayoutConstants.unscaledCropFactor,
                heightFactor: LayoutConstants.unscaledCropFactor,
                child: Container(
                  width: LayoutConstants.toolsButtonSize,
                  height: LayoutConstants.toolsButtonSize,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: FilmicColors.obsidianChassis.withValues(
                      alpha: LayoutConstants.frostedOverlayRailAlpha,
                    ),
                  ),
                  child: PhotoFramePresetVectorIcon(
                    preset: preset,
                    size: LayoutConstants.space14,
                    isActive: true,
                    color: FilmicColors.brassDialAccent,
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
