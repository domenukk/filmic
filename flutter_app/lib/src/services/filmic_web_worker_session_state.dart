/// Strongly-typed error domain returned by or classified from
/// `filmic_wasm_worker.js`.
enum FilmicWebWorkerErrorKind {
  /// Rust/WASM domain rejection (e.g. corrupt image, malformed `.cube` LUT).
  /// Must be rethrown directly to the caller instead of double-executing on
  /// the browser UI thread.
  domain('domain'),

  /// Off-thread worker execution deadline exceeded on a slow client.
  /// Must reset the hung worker and surface cleanly to the caller instead of
  /// re-running the heavy job synchronously on the browser main thread.
  timeout('timeout'),

  /// Worker unavailable, script load error, unknown-op, or fatal init error.
  /// Safe to recover by falling back to frame-yielding main-thread WASM.
  transport('transport');

  const FilmicWebWorkerErrorKind(this.wireName);

  final String wireName;

  /// True only when falling back to main-thread WASM is safe (worker transport
  /// unavailable), never on domain rejections or slow-client timeouts.
  bool get allowsMainThreadFallback =>
      this == FilmicWebWorkerErrorKind.transport;

  static FilmicWebWorkerErrorKind fromWire(String? raw) {
    if (raw == domain.wireName) {
      return domain;
    }
    if (raw == timeout.wireName) {
      return timeout;
    }
    return transport;
  }
}

/// Rust domain error returned from the Web Worker that must propagate directly
/// to the caller without re-running the corrupt payload on the UI thread.
final class FilmicWebWorkerDomainException implements Exception {
  const FilmicWebWorkerDomainException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// Timeout error raised when an off-main-thread Web Worker job exceeds
/// [timeout]. Propagates directly to the caller so the heavy workload is never
/// re-executed synchronously on the browser UI thread.
final class FilmicWebWorkerTimeoutException implements Exception {
  const FilmicWebWorkerTimeoutException({
    required this.operationName,
    required this.timeout,
  });

  final String operationName;
  final Duration timeout;

  @override
  String toString() =>
      'Web Worker timed out on $operationName after ${timeout.inSeconds}s';
}

/// Runs [runWorker] and invokes [runMainThreadFallback] strictly when the
/// worker is unavailable (`null`), while rethrowing
/// [FilmicWebWorkerTimeoutException] and [FilmicWebWorkerDomainException] so
/// slow-client timeouts and corrupt inputs never freeze the browser UI thread.
Future<T> runWebWorkerWithSafeFallback<T>({
  required Future<T?> Function() runWorker,
  required Future<T> Function() runMainThreadFallback,
}) async {
  final workerResult = await runWorker();
  if (workerResult != null) {
    return workerResult;
  }
  return runMainThreadFallback();
}

/// Pure, platform-agnostic synchronization state for replaying the active
/// custom `.cube` LUT into a freshly respawned Web Worker after a worker
/// timeout or reset.
final class FilmicWebWorkerCustomLutSyncState {
  String? _activeCubeText;
  int _workerGeneration = 0;
  int _syncedGeneration = 0;

  String? get activeCubeText => _activeCubeText;
  int get workerGeneration => _workerGeneration;
  int get syncedGeneration => _syncedGeneration;

  bool get needsReplayForCurrentWorker =>
      _activeCubeText != null &&
      _activeCubeText!.isNotEmpty &&
      _workerGeneration > 0 &&
      _syncedGeneration != _workerGeneration;

  /// Records a newly spawned worker instance.
  int onWorkerSpawned() {
    _workerGeneration += 1;
    return _workerGeneration;
  }

  /// Invalidates worker-side LUT sync when a worker is terminated/reset while
  /// retaining [activeCubeText] so the next respawn replays it automatically.
  void onWorkerReset() {
    _syncedGeneration = 0;
  }

  /// Caches [cubeText] after a successful LUT parse (or clears the cache when
  /// [cubeText] is empty).
  void recordAppliedCustomCubeLut(
    String cubeText, {
    required bool appliedOnActiveWorker,
  }) {
    if (cubeText.trim().isEmpty) {
      _activeCubeText = null;
      _syncedGeneration = _workerGeneration;
      return;
    }
    _activeCubeText = cubeText;
    _syncedGeneration = appliedOnActiveWorker ? _workerGeneration : 0;
  }

  /// Marks [generation] as having received the cached [activeCubeText].
  void markReplayedForGeneration(int generation) {
    if (generation == _workerGeneration) {
      _syncedGeneration = generation;
    }
  }

  /// Clears cached LUT text if replay fails with a domain rejection.
  void clearCachedCubeLut() {
    _activeCubeText = null;
    _syncedGeneration = 0;
  }
}
