import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'grain_and_optics_subsections.dart';

const double _whiteScaleStep = 0.01;
const double _desatStrengthStep = 0.05;
const double _softnessStep = 0.05;

/// Borderless RAW sensor highlight reconstruction selector (`Off`, `Local`,
/// `Auto`, `Pyramid`) and tuning dials (`Clip Threshold`, `Fringe Desat`,
/// `Transition`) rendered inside [RawSensorPanel] when editing a RAW input.
class RawHighlightReconstructSection extends StatelessWidget {
  const RawHighlightReconstructSection({
    super.key = FilmicFilmLabKeys.rawHighlightReconstructSection,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.showHeader = true,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool showHeader;

  static Color _accentFor(double value, double defaultValue) =>
      (value - defaultValue).abs() > LayoutConstants.fineFloatComparisonEpsilon
          ? FilmicColors.brassDialAccent
          : FilmicColors.silverHalidePrimary;

  static String _formatPercent(double value) =>
      '${(value * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}';

  static String _formatMultiplier(double value) =>
      '${value.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}'
      '${FilmicFilmLabStrings.rawHighlightReconstructMultiplierSuffix}';

  void _updateConfig(HighlightReconstructConfig next) {
    onUpdateRecipe(recipe.copyWith(highlightReconstruct: next));
  }

  @override
  Widget build(BuildContext context) {
    final cfg = recipe.highlightReconstruct;
    final baseCfg = baselineRecipe?.highlightReconstruct ??
        HighlightReconstructConfigCopyX.defaultConfig;
    final whiteScale = cfg.whiteLevelScale.clamp(
      S79GradingBounds.hlreconMinWhiteLevelScale,
      S79GradingBounds.hlreconMaxWhiteLevelScale,
    );
    final defaultWhiteScale = baseCfg.whiteLevelScale.clamp(
      S79GradingBounds.hlreconMinWhiteLevelScale,
      S79GradingBounds.hlreconMaxWhiteLevelScale,
    );
    final desatStrength = cfg.desatStrength.clamp(
      S79GradingBounds.hlreconMinDesatStrength,
      S79GradingBounds.hlreconMaxDesatStrength,
    );
    final defaultDesatStrength = baseCfg.desatStrength.clamp(
      S79GradingBounds.hlreconMinDesatStrength,
      S79GradingBounds.hlreconMaxDesatStrength,
    );
    final softness = cfg.softness.clamp(
      S79GradingBounds.hlreconMinSoftness,
      S79GradingBounds.hlreconMaxSoftness,
    );
    final defaultSoftness = baseCfg.softness.clamp(
      S79GradingBounds.hlreconMinSoftness,
      S79GradingBounds.hlreconMaxSoftness,
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (showHeader)
          const FilmLabSectionHeaderLabel(
            title: FilmicFilmLabStrings.rawHighlightReconstructHeader,
          ),
        HorizontalEdgeFadeMask(
          stops: LayoutConstants.horizontalEdgeFadeShaderStops,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const BouncingScrollPhysics(),
            padding: const EdgeInsets.only(
              left: LayoutConstants.space12,
              right: LayoutConstants.space20,
              top: LayoutConstants.space2,
              bottom: LayoutConstants.space2,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                for (final (idx, mode)
                    in HighlightReconstructMode.values.indexed) ...<Widget>[
                  if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                  GrainAndOpticsOptionPill(
                    pillKey: FilmicFilmLabKeys.rawHighlightReconstructModePill(
                      mode.name,
                    ),
                    title: mode.shortLabel,
                    isSelected: cfg.mode == mode,
                    isOffOption: mode == HighlightReconstructMode.off,
                    onTap: () => _updateConfig(cfg.copyWith(mode: mode)),
                  ),
                ],
              ],
            ),
          ),
        ),
        if (cfg.mode != HighlightReconstructMode.off) ...<Widget>[
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: FilmicFilmLabKeys.rawHighlightReconstructWhiteScaleDial,
              label: FilmicFilmLabStrings
                  .rawHighlightReconstructClipThresholdLabel,
              iconKind: DialParameterIconKind.headroom,
              value: whiteScale,
              min: S79GradingBounds.hlreconMinWhiteLevelScale,
              max: S79GradingBounds.hlreconMaxWhiteLevelScale,
              step: _whiteScaleStep,
              defaultValue: defaultWhiteScale,
              accentColor: _accentFor(whiteScale, defaultWhiteScale),
              formatted: _formatPercent(whiteScale),
              formatValue: _formatPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(whiteLevelScale: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: FilmicFilmLabKeys.rawHighlightReconstructDesatDial,
              label:
                  FilmicFilmLabStrings.rawHighlightReconstructFringeDesatLabel,
              iconKind: DialParameterIconKind.chromaDenoise,
              value: desatStrength,
              min: S79GradingBounds.hlreconMinDesatStrength,
              max: S79GradingBounds.hlreconMaxDesatStrength,
              step: _desatStrengthStep,
              defaultValue: defaultDesatStrength,
              accentColor: _accentFor(desatStrength, defaultDesatStrength),
              formatted: _formatPercent(desatStrength),
              formatValue: _formatPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(desatStrength: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: FilmicFilmLabKeys.rawHighlightReconstructSoftnessDial,
              label:
                  FilmicFilmLabStrings.rawHighlightReconstructTransitionLabel,
              iconKind: DialParameterIconKind.localTone,
              value: softness,
              min: S79GradingBounds.hlreconMinSoftness,
              max: S79GradingBounds.hlreconMaxSoftness,
              step: _softnessStep,
              defaultValue: defaultSoftness,
              accentColor: _accentFor(softness, defaultSoftness),
              formatted: _formatMultiplier(softness),
              formatValue: _formatMultiplier,
              onChanged: (v) => _updateConfig(cfg.copyWith(softness: v)),
            ),
          ),
        ],
      ],
    );
  }
}
