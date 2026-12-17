import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/models/pro_studio_controls.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';
import 'storage_locations_io.dart';

const String _flutterTestEnvKey = 'FLUTTER_TEST';
const String _flutterTestTrueValue = 'true';

int _shareStagingNonce = 0;

typedef _RawFilmicRecipeFile = ({
  String filePath,
  String fileName,
  String rawText,
});

bool debugForceAsyncRecipeIoPlatformForTesting = false;

bool get _shouldRunRecipeIoSynchronously =>
    !debugForceAsyncRecipeIoPlatformForTesting &&
    Platform.environment[_flutterTestEnvKey] == _flutterTestTrueValue;

/// Resolves a user-supplied path: bare file names live in [recipesDir],
/// anything containing a path separator is used as given.
File _resolveRecipeFile(String path, String recipesDir) {
  final trimmed = path.trim();
  final isBareName =
      !trimmed.contains('/') && !trimmed.contains(Platform.pathSeparator);
  return File(isBareName ? joinStoragePath(recipesDir, trimmed) : trimmed);
}

String _resolveFilmicRecipeFileName({
  required String recipeName,
  String? customPath,
}) =>
    (customPath != null && customPath.trim().isNotEmpty)
        ? AppConstants.ensureFilmicExtension(customPath.trim())
        : AppConstants.slugifyFilmicFilename(recipeName);

String _writeFilmicRecipeFileSync({
  required String fileName,
  required String serializedFilmicJson,
  required String recipesDir,
}) {
  final file = _resolveRecipeFile(fileName, recipesDir);
  writeFileAtomically(file, utf8.encode(serializedFilmicJson));
  return file.path;
}

String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) =>
    _writeFilmicRecipeFileSync(
      fileName: _resolveFilmicRecipeFileName(
        recipeName: recipe.name,
        customPath: customPath,
      ),
      serializedFilmicJson: serializedFilmicJson,
      recipesDir: recipesDir,
    );

String Function() _buildSaveFilmicRecipeTask({
  required String fileName,
  required String serializedFilmicJson,
  required String recipesDir,
}) =>
    () => _writeFilmicRecipeFileSync(
          fileName: fileName,
          serializedFilmicJson: serializedFilmicJson,
          recipesDir: recipesDir,
        );

Future<String> saveFilmicRecipeAsyncPlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) {
  final fileName = _resolveFilmicRecipeFileName(
    recipeName: recipe.name,
    customPath: customPath,
  );
  if (_shouldRunRecipeIoSynchronously) {
    return SynchronousFuture<String>(
      _writeFilmicRecipeFileSync(
        fileName: fileName,
        serializedFilmicJson: serializedFilmicJson,
        recipesDir: recipesDir,
      ),
    );
  }
  return Isolate.run<String>(
    _buildSaveFilmicRecipeTask(
      fileName: fileName,
      serializedFilmicJson: serializedFilmicJson,
      recipesDir: recipesDir,
    ),
  );
}

List<_RawFilmicRecipeFile> _readRawFilmicRecipeFilesSync(String recipesDir) {
  final baseDir = Directory(recipesDir);
  if (!baseDir.existsSync()) {
    return const <_RawFilmicRecipeFile>[];
  }
  final files = baseDir
      .listSync()
      .whereType<File>()
      .where(
        (file) =>
            file.path.toLowerCase().endsWith(AppConstants.filmicFileExtension),
      )
      .toList()
    ..sort((a, b) => a.path.compareTo(b.path));

  final rawFiles = <_RawFilmicRecipeFile>[];
  for (final file in files) {
    try {
      final rawText = file.readAsStringSync();
      final nameSegments = file.uri.pathSegments;
      final fileName = nameSegments.isNotEmpty ? nameSegments.last : file.path;
      rawFiles.add(
        (filePath: file.path, fileName: fileName, rawText: rawText),
      );
    } on Object catch (err) {
      debugPrint(
        'filmic_recipe_io_native: skipping unreadable .filmic file ${file.path}: $err',
      );
    }
  }
  return rawFiles;
}

