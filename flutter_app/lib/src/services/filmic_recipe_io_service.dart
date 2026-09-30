import 'dart:convert';

import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import '../rust/api/capture.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import 'capture_roll_blobs.dart';
import 'filmic_recipe_io_native.dart'
    if (dart.library.js_interop) 'filmic_recipe_io_web.dart';
import 'storage_locations.dart';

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
///
/// Recipes live in [StorageLocations.recipesDir] and exports in
/// [StorageLocations.exportsDir] (app storage on native, IndexedDB /
/// downloads on the web).
class FilmicRecipeIoService {
  const FilmicRecipeIoService({required this.locations});

  final StorageLocations locations;

  /// Saves a serialized `.filmic` JSON document to the recipe library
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
      recipesDir: locations.recipesDir,
    );
  }

  /// Lists all saved `.filmic` recipes from the recipe library.
  List<SavedFilmicRecipeEntry> listSavedFilmicRecipes(
    FilmRecipe Function(String) decodeFn,
  ) {
    return listSavedFilmicRecipesPlatform(
      decodeFn: decodeFn,
      recipesDir: locations.recipesDir,
    );
  }

  /// Deletes a saved `.filmic` recipe file.
  bool deleteSavedFilmicRecipe(String filePath) {
    return deleteSavedFilmicRecipePlatform(
      filePath,
      recipesDir: locations.recipesDir,
    );
  }

  /// Reads raw text from a `.filmic` or `.cube` file path.
  String readTextFile(String filePath) {
    return readTextFilePlatform(filePath, recipesDir: locations.recipesDir);
  }

  /// Reads raw bytes from a `.dng`, `.jpg`, or `.png` file on disk.
  Uint8List readBinaryFile(String filePath) {
    return readBinaryFilePlatform(filePath);
  }

  /// Safely reads raw bytes from a file, returning null if missing or unreadable.
  Uint8List? tryReadBinaryFile(String filePath) {
    try {
      return readBinaryFile(filePath);
    } on Object {
      return null;
    }
  }

  /// Writes a `.dng` + `.jpg` + `.filmic` sidecar bundle to the exports location.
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
      exportDir: exportDirOverride ?? locations.exportsDir,
    );
  }

  /// Exports a 33³ Adobe/Iridas `.cube` 3D LUT file (`${slug}.cube`) into
  /// [StorageLocations.exportsDir] mapping ACEScct -> Rec.709 through [recipe] via Rust `exportAcesCctLookCubeLut` (S7b).
  Future<String> exportLookCubeLutFile({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    String? recipeName,
  }) async {
    final effectiveName =
        (recipeName != null && recipeName.trim().isNotEmpty)
            ? recipeName.trim()
            : recipe.name.trim();
    final safeTitle = effectiveName.isEmpty
        ? 'Filmic Look'
        : effectiveName.replaceAll('"', "'");
    final filmicFileName = AppConstants.slugifyFilmicFilename(safeTitle);
    final stem = filmicFileName.endsWith(AppConstants.filmicFileExtension)
        ? filmicFileName.substring(
            0,
            filmicFileName.length - AppConstants.filmicFileExtension.length,
          )
        : filmicFileName;
    final cubeFileName = '$stem.cube';
    final cubeText = exportAcesCctLookCubeLut(
      recipe: recipe,
      stockId: stockId,
      title: safeTitle,
    );

    final exportStore = openCaptureRollBlobs(
      StorageLocations(
        recipesDir: locations.recipesDir,
        exportsDir: locations.exportsDir,
        rollDir: locations.exportsDir,
      ),
    );
    await exportStore.write(
      cubeFileName,
      Uint8List.fromList(utf8.encode(cubeText)),
    );
    return exportStore.describe(cubeFileName);
  }

  /// Copies a `.filmic` recipe document or `filmic://` deep link to the system clipboard.
  Future<void> copyTextToClipboard(String text) async {
    await Clipboard.setData(ClipboardData(text: text));
  }
}
