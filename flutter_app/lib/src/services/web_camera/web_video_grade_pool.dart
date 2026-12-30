import 'dart:async';
import 'dart:collection';
import 'dart:js_interop';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show debugPrint;

import 'web_video_render_worker.dart';

const int _minParallelCpuWorkers = 2;
const int _maxParallelCpuWorkers = 4;

/// Computes the bounded worker-pool size for CPU-only WASM video frame grading,
/// reserving 1 logical core for UI / `<video>` decode and capping WASM heap copies at 4.
int recommendedCpuGradePoolSize({
  required int hardwareConcurrency,
  required int frameCount,
}) {
  if (frameCount < _minParallelCpuWorkers) {
    return 1;
  }
  final available = hardwareConcurrency - 1;
  if (available < _minParallelCpuWorkers) {
    return 1;
  }
  return available
      .clamp(_minParallelCpuWorkers, _maxParallelCpuWorkers)
      .clamp(1, frameCount);
}

/// Ordered graded video frame drained from [WebVideoCpuGradePool].
final class OrderedGradedVideoFrame {
  const OrderedGradedVideoFrame({
    required this.frameIndex,
    required this.gradedRgba,
    required this.posterBmp,
  });

  final int frameIndex;
  final Uint8List gradedRgba;
  final Uint8List posterBmp;
}

/// Bounded multi-worker SIMD128 CPU grading pool used only when hardware WebGPU
/// is unavailable (or only SwiftShader software WebGPU is present) inside the
/// primary [WebVideoRenderWorker].
///
/// Fans ungraded `RGBA8` frames across `2..=4` isolated `filmic_wasm_worker.js`
/// instances and reorders completed frames strictly (`0, 1, 2, ...`) with an
/// `O(poolSize)` memory window so downstream WebCodecs H.264 / `MediaRecorder`
/// encoding stays strictly deterministic and zero-copy.
final class WebVideoCpuGradePool {
  WebVideoCpuGradePool._({
    required List<WebVideoRenderWorker> workers,
    required this.width,
    required this.height,
    required this.recipeJson,
    required this.stockName,
    required this.logSourceWire,
  }) : _workers = workers {
    for (var i = 0; i < workers.length; i++) {
      _idleSlotIndices.add(i);
    }
  }

  final List<WebVideoRenderWorker> _workers;
  final int width;
  final int height;
  final String recipeJson;
  final String stockName;
  final String logSourceWire;

  final Queue<int> _idleSlotIndices = Queue<int>();
  final Map<int, OrderedGradedVideoFrame> _completedByIndex =
      <int, OrderedGradedVideoFrame>{};
  final Set<Future<void>> _inFlightTasks = <Future<void>>{};
  Completer<void>? _slotAvailableSignal;
  Completer<void>? _orderedReadySignal;
  Object? _firstError;
  StackTrace? _firstStackTrace;
  int _nextDrainIndex = 0;
  bool _disposed = false;

  int get workerCount => _workers.length;

  /// Hard upper bound on un-drained frames ahead of `_nextDrainIndex` so a slow
  /// worker on an earlier frame can never grow `_completedByIndex` unboundedly.
  int get maxReorderWindow => _workers.length * 2;

  /// Whether submitting [frameIndex] stays inside the bounded reorder window.
  bool isWithinReorderWindow(int frameIndex) =>
      (frameIndex - _nextDrainIndex) < maxReorderWindow;

  /// Attempts to spawn [targetWorkers] (`2..=4`) auxiliary WASM workers and warm
  /// up the clip's custom `.cube` LUT on each. Returns `null` if fewer than 2
  /// workers could be spawned (caller falls back to single-worker grading).
  static Future<WebVideoCpuGradePool?> tryStart({
    required int targetWorkers,
    required int width,
    required int height,
    required String recipeJson,
    required String stockName,
    required String logSourceWire,
    required String customLutCubeText,
  }) async {
    if (targetWorkers < _minParallelCpuWorkers) {
      return null;
    }
    final spawned = <WebVideoRenderWorker>[];
    for (var i = 0; i < targetWorkers; i++) {
      final worker = WebVideoRenderWorker.trySpawn();
      if (worker == null) {
        break;
      }
      spawned.add(worker);
    }
    if (spawned.length < _minParallelCpuWorkers) {
      for (final worker in spawned) {
        worker.dispose();
      }
      return null;
    }
    try {
      await Future.wait<void>(
        spawned.map(
          (w) => customLutCubeText.isNotEmpty
              ? w.parseCustomLut(customLutCubeText)
              : w.warmUp(),
        ),
      );
      return WebVideoCpuGradePool._(
        workers: spawned,
        width: width,
        height: height,
        recipeJson: recipeJson,
        stockName: stockName,
        logSourceWire: logSourceWire,
      );
    } on Object catch (err) {
      debugPrint(
        '[WebVideoCpuGradePool] Pool warmup failed ($err); using single worker',
      );
      for (final worker in spawned) {
        worker.dispose();
      }
      return null;
    }
  }

