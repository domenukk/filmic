part of 'filmic_capture_worker_io.dart';

const int _isolateWarmUpDimension = 4;
const int _rgbChannelsPerPixel = 3;

Future<bool> _moveFileAtomicallyAsync({
  required File src,
  required File dst,
}) async {
  if (!await src.exists()) {
    return false;
  }
  await dst.parent.create(recursive: true);
  try {
    if (Platform.isWindows && await dst.exists()) {
      await dst.delete();
    }
    await src.rename(dst.path);
    return true;
  } on FileSystemException {
    final copied = await _copyFileAtomicallyAsync(src: src, dst: dst);
    if (copied && await src.exists()) {
      try {
        await src.delete();
      } on FileSystemException catch (delErr) {
        debugPrint('CaptureWorkerIo: async move delete fallback: $delErr');
      }
    }
    return copied;
  }
}

Future<bool> _copyFileAtomicallyAsync({
  required File src,
  required File dst,
}) async {
  if (!await src.exists()) {
    return false;
  }
  await dst.parent.create(recursive: true);
  final temp = PersistentIsolateFilmicCaptureWorker._stageTempFile(dst);
  try {
    await src.copy(temp.path);
    if (Platform.isWindows && await dst.exists()) {
      await dst.delete();
    }
    await temp.rename(dst.path);
    return true;
  } on Object catch (err) {
    debugPrint('CaptureWorkerIo: async stage copy failed: $err');
    if (await temp.exists()) {
      try {
        await temp.delete();
      } on Object catch (cleanupErr) {
        debugPrint('CaptureWorkerIo: temp cleanup failed: $cleanupErr');
      }
    }
    rethrow;
  }
}

final class _WorkerBootstrapSpec {
  const _WorkerBootstrapSpec({
    required this.bootstrapPort,
    required this.isPreviewWorker,
  });

  final SendPort bootstrapPort;
  final bool isPreviewWorker;
}

