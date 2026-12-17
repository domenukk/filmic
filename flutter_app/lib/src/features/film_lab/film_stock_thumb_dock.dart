part of 'film_stock_carousel.dart';

/// Pinned bottom thumb dock shared by `FilmLabWorkspace`'s `Stocks` tab and
/// standalone [FilmStockCatalogPanel]: keeps the readable active-stock
/// description, inline `Save Preset` / 1-tap `Import` shelf, and
/// `Save Preset · Import · Share` buttons anchored within thumb reach.
class FilmStockThumbDock extends StatelessWidget {
  const FilmStockThumbDock({
    super.key,
    required this.catalog,
    required this.activeStockId,
    required this.activeShelf,
    required this.onActiveShelfChanged,
    required this.onImportCustomCubeLut,
    this.activeRecipeExplanation,
    this.customLutSummary,
    this.onImportCustomCubeLutFromFile,
    this.onSaveQuickPreset,
    this.onShareQuickPreset,
    this.showActionBar = true,
  });

  final List<FilmStockPreset> catalog;
  final FilmStockId activeStockId;
  final String? activeRecipeExplanation;
  final CustomLutSummary? customLutSummary;
  final FilmStockActiveShelf activeShelf;
  final ValueChanged<FilmStockActiveShelf> onActiveShelfChanged;
  final ValueChanged<String> onImportCustomCubeLut;
  final ValueChanged<String>? onImportCustomCubeLutFromFile;
  final VoidCallback? onSaveQuickPreset;
  final VoidCallback? onShareQuickPreset;

  /// When `false` (inside `FilmLabWorkspace`, where preset actions live
  /// inline in the single header row), hides the standalone second row.
  final bool showActionBar;

  bool _isBuiltInTitle(String name) {
    final lower = name.trim().toLowerCase();
    return lower.isEmpty ||
        catalog.any((p) => p.name.trim().toLowerCase() == lower);
  }

  String _fallbackFor(String stockName) {
    final trimmed = stockName.trim();
    return trimmed.isEmpty
        ? FilmicFilmLabStrings.recipeNameHint
        : '$trimmed${FilmicFilmLabStrings.recipeSavedDefaultSuffix}';
  }

  void _toggle(FilmStockActiveShelf target) {
    onActiveShelfChanged(
      activeShelf == target ? FilmStockActiveShelf.none : target,
    );
  }

  void _commitNameOnly(BuildContext context, String name) {
    if (!_hasProviderScope(context)) {
      return;
    }
    final container = ProviderScope.containerOf(context, listen: false);
    final current = container.read(filmicStudioControllerProvider).activeRecipe;
    final ctrl = container.read(filmicStudioControllerProvider.notifier);
    final nextName = name.trim();
    if (nextName.isNotEmpty && nextName != current.name) {
      ctrl.updateRecipe(current.copyWith(name: nextName));
    }
  }

  void _savePreset(
    BuildContext context,
    String typed, {
    String? description,
    String? accentColorHex,
  }) {
    if (onSaveQuickPreset != null) {
      onSaveQuickPreset!();
      onActiveShelfChanged(FilmStockActiveShelf.none);
      return;
    }
    if (_hasProviderScope(context)) {
      final container = ProviderScope.containerOf(context, listen: false);
      final state = container.read(filmicStudioControllerProvider);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      final name = typed.trim().isNotEmpty
          ? typed.trim()
          : _fallbackFor(state.activeStockPreset.name);
      final trimmedDesc = description?.trim();
      final nextRecipe = state.activeRecipe.copyWith(
        name: name,
        description: (trimmedDesc != null && trimmedDesc.isNotEmpty)
            ? trimmedDesc
            : state.activeRecipe.description,
      );
      if (nextRecipe != state.activeRecipe) {
        ctrl.updateRecipe(nextRecipe);
      }
      ctrl.saveActiveRecipeAsFilmicFile(
        customName: name,
        customDescription: trimmedDesc,
        accentColorHex: accentColorHex,
      );
    }
    onActiveShelfChanged(FilmStockActiveShelf.none);
  }

  void _sharePreset(BuildContext context) {
    if (onShareQuickPreset != null) {
      onShareQuickPreset!();
      return;
    }
    if (_hasProviderScope(context)) {
      final ctrl = ProviderScope.containerOf(context, listen: false)
          .read(filmicStudioControllerProvider.notifier);
      unawaited(showRecipeQrShareSheet(context, controller: ctrl));
    }
  }

