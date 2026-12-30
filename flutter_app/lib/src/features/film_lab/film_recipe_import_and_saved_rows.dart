part of 'film_recipe_shelves.dart';

/// Unified single-row borderless `Import` shelf: three clear 1-tap actions
/// (`From File`, `From Photo`, `Paste`) supporting `.filmic` / `.json` presets,
/// `filmic://` links, Adobe/Iridas `.cube` 3D LUT files or clipboard text, and
/// embedded Filmic photo presets — with zero redundant text field or duplicate
/// paste buttons.
class FilmRecipeImportShelf extends ConsumerStatefulWidget {
  const FilmRecipeImportShelf({
    super.key,
    required this.onImported,
    this.onImportCustomCubeLut,
    this.onImportCustomCubeLutFromFile,
  });

  final VoidCallback onImported;
  final ValueChanged<String>? onImportCustomCubeLut;
  final ValueChanged<String>? onImportCustomCubeLutFromFile;

  @override
  ConsumerState<FilmRecipeImportShelf> createState() =>
      _FilmRecipeImportShelfState();
}

class _FilmRecipeImportShelfState extends ConsumerState<FilmRecipeImportShelf> {
  CameraCaptureStatus? _baselineStatus;

  @override
  void initState() {
    super.initState();
    _baselineStatus = ref.read(filmicStudioControllerProvider).captureStatus;
  }

  Future<void> _openRecipeOrLutFile(FilmicStudioController controller) async {
    final recipeIo = ref.read(filmicRecipeIoServiceProvider);
    final picked = await const PhotoImportService().pickFileWithExtensions(
      allowedExtensions: _recipeAndLutExtensions,
      recipeIo: recipeIo,
    );
    if (!mounted || picked == null || picked.bytes.isEmpty) {
      return;
    }
    final decoded = utf8.decode(picked.bytes, allowMalformed: true);
    if (picked.name.toLowerCase().endsWith(_cubeExtension) ||
        looksLikeCubeLutPayload(decoded)) {
      if (widget.onImportCustomCubeLut != null) {
        widget.onImportCustomCubeLut!(decoded);
        widget.onImported();
        return;
      }
      final applied = await controller.saveAndApplyCustomCubeLut(decoded);
      if (mounted && applied != null) {
        widget.onImported();
      }
      return;
    }
    final imported = controller.importRecipeDeepLinkOrJson(
      decoded,
      saveToLibrary: true,
    );
    if (mounted && imported) {
      widget.onImported();
    }
  }

  Future<void> _applyPayloadString(
    FilmicStudioController controller,
    String raw,
  ) async {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) {
      return;
    }
    if (!trimmed.contains('\n') &&
        trimmed.toLowerCase().endsWith(_cubeExtension)) {
      if (widget.onImportCustomCubeLutFromFile != null) {
        widget.onImportCustomCubeLutFromFile!(trimmed);
        widget.onImported();
        return;
      }
      final applied = await controller.saveAndApplyCustomCubeLutFromFile(
        trimmed,
      );
      if (mounted && applied != null) {
        widget.onImported();
      }
      return;
    }
    if (looksLikeCubeLutPayload(trimmed)) {
      if (widget.onImportCustomCubeLut != null) {
        widget.onImportCustomCubeLut!(trimmed);
        widget.onImported();
        return;
      }
      final applied = await controller.saveAndApplyCustomCubeLut(trimmed);
      if (mounted && applied != null) {
        widget.onImported();
      }
      return;
    }
    final imported = controller.importRecipeDeepLinkOrJson(
      trimmed,
      saveToLibrary: true,
    );
    if (mounted && imported) {
      widget.onImported();
    }
  }

  Future<void> _pasteAndApply(FilmicStudioController controller) async {
    final clipboardText = await controller.readClipboardRecipePayload();
    if (!mounted) {
      return;
    }
    if (clipboardText.trim().isEmpty) {
      controller.importRecipeDeepLinkOrJson('', saveToLibrary: true);
      return;
    }
    await _applyPayloadString(controller, clipboardText);
  }

  Future<void> _importFromPhoto(FilmicStudioController controller) async {
    final imported = await controller.pickAndImportPhotoXmpRecipe();
    if (mounted && imported) {
      widget.onImported();
    }
  }

  Widget _buildStatusBanner(CameraCaptureStatus currentStatus) {
    if (currentStatus == _baselineStatus) {
      return const Offstage(
        offstage: true,
        child: Text('', key: FilmicFilmLabKeys.filmicIoStatusBanner),
      );
    }
    if (currentStatus case final CaptureStatusFailed err) {
      return Padding(
        padding: const EdgeInsets.only(top: LayoutConstants.space2),
        child: Text(
          FilmicErrorSanitizer.sanitize(err.errorMessage),
          key: FilmicFilmLabKeys.filmicIoStatusBanner,
          maxLines: _statusMaxLines,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.safelightRedAccent,
          ),
        ),
      );
    }
    if (currentStatus case final CaptureStatusSucceeded ok
        when ok.summary.trim().isNotEmpty) {
      return Padding(
        padding: const EdgeInsets.only(top: LayoutConstants.space2),
        child: Text(
          ok.summary,
          key: FilmicFilmLabKeys.filmicIoStatusBanner,
          maxLines: _statusMaxLines,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.brassDialAccent,
          ),
        ),
      );
    }
    return const Offstage(
      offstage: true,
      child: Text('', key: FilmicFilmLabKeys.filmicIoStatusBanner),
    );
  }

  @override
  Widget build(BuildContext context) {
    final status = ref.watch(
      filmicStudioControllerProvider.select((s) => s.captureStatus),
    );
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space8,
        LayoutConstants.space2,
        LayoutConstants.space8,
        LayoutConstants.space2,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          PhotoLookMatchControls(
            onApplied: widget.onImported,
            onImportCustomCubeLut: widget.onImportCustomCubeLut,
            leadingButtons: <Widget>[
              BorderlessShelfActionButton(
                buttonKey: FilmicFilmLabKeys.openRecipeFileButton,
                label: FilmicFilmLabStrings.recipeImportOpenFileLabel,
                tooltip: FilmicFilmLabStrings.recipeImportOpenFileTooltip,
                icon: const FileOpenVectorIcon(
                  size: LayoutConstants.menuIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
                onTap: () => unawaited(_openRecipeOrLutFile(controller)),
              ),
              BorderlessShelfActionButton(
                buttonKey: FilmicFilmLabKeys.importPhotoXmpButton,
                label: FilmicFilmLabStrings.recipeImportPhotoXmpLabel,
                tooltip: FilmicFilmLabStrings.recipeImportPhotoXmpTooltip,
                icon: const PhotoXmpExtractVectorIcon(
                  size: LayoutConstants.menuIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
                onTap: () => unawaited(_importFromPhoto(controller)),
              ),
              BorderlessShelfActionButton(
                buttonKey: FilmicFilmLabKeys.pasteFilmicRecipeButton,
                label: FilmicFilmLabStrings.recipeImportPasteLabel,
                tooltip: FilmicFilmLabStrings.recipeImportPasteTooltip,
                icon: const ClipboardPasteVectorIcon(
                  size: LayoutConstants.menuIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
                onTap: () => unawaited(_pasteAndApply(controller)),
              ),
            ],
          ),
          _buildStatusBanner(status),
        ],
      ),
    );
  }
}

