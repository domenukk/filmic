import 'dart:async';
import 'dart:collection';

import '../rust/api/capture.dart' as rust_capture;
import '../rust/capture/finishing.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';

/// Default JPEG quality for background capture development (`S6`).
const int defaultQueuedJpegQuality = 95;

/// Signature for running background Rust capture development (`S6`).
typedef CaptureDevelopmentExecutor = Future<rust_capture.DevelopedCaptureFile>
    Function(CaptureDevelopmentJob job);

/// Cohesive parameter bundle for a queued capture development job (`S6` / `S68.2`).
final class CaptureDevelopmentJob {
  const CaptureDevelopmentJob({
    required this.frameId,
    required this.inputPath,
    required this.outputJpegPath,
    this.additionalInputPaths = const <String>[],
    this.recipe,
    this.finishing,
  });

  final String frameId;
  final String inputPath;
  final String outputJpegPath;
  final List<String> additionalInputPaths;
  final FilmRecipe? recipe;
  final CaptureFinishing? finishing;

  /// Yields every non-empty temporary input and output path owned by this job.
  Iterable<String> get allOwnedPaths sync* {
    if (inputPath.isNotEmpty) {
      yield inputPath;
    }
    for (final extraPath in additionalInputPaths) {
      if (extraPath.isNotEmpty) {
        yield extraPath;
      }
    }
    if (outputJpegPath.isNotEmpty) {
      yield outputJpegPath;
    }
  }
}

/// Lifecycle state of a capture ticket in [CaptureQueueService] (`S6` / `S61.2`).
sealed class QueuedCaptureTicketState {
  const QueuedCaptureTicketState();
}

/// Ticket is queued or actively developing in the background Rust worker;
/// the roll tile renders a developing shimmer while the shutter stays unlocked.
final class QueuedDeveloping extends QueuedCaptureTicketState {
  const QueuedDeveloping();
}

/// Background Rust development completed and wrote the full-resolution output.
final class QueuedCompleted extends QueuedCaptureTicketState {
  const QueuedCompleted({
    required this.outputJpegPath,
    required this.developmentLatencyMs,
    this.outputDngPath,
    this.developedFile,
    this.customResult,
  });

  final String outputJpegPath;
  final String? outputDngPath;
  final int developmentLatencyMs;
  final rust_capture.DevelopedCaptureFile? developedFile;
  final Object? customResult;
}

/// Ticket was cancelled by the user (`cancelByFrameId`) before or during execution (`S61.2`).
final class QueuedCancelled extends QueuedCaptureTicketState {
  const QueuedCancelled();
}

/// Background Rust development failed with a typed error.
final class QueuedFailed extends QueuedCaptureTicketState {
  const QueuedFailed({required this.error});

  final Object error;
}

/// Immutable snapshot of a queued capture ticket (`S6`).
final class QueuedCaptureTicket {
  const QueuedCaptureTicket({
    required this.ticketId,
    required this.frameId,
    required this.queuedAt,
    required this.state,
    required this.previewShimmerActive,
    required this.whenCompleted,
    this.readyForNextShot = true,
  });

  final String ticketId;
  final String frameId;
  final DateTime queuedAt;
  final QueuedCaptureTicketState state;
  final bool previewShimmerActive;
  final bool readyForNextShot;

  /// Completes with the terminal [QueuedCaptureTicket]
  /// ([QueuedCompleted], [QueuedCancelled], or [QueuedFailed]).
  final Future<QueuedCaptureTicket> whenCompleted;

  bool get isReadyForNextShot => readyForNextShot;

  QueuedCaptureTicket copyWith({
    QueuedCaptureTicketState? state,
    bool? previewShimmerActive,
    bool? readyForNextShot,
  }) =>
      QueuedCaptureTicket(
        ticketId: ticketId,
        frameId: frameId,
        queuedAt: queuedAt,
        state: state ?? this.state,
        previewShimmerActive: previewShimmerActive ?? this.previewShimmerActive,
        whenCompleted: whenCompleted,
        readyForNextShot: readyForNextShot ?? this.readyForNextShot,
      );
}

