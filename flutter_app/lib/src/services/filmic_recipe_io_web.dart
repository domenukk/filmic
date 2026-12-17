import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../core/constants/app_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/models/pro_studio_controls.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';
import 'storage_locations_web.dart';

const String _jsonMimeType = 'application/json';
const String _cubeMimeType = 'text/plain';
const String _pngMimeType = 'image/png';
const String _pngExtension = '.png';
const String _defaultWebVideoMimeType = 'video/webm';
const String _pathSeparator = '/';
const Duration _blobRevokeDelay = Duration(seconds: 10);
const int _maxCachedWebExportBlobs = 16;

bool debugForceAsyncRecipeIoPlatformForTesting = false;

/// Recently exported Web blobs keyed by virtual export path or filename,
/// enabling W3C `navigator.share({files: [...]})` in [NativeShareService].
final Map<String, ({String fileName, String mimeType, Uint8List bytes})>
    _recentWebExportBlobs =
    <String, ({String fileName, String mimeType, Uint8List bytes})>{};

String _fileNameOf(String path) => path.trim().split(_pathSeparator).last;

void _cacheWebExportBlob({
  required String pathKey,
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
}) {
  if (_recentWebExportBlobs.length >= _maxCachedWebExportBlobs) {
    _recentWebExportBlobs.remove(_recentWebExportBlobs.keys.first);
  }
  final entry = (fileName: fileName, mimeType: mimeType, bytes: bytes);
  _recentWebExportBlobs[pathKey] = entry;
  _recentWebExportBlobs[fileName] = entry;
}

/// Looks up a cached Web export or IndexedDB recipe blob for W3C Web Share (`navigator.share`).
({String fileName, String mimeType, Uint8List bytes})?
    lookupCachedWebExportBlob(
  String path,
) {
  final trimmed = path.trim();
  final direct = _recentWebExportBlobs[trimmed];
  if (direct != null) {
    return direct;
  }
  final fileName = _fileNameOf(trimmed);
  final byName = _recentWebExportBlobs[fileName];
  if (byName != null) {
    return byName;
  }
  return null;
}

/// Total unique byte size of staged Web export/share blobs currently in memory.
int cachedWebExportBlobBytes() {
  final seen = <Uint8List>{};
  var total = 0;
  for (final entry in _recentWebExportBlobs.values) {
    if (seen.add(entry.bytes)) {
      total += entry.bytes.length;
    }
  }
  return total;
}

/// Clears staged Web export/share blobs and returns the reclaimed byte count.
int clearCachedWebExportBlobs() {
  final reclaimed = cachedWebExportBlobBytes();
  _recentWebExportBlobs.clear();
  return reclaimed;
}

void _triggerBrowserDownload({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
}) {
  final blob = web.Blob(
    <JSAny>[bytes.toJS].toJS,
    web.BlobPropertyBag(type: mimeType),
  );
  final url = web.URL.createObjectURL(blob);
  final anchor = web.HTMLAnchorElement()
    ..href = url
    ..download = fileName
    ..style.display = 'none';
  try {
    web.document.body?.append(anchor);
    anchor.click();
  } finally {
    anchor.remove();
    Timer(_blobRevokeDelay, () {
      try {
        web.URL.revokeObjectURL(url);
      } on Object catch (err, stackTrace) {
        debugPrint(
            'filmic_recipe_io_web: URL.revokeObjectURL note: $err\n$stackTrace');
      }
    });
  }
}

/// Triggers a browser download of [bytes] as [fileName] with [mimeType] via an ephemeral object URL.
void triggerWebBrowserDownload({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
}) =>
    _triggerBrowserDownload(
      fileName: fileName,
      mimeType: mimeType,
      bytes: bytes,
    );

