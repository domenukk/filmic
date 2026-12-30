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

  String _resolvePath(String key) => key
      .split(StorageConstants.rollKeySeparator)
      .fold(_rollDir, joinStoragePath);

  File _fileFor(String key) => File(_resolvePath(key));

  static bool get _isFlutterTest =>
      Platform.environment['FLUTTER_TEST'] == 'true';

  @override
  Future<Uint8List?> read(String key) {
    final file = _fileFor(key);
    if (_isFlutterTest) {
      if (!file.existsSync()) {
        return SynchronousFuture<Uint8List?>(null);
      }
      return SynchronousFuture<Uint8List?>(file.readAsBytesSync());
    }
    return _readAsync(file);
  }

  static Future<Uint8List?> _readAsync(File file) async {
    if (!await file.exists()) {
      return null;
    }
    return file.readAsBytes();
  }

  @override
  Future<bool> exists(String key) {
    final file = _fileFor(key);
    if (_isFlutterTest) {
      return SynchronousFuture<bool>(file.existsSync());
    }
    return file.exists();
  }

  @override
  Future<void> write(String key, Uint8List bytes) {
    if (_isFlutterTest) {
      writeFileAtomically(_fileFor(key), bytes);
      return SynchronousFuture<void>(null);
    }
    return writeFileAtomicallyAsync(_fileFor(key), bytes);
  }

  @override
  Future<void> move(String fromKey, String toKey) {
    if (_isFlutterTest) {
      _fileFor(fromKey).renameSync(_fileFor(toKey).path);
      return SynchronousFuture<void>(null);
    }
    return _fileFor(fromKey).rename(_fileFor(toKey).path).then<void>((_) {});
  }

  @override
  Future<void> delete(String key) {
    if (key.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final isAbs = File(key).isAbsolute;
    final path = isAbs ? key : _resolvePath(key);
    if (path == _rollDir) {
      return SynchronousFuture<void>(null);
    }
    final isInsideRollDir = !isAbs || path.startsWith(_rollDir);
    if (_isFlutterTest) {
      _deleteSync(path, isInsideRollDir: isInsideRollDir);
      return SynchronousFuture<void>(null);
    }
    return _deleteAsync(path, isInsideRollDir: isInsideRollDir);
  }

  void _pruneEmptyParentsSync(Directory dir) {
    var current = dir;
    while (current.path != _rollDir &&
        current.path.startsWith(_rollDir) &&
        current.existsSync() &&
        current.listSync(followLinks: false).isEmpty) {
      try {
        current.deleteSync();
      } on FileSystemException catch (err) {
        debugPrint(
          'CaptureRollBlobsIo: skipped pruning non-empty dir ${current.path}: $err',
        );
        break;
      }
      current = current.parent;
    }
  }

  Future<void> _pruneEmptyParentsAsync(Directory dir) async {
    var current = dir;
    while (current.path != _rollDir &&
        current.path.startsWith(_rollDir) &&
        await current.exists()) {
      final remaining = await current.list(followLinks: false).toList();
      if (remaining.isNotEmpty) {
        break;
      }
      try {
        await current.delete();
      } on FileSystemException catch (err) {
        debugPrint(
          'CaptureRollBlobsIo: skipped pruning non-empty dir ${current.path}: $err',
        );
        break;
      }
      current = current.parent;
    }
  }

  void _deleteSync(String path, {required bool isInsideRollDir}) {
    final entityType = FileSystemEntity.typeSync(path, followLinks: false);
    if (entityType == FileSystemEntityType.notFound) {
      return;
    }
    if (entityType == FileSystemEntityType.directory) {
      if (isInsideRollDir) {
        final dir = Directory(path);
        dir.deleteSync(recursive: true);
        _pruneEmptyParentsSync(dir.parent);
      }
      return;
    }
    final file = File(path);
    file.deleteSync();
    if (!isInsideRollDir) {
      return;
    }
    _pruneEmptyParentsSync(file.parent);
  }

  Future<void> _deleteAsync(
    String path, {
    required bool isInsideRollDir,
  }) async {
    final entityType = await FileSystemEntity.type(path, followLinks: false);
    if (entityType == FileSystemEntityType.notFound) {
      return;
    }
    if (entityType == FileSystemEntityType.directory) {
      if (isInsideRollDir) {
        final dir = Directory(path);
        await dir.delete(recursive: true);
        await _pruneEmptyParentsAsync(dir.parent);
      }
      return;
    }
    final file = File(path);
    await file.delete();
    if (!isInsideRollDir) {
      return;
    }
    await _pruneEmptyParentsAsync(file.parent);
  }

  @override
  String describe(String key) => _fileFor(key).path;

  @override
  Future<Set<String>> topLevelNames() {
    if (_isFlutterTest) {
      return SynchronousFuture<Set<String>>(<String>{
        for (final entity in Directory(_rollDir).listSync())
          entity.uri.pathSegments.lastWhere((segment) => segment.isNotEmpty),
      });
    }
    return _topLevelNamesAsync();
  }

  Future<Set<String>> _topLevelNamesAsync() async {
    final dir = Directory(_rollDir);
    if (!await dir.exists()) {
      return const <String>{};
    }
    final entities = await dir.list().toList();
    return <String>{
      for (final entity in entities)
        entity.uri.pathSegments.lastWhere((segment) => segment.isNotEmpty),
    };
  }
}