final class _PendingQueueEntry {
  const _PendingQueueEntry({
    required this.ticket,
    required this.job,
    required this.completer,
    this.customTask,
  });

  final QueuedCaptureTicket ticket;
  final CaptureDevelopmentJob job;
  final Completer<QueuedCaptureTicket> completer;
  final Future<Object?> Function()? customTask;
}

/// Non-blocking FIFO capture development queue (`S6` / `S61.2`).
///
/// Immediately emits a [QueuedDeveloping] shimmer ticket (`readyForNextShot == true`
/// in `< 1 ms`) so the user can release rapid consecutive shots while background
/// development drains asynchronously, and supports instant cancellation via
/// [cancelByFrameId].
class CaptureQueueService {
  CaptureQueueService({
    CaptureDevelopmentExecutor? executor,
    FilmStockId? defaultStockId,
    int jpegQuality = defaultQueuedJpegQuality,
  })  : _executor =
            executor ?? _defaultRustExecutor(defaultStockId, jpegQuality),
        _ticketController =
            StreamController<QueuedCaptureTicket>.broadcast(sync: true);

  /// Maximum number of completed/cancelled/failed lightweight terminal tickets
  /// retained in [_ticketsById] before FIFO eviction (`S68.2`).
  static const int maxRetainedTerminalTickets = 64;

  final CaptureDevelopmentExecutor _executor;
  final StreamController<QueuedCaptureTicket> _ticketController;
  final Queue<_PendingQueueEntry> _fifo = Queue<_PendingQueueEntry>();
  final Set<_PendingQueueEntry> _activeEntries = <_PendingQueueEntry>{};
  final Set<String> _cancelledFrameIds = <String>{};
  final Map<String, QueuedCaptureTicket> _ticketsById =
      <String, QueuedCaptureTicket>{};
  final Queue<String> _terminalTicketIds = Queue<String>();
  final Set<String> _activeJobPaths = <String>{};
  final List<void Function()> _idleListeners = <void Function()>[];
  int _nextSequence = 1;
  bool _draining = false;
  bool _explicitlyPaused = false;
  bool _systemPaused = false;
  bool _disposed = false;
  int _activeEntryCount = 0;
  Completer<void>? _resumeCompleter;

  /// Stream of ticket state transitions ([QueuedDeveloping] -> [QueuedCompleted] / [QueuedCancelled] / [QueuedFailed]).
  Stream<QueuedCaptureTicket> get ticketEvents => _ticketController.stream;

  /// Current snapshot of retained tickets in insertion order.
  List<QueuedCaptureTicket> get tickets =>
      List<QueuedCaptureTicket>.unmodifiable(_ticketsById.values);

  /// Looks up the active or lightweight terminal [QueuedCaptureTicket] for [ticketId].
  QueuedCaptureTicket? ticketFor(String ticketId) => _ticketsById[ticketId];

  /// Whether the queue has been disposed (controller/container shutdown).
  bool get isDisposed => _disposed;

  /// Whether the queue is currently paused (either explicitly or by foreground recording/capture).
  bool get isPaused => _explicitlyPaused || _systemPaused;

  /// Whether a capture ticket is actively executing in the background worker.
  bool get isDeveloping => _activeEntryCount > 0;

  /// Number of queued tickets waiting in the FIFO buffer (excluding any actively executing ticket).
  int get pendingCount => _fifo.length;

  /// True when at least one capture ticket is actively developing or waiting in the FIFO queue.
  bool get hasActiveOrPendingWork => _activeEntryCount > 0 || _fifo.isNotEmpty;

  /// Snapshot of input and output file paths owned by active or queued development jobs.
  Set<String> get activeAndQueuedPaths => <String>{
        ..._activeJobPaths,
        for (final entry in _fifo) ...entry.job.allOwnedPaths,
      };

  /// Whether the shutter can immediately accept another capture (`< 1 ms` non-blocking queue).
  bool get isReadyForNextShot => true;

  bool get readyForNextShot => true;

  /// Returns `true` when [frameId] has been cancelled via [cancelByFrameId].
  bool isCancelledFrameId(String frameId) =>
      _cancelledFrameIds.contains(frameId);