/// Saves the recipe into the IndexedDB recipe store (the web recipe library).
String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) {
  final fileName = (customPath != null && customPath.trim().isNotEmpty)
      ? AppConstants.ensureFilmicExtension(_fileNameOf(customPath))
      : AppConstants.slugifyFilmicFilename(recipe.name);
  final bytes = Uint8List.fromList(utf8.encode(serializedFilmicJson));
  requireIndexedDbMirror().put(
    recipesDir,
    fileName,
    bytes,
  );
  _cacheWebExportBlob(
    pathKey: fileName,
    fileName: fileName,
    mimeType: _jsonMimeType,
    bytes: bytes,
  );
  return fileName;
}

Future<String> saveFilmicRecipeAsyncPlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) =>
    SynchronousFuture<String>(
      saveFilmicRecipePlatform(
        recipe: recipe,
        serializedFilmicJson: serializedFilmicJson,
        recipesDir: recipesDir,
        customPath: customPath,
      ),
    );

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) {
  final entries = <SavedFilmicRecipeEntry>[];
  for (final MapEntry(key: fileName, value: bytes)
      in requireIndexedDbMirror().entries(recipesDir).entries) {
    if (!fileName.toLowerCase().endsWith(AppConstants.filmicFileExtension)) {
      continue;
    }
    try {
      final raw = utf8.decode(bytes);
      entries.add(
        SavedFilmicRecipeEntry(
          filePath: fileName,
          fileName: fileName,
          recipe: decodeFn(raw),
          rawFilmicContent: raw,
        ),
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        'filmic_recipe_io_web: skipping malformed IndexedDB recipe $fileName: $err\n$stackTrace',
      );
    }
  }
  entries.sort((a, b) => a.fileName.compareTo(b.fileName));
  return entries;
}

Future<List<SavedFilmicRecipeEntry>> listSavedFilmicRecipesAsyncPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) =>
    SynchronousFuture<List<SavedFilmicRecipeEntry>>(
      listSavedFilmicRecipesPlatform(
        decodeFn: decodeFn,
        recipesDir: recipesDir,
      ),
    );

bool deleteSavedFilmicRecipePlatform(
  String filePath, {
  required String recipesDir,
}) {
  return requireIndexedDbMirror().delete(recipesDir, _fileNameOf(filePath));
}

String readTextFilePlatform(String filePath, {required String recipesDir}) {
  final mirror = requireIndexedDbMirror();
  final trimmed = filePath.trim();
  final direct = mirror.read(recipesDir, trimmed);
  if (direct != null) {
    return utf8.decode(direct);
  }
  final fileName = _fileNameOf(trimmed);
  final stored = mirror.read(recipesDir, fileName);
  if (stored == null) {
    throw StateError('Web recipe storage does not contain $fileName');
  }
  return utf8.decode(stored);
}

Uint8List readBinaryFilePlatform(String filePath) {
  throw UnsupportedError('Direct filesystem binary path read is native-only');
}

Future<Uint8List> readBinaryFileAsyncPlatform(String filePath) {
  return Future<Uint8List>.error(
    UnsupportedError('Direct filesystem binary path read is native-only'),
  );
}

int fileByteLengthPlatform(String filePath) => 0;

/// The web has no real filesystem the Rust engine could write to.
String? scratchFilePathPlatform(String fileName) => null;

const List<String> _webExportedStemSuffixes = <String>[
  AppConstants.jpegFileExtension,
  AppConstants.originalJpegFileSuffix,
  '.png',
  AppConstants.webpFileExtension,
  AppConstants.originalWebpFileSuffix,
  AppConstants.jxlFileExtension,
  AppConstants.originalJxlFileSuffix,
  ...FilmicRecipeIoService.exportedRawNegativeExtensions,
  AppConstants.filmicFileExtension,
  '.mp4',
  '.mov',
  '.webm',
];

/// No-op on the web: [scratchFilePathPlatform] never hands out paths.
void deleteFileIfExistsPlatform(String filePath) {}

/// No-op on the web: roll blobs live in IndexedDB rather than a directory tree.
void ensureParentDirectoryExistsPlatform(String filePath) {}

