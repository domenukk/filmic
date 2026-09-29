import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

/// Compact RAW sensor & color pipeline controls: Tonemap (`AgX`, `ACES`, `Reinhard`),
/// Log Profile (`Linear`, `F-Log2`, `ACEScct`), Color Space (`sRGB`, `Display P3`),
/// and pre-demosaic Bayer calibration sliders.
class RawSensorPanel extends StatelessWidget {
  const RawSensorPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final matrix = recipe.colorMatrix;
    final rGain = matrix.length >= 16 ? matrix[0] : 1.0;
    final gGain = matrix.length >= 16 ? matrix[5] : 1.0;
    final bGain = matrix.length >= 16 ? matrix[10] : 1.0;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildColorPipelineSelectors(),
        const Divider(height: 1),
        _buildSmartAssistRow(),
        const Divider(height: 1),
        _buildFocusPeakingRow(),
        const Divider(height: 1),
        _buildColorMatrixSection(matrix, rGain, gGain, bGain),
        const Divider(height: 1),
        _RawSliderRow(
          label: 'Black Level',
          value: recipe.blackLevel,
          min: 0.0,
          max: 0.25,
          formatted: recipe.blackLevel.toStringAsFixed(3),
          onChanged: (val) => onUpdateRecipe(recipe.copyWith(blackLevel: val)),
        ),
        _RawSliderRow(
          label: 'Hot Pixel',
          value: recipe.dpcThreshold,
          min: 0.0,
          max: 1.0,
          formatted: recipe.dpcThreshold.toStringAsFixed(2),
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(dpcThreshold: val)),
        ),
        _RawSliderRow(
          label: 'Green Bal',
          value: recipe.gicThreshold,
          min: 0.0,
          max: 1.0,
          formatted: recipe.gicThreshold.toStringAsFixed(2),
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(gicThreshold: val)),
        ),
        const Divider(height: 1),
        _RawSliderRow(
          label: 'Shading R',
          value: recipe.lensShadingR,
          min: 0.0,
          max: 1.0,
          formatted: recipe.lensShadingR.toStringAsFixed(2),
          accentColor: FilmicColors.scopeRedChannel,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(lensShadingR: val)),
        ),
        _RawSliderRow(
          label: 'Shading G',
          value: recipe.lensShadingG,
          min: 0.0,
          max: 1.0,
          formatted: recipe.lensShadingG.toStringAsFixed(2),
          accentColor: FilmicColors.scopeGreenChannel,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(lensShadingG: val)),
        ),
        _RawSliderRow(
          label: 'Shading B',
          value: recipe.lensShadingB,
          min: 0.0,
          max: 1.0,
          formatted: recipe.lensShadingB.toStringAsFixed(2),
          accentColor: FilmicColors.scopeBlueChannel,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(lensShadingB: val)),
        ),
        const Divider(height: 1),
        _RawSliderRow(
          label: 'Local Tone',
          value: recipe.localTonemapStrength,
          min: 0.0,
          max: 1.0,
          formatted: '${(recipe.localTonemapStrength * 100).round()}%',
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(localTonemapStrength: val)),
        ),
        _RawSliderRow(
          label: 'HDR',
          value: recipe.hdrIntensity,
          min: 0.0,
          max: 1.0,
          formatted: '${(recipe.hdrIntensity * 100).round()}%',
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(hdrIntensity: val)),
        ),
      ],
    );
  }

  Widget _buildSmartAssistRow() {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              SizedBox(
                width: 88.0,
                child: Text('Smart Assist', style: FilmicTheme.captionMonoStyle),
              ),
              Expanded(
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      _OptionPill(
                        title: 'Smart AWB',
                        isSelected: recipe.smartAwb,
                        onTap: () => onUpdateRecipe(
                          recipe.copyWith(smartAwb: !recipe.smartAwb),
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space6),
                      _OptionPill(
                        title: 'Smart AE',
                        isSelected: recipe.smartExposure,
                        onTap: () => onUpdateRecipe(
                          recipe.copyWith(smartExposure: !recipe.smartExposure),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space4),
          _RawSliderRow(
            label: 'Face Weight',
            value: recipe.facePriorityWeight,
            min: 0.0,
            max: 1.0,
            formatted: '${(recipe.facePriorityWeight * 100).round()}%',
            onChanged: (val) => onUpdateRecipe(
              recipe.copyWith(facePriorityWeight: val),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildFocusPeakingRow() {
    final activeColor = recipe.typedPeakingColor;
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              SizedBox(
                width: 88.0,
                child: Text('Peaking', style: FilmicTheme.captionMonoStyle),
              ),
              Expanded(
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      for (final color in FocusPeakingColor.values)
                        Padding(
                          padding: const EdgeInsets.only(right: LayoutConstants.space6),
                          child: _OptionPill(
                            title: color.code,
                            isSelected: color == activeColor,
                            accentColor: color.color,
                            onTap: () => onUpdateRecipe(
                              recipe.copyWith(peakingColor: color.id),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space4),
          _RawSliderRow(
            label: 'Sensitivity',
            value: recipe.peakingSensitivity,
            min: 0.0,
            max: 1.0,
            formatted: '${(recipe.peakingSensitivity * 100).round()}%',
            accentColor: activeColor.color,
            onChanged: (val) => onUpdateRecipe(
              recipe.copyWith(peakingSensitivity: val),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildColorMatrixSection(
    List<double> matrix,
    double rGain,
    double gGain,
    double bGain,
  ) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              SizedBox(
                width: 88.0,
                child: Text('Color Matrix', style: FilmicTheme.captionMonoStyle),
              ),
              Expanded(
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      _OptionPill(
                        title: 'Neutral',
                        isSelected: (rGain - 1.0).abs() < 0.01 &&
                            (gGain - 1.0).abs() < 0.01 &&
                            (bGain - 1.0).abs() < 0.01,
                        onTap: () => onUpdateRecipe(
                          recipe.copyWith(
                            colorMatrix: Float32List.fromList(<double>[
                              1.0, 0.0, 0.0, 0.0,
                              0.0, 1.0, 0.0, 0.0,
                              0.0, 0.0, 1.0, 0.0,
                              0.0, 0.0, 0.0, 1.0,
                            ]),
                          ),
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space6),
                      _OptionPill(
                        title: 'Warm Studio',
                        isSelected: (rGain - 1.15).abs() < 0.02,
                        onTap: () => onUpdateRecipe(
                          recipe.copyWith(
                            colorMatrix: Float32List.fromList(<double>[
                              1.15, 0.0, 0.0, 0.0,
                              0.0, 1.00, 0.0, 0.0,
                              0.0, 0.0, 0.88, 0.0,
                              0.0, 0.0, 0.0, 1.0,
                            ]),
                          ),
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space6),
                      _OptionPill(
                        title: 'Cool Cinema',
                        isSelected: (bGain - 1.18).abs() < 0.02,
                        onTap: () => onUpdateRecipe(
                          recipe.copyWith(
                            colorMatrix: Float32List.fromList(<double>[
                              0.92, 0.0, 0.0, 0.0,
                              0.0, 1.02, 0.0, 0.0,
                              0.0, 0.0, 1.18, 0.0,
                              0.0, 0.0, 0.0, 1.0,
                            ]),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space4),
          _RawSliderRow(
            label: 'Matrix R',
            value: rGain,
            min: 0.5,
            max: 2.0,
            formatted: rGain.toStringAsFixed(2),
            accentColor: FilmicColors.scopeRedChannel,
            onChanged: (val) {
              final updated = List<double>.of(matrix.length >= 16
                  ? matrix
                  : <double>[
                      1, 0, 0, 0,
                      0, 1, 0, 0,
                      0, 0, 1, 0,
                      0, 0, 0, 1,
                    ]);
              updated[0] = val;
              onUpdateRecipe(
                recipe.copyWith(colorMatrix: Float32List.fromList(updated)),
              );
            },
          ),
          _RawSliderRow(
            label: 'Matrix G',
            value: gGain,
            min: 0.5,
            max: 2.0,
            formatted: gGain.toStringAsFixed(2),
            accentColor: FilmicColors.scopeGreenChannel,
            onChanged: (val) {
              final updated = List<double>.of(matrix.length >= 16
                  ? matrix
                  : <double>[
                      1, 0, 0, 0,
                      0, 1, 0, 0,
                      0, 0, 1, 0,
                      0, 0, 0, 1,
                    ]);
              updated[5] = val;
              onUpdateRecipe(
                recipe.copyWith(colorMatrix: Float32List.fromList(updated)),
              );
            },
          ),
          _RawSliderRow(
            label: 'Matrix B',
            value: bGain,
            min: 0.5,
            max: 2.0,
            formatted: bGain.toStringAsFixed(2),
            accentColor: FilmicColors.scopeBlueChannel,
            onChanged: (val) {
              final updated = List<double>.of(matrix.length >= 16
                  ? matrix
                  : <double>[
                      1, 0, 0, 0,
                      0, 1, 0, 0,
                      0, 0, 1, 0,
                      0, 0, 0, 1,
                    ]);
              updated[10] = val;
              onUpdateRecipe(
                recipe.copyWith(colorMatrix: Float32List.fromList(updated)),
              );
            },
          ),
        ],
      ),
    );
  }

  Widget _buildColorPipelineSelectors() {
    final activeTonemap = recipe.typedTonemapMode;
    final activeLog = recipe.typedLogMode;
    final activeSpace = recipe.typedColorSpace;

    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _SegmentedOptionRow(
            label: 'Tonemap',
            children: <Widget>[
              for (final mode in TonemapCurveMode.values)
                _OptionPill(
                  title: mode.code,
                  isSelected: mode == activeTonemap,
                  onTap: () =>
                      onUpdateRecipe(recipe.copyWith(tonemapMode: mode.id)),
                ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space6),
          _SegmentedOptionRow(
            label: 'Profile',
            children: <Widget>[
              for (final mode in SensorLogMode.values)
                _OptionPill(
                  title: mode.code,
                  isSelected: mode == activeLog,
                  onTap: () =>
                      onUpdateRecipe(recipe.copyWith(logMode: mode.id)),
                ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space6),
          _SegmentedOptionRow(
            label: 'Gamut',
            children: <Widget>[
              for (final space in OutputColorSpace.values)
                _OptionPill(
                  title: space.code,
                  isSelected: space == activeSpace,
                  onTap: () => onUpdateRecipe(
                    recipe.copyWith(colorSpace: space.rustKey),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class _SegmentedOptionRow extends StatelessWidget {
  const _SegmentedOptionRow({
    required this.label,
    required this.children,
  });

  final String label;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: <Widget>[
        SizedBox(
          width: 88.0,
          child: Text(label, style: FilmicTheme.captionMonoStyle),
        ),
        Expanded(
          child: Wrap(
            spacing: LayoutConstants.space6,
            runSpacing: LayoutConstants.space4,
            children: children,
          ),
        ),
      ],
    );
  }
}

class _OptionPill extends StatelessWidget {
  const _OptionPill({
    required this.title,
    required this.isSelected,
    required this.onTap,
    this.accentColor,
  });

  final String title;
  final bool isSelected;
  final VoidCallback onTap;
  final Color? accentColor;

  @override
  Widget build(BuildContext context) {
    final activeColor = accentColor ?? FilmicColors.brassDialAccent;
    return InkWell(
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isSelected
              ? FilmicColors.elevatedRowSurface
              : FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isSelected
                ? activeColor
                : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          title,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: isSelected
                ? activeColor
                : FilmicColors.seleniumSecondary,
            fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
          ),
        ),
      ),
    );
  }
}

class _RawSliderRow extends StatelessWidget {
  const _RawSliderRow({
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.formatted,
    required this.onChanged,
    this.accentColor = FilmicColors.brassDialAccent,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final String formatted;
  final ValueChanged<double> onChanged;
  final Color accentColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: TactileDialRow(
        label: label,
        value: value,
        min: min,
        max: max,
        formatted: formatted,
        accentColor: accentColor,
        onChanged: onChanged,
      ),
    );
  }
}