  /// Registers [listener] to be invoked whenever the queue drains to idle while unpaused.
  void addIdleListener(void Function() listener) {
    if (!_idleListeners.contains(listener)) {
      _idleListeners.add(listener);
    }
  }

  /// Removes a previously registered idle [listener].
  void removeIdleListener(void Function() listener) {
    _idleListeners.remove(listener);
  }

  /// Updates the controller-managed foreground-yield pause flag (during hardware
  /// sensor grab or active video recording) without overriding an explicit [pause].
  void setSystemPaused(bool paused) {
    if (_disposed || _systemPaused == paused) {
      return;
    }
    final wasPaused = isPaused;
    _systemPaused = paused;
    _syncPauseTransition(wasPaused: wasPaused);
  }

  /// Pauses background FIFO draining so foreground video recording or still capture gets 100% of resources.
  void pause() {
    if (_explicitlyPaused || _disposed) {
      return;
    }
    final wasPaused = isPaused;
    _explicitlyPaused = true;
    _syncPauseTransition(wasPaused: wasPaused);
  }

  /// Resumes background FIFO draining after an explicit [pause].
  void resume() {
    if (!_explicitlyPaused || _disposed) {
      return;
    }
    final wasPaused = isPaused;
    _explicitlyPaused = false;
    _syncPauseTransition(wasPaused: wasPaused);
  }

  void _syncPauseTransition({required bool wasPaused}) {
    final nowPaused = isPaused;
    if (nowPaused && !wasPaused) {
      _resumeCompleter ??= Completer<void>();
      return;
    }
    if (!nowPaused && wasPaused) {
      final waiter = _resumeCompleter;
      _resumeCompleter = null;
      if (waiter != null && !waiter.isCompleted) {
        waiter.complete();
      }
      if (_fifo.isNotEmpty) {
        _scheduleDrain();
      } else if (_activeEntryCount == 0) {
        _notifyIdleListeners();
      }
    }
  }

  /// Cancels any pending FIFO entry or in-flight execution for [frameId] (`S61.2`).
  ///
  /// - Pending queued entries are removed before their worker task starts and
  ///   immediately emit [QueuedCancelled].
  /// - Active in-flight entries are marked cancelled and immediately resolve
  ///   their `whenCompleted` future with [QueuedCancelled] so late worker output
  ///   is discarded without resurrecting the deleted frame.
  bool cancelByFrameId(String frameId) {
    if (frameId.isEmpty || _disposed) {
      return false;
    }
    var cancelledAny = false;
    final removedPending = <_PendingQueueEntry>[];
    _fifo.removeWhere((entry) {
      if (entry.job.frameId == frameId) {
        removedPending.add(entry);
        return true;
      }
      return false;
    });
    for (final entry in removedPending) {
      cancelledAny = true;
      _cancelledFrameIds.add(frameId);
      _completeEntry(entry, const QueuedCancelled());
    }
    for (final active in List<_PendingQueueEntry>.of(_activeEntries)) {
      if (active.job.frameId == frameId) {
        cancelledAny = true;
        _cancelledFrameIds.add(frameId);
        _completeEntry(active, const QueuedCancelled());
      }
    }
    if (cancelledAny && !isPaused && _fifo.isEmpty && _activeEntryCount == 0) {
      _notifyIdleListeners();
    }
    return cancelledAny;
  }

  /// Enqueues [job] for asynchronous background development and immediately
  /// returns a [QueuedDeveloping] shimmer ticket (`readyForNextShot == true`).
  QueuedCaptureTicket enqueueCaptureDevelopment({
    required CaptureDevelopmentJob job,
    Future<rust_capture.DevelopedCaptureFile?> Function()? developTask,
  }) =>
      _enqueueInternal(
        job: job,
        customTask: developTask,
      );