Future<int> deleteExportedFilesForStemPlatform({
  required String basename,
  required String exportDir,
}) {
  final trimmed = basename.trim();
  if (trimmed.isEmpty) {
    return SynchronousFuture<int>(0);
  }
  final safeStem = AppConstants.safeFileStem(trimmed);
  var deletedCount = 0;
  for (final suffix in _webExportedStemSuffixes) {
    final fileName = '$safeStem$suffix';
    final virtualPath = '$exportDir$_pathSeparator$fileName';
    final removedPath = _recentWebExportBlobs.remove(virtualPath);
    final removedName = _recentWebExportBlobs.remove(fileName);
    if (removedPath != null || removedName != null) {
      deletedCount += 1;
    }
  }
  return SynchronousFuture<int>(deletedCount);
}

String? allocateShareStagingPathPlatform(String fileName) => null;

bool replaceFileIfExistsPlatform({
  required String sourceTempPath,
  required String destinationPath,
}) =>
    false;

String stageShareFilePlatform({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
  required String exportDir,
}) {
  final virtualPath = '$exportDir$_pathSeparator$fileName';
  _cacheWebExportBlob(
    pathKey: virtualPath,
    fileName: fileName,
    mimeType: mimeType,
    bytes: bytes,
  );
  return virtualPath;
}

Future<String> stageShareFileAsyncPlatform({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
  required String exportDir,
}) =>
    SynchronousFuture<String>(
      stageShareFilePlatform(
        fileName: fileName,
        mimeType: mimeType,
        bytes: bytes,
        exportDir: exportDir,
      ),
    );

const String _webVideoSizeFileName = 'size.txt';
const String _quotaExceededErrorToken = 'QuotaExceededError';

final Map<String, String> _restoredWebVideoUrls = <String, String>{};

String _webVideoBytesKey(String clipId) =>
    '${StorageConstants.webVideoBlobKeyPrefix}$clipId${StorageConstants.rollKeySeparator}${StorageConstants.webVideoBlobFileName}';

String _webVideoMimeKey(String clipId) =>
    '${StorageConstants.webVideoBlobKeyPrefix}$clipId${StorageConstants.rollKeySeparator}${StorageConstants.webVideoMimeFileName}';

String _webVideoSizeKey(String clipId) =>
    '${StorageConstants.webVideoBlobKeyPrefix}$clipId${StorageConstants.rollKeySeparator}$_webVideoSizeFileName';

void _revokeTrackedVideoUrl(String clipId) {
  final prev = _restoredWebVideoUrls.remove(clipId);
  if (prev == null || prev.isEmpty) {
    return;
  }
  try {
    web.URL.revokeObjectURL(prev);
  } on Object catch (err, st) {
    debugPrint(
      'filmic_recipe_io_web: revokeObjectURL($clipId) note: $err\n$st',
    );
  }
}

bool _isQuotaExceededError(Object err) =>
    err.toString().contains(_quotaExceededErrorToken);

