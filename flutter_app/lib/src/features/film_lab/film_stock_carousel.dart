import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s91_lut_and_spectral_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../../state/filmic_controller.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_lut_library_shelf.dart';
import 'film_recipe_shelves.dart';
import 'pro_lut_export_sheet.dart';
import 'recipe_qr_share_sheet.dart';

export 'film_recipe_shelves.dart';

part 'film_stock_carousel_row.dart';
part 'film_stock_thumb_dock.dart';

/// Separator `.cube` authors use when appending the lattice size to `TITLE`
/// (`Warm Amber 33x33x33`).
const String _lutLatticeSeparator = 'x';
const Duration _panelSwitchDuration = Duration(milliseconds: 180);
const int _stockExplanationMaxLines = 2;
const double _stockExplanationLineHeight = 1.35;
const double _stockCategoryDotDiameter = 7.0;
const double _stockMonoRingStroke = 1.4;
const double _shelfRevealAxisAlignment = 1.0;
const double _presetOptionsDialogMaxWidth = 320.0;
const double _presetOptionsSwatchTouchSize = LayoutConstants.minTouchTargetSize;
const int _presetOptionsSwatchesPerRow = 4;
const double _presetOptionsSwatchRingSize = 18.0;
const double _presetOptionsSwatchGapSize = 15.5;
const double _presetOptionsSwatchDotSize = 12.0;

bool _hasProviderScope(BuildContext context) =>
    context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null ||
    context.findAncestorWidgetOfExactType<ProviderScope>() != null;

/// LUT title shown in the Stocks header: the `.cube` title without a trailing
/// `NxNxN` lattice-size token, so the header never leaks the grid size.
String displayLutTitle(CustomLutSummary summary) {
  final dim = summary.dimension;
  final latticeToken = <int>[dim, dim, dim].join(_lutLatticeSeparator);
  final title = summary.title.trim();
  if (!title.endsWith(latticeToken)) {
    return title;
  }
  final stripped = title
      .substring(0, title.length - latticeToken.length)
      .trimRight();
  return stripped.isEmpty ? title : stripped;
}

/// Controls whether [FilmStockCatalogPanel] renders both scrollable stocks and
/// bottom thumb dock together, or omits the dock when `FilmLabWorkspace` pins
/// a separate [FilmStockThumbDock] beneath the scrolling list.
enum FilmStockCatalogDisplayMode { full, scrollableListOnly }

/// Borderless film stock catalog with scrollable built-in stocks and saved
/// presets on top, and the readable description plus primary actions
/// (`Save Preset · Import · Share`) anchored below within easy thumb reach.
class FilmStockCatalogPanel extends StatefulWidget {
  const FilmStockCatalogPanel({
    super.key,
    required this.catalog,
    required this.activeStockId,
    required this.customLutSummary,
    required this.onSelectStock,
    required this.onImportCustomCubeLut,
    this.displayMode = FilmStockCatalogDisplayMode.full,
    this.activeRecipeExplanation,
    this.onClearCustomCubeLut,
    this.onImportCustomCubeLutFromFile,
    this.onSaveQuickPreset,
    this.onShareQuickPreset,
    this.onExportCubeLut,
    this.activeShelf,
    this.onActiveShelfChanged,
    this.savedCubeLuts = const <SavedCubeLutEntry>[],
    this.activeSavedCubeLutId,
    this.customLutMixStrength =
        ProStudioPreferences.defaultCustomLutMixStrength,
    this.onSelectSavedCubeLut,
    this.onDeleteSavedCubeLut,
    this.onChangeCustomLutMixStrength,
  });

  final List<FilmStockPreset> catalog;
  final FilmStockId activeStockId;
  final FilmStockCatalogDisplayMode displayMode;
  final String? activeRecipeExplanation;
  final CustomLutSummary? customLutSummary;
  final ValueChanged<FilmStockId> onSelectStock;
  final ValueChanged<String> onImportCustomCubeLut;
  final VoidCallback? onClearCustomCubeLut;
  final ValueChanged<String>? onImportCustomCubeLutFromFile;
  final VoidCallback? onSaveQuickPreset;
  final VoidCallback? onShareQuickPreset;
  final VoidCallback? onExportCubeLut;
  final FilmStockActiveShelf? activeShelf;
  final ValueChanged<FilmStockActiveShelf>? onActiveShelfChanged;
  final List<SavedCubeLutEntry> savedCubeLuts;
  final String? activeSavedCubeLutId;
  final double customLutMixStrength;
  final ValueChanged<SavedCubeLutEntry>? onSelectSavedCubeLut;
  final ValueChanged<String>? onDeleteSavedCubeLut;
  final Future<void> Function(double strength)? onChangeCustomLutMixStrength;