  /// Enqueues a typed background capture/import/composite [task] in FIFO order
  /// and resolves to `null` if cancelled via [cancelByFrameId].
  Future<T?> enqueueCustomTask<T>({
    required String frameId,
    required Future<T> Function() task,
    String inputPath = '',
    String outputJpegPath = '',
    List<String> additionalInputPaths = const <String>[],
  }) async {
    if (_cancelledFrameIds.contains(frameId)) {
      return null;
    }
    final localResultCompleter = Completer<T?>();
    final ticket = _enqueueInternal(
      job: CaptureDevelopmentJob(
        frameId: frameId,
        inputPath: inputPath,
        outputJpegPath: outputJpegPath,
        additionalInputPaths: additionalInputPaths,
      ),
      customTask: () async {
        final value = await task();
        if (!localResultCompleter.isCompleted &&
            !_cancelledFrameIds.contains(frameId) &&
            !_disposed) {
          localResultCompleter.complete(value);
        }
        return null;
      },
    );
    final completed = await ticket.whenCompleted;
    switch (completed.state) {
      case QueuedCompleted():
        if (!localResultCompleter.isCompleted) {
          return null;
        }
        return await localResultCompleter.future;
      case QueuedCancelled() || QueuedDeveloping():
        if (!localResultCompleter.isCompleted) {
          localResultCompleter.complete(null);
        }
        return null;
      case QueuedFailed(:final error):
        if (!localResultCompleter.isCompleted) {
          localResultCompleter.complete(null);
        }
        Error.throwWithStackTrace(
          error,
          StackTrace.current,
        );
    }
  }

  QueuedCaptureTicket _enqueueInternal({
    required CaptureDevelopmentJob job,
    Future<Object?> Function()? customTask,
  }) {
    _cancelledFrameIds.remove(job.frameId);
    final ticketId = 'ticket_${_nextSequence++}_${job.frameId}';
    final completer = Completer<QueuedCaptureTicket>();
    final initialTicket = QueuedCaptureTicket(
      ticketId: ticketId,
      frameId: job.frameId,
      queuedAt: DateTime.now().toUtc(),
      state: const QueuedDeveloping(),
      previewShimmerActive: true,
      whenCompleted: completer.future,
    );
    _ticketsById[ticketId] = initialTicket;
    _ticketController.add(initialTicket);
    _fifo.addLast(
      _PendingQueueEntry(
        ticket: initialTicket,
        job: job,
        completer: completer,
        customTask: customTask,
      ),
    );
    _scheduleDrain();
    return initialTicket;
  }

  void _scheduleDrain() {
    if (_draining || isPaused || _disposed || _fifo.isEmpty) {
      return;
    }
    _draining = true;
    scheduleMicrotask(() => unawaited(_drainFifo()));
  }

  Future<void> _drainFifo() async {
    try {
      while (_fifo.isNotEmpty && !_disposed) {
        while (isPaused && !_disposed) {
          final waiter = _resumeCompleter ??= Completer<void>();
          await waiter.future;
        }
        if (_disposed || _fifo.isEmpty) {
          break;
        }
        final entry = _fifo.removeFirst();
        if (_cancelledFrameIds.contains(entry.job.frameId)) {
          _completeEntry(entry, const QueuedCancelled());
          continue;
        }
        _activeEntryCount += 1;
        _activeEntries.add(entry);
        _activeJobPaths.addAll(entry.job.allOwnedPaths);
        final stopwatch = Stopwatch()..start();
        try {
          final custom = entry.customTask;
          final rawResult =
              custom != null ? await custom() : await _executor(entry.job);
          stopwatch.stop();
          if (_cancelledFrameIds.contains(entry.job.frameId)) {
            _completeEntry(entry, const QueuedCancelled());
          } else {
            final developed = rawResult is rust_capture.DevelopedCaptureFile
                ? rawResult
                : null;
            _completeEntry(
              entry,
              QueuedCompleted(
                outputJpegPath:
                    developed?.outputJpegPath ?? entry.job.outputJpegPath,
                outputDngPath: developed?.outputDngPath,
                developmentLatencyMs: stopwatch.elapsedMilliseconds,
                developedFile: developed,
                customResult: rawResult,
              ),
            );
          }
        } on Object catch (err) {
          stopwatch.stop();
          if (_cancelledFrameIds.contains(entry.job.frameId)) {
            _completeEntry(entry, const QueuedCancelled());
          } else {
            _completeEntry(entry, QueuedFailed(error: err));
          }
        } finally {
          _activeEntries.remove(entry);
          _activeJobPaths
            ..clear()
            ..addAll(
              _activeEntries.expand((active) => active.job.allOwnedPaths),
            );
          _activeEntryCount -= 1;
        }
      }
    } finally {
      _draining = false;
      if (!_disposed && !isPaused) {
        if (_fifo.isNotEmpty) {
          _scheduleDrain();
        } else if (_activeEntryCount == 0) {
          _notifyIdleListeners();
        }
      }
    }
  }