  void _throwIfFailed() {
    final err = _firstError;
    if (err != null) {
      Error.throwWithStackTrace(err, _firstStackTrace ?? StackTrace.current);
    }
    if (_disposed) {
      throw StateError('WebVideoCpuGradePool disposed');
    }
  }

  /// Waits until a worker slot is free, then dispatches [rawRgbaBuffer] zero-copy
  /// for off-thread SIMD128 grading without blocking the main UI thread.
  Future<void> submitFrame({
    required int frameIndex,
    required JSArrayBuffer rawRgbaBuffer,
    required bool includePosterBmp,
  }) async {
    while (_idleSlotIndices.isEmpty) {
      _throwIfFailed();
      final wait = _slotAvailableSignal ??= Completer<void>();
      await wait.future;
    }
    _throwIfFailed();
    final slot = _idleSlotIndices.removeFirst();
    final worker = _workers[slot];
    late final Future<void> task;
    task = worker
        .gradeStandaloneFrame(
          frameIndex: frameIndex,
          width: width,
          height: height,
          recipeJson: recipeJson,
          stockName: stockName,
          logSourceWire: logSourceWire,
          includePosterBmp: includePosterBmp,
          rawRgbaBuffer: rawRgbaBuffer,
        )
        .then<void>(
          (result) {
            if (_disposed) return;
            _completedByIndex[frameIndex] = OrderedGradedVideoFrame(
              frameIndex: frameIndex,
              gradedRgba: result.gradedRgba,
              posterBmp: result.posterBmp,
            );
            _notifyOrderedReady();
          },
          onError: (Object err, StackTrace st) {
            if (_firstError == null) {
              _firstError = err;
              _firstStackTrace = st;
            }
            _notifyOrderedReady();
          },
        )
        .whenComplete(() {
          _inFlightTasks.remove(task);
          if (!_disposed) {
            _idleSlotIndices.add(slot);
          }
          _notifySlotAvailable();
        });
    _inFlightTasks.add(task);
  }

  /// Drains all contiguous completed frames starting at the next expected index.
  List<OrderedGradedVideoFrame> takeReadyOrderedFrames() {
    _throwIfFailed();
    final ready = <OrderedGradedVideoFrame>[];
    while (_completedByIndex.containsKey(_nextDrainIndex)) {
      final item = _completedByIndex.remove(_nextDrainIndex);
      if (item != null) {
        ready.add(item);
      }
      _nextDrainIndex++;
    }
    return ready;
  }

  /// Waits until the next in-order frame (`_nextDrainIndex`) arrives or fails.
  Future<OrderedGradedVideoFrame> takeNextOrderedFrame() async {
    while (!_completedByIndex.containsKey(_nextDrainIndex)) {
      _throwIfFailed();
      final wait = _orderedReadySignal ??= Completer<void>();
      await wait.future;
    }
    _throwIfFailed();
    final item = _completedByIndex.remove(_nextDrainIndex)!;
    _nextDrainIndex++;
    return item;
  }

  bool get hasPendingWork =>
      _inFlightTasks.isNotEmpty || _completedByIndex.isNotEmpty;

  void _notifySlotAvailable() {
    final sig = _slotAvailableSignal;
    _slotAvailableSignal = null;
    if (sig != null && !sig.isCompleted) {
      sig.complete();
    }
  }

  void _notifyOrderedReady() {
    final sig = _orderedReadySignal;
    _orderedReadySignal = null;
    if (sig != null && !sig.isCompleted) {
      sig.complete();
    }
  }

  /// Terminates every worker in the pool immediately and releases buffered frames.
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _completedByIndex.clear();
    for (final worker in _workers) {
      worker.dispose();
    }
    _notifySlotAvailable();
    _notifyOrderedReady();
  }
}

/// Callback that extracts one owned transferable `RGBA8` frame buffer for [frameIndex].
typedef ExtractWebVideoFrameFn = Future<JSArrayBuffer> Function(int frameIndex);

/// Callback invoked after each frame finishes encoding (`completedCount` in `1..=frameCount`).
typedef VideoFrameProgressFn = void Function(int completedCount);

