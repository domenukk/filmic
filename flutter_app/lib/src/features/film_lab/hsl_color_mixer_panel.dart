import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

/// Compact 8-band selective color HSL mixer and Shadow/Highlight Split Toning panel
/// powered by tactile Vernier dials.
class HslColorMixerPanel extends StatelessWidget {
  const HslColorMixerPanel({
    super.key,
    required this.recipe,
    required this.showSplitToningOnly,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final bool showSplitToningOnly;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static String _formatSignedPercent(double val) {
    final pct = (val * 100).round();
    return pct > 0 ? '+$pct%' : '$pct%';
  }

  @override
  Widget build(BuildContext context) {
    if (showSplitToningOnly) {
      return _buildSplitToningSection();
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Master Sat',
            value: recipe.saturation,
            min: 0.0,
            max: 2.5,
            step: 0.02,
            defaultValue: 1.0,
            formatted: '${recipe.saturation.toStringAsFixed(2)}×',
            onChanged: (val) => onUpdateRecipe(recipe.copyWith(saturation: val)),
          ),
        ),
        const Divider(height: 1),
        for (final band in HslColorBand.values) ...<Widget>[
          _HslDialPadding(
            child: TactileDialRow(
              label: '${band.label} Sat',
              value: recipe.saturationForBand(band),
              min: -1.0,
              max: 1.0,
              step: 0.02,
              defaultValue: 0.0,
              accentColor: band.swatchColor,
              formatted: _formatSignedPercent(recipe.saturationForBand(band)),
              onChanged: (val) =>
                  onUpdateRecipe(recipe.withBandSaturation(band, val)),
            ),
          ),
          _HslDialPadding(
            child: TactileDialRow(
              label: '${band.label} Lum',
              value: recipe.luminanceForBand(band),
              min: -1.0,
              max: 1.0,
              step: 0.02,
              defaultValue: 0.0,
              accentColor: FilmicColors.scopeLumaSilver,
              formatted: _formatSignedPercent(recipe.luminanceForBand(band)),
              onChanged: (val) =>
                  onUpdateRecipe(recipe.withBandLuminance(band, val)),
            ),
          ),
          const Divider(height: 1),
        ],
      ],
    );
  }

  Widget _buildSplitToningSection() {
    final shadowSwatch =
        HSVColor.fromAHSV(1.0, recipe.splitShadowHue % 360.0, 0.7, 0.9)
            .toColor();
    final highlightSwatch =
        HSVColor.fromAHSV(1.0, recipe.splitHighlightHue % 360.0, 0.7, 0.9)
            .toColor();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Shadow Hue',
            value: recipe.splitShadowHue,
            min: 0.0,
            max: 360.0,
            step: 5.0,
            defaultValue: 210.0,
            accentColor: shadowSwatch,
            formatted: '${recipe.splitShadowHue.round()}°',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(splitShadowHue: val)),
          ),
        ),
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Shadow Sat',
            value: recipe.splitShadowSaturation,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            accentColor: shadowSwatch,
            formatted: '${(recipe.splitShadowSaturation * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(splitShadowSaturation: val)),
          ),
        ),
        const Divider(height: 1),
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Highlight Hue',
            value: recipe.splitHighlightHue,
            min: 0.0,
            max: 360.0,
            step: 5.0,
            defaultValue: 42.0,
            accentColor: highlightSwatch,
            formatted: '${recipe.splitHighlightHue.round()}°',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(splitHighlightHue: val)),
          ),
        ),
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Highlight Sat',
            value: recipe.splitHighlightSaturation,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            accentColor: highlightSwatch,
            formatted: '${(recipe.splitHighlightSaturation * 100).round()}%',
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(splitHighlightSaturation: val)),
          ),
        ),
        const Divider(height: 1),
        _HslDialPadding(
          child: TactileDialRow(
            label: 'Balance',
            value: recipe.splitBalance,
            min: -1.0,
            max: 1.0,
            step: 0.05,
            defaultValue: 0.0,
            formatted: recipe.splitBalance.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(splitBalance: val)),
          ),
        ),
      ],
    );
  }
}

class _HslDialPadding extends StatelessWidget {
  const _HslDialPadding({required this.child});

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
