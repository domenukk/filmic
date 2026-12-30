import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_concept_preview_renderer.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/color_science/spectral_filter.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'color_balance_wheels_widget.dart';
import 'emulsion_chemistry_panel.dart';
import 'grain_and_optics_subsections.dart';
import 'spectral_filter_and_emulsion_section.dart';
import 'tone_curve_canvas.dart';

export 'negative_scan_section.dart';
export 'spectral_filter_and_emulsion_section.dart';

/// Unified Darkroom Chemistry & Split Toning panel (`FilmLabSection.splitToning` / `Chemistry`):
/// consolidates Shadow & Highlight Split Toning, Darkroom Chemical Toners, Cross-Processing,
/// Bleach Bypass (ENR), Solarization, Infrared Emulsion, Optical Glass Filters, Print Enlarger,
/// and Negative Film Scan Calibration.
class SplitToningPanel extends StatelessWidget {
  const SplitToningPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.showColorWheels = false,
    this.filterStackHeader,
    this.onSampleNegativeBorder,
    this.previewSource,
  });

  static const String splitToningSectionHeader = 'SPLIT TONING';
  static const String shadowSaturationLabel =
      StringConstants.splitToneShadowSaturationLabel;
  static const String highlightSaturationLabel =
      StringConstants.splitToneHighlightSaturationLabel;

  static const Divider _sectionDivider = Divider(
    height: LayoutConstants.hairlineThickness,
  );

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool showColorWheels;
  final Widget? filterStackHeader;
  final VoidCallback? onSampleNegativeBorder;
  final FilmicConceptPreviewSource? previewSource;

  /// Shared 3-Way `OKab` Color Balance Wheels builder reused by both `Color`
  /// (`HslColorMixerPanel`) and standalone `SplitToningPanel` consumers.
  static Widget buildColorBalanceWheelsForRecipe({
    required FilmRecipe recipe,
    FilmRecipe? baselineRecipe,
    required ValueChanged<FilmRecipe> onUpdateRecipe,
  }) {
    final base = baselineRecipe;
    final baseThreeWay = base?.colorBalanceThreeWay;
    final threeWay = recipe.colorBalanceThreeWay;
    return ColorBalanceWheelsWidget(
      shadows: ColorBalanceWheelValue(
        hueDeg: recipe.splitShadowHue,
        saturation: recipe.splitShadowSaturation,
        luma: threeWay.shadowLuma,
      ),
      midtones: ColorBalanceWheelValue(
        hueDeg: threeWay.midtoneHueDeg,
        saturation: threeWay.midtoneSaturation,
        luma: threeWay.midtoneLuma,
      ),
      highlights: ColorBalanceWheelValue(
        hueDeg: recipe.splitHighlightHue,
        saturation: recipe.splitHighlightSaturation,
        luma: threeWay.highlightLuma,
      ),
      baselineShadows: base == null
          ? ColorBalanceWheelValue.neutral
          : ColorBalanceWheelValue(
              hueDeg: base.splitShadowHue,
              saturation: base.splitShadowSaturation,
              luma: baseThreeWay?.shadowLuma ?? 0.0,
            ),
      baselineMidtones: baseThreeWay == null
          ? ColorBalanceWheelValue.neutral
          : ColorBalanceWheelValue(
              hueDeg: baseThreeWay.midtoneHueDeg,
              saturation: baseThreeWay.midtoneSaturation,
              luma: baseThreeWay.midtoneLuma,
            ),
      baselineHighlights: base == null
          ? ColorBalanceWheelValue.neutral
          : ColorBalanceWheelValue(
              hueDeg: base.splitHighlightHue,
              saturation: base.splitHighlightSaturation,
              luma: baseThreeWay?.highlightLuma ?? 0.0,
            ),
      onShadowsWheelChanged: (hue, sat) => onUpdateRecipe(
        recipe.copyWith(splitShadowHue: hue, splitShadowSaturation: sat),
      ),
      onShadowsLumaChanged: (luma) => onUpdateRecipe(
        recipe.copyWith(
          colorBalanceThreeWay: threeWay.copyWith(shadowLuma: luma),
        ),
      ),
      onMidtonesWheelChanged: (hue, sat) => onUpdateRecipe(
        recipe.copyWith(
          colorBalanceThreeWay: threeWay.copyWith(
            midtoneHueDeg: hue,
            midtoneSaturation: sat,
          ),
        ),
      ),
      onMidtonesLumaChanged: (luma) => onUpdateRecipe(
        recipe.copyWith(
          colorBalanceThreeWay: threeWay.copyWith(midtoneLuma: luma),
        ),
      ),
      onHighlightsWheelChanged: (hue, sat) => onUpdateRecipe(
        recipe.copyWith(splitHighlightHue: hue, splitHighlightSaturation: sat),
      ),
      onHighlightsLumaChanged: (luma) => onUpdateRecipe(
        recipe.copyWith(
          colorBalanceThreeWay: threeWay.copyWith(highlightLuma: luma),
        ),
      ),
      onResetAll: () => onUpdateRecipe(
        recipe.copyWith(
          splitShadowHue:
              base?.splitShadowHue ??
              LayoutConstants.splitToneShadowsHueDefault,
          splitShadowSaturation:
              base?.splitShadowSaturation ?? LayoutConstants.hslNeutralOffset,
          splitHighlightHue:
              base?.splitHighlightHue ??
              LayoutConstants.splitToneHighlightsHueDefault,
          splitHighlightSaturation:
              base?.splitHighlightSaturation ??
              LayoutConstants.hslNeutralOffset,
          colorBalanceThreeWay:
              base?.colorBalanceThreeWay ?? ColorBalanceThreeWayCopyX.neutral,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final base = baselineRecipe;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (showColorWheels) ...<Widget>[
          buildColorBalanceWheelsForRecipe(
            recipe: recipe,
            baselineRecipe: base,
            onUpdateRecipe: onUpdateRecipe,
          ),
          _sectionDivider,
        ],
        const FilmLabSectionHeaderLabel(title: splitToningSectionHeader),
        ..._buildToneZoneDials(
          hueLabel: StringConstants.splitToneShadowHueLabel,
          hueValue: recipe.splitShadowHue,
          defaultHue:
              base?.splitShadowHue ??
              LayoutConstants.splitToneShadowsHueDefault,
          onHueChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(splitShadowHue: val)),
          saturationLabel: shadowSaturationLabel,
          saturationValue: recipe.splitShadowSaturation,
          defaultSaturation:
              base?.splitShadowSaturation ?? LayoutConstants.hslNeutralOffset,
          onSaturationChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(splitShadowSaturation: val)),
        ),
        _sectionDivider,
        ..._buildToneZoneDials(
          hueLabel: StringConstants.splitToneHighlightHueLabel,
          hueValue: recipe.splitHighlightHue,
          defaultHue:
              base?.splitHighlightHue ??
              LayoutConstants.splitToneHighlightsHueDefault,
          onHueChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(splitHighlightHue: val)),
          saturationLabel: highlightSaturationLabel,
          saturationValue: recipe.splitHighlightSaturation,
          defaultSaturation:
              base?.splitHighlightSaturation ??
              LayoutConstants.hslNeutralOffset,
          onSaturationChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(splitHighlightSaturation: val)),
        ),
        _sectionDivider,
        _buildBalanceDial(),
        _sectionDivider,
        ChemicalTonerSelectorRow(
          selectedToner: recipe.typedDarkroomToner,
          recipe: recipe,
          baselineRecipe: base,
          onUpdateRecipe: onUpdateRecipe,
          onSelectToner: (toner) =>
              onUpdateRecipe(recipe.withChemicalToner(toner)),
        ),
        _sectionDivider,
        CrossProcessSelectorRow(
          selectedMode: recipe.typedCrossProcessMode,
          onSelectMode: (mode) =>
              onUpdateRecipe(recipe.withCrossProcessMode(mode)),
        ),
        _sectionDivider,
        BleachBypassSelectorRow(
          recipe: recipe,
          baselineRecipe: base,
          onUpdateRecipe: onUpdateRecipe,
        ),
        _sectionDivider,
        EmulsionCouplerAndScanSection(
          recipe: recipe,
          baselineRecipe: base,
          onUpdateRecipe: onUpdateRecipe,
          onSampleFilmBorder: onSampleNegativeBorder,
        ),
        _sectionDivider,
        SpectralEmulsionPrintEnlargerSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
          collapsible: true,
          previewSource: previewSource,
        ),
        _sectionDivider,
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.chemistrySpecialEffectsDisclosure,
          title: S92UiPolishStrings.chemistrySpecialEffectsTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.darkroomSparkPath,
          hasNonDefaultValue: _hasActiveSpecialEffects,
          initiallyExpanded: _hasActiveSpecialEffects,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              SolarizationDials(
                recipe: recipe,
                baselineRecipe: base,
                onUpdateRecipe: onUpdateRecipe,
              ),
              _sectionDivider,
              InfraredSubSection(
                recipe: recipe,
                baselineRecipe: base,
                onUpdateRecipe: onUpdateRecipe,
              ),
              const SizedBox(height: LayoutConstants.space8),
              SpectralGlassFilterSection(
                recipe: recipe,
                onUpdateRecipe: onUpdateRecipe,
              ),
            ],
          ),
        ),
        if (filterStackHeader != null) ...<Widget>[
          _sectionDivider,
          filterStackHeader!,
        ],
      ],
    );
  }

  bool get _hasActiveSpecialEffects =>
      recipe.typedSolarizationMode != SolarizationMode.none ||
      recipe.typedInfraredMode != InfraredMode.none ||
      recipe.spectralGlassFilter != SpectralGlassFilter.none ||
      recipe.spectralCustomFilter != null;

  List<Widget> _buildToneZoneDials({
    required String hueLabel,
    required double hueValue,
    required double defaultHue,
    required ValueChanged<double> onHueChanged,
    required String saturationLabel,
    required double saturationValue,
    required double defaultSaturation,
    required ValueChanged<double> onSaturationChanged,
  }) {
    final isSaturationZero =
        saturationValue <= LayoutConstants.floatComparisonEpsilon;
    final effectiveDefaultHue = isSaturationZero ? hueValue : defaultHue;
    return <Widget>[
      CurveDialPadding(
        child: TactileDialRow(
          label: hueLabel,
          iconKind: DialParameterIconKind.hueWheel,
          value: hueValue,
          min: LayoutConstants.hueCircleStartDegrees,
          max: LayoutConstants.hueFullCircleDegrees,
          step: LayoutConstants.hueDialStepDegrees,
          defaultValue: effectiveDefaultHue,
          formatted: DialReadoutFormat.degrees(hueValue),
          onChanged: onHueChanged,
        ),
      ),
      CurveDialPadding(
        child: TactileDialRow(
          label: saturationLabel,
          iconKind: DialParameterIconKind.saturation,
          value: saturationValue,
          min: AppConstants.minSplitToneSaturation,
          max: AppConstants.maxSplitToneSaturation,
          step: LayoutConstants.hslDialStep,
          defaultValue: defaultSaturation,
          formatted: DialReadoutFormat.percent(saturationValue),
          onChanged: onSaturationChanged,
        ),
      ),
    ];
  }

  Widget _buildBalanceDial() {
    final defaultBalance =
        baselineRecipe?.splitBalance ?? LayoutConstants.hslNeutralOffset;
    return CurveDialPadding(
      child: TactileDialRow(
        label: StringConstants.splitToneBalanceLabel,
        iconKind: DialParameterIconKind.contrast,
        value: recipe.splitBalance,
        min: AppConstants.minSplitToneBalance,
        max: AppConstants.maxSplitToneBalance,
        step: LayoutConstants.splitToneBalanceDialStep,
        defaultValue: defaultBalance,
        formatted: DialReadoutFormat.decimal(recipe.splitBalance),
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(splitBalance: val)),
      ),
    );
  }
}