/// Reads raw bytes and MIME type from IndexedDB (if [clipId] is persisted) or a browser `blob:` URL.
Future<({Uint8List bytes, String mimeType})?> readWebVideoBlobPlatform(
  String urlOrPath, {
  String? clipId,
}) async {
  final trimmed = urlOrPath.trim();
  if (trimmed.isNotEmpty) {
    final cached = lookupCachedWebExportBlob(trimmed);
    if (cached != null && cached.bytes.isNotEmpty) {
      return (bytes: cached.bytes, mimeType: cached.mimeType);
    }
    if (trimmed.startsWith('blob:')) {
      final fetchUrl = trimmed.split('#').first;
      try {
        final response = await web.window.fetch(fetchUrl.toJS).toDart;
        if (response.ok) {
          final blob = await response.blob().toDart;
          final arrayBuffer = await blob.arrayBuffer().toDart;
          final bytes = arrayBuffer.toDart.asUint8List();
          if (bytes.isNotEmpty) {
            return (
              bytes: bytes,
              mimeType:
                  blob.type.isEmpty ? _defaultWebVideoMimeType : blob.type,
            );
          }
        } else {
          debugPrint(
            'filmic_recipe_io_web: blob fetch returned HTTP ${response.status} for $fetchUrl',
          );
        }
      } on Object catch (err, st) {
        debugPrint(
          'filmic_recipe_io_web: blob fetch fallback for $fetchUrl: $err\n$st',
        );
      }
    }
  }
  if (clipId != null && clipId.trim().isNotEmpty) {
    try {
      final db = requireIndexedDbMirror();
      final persisted = await db.fetch(
        StorageConstants.rollLocationName,
        _webVideoBytesKey(clipId.trim()),
      );
      if (persisted != null && persisted.isNotEmpty) {
        final rawMime = await db.fetch(
          StorageConstants.rollLocationName,
          _webVideoMimeKey(clipId.trim()),
        );
        final mime = (rawMime != null && rawMime.isNotEmpty)
            ? utf8.decode(rawMime).trim()
            : _defaultWebVideoMimeType;
        return (
          bytes: persisted,
          mimeType: mime.isEmpty ? _defaultWebVideoMimeType : mime,
        );
      }
    } on Object catch (err, st) {
      debugPrint(
        'filmic_recipe_io_web: IndexedDB video fetch fallback for $clipId: $err\n$st',
      );
    }
  }
  if (trimmed.isEmpty || trimmed.startsWith('blob:')) {
    return null;
  }
  final fetchUrl = trimmed.split('#').first;
  final response = await web.window.fetch(fetchUrl.toJS).toDart;
  if (!response.ok) {
    throw StateError(
      'Failed to read browser video blob ($fetchUrl): HTTP ${response.status}',
    );
  }
  final blob = await response.blob().toDart;
  final arrayBuffer = await blob.arrayBuffer().toDart;
  final bytes = arrayBuffer.toDart.asUint8List();
  return (
    bytes: bytes,
    mimeType: blob.type.isEmpty ? _defaultWebVideoMimeType : blob.type,
  );
}

/// Persists a recorded browser `blob:` video into IndexedDB (`roll/video_clips/<clipId>/`)
/// so recorded video clips survive page reloads and tab restarts on Web.
Future<void> persistWebVideoClipPlatform({
  required String clipId,
  required String blobUrl,
}) async {
  final cleanId = clipId.trim();
  if (cleanId.isEmpty || blobUrl.trim().isEmpty) {
    return;
  }
  try {
    final fetched = await readWebVideoBlobPlatform(blobUrl);
    if (fetched == null || fetched.bytes.isEmpty) {
      return;
    }
    final db = requireIndexedDbMirror();
    await db.store(
      StorageConstants.rollLocationName,
      _webVideoBytesKey(cleanId),
      fetched.bytes,
    );
    await db.store(
      StorageConstants.rollLocationName,
      _webVideoMimeKey(cleanId),
      Uint8List.fromList(utf8.encode(fetched.mimeType)),
    );
    await db.store(
      StorageConstants.rollLocationName,
      _webVideoSizeKey(cleanId),
      Uint8List.fromList(utf8.encode(fetched.bytes.length.toString())),
    );
  } on Object catch (err, st) {
    debugPrint(
      'filmic_recipe_io_web: persistWebVideoClip($cleanId) failed: $err\n$st',
    );
    if (_isQuotaExceededError(err)) {
      rethrow;
    }
  }
}

