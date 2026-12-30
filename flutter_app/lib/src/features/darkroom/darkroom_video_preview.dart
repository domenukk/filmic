import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:video_player/video_player.dart';

import '../../app.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart'
    show FramingViewMode, ViewfinderGridMode, WorkspaceTab;
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import '../viewfinder/viewfinder_canvas.dart';
import 'darkroom_interactive_viewer_math.dart';
import 'darkroom_video_controller_io.dart'
    if (dart.library.js_interop) 'darkroom_video_controller_web.dart'
    as video_platform;
import 'darkroom_video_transport_widgets.dart';

export 'darkroom_video_transport_widgets.dart'
    show DarkroomVideoDevelopingBadge, DarkroomVideoTransportBridge;

/// Inherited scope coordinating [DarkroomVideoPreview]'s center play badge,
/// top developing progress banner, and floating transport bar with Darkroom
/// layouts so overlays never duplicate or collide with embedded dock chrome.
class DarkroomVideoOverlayScope extends InheritedWidget {
  const DarkroomVideoOverlayScope({
    super.key,
    required this.suppressCenterPlayOverlay,
    this.suppressTopDevelopingBadge = false,
    required super.child,
  });

  final bool suppressCenterPlayOverlay;
  final bool suppressTopDevelopingBadge;