  Widget _buildSaveRecipeShelf(BuildContext context, String stockName) {
    if (!_hasProviderScope(context)) {
      return FilmRecipeSaveShelf(
        initialName: '',
        fallbackName: _fallbackFor(stockName),
        onCommitMetadata: (name) => _commitNameOnly(context, name),
        onSave: (name) => _savePreset(context, name),
        onCancel: () => onActiveShelfChanged(FilmStockActiveShelf.none),
      );
    }
    return Consumer(
      builder: (context, ref, _) {
        final state = ref
            .watch(
              filmicStudioControllerProvider.select(
                FilmicStudioWorkspaceSelectorsX.selectRecipeStudioSlice,
              ),
            )
            .state;
        final cur = state.activeRecipe.name.trim();
        final isBuiltIn = _isBuiltInTitle(cur);
        final curDesc = state.activeRecipe.description.trim();
        final presetDesc = state.activeStockPreset.recipe.description.trim();
        final initialDesc =
            (!isBuiltIn && curDesc != presetDesc) ? curDesc : '';
        final existingCustom = isBuiltIn
            ? null
            : state.savedFilmicRecipes
                .where((e) => e.recipe.name.trim() == cur)
                .firstOrNull;
        return FilmRecipeSaveShelf(
          initialName: isBuiltIn ? '' : cur,
          initialDescription: initialDesc,
          initialAccentColorHex: existingCustom?.accentColorHex,
          fallbackName: _fallbackFor(state.activeStockPreset.name),
          onCommitMetadata: (name) => _commitNameOnly(context, name),
          onSave: (name) => _savePreset(context, name),
          onSaveWithColor: (name, colorHex) =>
              _savePreset(context, name, accentColorHex: colorHex),
          onSaveWithMetadata: (name, desc, colorHex) => _savePreset(
            context,
            name,
            description: desc,
            accentColorHex: colorHex,
          ),
          onCancel: () => onActiveShelfChanged(FilmStockActiveShelf.none),
        );
      },
    );
  }

  Widget _buildActiveShelf(BuildContext context, String stockName) {
    return switch (activeShelf) {
      FilmStockActiveShelf.none => const SizedBox.shrink(
          key: FilmicFilmLabKeys.cubeLutEditorClosed,
        ),
      FilmStockActiveShelf.saveRecipe => KeyedSubtree(
          key: FilmicFilmLabKeys.saveRecipeShelfOpen,
          child: _buildSaveRecipeShelf(context, stockName),
        ),
      FilmStockActiveShelf.importRecipe => KeyedSubtree(
          key: FilmicFilmLabKeys.importRecipeShelfOpen,
          child: _hasProviderScope(context)
              ? FilmRecipeImportShelf(
                  onImported: () =>
                      onActiveShelfChanged(FilmStockActiveShelf.none),
                  onImportCustomCubeLut: onImportCustomCubeLut,
                  onImportCustomCubeLutFromFile: onImportCustomCubeLutFromFile,
                )
              : StandaloneImportShelf(
                  onImportCubeText: onImportCustomCubeLut,
                  onImportCubeFilePath: onImportCustomCubeLutFromFile,
                  onImported: () =>
                      onActiveShelfChanged(FilmStockActiveShelf.none),
                ),
        ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final isSaveOpen = activeShelf == FilmStockActiveShelf.saveRecipe;
    final isImportOpen = activeShelf == FilmStockActiveShelf.importRecipe;
    final activePreset =
        catalog.where((p) => p.id == activeStockId).firstOrNull;
    final customDesc = activeRecipeExplanation?.trim() ?? '';
    final presetDesc = activePreset?.recipe.description.trim() ?? '';
    final useBuiltInDesc = _hasProviderScope(context) &&
        _isBuiltInTitle(
          ProviderScope.containerOf(context, listen: false)
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .name,
        );
    final explanation = useBuiltInDesc
        ? (presetDesc.isNotEmpty
            ? presetDesc
            : (customDesc.isNotEmpty
                ? customDesc
                : (activePreset?.tagline ?? '')))
        : (customDesc.isNotEmpty
            ? customDesc
            : (presetDesc.isNotEmpty
                ? presetDesc
                : (activePreset?.tagline ?? '')));
    final showExplanation = !isSaveOpen &&
        !isImportOpen &&
        customLutSummary == null &&
        explanation.isNotEmpty;
    final hasDockBody =
        showExplanation || isSaveOpen || isImportOpen || showActionBar;
    if (!hasDockBody) {
      return const SizedBox.shrink(
        key: FilmicFilmLabKeys.cubeLutEditorClosed,
      );
    }
    return DecoratedBox(
      decoration: const BoxDecoration(
        border: Border(
          top: BorderSide(
            color: FilmicColors.hairlineDivider,
            width: LayoutConstants.fineHairlineThickness,
          ),
        ),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          if (showExplanation)
            Padding(
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space14,
                LayoutConstants.space8,
                LayoutConstants.space14,
                LayoutConstants.space6,
              ),
              child: Text(
                explanation,
                key: FilmicFilmLabKeys.activeStockExplanationText,
                maxLines: _stockExplanationMaxLines,
                overflow: TextOverflow.ellipsis,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                  height: _stockExplanationLineHeight,
                ),
              ),
            ),
          AnimatedSwitcher(
            duration: _panelSwitchDuration,
            switchInCurve: Curves.easeOutCubic,
            switchOutCurve: Curves.easeInCubic,
            transitionBuilder: (child, animation) => ClipRect(
              child: SizeTransition(
                sizeFactor: animation,
                axisAlignment: _shelfRevealAxisAlignment,
                child: FadeTransition(opacity: animation, child: child),
              ),
            ),
            child: _buildActiveShelf(context, activePreset?.name ?? ''),
          ),
          if (showActionBar)
            FilmStockPresetActionBar(
              catalog: catalog,
              activeShelf: activeShelf,
              onToggleShelf: _toggle,
              onSharePreset: () => _sharePreset(context),
            ),
        ],
      ),
    );
  }
}

