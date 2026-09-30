import 'dart:async';
import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../core/constants/storage_constants.dart';
import 'storage_locations.dart';

/// The IndexedDB database opened by [resolvePlatformStorageLocations].
IndexedDbMirror? _openedMirror;

/// Returns the opened IndexedDB database or throws if storage was never resolved.
IndexedDbMirror requireIndexedDbMirror() {
  final mirror = _openedMirror;
  if (mirror == null) {
    throw StateError(
      'IndexedDB storage is not open. Call resolveStorageLocations() before '
      'using recipe or roll storage on the web.',
    );
  }
  return mirror;
}

/// Opens the Filmic IndexedDB database and returns store names as the web
/// storage locations. Only the small recipes store is mirrored in memory; the
/// roll store is read and written per key.
Future<StorageLocations> resolvePlatformStorageLocations() async {
  _openedMirror = await IndexedDbMirror.open(
    mirroredStores: const <String>[StorageConstants.recipesLocationName],
    directStores: const <String>[StorageConstants.rollLocationName],
  );
  return const StorageLocations(
    recipesDir: StorageConstants.recipesLocationName,
    exportsDir: StorageConstants.exportsLocationName,
    rollDir: StorageConstants.rollLocationName,
  );
}

/// Filmic's IndexedDB database.
///
/// Mirrored stores (recipes: a few KB each) are loaded once at startup and
/// read synchronously from memory; writes update memory immediately and are
/// persisted in the background, a failed write is reported through
/// [FlutterError.reportError]. Direct stores (the roll, with full-resolution
/// frames) are never loaded wholesale: every read and write is an awaited
/// IndexedDB request.
final class IndexedDbMirror {
  IndexedDbMirror._(this._database, this._mirrored, this._direct);

  final web.IDBDatabase _database;
  final Map<String, Map<String, Uint8List>> _mirrored;
  final Set<String> _direct;

  /// Opens (and on first run creates) the Filmic database, loading only
  /// [mirroredStores] into memory.
  static Future<IndexedDbMirror> open({
    required List<String> mirroredStores,
    required List<String> directStores,
  }) async {
    final request = web.window.indexedDB.open(
      StorageConstants.indexedDbDatabaseName,
      StorageConstants.indexedDbSchemaVersion,
    );
    request.onupgradeneeded = ((web.Event _) {
      final database = request.result! as web.IDBDatabase;
      for (final name in <String>[...mirroredStores, ...directStores]) {
        if (!database.objectStoreNames.contains(name)) {
          database.createObjectStore(name);
        }
      }
    }).toJS;
    final database = (await _awaitRequest(request))! as web.IDBDatabase;
    final mirrored = <String, Map<String, Uint8List>>{};
    for (final name in mirroredStores) {
      mirrored[name] = await _loadStore(database, name);
    }
    return IndexedDbMirror._(database, mirrored, directStores.toSet());
  }

  /// Snapshot of every key/value pair in the mirrored [store].
  Map<String, Uint8List> entries(String store) =>
      Map<String, Uint8List>.unmodifiable(_requireMirrored(store));

  /// Value stored under [key] in the mirrored [store], or `null` when absent.
  Uint8List? read(String store, String key) => _requireMirrored(store)[key];

  /// Stores [value] under [key] in the mirrored [store] and persists it.
  void put(String store, String key, Uint8List value) {
    _requireMirrored(store)[key] = value;
    _reportFailure(
      _objectStore(store, StorageConstants.indexedDbReadWrite)
          .put(value.toJS, key.toJS),
      store,
      key,
    );
  }

  /// Removes [key] from the mirrored [store]; returns whether it existed.
  bool delete(String store, String key) {
    final existed = _requireMirrored(store).remove(key) != null;
    if (existed) {
      _reportFailure(
        _objectStore(store, StorageConstants.indexedDbReadWrite)
            .delete(key.toJS),
        store,
        key,
      );
    }
    return existed;
  }

  /// Reads [key] from the direct [store]; `null` when absent.
  Future<Uint8List?> fetch(String store, String key) async {
    final result = await _awaitRequest(
      _objectStore(_requireDirect(store), StorageConstants.indexedDbReadOnly)
          .get(key.toJS),
    );
    return result == null ? null : (result as JSUint8Array).toDart;
  }