/// Rehydrates a playable `blob:` URL from IndexedDB for [clipId] after a browser reload,
/// revoking any prior object URL issued for the same clip to avoid leaking blob memory.
Future<String?> restoreWebVideoClipUrlPlatform(String clipId) async {
  final cleanId = clipId.trim();
  if (cleanId.isEmpty) {
    return null;
  }
  try {
    final db = requireIndexedDbMirror();
    final bytes = await db.fetch(
      StorageConstants.rollLocationName,
      _webVideoBytesKey(cleanId),
    );
    if (bytes == null || bytes.isEmpty) {
      return null;
    }
    final rawMime = await db.fetch(
      StorageConstants.rollLocationName,
      _webVideoMimeKey(cleanId),
    );
    final mime = (rawMime != null && rawMime.isNotEmpty)
        ? utf8.decode(rawMime).trim()
        : _defaultWebVideoMimeType;
    final blob = web.Blob(
      <JSAny>[bytes.toJS].toJS,
      web.BlobPropertyBag(
        type: mime.isEmpty ? _defaultWebVideoMimeType : mime,
      ),
    );
    _revokeTrackedVideoUrl(cleanId);
    final url = web.URL.createObjectURL(blob);
    _restoredWebVideoUrls[cleanId] = url;
    return url;
  } on Object catch (err, st) {
    debugPrint(
      'filmic_recipe_io_web: restoreWebVideoClipUrl($cleanId) note: $err\n$st',
    );
    return null;
  }
}

/// Removes any IndexedDB-persisted video payload and revokes its active object URL for [clipId].
Future<void> deleteWebVideoClipPlatform(String clipId) async {
  final cleanId = clipId.trim();
  if (cleanId.isEmpty) {
    return;
  }
  _revokeTrackedVideoUrl(cleanId);
  try {
    final db = requireIndexedDbMirror();
    await db.removeDirect(
      StorageConstants.rollLocationName,
      _webVideoBytesKey(cleanId),
    );
    await db.removeDirect(
      StorageConstants.rollLocationName,
      _webVideoMimeKey(cleanId),
    );
    await db.removeDirect(
      StorageConstants.rollLocationName,
      _webVideoSizeKey(cleanId),
    );
  } on Object catch (err, st) {
    debugPrint(
      'filmic_recipe_io_web: deleteWebVideoClip($cleanId) note: $err\n$st',
    );
  }
}

/// Computes total persisted IndexedDB video payload bytes across [clipIds] using lightweight
/// `size.txt` metadata keys (avoiding loading multi-MB video blobs into RAM).
Future<int> persistedWebVideoClipBytes(Iterable<String> clipIds) async {
  var total = 0;
  try {
    final db = requireIndexedDbMirror();
    for (final rawId in clipIds) {
      final id = rawId.trim();
      if (id.isEmpty) {
        continue;
      }
      final rawSize = await db.fetch(
        StorageConstants.rollLocationName,
        _webVideoSizeKey(id),
      );
      final parsed =
          rawSize != null ? int.tryParse(utf8.decode(rawSize).trim()) : null;
      if (parsed != null && parsed >= 0) {
        total += parsed;
        continue;
      }
      final bytes = await db.fetch(
        StorageConstants.rollLocationName,
        _webVideoBytesKey(id),
      );
      if (bytes != null) {
        total += bytes.length;
        try {
          await db.store(
            StorageConstants.rollLocationName,
            _webVideoSizeKey(id),
            Uint8List.fromList(utf8.encode(bytes.length.toString())),
          );
        } on Object catch (backfillErr) {
          debugPrint(
            'filmic_recipe_io_web: video size metadata backfill ($id): $backfillErr',
          );
        }
      }
    }
  } on Object catch (err, st) {
    debugPrint(
      'filmic_recipe_io_web: persistedWebVideoClipBytes note: $err\n$st',
    );
  }
  return total;
}

String _cacheAndDownloadWebExport({
  required String exportDir,
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
}) {
  final virtualPath = '$exportDir$_pathSeparator$fileName';
  _cacheWebExportBlob(
    pathKey: virtualPath,
    fileName: fileName,
    mimeType: mimeType,
    bytes: bytes,
  );
  _triggerBrowserDownload(
    fileName: fileName,
    mimeType: mimeType,
    bytes: bytes,
  );
  return virtualPath;
}