/// Single-row borderless preset action strip (`Save Preset · Import · Share`,
/// plus contextual `Delete` for a selected user preset) embedded directly in
/// `FilmLabHeaderBar` on `Stocks` so no redundant second row is needed.
class FilmStockPresetActionBar extends StatelessWidget {
  const FilmStockPresetActionBar({
    super.key,
    required this.catalog,
    required this.activeShelf,
    required this.onToggleShelf,
    required this.onSharePreset,
    this.padding = const EdgeInsets.symmetric(
      horizontal: LayoutConstants.space8,
    ),
  });

  final List<FilmStockPreset> catalog;
  final FilmStockActiveShelf activeShelf;
  final ValueChanged<FilmStockActiveShelf> onToggleShelf;
  final VoidCallback onSharePreset;
  final EdgeInsetsGeometry padding;

  static const double _minLabeledInlineWidth = 250.0;
  static const double _fullIconTouchInlineWidth = 192.0;
  static const double _mediumIconTouchInlineWidth = 172.0;
  static const double _mediumIconTouchWidth = 40.0;
  static const double _compactIconTouchWidth = 36.0;

  @override
  Widget build(BuildContext context) {
    final isSaveOpen = activeShelf == FilmStockActiveShelf.saveRecipe;
    final isImportOpen = activeShelf == FilmStockActiveShelf.importRecipe;
    return LayoutBuilder(
      builder: (context, constraints) {
        final maxW = constraints.maxWidth;
        final showLabels = !maxW.isFinite || maxW >= _minLabeledInlineWidth;
        final iconMinWidth =
            showLabels || !maxW.isFinite || maxW >= _fullIconTouchInlineWidth
                ? LayoutConstants.minTouchTargetSize
                : (maxW >= _mediumIconTouchInlineWidth
                    ? _mediumIconTouchWidth
                    : _compactIconTouchWidth);
        final row = Row(
          key: FilmicFilmLabKeys.stocksPresetActionBar,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            _buildStocksActionChip(
              buttonKey: FilmicFilmLabKeys.stocksQuickSavePresetButton,
              label: FilmicFilmLabStrings.stocksSaveRecipeLabel,
              showLabel: showLabels,
              minWidth: iconMinWidth,
              semanticsLabel: isSaveOpen
                  ? FilmicFilmLabStrings.filmLabCloseSaveRecipeTooltip
                  : FilmicFilmLabStrings.stocksSaveRecipeLabel,
              isActive: isSaveOpen,
              icon: PresetBookmarkVectorIcon(
                size: LayoutConstants.menuIconSize,
                isActive: isSaveOpen,
                color: isSaveOpen
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
              ),
              onTap: () => onToggleShelf(FilmStockActiveShelf.saveRecipe),
            ),
            SizedBox(
              width: showLabels ? LayoutConstants.space2 : 0.0,
            ),
            _buildStocksActionChip(
              buttonKey: FilmicFilmLabKeys.stocksQuickImportButton,
              label: FilmicFilmLabStrings.stocksImportLabel,
              showLabel: showLabels,
              minWidth: iconMinWidth,
              semanticsLabel: isImportOpen
                  ? FilmicFilmLabStrings.filmLabCloseImportTooltip
                  : FilmicFilmLabStrings.stocksImportLabel,
              isActive: isImportOpen,
              icon: RecipeSaveVectorIcon(
                size: LayoutConstants.menuIconSize,
                color: isImportOpen
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
              ),
              onTap: () => onToggleShelf(FilmStockActiveShelf.importRecipe),
            ),
            SizedBox(
              width: showLabels ? LayoutConstants.space2 : 0.0,
            ),
            _buildStocksActionChip(
              buttonKey: FilmicFilmLabKeys.stocksQuickSharePresetButton,
              label: FilmicFilmLabStrings.stocksShareLabel,
              showLabel: showLabels,
              minWidth: iconMinWidth,
              isActive: false,
              icon: const ExportShareVectorIcon(
                size: LayoutConstants.menuIconSize,
                color: FilmicColors.seleniumSecondary,
              ),
              onTap: onSharePreset,
            ),
            if (_hasProviderScope(context))
              Consumer(
                builder: (context, ref, _) {
                  final slice = ref.watch(
                    filmicStudioControllerProvider.select(
                      FilmicStudioWorkspaceSelectorsX.selectRecipeStudioSlice,
                    ),
                  );
                  final state = slice.state;
                  final selectedCustom = state.savedFilmicRecipes
                      .where(
                        (e) =>
                            isUserSavedFilmicRecipe(e, catalog) &&
                            e.recipe.name == state.activeRecipe.name &&
                            (e.recipe == state.activeRecipe ||
                                catalog.every(
                                  (p) =>
                                      p.name.trim().toLowerCase() !=
                                      e.recipe.name.trim().toLowerCase(),
                                )),
                      )
                      .firstOrNull;
                  if (selectedCustom == null) {
                    return const SizedBox.shrink();
                  }
                  return Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      SizedBox(
                        width: showLabels ? LayoutConstants.space2 : 0.0,
                      ),
                      _buildStocksActionChip(
                        buttonKey: FilmicFilmLabKeys.deleteSavedFilmic(
                          selectedCustom.fileName,
                        ),
                        label: FilmicFilmLabStrings.stocksDeletePresetLabel,
                        showLabel: showLabels,
                        minWidth: iconMinWidth,
                        isActive: false,
                        icon: const TrashCanVectorIcon(
                          size: LayoutConstants.menuIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                        onTap: () => ref
                            .read(filmicStudioControllerProvider.notifier)
                            .deleteSavedFilmicRecipe(
                              selectedCustom.filePath,
                            ),
                      ),
                    ],
                  );
                },
              ),
          ],
        );
        return HorizontalEdgeFadeMask(
          stops: LayoutConstants.horizontalEdgeFadeShaderStops,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const BouncingScrollPhysics(),
            padding: padding,
            child: row,
          ),
        );
      },
    );
  }
}

