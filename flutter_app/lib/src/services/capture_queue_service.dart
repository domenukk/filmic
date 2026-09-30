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

/// Cohesive parameter bundle (`<= 5` fields) for a queued capture development job (`S6`).
final class CaptureDevelopmentJob {
  const CaptureDevelopmentJob({
    required this.frameId,
    required this.inputPath,
    required this.outputJpegPath,
    this.recipe,
    this.finishing,
  });

  final String frameId;
  final String inputPath;
  final String outputJpegPath;
  final FilmRecipe? recipe;
  final CaptureFinishing? finishing;
}

/// Lifecycle state of a capture ticket in [CaptureQueueService] (`S6`).
sealed class QueuedCaptureTicketState {
  const QueuedCaptureTicketState();
}

/// Ticket is queued or actively developing in the background Rust worker;
/// the roll tile renders a developing shimmer while the shutter stays unlocked.
final class QueuedDeveloping extends QueuedCaptureTicketState {
  const QueuedDeveloping();
}

/// Background Rust development completed and wrote the full-resolution JPEG.
final class QueuedCompleted extends QueuedCaptureTicketState {
  const QueuedCompleted({
    required this.outputJpegPath,
    required this.developmentLatencyMs,
    this.outputDngPath,
    this.developedFile,
  });

  final String outputJpegPath;
  final String? outputDngPath;
  final int developmentLatencyMs;
  final rust_capture.DevelopedCaptureFile? developedFile;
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

  /// Completes with the terminal [QueuedCaptureTicket] ([QueuedCompleted] or [QueuedFailed]).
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
  final Future<rust_capture.DevelopedCaptureFile?> Function()? customTask;
}

/// Non-blocking FIFO capture development queue (`S6`).
///
/// Immediately emits a [QueuedDeveloping] shimmer ticket (`readyForNextShot == true`
/// in `< 1 ms`) so the user can release the next shot while Rust `developCaptureFile`
/// runs asynchronously in the background.
class CaptureQueueService {
  CaptureQueueService({
    CaptureDevelopmentExecutor? executor,
    FilmStockId? defaultStockId,
    int jpegQuality = defaultQueuedJpegQuality,
  })  : _executor = executor ?? _defaultRustExecutor(defaultStockId, jpegQuality),
        _ticketController =
            StreamController<QueuedCaptureTicket>.broadcast(sync: true);

  final CaptureDevelopmentExecutor _executor;
  final StreamController<QueuedCaptureTicket> _ticketController;
  final Queue<_PendingQueueEntry> _fifo = Queue<_PendingQueueEntry>();
  final Map<String, QueuedCaptureTicket> _ticketsById =
      <String, QueuedCaptureTicket>{};
  int _nextSequence = 1;
  bool _draining = false;

  /// Stream of ticket state transitions ([QueuedDeveloping] -> [QueuedCompleted] / [QueuedFailed]).
  Stream<QueuedCaptureTicket> get ticketEvents => _ticketController.stream;

  /// Current snapshot of all tickets in insertion order.
  List<QueuedCaptureTicket> get tickets =>
      List<QueuedCaptureTicket>.unmodifiable(_ticketsById.values);

  /// Whether the shutter can immediately accept another capture (`< 1 ms` non-blocking queue).
  bool get isReadyForNextShot => true;

  bool get readyForNextShot => true;

  /// Enqueues [job] for asynchronous background development and immediately
  /// returns a [QueuedDeveloping] shimmer ticket (`readyForNextShot == true`).
  QueuedCaptureTicket enqueueCaptureDevelopment({
    required CaptureDevelopmentJob job,
    Future<rust_capture.DevelopedCaptureFile?> Function()? developTask,
  }) {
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
        customTask: developTask,
      ),
    );
    _scheduleDrain();
    return initialTicket;
  }

  void _scheduleDrain() {
    if (_draining) {
      return;
    }
    _draining = true;
    unawaited(_drainFifo());
  }

  Future<void> _drainFifo() async {
    try {
      while (_fifo.isNotEmpty) {
        final entry = _fifo.removeFirst();
        final stopwatch = Stopwatch()..start();
        try {
          final custom = entry.customTask;
          final developed =
              custom != null ? await custom() : await _executor(entry.job);
          stopwatch.stop();
          final completedTicket = entry.ticket.copyWith(
            state: QueuedCompleted(
              outputJpegPath:
                  developed?.outputJpegPath ?? entry.job.outputJpegPath,
              outputDngPath: developed?.outputDngPath,
              developmentLatencyMs: stopwatch.elapsedMilliseconds,
              developedFile: developed,
            ),
            previewShimmerActive: false,
          );
          _ticketsById[completedTicket.ticketId] = completedTicket;
          _ticketController.add(completedTicket);
          entry.completer.complete(completedTicket);
        } on Object catch (err) {
          stopwatch.stop();
          final failedTicket = entry.ticket.copyWith(
            state: QueuedFailed(error: err),
            previewShimmerActive: false,
          );
          _ticketsById[failedTicket.ticketId] = failedTicket;
          _ticketController.add(failedTicket);
          entry.completer.complete(failedTicket);
        }
      }
    } finally {
      _draining = false;
    }
  }

  Future<void> dispose() async {
    _fifo.clear();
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