/// Standalone 1-tap `From File · Paste` import bar used when
/// `FilmStockCatalogPanel` renders outside a Riverpod `ProviderScope`.
class StandaloneImportShelf extends StatefulWidget {
  const StandaloneImportShelf({
    super.key,
    required this.onImportCubeText,
    this.onImportCubeFilePath,
    required this.onImported,
  });

  final ValueChanged<String> onImportCubeText;
  final ValueChanged<String>? onImportCubeFilePath;
  final VoidCallback onImported;

  @override
  State<StandaloneImportShelf> createState() => _StandaloneImportShelfState();
}

class _StandaloneImportShelfState extends State<StandaloneImportShelf> {
  Future<void> _openFile() async {
    final picked = await const PhotoImportService().pickFileWithExtensions(
      allowedExtensions: _recipeAndLutExtensions,
    );
    if (!mounted || picked == null || picked.bytes.isEmpty) {
      return;
    }
    final decoded = utf8.decode(picked.bytes, allowMalformed: true).trim();
    if (decoded.isEmpty) {
      return;
    }
    widget.onImportCubeText(decoded);
    widget.onImported();
  }

  Future<void> _pasteFromClipboard() async {
    final clip = await Clipboard.getData(Clipboard.kTextPlain);
    if (!mounted) {
      return;
    }
    final trimmed = clip?.text?.trim() ?? '';
    if (trimmed.isEmpty) {
      return;
    }
    if (!trimmed.contains('\n') &&
        trimmed.toLowerCase().endsWith(_cubeExtension) &&
        widget.onImportCubeFilePath != null) {
      widget.onImportCubeFilePath!(trimmed);
    } else {
      widget.onImportCubeText(trimmed);
    }
    widget.onImported();
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space2,
      ),
      child: FittedBox(
        fit: BoxFit.scaleDown,
        alignment: Alignment.centerLeft,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            BorderlessShelfActionButton(
              buttonKey: FilmicFilmLabKeys.openRecipeFileButton,
              label: FilmicFilmLabStrings.recipeImportOpenFileLabel,
              tooltip: FilmicFilmLabStrings.recipeImportOpenFileTooltip,
              icon: const FileOpenVectorIcon(
                size: LayoutConstants.menuIconSize,
                color: FilmicColors.seleniumSecondary,
              ),
              onTap: () => unawaited(_openFile()),
            ),
            BorderlessShelfActionButton(
              buttonKey: FilmicFilmLabKeys.pasteFilmicRecipeButton,
              label: FilmicFilmLabStrings.recipeImportPasteLabel,
              tooltip: FilmicFilmLabStrings.recipeImportPasteTooltip,
              icon: const ClipboardPasteVectorIcon(
                size: LayoutConstants.menuIconSize,
                color: FilmicColors.seleniumSecondary,
              ),
              onTap: () => unawaited(_pasteFromClipboard()),
            ),
          ],
        ),
      ),
    );
  }
}