  @override
  State<FilmStockCatalogPanel> createState() => _FilmStockCatalogPanelState();
}

class _FilmStockCatalogPanelState extends State<FilmStockCatalogPanel> {
  static final Expando<bool> _autoScrolledPositions = Expando<bool>(
    'film_stock_catalog_initial_scroll',
  );

  final GlobalKey _activePresetTileKey = GlobalKey();
  FilmStockActiveShelf _internalShelf = FilmStockActiveShelf.none;
  Map<String, Uint8List> _stockThumbnails = const <String, Uint8List>{};
  Object? _lastThumbnailSourceSignature;
  int _thumbnailRequestEpoch = 0;

  void _maybeRefreshStockThumbnails(
    FilmicStudioController ctrl,
    FilmicStudioState state,
    List<SavedFilmicRecipeEntry> customEntries,
  ) {
    final int? sourceBytesLen;
    if (state.filmLabGradesSelectedPhoto) {
      final photo = state.selectedCapture;
      final video = state.selectedVideoClip;
      if (photo != null) {
        sourceBytesLen = photo.summary.ungradedBmpBytes.isNotEmpty
            ? photo.summary.ungradedBmpBytes.length
            : (photo.summary.previewBmpBytes.isNotEmpty
                  ? photo.summary.previewBmpBytes.length
                  : null);
      } else if (video != null) {
        final ungraded = video.ungradedPosterBmpBytes;
        sourceBytesLen = (ungraded != null && ungraded.isNotEmpty)
            ? ungraded.length
            : (video.posterBmpBytes.isNotEmpty
                  ? video.posterBmpBytes.length
                  : null);
      } else {
        sourceBytesLen = null;
      }
    } else {
      final frame = state.liveFrame;
      sourceBytesLen = frame == null
          ? null
          : (frame.ungradedBmpBytes.isNotEmpty
                ? frame.ungradedBmpBytes.length
                : (frame.gradedBmpBytes.isNotEmpty
                      ? frame.gradedBmpBytes.length
                      : null));
    }
    if (sourceBytesLen == null) {
      return;
    }
    final signature = Object.hash(
      state.filmLabGradesSelectedPhoto,
      state.filmLabGradesSelectedPhoto ? state.selectedCapture?.id : null,
      state.filmLabGradesSelectedPhoto ? state.selectedVideoClip?.id : null,
      sourceBytesLen,
      customEntries.length,
      Object.hashAll(
        customEntries.map(
          (e) => Object.hash(e.recipe.name.trim(), e.recipe.hashCode),
        ),
      ),
    );
    if (_lastThumbnailSourceSignature == signature) {
      return;
    }
    _lastThumbnailSourceSignature = signature;
    final epoch = ++_thumbnailRequestEpoch;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || epoch != _thumbnailRequestEpoch) {
        return;
      }
      unawaited(
        ctrl.renderStockCatalogThumbnailsForCurrentSource().then((thumbs) {
          if (!mounted || epoch != _thumbnailRequestEpoch) {
            return;
          }
          if (thumbs.isEmpty) {
            _lastThumbnailSourceSignature = null;
            return;
          }
          setState(() => _stockThumbnails = thumbs);
        }),
      );
    });
  }

  @override
  void initState() {
    super.initState();
    _scheduleScrollActiveIntoView();
  }

  void _scheduleScrollActiveIntoView() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      final targetCtx = _activePresetTileKey.currentContext;
      final scrollable = targetCtx == null
          ? null
          : Scrollable.maybeOf(targetCtx);
      if (targetCtx == null || scrollable == null) {
        return;
      }
      final position = scrollable.position;
      if (_autoScrolledPositions[position] ?? false) {
        return;
      }
      _autoScrolledPositions[position] = true;
      final scrollableBox = scrollable.context.findRenderObject();
      final tileBox = targetCtx.findRenderObject();
      if (scrollableBox is RenderBox &&
          scrollableBox.hasSize &&
          tileBox is RenderBox &&
          tileBox.hasSize) {
        final topLeft = tileBox.localToGlobal(
          Offset.zero,
          ancestor: scrollableBox,
        );
        final bottomY = topLeft.dy + tileBox.size.height;
        if (topLeft.dy >= 0.0 && bottomY <= scrollableBox.size.height) {
          return;
        }
      }
      unawaited(
        Scrollable.ensureVisible(
          targetCtx,
          alignment: 0.5,
          duration: Duration.zero,
          curve: Curves.easeOutCubic,
        ),
      );
    });
  }

  FilmStockActiveShelf get _effectiveShelf =>
      widget.activeShelf ?? _internalShelf;

  void _setShelf(FilmStockActiveShelf next) {
    if (widget.onActiveShelfChanged != null) {
      widget.onActiveShelfChanged!(next);
    } else {
      setState(() => _internalShelf = next);
    }
  }

  FilmicStudioController? _maybeController(BuildContext context) {
    if (_hasProviderScope(context)) {
      return ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier);
    }
    return null;
  }

  Future<void> _handleExportSrgbCubeLut(BuildContext context) async {
    if (widget.onExportCubeLut != null) {
      widget.onExportCubeLut!();
      return;
    }
    final ctrl = _maybeController(context);
    if (ctrl != null) {
      await ctrl.exportActiveRecipeSrgbCubeLut();
    }
  }

  Future<void> _handleOpenProLutExport(BuildContext context) async {
    final ctrl = _maybeController(context);
    if (ctrl == null) {
      return;
    }
    final state = ProviderScope.containerOf(
      context,
      listen: false,
    ).read(filmicStudioControllerProvider);
    await showProLutExportSheet(
      context: context,
      recipeTitle: state.activeRecipe.name,
      initialOutputSpace: state.activeRecipe.colorSpace,
      onExport: (sel) => ctrl.exportActiveRecipeLutBundle(
        format: sel.format,
        inputSpace: sel.inputSpace,
        outputSpace: sel.outputSpace,
        dimension: sel.dimension,
        haldLevel: sel.haldLevel,
        headerProfile: sel.headerProfile,
        sdrHeadroomStops: sel.sdrHeadroomStops,
        runQa: sel.runQa,
      ),
    );
  }

  bool get _showsLutLibraryShelf =>
      widget.savedCubeLuts.isNotEmpty || widget.customLutSummary != null;

  @override
  Widget build(BuildContext context) {
    final summary = widget.customLutSummary;
    final activeLutLabel = summary == null ? null : displayLutTitle(summary);
    final showThumbDock = switch (widget.displayMode) {
      FilmStockCatalogDisplayMode.full => true,
      FilmStockCatalogDisplayMode.scrollableListOnly => false,
    };
    return Column(
      key: FilmicFilmLabKeys.emulsionsCatalogView,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (_showsLutLibraryShelf)
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
              vertical: LayoutConstants.space2,
            ),
            child: FilmLabLutLibraryShelf(
              savedLuts: widget.savedCubeLuts,
              activeLutId: widget.activeSavedCubeLutId,
              activeLutTitle: activeLutLabel,
              hasActiveCustomLut: summary != null,
              mixStrength: widget.customLutMixStrength,
              onSelectLut: (entry) => widget.onSelectSavedCubeLut?.call(entry),
              onDeleteLut: (id) => widget.onDeleteSavedCubeLut?.call(id),
              onClearActiveLut: widget.onClearCustomCubeLut,
              onChangeMixStrength: (strength) =>
                  widget.onChangeCustomLutMixStrength?.call(strength) ??
                  Future<void>.value(),
              onExportCubeLut: () =>
                  unawaited(_handleExportSrgbCubeLut(context)),
              onOpenProLutExport: _hasProviderScope(context)
                  ? () => unawaited(_handleOpenProLutExport(context))
                  : null,
            ),
          ),
        Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space10,
            vertical: LayoutConstants.space2,
          ),
          child: _buildRecipesAndStocksList(context),
        ),
        if (showThumbDock) ...<Widget>[
          const SizedBox(height: LayoutConstants.space4),
          FilmStockThumbDock(
            catalog: widget.catalog,
            activeStockId: widget.activeStockId,
            activeRecipeExplanation: widget.activeRecipeExplanation,
            customLutSummary: widget.customLutSummary,
            activeShelf: _effectiveShelf,
            onActiveShelfChanged: _setShelf,
            onImportCustomCubeLut: widget.onImportCustomCubeLut,
            onImportCustomCubeLutFromFile: widget.onImportCustomCubeLutFromFile,
            onSaveQuickPreset: widget.onSaveQuickPreset,
            onShareQuickPreset: widget.onShareQuickPreset,
          ),
        ],
      ],
    );
  }

  Widget _buildExportLutFooter(BuildContext context) {
    final hasProController = _hasProviderScope(context);
    final opensProSheet = hasProController && widget.onExportCubeLut == null;
    final exportButton = BorderlessShelfActionButton(
      buttonKey: FilmicFilmLabKeys.stocksExportCubeLutButton,
      label: FilmicFilmLabStrings.stocksExportLutLabel,
      tooltip: opensProSheet
          ? S91LutAndSpectralStrings.proLutButtonTooltip
          : S79GradingStrings.exportCubeActionTooltip,
      icon: const CubeLut3dVectorIcon(
        size: LayoutConstants.menuIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: () => unawaited(
        opensProSheet
            ? _handleOpenProLutExport(context)
            : _handleExportSrgbCubeLut(context),
      ),
    );
    return Padding(
      padding: const EdgeInsets.only(top: LayoutConstants.space4),
      child: Align(
        alignment: Alignment.centerLeft,
        child: FittedBox(
          fit: BoxFit.scaleDown,
          alignment: Alignment.centerLeft,
          child: KeyedSubtree(
            key: S79GradingKeys.lutShelfExportCubeButton,
            child: hasProController
                ? KeyedSubtree(
                    key: S91LutAndSpectralKeys.proLutExportButton,
                    child: exportButton,
                  )
                : exportButton,
          ),
        ),
      ),
    );
  }

  Widget _buildRecipesAndStocksList(BuildContext context) {
    if (!_hasProviderScope(context)) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildUnifiedPresetGrid(
            context: context,
            customEntries: const <SavedFilmicRecipeEntry>[],
            activeCustomEntry: null,
          ),
          if (!_showsLutLibraryShelf) _buildExportLutFooter(context),
        ],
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
        final ctrl = ref.read(filmicStudioControllerProvider.notifier);
        final customEntries = state.savedFilmicRecipes
            .where((entry) => isUserSavedFilmicRecipe(entry, widget.catalog))
            .toList(growable: false);
        _maybeRefreshStockThumbnails(ctrl, state, customEntries);
        final stashedCameraRecipe = ctrl.stashedCameraLookRecipe;
        final stashedName = stashedCameraRecipe?.name.trim() ?? '';
        final activeName = state.activeRecipe.name.trim();
        final hasDistinctCameraLookName =
            stashedName.isNotEmpty &&
            (stashedCameraRecipe?.filmStock != state.activeRecipe.filmStock ||
                stashedName.toLowerCase() != activeName.toLowerCase());
        final showCameraLookChip =
            state.filmLabGradesSelectedPhoto &&
            stashedCameraRecipe != null &&
            stashedCameraRecipe != state.activeRecipe;
        final cameraLookLabel = hasDistinctCameraLookName
            ? '${FilmicFilmLabStrings.stocksCameraLookPrefix}$stashedName'
            : FilmicFilmLabStrings.stocksCameraLookPrefix
                  .replaceFirst(StringConstants.readoutSeparator, '')
                  .trimRight();
        SavedFilmicRecipeEntry? activeCustomEntry;
        for (final entry in customEntries) {
          final isMatch =
              state.activeRecipe.name == entry.recipe.name &&
              (entry.recipe == state.activeRecipe ||
                  widget.catalog.every(
                    (p) =>
                        p.name.trim().toLowerCase() !=
                        entry.recipe.name.trim().toLowerCase(),
                  ));
          if (isMatch) {
            activeCustomEntry = entry;
            break;
          }
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            if (showCameraLookChip)
              Padding(
                padding: const EdgeInsets.only(bottom: LayoutConstants.space4),
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    alignment: Alignment.centerLeft,
                    child: _buildStocksActionChip(
                      buttonKey: FilmicFilmLabKeys.applyStashedCameraLookChip,
                      label: cameraLookLabel,
                      isActive: false,
                      icon: const RedevelopSparkVectorIcon(
                        size: LayoutConstants.menuIconSize,
                        isActive: false,
                        color: FilmicColors.seleniumSecondary,
                      ),
                      onTap: ctrl.applyStashedCameraLookInFilmLab,
                    ),
                  ),
                ),
              ),
            _buildUnifiedPresetGrid(
              context: context,
              customEntries: customEntries,
              activeCustomEntry: activeCustomEntry,
              stockThumbnails: _stockThumbnails,
              onSelectCustom: ctrl.loadSavedFilmicRecipe,
              onRecolorCustom: ctrl.updateSavedFilmicRecipeColor,
              onShareCustom: (e) => unawaited(
                showRecipeQrShareSheet(
                  context,
                  controller: ctrl,
                  recipeOverride: e.recipe,
                ),
              ),
              onDeleteCustom: (e) => ctrl.deleteSavedFilmicRecipe(e.filePath),
            ),
            if (!_showsLutLibraryShelf) _buildExportLutFooter(context),
          ],
        );
      },
    );
  }

  Future<void> _showCustomPresetOptionsSheet(
    BuildContext context, {
    required SavedFilmicRecipeEntry entry,
    required void Function(SavedFilmicRecipeEntry, String) onRecolor,
    required ValueChanged<SavedFilmicRecipeEntry> onShare,
    required ValueChanged<SavedFilmicRecipeEntry> onDelete,
  }) async {
    final displayName = entry.recipe.name.trim().isEmpty
        ? entry.fileName
        : entry.recipe.name.trim();
    await showDialog<void>(
      context: context,
      barrierColor: FilmicColors.obsidianChassis.withValues(
        alpha: LayoutConstants.frostedOverlayRailAlpha,
      ),
      builder: (dialogContext) {
        return Dialog(
          backgroundColor: Colors.transparent,
          elevation: 0.0,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              maxWidth: _presetOptionsDialogMaxWidth,
            ),
            child: FilmicFrostedOverlaySurface(
              padding: const EdgeInsets.all(LayoutConstants.space14),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  Text(
                    displayName,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.space10),
                  for (
                    var rowStart = 0;
                    rowStart < FilmicPresetAccentSwatch.values.length;
                    rowStart += _presetOptionsSwatchesPerRow
                  )
                    Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: <Widget>[
                        for (final swatch
                            in FilmicPresetAccentSwatch.values
                                .skip(rowStart)
                                .take(_presetOptionsSwatchesPerRow))
                          Semantics(
                            button: true,
                            selected: entry.accentColorHex == swatch.hex,
                            label:
                                '${FilmicFilmLabStrings.presetColorSwatchTooltipPrefix}${swatch.label}',
                            child: Tooltip(
                              message:
                                  '${FilmicFilmLabStrings.presetColorSwatchTooltipPrefix}${swatch.label}',
                              excludeFromSemantics: true,
                              preferBelow: false,
                              child: InkWell(
                                customBorder: const CircleBorder(),
                                onTap: () {
                                  onRecolor(entry, swatch.hex);
                                  Navigator.of(dialogContext).pop();
                                },
                                child: SizedBox.square(
                                  dimension: _presetOptionsSwatchTouchSize,
                                  child: Center(
                                    child: Container(
                                      width: _presetOptionsSwatchRingSize,
                                      height: _presetOptionsSwatchRingSize,
                                      alignment: Alignment.center,
                                      decoration: BoxDecoration(
                                        shape: BoxShape.circle,
                                        color:
                                            entry.accentColorHex == swatch.hex
                                            ? FilmicColors.silverHalidePrimary
                                            : Colors.transparent,
                                      ),
                                      child: Container(
                                        width: _presetOptionsSwatchGapSize,
                                        height: _presetOptionsSwatchGapSize,
                                        alignment: Alignment.center,
                                        decoration: BoxDecoration(
                                          shape: BoxShape.circle,
                                          color:
                                              entry.accentColorHex == swatch.hex
                                              ? FilmicColors.obsidianChassis
                                              : Colors.transparent,
                                        ),
                                        child: Container(
                                          width: _presetOptionsSwatchDotSize,
                                          height: _presetOptionsSwatchDotSize,
                                          decoration: BoxDecoration(
                                            shape: BoxShape.circle,
                                            color: Color(swatch.argb),
                                          ),
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),
                      ],
                    ),
                  const SizedBox(height: LayoutConstants.space10),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: <Widget>[
                      BorderlessShelfActionButton(
                        buttonKey: FilmicFilmLabKeys.shareSavedFilmic(
                          entry.fileName,
                        ),
                        label: FilmicFilmLabStrings.stocksShareLabel,
                        icon: const ExportShareVectorIcon(
                          size: LayoutConstants.menuIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                        onTap: () {
                          Navigator.of(dialogContext).pop();
                          onShare(entry);
                        },
                      ),
                      BorderlessShelfActionButton(
                        buttonKey: FilmicFilmLabKeys.deleteSavedFilmic(
                          entry.fileName,
                        ),
                        label: FilmicFilmLabStrings.stocksDeletePresetLabel,
                        icon: const TrashCanVectorIcon(
                          size: LayoutConstants.menuIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                        onTap: () {
                          Navigator.of(dialogContext).pop();
                          onDelete(entry);
                        },
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _buildUnifiedPresetGrid({
    required BuildContext context,
    required List<SavedFilmicRecipeEntry> customEntries,
    required SavedFilmicRecipeEntry? activeCustomEntry,
    Map<String, Uint8List> stockThumbnails = const <String, Uint8List>{},
    ValueChanged<SavedFilmicRecipeEntry>? onSelectCustom,
    void Function(SavedFilmicRecipeEntry, String)? onRecolorCustom,
    ValueChanged<SavedFilmicRecipeEntry>? onShareCustom,
    ValueChanged<SavedFilmicRecipeEntry>? onDeleteCustom,
  }) {
    final hasActiveCustom = activeCustomEntry != null;
    final tiles = <Widget>[
      for (final preset in widget.catalog)
        () {
          final isSelected =
              !hasActiveCustom && preset.id == widget.activeStockId;
          final tile = _FilmStockRow.fromBuiltIn(
            preset: preset,
            isSelected: isSelected,
            thumbnailBmpBytes: stockThumbnails[preset.slug],
            onTap: () => widget.onSelectStock(preset.id),
          );
          return isSelected
              ? KeyedSubtree(key: _activePresetTileKey, child: tile)
              : tile;
        }(),
      for (final entry in customEntries)
        () {
          final isSelected =
              activeCustomEntry != null &&
              activeCustomEntry.filePath == entry.filePath;
          final tile = _FilmStockRow.fromSavedPreset(
            entry: entry,
            catalog: widget.catalog,
            isSelected: isSelected,
            thumbnailBmpBytes: stockThumbnails[entry.recipe.name.trim()],
            onTap: () => onSelectCustom?.call(entry),
            onLongPress:
                (onRecolorCustom != null &&
                    onShareCustom != null &&
                    onDeleteCustom != null)
                ? () => unawaited(
                    _showCustomPresetOptionsSheet(
                      context,
                      entry: entry,
                      onRecolor: onRecolorCustom,
                      onShare: onShareCustom,
                      onDelete: onDeleteCustom,
                    ),
                  )
                : null,
          );
          return isSelected
              ? KeyedSubtree(key: _activePresetTileKey, child: tile)
              : tile;
        }(),
    ];
    final rows = <Widget>[];
    for (var i = 0; i < tiles.length; i += 2) {
      final first = tiles[i];
      final second = i + 1 < tiles.length ? tiles[i + 1] : null;
      rows.add(
        Padding(
          padding: const EdgeInsets.only(bottom: LayoutConstants.space2),
          child: Row(
            children: <Widget>[
              Expanded(child: first),
              const SizedBox(width: LayoutConstants.space6),
              Expanded(child: second ?? const SizedBox.shrink()),
            ],
          ),
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        ...rows,
        if (_hasProviderScope(context) &&
            widget.activeStockId != FilmStockId.standard)
          Consumer(
            builder: (context, ref, _) {
              final stockIntensity = ref.watch(
                filmicStudioControllerProvider.select(
                  (s) => s.activeRecipe.stockIntensity,
                ),
              );
              final ctrl = ref.read(filmicStudioControllerProvider.notifier);
              return FilmicDialRowPadding(
                verticalPadding: 0.0,
                child: TactileDialRow(
                  dialKey: GradingToolsKeys.stockIntensityDial,
                  label: GradingToolsStrings.stockStrengthLabel,
                  semanticsLabel: GradingToolsStrings.stockStrengthSemantics,
                  iconKind: DialParameterIconKind.saturation,
                  value: stockIntensity,
                  min: GradingToolsBounds.minStockIntensity,
                  max: GradingToolsBounds.maxStockIntensity,
                  step: GradingToolsBounds.stockIntensityStep,
                  defaultValue: GradingToolsBounds.defaultStockIntensity,
                  accentColor: stockIntensity < 0.995
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.silverHalidePrimary,
                  formatted: DialReadoutFormat.percent(stockIntensity),
                  formatValue: DialReadoutFormat.percent,
                  onChanged: (val) => ctrl.updateRecipe(
                    ref
                        .read(filmicStudioControllerProvider)
                        .activeRecipe
                        .copyWith(stockIntensity: val),
                  ),
                ),
              );
            },
          ),
      ],
    );
  }
}