/// Web exports are browser downloads; [exportDir] only labels the location.
ExportedPhotoBundle exportCaptureBundlePlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  required String exportDir,
  Uint8List? dngBytes,
  Uint8List? originalJpegBytes,
}) {
  final safeId = AppConstants.safeFileStem(frameId);
  final primaryFmt =
      FilmicRecipeIoService.sniffEncodedImageContainer(jpegBytes);
  final origFmt = (originalJpegBytes != null && originalJpegBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffEncodedImageContainer(originalJpegBytes)
      : null;
  final jpgVirtualPath = _cacheAndDownloadWebExport(
    exportDir: exportDir,
    fileName: '$safeId${primaryFmt.ext}',
    mimeType: primaryFmt.mimeType,
    bytes: jpegBytes,
  );
  final filmicVirtualPath = _cacheAndDownloadWebExport(
    exportDir: exportDir,
    fileName: '$safeId${AppConstants.filmicFileExtension}',
    mimeType: _jsonMimeType,
    bytes: Uint8List.fromList(utf8.encode(serializedFilmicJson)),
  );
  final rawFmt = (dngBytes != null && dngBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes)
      : null;
  final dngVirtualPath = rawFmt != null
      ? _cacheAndDownloadWebExport(
          exportDir: exportDir,
          fileName: '$safeId${rawFmt.ext}',
          mimeType: rawFmt.mimeType,
          bytes: dngBytes!,
        )
      : null;
  final originalVirtualPath = origFmt != null
      ? _cacheAndDownloadWebExport(
          exportDir: exportDir,
          fileName: '$safeId${origFmt.originalSuffix}',
          mimeType: origFmt.mimeType,
          bytes: originalJpegBytes!,
        )
      : null;

  return ExportedPhotoBundle(
    jpgPath: jpgVirtualPath,
    filmicSidecarPath: filmicVirtualPath,
    dngPath: dngVirtualPath,
    originalJpgPath: originalVirtualPath,
  );
}

Future<ExportedPhotoBundle> exportCaptureBundleAsyncPlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  required String exportDir,
  Uint8List? dngBytes,
  Uint8List? originalJpegBytes,
}) =>
    SynchronousFuture<ExportedPhotoBundle>(
      exportCaptureBundlePlatform(
        frameId: frameId,
        jpegBytes: jpegBytes,
        serializedFilmicJson: serializedFilmicJson,
        exportDir: exportDir,
        dngBytes: dngBytes,
        originalJpegBytes: originalJpegBytes,
      ),
    );

Future<String> exportCubeLutPlatform({
  required String fileName,
  required Uint8List cubeBytes,
  required String exportDir,
}) =>
    SynchronousFuture<String>(
      _cacheAndDownloadWebExport(
        exportDir: exportDir,
        fileName: fileName,
        mimeType: _cubeMimeType,
        bytes: cubeBytes,
      ),
    );

/// Caches and triggers browser downloads for every file in a LUT export bundle.
Future<String> exportLutBundlePlatform({
  required List<({String relativePath, Uint8List bytes})> artifacts,
  required String exportDir,
}) {
  if (artifacts.isEmpty) {
    return Future<String>.error(
      StateError('LUT export bundle produced no artifacts'),
    );
  }
  String? primaryPath;
  for (final artifact in artifacts) {
    final flatName = artifact.relativePath
        .replaceAll('\\', _pathSeparator)
        .split(_pathSeparator)
        .where((seg) => seg.isNotEmpty && seg != '.' && seg != '..')
        .join('_');
    final mime = flatName.toLowerCase().endsWith(_pngExtension)
        ? _pngMimeType
        : _cubeMimeType;
    final exported = _cacheAndDownloadWebExport(
      exportDir: exportDir,
      fileName: flatName,
      mimeType: mime,
      bytes: artifact.bytes,
    );
    primaryPath ??= exported;
  }
  return SynchronousFuture<String>(primaryPath!);
}

