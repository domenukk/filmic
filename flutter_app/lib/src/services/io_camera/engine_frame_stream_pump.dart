import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../hardware_camera_channel.dart';
import '../hardware_camera_models.dart';

/// Helper class that periodically polls the native engine for preview frames
/// when using the method channel fallback.
final class EngineFrameStreamPump {
  EngineFrameStreamPump({
    required MethodChannel channel,
    required StreamController<CapturedRgbCameraFrame> previewFramesSink,
    required Duration pollInterval,
    required CapturedRgbCameraFrame Function(Map<Object?, Object?>) decodeFrame,
    required void Function(CapturedRgbCameraFrame) onFramePolled,
    Future<CapturedRgbCameraFrame?> Function()? pollDesktopFrame,
    MethodChannel Function()? channelResolver,
    Duration Function()? pollIntervalResolver,
    void Function(Map<Object?, Object?>)? onRawFrameMapPolled,
  })  : _channel = channel,
        _channelResolver = channelResolver,
        _previewFramesSink = previewFramesSink,
        _pollInterval = pollInterval,
        _pollIntervalResolver = pollIntervalResolver,
        _decodeFrame = decodeFrame,
        _onFramePolled = onFramePolled,
        _onRawFrameMapPolled = onRawFrameMapPolled,
        _pollDesktopFrame = pollDesktopFrame;

  final MethodChannel _channel;
  final MethodChannel Function()? _channelResolver;
  final StreamController<CapturedRgbCameraFrame> _previewFramesSink;
  final Duration _pollInterval;
  final Duration Function()? _pollIntervalResolver;
  final CapturedRgbCameraFrame Function(Map<Object?, Object?>) _decodeFrame;
  final void Function(CapturedRgbCameraFrame) _onFramePolled;
  final void Function(Map<Object?, Object?>)? _onRawFrameMapPolled;
  final Future<CapturedRgbCameraFrame?> Function()? _pollDesktopFrame;

  /// Light ~11 Hz scope / AF / telemetry polling cadence while a zero-copy
  /// Vulkan `FlutterTexture` presents full-rate 30–60 FPS graded frames and
  /// live scopes, histogram, manual focus, or AF tracking are active.
  static const Duration textureScopePollInterval = Duration(milliseconds: 90);

  /// Ultra-light 1 Hz heartbeat polling cadence while a zero-copy Vulkan
  /// `FlutterTexture` presents full-rate 30–60 FPS graded frames at rest with
  /// no live scopes, histogram, manual focus, AF tracking, or bitmap overlays.
  static const Duration textureIdlePollInterval = Duration(milliseconds: 1000);
  static const Duration _pollInvokeTimeout = Duration(milliseconds: 1200);
  static const Duration _emptyPollRetryInterval = Duration(milliseconds: 6);
  static const Duration _switchFirstFrameRetryInterval =
      Duration(milliseconds: 20);
  static const int _maxSwitchFirstFrameRetries = 30;
  static const int _throttledEmptyRetryDivisor = 2;

  bool _isActive = false;
  bool _needsReschedule = false;
  int _pumpGeneration = 0;
  Completer<void>? _stopSignal;

  static const Map<String, Object?> _pollArgsDefault = <String, Object?>{
    HardwareCameraArg.preferFullRate: false,
  };
  static const Map<String, Object?> _pollArgsFullRate = <String, Object?>{
    HardwareCameraArg.preferFullRate: true,
  };

  static bool _pausedOffscreen = false;
  static Completer<void>? _offscreenResumeGate;
  static bool _preferFullRatePolling = false;
  static bool _preferScopeRatePolling = false;
  static int _switchFirstFrameRetriesRemaining = 0;
  static Completer<void>? _throttleWakeGate;
  static double _pendingGradeTimeSumMs = 0.0;
  static int _pendingGradeTimeCount = 0;

