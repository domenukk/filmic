import 'dart:async';
import 'dart:io';
import 'dart:isolate';

import 'filmic_bridge_service.dart';

const String _flutterTestEnvKey = 'FLUTTER_TEST';
const String _flutterTestTrueValue = 'true';
const String _interactiveWorkerDebugName = 'FilmicAuxRustOffload';
const String _backgroundWorkerDebugName = 'FilmicBgRustOffload';

final bool _isFlutterTestEnv =
    Platform.environment[_flutterTestEnvKey] == _flutterTestTrueValue;

bool? debugForceIsolateForTesting;
bool _inOffloadWorker = false;

bool get isNativeRustOffloadSync =>
    !(debugForceIsolateForTesting ?? !_isFlutterTestEnv);

final class _OffloadRequest {
  const _OffloadRequest(this.replyPort, this.task);
  final SendPort replyPort;
  final Object? Function() task;
}

final class _OffloadError {
  const _OffloadError(this.error, this.stackTrace);
  final Object error;
  final String stackTrace;
}

final class _PendingReply {
  _PendingReply(this.port, this.completer);
  final ReceivePort port;
  final Completer<Object?> completer;

  void fail(Object error, StackTrace stackTrace) {
    port.close();
    if (!completer.isCompleted) {
      completer.completeError(error, stackTrace);
    }
  }
}

/// Lifecycle state owned by a single spawned background offload [Isolate].
///
/// Scoping [portFuture], [pendingReplies], and [disposed] per instance ensures
/// a delayed `exitPort` notification from a crashed Isolate #1 can never clear
/// or abort pending requests belonging to a newly respawned Isolate #2.
final class _OffloadWorkerInstance {
  _OffloadWorkerInstance();

  late final Future<SendPort> portFuture;
  final Set<_PendingReply> pendingReplies = <_PendingReply>{};
  bool disposed = false;

  void failAllPendingReplies(String reason) {
    if (pendingReplies.isEmpty) {
      return;
    }
    final snapshot = List<_PendingReply>.of(pendingReplies);
    pendingReplies.clear();
    final error = StateError(reason);
    final stack = StackTrace.current;
    for (final pending in snapshot) {
      pending.fail(error, stack);
    }
  }
}

/// Independent persistent [Isolate] lane separating low-latency interactive
/// probes (eyedropper, spot-heal, LUT mix, spot-meter, AWB, AF) from multi-second
/// background Log video develops, LUT exports, and DNG privacy scrubs.
final class _OffloadWorkerLane {
  _OffloadWorkerLane(this.debugName);

  final String debugName;
  _OffloadWorkerInstance? _activeWorker;

  void _clearIfSame(_OffloadWorkerInstance instance) {
    if (identical(_activeWorker, instance)) {
      _activeWorker = null;
    }
  }

  _OffloadWorkerInstance ensureInstance() {
    final existing = _activeWorker;
    if (existing != null && !existing.disposed) {
      return existing;
    }
    final instance = _OffloadWorkerInstance();
    _activeWorker = instance;
    instance.portFuture = _spawnWorker(instance).catchError(
      (Object err, StackTrace st) {
        instance.disposed = true;
        _clearIfSame(instance);
        Error.throwWithStackTrace(err, st);
      },
    );
    return instance;
  }

  Future<SendPort> _spawnWorker(_OffloadWorkerInstance instance) async {
    final readyPort = ReceivePort();
    final exitPort = ReceivePort();
    final errorPort = ReceivePort();
    final handshake = Completer<Object?>();
    StreamSubscription<Object?>? readySub;
    StreamSubscription<Object?>? exitSub;
    StreamSubscription<Object?>? errorSub;
    var lifecycleAttached = false;
    try {
      readySub = readyPort.listen((Object? message) {
        if (!handshake.isCompleted) {
          handshake.complete(message);
        }
      });
      errorSub = errorPort.listen((Object? payload) {
        final msg = '$debugName uncaught isolate error: $payload';
        instance.disposed = true;
        if (!handshake.isCompleted) {
          handshake.completeError(StateError(msg));
        }
        _clearIfSame(instance);
        instance.failAllPendingReplies(msg);
      });
      exitSub = exitPort.listen((Object? _) {
        final msg = '$debugName isolate exited unexpectedly';
        instance.disposed = true;
        if (!handshake.isCompleted) {
          handshake.completeError(StateError(msg));
        }
        _clearIfSame(instance);
        instance.failAllPendingReplies(msg);
        unawaited(exitSub?.cancel());
        unawaited(errorSub?.cancel());
        exitPort.close();
        errorPort.close();
      });
      await Isolate.spawn<SendPort>(
        _workerEntry,
        readyPort.sendPort,
        onExit: exitPort.sendPort,
        onError: errorPort.sendPort,
        debugName: debugName,
      );
      lifecycleAttached = true;
      final first = await handshake.future;
      if (first is SendPort) {
        return first;
      }
      throw StateError('$debugName failed to initialize: $first');
    } on Object {
      instance.disposed = true;
      _clearIfSame(instance);
      if (!lifecycleAttached) {
        await exitSub?.cancel();
        await errorSub?.cancel();
        exitPort.close();
        errorPort.close();
      }
      rethrow;
    } finally {
      await readySub?.cancel();
      readyPort.close();
    }
  }

  Future<T> run<T>(T Function() task) async {
    var instance = ensureInstance();
    var sendPort = await instance.portFuture;
    if (instance.disposed) {
      instance = ensureInstance();
      sendPort = await instance.portFuture;
    }
    final reply = ReceivePort();
    final completer = Completer<Object?>();
    final pending = _PendingReply(reply, completer);
    instance.pendingReplies.add(pending);
    StreamSubscription<Object?>? replySub;
    final Object? response;
    try {
      replySub = reply.listen((Object? message) {
        if (!completer.isCompleted) {
          completer.complete(message);
        }
      });
      sendPort.send(_OffloadRequest(reply.sendPort, task));
      response = await completer.future;
    } finally {
      instance.pendingReplies.remove(pending);
      await replySub?.cancel();
      reply.close();
    }
    if (response is _OffloadError) {
      throw StateError('${response.error}\n${response.stackTrace}');
    }
    return response as T;
  }
}

final _OffloadWorkerLane _interactiveLane =
    _OffloadWorkerLane(_interactiveWorkerDebugName);
final _OffloadWorkerLane _backgroundLane =
    _OffloadWorkerLane(_backgroundWorkerDebugName);

Future<void> _workerEntry(SendPort readyPort) async {
  _inOffloadWorker = true;
  try {
    await FilmicBridgeService.ensureInitialized();
  } on Object catch (err, st) {
    readyPort.send('$err\n$st');
    return;
  }
  final inbox = ReceivePort();
  readyPort.send(inbox.sendPort);
  await for (final message in inbox) {
    if (message is! _OffloadRequest) {
      continue;
    }
    try {
      final result = message.task();
      message.replyPort.send(result);
    } on Object catch (err, st) {
      message.replyPort.send(_OffloadError(err.toString(), st.toString()));
    }
  }
}

Future<T> runNativeRustOffloadImpl<T>(
  T Function() task, {
  bool interactive = true,
}) async {
  if (isNativeRustOffloadSync || _inOffloadWorker) {
    return task();
  }
  final lane = interactive ? _interactiveLane : _backgroundLane;
  return lane.run<T>(task);
}
