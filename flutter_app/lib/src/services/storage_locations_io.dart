import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../core/constants/storage_constants.dart';
import 'storage_locations.dart';

/// Resolves Filmic's storage directories inside the app's real storage:
/// recipes and the roll live in the application-support directory, exports in
/// the user's documents directory. Every directory is created up front so a
/// missing or read-only location fails at startup instead of at capture time.
Future<StorageLocations> resolvePlatformStorageLocations() async {
  final support = await getApplicationSupportDirectory();
  final documents = await getApplicationDocumentsDirectory();
  return createStorageLocationsUnder(
    supportDir: support.path,
    documentsDir: documents.path,
  );
}

/// Builds and creates the Filmic storage layout under explicit roots.
///
/// Used by [resolvePlatformStorageLocations] with `path_provider` roots and by
/// tests with temporary directories, so both exercise the same layout.
StorageLocations createStorageLocationsUnder({
  required String supportDir,
  required String documentsDir,
}) {
  final locations = StorageLocations(
    recipesDir: joinStoragePath(
      supportDir,
      StorageConstants.recipesLocationName,
    ),
    exportsDir: joinStoragePath(
      documentsDir,
      StorageConstants.exportsLocationName,
    ),
    rollDir: joinStoragePath(supportDir, StorageConstants.rollLocationName),
  );
  for (final path in <String>[
    locations.recipesDir,
    locations.exportsDir,
    locations.rollDir,
  ]) {
    Directory(path).createSync(recursive: true);
  }
  return locations;
}

/// Joins a directory and a child name with the platform path separator,
/// normalizing any redundant leading or trailing separators.
String joinStoragePath(String directory, String child) {
  var dir = directory;
  while (dir.length > 1 && (dir.endsWith('/') || dir.endsWith(r'\'))) {
    dir = dir.substring(0, dir.length - 1);
  }
  var ch = child;
  while (ch.startsWith('/') || ch.startsWith(r'\')) {
    ch = ch.substring(1);
  }
  if (dir.isEmpty) {
    return ch;
  }
  if (dir == '/' || dir == r'\') {
    return '$dir$ch';
  }
  return '$dir${Platform.pathSeparator}$ch';
}

void _retryWindowsSync(void Function() action) {
  for (
    var attempt = 0;
    attempt < StorageConstants.windowsFileOpRetries;
    attempt++
  ) {
    try {
      action();
      return;
    } on FileSystemException {
      if (attempt == StorageConstants.windowsFileOpRetries - 1) {
        rethrow;
      }
      sleep(StorageConstants.windowsFileOpRetryDelay);
    }
  }
}

Future<void> _retryWindowsAsync(Future<void> Function() action) async {
  for (
    var attempt = 0;
    attempt < StorageConstants.windowsFileOpRetries;
    attempt++
  ) {
    try {
      await action();
      return;
    } on FileSystemException {
      if (attempt == StorageConstants.windowsFileOpRetries - 1) {
        rethrow;
      }
      await Future<void>.delayed(StorageConstants.windowsFileOpRetryDelay);
    }
  }
}

/// Writes [bytes] to [target] atomically: the data goes to a sibling temp file
/// that is flushed and then renamed over the target, so a crash mid-write
/// never leaves a truncated file behind.
void writeFileAtomically(File target, List<int> bytes) {
  target.parent.createSync(recursive: true);
  final temp = _atomicTempFile(target);
  try {
    temp.writeAsBytesSync(bytes, flush: true);
    if (Platform.isWindows && target.existsSync()) {
      _retryWindowsSync(target.deleteSync);
    }
    _retryWindowsSync(() => temp.renameSync(target.path));
  } on Object catch (err, st) {
    debugPrint('StorageLocationsIo: writeFileAtomically failed: $err\n$st');
    if (temp.existsSync()) {
      try {
        temp.deleteSync();
      } on Object catch (cleanupErr, cleanupSt) {
        debugPrint(
          'StorageLocationsIo: failed to cleanup temp file ${temp.path}: $cleanupErr\n$cleanupSt',
        );
      }
    }
    throw FileSystemException(
      'writeFileAtomically failed for ${target.path}: $err',
      target.path,
    );
  }
}

/// Tracks in-flight atomic writes per canonical file path so concurrent async
/// writes to the same destination do not collide on OS-level file replacement locks.
final Map<String, Future<void>> _inFlightFileWrites = <String, Future<void>>{};

/// Asynchronous [writeFileAtomically] for large files (roll frames, exports)
/// written from the UI isolate.
Future<void> writeFileAtomicallyAsync(File target, List<int> bytes) {
  final key = target.absolute.path;
  final previous = _inFlightFileWrites[key] ?? Future<void>.value();
  final completer = Completer<void>();
  _inFlightFileWrites[key] = completer.future;

  previous
      .catchError((Object err) {
        debugPrint(
          'StorageLocationsIo: prior queued write failed for $key: $err',
        );
      })
      .then((_) async {
        try {
          await _writeFileAtomicallyAsyncImpl(target, bytes);
          completer.complete();
        } catch (e, st) {
          completer.completeError(e, st);
        } finally {
          if (identical(_inFlightFileWrites[key], completer.future)) {
            _inFlightFileWrites.remove(key);
          }
        }
      });

  return completer.future;
}

Future<void> _writeFileAtomicallyAsyncImpl(File target, List<int> bytes) async {
  await target.parent.create(recursive: true);
  final temp = _atomicTempFile(target);
  try {
    await temp.writeAsBytes(bytes, flush: true);
    if (Platform.isWindows && await target.exists()) {
      await _retryWindowsAsync(() async {
        await target.delete();
      });
    }
    await _retryWindowsAsync(() async {
      await temp.rename(target.path);
    });
  } on Object catch (err, st) {
    debugPrint(
      'StorageLocationsIo: writeFileAtomicallyAsync failed: $err\n$st',
    );
    if (await temp.exists()) {
      try {
        await temp.delete();
      } on Object catch (cleanupErr, cleanupSt) {
        debugPrint(
          'StorageLocationsIo: failed to cleanup temp file ${temp.path}: $cleanupErr\n$cleanupSt',
        );
      }
    }
    throw FileSystemException(
      'writeFileAtomicallyAsync failed for ${target.path}: $err',
      target.path,
    );
  }
}

/// Monotonic per-process counter making every in-flight temp file unique, so two
/// overlapping writes to the same target (e.g. back-to-back video roll persists
/// rewriting `poster.bmp`) never rename each other's temp file away.
int _atomicTempSequence = 0;

File _atomicTempFile(File target) => File(
  '${target.path}.$pid.${_atomicTempSequence++}'
  '${StorageConstants.atomicWriteTempSuffix}',
);

/// Retained callback slot for cross-platform wiring & Dart VM lifecycle tests.
/// Native IO uses filesystem error reporting rather than browser IndexedDB.
void Function(String message)? _webStorageQuotaExceededHandler;

/// Registers a UI-facing callback for browser storage quota exhaustion notifications.
void setWebStorageQuotaExceededHandler(void Function(String message)? handler) {
  _webStorageQuotaExceededHandler = handler;
}

/// Clears [handler] only if it is still the registered quota-exceeded callback.
void clearWebStorageQuotaExceededHandlerIfMatches(
  void Function(String message) handler,
) {
  if (identical(_webStorageQuotaExceededHandler, handler)) {
    _webStorageQuotaExceededHandler = null;
  }
}

/// Triggers the currently registered quota-exceeded callback from tests.
void notifyWebStorageQuotaExceededForTest(String message) {
  _webStorageQuotaExceededHandler?.call(message);
}
