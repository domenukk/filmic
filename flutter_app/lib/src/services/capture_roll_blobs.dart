import 'dart:typed_data';

import 'capture_roll_blobs_io.dart'
    if (dart.library.js_interop) 'capture_roll_blobs_web.dart'
    as platform;
import 'storage_locations.dart';

/// Byte storage under the roll location, addressed by `/`-separated keys
/// such as `FRM-0001/developed.jpg`.
///
/// Every operation is asynchronous so full-resolution files never block the
/// UI isolate. Native: files below `StorageLocations.rollDir`, written
/// atomically (temp file + rename). Web: entries of the `roll` IndexedDB
/// object store, read and written per key (never mirrored in memory).
abstract interface class CaptureRollBlobs {
  /// Bytes stored under [key], or `null` when nothing is stored there.
  /// Read failures other than absence throw.
  Future<Uint8List?> read(String key);

  /// Whether a value is stored under [key], without reading it.
  Future<bool> exists(String key);

  /// Stores [bytes] under [key], replacing any previous value atomically.
  Future<void> write(String key, Uint8List bytes);

  /// Moves the value under [fromKey] to [toKey] without altering its bytes.
  Future<void> move(String fromKey, String toKey);

  /// Permanently removes the value (or frame directory) at [key] if present.
  Future<void> delete(String key);

  /// Human-readable location of [key] (absolute path or IndexedDB key).
  String describe(String key);

  /// Names of the entries directly below the roll location (frame folders
  /// and the index), including folders no index entry refers to.
  Future<Set<String>> topLevelNames();
}

/// Opens the platform roll storage below [locations].
CaptureRollBlobs openCaptureRollBlobs(StorageLocations locations) =>
    platform.openPlatformCaptureRollBlobs(locations.rollDir);