List<_RawFilmicRecipeFile> Function() _buildReadRawFilmicRecipeFilesTask(
  String recipesDir,
) =>
    () => _readRawFilmicRecipeFilesSync(recipesDir);

List<SavedFilmicRecipeEntry> _decodeRawFilmicRecipeFiles(
  List<_RawFilmicRecipeFile> rawFiles,
  FilmRecipe Function(String) decodeFn,
) {
  final entries = <SavedFilmicRecipeEntry>[];
  for (final item in rawFiles) {
    try {
      final decoded = decodeFn(item.rawText);
      entries.add(
        SavedFilmicRecipeEntry(
          filePath: item.filePath,
          fileName: item.fileName,
          recipe: decoded,
          rawFilmicContent: item.rawText,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        'filmic_recipe_io_native: skipping malformed .filmic file ${item.filePath}: $err',
      );
    }
  }
  return entries;
}

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) =>
    _decodeRawFilmicRecipeFiles(
      _readRawFilmicRecipeFilesSync(recipesDir),
      decodeFn,
    );

Future<List<SavedFilmicRecipeEntry>> listSavedFilmicRecipesAsyncPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) {
  if (_shouldRunRecipeIoSynchronously) {
    return SynchronousFuture<List<SavedFilmicRecipeEntry>>(
      listSavedFilmicRecipesPlatform(
        decodeFn: decodeFn,
        recipesDir: recipesDir,
      ),
    );
  }
  return Isolate.run<List<_RawFilmicRecipeFile>>(
    _buildReadRawFilmicRecipeFilesTask(recipesDir),
  ).then((rawFiles) => _decodeRawFilmicRecipeFiles(rawFiles, decodeFn));
}

bool deleteSavedFilmicRecipePlatform(
  String filePath, {
  required String recipesDir,
}) {
  final file = _resolveRecipeFile(filePath, recipesDir);
  if (file.existsSync()) {
    file.deleteSync();
    return true;
  }
  return false;
}

String readTextFilePlatform(String filePath, {required String recipesDir}) {
  final file = _resolveRecipeFile(filePath, recipesDir);
  if (!file.existsSync()) {
    throw FileSystemException('File does not exist', file.path);
  }
  return file.readAsStringSync();
}

Uint8List readBinaryFilePlatform(String filePath) {
  final file = File(filePath.trim());
  if (!file.existsSync()) {
    throw FileSystemException('File does not exist', file.path);
  }
  return file.readAsBytesSync();
}

Future<Uint8List> readBinaryFileAsyncPlatform(String filePath) {
  if (Platform.environment['FLUTTER_TEST'] == 'true') {
    return SynchronousFuture<Uint8List>(readBinaryFilePlatform(filePath));
  }
  final file = File(filePath.trim());
  return file.exists().then((exists) {
    if (!exists) {
      throw FileSystemException('File does not exist', file.path);
    }
    return file.readAsBytes();
  });
}

int fileByteLengthPlatform(String filePath) {
  try {
    final file = File(filePath.trim());
    if (file.existsSync()) {
      return file.lengthSync();
    }
  } on Object catch (err) {
    debugPrint(
      'filmic_recipe_io_native: failed to read length for $filePath: $err',
    );
  }
  return 0;
}

/// Path for a short-lived file in the OS temp directory (outside the roll, so
/// roll writes can never race with it).
String? scratchFilePathPlatform(String fileName) =>
    joinStoragePath(Directory.systemTemp.path, fileName);

