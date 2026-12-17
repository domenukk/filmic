import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/models/camera_state.dart';
import 'media_metadata_scrubber.dart';
import 'native_rust_offload.dart';
import 'storage_locations.dart';
import 'storage_locations_io.dart';

const String _flutterTestEnvKey = 'FLUTTER_TEST';
const String _cubeFileExtension = '.cube';

String _normalizePath(String path) {
  var normalized = path.trim().replaceAll(r'\', '/');
  while (normalized.length > 1 && normalized.endsWith('/')) {
    normalized = normalized.substring(0, normalized.length - 1);
  }
  return normalized;
}

bool _isSameOrInside(String candidateNorm, String dirNorm) =>
    dirNorm.isNotEmpty &&
    (candidateNorm == dirNorm || candidateNorm.startsWith('$dirNorm/'));

Future<List<Directory>> _collectCacheDirectories(
  StorageLocations locations,
) async {
  final systemTempNorm = _normalizePath(Directory.systemTemp.path);
  final seen = <String>{};
  final result = <Directory>[];

  void addCandidate(String path) {
    final norm = _normalizePath(path);
    if (norm.isEmpty || norm == systemTempNorm) {
      return;
    }
    final rollNorm = _normalizePath(locations.rollDir);
    final recipesNorm = _normalizePath(locations.recipesDir);
    if (_isSameOrInside(norm, rollNorm) || _isSameOrInside(norm, recipesNorm)) {
      return;
    }
    if (seen.add(norm)) {
      result.add(Directory(path));
    }
  }

  addCandidate(locations.exportsDir);
  if (Platform.environment[_flutterTestEnvKey] != 'true') {
    addCandidate(
      joinStoragePath(
        Directory.systemTemp.path,
        StorageConstants.shareStagingSubdir,
      ),
    );
    addCandidate(
      joinStoragePath(
        Directory.systemTemp.path,
        StorageConstants.videoCapturesTempSubdir,
      ),
    );
  }

  final rollDir = Directory(locations.rollDir);
  final supportRoot = rollDir.parent;
  final supportNorm = _normalizePath(supportRoot.path);
  if (supportNorm != systemTempNorm) {
    addCandidate(
      joinStoragePath(supportRoot.path, StorageConstants.capturesCacheSubdir),
    );
    addCandidate(
      joinStoragePath(
        supportRoot.path,
        StorageConstants.videoCapturesTempSubdir,
      ),
    );
    final supportCache = joinStoragePath(
      supportRoot.path,
      StorageConstants.cacheSubdirName,
    );
    addCandidate(
      joinStoragePath(supportCache, StorageConstants.capturesCacheSubdir),
    );
    addCandidate(
      joinStoragePath(supportCache, StorageConstants.videoCapturesTempSubdir),
    );

    final appDataRoot = supportRoot.parent;
    final appDataNorm = _normalizePath(appDataRoot.path);
    if (appDataNorm != systemTempNorm && appDataNorm != supportNorm) {
      final appCache = joinStoragePath(
        appDataRoot.path,
        StorageConstants.cacheSubdirName,
      );
      addCandidate(
        joinStoragePath(appCache, StorageConstants.capturesCacheSubdir),
      );
      addCandidate(
        joinStoragePath(appCache, StorageConstants.videoCapturesTempSubdir),
      );
      final appleCaches = joinStoragePath(
        appDataRoot.path,
        StorageConstants.appleCachesSubdirName,
      );
      addCandidate(
        joinStoragePath(appleCaches, StorageConstants.capturesCacheSubdir),
      );
      addCandidate(
        joinStoragePath(appleCaches, StorageConstants.videoCapturesTempSubdir),
      );
    }
  }

  if (Platform.environment[_flutterTestEnvKey] != 'true') {
    try {
      final tempDir = await getTemporaryDirectory();
      addCandidate(
        joinStoragePath(tempDir.path, StorageConstants.capturesCacheSubdir),
      );
      addCandidate(
        joinStoragePath(tempDir.path, StorageConstants.videoCapturesTempSubdir),
      );
      addCandidate(
        joinStoragePath(tempDir.path, StorageConstants.shareStagingSubdir),
      );
    } on Object catch (err) {
      debugPrint('StorageMaintenanceIo: getTemporaryDirectory skipped: $err');
    }
  }

  return result;
}

int _fileLengthSafe(File file) {
  try {
    return file.lengthSync();
  } on FileSystemException {
    return 0;
  }
}

int _directoryFilesBytesSync(Directory dir) {
  if (!dir.existsSync()) {
    return 0;
  }
  var total = 0;
  try {
    for (final entity in dir.listSync(recursive: true, followLinks: false)) {
      if (entity is File) {
        total += _fileLengthSafe(entity);
      }
    }
  } on FileSystemException catch (err) {
    debugPrint(
        'StorageMaintenanceIo: directory scan skipped ${dir.path}: $err');
  }
  return total;
}

int _systemTempScratchBytesSync() {
  final tempDir = Directory.systemTemp;
  if (!tempDir.existsSync()) {
    return 0;
  }
  var total = 0;
  try {
    for (final entity in tempDir.listSync(followLinks: false)) {
      if (entity is! File) {
        continue;
      }
      final name = entity.uri.pathSegments.lastOrNull ?? '';
      if (name.startsWith(AppConstants.redevelopScratchFilePrefix)) {
        total += _fileLengthSafe(entity);
      }
    }
  } on FileSystemException catch (err) {
    debugPrint('StorageMaintenanceIo: temp scratch scan skipped: $err');
  }
  return total;
}

Future<RollStorageBreakdown> computePlatformStorageBreakdown({
  required StorageLocations locations,
  required List<CapturedFrameRecord> activePhotos,
  required List<CapturedFrameRecord> trashedPhotos,
  required List<VideoRollItem> activeVideos,
  required List<VideoRollItem> trashedVideos,
}) async {
  final videoClipIds = <String>{
    for (final v in activeVideos) v.id,
    for (final v in trashedVideos) v.id,
  };
  final videoCandidatePaths = <String>[
    for (final clip in <VideoRollItem>[...activeVideos, ...trashedVideos])
      for (final candidate in <String?>[
        clip.videoFilePath,
        clip.developedVideoPath,
        clip.xmpSidecarPath,
      ])
        if (candidate != null && candidate.trim().isNotEmpty) candidate,
  ];
  final cacheDirPaths = <String>[
    for (final dir in await _collectCacheDirectories(locations)) dir.path,
  ];
  final rollDirPath = locations.rollDir;

  final scanTask = _buildScanStorageBreakdownTask(
    rollDirPath: rollDirPath,
    videoClipIds: videoClipIds,
    videoCandidatePaths: videoCandidatePaths,
    cacheDirPaths: cacheDirPaths,
  );
  final (
    sawDiskRollFiles,
    diskRawBytes,
    diskDevelopedBytes,
    videoClipsBytes,
    tempAndCacheBytes,
  ) = isNativeRustOffloadSynchronous
      ? scanTask()
      : await runNativeRustOffload(scanTask);

  var rawNegativesBytes = diskRawBytes;
  var developedPhotosBytes = diskDevelopedBytes;
  if (!sawDiskRollFiles &&
      (activePhotos.isNotEmpty || trashedPhotos.isNotEmpty)) {
    final allPhotos = <CapturedFrameRecord>[
      ...activePhotos,
      ...trashedPhotos,
    ];
    rawNegativesBytes = computeDeduplicatedRawNegativeBytes(allPhotos);
    for (final frame in allPhotos) {
      developedPhotosBytes += frame.developed.developedSizeBytes;
    }
  }

  return RollStorageBreakdown(
    rawNegativesBytes: rawNegativesBytes,
    developedPhotosBytes: developedPhotosBytes,
    videoClipsBytes: videoClipsBytes,
    tempAndCacheBytes: tempAndCacheBytes,
  );
}

(bool, int, int, int, int) Function() _buildScanStorageBreakdownTask({
  required String rollDirPath,
  required Set<String> videoClipIds,
  required List<String> videoCandidatePaths,
  required List<String> cacheDirPaths,
}) =>
    () => _scanStorageBreakdownSync(
          rollDirPath: rollDirPath,
          videoClipIds: videoClipIds,
          videoCandidatePaths: videoCandidatePaths,
          cacheDirPaths: cacheDirPaths,
        );

int Function() _buildReclaimPrunedTask(
  String rollDirPath,
  Set<String> normalizedProtected,
) =>
    () => _reclaimRollPrunedDngFilesSync(rollDirPath, normalizedProtected);

int Function() _buildClearTempCachesTask({
  required String rollDirPath,
  required String exportsNorm,
  required String rollNorm,
  required String recipesNorm,
  required List<String> cacheDirPaths,
  required Set<String> normalizedProtected,
}) =>
    () => _clearTemporaryAndExportCachesSync(
          rollDirPath: rollDirPath,
          exportsNorm: exportsNorm,
          rollNorm: rollNorm,
          recipesNorm: recipesNorm,
          cacheDirPaths: cacheDirPaths,
          normalizedProtected: normalizedProtected,
        );

(bool, int, int, int, int) _scanStorageBreakdownSync({
  required String rollDirPath,
  required Set<String> videoClipIds,
  required List<String> videoCandidatePaths,
  required List<String> cacheDirPaths,
}) {
  var rawNegativesBytes = 0;
  var developedPhotosBytes = 0;
  var videoClipsBytes = 0;
  var prunedRawStagingBytes = 0;
  final countedVideoPaths = <String>{};

  final rollDir = Directory(rollDirPath);
  var sawDiskRollFiles = false;
  if (rollDir.existsSync()) {
    try {
      for (final top in rollDir.listSync(followLinks: false)) {
        final name = top.uri.pathSegments
            .where((segment) => segment.isNotEmpty)
            .lastOrNull;
        if (name == null) {
          continue;
        }
        if (top is File) {
          sawDiskRollFiles = true;
          final len = _fileLengthSafe(top);
          if (name == StorageConstants.videoRollIndexFileName) {
            videoClipsBytes += len;
          } else if (name != StorageConstants.studioSettingsFileName &&
              name != StorageConstants.cameraSessionFileName &&
              name != StorageConstants.pendingCapturesIndexFileName &&
              name != StorageConstants.pendingVideoRecordingFileName) {
            developedPhotosBytes += len;
          }
          continue;
        }
        if (top is! Directory) {
          continue;
        }
        sawDiskRollFiles = true;
        if (name == StorageConstants.videoNegativesSubdir ||
            videoClipIds.contains(name)) {
          for (final sub in top.listSync(recursive: true, followLinks: false)) {
            if (sub is File) {
              countedVideoPaths.add(_normalizePath(sub.path));
              videoClipsBytes += _fileLengthSafe(sub);
            }
          }
          continue;
        }
        for (final sub in top.listSync(recursive: true, followLinks: false)) {
          if (sub is! File) {
            continue;
          }
          final len = _fileLengthSafe(sub);
          final lower = sub.path.toLowerCase();
          if (lower.endsWith(AppConstants.prunedDngFileSuffix)) {
            prunedRawStagingBytes += len;
          } else if (lower.endsWith(AppConstants.dngFileExtension)) {
            rawNegativesBytes += len;
          } else {
            developedPhotosBytes += len;
          }
        }
      }
    } on FileSystemException catch (err) {
      debugPrint('StorageMaintenanceIo: rollDir scan error: $err');
    }
  }

  for (final candidate in videoCandidatePaths) {
    final norm = _normalizePath(candidate);
    if (countedVideoPaths.add(norm)) {
      final file = File(candidate);
      if (file.existsSync()) {
        videoClipsBytes += _fileLengthSafe(file);
      }
    }
  }

  var tempAndCacheBytes = prunedRawStagingBytes + _systemTempScratchBytesSync();
  for (final dirPath in cacheDirPaths) {
    tempAndCacheBytes += _directoryFilesBytesSync(Directory(dirPath));
  }

  return (
    sawDiskRollFiles,
    rawNegativesBytes,
    developedPhotosBytes,
    videoClipsBytes,
    tempAndCacheBytes,
  );
}

int _reclaimRollPrunedDngFilesSync(
  String rollDirPath,
  Set<String> normalizedProtected,
) {
  final rollDir = Directory(rollDirPath);
  if (!rollDir.existsSync()) {
    return 0;
  }
  var reclaimed = 0;
  try {
    for (final top in rollDir.listSync(followLinks: false)) {
      if (top is! Directory) {
        continue;
      }
      final topName = top.uri.pathSegments
          .where((segment) => segment.isNotEmpty)
          .lastOrNull;
      if (topName == StorageConstants.videoNegativesSubdir ||
          topName == StorageConstants.pendingCapturesSubdir) {
        continue;
      }
      try {
        for (final sub in top.listSync(recursive: true, followLinks: false)) {
          if (sub is! File) {
            continue;
          }
          final norm = _normalizePath(sub.path);
          if (normalizedProtected.contains(norm) ||
              !norm.toLowerCase().endsWith(AppConstants.prunedDngFileSuffix)) {
            continue;
          }
          try {
            if (sub.existsSync()) {
              final len = _fileLengthSafe(sub);
              sub.deleteSync();
              reclaimed += len;
            }
          } on FileSystemException catch (err) {
            debugPrint(
              'StorageMaintenanceIo: skipped deleting pruned RAW ${sub.path}: $err',
            );
          }
        }
        if (top.existsSync() && top.listSync(followLinks: false).isEmpty) {
          top.deleteSync();
        }
      } on FileSystemException catch (err) {
        debugPrint(
          'StorageMaintenanceIo: pruned RAW scan skipped ${top.path}: $err',
        );
      }
    }
  } on FileSystemException catch (err) {
    debugPrint('StorageMaintenanceIo: rollDir pruned scan error: $err');
  }
  return reclaimed;
}

Future<int> reclaimPlatformRollPrunedNegatives({
  required String rollDirPath,
  Set<String> protectedPaths = const <String>{},
}) async {
  final normalizedProtected = <String>{
    for (final p in protectedPaths)
      if (p.trim().isNotEmpty) _normalizePath(p),
  };
  final task = _buildReclaimPrunedTask(rollDirPath, normalizedProtected);
  return isNativeRustOffloadSynchronous ? task() : runNativeRustOffload(task);
}

Future<int> clearPlatformTemporaryAndExportCaches({
  required StorageLocations locations,
  Set<String> protectedPaths = const <String>{},
}) async {
  final normalizedProtected = <String>{
    for (final p in protectedPaths)
      if (p.trim().isNotEmpty) _normalizePath(p),
  };
  final exportsNorm = _normalizePath(locations.exportsDir);
  final rollNorm = _normalizePath(locations.rollDir);
  final recipesNorm = _normalizePath(locations.recipesDir);
  final rollDirPath = locations.rollDir;
  final cacheDirPaths = <String>[
    for (final dir in await _collectCacheDirectories(locations)) dir.path,
  ];
  final task = _buildClearTempCachesTask(
    rollDirPath: rollDirPath,
    exportsNorm: exportsNorm,
    rollNorm: rollNorm,
    recipesNorm: recipesNorm,
    cacheDirPaths: cacheDirPaths,
    normalizedProtected: normalizedProtected,
  );
  return isNativeRustOffloadSynchronous ? task() : runNativeRustOffload(task);
}

int _clearTemporaryAndExportCachesSync({
  required String rollDirPath,
  required String exportsNorm,
  required String rollNorm,
  required String recipesNorm,
  required List<String> cacheDirPaths,
  required Set<String> normalizedProtected,
}) {
  bool canDeleteFile(File file, {required bool insideExportsDir}) {
    final norm = _normalizePath(file.path);
    if (_isSameOrInside(norm, rollNorm) || _isSameOrInside(norm, recipesNorm)) {
      return false;
    }
    if (normalizedProtected.contains(norm)) {
      return false;
    }
    if (insideExportsDir && norm.toLowerCase().endsWith(_cubeFileExtension)) {
      return false;
    }
    return true;
  }

  var reclaimedBytes = 0;

  void tryDeleteFile(File file, {required bool insideExportsDir}) {
    if (!canDeleteFile(file, insideExportsDir: insideExportsDir)) {
      return;
    }
    try {
      if (file.existsSync()) {
        final len = _fileLengthSafe(file);
        file.deleteSync();
        reclaimedBytes += len;
      }
    } on FileSystemException catch (err) {
      debugPrint('StorageMaintenanceIo: skipped deleting ${file.path}: $err');
    }
  }

  for (final dirPath in cacheDirPaths) {
    final dir = Directory(dirPath);
    if (!dir.existsSync()) {
      continue;
    }
    final isExportsDir = _normalizePath(dir.path) == exportsNorm;
    try {
      final entities = dir.listSync(recursive: true, followLinks: false);
      for (final entity in entities) {
        if (entity is File) {
          tryDeleteFile(entity, insideExportsDir: isExportsDir);
        }
      }
    } on FileSystemException catch (err) {
      debugPrint('StorageMaintenanceIo: cache clear skipped ${dir.path}: $err');
    }
  }

  final tempDir = Directory.systemTemp;
  if (tempDir.existsSync()) {
    try {
      for (final entity in tempDir.listSync(followLinks: false)) {
        if (entity is! File) {
          continue;
        }
        final name = entity.uri.pathSegments.lastOrNull ?? '';
        if (name.startsWith(AppConstants.redevelopScratchFilePrefix)) {
          tryDeleteFile(entity, insideExportsDir: false);
        }
      }
    } on FileSystemException catch (err) {
      debugPrint('StorageMaintenanceIo: temp scratch clear skipped: $err');
    }
  }

  reclaimedBytes += _reclaimRollPrunedDngFilesSync(
    rollDirPath,
    normalizedProtected,
  );

  return reclaimedBytes;
}

Future<void> cleanupPlatformShareStaging() async {
  MediaMetadataScrubber.sweepExpiredStagedShareFiles();
}
