import 'dart:io';

import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/rust/api/gpu_cache.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/gpu_cache_location.dart';
import 'package:filmic/src/services/gpu_cache_location_io.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter_test/flutter_test.dart';

const String _tempDirPrefix = 'filmic_gpu_cache_';
const String _relativeCacheRoot = 'relative-gpu-cache-root';
const String _emptyCacheDir = '';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  test('the engine creates its GPU cache directory below the cache root', () {
    final cacheRoot = Directory.systemTemp.createTempSync(_tempDirPrefix);
    addTearDown(() => cacheRoot.deleteSync(recursive: true));

    configureGpuCacheUnder(cacheRoot.path);

    final gpuCacheDir = Directory(
      joinStoragePath(cacheRoot.path, StorageConstants.gpuCacheLocationName),
    );
    expect(gpuCacheDir.existsSync(), isTrue);
  });

  test('the engine rejects an empty cache directory', () {
    expect(
      () => configureGpuCacheDir(dir: _emptyCacheDir),
      throwsA(isA<String>()),
    );
  });

  test('the engine rejects a relative cache root without creating it', () {
    expect(
      () => configureGpuCacheUnder(_relativeCacheRoot),
      throwsA(isA<String>()),
    );
    expect(Directory(_relativeCacheRoot).existsSync(), isFalse);
  });

  test('configurePersistentGpuCache completes without error', () async {
    await expectLater(configurePersistentGpuCache(), completes);
  });
}