const List<String> _exportedStemSuffixes = <String>[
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

void deleteFileIfExistsPlatform(String filePath) {
  final file = File(filePath.trim());
  try {
    if (file.existsSync()) {
      file.deleteSync();
    }
  } on FileSystemException catch (err) {
    debugPrint('filmic_recipe_io_native: failed to delete $filePath: $err');
  }
}

void ensureParentDirectoryExistsPlatform(String filePath) {
  final parent = File(filePath.trim()).parent;
  if (!parent.existsSync()) {
    parent.createSync(recursive: true);
  }
}

Future<int> deleteExportedFilesForStemPlatform({
  required String basename,
  required String exportDir,
}) {
  final trimmed = basename.trim();
  if (trimmed.isEmpty) {
    return SynchronousFuture<int>(0);
  }
  final dir = Directory(exportDir);
  if (!dir.existsSync()) {
    return SynchronousFuture<int>(0);
  }
  final safeStem = AppConstants.safeFileStem(trimmed);
  if (safeStem.isEmpty) {
    return SynchronousFuture<int>(0);
  }
  var deletedCount = 0;
  for (final suffix in _exportedStemSuffixes) {
    final file = File(joinStoragePath(dir.path, '$safeStem$suffix'));
    try {
      if (file.existsSync()) {
        file.deleteSync();
        deletedCount += 1;
      }
    } on FileSystemException catch (err) {
      debugPrint(
        'filmic_recipe_io_native: failed deleting exported file ${file.path}: $err',
      );
    }
  }
  return SynchronousFuture<int>(deletedCount);
}

String? allocateShareStagingPathPlatform(String fileName) {
  final shareDir = Directory(
    joinStoragePath(
      Directory.systemTemp.path,
      StorageConstants.shareStagingSubdir,
    ),
  );
  if (!shareDir.existsSync()) {
    shareDir.createSync(recursive: true);
  }
  final normalized = fileName.trim().replaceAll(r'\', '/').split('/').last;
  final dotIdx = normalized.lastIndexOf('.');
  final rawStem = dotIdx > 0 ? normalized.substring(0, dotIdx) : normalized;
  final rawExt = dotIdx > 0 ? normalized.substring(dotIdx) : '';
  final safeStem = AppConstants.safeFileStem(rawStem);
  final nonce =
      '${DateTime.now().microsecondsSinceEpoch}_${_shareStagingNonce++}';
  return joinStoragePath(shareDir.path, '${safeStem}_$nonce$rawExt');
}

bool replaceFileIfExistsPlatform({
  required String sourceTempPath,
  required String destinationPath,
}) {
  final source = File(sourceTempPath.trim());
  if (!source.existsSync()) {
    return false;
  }
  final destination = File(destinationPath.trim());
  if (Platform.isWindows && destination.existsSync()) {
    destination.deleteSync();
  }
  source.renameSync(destination.path);
  return true;
}

String stageShareFilePlatform({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
  required String exportDir,
}) {
  final shareDir = Directory(
    joinStoragePath(
      Directory.systemTemp.path,
      StorageConstants.shareStagingSubdir,
    ),
  );
  if (!shareDir.existsSync()) {
    shareDir.createSync(recursive: true);
  }
  final target = File(joinStoragePath(shareDir.path, fileName));
  writeFileAtomically(target, bytes);
  return target.path;
}

String Function() _buildStageShareFileTask({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
  required String exportDir,
}) =>
    () => stageShareFilePlatform(
          fileName: fileName,
          mimeType: mimeType,
          bytes: bytes,
          exportDir: exportDir,
        );

Future<String> stageShareFileAsyncPlatform({
  required String fileName,
  required String mimeType,
  required Uint8List bytes,
  required String exportDir,
}) {
  if (_shouldRunRecipeIoSynchronously) {
    return SynchronousFuture<String>(
      stageShareFilePlatform(
        fileName: fileName,
        mimeType: mimeType,
        bytes: bytes,
        exportDir: exportDir,
      ),
    );
  }
  return Isolate.run<String>(
    _buildStageShareFileTask(
      fileName: fileName,
      mimeType: mimeType,
      bytes: bytes,
      exportDir: exportDir,
    ),
  );
}

/// Native platforms pass `videoPath` directly to MediaStore / PHPhotoLibrary / desktop copy.
Future<({Uint8List bytes, String mimeType})?> readWebVideoBlobPlatform(
  String urlOrPath, {
  String? clipId,
}) =>
    SynchronousFuture<({Uint8List bytes, String mimeType})?>(null);

Future<void> persistWebVideoClipPlatform({
  required String clipId,
  required String blobUrl,
}) =>
    SynchronousFuture<void>(null);

Future<String?> restoreWebVideoClipUrlPlatform(String clipId) =>
    SynchronousFuture<String?>(null);

Future<void> deleteWebVideoClipPlatform(String clipId) =>
    SynchronousFuture<void>(null);

String _writeExportFile(
  String exportDir,
  String safeId,
  String suffix,
  List<int> bytes,
) {
  final file = File(joinStoragePath(exportDir, '$safeId$suffix'));
  writeFileAtomically(file, bytes);
  return file.path;
}

ExportedPhotoBundle _writeExportCaptureBundleWithSniffedExtensions({
  required String exportDir,
  required String safeId,
  required String primaryExt,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  String? dngExt,
  Uint8List? dngBytes,
  String? origSuffix,
  Uint8List? originalJpegBytes,
}) =>
    ExportedPhotoBundle(
      jpgPath: _writeExportFile(
        exportDir,
        safeId,
        primaryExt,
        jpegBytes,
      ),
      filmicSidecarPath: _writeExportFile(
        exportDir,
        safeId,
        AppConstants.filmicFileExtension,
        utf8.encode(serializedFilmicJson),
      ),
      dngPath: (dngBytes != null && dngBytes.isNotEmpty && dngExt != null)
          ? _writeExportFile(
              exportDir,
              safeId,
              dngExt,
              dngBytes,
            )
          : null,
      originalJpgPath: (originalJpegBytes != null &&
              originalJpegBytes.isNotEmpty &&
              origSuffix != null)
          ? _writeExportFile(
              exportDir,
              safeId,
              origSuffix,
              originalJpegBytes,
            )
          : null,
    );

ExportedPhotoBundle Function() _buildWriteExportCaptureBundleTask({
  required String exportDir,
  required String safeId,
  required String primaryExt,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  String? dngExt,
  Uint8List? dngBytes,
  String? origSuffix,
  Uint8List? originalJpegBytes,
}) =>
    () => _writeExportCaptureBundleWithSniffedExtensions(
          exportDir: exportDir,
          safeId: safeId,
          primaryExt: primaryExt,
          jpegBytes: jpegBytes,
          serializedFilmicJson: serializedFilmicJson,
          dngExt: dngExt,
          dngBytes: dngBytes,
          origSuffix: origSuffix,
          originalJpegBytes: originalJpegBytes,
        );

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
  final dngExt = (dngBytes != null && dngBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes).ext
      : null;
  final origFmt = (originalJpegBytes != null && originalJpegBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffEncodedImageContainer(originalJpegBytes)
      : null;
  return _writeExportCaptureBundleWithSniffedExtensions(
    exportDir: exportDir,
    safeId: safeId,
    primaryExt: primaryFmt.ext,
    jpegBytes: jpegBytes,
    serializedFilmicJson: serializedFilmicJson,
    dngExt: dngExt,
    dngBytes: dngBytes,
    origSuffix: origFmt?.originalSuffix,
    originalJpegBytes: originalJpegBytes,
  );
}

Future<ExportedPhotoBundle> exportCaptureBundleAsyncPlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  required String exportDir,
  Uint8List? dngBytes,
  Uint8List? originalJpegBytes,
}) {
  if (_shouldRunRecipeIoSynchronously) {
    return SynchronousFuture<ExportedPhotoBundle>(
      exportCaptureBundlePlatform(
        frameId: frameId,
        jpegBytes: jpegBytes,
        serializedFilmicJson: serializedFilmicJson,
        exportDir: exportDir,
        dngBytes: dngBytes,
        originalJpegBytes: originalJpegBytes,
      ),
    );
  }
  final safeId = AppConstants.safeFileStem(frameId);
  final primaryFmt =
      FilmicRecipeIoService.sniffEncodedImageContainer(jpegBytes);
  final dngExt = (dngBytes != null && dngBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes).ext
      : null;
  final origFmt = (originalJpegBytes != null && originalJpegBytes.isNotEmpty)
      ? FilmicRecipeIoService.sniffEncodedImageContainer(originalJpegBytes)
      : null;
  return Isolate.run<ExportedPhotoBundle>(
    _buildWriteExportCaptureBundleTask(
      exportDir: exportDir,
      safeId: safeId,
      primaryExt: primaryFmt.ext,
      jpegBytes: jpegBytes,
      serializedFilmicJson: serializedFilmicJson,
      dngExt: dngExt,
      dngBytes: dngBytes,
      origSuffix: origFmt?.originalSuffix,
      originalJpegBytes: originalJpegBytes,
    ),
  );
}