void _warmPreviewWorkerCpuFfi(FilmicBridgeService bridge) {
  final warmUpPixels = Uint8List(
    _isolateWarmUpDimension * _isolateWarmUpDimension * _rgbChannelsPerPixel,
  );
  final warmUpRecipe = bridge.defaultRecipe();
  for (final stock in const <FilmStockId?>[null, FilmStockId.chrome64]) {
    try {
      _executeWorkerJobSync(
        bridge,
        _DevelopLiveFrameJob(
          rgbBytes: warmUpPixels,
          width: _isolateWarmUpDimension,
          height: _isolateWarmUpDimension,
          recipe: warmUpRecipe,
          stockId: stock,
          jpegQuality: AppConstants.livePreviewTextureScopeQuality,
          computeRangefinder: false,
          prevPeakSharpness: 0.0,
          prevSharpness: 0.0,
          dialDeltaM: 0.0,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        'CaptureWorkerIsolate: CPU warm-up frame skipped ($stock): $err',
      );
    }
  }
}

final class _GradeDngSessionLodPayload {
  const _GradeDngSessionLodPayload({
    required this.sessionId,
    required this.recipe,
    required this.stockId,
    required this.jpegQuality,
    required this.cropFactor,
    required this.scrubMaxLongEdge,
  });

  final BigInt sessionId;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int jpegQuality;
  final double cropFactor;
  final int scrubMaxLongEdge;
}

rust_api.DevelopedPhotoResult _executeGradeDngSessionLodSync(
  FilmicBridgeService bridge,
  _GradeDngSessionLodPayload payload,
) =>
    bridge.gradeDngPreviewSessionWithLod(
      sessionId: payload.sessionId,
      recipe: payload.recipe,
      stockId: payload.stockId,
      jpegQuality: payload.jpegQuality,
      cropFactor: payload.cropFactor,
      scrubMaxLongEdge: payload.scrubMaxLongEdge,
    );

Future<void> _captureWorkerIsolateEntryPoint(_WorkerBootstrapSpec spec) async {
  final externalLibrary = resolveNativeExternalLibrary();
  await RustLib.init(externalLibrary: externalLibrary);
  const bridge = FilmicBridgeService();
  final commandPort = ReceivePort();
  // Publish commandPort before any optional warm-up work so ensureStarted()
  // never blocks on cold Vulkan shader compilation on an empty cache.
  spec.bootstrapPort.send(commandPort.sendPort);
  if (spec.isPreviewWorker) {
    scheduleMicrotask(() => _warmPreviewWorkerCpuFfi(bridge));
  }

  await for (final Object? rawMessage in commandPort) {
    if (rawMessage is! _WorkerEnvelope) {
      continue;
    }
    try {
      final rawPayload = rawMessage.job;
      final Object result;
      if (rawPayload is _GradeDngSessionLodPayload) {
        result = _executeGradeDngSessionLodSync(bridge, rawPayload);
      } else {
        final job = _unwrapTransferredWorkerJob(rawPayload);
        result = _executeWorkerJobSync(bridge, job);
      }
      rawMessage.replyPort.send(
        _WorkerSuccess(_wrapWorkerResultForTransfer(result)),
      );
    } on Object catch (err, st) {
      rawMessage.replyPort.send(_WorkerFailure(err.toString(), st.toString()));
    }
  }
}

/// Warmup-aware timeout and transient GPU-stall watchdog policy for [_PersistentCaptureIsolateHost].
///
/// Uses [AppConstants.liveFrameColdWarmupTimeoutMs] (`30,000 ms`) until
/// [AppConstants.liveFrameWarmupFastFramesRequired] (`3`) consecutive GPU-graded
/// live preview frames complete within [AppConstants.liveFrameFastWarmupThresholdMs]
/// (`250 ms`), then switches to [AppConstants.liveFrameSteadyJobTimeoutMs] (`5,000 ms`) while
/// tolerating single transient mid-session shader-specialization stalls without
/// destroying the active Vulkan context (`S60.3` Problem C).
@visibleForTesting
final class LiveFrameIsolateWatchdogPolicy {
  int _consecutiveFastLiveFrames = 0;
  bool _isWarmedUp = false;
  int _consecutiveSteadyTimeouts = 0;

  bool get isWarmedUp => _isWarmedUp;

  int get consecutiveFastLiveFrames => _consecutiveFastLiveFrames;

  int get consecutiveSteadyTimeouts => _consecutiveSteadyTimeouts;

  Duration get currentLiveFrameTimeout => Duration(
        milliseconds: _isWarmedUp
            ? AppConstants.liveFrameSteadyJobTimeoutMs
            : AppConstants.liveFrameColdWarmupTimeoutMs,
      );

  void recordLiveFrameCompleted({
    required int elapsedMs,
    bool countTowardGpuWarmup = true,
  }) {
    _consecutiveSteadyTimeouts = 0;
    if (_isWarmedUp || !countTowardGpuWarmup) {
      return;
    }
    if (elapsedMs <= AppConstants.liveFrameFastWarmupThresholdMs) {
      _consecutiveFastLiveFrames += 1;
      if (_consecutiveFastLiveFrames >=
          AppConstants.liveFrameWarmupFastFramesRequired) {
        _isWarmedUp = true;
      }
    } else {
      _consecutiveFastLiveFrames = 0;
    }
  }

  bool shouldResetIsolateOnLiveFrameTimeout({required int inFlightHeavyJobs}) {
    if (inFlightHeavyJobs > 0) {
      return false;
    }
    if (!_isWarmedUp) {
      return true;
    }
    _consecutiveSteadyTimeouts += 1;
    return _consecutiveSteadyTimeouts >=
        AppConstants.liveFrameMaxTransientTimeoutsBeforeReset;
  }

  void reset() {
    _consecutiveFastLiveFrames = 0;
    _isWarmedUp = false;
    _consecutiveSteadyTimeouts = 0;
  }
}

final class _PendingLivePreviewSlot {
  _PendingLivePreviewSlot(this.job);

  final _WorkerJob job;
  final Completer<void> readyGate = Completer<void>();
  bool superseded = false;
}

/// Test facade exposing [_PersistentCaptureIsolateHost] bootstrap, watchdog
/// grace-window, and live-preview coalescing semantics without leaving the
/// production host constructor public.
@visibleForTesting
final class CaptureWorkerIsolateHostForTesting {
  CaptureWorkerIsolateHostForTesting({
    required String debugName,
    required Duration bootstrapTimeout,
    required Future<SendPort> Function() spawnSendPort,
    int Function()? elapsedMsOverride,
    Duration? liveFrameTimeoutOverride,
    void Function(String reason)? onResetIsolate,
  }) : _host = _PersistentCaptureIsolateHost(
          debugName: debugName,
          bootstrapTimeout: bootstrapTimeout,
          spawnSendPortOverride: spawnSendPort,
          elapsedMsOverride: elapsedMsOverride,
          liveFrameTimeoutOverride: liveFrameTimeoutOverride,
          onResetIsolate: onResetIsolate,
        );

  final _PersistentCaptureIsolateHost _host;

  Future<void> warmUp() => _host.warmUp();

  Future<SendPort> ensureStarted() => _host.ensureStarted();

  bool get isLiveWatchdogWarmedUp => _host._liveWatchdog.isWarmedUp;

  void markLiveWatchdogWarmedUp() {
    for (var i = 0; i < AppConstants.liveFrameWarmupFastFramesRequired; i++) {
      _host._liveWatchdog.recordLiveFrameCompleted(elapsedMs: 1);
    }
  }

  /// Dispatches a minimal synthetic live-frame job through the host's routing
  /// layer so tests can verify coalescable vs non-coalescable queue behavior
  /// and transient timeout grace windows against a fake isolate [SendPort].
  Future<Object> runLiveFrameProbe({
    required FilmRecipe recipe,
    required bool coalesceWithLivePreview,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
  }) =>
      _host.run<Object>(
        _DevelopLiveFrameJob(
          rgbBytes: Uint8List(0),
          width: 1,
          height: 1,
          recipe: recipe,
          stockId: null,
          jpegQuality: jpegQuality,
          computeRangefinder: false,
          prevPeakSharpness: 0.0,
          prevSharpness: 0.0,
          dialDeltaM: 0.0,
          coalesceWithLivePreview: coalesceWithLivePreview,
        ),
      );

  /// Wraps [result] into the private worker success envelope expected by
  /// [_PersistentCaptureIsolateHost] when using a fake test [ReceivePort].
  static void replySuccess(Object rawEnvelope, Object result) {
    final envelope = rawEnvelope as _WorkerEnvelope;
    envelope.replyPort.send(_WorkerSuccess(result));
  }
}

class _PersistentCaptureIsolateHost {
  _PersistentCaptureIsolateHost({
    this.debugName = _workerDebugName,
    Duration bootstrapTimeout = _defaultBootstrapTimeout,
    Future<SendPort> Function()? spawnSendPortOverride,
    int Function()? elapsedMsOverride,
    Duration? liveFrameTimeoutOverride,
    void Function(String reason)? onResetIsolate,
  })  : _bootstrapTimeout = bootstrapTimeout,
        _spawnSendPortOverride = spawnSendPortOverride,
        _elapsedMsOverride = elapsedMsOverride,
        _liveFrameTimeoutOverride = liveFrameTimeoutOverride,
        _onResetIsolate = onResetIsolate;

  static const Duration _defaultBootstrapTimeout = Duration(
    seconds: AppConstants.workerIsolateBootstrapTimeoutSeconds,
  );
  static const Duration _heavyCaptureJobTimeout = Duration(
    seconds: AppConstants.heavyCaptureJobTimeoutSeconds,
  );

  final String debugName;
  final Duration _bootstrapTimeout;
  final Future<SendPort> Function()? _spawnSendPortOverride;
  final int Function()? _elapsedMsOverride;
  final Duration? _liveFrameTimeoutOverride;
  final void Function(String reason)? _onResetIsolate;
  final Stopwatch _monotonicWatch = Stopwatch()..start();
  final LiveFrameIsolateWatchdogPolicy _liveWatchdog =
      LiveFrameIsolateWatchdogPolicy();
  final Set<ReceivePort> _openReplyPorts = <ReceivePort>{};
  Future<SendPort>? _sendPortFuture;
  Isolate? _workerIsolate;
  int _isolateEpoch = 0;
  int _inFlightHeavyJobs = 0;
  Future<void>? _activeLivePreviewExecution;
  bool _activeLivePreviewTimedOut = false;
  int? _activeLivePreviewTimedOutAtMs;
  _PendingLivePreviewSlot? _queuedLivePreviewSlot;

  int get _nowMs =>
      _elapsedMsOverride?.call() ?? _monotonicWatch.elapsedMilliseconds;

  Duration get _currentLiveFrameTimeout =>
      _liveFrameTimeoutOverride ?? _liveWatchdog.currentLiveFrameTimeout;

  void _resetIsolate({required String reason}) {
    _onResetIsolate?.call(reason);
    FilmicBridgeService.noteDecodedPhotoCacheWrite();
    debugPrint(
      'CaptureWorkerIsolate[$debugName]: resetting worker isolate ($reason)',
    );
    _isolateEpoch += 1;
    _sendPortFuture = null;
    _inFlightHeavyJobs = 0;
    _liveWatchdog.reset();
    _activeLivePreviewExecution = null;
    _activeLivePreviewTimedOut = false;
    _activeLivePreviewTimedOutAtMs = null;
    final pendingSlot = _queuedLivePreviewSlot;
    _queuedLivePreviewSlot = null;
    if (pendingSlot != null && !pendingSlot.readyGate.isCompleted) {
      pendingSlot.superseded = true;
      pendingSlot.readyGate.complete();
    }
    final portsToClose = _openReplyPorts.toList(growable: false);
    _openReplyPorts.clear();
    for (final port in portsToClose) {
      port.close();
    }
    final oldIsolate = _workerIsolate;
    _workerIsolate = null;
    if (oldIsolate != null) {
      try {
        oldIsolate.kill(priority: Isolate.immediate);
      } on Object catch (err) {
        debugPrint(
          'CaptureWorkerIsolate[$debugName]: isolate kill failed: $err',
        );
      }
    }
  }

  Future<void> warmUp() async {
    try {
      await ensureStarted();
    } on Object catch (err, st) {
      debugPrint(
        'CaptureWorkerIsolate[$debugName]: warm-up deferred after startup error: $err\n$st',
      );
    }
  }

  Future<SendPort> ensureStarted() {
    return _sendPortFuture ??= () async {
      final spawnOverride = _spawnSendPortOverride;
      if (spawnOverride != null) {
        try {
          return await spawnOverride().timeout(_bootstrapTimeout);
        } on Object catch (err, st) {
          debugPrint(
            'CaptureWorkerIsolate[$debugName]: Failed to spawn isolate: $err\n$st',
          );
          _resetIsolate(reason: 'spawn failure: $err');
          rethrow;
        }
      }
      final bootstrapPort = ReceivePort();
      try {
        final isolate = await Isolate.spawn<_WorkerBootstrapSpec>(
          _captureWorkerIsolateEntryPoint,
          _WorkerBootstrapSpec(
            bootstrapPort: bootstrapPort.sendPort,
            isPreviewWorker: debugName == _previewWorkerDebugName,
          ),
          debugName: debugName,
        );
        _workerIsolate = isolate;
        final port = await bootstrapPort.first.timeout(_bootstrapTimeout);
        return port as SendPort;
      } on Object catch (err, st) {
        debugPrint(
          'CaptureWorkerIsolate[$debugName]: Failed to spawn isolate: $err\n$st',
        );
        _resetIsolate(reason: 'spawn failure: $err');
        rethrow;
      } finally {
        bootstrapPort.close();
      }
    }();
  }

  Future<T> run<T extends Object>(_WorkerJob job) async {
    final isDroppableLivePreviewJob =
        (job is _DevelopLiveFrameJob && job.coalesceWithLivePreview) ||
            (job is _RenderSimulatedFrameJob && job.coalesceWithLivePreview);
    return isDroppableLivePreviewJob
        ? _runLivePreviewJob<T>(job)
        : _sendIsolatePayload<T>(
            _wrapWorkerJobForTransfer(job),
            job.runtimeType,
          );
  }

  Future<T> runCustomPayload<T extends Object>(Object payload) =>
      _sendIsolatePayload<T>(payload, payload.runtimeType);

  Future<T> _sendIsolatePayload<T extends Object>(
    Object wireJob,
    Type jobType,
  ) async {
    final sendPort = await ensureStarted();
    final epoch = _isolateEpoch;
    final responsePort = ReceivePort();
    _openReplyPorts.add(responsePort);
    _inFlightHeavyJobs += 1;
    try {
      sendPort.send(
        _WorkerEnvelope(
          replyPort: responsePort.sendPort,
          job: wireJob,
        ),
      );
      final Object? response;
      try {
        response = await responsePort.first.timeout(_heavyCaptureJobTimeout);
      } on TimeoutException catch (err) {
        _resetIsolate(
          reason: 'job $jobType timed out after $_heavyCaptureJobTimeout',
        );
        throw StateError('Capture worker job timed out: $err');
      }
      return _decodeWorkerResponse<T>(response);
    } finally {
      if (_isolateEpoch == epoch && _inFlightHeavyJobs > 0) {
        _inFlightHeavyJobs -= 1;
      }
      if (_openReplyPorts.remove(responsePort)) {
        responsePort.close();
      }
    }
  }

  Future<T> _runLivePreviewJob<T extends Object>(_WorkerJob job) async {
    if (_activeLivePreviewExecution != null && _activeLivePreviewTimedOut) {
      final timedOutAtMs = _activeLivePreviewTimedOutAtMs;
      final graceElapsedMs = timedOutAtMs == null ? 0 : _nowMs - timedOutAtMs;
      if (graceElapsedMs < _currentLiveFrameTimeout.inMilliseconds) {
        throw LivePreviewFrameSkippedError(
          'Skipping live preview job (${job.runtimeType}) while prior FFI call finishes',
        );
      }
      if (_liveWatchdog.shouldResetIsolateOnLiveFrameTimeout(
        inFlightHeavyJobs: _inFlightHeavyJobs,
      )) {
        _resetIsolate(
          reason: 'recovering wedged live preview worker (${job.runtimeType})',
        );
      } else {
        _activeLivePreviewTimedOutAtMs = _nowMs;
        throw LivePreviewFrameSkippedError(
          'Skipping live preview job (${job.runtimeType}) while prior FFI call finishes',
        );
      }
    }
    while (_activeLivePreviewExecution != null) {
      final previousSlot = _queuedLivePreviewSlot;
      final mySlot = _PendingLivePreviewSlot(job);
      _queuedLivePreviewSlot = mySlot;
      if (previousSlot != null && !previousSlot.readyGate.isCompleted) {
        previousSlot.superseded = true;
        previousSlot.readyGate.complete();
      }
      final waitTimeout = _currentLiveFrameTimeout;
      final activeExec = _activeLivePreviewExecution!;
      await Future.any<void>(
        <Future<void>>[activeExec, mySlot.readyGate.future],
      ).timeout(
        waitTimeout,
        onTimeout: () {
          if (identical(_queuedLivePreviewSlot, mySlot)) {
            _queuedLivePreviewSlot = null;
          }
          _recordLiveFrameTimeout(
            jobType: job.runtimeType,
            timeout: waitTimeout,
            queued: true,
          );
          throw StateError(
            'Queued live preview waited > $waitTimeout for in-flight GPU work',
          );
        },
      );
      if (mySlot.superseded) {
        throw LivePreviewFrameSkippedError(
          'Dropped intermediate live preview job (${job.runtimeType}) superseded by newer frame',
        );
      }
      if (identical(_queuedLivePreviewSlot, mySlot)) {
        _queuedLivePreviewSlot = null;
      }
    }

    final sendPort = await ensureStarted();
    final responsePort = ReceivePort();
    _openReplyPorts.add(responsePort);
    final executionDone = Completer<void>();
    _activeLivePreviewExecution = executionDone.future;
    final exercisesGpuLivePreview = !(job is _DevelopLiveFrameJob &&
        job.jpegQuality == AppConstants.livePreviewTextureScopeQuality);
    final stopwatch = Stopwatch()..start();
    final timeout = _currentLiveFrameTimeout;
    final replyFuture = responsePort.first.then<Object?>(
      (msg) {
        if (identical(_activeLivePreviewExecution, executionDone.future)) {
          _liveWatchdog.recordLiveFrameCompleted(
            elapsedMs: stopwatch.elapsedMilliseconds,
            countTowardGpuWarmup: exercisesGpuLivePreview,
          );
        }
        return msg;
      },
    ).whenComplete(() {
      if (_openReplyPorts.remove(responsePort)) {
        responsePort.close();
      }
      if (identical(_activeLivePreviewExecution, executionDone.future)) {
        _activeLivePreviewExecution = null;
        _activeLivePreviewTimedOut = false;
        _activeLivePreviewTimedOutAtMs = null;
      }
      if (!executionDone.isCompleted) {
        executionDone.complete();
      }
      final nextQueued = _queuedLivePreviewSlot;
      if (nextQueued != null && !nextQueued.readyGate.isCompleted) {
        nextQueued.readyGate.complete();
      }
    });

    sendPort.send(
      _WorkerEnvelope(
        replyPort: responsePort.sendPort,
        job: _wrapWorkerJobForTransfer(job),
      ),
    );

    final Object? response;
    try {
      response = await replyFuture.timeout(timeout);
    } on TimeoutException catch (err) {
      _recordLiveFrameTimeout(
        jobType: job.runtimeType,
        timeout: timeout,
        queued: false,
      );
      throw StateError('Capture worker job timed out: $err');
    }
    return _decodeWorkerResponse<T>(response);
  }

  void _recordLiveFrameTimeout({
    required Type jobType,
    required Duration timeout,
    required bool queued,
  }) {
    if (_activeLivePreviewTimedOut && _activeLivePreviewTimedOutAtMs != null) {
      final graceElapsedMs = _nowMs - _activeLivePreviewTimedOutAtMs!;
      if (graceElapsedMs < _currentLiveFrameTimeout.inMilliseconds) {
        return;
      }
    }
    final slotLabel = queued ? 'queued $jobType' : '$jobType';
    if (_liveWatchdog.shouldResetIsolateOnLiveFrameTimeout(
      inFlightHeavyJobs: _inFlightHeavyJobs,
    )) {
      _resetIsolate(reason: 'job $slotLabel timed out after $timeout');
      return;
    }
    _activeLivePreviewTimedOut = true;
    _activeLivePreviewTimedOutAtMs = _nowMs;
    debugPrint(
      'CaptureWorkerIsolate[$debugName]: preserving isolate across transient '
      '$slotLabel stall ($timeout) so GPU shader compile can finish',
    );
  }

  T _decodeWorkerResponse<T extends Object>(Object? response) {
    if (response is! _WorkerResponse) {
      throw StateError('Unexpected capture worker response: $response');
    }
    switch (response) {
      case _WorkerSuccess(:final result):
        return _unwrapTransferredWorkerResult(result) as T;
      case _WorkerFailure(:final message, :final stackTrace):
        Error.throwWithStackTrace(
          StateError(message),
          StackTrace.fromString(stackTrace),
        );
    }
  }
}
