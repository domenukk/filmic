import '../core/models/camera_state.dart';
import 'storage_locations.dart';
import 'storage_maintenance_io.dart'
    if (dart.library.js_interop) 'storage_maintenance_web.dart' as platform;

/// Computes on-disk (or best-effort IndexedDB) storage breakdown and clears
/// temporary capture, video staging, share staging, pruned RAW staging, and
/// private export caches.
abstract final class StorageMaintenanceService {
  static Future<RollStorageBreakdown> computeBreakdown({
    required StorageLocations locations,
    required List<CapturedFrameRecord> activePhotos,
    required List<CapturedFrameRecord> trashedPhotos,
    required List<VideoRollItem> activeVideos,
    required List<VideoRollItem> trashedVideos,
  }) =>
      platform.computePlatformStorageBreakdown(
        locations: locations,
        activePhotos: activePhotos,
        trashedPhotos: trashedPhotos,
        activeVideos: activeVideos,
        trashedVideos: trashedVideos,
      );

  static Future<int> reclaimPrunedNegatives({
    required String rollDirPath,
    Set<String> protectedPaths = const <String>{},
  }) =>
      platform.reclaimPlatformRollPrunedNegatives(
        rollDirPath: rollDirPath,
        protectedPaths: protectedPaths,
      );

  static Future<int> clearTemporaryAndExportCaches({
    required StorageLocations locations,
    Set<String> protectedPaths = const <String>{},
  }) =>
      platform.clearPlatformTemporaryAndExportCaches(
        locations: locations,
        protectedPaths: protectedPaths,
      );

  static Future<void> cleanupStaleShareStaging() =>
      platform.cleanupPlatformShareStaging();
}
