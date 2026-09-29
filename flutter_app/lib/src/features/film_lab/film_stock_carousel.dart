import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'filmic_recipe_io_panel.dart';

/// Clean list of film stock presets plus an expandable custom `.cube` 3D LUT loader
/// and the integrated `.filmic` Recipe Studio for saving, sharing, and loading recipes.
class FilmStockCatalogPanel extends StatefulWidget {
  const FilmStockCatalogPanel({
    super.key,
    required this.catalog,
    required this.activeStockId,
    required this.customLutSummary,
    required this.onSelectStock,
    required this.onImportCustomCubeLut,
    this.recipe,
    this.onUpdateGrainAmount,
    this.onClearCustomCubeLut,
    this.onImportCustomCubeLutFromFile,
  });

  final List<FilmStockPreset> catalog;
  final FilmStockId activeStockId;
  final CustomLutSummary? customLutSummary;
  final ValueChanged<FilmStockId> onSelectStock;
  final ValueChanged<String> onImportCustomCubeLut;
  final FilmRecipe? recipe;
  final ValueChanged<double>? onUpdateGrainAmount;
  final VoidCallback? onClearCustomCubeLut;
  final ValueChanged<String>? onImportCustomCubeLutFromFile;

  @override
  State<FilmStockCatalogPanel> createState() => _FilmStockCatalogPanelState();
}

class _FilmStockCatalogPanelState extends State<FilmStockCatalogPanel> {
  late final TextEditingController _cubeController;
  late final TextEditingController _cubePathController;
  bool _showCubeEditor = false;
  bool _showRecipeStudio = false;

  @override
  void initState() {
    super.initState();
    _cubeController = TextEditingController(
      text: AppConstants.sampleWarmCineCubeLut,
    );
    _cubePathController = TextEditingController();
  }

