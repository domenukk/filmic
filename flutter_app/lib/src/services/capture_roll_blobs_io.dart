import 'dart:io';

import 'package:flutter/foundation.dart';

import '../core/constants/storage_constants.dart';
import 'capture_roll_blobs.dart';
import 'storage_locations_io.dart';

/// Native roll storage: one file per key below [rollDir].
CaptureRollBlobs openPlatformCaptureRollBlobs(String rollDir) =>
    _FileCaptureRollBlobs(rollDir);

final class _FileCaptureRollBlobs implements CaptureRollBlobs {
  const _FileCaptureRollBlobs(this._rollDir);

  final String _rollDir;

  File _fileFor(String key) => File(
        key
            .split(StorageConstants.rollKeySeparator)
            .fold(_rollDir, joinStoragePath),
      );

  @override
  Future<Uint8List?> read(String key) {
    final file = _fileFor(key);
    if (!file.existsSync()) {
      return SynchronousFuture<Uint8List?>(null);
    }
    return SynchronousFuture<Uint8List?>(file.readAsBytesSync());
  }

  @override
  Future<bool> exists(String key) =>
      SynchronousFuture<bool>(_fileFor(key).existsSync());

  @override
  Future<void> write(String key, Uint8List bytes) {
    writeFileAtomically(_fileFor(key), bytes);
    return SynchronousFuture<void>(null);
  }

  @override
  Future<void> move(String fromKey, String toKey) {
    _fileFor(fromKey).renameSync(_fileFor(toKey).path);
    return SynchronousFuture<void>(null);
  }

  @override
  String describe(String key) => _fileFor(key).path;

  @override
  Future<Set<String>> topLevelNames() => SynchronousFuture<Set<String>>(<String>{
        for (final entity in Directory(_rollDir).listSync())
          entity.uri.pathSegments.lastWhere((segment) => segment.isNotEmpty),
      });
}