Widget _buildStocksActionChip({
  required Key buttonKey,
  required String label,
  String? semanticsLabel,
  required bool isActive,
  required Widget icon,
  required VoidCallback onTap,
  bool showLabel = true,
  double minWidth = LayoutConstants.minTouchTargetSize,
}) {
  final effectiveSemantics = semanticsLabel ?? label;
  return Semantics(
    button: true,
    toggled: isActive,
    label: effectiveSemantics,
    excludeSemantics: true,
    onTap: onTap,
    child: Tooltip(
      message: effectiveSemantics,
      excludeFromSemantics: true,
      preferBelow: false,
      child: InkWell(
        key: buttonKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
            minWidth: minWidth,
          ),
          child: Center(
            widthFactor: LayoutConstants.unscaledCropFactor,
            heightFactor: LayoutConstants.unscaledCropFactor,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space4,
                vertical: LayoutConstants.space4,
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      icon,
                      if (showLabel) ...<Widget>[
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          label,
                          maxLines: 1,
                          softWrap: false,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: isActive
                                ? FilmicColors.silverHalidePrimary
                                : FilmicColors.seleniumSecondary,
                            fontWeight:
                                isActive ? FontWeight.w600 : FontWeight.w500,
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: isActive),
                ],
              ),
            ),
          ),
        ),
      ),
    ),
  );
}
