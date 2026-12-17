import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../core/constants/storage_constants.dart';
import '../rust/api/gpu_cache.dart' as rust_gpu_cache;
import 'storage_locations_io.dart';

/// Hands `<platform cache directory>/gpu-compute` to the engine.
Future<void> configurePlatformGpuCache() async {
  try {
    final cacheRoot = await getApplicationCacheDirectory();
    configureGpuCacheUnder(cacheRoot.path);
  } on Object catch (err, st) {
    debugPrint(
      'GpuCacheLocation: GPU kernels will recompile on every launch: $err\n$st',
    );
  }
}

/// Points the engine's GPU caches at `<cacheRoot>/gpu-compute`.
///
/// Throws the engine's error message when the directory is relative or cannot
/// be created.
void configureGpuCacheUnder(String cacheRoot) {
  rust_gpu_cache.configureGpuCacheDir(
    dir: joinStoragePath(cacheRoot, StorageConstants.gpuCacheLocationName),
  );
}
