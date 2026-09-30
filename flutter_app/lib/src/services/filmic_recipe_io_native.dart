import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../core/constants/app_constants.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';
import 'storage_locations_io.dart';

/// Resolves a user-supplied path: bare file names live in [recipesDir],
/// anything containing a path separator is used as given.
File _resolveRecipeFile(String path, String recipesDir) {
  final trimmed = path.trim();
  final isBareName = !trimmed.contains('/') &&
      !trimmed.contains(Platform.pathSeparator);
  return File(isBareName ? joinStoragePath(recipesDir, trimmed) : trimmed);
}

String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) {
  final fileName = (customPath != null && customPath.trim().isNotEmpty)
      ? AppConstants.ensureFilmicExtension(customPath.trim())
      : AppConstants.slugifyFilmicFilename(recipe.name);
  final file = _resolveRecipeFile(fileName, recipesDir);
  writeFileAtomically(file, utf8.encode(serializedFilmicJson));
  return file.path;
}

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) {
  final baseDir = Directory(recipesDir);
  final entries = <SavedFilmicRecipeEntry>[];
  final files = baseDir
      .listSync()
      .whereType<File>()
      .where(
        (file) => file.path
            .toLowerCase()
            .endsWith(AppConstants.filmicFileExtension),
      )
      .toList()
    ..sort((a, b) => a.path.compareTo(b.path));

  for (final file in files) {
    try {
      final rawText = file.readAsStringSync();
      final decoded = decodeFn(rawText);
      final nameSegments = file.uri.pathSegments;
      final fileName = nameSegments.isNotEmpty ? nameSegments.last : file.path;
      entries.add(
        SavedFilmicRecipeEntry(
          filePath: file.path,
          fileName: fileName,
          recipe: decoded,
          rawFilmicContent: rawText,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        'filmic_recipe_io_native: skipping malformed .filmic file ${file.path}: $err',
      );
    }
  }
  return entries;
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

ExportedPhotoBundle exportCaptureBundlePlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  required String exportDir,
  Uint8List? dngBytes,
}) {
  final safeId = AppConstants.safeFileStem(frameId);
  final jpgFile = File(
    joinStoragePath(exportDir, '$safeId${AppConstants.jpegFileExtension}'),
  );
  writeFileAtomically(jpgFile, jpegBytes);

  final sidecarFile = File(
    joinStoragePath(exportDir, '$safeId${AppConstants.filmicFileExtension}'),
  );
  writeFileAtomically(sidecarFile, utf8.encode(serializedFilmicJson));

  String? dngPath;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    final dngFile = File(
      joinStoragePath(exportDir, '$safeId${AppConstants.dngFileExtension}'),
    );
    writeFileAtomically(dngFile, dngBytes);
    dngPath = dngFile.path;
  }

  return ExportedPhotoBundle(
    jpgPath: jpgFile.path,
    filmicSidecarPath: sidecarFile.path,
    dngPath: dngPath,
  );
}
