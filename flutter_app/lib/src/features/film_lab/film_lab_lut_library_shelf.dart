import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s91_lut_and_spectral_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/pro_studio_controls.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../dials/tactile_dial_row.dart';

/// Borderless persistent `.cube` 3D LUT library shelf, monochrome `.cube`
/// export action, and tactile mix-strength slider rendered inside Film Lab `Stocks`.
class FilmLabLutLibraryShelf extends StatelessWidget {
  const FilmLabLutLibraryShelf({
    super.key = FilmicFilmLabKeys.filmLabSavedLutShelf,
    required this.savedLuts,
    required this.activeLutId,
    this.activeLutTitle,
    required this.hasActiveCustomLut,
    required this.mixStrength,
    required this.onSelectLut,
    required this.onDeleteLut,
    this.onClearActiveLut,
    required this.onChangeMixStrength,
    this.onExportCubeLut,
    this.onOpenProLutExport,
  });

  static const double _mixDialStep = 0.05;
  static const double _deleteIconSize = LayoutConstants.inlineIconSize;

  final List<SavedCubeLutEntry> savedLuts;
  final String? activeLutId;
  final String? activeLutTitle;
  final bool hasActiveCustomLut;
  final double mixStrength;
  final ValueChanged<SavedCubeLutEntry> onSelectLut;
  final ValueChanged<String> onDeleteLut;
  final VoidCallback? onClearActiveLut;
  final Future<void> Function(double strength) onChangeMixStrength;
  final VoidCallback? onExportCubeLut;
  final VoidCallback? onOpenProLutExport;

