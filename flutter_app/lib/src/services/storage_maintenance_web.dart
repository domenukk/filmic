import '../core/models/camera_state.dart';
import 'filmic_recipe_io_web.dart';
import 'storage_locations.dart';

Future<RollStorageBreakdown> computePlatformStorageBreakdown({
  required StorageLocations locations,
  required List<CapturedFrameRecord> activePhotos,
  required List<CapturedFrameRecord> trashedPhotos,
  required List<VideoRollItem> activeVideos,
  required List<VideoRollItem> trashedVideos,
}) async {
  final allPhotos = <CapturedFrameRecord>[
    ...activePhotos,
    ...trashedPhotos,
  ];
  final rawNegativesBytes = computeDeduplicatedRawNegativeBytes(allPhotos);
  var developedPhotosBytes = 0;
  for (final frame in allPhotos) {
    developedPhotosBytes += frame.developed.developedSizeBytes +
        frame.developed.previewBmpBytes.length;
  }
  final allClips = <VideoRollItem>[...activeVideos, ...trashedVideos];
  var videoClipsBytes = await persistedWebVideoClipBytes(
    allClips.map((c) => c.id),
  );
  for (final clip in allClips) {
    videoClipsBytes += clip.posterBmpBytes.length;
  }
  return RollStorageBreakdown(
    rawNegativesBytes: rawNegativesBytes,
    developedPhotosBytes: developedPhotosBytes,
    videoClipsBytes: videoClipsBytes,
    tempAndCacheBytes: cachedWebExportBlobBytes(),
  );
}

Future<int> reclaimPlatformRollPrunedNegatives({
  required String rollDirPath,
  Set<String> protectedPaths = const <String>{},
}) async =>
    0;

Future<int> clearPlatformTemporaryAndExportCaches({
  required StorageLocations locations,
  Set<String> protectedPaths = const <String>{},
}) async =>
    clearCachedWebExportBlobs();

Future<void> cleanupPlatformShareStaging() async {
  clearCachedWebExportBlobs();
}