  /// Whether [key] exists in the direct [store], without reading its value.
  Future<bool> contains(String store, String key) async {
    final result = await _awaitRequest(
      _objectStore(_requireDirect(store), StorageConstants.indexedDbReadOnly)
          .count(key.toJS),
    );
    return (result! as JSNumber).toDartInt > 0;
  }

  /// Writes [value] under [key] in the direct [store]; completes once the
  /// transaction has committed.
  Future<void> store(String store, String key, Uint8List value) {
    final transaction = _database.transaction(
      _requireDirect(store).toJS,
      StorageConstants.indexedDbReadWrite,
    );
    transaction.objectStore(store).put(value.toJS, key.toJS);
    return _awaitTransaction(transaction);
  }

  /// Moves the value under [fromKey] to [toKey] in the direct [store] in one
  /// transaction; throws when [fromKey] does not exist.
  Future<void> relocate(String store, String fromKey, String toKey) async {
    final value = await fetch(store, fromKey);
    if (value == null) {
      throw StateError('IndexedDB key "$fromKey" in "$store" does not exist');
    }
    final transaction = _database.transaction(
      store.toJS,
      StorageConstants.indexedDbReadWrite,
    );
    final objectStore = transaction.objectStore(store);
    objectStore.put(value.toJS, toKey.toJS);
    objectStore.delete(fromKey.toJS);
    await _awaitTransaction(transaction);
  }

  /// Every key of the direct [store].
  Future<List<String>> keys(String store) async {
    final result = await _awaitRequest(
      _objectStore(_requireDirect(store), StorageConstants.indexedDbReadOnly)
          .getAllKeys(),
    );
    return <String>[
      for (final key in (result! as JSArray<JSString>).toDart) key.toDart,
    ];
  }

  web.IDBObjectStore _objectStore(String store, String mode) =>
      _database.transaction(store.toJS, mode).objectStore(store);

  Map<String, Uint8List> _requireMirrored(String store) {
    final values = _mirrored[store];
    if (values == null) {
      throw StateError('IndexedDB object store "$store" is not mirrored');
    }
    return values;
  }

  String _requireDirect(String store) {
    if (!_direct.contains(store)) {
      throw StateError('IndexedDB object store "$store" was not opened');
    }
    return store;
  }

  static void _reportFailure(web.IDBRequest request, String store, String key) {
    unawaited(
      _awaitRequest(request).then(
        (JSAny? _) {},
        onError: (Object error, StackTrace stack) => FlutterError.reportError(
          FlutterErrorDetails(
            exception: error,
            stack: stack,
            library: StorageConstants.indexedDbDatabaseName,
            context: ErrorDescription('while persisting "$key" in "$store"'),
          ),
        ),
      ),
    );
  }

  static Future<Map<String, Uint8List>> _loadStore(
    web.IDBDatabase database,
    String name,
  ) async {
    final store = database
        .transaction(name.toJS, StorageConstants.indexedDbReadOnly)
        .objectStore(name);
    final keysRequest = store.getAllKeys();
    final valuesRequest = store.getAll();
    final keys = (await _awaitRequest(keysRequest))! as JSArray<JSString>;
    final values =
        (await _awaitRequest(valuesRequest))! as JSArray<JSUint8Array>;
    final keyList = keys.toDart;
    final valueList = values.toDart;
    if (keyList.length != valueList.length) {
      throw StateError(
        'IndexedDB store "$name" returned ${keyList.length} keys but '
        '${valueList.length} values',
      );
    }
    return <String, Uint8List>{
      for (var i = 0; i < keyList.length; i++)
        keyList[i].toDart: valueList[i].toDart,
    };
  }

  static Future<JSAny?> _awaitRequest(web.IDBRequest request) {
    final completer = Completer<JSAny?>();
    request.onsuccess = ((web.Event _) {
      completer.complete(request.result);
    }).toJS;
    request.onerror = ((web.Event _) {
      completer.completeError(
        StateError('IndexedDB request failed: ${request.error?.message}'),
      );
    }).toJS;
    return completer.future;
  }

  static Future<void> _awaitTransaction(web.IDBTransaction transaction) {
    final completer = Completer<void>();
    transaction.oncomplete = ((web.Event _) {
      completer.complete();
    }).toJS;
    void fail(web.Event _) {
      if (!completer.isCompleted) {
        completer.completeError(
          StateError(
            'IndexedDB transaction failed: ${transaction.error?.message}',
          ),
        );
      }
    }

    transaction.onerror = fail.toJS;
    transaction.onabort = fail.toJS;
    return completer.future;
  }
}