  /// Records a completed off-thread bitmap live-preview grading duration
  /// (milliseconds) so the next `pollPreviewFrame` call reports consumer grade
  /// latency to native `PreviewFrameStore` without an extra channel round-trip.
  /// Multiple completions between polls are averaged with zero heap allocations.
  static void reportCompletedLiveGradeMs(double processingTimeMs) {
    if (!_pausedOffscreen &&
        processingTimeMs.isFinite &&
        processingTimeMs > 0.0) {
      _pendingGradeTimeSumMs += processingTimeMs;
      _pendingGradeTimeCount += 1;
    }
  }

  static void _clearPendingCompletedGradeMs() {
    _pendingGradeTimeSumMs = 0.0;
    _pendingGradeTimeCount = 0;
  }

  static double? _takePendingCompletedGradeMs() {
    final count = _pendingGradeTimeCount;
    if (count <= 0) {
      return null;
    }
    final avgMs = _pendingGradeTimeSumMs / count;
    _clearPendingCompletedGradeMs();
    return avgMs;
  }

  /// When `true`, disables [textureScopePollInterval] throttling so bitmap
  /// overlays (Split Compare, Hold Original, Log Flat View, Focus Loupe,
  /// or video recording) immediately receive full-rate frames.
  static bool get preferFullRatePolling => _preferFullRatePolling;

  /// When `true`, polls at [textureScopePollInterval] (~11 Hz) instead of
  /// [textureIdlePollInterval] (1 Hz) so active scopes, histogram, manual
  /// focus, or AF tracking stay responsive without burning idle GPU/CPU.
  static bool get preferScopeRatePolling => _preferScopeRatePolling;

  /// Toggles full-rate polling vs. throttled texture polling, waking any
  /// sleeping throttled wait immediately when switching to full rate.
  static void setPreferFullRatePolling(bool fullRate) {
    if (_preferFullRatePolling == fullRate) {
      return;
    }
    _preferFullRatePolling = fullRate;
    if (fullRate) {
      wakeThrottledWait();
    }
  }

  /// Toggles active ~11 Hz scope/AF polling vs. 1 Hz idle heartbeat polling on
  /// zero-copy `FlutterTexture`, waking immediately when activated.
  static void setPreferScopeRatePolling(bool scopeRate) {
    if (_preferScopeRatePolling == scopeRate) {
      return;
    }
    _preferScopeRatePolling = scopeRate;
    if (scopeRate) {
      wakeThrottledWait();
    }
  }

  /// Wakes any sleeping throttled poll delay immediately (e.g. when entering
  /// full-rate overlay composition or updating zoom crop factor).
  static void wakeThrottledWait() {
    final wake = _throttleWakeGate;
    _throttleWakeGate = null;
    if (wake != null && !wake.isCompleted) {
      wake.complete();
    }
  }

  /// Temporarily polls at a fast `20 ms` cadence until the first frame from a
  /// freshly switched camera or rotated display lands, then drops immediately
  /// back to the active throttled cadence (preventing 500–1000 ms stale aspect
  /// and telemetry lag during zero-copy `FlutterTexture` idle polling).
  static void requestImmediateFirstFrame() {
    _switchFirstFrameRetriesRemaining = _maxSwitchFirstFrameRetries;
    wakeThrottledWait();
  }

  /// While `true` the pump sleeps on a zero-CPU [Completer] gate instead of
  /// polling, so the native side stops converting preview frames and the Dart
  /// isolate schedules zero retry timers while no screen shows the live
  /// viewfinder (e.g. Darkroom or photo editing).
  static bool get pausedOffscreen => _pausedOffscreen;

  static set pausedOffscreen(bool value) {
    setPausedOffscreen(value);
  }

  /// Pauses or resumes offscreen preview polling across all active pumps.
  ///
  /// Setting `true` parks active pumps on a [Completer] gate (0% CPU, zero
  /// periodic wakeups); setting `false` wakes parked pumps immediately.
  static void setPausedOffscreen(bool paused) {
    if (_pausedOffscreen == paused) {
      return;
    }
    _pausedOffscreen = paused;
    _clearPendingCompletedGradeMs();
    if (paused) {
      _offscreenResumeGate ??= Completer<void>();
    } else {
      final gate = _offscreenResumeGate;
      _offscreenResumeGate = null;
      if (gate != null && !gate.isCompleted) {
        gate.complete();
      }
    }
  }

