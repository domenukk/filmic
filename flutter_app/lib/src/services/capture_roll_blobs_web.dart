import 'dart:typed_data';

import '../core/constants/storage_constants.dart';
import 'capture_roll_blobs.dart';
import 'storage_locations_web.dart';

/// Web roll storage: entries of the IndexedDB object store named [rollStore],
/// read and written per key.
CaptureRollBlobs openPlatformCaptureRollBlobs(String rollStore) =>
    _IndexedDbCaptureRollBlobs(requireIndexedDbMirror(), rollStore);

final class _IndexedDbCaptureRollBlobs implements CaptureRollBlobs {
  const _IndexedDbCaptureRollBlobs(this._database, this._store);

  final IndexedDbMirror _database;
  final String _store;

  @override
  Future<Uint8List?> read(String key) => _database.fetch(_store, key);

  @override
  Future<bool> exists(String key) => _database.contains(_store, key);

  @override
  Future<void> write(String key, Uint8List bytes) =>
      _database.store(_store, key, bytes);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _database.relocate(_store, fromKey, toKey);

  @override
  Future<void> delete(String key) {
    final prefix =
        '${StorageConstants.indexedDbLocationPrefix}$_store${StorageConstants.rollKeySeparator}';
    final normalized =
        key.startsWith(prefix) ? key.substring(prefix.length) : key;
    if (normalized.isEmpty) {
      return Future<void>.value();
    }
    return _database.removeDirect(_store, normalized);
  }

  @override
  Future<Set<String>> topLevelNames() async => <String>{
        for (final key in await _database.keys(_store))
          key.split(StorageConstants.rollKeySeparator).first,
      };

  @override
  String describe(String key) =>
      '${StorageConstants.indexedDbLocationPrefix}$_store'
      '${StorageConstants.rollKeySeparator}$key';
}