Future<String> exportCubeLutPlatform({
  required String fileName,
  required Uint8List cubeBytes,
  required String exportDir,
}) async {
  final file = File(joinStoragePath(exportDir, fileName));
  writeFileAtomically(file, cubeBytes);
  return file.path;
}

/// Persists one or more generated LUT artifacts (`.cube`, `.3dl`, 16-bit Hald
/// PNG, split pairs, or nested `OCIO v2` `config.ocio` + `luts/*.cube`) and
/// returns the primary exported path (directory root for nested bundles).
Future<String> exportLutBundlePlatform({
  required List<({String relativePath, Uint8List bytes})> artifacts,
  required String exportDir,
}) async {
  if (artifacts.isEmpty) {
    throw StateError('LUT export bundle produced no artifacts');
  }
  String? primaryPath;
  for (final artifact in artifacts) {
    final normalized = artifact.relativePath
        .replaceAll('\\', '/')
        .split('/')
        .where((seg) => seg.isNotEmpty && seg != '.' && seg != '..')
        .join(Platform.pathSeparator);
    if (normalized.isEmpty) {
      throw ArgumentError.value(
        artifact.relativePath,
        'relativePath',
        'Invalid empty LUT artifact path',
      );
    }
    final file = File(joinStoragePath(exportDir, normalized));
    if (!file.parent.existsSync()) {
      file.parent.createSync(recursive: true);
    }
    writeFileAtomically(file, artifact.bytes);
    primaryPath ??= file.path;
  }
  return primaryPath!;
}