  bool get isActive => _isActive;

  bool get _canDeliverFrames =>
      !_previewFramesSink.isClosed && _previewFramesSink.hasListener;

  bool _isPumpable(bool Function() isStreaming) =>
      _canDeliverFrames && isStreaming();

  /// Cancels any active pump generation so a subsequent [schedulePump] starts
  /// a fresh polling loop immediately, waking any offscreen pause wait.
  void stop() {
    _pumpGeneration += 1;
    _needsReschedule = false;
    _clearPendingCompletedGradeMs();
    final signal = _stopSignal;
    _stopSignal = null;
    if (signal != null && !signal.isCompleted) {
      signal.complete();
    }
  }

  void schedulePump({
    required bool usesNativeChannel,
    required bool Function() isStreaming,
  }) {
    final canPoll = usesNativeChannel || _pollDesktopFrame != null;
    if (!canPoll || !_isPumpable(isStreaming)) {
      return;
    }
    if (_isActive) {
      _needsReschedule = true;
      return;
    }
    _isActive = true;
    _needsReschedule = false;
    _stopSignal = null;
    final generation = ++_pumpGeneration;
    unawaited(
      _pump(
        usesNativeChannel: usesNativeChannel,
        isStreaming: isStreaming,
        generation: generation,
      ),
    );
  }

  Future<void> _waitUntilUnpausedOrStopped(int generation) async {
    while (_pausedOffscreen && generation == _pumpGeneration) {
      final resumeGate = _offscreenResumeGate ??= Completer<void>();
      final stopSignal = _stopSignal ??= Completer<void>();
      await Future.any<void>(<Future<void>>[
        resumeGate.future,
        stopSignal.future,
      ]);
    }
  }

  Future<void> _waitPollDelay(Duration delay, int generation) async {
    if (delay <= Duration.zero) {
      await Future<void>.delayed(Duration.zero);
      return;
    }
    final done = Completer<void>();
    final timer = Timer(delay, () {
      if (!done.isCompleted) {
        done.complete();
      }
    });
    final stopSignal = _stopSignal ??= Completer<void>();
    final wakeGate = delay > _emptyPollRetryInterval
        ? (_throttleWakeGate ??= Completer<void>())
        : null;
    try {
      await Future.any<void>(<Future<void>>[
        done.future,
        stopSignal.future,
        if (wakeGate != null) wakeGate.future,
      ]);
    } finally {
      timer.cancel();
      if (generation != _pumpGeneration && !done.isCompleted) {
        done.complete();
      }
    }
  }

  Future<void> _pump({
    required bool usesNativeChannel,
    required bool Function() isStreaming,
    required int generation,
  }) async {
    try {
      if (_pausedOffscreen) {
        await _waitUntilUnpausedOrStopped(generation);
        if (generation != _pumpGeneration || !_isPumpable(isStreaming)) {
          return;
        }
      }
      final pollWatch = Stopwatch()..start();
      var gotFrame = await _pollSingleFrame(
        usesNativeChannel: usesNativeChannel,
        isStreaming: isStreaming,
        generation: generation,
      );
      while (generation == _pumpGeneration && _isPumpable(isStreaming)) {
        if (_pausedOffscreen) {
          await _waitUntilUnpausedOrStopped(generation);
          if (generation != _pumpGeneration || !_isPumpable(isStreaming)) {
            break;
          }
        } else {
          final effectivePollInterval =
              _pollIntervalResolver?.call() ?? _pollInterval;
          final Duration delay;
          if (gotFrame) {
            _switchFirstFrameRetriesRemaining = 0;
            final remaining = effectivePollInterval - pollWatch.elapsed;
            delay = remaining > Duration.zero ? remaining : Duration.zero;
          } else if (_switchFirstFrameRetriesRemaining > 0) {
            _switchFirstFrameRetriesRemaining -= 1;
            delay = _switchFirstFrameRetryInterval;
          } else if (effectivePollInterval > _emptyPollRetryInterval) {
            final halfInterval = Duration(
              microseconds: effectivePollInterval.inMicroseconds ~/
                  _throttledEmptyRetryDivisor,
            );
            delay = halfInterval > _emptyPollRetryInterval
                ? halfInterval
                : _emptyPollRetryInterval;
          } else {
            delay = _emptyPollRetryInterval;
          }
          await _waitPollDelay(delay, generation);
          if (generation != _pumpGeneration || !_isPumpable(isStreaming)) {
            break;
          }
          if (_pausedOffscreen) {
            continue;
          }
        }
        pollWatch
          ..reset()
          ..start();
        gotFrame = await _pollSingleFrame(
          usesNativeChannel: usesNativeChannel,
          isStreaming: isStreaming,
          generation: generation,
        );
      }
    } finally {
      _isActive = false;
      final canPoll = usesNativeChannel || _pollDesktopFrame != null;
      final shouldRestart = (_needsReschedule ||
              (generation == _pumpGeneration &&
                  _previewFramesSink.hasListener)) &&
          canPoll &&
          _isPumpable(isStreaming);
      _needsReschedule = false;
      if (shouldRestart) {
        schedulePump(
          usesNativeChannel: usesNativeChannel,
          isStreaming: isStreaming,
        );
      }
    }
  }

