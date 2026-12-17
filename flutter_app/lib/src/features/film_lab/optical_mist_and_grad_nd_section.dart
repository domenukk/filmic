import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s91_lut_and_spectral_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/color_science/diffusion_psf.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'grain_and_optics_subsections.dart';

const double _unitStep = 0.02;
const double _coarseStep = 0.05;
const double _angleStepDeg = 5.0;
const double _gradNdStopStep = 0.1;

Color _modifiedMistGradAccent(double value, double defaultValue) =>
    (value - defaultValue).abs() > LayoutConstants.fineFloatComparisonEpsilon
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;

OpticalMistChoice _choiceForRustMistProfile(OpticalMistProfile profile) =>
    switch (profile) {
      OpticalMistProfile.softMicro => OpticalMistChoice.softMicro,
      OpticalMistProfile.warmHalo => OpticalMistChoice.warmHalo,
      OpticalMistProfile.classicMist => OpticalMistChoice.classicMist,
      OpticalMistProfile.atmosphericBloom => OpticalMistChoice.atmosphericBloom,
    };

/// Borderless rangefinder-inspired Optical Mist profile selector (`Off`, `Soft Micro`,
/// `Warm Halo`, `Classic Mist`, `Atmospheric Bloom`) and tactile parameter dials
/// (`Strength`, `Scale`, `Warmth`). Keeps sub-dials mounted while a profile is
/// open even if `Strength` is dragged all the way down to `0%` (only tapping
/// `Off` collapses the sub-dials).
class OpticalMistSubSection extends StatefulWidget {
  const OpticalMistSubSection({
    super.key = S79GradingKeys.opticalMistSection,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static String _formatMistStrength(double value) =>
      '${(value * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}';

  static String _formatMistScale(double value) =>
      '${value.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}${StringConstants.hslMultiplierSuffix}';

  @override
  State<OpticalMistSubSection> createState() => _OpticalMistSubSectionState();
}

class _OpticalMistSubSectionState extends State<OpticalMistSubSection> {
  late bool _isProfileOpen =
      widget.recipe.typedOpticalMistChoice != OpticalMistChoice.off;

  @override
  void didUpdateWidget(covariant OpticalMistSubSection oldWidget) {
    super.didUpdateWidget(oldWidget);
    final nextChoice = widget.recipe.typedOpticalMistChoice;
    if (nextChoice != OpticalMistChoice.off) {
      _isProfileOpen = true;
    } else if (oldWidget.recipe.filmStock != widget.recipe.filmStock) {
      _isProfileOpen = false;
    }
  }

  void _handleSelectChoice(OpticalMistChoice choice) {
    setState(() {
      _isProfileOpen = choice != OpticalMistChoice.off;
    });
    widget.onUpdateRecipe(widget.recipe.withOpticalMistChoice(choice));
  }

  @override
  Widget build(BuildContext context) {
    final recipe = widget.recipe;
    final activeChoice = _isProfileOpen
        ? _choiceForRustMistProfile(recipe.opticalMistProfile)
        : recipe.typedOpticalMistChoice;
    final isActive = activeChoice != OpticalMistChoice.off;
    final base = widget.baselineRecipe;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: S79GradingStrings.opticalMistHeader,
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
                for (final (idx, choice)
                    in OpticalMistChoice.values.indexed) ...<Widget>[
                  if (idx > 0) const SizedBox(width: LayoutConstants.space4),
                  GrainAndOpticsOptionPill(
                    pillKey: S79GradingKeys.opticalMistProfilePill(choice.code),
                    title: choice.label,
                    isSelected: choice == activeChoice,
                    isOffOption: choice == OpticalMistChoice.off,
                    onTap: () => _handleSelectChoice(choice),
                  ),
                ],
              ],
            ),
          ),
        ),
        if (isActive) ...<Widget>[
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.opticalMistStrengthDial,
              label: S79GradingStrings.opticalMistStrengthLabel,
              iconKind: DialParameterIconKind.atmosphere,
              value: recipe.opticalMistStrength.clamp(
                S79GradingBounds.minOpticalMistStrength,
                S79GradingBounds.maxOpticalMistStrength,
              ),
              min: S79GradingBounds.minOpticalMistStrength,
              max: S79GradingBounds.maxOpticalMistStrength,
              step: _coarseStep,
              defaultValue: base?.opticalMistStrength ??
                  S79GradingBounds.defaultOpticalMistActiveStrength,
              accentColor: _modifiedMistGradAccent(
                recipe.opticalMistStrength,
                base?.opticalMistStrength ??
                    S79GradingBounds.defaultOpticalMistActiveStrength,
              ),
              formatted: OpticalMistSubSection._formatMistStrength(
                recipe.opticalMistStrength,
              ),
              formatValue: OpticalMistSubSection._formatMistStrength,
              onChanged: (val) => widget.onUpdateRecipe(
                recipe.copyWith(opticalMistStrength: val),
              ),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.opticalMistScaleDial,
              label: S79GradingStrings.opticalMistScaleLabel,
              iconKind: DialParameterIconKind.grainSize,
              value: recipe.opticalMistScale.clamp(
                S79GradingBounds.minOpticalMistScale,
                S79GradingBounds.maxOpticalMistScale,
              ),
              min: S79GradingBounds.minOpticalMistScale,
              max: S79GradingBounds.maxOpticalMistScale,
              step: _coarseStep,
              defaultValue: base?.opticalMistScale ??
                  S79GradingBounds.defaultOpticalMistScale,
              accentColor: _modifiedMistGradAccent(
                recipe.opticalMistScale,
                base?.opticalMistScale ??
                    S79GradingBounds.defaultOpticalMistScale,
              ),
              formatted: OpticalMistSubSection._formatMistScale(
                recipe.opticalMistScale,
              ),
              formatValue: OpticalMistSubSection._formatMistScale,
              onChanged: (val) => widget.onUpdateRecipe(
                recipe.copyWith(opticalMistScale: val),
              ),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.opticalMistWarmthDial,
              label: S79GradingStrings.opticalMistWarmthLabel,
              iconKind: DialParameterIconKind.temperature,
              value: recipe.opticalMistWarmth.clamp(
                S79GradingBounds.minOpticalMistWarmth,
                S79GradingBounds.maxOpticalMistWarmth,
              ),
              min: S79GradingBounds.minOpticalMistWarmth,
              max: S79GradingBounds.maxOpticalMistWarmth,
              step: _coarseStep,
              defaultValue: base?.opticalMistWarmth ?? 0.0,
              accentColor: _modifiedMistGradAccent(
                recipe.opticalMistWarmth,
                base?.opticalMistWarmth ?? 0.0,
              ),
              formatted:
                  DialReadoutFormat.signedPercent(recipe.opticalMistWarmth),
              formatValue: DialReadoutFormat.signedPercent,
              onChanged: (val) => widget.onUpdateRecipe(
                recipe.copyWith(opticalMistWarmth: val),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// Single-line SVG checkmark toggle enabling halo-free edge-guided dehaze.
class DehazeModeSelectorRow extends StatelessWidget {
  const DehazeModeSelectorRow({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final isGuided = recipe.dehazeMode == DehazeMode.darkChannelGuided;
    return FilmicInlineCheckToggleRow(
      toggleKey:
          S79GradingKeys.dehazeModePill(DehazeMode.darkChannelGuided.name),
      label: S92UiPolishStrings.opticsGuidedDehazeTitle,
      svgPathData: FilmicSpectralAndLutSvgPaths.dirEdgePath,
      isChecked: isGuided,
      onChanged: (enabled) => onUpdateRecipe(
        recipe.copyWith(
          dehazeMode:
              enabled ? DehazeMode.darkChannelGuided : DehazeMode.localContrast,
        ),
      ),
    );
  }
}

/// Multi-bounce (`1..6`), energy-conserving checkmark, and highlight boost
/// controls paired beneath the Halation strength slider when halation is active.
class HalationMultiBounceControls extends StatelessWidget {
  const HalationMultiBounceControls({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final activeBounces = recipe.halationBounces.clamp(
      S79GradingBounds.minHalationBounces,
      S79GradingBounds.maxHalationBounces,
    );
    final isBalanced = recipe.halationEnergyConserving ==
        HalationResponseMode.energyConserving;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        FilmicInlineCheckToggleRow(
          toggleKey: S79GradingKeys.halationResponsePill(
            HalationResponseMode.energyConserving.name,
          ),
          label: S92UiPolishStrings.opticsHalationBalancedTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.highlightRecoverPath,
          isChecked: isBalanced,
          onChanged: (enabled) => onUpdateRecipe(
            recipe.copyWith(
              halationEnergyConserving: enabled
                  ? HalationResponseMode.energyConserving
                  : HalationResponseMode.additive,
            ),
          ),
        ),
        _S79LabeledOptionRow(
          label: S79GradingStrings.halationBouncesLabel,
          children: <Widget>[
            for (var b = S79GradingBounds.minHalationBounces;
                b <= S79GradingBounds.maxHalationBounces;
                b++) ...<Widget>[
              if (b > S79GradingBounds.minHalationBounces)
                const SizedBox(width: LayoutConstants.space4),
              GrainAndOpticsOptionPill(
                pillKey: S79GradingKeys.halationBounceChip(b),
                title: '$b',
                isSelected: activeBounces == b,
                onTap: () => onUpdateRecipe(
                  recipe.copyWith(halationBounces: b),
                ),
              ),
            ],
          ],
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S91LutAndSpectralKeys.halationHighlightBoostDial,
            label: S91LutAndSpectralStrings.halationHighlightBoostLabel,
            iconKind: DialParameterIconKind.halation,
            value: recipe.halationHighlightBoost.clamp(
              S91LutAndSpectralBounds.minHalationHighlightBoost,
              S91LutAndSpectralBounds.maxHalationHighlightBoost,
            ),
            min: S91LutAndSpectralBounds.minHalationHighlightBoost,
            max: S91LutAndSpectralBounds.maxHalationHighlightBoost,
            step: S91LutAndSpectralBounds.halationHighlightBoostStep,
            defaultValue: S91LutAndSpectralBounds.defaultHalationHighlightBoost,
            accentColor: _modifiedMistGradAccent(
              recipe.halationHighlightBoost,
              S91LutAndSpectralBounds.defaultHalationHighlightBoost,
            ),
            formatted: DialReadoutFormat.percent(
              recipe.halationHighlightBoost.clamp(
                S91LutAndSpectralBounds.minHalationHighlightBoost,
                S91LutAndSpectralBounds.maxHalationHighlightBoost,
              ),
            ),
            formatValue: DialReadoutFormat.percent,
            onChanged: (v) =>
                onUpdateRecipe(recipe.copyWith(halationHighlightBoost: v)),
          ),
        ),
      ],
    );
  }
}

/// Oriented optical Graduated ND glass filter section (`Density`, `Angle`,
/// `Softness`, `Horizon`, and subtle neutral/warm/cool glass tints).
class GraduatedNdSubSection extends StatelessWidget {
  const GraduatedNdSubSection({
    super.key = S79GradingKeys.gradNdSection,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static String _formatStops(double stops) =>
      '${stops.toStringAsFixed(1)}${S79GradingStrings.evUnitSuffix}';

  static String _formatSignedDeg(double deg) =>
      DialReadoutFormat.signedDegrees(deg);

  void _updateGrad(GraduatedNdRecipe next) {
    if (!next.isActive) {
      onUpdateRecipe(recipe.copyWith(clearGraduatedNd: true));
      return;
    }
    onUpdateRecipe(recipe.copyWith(graduatedNd: next));
  }

  @override
  Widget build(BuildContext context) {
    final grad = recipe.effectiveGraduatedNd;
    final isActive = grad.isActive;
    final activeTint = GraduatedNdTintPreset.matchTintRgb(grad.tintRgb);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: S79GradingStrings.gradNdHeader,
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S79GradingKeys.gradNdDensityDial,
            label: S79GradingStrings.gradNdDensityLabel,
            iconKind: DialParameterIconKind.exposure,
            value: grad.densityStops.clamp(
              S79GradingBounds.minGradNdStops,
              S79GradingBounds.maxGradNdStops,
            ),
            min: S79GradingBounds.minGradNdStops,
            max: S79GradingBounds.maxGradNdStops,
            step: _gradNdStopStep,
            defaultValue: 0.0,
            accentColor: isActive
                ? FilmicColors.brassDialAccent
                : FilmicColors.silverHalidePrimary,
            formatted: _formatStops(grad.densityStops),
            formatValue: _formatStops,
            onChanged: (val) => _updateGrad(grad.copyWith(densityStops: val)),
          ),
        ),
        if (isActive) ...<Widget>[
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.gradNdAngleDial,
              label: S79GradingStrings.gradNdAngleLabel,
              iconKind: DialParameterIconKind.pivot,
              value: grad.angleDeg.clamp(
                S79GradingBounds.minGradNdAngleDeg,
                S79GradingBounds.maxGradNdAngleDeg,
              ),
              min: S79GradingBounds.minGradNdAngleDeg,
              max: S79GradingBounds.maxGradNdAngleDeg,
              step: _angleStepDeg,
              defaultValue: 0.0,
              accentColor: _modifiedMistGradAccent(grad.angleDeg, 0.0),
              formatted: _formatSignedDeg(grad.angleDeg),
              formatValue: _formatSignedDeg,
              onChanged: (val) => _updateGrad(grad.copyWith(angleDeg: val)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.gradNdSoftnessDial,
              label: S79GradingStrings.gradNdSoftnessLabel,
              iconKind: DialParameterIconKind.vignette,
              value: grad.softness.clamp(
                S79GradingBounds.minGradNdSoftness,
                S79GradingBounds.maxGradNdSoftness,
              ),
              min: S79GradingBounds.minGradNdSoftness,
              max: S79GradingBounds.maxGradNdSoftness,
              step: _coarseStep,
              defaultValue: S79GradingBounds.defaultGradNdSoftness,
              accentColor: _modifiedMistGradAccent(
                grad.softness,
                S79GradingBounds.defaultGradNdSoftness,
              ),
              formatted: DialReadoutFormat.percent(grad.softness),
              formatValue: DialReadoutFormat.percent,
              onChanged: (val) => _updateGrad(grad.copyWith(softness: val)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.gradNdHorizonDial,
              label: S79GradingStrings.gradNdHorizonLabel,
              iconKind: DialParameterIconKind.pivot,
              value: grad.anchorY.clamp(0.0, 1.0),
              min: 0.0,
              max: 1.0,
              step: _unitStep,
              defaultValue: S79GradingBounds.defaultGradNdAnchor,
              accentColor: _modifiedMistGradAccent(
                grad.anchorY,
                S79GradingBounds.defaultGradNdAnchor,
              ),
              formatted: DialReadoutFormat.percent(grad.anchorY),
              formatValue: DialReadoutFormat.percent,
              onChanged: (val) => _updateGrad(grad.copyWith(anchorY: val)),
            ),
          ),
          _S79LabeledOptionRow(
            label: S79GradingStrings.gradNdTintLabel,
            children: <Widget>[
              for (final (idx, preset)
                  in GraduatedNdTintPreset.values.indexed) ...<Widget>[
                if (idx > 0) const SizedBox(width: LayoutConstants.space4),
                GrainAndOpticsOptionPill(
                  pillKey: S79GradingKeys.gradNdTintPresetPill(preset.code),
                  title: preset.label,
                  isSelected: preset == activeTint,
                  isOffOption: preset == GraduatedNdTintPreset.neutral,
                  dotColor: preset.dotColor,
                  onTap: () => _updateGrad(
                    grad.copyWith(tintRgb: preset.toTintRgb()),
                  ),
                ),
              ],
            ],
          ),
        ],
      ],
    );
  }
}

class _S79LabeledOptionRow extends StatelessWidget {
  const _S79LabeledOptionRow({
    required this.label,
    required this.children,
  });

  final String label;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: LayoutConstants.opticsSelectorLabelWidth,
            child: Text(
              label,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          Expanded(
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                padding: const EdgeInsets.only(
                  left: LayoutConstants.space6,
                  right: LayoutConstants.space16,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: children,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