  static bool isCenterPlaySuppressedOf(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<DarkroomVideoOverlayScope>()
          ?.suppressCenterPlayOverlay ??
      false;

  static bool isTopDevelopingBadgeSuppressedOf(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<DarkroomVideoOverlayScope>()
          ?.suppressTopDevelopingBadge ??
      false;

  @override
  bool updateShouldNotify(DarkroomVideoOverlayScope oldWidget) =>
      suppressCenterPlayOverlay != oldWidget.suppressCenterPlayOverlay ||
      suppressTopDevelopingBadge != oldWidget.suppressTopDevelopingBadge;
}

/// Full-bleed Darkroom video viewer for a selected [VideoRollItem].
///
/// - Renders edge-to-edge across the entire viewport with zero cropped-out bars.
/// - Single-tapping anywhere on the video toggles immersive full-screen mode
///   ([isChromeHidden]), hiding all overlays including the transport scrubber.
/// - Tapping the center play badge, the floating transport play/pause button,
///   or pressing `Space` toggles playback without forcing UI to stay visible.
class DarkroomVideoPreview extends StatefulWidget {
  const DarkroomVideoPreview({
    super.key,
    required this.clip,
    required this.controller,
    this.isChromeHidden = false,
    this.suppressCenterPlayOverlay = false,
    this.splitCompareEnabled = false,
    this.splitCompareRatio = 0.5,
    this.holdingOriginalCompare = false,
    this.ungradedLogPreviewBytes,
    this.onUpdateSplitRatio,
    this.bottomOverlayClearance = 0.0,
    this.rightOverlayClearance = 0.0,
    this.transportBridge,
    this.onSwipeUpInfo,
    this.onSwipeDownDismiss,
    this.onSingleTapBackground,
  });

  static const Key posterKey = FilmicDarkroomKeys.darkroomVideoPosterPreview;
  static const Key inlineViewportKey =
      FilmicDarkroomKeys.videoClipInlinePlayerViewport;
  static const Key nativePlayerKey =
      FilmicDarkroomKeys.darkroomVideoNativePlayer;
  static const Key centerPlayKey =
      FilmicDarkroomKeys.darkroomVideoCenterPlayButton;
  static const Key transportPlayKey =
      FilmicDarkroomKeys.darkroomVideoTransportPlay;
  static const Key transportMuteKey =
      FilmicDarkroomKeys.darkroomVideoTransportMute;
  static const Key transportProgressKey =
      FilmicDarkroomKeys.darkroomVideoTransportProgress;

  /// Whether [clip] may be handed to the platform video player.
  ///
  /// An undeveloped 10-bit Log negative (HEVC Main10 / `P010`) is never played
  /// raw on the external-texture surface; until the graded positive exists the
  /// viewer displays the decoded Log poster / preview frames.
  @visibleForTesting
  static bool usesNativePlayback(VideoRollItem clip) =>
      !clip.is10BitLog || clip.developedVideoPath != null;

  /// Resolves the live playback rate to apply to the Darkroom preview player.
  ///
  /// When [clip] is still playing its unbaked source negative (`isDeveloping`
  /// or `developedVideoPath == null`), previews [VideoRollItem.playbackSpeed]
  /// (`0.25×..4.0×`) live; once the developed clip has baked the new speed in,
  /// plays at `1.0×` to avoid double-scaling slow-mo or fast-motion clips.
  @visibleForTesting
  static double resolveEffectivePreviewPlaybackSpeed(VideoRollItem clip) =>
      (clip.isDeveloping || clip.developedVideoPath == null)
      ? VideoPlaybackSpeedPreset.sanitize(clip.playbackSpeed)
      : VideoPlaybackSpeedPreset.defaultSpeed;

  final VideoRollItem clip;
  final FilmicStudioController controller;
  final bool isChromeHidden;
  final bool suppressCenterPlayOverlay;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final bool holdingOriginalCompare;
  final Uint8List? ungradedLogPreviewBytes;
  final ValueChanged<double>? onUpdateSplitRatio;
  final double bottomOverlayClearance;
  final double rightOverlayClearance;
  final DarkroomVideoTransportBridge? transportBridge;
  final VoidCallback? onSwipeUpInfo;
  final VoidCallback? onSwipeDownDismiss;
  final VoidCallback? onSingleTapBackground;

  @override
  State<DarkroomVideoPreview> createState() => _DarkroomVideoPreviewState();
}

class _DarkroomVideoPreviewState extends State<DarkroomVideoPreview>
    with SingleTickerProviderStateMixin {
  static const int _minPlaybackDurationMs = 1000;
  static const int _maxPlaybackDurationMs = 30000;
  static const int _fallbackPlaybackSeconds = 3;
  static const Duration _eofTolerance = Duration(milliseconds: 120);

  late final AnimationController _flipBookController;
  late final AppLifecycleListener _lifecycleListener;
  late Listenable _playbackListenable;
  VideoPlayerController? _nativeController;
  bool _videoReady = false;
  bool _longPressCompareActive = false;
  bool _seekInFlight = false;
  Duration? _pendingSeekTarget;
  double? _activeScrubFraction;
  double _lastHapticKeyframeFraction = -1.0;
  static const double _keyframeHapticEpsilon = 0.015;
  static const int _transportProgressQuantizationSteps = 500;
  Object? _lastTransportSignature;
  final RollBoundarySwipeTracker _gallerySwipeTracker =
      RollBoundarySwipeTracker();

  void _beginLongPressOriginalCompare() {
    _longPressCompareActive = true;
    widget.controller.setHoldingOriginalCompare(true);
  }

  void _endLongPressOriginalCompare() {
    if (!_longPressCompareActive) {
      return;
    }
    _longPressCompareActive = false;
    widget.controller.setHoldingOriginalCompare(false);
  }

  bool get _showsOriginalCompare =>
      (widget.splitCompareEnabled || widget.holdingOriginalCompare) &&
      widget.clip.posterBmpBytes.isNotEmpty &&
      (widget.ungradedLogPreviewBytes?.isNotEmpty ?? false);

  @override
  void initState() {
    super.initState();
    _flipBookController = AnimationController(
      vsync: this,
      duration: _computeFlipBookDuration(widget.clip),
    )..addListener(_notifyExternalTransport);
    _playbackListenable = _flipBookController;
    _attachExternalTransportBridge();
    _lifecycleListener = AppLifecycleListener(
      onInactive: _pauseNativePlayerForLifecycle,
      onHide: _pauseNativePlayerForLifecycle,
      onPause: _pauseNativePlayerForLifecycle,
    );
    HardwareKeyboard.instance.addHandler(_handleHardwareKey);
    _syncFlipBookState();
    unawaited(_openNativePlayer());
  }

  void _notifyExternalTransport({bool force = false}) {
    final bridge = widget.transportBridge;
    if (bridge == null) {
      return;
    }
    final video = _nativeController;
    if (!force &&
        _activeScrubFraction == null &&
        _videoReady &&
        video != null) {
      final v = video.value;
      final totalMs = v.duration.inMilliseconds;
      final bucket = totalMs > 0
          ? ((v.position.inMilliseconds *
                        _transportProgressQuantizationSteps) ~/
                    totalMs)
                .clamp(0, _transportProgressQuantizationSteps)
          : 0;
      final sig = (
        widget.clip.id,
        _transportIconForValue(v),
        v.volume <= 0.0,
        v.position.inSeconds,
        totalMs,
        bucket,
        _showsOriginalCompare,
      );
      if (sig == _lastTransportSignature) {
        return;
      }
      _lastTransportSignature = sig;
    } else {
      _lastTransportSignature = null;
    }
    bridge.notifyPlaybackChanged();
  }

  void _attachExternalTransportBridge() {
    final bridge = widget.transportBridge;
    if (bridge == null) {
      return;
    }
    bridge.attachSource(this, _buildExternalEmbeddedTransportRow);
  }

  Widget? _buildExternalEmbeddedTransportRow() {
    if (!mounted) {
      return null;
    }
    final clip = widget.clip;
    final video = _nativeController;
    final nativeReady = _videoReady && video != null;
    final showTransport =
        !_showsOriginalCompare && (nativeReady || !clip.isLogOnly);
    if (!showTransport) {
      return null;
    }
    return nativeReady
        ? _buildNativeTransportCapsule(video, embeddedInSheet: true)
        : _buildFlipBookTransportCapsule(clip, embeddedInSheet: true);
  }

  void _rebuildPlaybackListenable() {
    final video = _nativeController;
    _playbackListenable = video != null
        ? Listenable.merge(<Listenable>[_flipBookController, video])
        : _flipBookController;
  }

  @override
  void didUpdateWidget(covariant DarkroomVideoPreview oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.transportBridge, widget.transportBridge)) {
      oldWidget.transportBridge?.detachSource(this);
      _attachExternalTransportBridge();
    } else if (widget.transportBridge != null) {
      _attachExternalTransportBridge();
    }
    if (oldWidget.clip.id != widget.clip.id) {
      _gallerySwipeTracker.resetAccumulators();
    }
    final oldPreviewSpeed =
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(
          oldWidget.clip,
        );
    final nextPreviewSpeed =
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(widget.clip);
    if (oldWidget.clip.id != widget.clip.id ||
        oldWidget.clip.duration != widget.clip.duration ||
        oldWidget.clip.recordedFrameBmps.length !=
            widget.clip.recordedFrameBmps.length ||
        oldPreviewSpeed != nextPreviewSpeed) {
      _flipBookController.duration = _computeFlipBookDuration(widget.clip);
    }
    if (oldPreviewSpeed != nextPreviewSpeed &&
        _videoReady &&
        _nativeController != null) {
      unawaited(
        _applyPreviewPlaybackSpeed(_nativeController!, nextPreviewSpeed),
      );
    }
    if (oldWidget.clip.isPlayingInline != widget.clip.isPlayingInline ||
        oldWidget.clip.id != widget.clip.id) {
      _syncFlipBookState();
    }
    final oldUsesNative = DarkroomVideoPreview.usesNativePlayback(
      oldWidget.clip,
    );
    final nextUsesNative = DarkroomVideoPreview.usesNativePlayback(widget.clip);
    if (oldWidget.clip.playbackPath != widget.clip.playbackPath ||
        oldUsesNative != nextUsesNative) {
      final prev = _nativeController;
      final resume =
          prev != null && _videoReady && _isActivelyPlaying(prev.value);
      unawaited(_openNativePlayer(autoPlay: resume));
    }
    if (widget.transportBridge != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _notifyExternalTransport(force: true);
        }
      });
    }
  }

  void _pauseNativePlayerForLifecycle() {
    final video = _nativeController;
    if (video != null && _videoReady && video.value.isPlaying) {
      unawaited(video.pause());
    }
  }

  @override
  void dispose() {
    _lifecycleListener.dispose();
    widget.transportBridge?.detachSource(this);
    HardwareKeyboard.instance.removeHandler(_handleHardwareKey);
    _flipBookController
      ..removeListener(_notifyExternalTransport)
      ..dispose();
    _releaseNativePlayer();
    super.dispose();
  }

  bool _handleHardwareKey(KeyEvent event) {
    if (!mounted ||
        FilmicCameraApp.isTextInputActive() ||
        !(ModalRoute.of(context)?.isCurrent ?? true)) {
      return false;
    }
    if (event is KeyDownEvent &&
        event.logicalKey == LogicalKeyboardKey.space &&
        !HardwareKeyboard.instance.isControlPressed &&
        !HardwareKeyboard.instance.isAltPressed &&
        !HardwareKeyboard.instance.isMetaPressed) {
      _togglePlayPause();
      return true;
    }
    return false;
  }

  Future<void> _openNativePlayer({bool autoPlay = false}) async {
    _releaseNativePlayer();
    if (!DarkroomVideoPreview.usesNativePlayback(widget.clip)) {
      _syncFlipBookState();
      return;
    }
    final path = widget.clip.playbackPath;
    final video = video_platform.createPlatformVideoPlayerController(path);
    if (video == null) {
      return;
    }
    _nativeController = video;
    video.addListener(_notifyExternalTransport);
    _rebuildPlaybackListenable();
    try {
      await video.initialize();
      await video.setVolume(1.0);
      await _applyPreviewPlaybackSpeed(
        video,
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(widget.clip),
      );
      if (autoPlay && mounted && identical(_nativeController, video)) {
        await video.play();
      }
    } on Object catch (err) {
      debugPrint(
        'DarkroomVideoPreview: native playback unavailable for $path, using preview frames: $err',
      );
      if (identical(_nativeController, video)) {
        _nativeController = null;
        _rebuildPlaybackListenable();
      }
      video.removeListener(_notifyExternalTransport);
      unawaited(video.dispose());
      return;
    }
    if (!mounted || !identical(_nativeController, video)) {
      video.removeListener(_notifyExternalTransport);
      unawaited(video.dispose());
      return;
    }
    _flipBookController.stop();
    setState(() => _videoReady = true);
    _notifyExternalTransport();
  }

  void _releaseNativePlayer() {
    final video = _nativeController;
    _nativeController = null;
    _videoReady = false;
    _seekInFlight = false;
    _pendingSeekTarget = null;
    _activeScrubFraction = null;
    _lastHapticKeyframeFraction = -1.0;
    _rebuildPlaybackListenable();
    if (video != null) {
      video.removeListener(_notifyExternalTransport);
      unawaited(video.dispose());
    }
  }

  void _togglePlayPause() {
    if (widget.splitCompareEnabled) {
      widget.controller.toggleSplitCompare();
    }
    final video = _nativeController;
    if (video == null || !_videoReady) {
      widget.controller.toggleVideoClipInlinePlayback(widget.clip.id);
      return;
    }
    unawaited(() async {
      final value = video.value;
      if (_isActivelyPlaying(value)) {
        await video.pause();
        return;
      }
      if (_isAtEnd(value)) {
        if (value.isPlaying) {
          await video.pause();
        }
        await video.seekTo(Duration.zero);
      }
      await video.play();
    }());
  }

  void _toggleMute() {
    final video = _nativeController;
    if (video != null && _videoReady) {
      unawaited(video.setVolume(video.value.volume > 0.0 ? 0.0 : 1.0));
    }
  }

  static bool _isAtEnd(VideoPlayerValue value) =>
      value.isCompleted ||
      (value.duration > Duration.zero &&
          value.position + _eofTolerance >= value.duration);

  static bool _isActivelyPlaying(VideoPlayerValue value) =>
      value.isPlaying && !_isAtEnd(value);

  static VideoTransportIconKind _transportIconForValue(VideoPlayerValue v) =>
      _isActivelyPlaying(v)
      ? VideoTransportIconKind.pause
      : (_isAtEnd(v)
            ? VideoTransportIconKind.replay
            : VideoTransportIconKind.play);

  void _handleGalleryPanStart(DragStartDetails _) {
    _gallerySwipeTracker.resetAccumulators();
  }

  void _handleGalleryPanUpdate(DragUpdateDetails details) {
    _gallerySwipeTracker
      ..dragAccumulatedDx += details.delta.dx
      ..dragAccumulatedDy += details.delta.dy;
  }

  void _handleGalleryPanCancel() {
    _gallerySwipeTracker.resetAccumulators();
  }

  void _handleGalleryPanEnd(DragEndDetails details) {
    final outcome = _gallerySwipeTracker.classifyUnzoomedSwipeEnd(
      details.velocity.pixelsPerSecond,
      false,
      canSwipeUp: widget.onSwipeUpInfo != null,
    );
    _gallerySwipeTracker.resetAccumulators();
    switch (outcome) {
      case DarkroomUnzoomedSwipeOutcome.turnNext:
        widget.controller.selectNextRollItem();
      case DarkroomUnzoomedSwipeOutcome.turnPrevious:
        widget.controller.selectPreviousRollItem();
      case DarkroomUnzoomedSwipeOutcome.openInfoUp:
        if (widget.onSwipeUpInfo != null) {
          unawaited(FilmicHapticService.instance.triggerDetent());
          widget.onSwipeUpInfo!();
        }
      case DarkroomUnzoomedSwipeOutcome.dismissDown:
        (widget.onSwipeDownDismiss ??
            () => widget.controller.selectWorkspace(WorkspaceTab.viewfinder))();
      case DarkroomUnzoomedSwipeOutcome.settleToZero:
        break;
    }
  }

  void _handleCanvasTap() {
    final onTap = widget.onSingleTapBackground;
    if (onTap != null) {
      onTap();
    } else {
      _togglePlayPause();
    }
  }

  bool _isCenterPlaySuppressed(BuildContext context) =>
      widget.suppressCenterPlayOverlay ||
      DarkroomVideoOverlayScope.isCenterPlaySuppressedOf(context);

  Widget _buildCenterPlayButton(
    BuildContext context,
    VideoTransportIconKind kind,
  ) => DarkroomVideoCenterPlayOverlay(
    hidden: widget.isChromeHidden || _isCenterPlaySuppressed(context),
    iconKind: kind,
    onPressed: _togglePlayPause,
  );

  Widget _buildNativeViewport(
    BuildContext context,
    VideoPlayerController video,
    Widget cachedVideoPlayer,
  ) {
    final value = video.value;
    final activelyPlaying = _isActivelyPlaying(value);
    final aspect = value.aspectRatio > 0 ? value.aspectRatio : 1.0;
    return GestureDetector(
      key: DarkroomVideoPreview.nativePlayerKey,
      behavior: HitTestBehavior.opaque,
      onTap: _handleCanvasTap,
      onLongPressStart: widget.clip.is10BitLog
          ? (_) => _beginLongPressOriginalCompare()
          : null,
      onLongPressEnd: widget.clip.is10BitLog
          ? (_) => _endLongPressOriginalCompare()
          : null,
      onLongPressCancel: widget.clip.is10BitLog
          ? _endLongPressOriginalCompare
          : null,
      onPanStart: _handleGalleryPanStart,
      onPanUpdate: _handleGalleryPanUpdate,
      onPanCancel: _handleGalleryPanCancel,
      onPanEnd: _handleGalleryPanEnd,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Center(
            child: AspectRatio(aspectRatio: aspect, child: cachedVideoPlayer),
          ),
          if (!activelyPlaying &&
              widget.clip.isDeveloping &&
              widget.clip.developedVideoPath == null &&
              widget.clip.posterBmpBytes.isNotEmpty)
            ColoredBox(
              color: FilmicColors.obsidianChassis,
              child: Image.memory(
                widget.clip.posterBmpBytes,
                fit: BoxFit.contain,
                gaplessPlayback: true,
              ),
            ),
          if (!activelyPlaying)
            _buildCenterPlayButton(context, _transportIconForValue(value)),
        ],
      ),
    );
  }

  Widget _buildOriginalCompareOverlay(VideoRollItem clip) {
    final ungraded = widget.ungradedLogPreviewBytes ?? clip.posterBmpBytes;
    final passPointersToBaseGesture =
        widget.holdingOriginalCompare && !widget.splitCompareEnabled;
    final canvas = ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: ViewfinderCanvas(
        gradedBmpBytes: clip.posterBmpBytes,
        ungradedBmpBytes: ungraded,
        gridMode: ViewfinderGridMode.none,
        framingViewMode: FramingViewMode.cropView,
        cropFactor: LayoutConstants.unscaledCropFactor,
        frameWidth: clip.width,
        frameHeight: clip.height,
        splitCompareEnabled: widget.splitCompareEnabled,
        splitCompareRatio: widget.splitCompareRatio,
        holdingOriginalCompare: widget.holdingOriginalCompare,
        beforeCompareLabel: StringConstants.splitCompareOriginalLogBadge,
        interactiveSplitDrag: true,
        falseColorEnabled: false,
        focusDistanceM: 1.0,
        focusSharpnessScore: 0.0,
        stockCode: clip.stockId.name.toUpperCase(),
        stockName: clip.recipeSnapshot.name,
        framingAspectRatio: clip.recipeSnapshot.typedFramingMask,
        desqueezeFactor: clip.recipeSnapshot.typedDesqueezeRatio,
        pinFrameToTop: false,
        centerFrame: true,
        onUpdateSplitRatio:
            widget.onUpdateSplitRatio ?? widget.controller.setSplitCompareRatio,
      ),
    );
    if (passPointersToBaseGesture) {
      return IgnorePointer(child: canvas);
    }
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: _handleCanvasTap,
      child: canvas,
    );
  }

  List<double> _keyframeFractions(VideoRollItem clip) => <double>[
    for (final kf in clip.gradeKeyframes) kf.clampedFraction,
  ];

  /// True when the played file has NOT yet baked in [VideoRollItem.hasTrim],
  /// so `[ ]` preview cut markers should be displayed on the transport track.
  static bool _shouldShowUnbakedTrimMarkers(VideoRollItem clip) =>
      clip.hasTrim && (clip.isDeveloping || clip.developedVideoPath == null);

  void _seekNativeCoalesced(VideoPlayerController video, double fraction) {
    final totalMs = video.value.duration.inMilliseconds;
    if (totalMs <= 0) {
      return;
    }
    final clamped = fraction.clamp(0.0, 1.0);
    _activeScrubFraction = clamped;
    for (final kf in widget.clip.gradeKeyframes) {
      final pos = kf.clampedFraction;
      if ((clamped - pos).abs() <= _keyframeHapticEpsilon &&
          (_lastHapticKeyframeFraction - pos).abs() > _keyframeHapticEpsilon) {
        _lastHapticKeyframeFraction = pos;
        unawaited(FilmicHapticService.instance.triggerDetent());
        break;
      }
    }
    _pendingSeekTarget = Duration(milliseconds: (clamped * totalMs).round());
    _notifyExternalTransport();
    if (_seekInFlight) {
      return;
    }
    unawaited(_drainNativeSeeks(video));
  }

  Future<void> _drainNativeSeeks(VideoPlayerController video) async {
    _seekInFlight = true;
    try {
      while (mounted &&
          identical(_nativeController, video) &&
          _pendingSeekTarget != null) {
        final target = _pendingSeekTarget!;
        _pendingSeekTarget = null;
        await video.seekTo(target);
      }
    } on Object catch (err) {
      debugPrint('DarkroomVideoPreview: coalesced seek skipped: $err');
    } finally {
      _seekInFlight = false;
      if (mounted) {
        _notifyExternalTransport();
      }
    }
  }

  void _endNativeScrub() {
    if (_activeScrubFraction == null) {
      return;
    }
    _activeScrubFraction = null;
    _lastHapticKeyframeFraction = -1.0;
    _notifyExternalTransport();
  }

  Widget _buildNativeTransportCapsule(
    VideoPlayerController video, {
    bool embeddedInSheet = false,
  }) {
    final value = video.value;
    final activelyPlaying = _isActivelyPlaying(value);
    final totalMs = value.duration.inMilliseconds;
    final scrubFrac = _activeScrubFraction;
    final fraction =
        scrubFrac ??
        (totalMs > 0
            ? (value.position.inMilliseconds / totalMs).clamp(0.0, 1.0)
            : 0.0);
    final displayPosition = scrubFrac != null && totalMs > 0
        ? Duration(milliseconds: (scrubFrac * totalMs).round())
        : value.position;
    final showTrim = _shouldShowUnbakedTrimMarkers(widget.clip);
    return DarkroomVideoTransportCapsule(
      playTooltip: activelyPlaying
          ? FilmicDarkroomStrings.videoTransportPauseTooltip
          : (_isAtEnd(value)
                ? FilmicDarkroomStrings.videoTransportReplayTooltip
                : FilmicDarkroomStrings.videoTransportPlayTooltip),
      playIconKind: _transportIconForValue(value),
      onTogglePlayPause: _togglePlayPause,
      elapsedLabel: scrubFrac != null
          ? formatDarkroomVideoTimecodePrecise(displayPosition)
          : formatDarkroomVideoTimecode(displayPosition),
      durationLabel: formatDarkroomVideoTimecode(value.duration),
      progressFraction: fraction,
      keyframeFractions: _keyframeFractions(widget.clip),
      trimStartFraction: showTrim ? widget.clip.trimStartFraction : 0.0,
      trimEndFraction: showTrim ? widget.clip.trimEndFraction : 1.0,
      embeddedInSheet: embeddedInSheet,
      onScrubFraction: totalMs > 0
          ? (f) => _seekNativeCoalesced(video, f)
          : null,
      onScrubEnd: _endNativeScrub,
      isMuted: value.volume <= 0.0,
      onToggleMute: _toggleMute,
    );
  }

  Widget _buildFlipBookTransportCapsule(
    VideoRollItem clip, {
    bool embeddedInSheet = false,
  }) {
    final totalDuration = _computeFlipBookDuration(clip);
    final elapsed = clip.isPlayingInline
        ? Duration(
            milliseconds:
                (totalDuration.inMilliseconds * _flipBookController.value)
                    .round(),
          )
        : Duration.zero;
    final showTrim = _shouldShowUnbakedTrimMarkers(clip);
    return DarkroomVideoTransportCapsule(
      playTooltip: clip.isPlayingInline
          ? FilmicDarkroomStrings.videoTransportPauseTooltip
          : FilmicDarkroomStrings.videoTransportPlayTooltip,
      playIconKind: clip.isPlayingInline
          ? VideoTransportIconKind.pause
          : VideoTransportIconKind.play,
      onTogglePlayPause: _togglePlayPause,
      elapsedLabel: formatDarkroomVideoTimecode(elapsed),
      durationLabel: formatDarkroomVideoTimecode(clip.effectiveOutputDuration),
      progressFraction: clip.isPlayingInline ? _flipBookController.value : 0.0,
      keyframeFractions: _keyframeFractions(clip),
      trimStartFraction: showTrim ? clip.trimStartFraction : 0.0,
      trimEndFraction: showTrim ? clip.trimEndFraction : 1.0,
      embeddedInSheet: embeddedInSheet,
    );
  }

  Future<void> _applyPreviewPlaybackSpeed(
    VideoPlayerController video,
    double speed,
  ) async {
    try {
      await video.setPlaybackSpeed(speed);
    } on Object catch (err) {
      debugPrint(
        'DarkroomVideoPreview: setPlaybackSpeed($speed) skipped: $err',
      );
    }
  }

  static Duration _computeFlipBookDuration(VideoRollItem clip) {
    final base =
        (clip.duration.inMilliseconds >= _minPlaybackDurationMs &&
            clip.duration.inMilliseconds <= _maxPlaybackDurationMs)
        ? clip.duration
        : const Duration(seconds: _fallbackPlaybackSeconds);
    final speed = DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(
      clip,
    );
    final scaledMs = (base.inMilliseconds / speed).round().clamp(
      _minPlaybackDurationMs ~/ 4,
      _maxPlaybackDurationMs * 4,
    );
    return Duration(milliseconds: scaledMs);
  }

  void _syncFlipBookState() {
    if (widget.clip.isPlayingInline && !_videoReady) {
      if (!_flipBookController.isAnimating) {
        unawaited(_flipBookController.repeat());
      }
      return;
    }
    _flipBookController
      ..stop()
      ..value = 0.0;
  }

  Widget _buildFlipBook(BuildContext context, VideoRollItem clip) {
    final frames = clip.recordedFrameBmps;
    final activeFrameIndex = clip.isPlayingInline && frames.isNotEmpty
        ? (_flipBookController.value * frames.length).floor().clamp(
            0,
            frames.length - 1,
          )
        : 0;
    final activeFrameBytes = clip.isPlayingInline && frames.isNotEmpty
        ? frames[activeFrameIndex]
        : clip.posterBmpBytes;
    final showCenterPlay = !clip.isPlayingInline && !clip.isLogOnly;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: _handleCanvasTap,
      onLongPressStart: clip.is10BitLog
          ? (_) => _beginLongPressOriginalCompare()
          : null,
      onLongPressEnd: clip.is10BitLog
          ? (_) => _endLongPressOriginalCompare()
          : null,
      onLongPressCancel: clip.is10BitLog ? _endLongPressOriginalCompare : null,
      onPanStart: _handleGalleryPanStart,
      onPanUpdate: _handleGalleryPanUpdate,
      onPanCancel: _handleGalleryPanCancel,
      onPanEnd: _handleGalleryPanEnd,
      child: Stack(
        key: DarkroomVideoPreview.posterKey,
        fit: StackFit.expand,
        children: <Widget>[
          if (activeFrameBytes.isNotEmpty)
            Image.memory(
              activeFrameBytes,
              key: clip.isPlayingInline
                  ? DarkroomVideoPreview.inlineViewportKey
                  : null,
              fit: BoxFit.contain,
              gaplessPlayback: true,
            ),
          if (showCenterPlay)
            _buildCenterPlayButton(context, VideoTransportIconKind.play),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final clip = widget.clip;
    final video = _nativeController;
    final nativeReady = _videoReady && video != null;
    final suppressOverlays = _isCenterPlaySuppressed(context);
    final showTransport =
        !_showsOriginalCompare && (nativeReady || !clip.isLogOnly);

    return ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          AnimatedBuilder(
            animation: _playbackListenable,
            child: nativeReady ? VideoPlayer(video) : null,
            builder: (context, cachedVideoPlayer) => nativeReady
                ? _buildNativeViewport(context, video, cachedVideoPlayer!)
                : _buildFlipBook(context, clip),
          ),
          if (_showsOriginalCompare) _buildOriginalCompareOverlay(clip),
          if (widget.transportBridge == null) ...<Widget>[
            if (clip.developProgress case final double progress
                when !widget.isChromeHidden)
              DarkroomVideoDevelopingBadge(progress: progress),
            if (showTransport)
              Positioned(
                left: 0.0,
                right: widget.rightOverlayClearance,
                bottom: widget.bottomOverlayClearance,
                child: FilmicAnimatedStudioChrome(
                  isHidden: widget.isChromeHidden || suppressOverlays,
                  child: AnimatedBuilder(
                    animation: _playbackListenable,
                    builder: (context, _) => nativeReady
                        ? _buildNativeTransportCapsule(video)
                        : _buildFlipBookTransportCapsule(clip),
                  ),
                ),
              ),
          ],
        ],
      ),
    );
  }
}