  Future<bool> _pollSingleFrame({
    required bool usesNativeChannel,
    required bool Function() isStreaming,
    required int generation,
  }) async {
    if (pausedOffscreen ||
        generation != _pumpGeneration ||
        !_isPumpable(isStreaming)) {
      return false;
    }
    try {
      if (!usesNativeChannel) {
        final desktopPoller = _pollDesktopFrame;
        if (desktopPoller == null) {
          return false;
        }
        final frame = await desktopPoller();
        if (generation != _pumpGeneration || !isStreaming() || frame == null) {
          return false;
        }
        _onFramePolled(frame);
        if (_canDeliverFrames) {
          _previewFramesSink.add(frame);
        }
        return true;
      }
      final activeChannel = _channelResolver?.call() ?? _channel;
      final completedGradeMs = _takePendingCompletedGradeMs();
      final pollArgs = completedGradeMs == null
          ? (_preferFullRatePolling ? _pollArgsFullRate : _pollArgsDefault)
          : <String, Object?>{
              HardwareCameraArg.preferFullRate: _preferFullRatePolling,
              HardwareCameraKey.measuredFrameMs: completedGradeMs,
            };
      final frameMap = await activeChannel
          .invokeMethod<Object?>(
        HardwareCameraMethod.pollPreviewFrame.wire,
        pollArgs,
      )
          .timeout(
        _pollInvokeTimeout,
        onTimeout: () {
          debugPrint(
            'EngineFrameStreamPump: pollPreviewFrame timed out after ${_pollInvokeTimeout.inMilliseconds}ms',
          );
          return null;
        },
      );
      if (generation != _pumpGeneration || !isStreaming()) {
        return false;
      }
      if (frameMap is Map<Object?, Object?>) {
        _onRawFrameMapPolled?.call(frameMap);
        final frame = _decodeFrame(frameMap);
        _onFramePolled(frame);
        if (_canDeliverFrames) {
          _previewFramesSink.add(frame);
        }
        return true;
      }
    } on PlatformException catch (err, stack) {
      _emitPollError('platform', err, '${err.code}: ${err.message}', stack);
    } on HardwareCameraProtocolException catch (err, stack) {
      _emitPollError('protocol', err, err.message, stack);
    } on Object catch (err, stack) {
      _emitPollError('unexpected', err, err.toString(), stack);
    }
    return false;
  }

  void _emitPollError(
    String kind,
    Object err,
    String message,
    StackTrace stack,
  ) {
    debugPrint(
      'EngineFrameStreamPump: $kind exception polling frame: $err\n$stack',
    );
    if (_canDeliverFrames) {
      _previewFramesSink.addError(PreviewFramePollException(message), stack);
    }
  }
}