String Function() _buildWriteExportRawNegativeTask({
  required String exportDir,
  required String safeId,
  required String rawExt,
  required Uint8List dngBytes,
}) =>
    () => _writeExportFile(exportDir, safeId, rawExt, dngBytes);

String exportRawNegativePlatform({
  required String frameId,
  required Uint8List dngBytes,
  required String exportDir,
}) {
  final safeId = AppConstants.safeFileStem(frameId);
  final rawFmt = FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes);
  return _writeExportFile(
    exportDir,
    safeId,
    rawFmt.ext,
    dngBytes,
  );
}

Future<String> exportRawNegativeAsyncPlatform({
  required String frameId,
  required Uint8List dngBytes,
  required String exportDir,
}) {
  if (_shouldRunRecipeIoSynchronously) {
    return SynchronousFuture<String>(
      exportRawNegativePlatform(
        frameId: frameId,
        dngBytes: dngBytes,
        exportDir: exportDir,
      ),
    );
  }
  final safeId = AppConstants.safeFileStem(frameId);
  final rawFmt = FilmicRecipeIoService.sniffRawNegativeContainer(dngBytes);
  return Isolate.run<String>(
    _buildWriteExportRawNegativeTask(
      exportDir: exportDir,
      safeId: safeId,
      rawExt: rawFmt.ext,
      dngBytes: dngBytes,
    ),
  );
}

const String _cubeFileExtension = '.cube';

Directory _cubeLutLibraryDir(String recipesDir) {
  final dir = Directory(
    joinStoragePath(recipesDir, StorageConstants.cubeLutLibrarySubdir),
  );
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }
  return dir;
}

const int _cubeHeaderSniffMaxBytes = 4096;

