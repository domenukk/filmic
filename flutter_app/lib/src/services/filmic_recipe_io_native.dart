import 'dart:io';
import 'dart:typed_data';

import '../core/constants/app_constants.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';

String _resolveRecipesDir(String? overrideDir) {
  final path = (overrideDir != null && overrideDir.trim().isNotEmpty)
      ? overrideDir.trim()
      : AppConstants.defaultFilmicRecipesDir;
  final dir = Directory(path);
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }
  return dir.path;
}

String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  String? customPath,
  String? recipesDirOverride,
}) {
  final String targetPath;
  if (customPath != null && customPath.trim().isNotEmpty) {
    final normalized = AppConstants.ensureFilmicExtension(customPath.trim());
    if (normalized.contains('/')) {
      targetPath = normalized;
    } else {
      final baseDir = _resolveRecipesDir(recipesDirOverride);
      targetPath = '$baseDir/$normalized';
    }
  } else {
    final baseDir = _resolveRecipesDir(recipesDirOverride);
    final fileName = AppConstants.slugifyFilmicFilename(recipe.name);
    targetPath = '$baseDir/$fileName';
  }

  final file = File(targetPath);
  file.parent.createSync(recursive: true);
  file.writeAsStringSync(serializedFilmicJson, flush: true);
  return file.path;
}

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  String? recipesDirOverride,
}) {
  final baseDir = Directory(_resolveRecipesDir(recipesDirOverride));
  if (!baseDir.existsSync()) {
    return const <SavedFilmicRecipeEntry>[];
  }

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
    } on Object {
      // Skip malformed files in directory scan without crashing the studio.
    }
  }
  return entries;
}

bool deleteSavedFilmicRecipePlatform(
  String filePath, {
  String? recipesDirOverride,
}) {
  final file = File(filePath);
  if (file.existsSync()) {
    file.deleteSync();
    return true;
  }
  return false;
}

String readTextFilePlatform(String filePath) {
  final file = File(filePath.trim());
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
  Uint8List? dngBytes,
  String? exportDirOverride,
}) {
  final dirPath = (exportDirOverride != null && exportDirOverride.trim().isNotEmpty)
      ? exportDirOverride.trim()
      : AppConstants.defaultFilmicExportsDir;
  final dir = Directory(dirPath);
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }

  final safeId = frameId.replaceAll(RegExp(r'[^A-Za-z0-9_-]'), '_');
  final jpgPath = '${dir.path}/$safeId.jpg';
  File(jpgPath).writeAsBytesSync(jpegBytes, flush: true);

  final filmicSidecarPath =
      '${dir.path}/$safeId${AppConstants.filmicFileExtension}';
  File(filmicSidecarPath).writeAsStringSync(serializedFilmicJson, flush: true);

  String? dngPath;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    dngPath = '${dir.path}/$safeId.dng';
    File(dngPath).writeAsBytesSync(dngBytes, flush: true);
  }

  return ExportedPhotoBundle(
    jpgPath: jpgPath,
    filmicSidecarPath: filmicSidecarPath,
    dngPath: dngPath,
  );
}