String exportRawNegativePlatform({
  required String frameId,
  required Uint8List dngBytes,
  required String exportDir,
}) {
  final safeId = AppConstants.safeFileStem(frameId);
  final rawFmt = FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes);
  return _cacheAndDownloadWebExport(
    exportDir: exportDir,
    fileName: '$safeId${rawFmt.ext}',
    mimeType: rawFmt.mimeType,
    bytes: dngBytes,
  );
}

Future<String> exportRawNegativeAsyncPlatform({
  required String frameId,
  required Uint8List dngBytes,
  required String exportDir,
}) =>
    SynchronousFuture<String>(
      exportRawNegativePlatform(
        frameId: frameId,
        dngBytes: dngBytes,
        exportDir: exportDir,
      ),
    );

const String _cubeFileExtension = '.cube';
const String _cubeMetaFileSuffix = '.meta.json';
const String _defaultCubeLutTitle = 'Custom LUT';
const int _defaultCubeLutDimension = 33;
const String _cubeHeaderTitleDirective = 'TITLE';
const String _cubeHeaderSizeDirective = 'LUT_3D_SIZE';
const String _cubeMetaTitleKey = 'title';
const String _cubeMetaDimensionKey = 'dimension';
const String _cubeMetaSavedAtKey = 'savedAtEpochMs';
const String _cubeLutKeyPrefix =
    '${StorageConstants.cubeLutLibrarySubdir}$_pathSeparator';

String _resolveWebCubeLutKey(String filePath, String recipesDir) {
  var key = filePath.trim();
  final dirPrefix = '$recipesDir$_pathSeparator';
  if (key.startsWith(dirPrefix)) {
    key = key.substring(dirPrefix.length);
  }
  if (!key.startsWith(_cubeLutKeyPrefix)) {
    key = '$_cubeLutKeyPrefix${_fileNameOf(key)}';
  }
  return key;
}

({String title, int dimension}) _sniffWebCubeHeader(
  String cubeText,
  String fallbackName,
) {
  var title = fallbackName;
  var dimension = _defaultCubeLutDimension;
  final lines = cubeText.split(RegExp(r'\r?\n'));
  for (final raw in lines) {
    final trimmed = raw.trim();
    if (trimmed.startsWith(_cubeHeaderTitleDirective)) {
      final rest = trimmed
          .substring(_cubeHeaderTitleDirective.length)
          .trim()
          .replaceAll('"', '')
          .trim();
      if (rest.isNotEmpty) {
        title = rest;
      }
    } else if (trimmed.startsWith(_cubeHeaderSizeDirective)) {
      final parts = trimmed.split(RegExp(r'\s+'));
      if (parts.length >= 2) {
        dimension = int.tryParse(parts[1]) ?? dimension;
      }
    } else if (trimmed.isNotEmpty &&
        !trimmed.startsWith('#') &&
        !RegExp(r'^[A-Za-z_]').hasMatch(trimmed)) {
      break;
    }
  }
  return (title: title, dimension: dimension);
}

SavedCubeLutEntry saveCubeLutToLibraryPlatform({
  required String title,
  required int dimension,
  required String cubeText,
  required String recipesDir,
}) {
  final cleanTitle = title.trim().isEmpty ? _defaultCubeLutTitle : title.trim();
  final slug = AppConstants.safeFileStem(cleanTitle);
  final lutKey = '$_cubeLutKeyPrefix$slug$_cubeFileExtension';
  final metaKey = '$lutKey$_cubeMetaFileSuffix';
  final savedAt = DateTime.now().millisecondsSinceEpoch;
  final mirror = requireIndexedDbMirror();
  mirror.put(
    recipesDir,
    lutKey,
    Uint8List.fromList(utf8.encode(cubeText)),
  );
  final metaPayload = jsonEncode(<String, Object?>{
    _cubeMetaTitleKey: cleanTitle,
    _cubeMetaDimensionKey: dimension,
    _cubeMetaSavedAtKey: savedAt,
  });
  mirror.put(
    recipesDir,
    metaKey,
    Uint8List.fromList(utf8.encode(metaPayload)),
  );
  return SavedCubeLutEntry(
    id: lutKey,
    title: cleanTitle,
    dimension: dimension,
    filePath: lutKey,
    savedAtEpochMs: savedAt,
  );
}

