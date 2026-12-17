import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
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

const double _baseStep = 0.01;
const double _densityStep = 0.02;
const double _gammaStep = 0.05;
const double _printEvStep = 0.1;

/// Borderless Negative Scan inversion toggle + `"Sample Film Border"` auto
/// calibration button + full 7-parameter optical density & paper calibration
/// dials (`Base R/G/B`, `Density Offset`, `Max Density`, `Gamma`, `Print EV`,
/// `Paper Toe`, `Paper Shoulder`).
class NegativeScanSection extends StatelessWidget {
  const NegativeScanSection({
    super.key = S79GradingKeys.negativeScanSection,
    required this.recipe,
    required this.onUpdateRecipe,
    this.onSampleFilmBorder,
  });

  static const double _sampleIconSize = 15.0;

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final VoidCallback? onSampleFilmBorder;

  void _updateConfig(NegativeScanConfig next) {
    onUpdateRecipe(
      recipe.copyWith(
        negativeScanInversion: next.enabled,
        negativeScanConfig: next,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final isActive = recipe.isNegativeScanActive;
    final cfg = recipe.effectiveNegativeScanConfig;
    final dmin = cfg.dminRgb;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        FilmicInlineCheckToggleRow(
          toggleKey: FilmicFilmLabKeys.negativeScanOnChip,
          label: S92UiPolishStrings.negativeScanToggleTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.negativeFilmInvertPath,
          isChecked: isActive,
          onChanged: (enabled) => onUpdateRecipe(
            recipe.withNegativeScanEnabled(enabled),
          ),
          trailingAction: isActive && onSampleFilmBorder != null
              ? Semantics(
                  button: true,
                  label: S79GradingStrings.negativeScanSampleBorderTooltip,
                  child: Tooltip(
                    message: S79GradingStrings.negativeScanSampleBorderTooltip,
                    excludeFromSemantics: true,
                    preferBelow: false,
                    child: InkWell(
                      key: S79GradingKeys.negativeScanSampleBorderButton,
                      canRequestFocus: false,
                      customBorder: const CircleBorder(),
                      onTap: onSampleFilmBorder,
                      child: const SizedBox.square(
                        dimension: LayoutConstants.minTouchTargetSize,
                        child: Center(
                          child: EyedropperVectorIcon(
                            size: _sampleIconSize,
                            color: FilmicColors.seleniumSecondary,
                          ),
                        ),
                      ),
                    ),
                  ),
                )
              : null,
        ),
        if (isActive) ...<Widget>[
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanBaseRDial,
              label: S79GradingStrings.negativeScanBaseRLabel,
              iconKind: DialParameterIconKind.droplet,
              value: dmin[0].clamp(
                S79GradingBounds.negBaseMin,
                S79GradingBounds.negBaseMax,
              ),
              min: S79GradingBounds.negBaseMin,
              max: S79GradingBounds.negBaseMax,
              step: _baseStep,
              defaultValue: S79GradingBounds.negDefaultBaseR,
              accentColor: FilmicColors.scopeRedChannel,
              formatted: DialReadoutFormat.decimal(dmin[0]),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(
                cfg.copyWith(dminRgb: makeF32Array3(v, dmin[1], dmin[2])),
              ),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanBaseGDial,
              label: S79GradingStrings.negativeScanBaseGLabel,
              iconKind: DialParameterIconKind.droplet,
              value: dmin[1].clamp(
                S79GradingBounds.negBaseMin,
                S79GradingBounds.negBaseMax,
              ),
              min: S79GradingBounds.negBaseMin,
              max: S79GradingBounds.negBaseMax,
              step: _baseStep,
              defaultValue: S79GradingBounds.negDefaultBaseG,
              accentColor: FilmicColors.scopeGreenChannel,
              formatted: DialReadoutFormat.decimal(dmin[1]),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(
                cfg.copyWith(dminRgb: makeF32Array3(dmin[0], v, dmin[2])),
              ),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanBaseBDial,
              label: S79GradingStrings.negativeScanBaseBLabel,
              iconKind: DialParameterIconKind.droplet,
              value: dmin[2].clamp(
                S79GradingBounds.negBaseMin,
                S79GradingBounds.negBaseMax,
              ),
              min: S79GradingBounds.negBaseMin,
              max: S79GradingBounds.negBaseMax,
              step: _baseStep,
              defaultValue: S79GradingBounds.negDefaultBaseB,
              accentColor: FilmicColors.scopeBlueChannel,
              formatted: DialReadoutFormat.decimal(dmin[2]),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(
                cfg.copyWith(dminRgb: makeF32Array3(dmin[0], dmin[1], v)),
              ),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanDensityOffsetDial,
              label: S79GradingStrings.negativeScanDensityOffsetLabel,
              iconKind: DialParameterIconKind.shadow,
              value: cfg.densityOffset.clamp(
                S79GradingBounds.negMinDensityOffset,
                S79GradingBounds.negMaxDensityOffset,
              ),
              min: S79GradingBounds.negMinDensityOffset,
              max: S79GradingBounds.negMaxDensityOffset,
              step: _densityStep,
              defaultValue: 0.0,
              formatted: DialReadoutFormat.decimal(cfg.densityOffset),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(cfg.copyWith(densityOffset: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanMaxDensityDial,
              label: S79GradingStrings.negativeScanMaxDensityLabel,
              iconKind: DialParameterIconKind.contrast,
              value: cfg.dMax.clamp(
                S79GradingBounds.negMinDMax,
                S79GradingBounds.negMaxDMax,
              ),
              min: S79GradingBounds.negMinDMax,
              max: S79GradingBounds.negMaxDMax,
              step: _gammaStep,
              defaultValue: S79GradingBounds.negDefaultDMax,
              formatted: DialReadoutFormat.decimal(cfg.dMax),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(cfg.copyWith(dMax: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanGammaDial,
              label: S79GradingStrings.negativeScanGammaLabel,
              iconKind: DialParameterIconKind.gamma,
              value: cfg.paperGamma.clamp(
                S79GradingBounds.negMinGamma,
                S79GradingBounds.negMaxGamma,
              ),
              min: S79GradingBounds.negMinGamma,
              max: S79GradingBounds.negMaxGamma,
              step: _gammaStep,
              defaultValue: S79GradingBounds.negDefaultGamma,
              formatted: DialReadoutFormat.decimal(cfg.paperGamma),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(cfg.copyWith(paperGamma: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanPrintEvDial,
              label: S79GradingStrings.negativeScanPrintEvLabel,
              iconKind: DialParameterIconKind.exposure,
              value: cfg.printEv,
              min: S79GradingBounds.negMinPrintEv,
              max: S79GradingBounds.negMaxPrintEv,
              step: _printEvStep,
              defaultValue: 0.0,
              accentColor: FilmicColors.brassDialAccent,
              formatted: AppConstants.formatSignedEv(cfg.printEv),
              formatValue: AppConstants.formatSignedEv,
              onChanged: (v) => _updateConfig(cfg.withPrintEv(v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanToeDial,
              label: S79GradingStrings.negativeScanToeLabel,
              iconKind: DialParameterIconKind.shadow,
              value: cfg.paperToe.clamp(0.0, 1.0),
              min: 0.0,
              max: 1.0,
              step: _densityStep,
              defaultValue: S79GradingBounds.negDefaultToe,
              formatted: DialReadoutFormat.decimal(cfg.paperToe),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(cfg.copyWith(paperToe: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.negativeScanShoulderDial,
              label: S79GradingStrings.negativeScanShoulderLabel,
              iconKind: DialParameterIconKind.scurve,
              value: cfg.paperShoulder.clamp(
                0.0,
                S79GradingBounds.negMaxShoulder,
              ),
              min: 0.0,
              max: S79GradingBounds.negMaxShoulder,
              step: _densityStep,
              defaultValue: S79GradingBounds.negDefaultShoulder,
              formatted: DialReadoutFormat.decimal(cfg.paperShoulder),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateConfig(cfg.copyWith(paperShoulder: v)),
            ),
          ),
        ],
      ],
    );
  }
}
