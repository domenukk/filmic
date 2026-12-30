part of 'filmic_controller.dart';

/// Photo-embedded XMP recipe import, recipe deep-link sharing, and clipboard
/// recipe helpers split from `filmic_controller_io.dart`.
extension FilmicStudioControllerRecipeShareAndImportX
    on FilmicStudioController {
  static const String _cubeBareExtension = 'cube';

  /// Imports an embedded [FilmRecipe] from a shared JPEG or DNG photo on disk (`S6.8`).
  bool importRecipeFromPhotoFile(
    String filePath, {
    bool saveToLibrary = false,
    bool applyToSelectedRollItem = false,
  }) {
    try {
      final recipe = _bridge.importRecipeFromPhotoPath(filePath);
      _finalizeImportedRecipe(
        recipe: recipe,
        saveToLibrary: saveToLibrary,
        applyToSelectedRollItem: applyToSelectedRollItem,
        summary: 'Imported recipe "${recipe.name}" from photo',
        processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
      );
      return true;
    } on Object catch (err) {
      _reportIoError('importRecipeFromPhotoFile($filePath)', err);
      return false;
    }
  }

  /// Imports an embedded [FilmRecipe] from in-memory JPEG or DNG photo bytes (`S6.8`).
  bool importRecipeFromPhotoBytes(
    Uint8List bytes, {
    bool saveToLibrary = false,
    bool applyToSelectedRollItem = false,
  }) {
    try {
      final recipe = _bridge.extractRecipeFromPhotoBytes(bytes);
      _finalizeImportedRecipe(
        recipe: recipe,
        saveToLibrary: saveToLibrary,
        applyToSelectedRollItem: applyToSelectedRollItem,
        summary: 'Imported recipe "${recipe.name}" from photo metadata',
        processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
      );
      return true;
    } on Object catch (err) {
      _reportIoError('importRecipeFromPhotoBytes', err);
      return false;
    }
  }

  /// Shares the active (or selected Darkroom item's) recipe link and metadata via the
  /// native/W3C Share Sheet, invoking `shareText` before clipboard I/O so Web user
  /// activation never expires.
  Future<bool> shareActiveRecipe({bool preferSelectedRollItem = false}) async {
    final targetRecipe = _resolveShareableFilmSimRecipe(
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final link = _bridge.preferredShareLink(targetRecipe);
    final shared = await const NativeShareService().shareText(
      text: targetRecipe.formatShareableRecipeText(link),
      subject: 'Filmic Recipe: ${targetRecipe.name}',
    );
    await _recipeIo.copyTextToClipboard(link);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: CaptureStatusSucceeded(
          summary: shared
              ? StringConstants.recipeSharedLinkSummary
              : StringConstants.recipeCopiedLinkSummary,
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return shared;
  }

  /// Shares a saved [SavedFilmicRecipeEntry] from the library (calling `shareText`
  /// before async clipboard write to preserve browser transient user activation).
  Future<String> shareSavedFilmicRecipe(SavedFilmicRecipeEntry entry) async {
    final link = _bridge.preferredShareLink(entry.recipe);
    await const NativeShareService().shareText(
      text: entry.recipe.formatShareableRecipeText(link),
      subject: 'Filmic Recipe: ${entry.recipe.name}',
    );
    await _recipeIo.copyTextToClipboard(link);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: CaptureStatusSucceeded(
          summary: 'Shared "${entry.recipe.name}" link & copied to clipboard',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return link;
  }

  /// Opens a system/browser file picker for a Filmic-graded JPEG, PNG, JXL, WebP, or DNG photo and extracts its embedded XMP Film Sim.
  Future<bool> pickAndImportPhotoXmpRecipe({bool saveToLibrary = true}) async {
    final result = await const PhotoImportService()
        .pickFileWithExtensionsResult(
          allowedExtensions: PhotoImportService.photoXmpRecipeExtensions,
          recipeIo: _recipeIo,
        );
    if (_session == null) {
      return false;
    }
    final PickedFilePayload picked;
    switch (result) {
      case MediaPickCancelled<PickedFilePayload>():
        return false;
      case MediaPickFailed<PickedFilePayload>(:final reason):
        _failCaptureWithMessage(_currentState, reason);
        return false;
      case MediaPickSelected<PickedFilePayload>(:final value):
        picked = value;
    }
    return importRecipeFromPhotoBytes(
      picked.bytes,
      saveToLibrary: saveToLibrary,
    );
  }

  /// Opens a system/browser file picker for an Adobe/Iridas `.cube` 3D LUT file and activates it.
  Future<CustomLutSummary?> pickAndImportCubeLutFile() async {
    final result = await const PhotoImportService()
        .pickFileWithExtensionsResult(
          allowedExtensions: const <String>[_cubeBareExtension],
          recipeIo: _recipeIo,
        );
    if (_session == null) {
      return null;
    }
    final PickedFilePayload picked;
    switch (result) {
      case MediaPickCancelled<PickedFilePayload>():
        return null;
      case MediaPickFailed<PickedFilePayload>(:final reason):
        _failCaptureWithMessage(_currentState, reason);
        return null;
      case MediaPickSelected<PickedFilePayload>(:final value):
        picked = value;
    }
    return saveAndApplyCustomCubeLut(utf8.decode(picked.bytes));
  }

  /// Reads a recipe payload (`filmic://` deep link, `.filmic` JSON, or file path) from clipboard.
  Future<String> readClipboardRecipePayload() =>
      _recipeIo.readTextFromClipboard();
}
