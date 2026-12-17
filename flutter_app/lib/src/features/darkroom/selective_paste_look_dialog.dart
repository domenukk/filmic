import 'package:flutter/material.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Opens a compact, borderless selective look-paste sheet letting the user pick
/// which [RecipeCopyCategory] groups to sync onto one or more roll photos.
Future<Set<RecipeCopyCategory>?> showSelectivePasteLookDialog(
  BuildContext context, {
  required String sourceLabel,
  required bool hasSpotHeals,
  bool hasLocalMasks = false,
  Set<RecipeCopyCategory> initialSelection = defaultSelectiveCopyCategories,
}) {
  return showDialog<Set<RecipeCopyCategory>>(
    context: context,
    builder: (dialogContext) => _SelectivePasteLookDialog(
      sourceLabel: sourceLabel,
      hasSpotHeals: hasSpotHeals,
      hasLocalMasks: hasLocalMasks,
      initialSelection: initialSelection,
    ),
  );
}

class _SelectivePasteLookDialog extends StatefulWidget {
  const _SelectivePasteLookDialog({
    required this.sourceLabel,
    required this.hasSpotHeals,
    required this.hasLocalMasks,
    required this.initialSelection,
  });

  final String sourceLabel;
  final bool hasSpotHeals;
  final bool hasLocalMasks;
  final Set<RecipeCopyCategory> initialSelection;

  @override
  State<_SelectivePasteLookDialog> createState() =>
      _SelectivePasteLookDialogState();
}

class _SelectivePasteLookDialogState extends State<_SelectivePasteLookDialog> {
  late final Set<RecipeCopyCategory> _selected =
      Set<RecipeCopyCategory>.of(widget.initialSelection);

  String _labelFor(RecipeCopyCategory category) => switch (category) {
        RecipeCopyCategory.filmStockAndColor =>
          GradingToolsStrings.copyCategoryFilmStockAndColor,
        RecipeCopyCategory.filtersAndEffects =>
          GradingToolsStrings.copyCategoryFiltersAndEffects,
        RecipeCopyCategory.exposureAndWb =>
          GradingToolsStrings.copyCategoryExposureAndWb,
        RecipeCopyCategory.denoiseAndSharpening =>
          GradingToolsStrings.copyCategoryDenoiseAndSharpening,
        RecipeCopyCategory.pointColor =>
          GradingToolsStrings.copyCategoryPointColor,
        RecipeCopyCategory.geometryAndCrop =>
          GradingToolsStrings.copyCategoryGeometryAndCrop,
        RecipeCopyCategory.localMasks =>
          GradingToolsStrings.copyCategoryLocalMasks,
        RecipeCopyCategory.spotHeals =>
          GradingToolsStrings.copyCategorySpotHeals,
      };

  @override
  Widget build(BuildContext context) {
    final categories = <RecipeCopyCategory>[
      RecipeCopyCategory.filmStockAndColor,
      RecipeCopyCategory.filtersAndEffects,
      RecipeCopyCategory.exposureAndWb,
      RecipeCopyCategory.denoiseAndSharpening,
      RecipeCopyCategory.pointColor,
      RecipeCopyCategory.geometryAndCrop,
      if (widget.hasLocalMasks) RecipeCopyCategory.localMasks,
      if (widget.hasSpotHeals) RecipeCopyCategory.spotHeals,
    ];
    return Dialog(
      key: GradingToolsKeys.selectivePasteDialog,
      backgroundColor: FilmicColors.dialDeckSurface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(
          LayoutConstants.frostedOverlayCompactRadius,
        ),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 340.0),
        child: Padding(
          padding: const EdgeInsets.all(LayoutConstants.space16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text(
                '${GradingToolsStrings.selectivePasteTitle} · ${widget.sourceLabel}',
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w700,
                ),
              ),
              const SizedBox(height: LayoutConstants.space10),
              for (final cat in categories)
                CheckboxListTile(
                  value: _selected.contains(cat),
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  activeColor: FilmicColors.brassDialAccent,
                  checkColor: FilmicColors.obsidianChassis,
                  controlAffinity: ListTileControlAffinity.leading,
                  title: Text(
                    _labelFor(cat),
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                    ),
                  ),
                  onChanged: (checked) => setState(() {
                    if (checked ?? false) {
                      _selected.add(cat);
                    } else {
                      _selected.remove(cat);
                    }
                  }),
                ),
              const SizedBox(height: LayoutConstants.space12),
              Wrap(
                alignment: WrapAlignment.end,
                spacing: LayoutConstants.space8,
                runSpacing: LayoutConstants.space4,
                children: <Widget>[
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: Text(
                      GradingToolsStrings.dismissLabel,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                  TextButton(
                    key: GradingToolsKeys.selectivePasteConfirmButton,
                    onPressed: _selected.isEmpty
                        ? null
                        : () => Navigator.of(context).pop(
                              Set<RecipeCopyCategory>.unmodifiable(_selected),
                            ),
                    child: Text(
                      GradingToolsStrings.selectivePasteAction,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: _selected.isEmpty
                            ? FilmicColors.seleniumSecondary
                            : FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
