import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

const double _detailStep = 0.05;
const double _edgeStep = 0.02;

/// Borderless Local Detail (`Balanced` vs `Local Detail`) selector and 6-band
/// halo-free multi-scale detail & tone sliders (`Fine`, `Medium`, `Coarse`,
/// `Edge Threshold`, `Shadow Lift`, `Highlight Pull`).
class LocalLaplacianSection extends StatelessWidget {
  const LocalLaplacianSection({
    super.key = S79GradingKeys.localContrastSection,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  void _updateConfig(LocalLaplacianConfig next) {
    onUpdateRecipe(
      recipe.copyWith(
        localContrastMode: LocalContrastMode.fastLocalLaplacian,
        localLaplacianConfig: next,
      ),
    );
  }

  static Color _accentFor(double value, double defaultValue) =>
      (value - defaultValue).abs() > LayoutConstants.fineFloatComparisonEpsilon
          ? FilmicColors.brassDialAccent
          : FilmicColors.silverHalidePrimary;

  @override
  Widget build(BuildContext context) {
    final isLocalDetail =
        recipe.localContrastMode == LocalContrastMode.fastLocalLaplacian;
    final cfg = recipe.effectiveLocalLaplacianConfig;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        FilmicInlineCheckToggleRow(
          key: S92UiPolishKeys.opticsMultiScaleDetailCheckRow,
          toggleKey: S79GradingKeys.localContrastModePill(
            LocalContrastMode.fastLocalLaplacian.name,
          ),
          label: S92UiPolishStrings.opticsMultiScaleDetailTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.layersDetailPath,
          isChecked: isLocalDetail,
          onChanged: (enabled) => onUpdateRecipe(
            enabled
                ? recipe.copyWith(
                    localContrastMode: LocalContrastMode.fastLocalLaplacian,
                    localLaplacianConfig: cfg,
                  )
                : recipe.copyWith(
                    localContrastMode: LocalContrastMode.edgeAwarePyramid,
                  ),
          ),
        ),
        if (isLocalDetail) ...<Widget>[
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapDetailFineDial,
              label: S79GradingStrings.llapFineLabel,
              iconKind: DialParameterIconKind.sharpening,
              value: cfg.detailFine.clamp(
                S79GradingBounds.llapMinDetail,
                S79GradingBounds.llapMaxDetail,
              ),
              min: S79GradingBounds.llapMinDetail,
              max: S79GradingBounds.llapMaxDetail,
              step: _detailStep,
              defaultValue: 0.0,
              accentColor: _accentFor(cfg.detailFine, 0.0),
              formatted: DialReadoutFormat.signedPercent(cfg.detailFine),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(detailFine: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapDetailMediumDial,
              label: S79GradingStrings.llapMediumLabel,
              iconKind: DialParameterIconKind.clarity,
              value: cfg.detailMedium.clamp(
                S79GradingBounds.llapMinDetail,
                S79GradingBounds.llapMaxDetail,
              ),
              min: S79GradingBounds.llapMinDetail,
              max: S79GradingBounds.llapMaxDetail,
              step: _detailStep,
              defaultValue: 0.0,
              accentColor: _accentFor(cfg.detailMedium, 0.0),
              formatted: DialReadoutFormat.signedPercent(cfg.detailMedium),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(detailMedium: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapDetailCoarseDial,
              label: S79GradingStrings.llapCoarseLabel,
              iconKind: DialParameterIconKind.contrast,
              value: cfg.detailCoarse.clamp(
                S79GradingBounds.llapMinDetail,
                S79GradingBounds.llapMaxDetail,
              ),
              min: S79GradingBounds.llapMinDetail,
              max: S79GradingBounds.llapMaxDetail,
              step: _detailStep,
              defaultValue: 0.0,
              accentColor: _accentFor(cfg.detailCoarse, 0.0),
              formatted: DialReadoutFormat.signedPercent(cfg.detailCoarse),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(detailCoarse: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapEdgeThresholdDial,
              label: S79GradingStrings.llapEdgeThresholdLabel,
              iconKind: DialParameterIconKind.thresholdGate,
              value: cfg.edgeSigma.clamp(
                S79GradingBounds.llapMinEdgeSigma,
                S79GradingBounds.llapMaxEdgeSigma,
              ),
              min: S79GradingBounds.llapMinEdgeSigma,
              max: S79GradingBounds.llapMaxEdgeSigma,
              step: _edgeStep,
              defaultValue: S79GradingBounds.llapDefaultEdgeSigma,
              accentColor: _accentFor(
                cfg.edgeSigma,
                S79GradingBounds.llapDefaultEdgeSigma,
              ),
              formatted: DialReadoutFormat.percent(cfg.edgeSigma),
              formatValue: DialReadoutFormat.percent,
              onChanged: (v) => _updateConfig(cfg.copyWith(edgeSigma: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapShadowLiftDial,
              label: S79GradingStrings.llapShadowLiftLabel,
              iconKind: DialParameterIconKind.shadow,
              value: cfg.shadowLift.clamp(
                S79GradingBounds.llapMinToneShift,
                S79GradingBounds.llapMaxToneShift,
              ),
              min: S79GradingBounds.llapMinToneShift,
              max: S79GradingBounds.llapMaxToneShift,
              step: _detailStep,
              defaultValue: 0.0,
              accentColor: _accentFor(cfg.shadowLift, 0.0),
              formatted: DialReadoutFormat.signedPercent(cfg.shadowLift),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(shadowLift: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.llapHighlightPullDial,
              label: S79GradingStrings.llapHighlightPullLabel,
              iconKind: DialParameterIconKind.headroom,
              value: cfg.highlightPull.clamp(
                S79GradingBounds.llapMinToneShift,
                S79GradingBounds.llapMaxToneShift,
              ),
              min: S79GradingBounds.llapMinToneShift,
              max: S79GradingBounds.llapMaxToneShift,
              step: _detailStep,
              defaultValue: 0.0,
              accentColor: _accentFor(cfg.highlightPull, 0.0),
              formatted: DialReadoutFormat.signedPercent(cfg.highlightPull),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (v) => _updateConfig(cfg.copyWith(highlightPull: v)),
            ),
          ),
        ],
      ],
    );
  }
}