String _readCubeHeaderPrefixSync(File file) {
  final raf = file.openSync(mode: FileMode.read);
  try {
    final len = raf.lengthSync();
    final toRead =
        len < _cubeHeaderSniffMaxBytes ? len : _cubeHeaderSniffMaxBytes;
    if (toRead <= 0) {
      return '';
    }
    final bytes = raf.readSync(toRead);
    return utf8.decode(bytes, allowMalformed: true);
  } finally {
    raf.closeSync();
  }
}

({String title, int dimension}) _sniffCubeHeader(
  String cubeText,
  String fallbackName,
) {
  var title = fallbackName;
  var dim = 33;
  final lines = cubeText.split(RegExp(r'\r?\n'));
  for (final raw in lines) {
    final trimmed = raw.trim();
    if (trimmed.startsWith('TITLE')) {
      final rest = trimmed.substring(5).trim().replaceAll('"', '').trim();
      if (rest.isNotEmpty) {
        title = rest;
      }
    } else if (trimmed.startsWith('LUT_3D_SIZE')) {
      final parts = trimmed.split(RegExp(r'\s+'));
      if (parts.length >= 2) {
        dim = int.tryParse(parts[1]) ?? dim;
      }
    } else if (trimmed.isNotEmpty &&
        !trimmed.startsWith('#') &&
        !RegExp(r'^[A-Za-z_]').hasMatch(trimmed)) {
      break;
    }
  }
  return (title: title, dimension: dim);
}

SavedCubeLutEntry saveCubeLutToLibraryPlatform({
  required String title,
  required int dimension,
  required String cubeText,
  required String recipesDir,
}) {
  final dir = _cubeLutLibraryDir(recipesDir);
  final cleanTitle = title.trim().isEmpty ? 'Custom LUT' : title.trim();
  final slug = AppConstants.safeFileStem(cleanTitle);
  final fileName = '$slug$_cubeFileExtension';
  final file = File(joinStoragePath(dir.path, fileName));
  writeFileAtomically(file, utf8.encode(cubeText));
  final savedAt = DateTime.now().millisecondsSinceEpoch;
  return SavedCubeLutEntry(
    id: file.path,
    title: cleanTitle,
    dimension: dimension,
    filePath: file.path,
    savedAtEpochMs: savedAt,
  );
}

List<SavedCubeLutEntry> listSavedCubeLutsPlatform({
  required String recipesDir,
}) {
  final dir = Directory(
    joinStoragePath(recipesDir, StorageConstants.cubeLutLibrarySubdir),
  );
  if (!dir.existsSync()) {
    return const <SavedCubeLutEntry>[];
  }
  final entries = <SavedCubeLutEntry>[];
  for (final entity in dir.listSync()) {
    if (entity is! File ||
        !entity.path.toLowerCase().endsWith(_cubeFileExtension)) {
      continue;
    }
    try {
      final text = _readCubeHeaderPrefixSync(entity);
      final baseName = entity.uri.pathSegments.isNotEmpty
          ? entity.uri.pathSegments.last
              .replaceAll(RegExp(r'\.cube$', caseSensitive: false), '')
          : 'Custom LUT';
      final hdr = _sniffCubeHeader(text, baseName);
      final stat = entity.statSync();
      entries.add(
        SavedCubeLutEntry(
          id: entity.path,
          title: hdr.title,
          dimension: hdr.dimension,
          filePath: entity.path,
          savedAtEpochMs: stat.modified.millisecondsSinceEpoch,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        'filmic_recipe_io_native: skipping unreadable LUT ${entity.path}: $err',
      );
    }
  }
  entries.sort((a, b) => b.savedAtEpochMs.compareTo(a.savedAtEpochMs));
  return entries;
}

String readSavedCubeLutTextPlatform(
  String filePath, {
  required String recipesDir,
}) =>
    readTextFilePlatform(filePath, recipesDir: recipesDir);

bool deleteSavedCubeLutPlatform(
  String filePath, {
  required String recipesDir,
}) {
  final file = File(filePath);
  if (!file.existsSync()) {
    return false;
  }
  try {
    file.deleteSync();
    return true;
  } on FileSystemException catch (err) {
    debugPrint('filmic_recipe_io_native: delete LUT failed ($filePath): $err');
    return false;
  }
}