  @override
  void dispose() {
    _cubeController.dispose();
    _cubePathController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (_showRecipeStudio) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildRecipeStudioHeader(),
          const Divider(height: 1),
          const FilmicRecipeIoPanel(),
        ],
      );
    }

    final activeRecipe = widget.recipe;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildCatalogHeader(),
        if (_showCubeEditor) ...<Widget>[
          _buildCustomLutEditor(),
          const Divider(height: 1),
        ],
        if (activeRecipe != null && widget.onUpdateGrainAmount != null) ...<Widget>[
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space16,
              vertical: LayoutConstants.space2,
            ),
            child: TactileDialRow(
              dialKey: const Key('stocks_quick_grain_dial'),
              label: 'Grain',
              labelWidth: 64.0,
              value: activeRecipe.grainAmount,
              min: 0.0,
              max: 1.0,
              step: 0.02,
              defaultValue: 0.15,
              formatted: '${(activeRecipe.grainAmount * 100).round()}%',
              onChanged: widget.onUpdateGrainAmount!,
            ),
          ),
        ],
        const Divider(height: 1),
        for (final preset in widget.catalog) ...<Widget>[
          _FilmStockRow(
            preset: preset,
            isSelected: preset.id == widget.activeStockId,
            onTap: () => widget.onSelectStock(preset.id),
          ),
          const Divider(height: 1),
        ],
      ],
    );
  }

  Widget _buildRecipeStudioHeader() {
    return Container(
      color: FilmicColors.obsidianChassis,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space16,
        vertical: LayoutConstants.space10,
      ),
      child: Row(
        children: <Widget>[
          const Icon(
            Icons.tune,
            size: 14.0,
            color: FilmicColors.brassDialAccent,
          ),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: Text(
              'Film Recipe Studio',
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.3,
              ),
            ),
          ),
          InkWell(
            key: const Key('toggle_filmic_recipe_studio_button'),
            onTap: () => setState(() => _showRecipeStudio = false),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space2,
              ),
              child: Text(
                'Close',
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.brassDialAccent,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCatalogHeader() {
    final summary = widget.customLutSummary;
    return Container(
      color: FilmicColors.obsidianChassis,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space16,
        vertical: LayoutConstants.space10,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              summary != null
                  ? '3D LUT: ${summary.title} (${summary.dimension}³)'
                  : 'EMULSIONS',
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: summary != null
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.4,
              ),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          InkWell(
            key: const Key('toggle_custom_lut_editor_button'),
            onTap: () => setState(() => _showCubeEditor = !_showCubeEditor),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space2,
              ),
              child: Text(
                _showCubeEditor ? 'Close LUT' : '+ 3D LUT',
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: _showCubeEditor
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space10),
          InkWell(
            key: const Key('toggle_filmic_recipe_studio_button'),
            onTap: () => setState(() => _showRecipeStudio = true),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space2,
              ),
              child: Text(
                '.filmic',
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.brassDialAccent,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCustomLutEditor() {
    final summary = widget.customLutSummary;
    return Container(
      color: FilmicColors.obsidianChassis,
      padding: const EdgeInsets.all(LayoutConstants.space10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: TextField(
                  key: const Key('custom_cube_lut_file_path_input'),
                  controller: _cubePathController,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                  ),
                  decoration: const InputDecoration(
                    isDense: true,
                    filled: true,
                    fillColor: FilmicColors.vulcaniteSurface,
                    border: OutlineInputBorder(
                      borderSide: BorderSide(color: FilmicColors.hairlineDivider),
                    ),
                    hintText: '/path/to/custom_lut.cube',
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space6,
                    ),
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              InkWell(
                key: const Key('load_cube_lut_file_button'),
                onTap: () {
                  final path = _cubePathController.text.trim();
                  if (path.isNotEmpty) {
                    widget.onImportCustomCubeLutFromFile?.call(path);
                  }
                },
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space10,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Text(
                    'Load File',
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.brassDialAccent,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space8),
          TextField(
            key: const Key('custom_cube_lut_text_field'),
            controller: _cubeController,
            maxLines: 4,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
            ),
            decoration: const InputDecoration(
              isDense: true,
              filled: true,
              fillColor: FilmicColors.vulcaniteSurface,
              border: OutlineInputBorder(
                borderSide: BorderSide(color: FilmicColors.hairlineDivider),
              ),
              hintText: 'Or paste .cube LUT text contents directly',
            ),
          ),
          const SizedBox(height: LayoutConstants.space6),
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: <Widget>[
              if (summary != null) ...<Widget>[
                InkWell(
                  key: const Key('clear_custom_cube_lut_button'),
                  onTap: widget.onClearCustomCubeLut,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space10,
                      vertical: LayoutConstants.space6,
                    ),
                    child: Text(
                      'Clear LUT',
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
                Text(
                  ' · ',
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.engravingMuted,
                  ),
                ),
              ],
              InkWell(
                key: const Key('validate_and_apply_cube_lut_button'),
                onTap: () => widget.onImportCustomCubeLut(_cubeController.text),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space10,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Text(
                    'Apply LUT',
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.brassDialAccent,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _FilmStockRow extends StatelessWidget {
  const _FilmStockRow({
    required this.preset,
    required this.isSelected,
    required this.onTap,
  });

  final FilmStockPreset preset;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final accentColor = Color(0xFF000000 | preset.accentHex);

    return InkWell(
      key: Key('film_stock_card_${preset.slug}'),
      onTap: onTap,
      child: Container(
        color: FilmicColors.obsidianChassis,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space16,
          vertical: LayoutConstants.space12,
        ),
        child: Row(
          children: <Widget>[
            Container(
              width: 3.5,
              height: 24.0,
              decoration: BoxDecoration(
                color: accentColor,
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSharp),
              ),
            ),
            const SizedBox(width: LayoutConstants.space12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    preset.name,
                    style: TextStyle(
                      fontFamily: FilmicTheme.monospaceFontFamily,
                      fontFamilyFallback: FilmicTheme.monospaceFallbacks,
                      fontSize: 16.5,
                      fontWeight:
                          isSelected ? FontWeight.w600 : FontWeight.w500,
                      letterSpacing: 0.1,
                      color: isSelected
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.silverHalidePrimary,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.space2),
                  Text(
                    'ISO ${preset.isoNative} · ${preset.category.label}',
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: isSelected
                          ? FilmicColors.brassDialAccent.withOpacity(0.85)
                          : FilmicColors.seleniumSecondary,
                      fontSize: 12.0,
                    ),
                  ),
                ],
              ),
            ),
            if (isSelected)
              const Icon(
                Icons.check,
                size: 18.0,
                color: FilmicColors.brassDialAccent,
              ),
          ],
        ),
      ),
    );
  }
}