/// Drives frame-by-frame WebCodecs MP4 submission through either:
/// - **Single-worker double-buffered pipeline** (hardware WebGPU inside [renderWorker],
///   or 1-core / 1-frame CPU jobs), overlapping `<video>` seek/decode with worker execution; or
/// - **Parallel multi-worker CPU pool** (`2..=4` isolated WASM workers via [cpuPool]),
///   draining graded frames in strict `0, 1, 2, ...` order into [renderWorker.encodeGradedFrame].
Future<Uint8List?> pumpWebCodecsMp4Frames({
  required int frameCount,
  required WebVideoRenderWorker renderWorker,
  required WebVideoCpuGradePool? cpuPool,
  required ExtractWebVideoFrameFn extractFrame,
  required void Function() checkCancelled,
  required VideoFrameProgressFn onFrameEncoded,
}) async {
  if (cpuPool != null) {
    return _pumpWithParallelCpuPool(
      frameCount: frameCount,
      renderWorker: renderWorker,
      cpuPool: cpuPool,
      extractFrame: extractFrame,
      checkCancelled: checkCancelled,
      onFrameEncoded: onFrameEncoded,
    );
  }
  return _pumpDoubleBufferedSingleWorker(
    frameCount: frameCount,
    renderWorker: renderWorker,
    extractFrame: extractFrame,
    checkCancelled: checkCancelled,
    onFrameEncoded: onFrameEncoded,
  );
}

Future<Uint8List?> _pumpDoubleBufferedSingleWorker({
  required int frameCount,
  required WebVideoRenderWorker renderWorker,
  required ExtractWebVideoFrameFn extractFrame,
  required void Function() checkCancelled,
  required VideoFrameProgressFn onFrameEncoded,
}) async {
  Uint8List? posterBmp;
  Future<WebVideoRenderFrameResult>? inFlightPush;
  var inFlightIndex = -1;

  Future<void> drainInFlight() async {
    final pending = inFlightPush;
    if (pending == null) return;
    inFlightPush = null;
    final frameRes = await pending;
    if (posterBmp == null && frameRes.posterBmp.isNotEmpty) {
      posterBmp = frameRes.posterBmp;
    }
    onFrameEncoded(inFlightIndex + 1);
  }

  try {
    for (var i = 0; i < frameCount; i++) {
      checkCancelled();
      final rawBuffer = await extractFrame(i);
      await drainInFlight();
      checkCancelled();
      inFlightIndex = i;
      inFlightPush = renderWorker.pushFrame(
        frameIndex: i,
        rawRgbaBuffer: rawBuffer,
      );
    }
    await drainInFlight();
    return posterBmp;
  } on Object {
    final pending = inFlightPush;
    inFlightPush = null;
    if (pending != null) {
      unawaited(
        pending.then<void>(
          (_) {},
          onError: (Object err) {
            debugPrint(
              '[WebVideoCpuGradePool] drained cancelled single-worker push note: $err',
            );
          },
        ),
      );
    }
    rethrow;
  }
}

Future<Uint8List?> _pumpWithParallelCpuPool({
  required int frameCount,
  required WebVideoRenderWorker renderWorker,
  required WebVideoCpuGradePool cpuPool,
  required ExtractWebVideoFrameFn extractFrame,
  required void Function() checkCancelled,
  required VideoFrameProgressFn onFrameEncoded,
}) async {
  Uint8List? posterBmp;
  var encodedCount = 0;

  Future<void> encodeOrdered(OrderedGradedVideoFrame item) async {
    checkCancelled();
    if (posterBmp == null && item.posterBmp.isNotEmpty) {
      posterBmp = item.posterBmp;
    }
    await renderWorker.encodeGradedFrame(
      frameIndex: item.frameIndex,
      gradedRgba: item.gradedRgba,
    );
    encodedCount++;
    onFrameEncoded(encodedCount);
  }

  for (var i = 0; i < frameCount; i++) {
    checkCancelled();
    while (!cpuPool.isWithinReorderWindow(i)) {
      final next = await cpuPool.takeNextOrderedFrame();
      await encodeOrdered(next);
    }
    final readyBefore = cpuPool.takeReadyOrderedFrames();
    for (final item in readyBefore) {
      await encodeOrdered(item);
    }
    final rawBuffer = await extractFrame(i);
    checkCancelled();
    await cpuPool.submitFrame(
      frameIndex: i,
      rawRgbaBuffer: rawBuffer,
      includePosterBmp: i == 0,
    );
    final readyAfter = cpuPool.takeReadyOrderedFrames();
    for (final item in readyAfter) {
      await encodeOrdered(item);
    }
  }
  while (encodedCount < frameCount) {
    checkCancelled();
    final next = await cpuPool.takeNextOrderedFrame();
    await encodeOrdered(next);
  }
  return posterBmp;
}