  @override
  Widget build(BuildContext context) {
    final canExport = onExportCubeLut != null;
    if (savedLuts.isEmpty && !hasActiveCustomLut && !canExport) {
      return const SizedBox.shrink();
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (savedLuts.isNotEmpty || canExport)
          Padding(
            padding: const EdgeInsets.only(bottom: LayoutConstants.space4),
            child: HorizontalEdgeFadeMask(
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    if (savedLuts.isNotEmpty) ...<Widget>[
                      Text(
                        FilmicFilmLabStrings.filmLabLutLibraryLabel,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.seleniumSecondary,
                          letterSpacing: LayoutConstants.headerLetterSpacing,
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space8),
                      for (final (idx, entry) in savedLuts.indexed) ...<Widget>[
                        if (idx > 0)
                          const SizedBox(width: LayoutConstants.space4),
                        _SavedLutShelfItem(
                          entry: entry,
                          isActive: entry.id == activeLutId,
                          onSelect: () => onSelectLut(entry),
                          onDelete: () => onDeleteLut(entry.id),
                        ),
                      ],
                    ],
                    if (canExport) ...<Widget>[
                      if (savedLuts.isNotEmpty)
                        const SizedBox(width: LayoutConstants.space8),
                      _ExportCubeLutShelfAction(onTap: onExportCubeLut!),
                    ],
                    if (onOpenProLutExport != null) ...<Widget>[
                      const SizedBox(width: LayoutConstants.space4),
                      _ProLutExportShelfAction(onTap: onOpenProLutExport!),
                    ],
                  ],
                ),
              ),
            ),
          ),
        if (hasActiveCustomLut) ...<Widget>[
          if (activeLutTitle != null &&
              activeLutTitle!.trim().isNotEmpty &&
              (activeLutId == null ||
                  savedLuts.every((entry) => entry.id != activeLutId)))
            Padding(
              padding: const EdgeInsets.only(
                left: LayoutConstants.space4,
                bottom: LayoutConstants.space2,
              ),
              child: Row(
                children: <Widget>[
                  const CubeLut3dVectorIcon(
                    size: LayoutConstants.menuIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  const SizedBox(width: LayoutConstants.space6),
                  Expanded(
                    child: Text(
                      activeLutTitle!.trim(),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.silverHalidePrimary,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  if (onClearActiveLut != null)
                    Semantics(
                      button: true,
                      label: FilmicFilmLabStrings.filmStockCatalogClearLutPill,
                      child: Tooltip(
                        message:
                            FilmicFilmLabStrings.filmStockCatalogClearLutPill,
                        excludeFromSemantics: true,
                        preferBelow: false,
                        child: InkWell(
                          key: FilmicFilmLabKeys.clearCustomCubeLutButton,
                          customBorder: const CircleBorder(),
                          onTap: onClearActiveLut,
                          child: const SizedBox.square(
                            dimension: LayoutConstants.minTouchTargetSize,
                            child: Center(
                              child: ClosePanelVectorIcon(
                                size: LayoutConstants.inlineIconSize,
                                color: FilmicColors.seleniumSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          Padding(
            padding: const EdgeInsets.only(bottom: LayoutConstants.space4),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: TactileDialRow(
                    key: FilmicFilmLabKeys.filmLabCustomLutMixDial,
                    label: FilmicFilmLabStrings.filmLabLutMixLabel,
                    value: mixStrength,
                    min: ProStudioPreferences.minCustomLutMixStrength,
                    max: ProStudioPreferences.maxCustomLutMixStrength,
                    step: _mixDialStep,
                    defaultValue:
                        ProStudioPreferences.defaultCustomLutMixStrength,
                    accentColor: FilmicColors.brassDialAccent,
                    formatted: DialReadoutFormat.percent(mixStrength),
                    formatValue: DialReadoutFormat.percent,
                    onChanged: (next) => unawaited(onChangeMixStrength(next)),
                  ),
                ),
                if (onClearActiveLut != null &&
                    activeLutId != null &&
                    savedLuts.any((entry) => entry.id == activeLutId))
                  Semantics(
                    button: true,
                    label: FilmicFilmLabStrings.filmStockCatalogClearLutPill,
                    child: Tooltip(
                      message:
                          FilmicFilmLabStrings.filmStockCatalogClearLutPill,
                      excludeFromSemantics: true,
                      preferBelow: false,
                      child: InkWell(
                        key: FilmicFilmLabKeys.clearCustomCubeLutButton,
                        customBorder: const CircleBorder(),
                        onTap: onClearActiveLut,
                        child: const SizedBox.square(
                          dimension: LayoutConstants.minTouchTargetSize,
                          child: Center(
                            child: ClosePanelVectorIcon(
                              size: LayoutConstants.inlineIconSize,
                              color: FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}

class _SavedLutShelfItem extends StatelessWidget {
  const _SavedLutShelfItem({
    required this.entry,
    required this.isActive,
    required this.onSelect,
    required this.onDelete,
  });

  final SavedCubeLutEntry entry;
  final bool isActive;
  final VoidCallback onSelect;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        InkWell(
          key: FilmicFilmLabKeys.savedCubeLutChip(entry.id),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onSelect,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.center,
                children: <Widget>[
                  Text(
                    entry.displayTitle,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: isActive
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.seleniumSecondary,
                      fontWeight: isActive ? FontWeight.w700 : FontWeight.w500,
                    ),
                  ),
                  FilmicBrassTally(isActive: isActive),
                ],
              ),
            ),
          ),
        ),
        Semantics(
          button: true,
          label:
              '${FilmicFilmLabStrings.recipeLibraryRemoveTooltipPrefix}${entry.displayTitle}${FilmicFilmLabStrings.recipeLibraryRemoveTooltipSuffix}',
          child: Tooltip(
            message:
                '${FilmicFilmLabStrings.recipeLibraryRemoveTooltipPrefix}${entry.displayTitle}${FilmicFilmLabStrings.recipeLibraryRemoveTooltipSuffix}',
            excludeFromSemantics: true,
            preferBelow: false,
            child: InkWell(
              key: FilmicFilmLabKeys.deleteSavedCubeLutButton(entry.id),
              customBorder: const CircleBorder(),
              onTap: onDelete,
              child: const SizedBox.square(
                dimension: LayoutConstants.minTouchTargetSize,
                child: Center(
                  child: HudAuxiliaryVectorIcon(
                    kind: HudAuxiliaryVectorKind.close,
                    size: FilmLabLutLibraryShelf._deleteIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _ExportCubeLutShelfAction extends StatelessWidget {
  const _ExportCubeLutShelfAction({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: S79GradingStrings.exportCubeActionTooltip,
      child: Tooltip(
        message: S79GradingStrings.exportCubeActionTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: S79GradingKeys.lutShelfExportCubeButton,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const CubeLut3dVectorIcon(
                    size: LayoutConstants.menuIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  Text(
                    S79GradingStrings.exportCubeActionLabel,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ProLutExportShelfAction extends StatelessWidget {
  const _ProLutExportShelfAction({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: S91LutAndSpectralStrings.proLutButtonTooltip,
      child: Tooltip(
        message: S91LutAndSpectralStrings.proLutButtonTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: S91LutAndSpectralKeys.proLutExportButton,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const FilmicHairlineSvgGlyph(
                    svgPathData: FilmicSpectralAndLutSvgPaths.proLutExportPath,
                    size: LayoutConstants.menuIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  Text(
                    S91LutAndSpectralStrings.proLutButtonLabel,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
