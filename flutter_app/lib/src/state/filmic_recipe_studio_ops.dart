import 'dart:async' show unawaited;

import '../core/constants/app_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../rust/api.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../services/filmic_bridge_service.dart';
import '../services/filmic_recipe_io_service.dart';
import '../services/native_share_service.dart';

/// Delegate operations for .filmic recipes, 3D LUTs, and darkroom file imports/exports.
abstract final class FilmicRecipeStudioOps {
  /// Parses, validates, and activates a custom `.cube` 3D LUT in Rust.
  static CustomLutSummary? importCustomCubeLut({
    required String cubeText,
    required FilmicBridgeService bridge,
    required FilmicStudioState state,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
    required void Function() refreshViewfinder,
  }) {
    try {
      final summary = bridge.parseCustomCubeLut(cubeText);
      updateState((s) => s.copyWith(
            customLutSummary: summary.latticePoints > 0 ? summary : null,
            clearCustomLutSummary: summary.latticePoints == 0,
            captureStatus: CaptureStatusSucceeded(
              summary: summary.latticePoints > 0
                  ? 'Applied 3D LUT "${summary.title}" (${summary.dimension}³)'
                  : 'Cleared custom 3D LUT; restored built-in film stock LUT',
              processingTimeMs: 0.5,
            ),
          ));
      refreshViewfinder();
      return summary;
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
      return null;
    }
  }

  /// Saves the active recipe to a `.filmic` file on disk.
  static String? saveActiveRecipeAsFilmicFile({
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required FilmicStudioState state,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
    String? customPath,
  }) {
    try {
      final serialized = bridge.toJson(state.activeRecipe);
      final savedPath = recipeIo.saveRecipeToFilmicFile(
        recipe: state.activeRecipe,
        serializedFilmicJson: serialized,
        customPath: customPath,
      );
      final updatedList = recipeIo.listSavedFilmicRecipes(bridge.fromJson);
      updateState((s) => s.copyWith(
            savedFilmicRecipes: updatedList,
            lastSavedFilmicPath: savedPath,
            lastExportedDeepLink: bridge.encodeDeepLink(state.activeRecipe),
            captureStatus: CaptureStatusSucceeded(
              summary: 'Saved "${state.activeRecipe.name}" to library',
              processingTimeMs: 0.4,
            ),
          ));
      return savedPath;
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
      return null;
    }
  }

  /// Imports a `.filmic` file path, JSON, or deep-link.
  static bool importRecipeDeepLinkOrJson({
    required String input,
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required FilmicStudioState state,
    required void Function(FilmRecipe) onApplyRecipe,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
    bool saveToLibrary = false,
  }) {
    final trimmed = input.trim();
    if (trimmed.isEmpty) {
      updateState((s) => s.copyWith(
            captureStatus: const CaptureStatusFailed(
              errorMessage:
                  'Provide a .filmic file path, .filmic JSON, or filmic:// link',
            ),
          ));
      return false;
    }
    try {
      final imported =
          trimmed.startsWith(AppConstants.recipeDeepLinkSchemePrefix)
              ? bridge.decodeDeepLink(trimmed)
              : bridge.fromJson(trimmed);
      onApplyRecipe(imported);
      if (saveToLibrary) {
        saveActiveRecipeAsFilmicFile(
          bridge: bridge,
          recipeIo: recipeIo,
          state: state,
          updateState: updateState,
        );
      } else {
        final updatedList = recipeIo.listSavedFilmicRecipes(bridge.fromJson);
        updateState((s) => s.copyWith(
              savedFilmicRecipes: updatedList,
              captureStatus: CaptureStatusSucceeded(
                summary:
                    'Imported "${imported.name}" (${AppConstants.filmicFileExtension})',
                processingTimeMs: 0.4,
              ),
            ));
      }
      return true;
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
      return false;
    }
  }

  /// Exports the selected capture bundle and opens native share sheet / camera roll export.
  static ExportedPhotoBundle? exportSelectedCaptureBundle({
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required FilmicStudioState state,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
    NativeShareService? shareService,
    String? exportDirOverride,
  }) {
    final current = state.selectedCapture;
    if (current == null) {
      return null;
    }
    try {
      final serializedFilmic = bridge.toJson(current.recipeSnapshot);
      final bundle = recipeIo.exportCaptureBundle(
        frameId: current.id,
        jpegBytes: current.developedResult.jpegBytes,
        serializedFilmicJson: serializedFilmic,
        dngBytes: current.developedResult.dngBytes,
        exportDirOverride: exportDirOverride,
      );
      if (shareService != null) {
        unawaited(
          shareService.exportAndSharePhotoBundle(
            bundle,
            message: '${current.stockPreset.name} · ${current.recipeSnapshot.name}',
          ),
        );
      }
      updateState((s) => s.copyWith(
            lastExportedBundle: bundle,
            captureStatus: CaptureStatusSucceeded(
              summary:
                  'Exported ${bundle.jpgPath}${bundle.dngPath != null ? ", ${bundle.dngPath}" : ""}',
              processingTimeMs: 0.8,
            ),
          ));
      return bundle;
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
      return null;
    }
  }

  /// Shares the selected photo bundle via the native iOS / Android Share Sheet.
  static Future<bool> shareSelectedCapture({
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required NativeShareService shareService,
    required FilmicStudioState state,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
  }) async {
    final current = state.selectedCapture;
    if (current == null) {
      return false;
    }
    final bundle = exportSelectedCaptureBundle(
      bridge: bridge,
      recipeIo: recipeIo,
      state: state,
      updateState: updateState,
      shareService: shareService,
    );
    return bundle != null;
  }

  /// Shares the active recipe deep link and file via native share sheet.
  static Future<bool> shareActiveRecipe({
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required NativeShareService shareService,
    required FilmicStudioState state,
  }) async {
    final link = bridge.encodeDeepLink(state.activeRecipe);
    return shareService.shareText(
      text: link,
      subject: 'Filmic Recipe: ${state.activeRecipe.name}',
    );
  }

  /// Imports an external photo file.
  static bool importExternalPhotoFile({
    required String filePath,
    required FilmicBridgeService bridge,
    required FilmicRecipeIoService recipeIo,
    required FilmicStudioState state,
    required void Function({
      required CaptureMode mode,
      required FilmStockPreset stockPreset,
      required FilmRecipe recipe,
      required DevelopedPhotoResult developed,
      RawMetadataInfo? rawMetadata,
      required String summary,
    }) recordCapture,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
  }) {
    final trimmed = filePath.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    try {
      final bytes = recipeIo.readBinaryFile(trimmed);
      final isDng = trimmed.toLowerCase().endsWith('.dng');
      final RawMetadataInfo? metadata =
          isDng ? bridge.inspectDngMetadata(bytes) : null;
      final developed = isDng
          ? bridge.developDngFileBytes(
              dngBytes: bytes,
              recipe: state.activeRecipe,
              stockId: state.activeStockId,
            )
          : bridge.developEncodedPhoto(
              encodedBytes: bytes,
              recipe: state.activeRecipe,
              stockId: state.activeStockId,
            );
      recordCapture(
        mode: isDng ? CaptureMode.singleRawDng : CaptureMode.singleFilmJpeg,
        stockPreset: state.activeStockPreset,
        recipe: state.activeRecipe,
        developed: developed,
        rawMetadata: metadata,
        summary:
            'Imported & developed $trimmed (${developed.width}x${developed.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
      );
      return true;
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
      return false;
    }
  }
}