List<SavedCubeLutEntry> listSavedCubeLutsPlatform({
  required String recipesDir,
}) {
  final allEntries = requireIndexedDbMirror().entries(recipesDir);
  final entries = <SavedCubeLutEntry>[];
  for (final MapEntry(key: key, value: bytes) in allEntries.entries) {
    if (!key.startsWith(_cubeLutKeyPrefix) ||
        !key.toLowerCase().endsWith(_cubeFileExtension)) {
      continue;
    }
    try {
      final rawText = utf8.decode(bytes);
      final baseName = _fileNameOf(key)
          .replaceAll(RegExp(r'\.cube$', caseSensitive: false), '');
      final fallbackName = baseName.isEmpty ? _defaultCubeLutTitle : baseName;
      final header = _sniffWebCubeHeader(rawText, fallbackName);
      var title = header.title;
      var dimension = header.dimension;
      var savedAtEpochMs = 0;
      final metaBytes = allEntries['$key$_cubeMetaFileSuffix'];
      if (metaBytes != null && metaBytes.isNotEmpty) {
        try {
          final decoded = jsonDecode(utf8.decode(metaBytes));
          if (decoded is Map<String, Object?>) {
            final rawTitle = decoded[_cubeMetaTitleKey];
            if (rawTitle is String && rawTitle.trim().isNotEmpty) {
              title = rawTitle.trim();
            }
            final rawDim = decoded[_cubeMetaDimensionKey];
            if (rawDim is int && rawDim > 0) {
              dimension = rawDim;
            }
            final rawSavedAt = decoded[_cubeMetaSavedAtKey];
            if (rawSavedAt is int && rawSavedAt >= 0) {
              savedAtEpochMs = rawSavedAt;
            }
          }
        } on Object catch (metaErr, metaStack) {
          debugPrint(
            'filmic_recipe_io_web: ignoring malformed LUT metadata for $key: $metaErr\n$metaStack',
          );
        }
      }
      entries.add(
        SavedCubeLutEntry(
          id: key,
          title: title,
          dimension: dimension,
          filePath: key,
          savedAtEpochMs: savedAtEpochMs,
        ),
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        'filmic_recipe_io_web: skipping malformed IndexedDB LUT $key: $err\n$stackTrace',
      );
    }
  }
  entries.sort((a, b) {
    final byTime = b.savedAtEpochMs.compareTo(a.savedAtEpochMs);
    return byTime != 0 ? byTime : a.filePath.compareTo(b.filePath);
  });
  return entries;
}

String readSavedCubeLutTextPlatform(
  String filePath, {
  required String recipesDir,
}) {
  final lutKey = _resolveWebCubeLutKey(filePath, recipesDir);
  final stored = requireIndexedDbMirror().read(recipesDir, lutKey);
  if (stored == null) {
    throw StateError('Saved LUT not found in web library: $filePath');
  }
  return utf8.decode(stored);
}

bool deleteSavedCubeLutPlatform(
  String filePath, {
  required String recipesDir,
}) {
  final lutKey = _resolveWebCubeLutKey(filePath, recipesDir);
  final mirror = requireIndexedDbMirror();
  final removedLut = mirror.delete(recipesDir, lutKey);
  final removedMeta = mirror.delete(recipesDir, '$lutKey$_cubeMetaFileSuffix');
  return removedLut || removedMeta;
}