  void _notifyIdleListeners() {
    for (final listener in List<void Function()>.of(_idleListeners)) {
      listener();
    }
  }

  static QueuedCaptureTicket _buildDetachedTerminalTicket({
    required QueuedCaptureTicket base,
    required QueuedCaptureTicketState terminalState,
  }) {
    final strippedState = switch (terminalState) {
      QueuedCompleted(
        :final outputJpegPath,
        :final outputDngPath,
        :final developmentLatencyMs,
      ) =>
        QueuedCompleted(
          outputJpegPath: outputJpegPath,
          outputDngPath: outputDngPath,
          developmentLatencyMs: developmentLatencyMs,
        ),
      _ => terminalState,
    };
    final detachedCompleter = Completer<QueuedCaptureTicket>.sync();
    final detachedTicket = QueuedCaptureTicket(
      ticketId: base.ticketId,
      frameId: base.frameId,
      queuedAt: base.queuedAt,
      state: strippedState,
      previewShimmerActive: false,
      whenCompleted: detachedCompleter.future,
      readyForNextShot: base.readyForNextShot,
    );
    detachedCompleter.complete(detachedTicket);
    return detachedTicket;
  }

  void _completeEntry(
    _PendingQueueEntry entry,
    QueuedCaptureTicketState terminalState,
  ) {
    if (entry.completer.isCompleted) {
      return;
    }
    final terminalTicket = entry.ticket.copyWith(
      state: terminalState,
      previewShimmerActive: false,
    );
    if (!_disposed) {
      final storedTicket = _buildDetachedTerminalTicket(
        base: entry.ticket,
        terminalState: terminalState,
      );
      _ticketsById[storedTicket.ticketId] = storedTicket;
      _terminalTicketIds.addLast(storedTicket.ticketId);
      while (_terminalTicketIds.length > maxRetainedTerminalTickets) {
        final oldestId = _terminalTicketIds.removeFirst();
        _ticketsById.remove(oldestId);
      }
      if (!_ticketController.isClosed) {
        _ticketController.add(terminalTicket);
      }
    }
    entry.completer.complete(terminalTicket);
  }

  Future<void> dispose() async {
    _disposed = true;
    _explicitlyPaused = false;
    _systemPaused = false;
    final waiter = _resumeCompleter;
    _resumeCompleter = null;
    if (waiter != null && !waiter.isCompleted) {
      waiter.complete();
    }
    for (final active in _activeEntries) {
      if (!active.completer.isCompleted) {
        active.completer.complete(
          active.ticket.copyWith(
            state: const QueuedCancelled(),
            previewShimmerActive: false,
          ),
        );
      }
    }
    for (final pending in _fifo) {
      if (!pending.completer.isCompleted) {
        pending.completer.complete(
          pending.ticket.copyWith(
            state: const QueuedCancelled(),
            previewShimmerActive: false,
          ),
        );
      }
    }
    _idleListeners.clear();
    _fifo.clear();
    _activeEntries.clear();
    _activeJobPaths.clear();
    _cancelledFrameIds.clear();
    _terminalTicketIds.clear();
    _ticketsById.clear();
    await _ticketController.close();
  }

  static CaptureDevelopmentExecutor _defaultRustExecutor(
    FilmStockId? stockId,
    int jpegQuality,
  ) =>
      (job) {
        final recipe = job.recipe;
        final finishing = job.finishing;
        if (recipe == null || finishing == null) {
          throw StateError(
            'CaptureDevelopmentJob requires recipe and finishing when using the default Rust executor',
          );
        }
        return rust_capture.developCaptureFile(
          inputPath: job.inputPath,
          outputJpegPath: job.outputJpegPath,
          recipe: recipe,
          stockId: stockId,
          finishing: finishing,
          jpegQuality: jpegQuality,
        );
      };
}
