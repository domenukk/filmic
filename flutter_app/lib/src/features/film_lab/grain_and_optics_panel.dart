import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

/// Compact film grain, halation, vignette, and optical character controls
/// powered by tactile Vernier dials.
class GrainAndOpticsPanel extends StatelessWidget {
  const GrainAndOpticsPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static const List<(String, double, double)> _grainPresets =
      <(String, double, double)>[
    ('Clean 0%', 0.0, 0.25),
    ('Fine 8%', 0.08, 0.30),
    ('35mm 24%', 0.24, 0.55),
    ('Tri-X 45%', 0.45, 0.75),
    ('Pushed 80%', 0.80, 1.15),
  ];

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.fromLTRB(
            LayoutConstants.space12,
            LayoutConstants.space8,
            LayoutConstants.space12,
            LayoutConstants.space4,
          ),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(
              children: <Widget>[
                Text(
                  'GRAIN PRESETS',
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space8),
                for (final (label, amount, roughness) in _grainPresets)
                  Padding(
                    padding: const EdgeInsets.only(right: LayoutConstants.space6),
                    child: _GrainPresetChip(
                      label: label,
                      isSelected:
                          (recipe.grainAmount - amount).abs() < 0.03,
                      onTap: () => onUpdateRecipe(
                        recipe.copyWith(
                          grainAmount: amount,
                          grainRoughness: roughness,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            dialKey: const Key('optic_dial_grain_amount'),
            label: 'Grain Strength',
            value: recipe.grainAmount,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.20,
            formatted: '${(recipe.grainAmount * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(grainAmount: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            dialKey: const Key('optic_dial_grain_roughness'),
            label: 'Grain Size',
            value: recipe.grainRoughness,
            min: 0.0,
            max: 2.0,
            step: 0.05,
            defaultValue: 0.50,
            formatted: '${recipe.grainRoughness.toStringAsFixed(2)}×',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(grainRoughness: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Monochrome Mix',
            value: recipe.grainColorCorrelation,
            min: 0.0,
            max: 1.0,
            step: 0.05,
            defaultValue: 1.0,
            formatted: '${(recipe.grainColorCorrelation * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(grainColorCorrelation: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            dialKey: const Key('optic_dial_halation'),
            label: 'Halation',
            value: recipe.halationAmount,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: '${(recipe.halationAmount * 100).round()}%',
            accentColor: FilmicColors.safelightRedAccent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(halationAmount: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Light Leak',
            value: recipe.lightLeakIntensity,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: '${(recipe.lightLeakIntensity * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(lightLeakIntensity: val)),
          ),
        ),
        const Divider(height: 1),
        _DialRowPadding(
          child: TactileDialRow(
            dialKey: const Key('optic_dial_vignette'),
            label: 'Vignette',
            value: recipe.vignetteAmount,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.18,
            formatted: '${(recipe.vignetteAmount * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(vignetteAmount: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Aberration',
            value: recipe.chromaticAberrationAmount,
            min: 0.0,
            max: 0.2,
            step: 0.005,
            defaultValue: 0.0,
            formatted: recipe.chromaticAberrationAmount.toStringAsFixed(3),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(chromaticAberrationAmount: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Distortion',
            value: recipe.lensDistortionAmount,
            min: -0.5,
            max: 0.5,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.lensDistortionAmount.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(lensDistortionAmount: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Clarity',
            value: recipe.clarity,
            min: -1.0,
            max: 1.0,
            step: 0.05,
            defaultValue: 0.0,
            formatted: recipe.clarity.toStringAsFixed(2),
            onChanged: (val) => onUpdateRecipe(recipe.copyWith(clarity: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Sharpening',
            value: recipe.sharpening,
            min: 0.0,
            max: 2.0,
            step: 0.05,
            defaultValue: 0.0,
            formatted: recipe.sharpening.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(sharpening: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Luma NR',
            value: recipe.denoiseLuma,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: '${(recipe.denoiseLuma * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(denoiseLuma: val)),
          ),
        ),
        _DialRowPadding(
          child: TactileDialRow(
            label: 'Chroma NR',
            value: recipe.denoiseChroma,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: '${(recipe.denoiseChroma * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(denoiseChroma: val)),
          ),
        ),
      ],
    );
  }
}

class _DialRowPadding extends StatelessWidget {
  const _DialRowPadding({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: child,
    );
  }
}

class _GrainPresetChip extends StatelessWidget {
  const _GrainPresetChip({
    required this.label,
    required this.isSelected,
    required this.onTap,
  });

  final String label;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: Key('grain_preset_$label'),
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isSelected
              ? FilmicColors.elevatedRowSurface
              : FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          label,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.seleniumSecondary,
            fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
          ),
        ),
      ),
    );
  }
}
