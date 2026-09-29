import 'package:flutter/services.dart';

import '../rust/recipe.dart';
import 'filmic_recipe_io_native.dart'
    if (dart.library.js_interop) 'filmic_recipe_io_web.dart';

/// Immutable record of a saved `.filmic` film recipe file on disk or browser storage.
class SavedFilmicRecipeEntry {
  const SavedFilmicRecipeEntry({
    required this.filePath,
    required this.fileName,
    required this.recipe,
    required this.rawFilmicContent,
  });

  final String filePath;
  final String fileName;
  final FilmRecipe recipe;
  final String rawFilmicContent;
}

/// Immutable paths of an exported Darkroom capture bundle (`.dng` + `.jpg` + `.filmic` sidecar).
class ExportedPhotoBundle {
  const ExportedPhotoBundle({
    required this.jpgPath,
    required this.filmicSidecarPath,
    this.dngPath,
  });

  final String jpgPath;
  final String filmicSidecarPath;
  final String? dngPath;
}

/// Cross-platform `.filmic` recipe file & photo bundle I/O service.
class FilmicRecipeIoService {
  const FilmicRecipeIoService({this.recipesDirectoryOverride});

  final String? recipesDirectoryOverride;

  /// Saves a serialized `.filmic` JSON document to disk (or Web download/storage)
  /// and returns the canonical `.filmic` file path.
  String saveRecipeToFilmicFile({
    required FilmRecipe recipe,
    required String serializedFilmicJson,
    String? customPath,
  }) {
    return saveFilmicRecipePlatform(
      recipe: recipe,
      serializedFilmicJson: serializedFilmicJson,
      customPath: customPath,
      recipesDirOverride: recipesDirectoryOverride,
    );
  }

  /// Lists all saved `.filmic` recipes from the recipes directory (or Web storage).
  List<SavedFilmicRecipeEntry> listSavedFilmicRecipes(
    FilmRecipe Function(String) decodeFn,
  ) {
    return listSavedFilmicRecipesPlatform(
      decodeFn: decodeFn,
      recipesDirOverride: recipesDirectoryOverride,
    );
  }

  /// Deletes a saved `.filmic` recipe file.
  bool deleteSavedFilmicRecipe(String filePath) {
    return deleteSavedFilmicRecipePlatform(
      filePath,
      recipesDirOverride: recipesDirectoryOverride,
    );
  }

  /// Reads raw text from a `.filmic` or `.cube` file path.
  String readTextFile(String filePath) {
    return readTextFilePlatform(filePath);
  }

  /// Reads raw bytes from a `.dng`, `.jpg`, or `.png` file on disk.
  Uint8List readBinaryFile(String filePath) {
    return readBinaryFilePlatform(filePath);
  }

  /// Writes a `.dng` + `.jpg` + `.filmic` sidecar bundle to disk.
  ExportedPhotoBundle exportCaptureBundle({
    required String frameId,
    required Uint8List jpegBytes,
    required String serializedFilmicJson,
    Uint8List? dngBytes,
    String? exportDirOverride,
  }) {
    return exportCaptureBundlePlatform(
      frameId: frameId,
      jpegBytes: jpegBytes,
      serializedFilmicJson: serializedFilmicJson,
      dngBytes: dngBytes,
      exportDirOverride: exportDirOverride,
    );
  }

  /// Copies a `.filmic` recipe document or `filmic://` deep link to the system clipboard.
  Future<void> copyTextToClipboard(String text) async {
    await Clipboard.setData(ClipboardData(text: text));
  }
}
