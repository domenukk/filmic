import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/film_roll_session.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'negative_scan_section.dart';

const double _defaultSolarizationThreshold = 0.5;
const double _minHdGamma = 0.2;
const double _maxHdGamma = 5.0;
const double _defaultHdGamma = 1.0;
const double _minSignedCurveParam = -1.0;
const double _maxSignedCurveParam = 1.0;

/// Borderless responsive option chip for emulsion chemistry selectors with
/// >= 44dp touch targets and unified [FilmicBrassTally] selection feedback.
class _ChemistryOptionChip extends StatelessWidget {
  const _ChemistryOptionChip({
    required this.label,
    required this.isSelected,
    required this.onTap,
    this.isOffOption = false,
    this.dotColor,
    this.chipKey,
    this.horizontalPadding = LayoutConstants.space6,
    this.trailingMargin = 0.0,
  });

  final String label;
  final bool isSelected;
  final VoidCallback onTap;
  final bool isOffOption;
  final Color? dotColor;
  final Key? chipKey;
  final double horizontalPadding;
  final double trailingMargin;

  Widget _buildChipContent() {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            if (dotColor != null && isSelected) ...<Widget>[
              Container(
                width: LayoutConstants.chemistryDotIndicatorSize,
                height: LayoutConstants.chemistryDotIndicatorSize,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: dotColor,
                ),
              ),
              const SizedBox(width: LayoutConstants.space4),
            ],
            Text(
              label,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: isSelected
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.seleniumSecondary,
                fontSize: LayoutConstants.chemistryOptionChipFontSize,
                fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
                letterSpacing: LayoutConstants.chipLetterSpacing,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
              ),
            ),
          ],
        ),
        const SizedBox(height: LayoutConstants.proToolsTallyGap),
        FilmicBrassTally(isActive: isSelected && !isOffOption),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: EdgeInsets.only(right: trailingMargin),
      child: InkWell(
        key: chipKey,
        canRequestFocus: false,
        onTap: onTap,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
            minWidth: LayoutConstants.minTouchTargetSize,
          ),
          child: Center(
            widthFactor: LayoutConstants.unscaledCropFactor,
            heightFactor: LayoutConstants.unscaledCropFactor,
            child: Padding(
              padding: EdgeInsets.symmetric(
                horizontal: horizontalPadding,
                vertical: LayoutConstants.space4,
              ),
              child: _buildChipContent(),
            ),
          ),
        ),
      ),
    );
  }
}

/// Clean, understated section header for emulsion chemistry selector groups
/// (without repeating the selected chip right below it).
class _ChemistrySectionHeader extends StatelessWidget {
  const _ChemistrySectionHeader({required this.title});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Text(
      title,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: FilmicColors.seleniumSecondary,
        fontSize: LayoutConstants.fontMicro,
        fontWeight: FontWeight.w600,
        letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
      ),
    );
  }
}

/// Shared section container for horizontal emulsion chemistry option rows.
class _ChemistryChipSection extends StatelessWidget {
  const _ChemistryChipSection({
    required this.title,
    required this.chips,
    this.trailingDials,
    this.chipSpacing = LayoutConstants.space4,
    this.singleRowScrollable = false,
  });

  final String title;
  final List<Widget> chips;
  final Widget? trailingDials;
  final double chipSpacing;
  final bool singleRowScrollable;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(
        top: LayoutConstants.space8,
        bottom: LayoutConstants.space2,
      ),
      child: Column(
        crossAxisAlignment: singleRowScrollable
            ? CrossAxisAlignment.stretch
            : CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
            ),
            child: _ChemistrySectionHeader(title: title),
          ),
          if (singleRowScrollable)
            HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space12,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    for (var i = 0; i < chips.length; i++) ...<Widget>[
                      if (i > 0) SizedBox(width: chipSpacing),
                      chips[i],
                    ],
                  ],
                ),
              ),
            )
          else
            Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space12,
              ),
              child: Wrap(spacing: chipSpacing, children: chips),
            ),
          if (trailingDials != null) ...<Widget>[
            const SizedBox(height: LayoutConstants.space2),
            trailingDials!,
          ],
        ],
      ),
    );
  }
}

/// Compact single-row Push / Pull development stop selector (`−1`, `0`, `+1`, `+2`)
/// matching `Tonemap`, `Gamut`, and `Film Format` in `Film Lab -> Tone`.
class PushPullProcessSelectorRow extends StatelessWidget {
  const PushPullProcessSelectorRow({
    super.key,
    required this.selectedStop,
    required this.onSelectStop,
  });

  final FilmPushPullStop selectedStop;
  final ValueChanged<FilmPushPullStop> onSelectStop;

  static String _shortStopGlyph(FilmPushPullStop stop) => switch (stop) {
    FilmPushPullStop.pull1 => StringConstants.pushPullPull1Short,
    FilmPushPullStop.boxSpeed => StringConstants.pushPullNormalShort,
    FilmPushPullStop.push1 => StringConstants.pushPullPush1Short,
    FilmPushPullStop.push2 => StringConstants.pushPullPush2Short,
  };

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
              FilmicFilmLabStrings.chemistryPushPullInlineLabel,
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
                  children: <Widget>[
                    for (final stop in FilmPushPullStop.values)
                      Semantics(
                        button: true,
                        selected: stop == selectedStop,
                        label: stop.label,
                        child: _ChemistryOptionChip(
                          chipKey: FilmicFilmLabKeys.pushPullChip(stop.name),
                          label: _shortStopGlyph(stop),
                          isSelected: stop == selectedStop,
                          trailingMargin: LayoutConstants.space4,
                          onTap: () => onSelectStop(stop),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Optical B&W Wratten contrast glass filter strip (`None`, `Yellow (#8)`,
/// `Orange (#21)`, `Red (#25)`, `Green (#11)`) for monochrome stocks and
/// desaturated recipes in Film Lab (`S9`, `S75.4`).
class MonoContrastFilterSelectorRow extends StatelessWidget {
  const MonoContrastFilterSelectorRow({
    super.key = FilmicFilmLabKeys.filmLabMonoContrastFilterStrip,
    required this.selectedFilter,
    required this.onSelectFilter,
  });

  final MonoContrastGlassFilter selectedFilter;
  final ValueChanged<MonoContrastGlassFilter> onSelectFilter;

  /// Maps the Rust [MonoContrastFilter] recipe field to [MonoContrastGlassFilter].
  static MonoContrastGlassFilter fromRecipeFilter(MonoContrastFilter filter) =>
      switch (filter) {
        MonoContrastFilter.none => MonoContrastGlassFilter.none,
        MonoContrastFilter.yellow => MonoContrastGlassFilter.yellow,
        MonoContrastFilter.orange => MonoContrastGlassFilter.orange,
        MonoContrastFilter.red => MonoContrastGlassFilter.red,
        MonoContrastFilter.green => MonoContrastGlassFilter.green,
      };

  static String _wrattenFilterLabel(
    MonoContrastGlassFilter filter,
  ) => switch (filter) {
    MonoContrastGlassFilter.none => FilmicFilmLabStrings.monoFilterNoneLabel,
    MonoContrastGlassFilter.yellow =>
      FilmicFilmLabStrings.monoFilterYellowLabel,
    MonoContrastGlassFilter.orange =>
      FilmicFilmLabStrings.monoFilterOrangeLabel,
    MonoContrastGlassFilter.red => FilmicFilmLabStrings.monoFilterRedLabel,
    MonoContrastGlassFilter.green => FilmicFilmLabStrings.monoFilterGreenLabel,
  };

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(
        top: LayoutConstants.space6,
        bottom: LayoutConstants.space2,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          const Padding(
            padding: EdgeInsets.symmetric(horizontal: LayoutConstants.space12),
            child: _ChemistrySectionHeader(
              title: FilmicFilmLabStrings.chemistryMonoFilterSectionTitle,
            ),
          ),
          HorizontalEdgeFadeMask(
            stops: LayoutConstants.horizontalEdgeFadeShaderStops,
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              physics: const BouncingScrollPhysics(),
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space12,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  for (final filter in MonoContrastGlassFilter.values)
                    Semantics(
                      button: true,
                      selected: filter == selectedFilter,
                      label: _wrattenFilterLabel(filter),
                      child: _ChemistryOptionChip(
                        chipKey: FilmicFilmLabKeys.filmLabMonoFilterChip(
                          filter.name,
                        ),
                        label: _wrattenFilterLabel(filter),
                        isSelected: filter == selectedFilter,
                        isOffOption: filter == MonoContrastGlassFilter.none,
                        dotColor: filter == MonoContrastGlassFilter.none
                            ? null
                            : filter.glassColor,
                        horizontalPadding: LayoutConstants.space6,
                        trailingMargin:
                            filter == MonoContrastGlassFilter.values.last
                            ? 0.0
                            : LayoutConstants.space2,
                        onTap: () => onSelectFilter(filter),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Chemical Darkroom Toner selection choices & optional toner density/balance dials.
class ChemicalTonerSelectorRow extends StatelessWidget {
  const ChemicalTonerSelectorRow({
    super.key,
    required this.selectedToner,
    required this.onSelectToner,
    this.recipe,
    this.baselineRecipe,
    this.onUpdateRecipe,
  });

  final ChemicalTonerType selectedToner;
  final ValueChanged<ChemicalTonerType> onSelectToner;
  final FilmRecipe? recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe>? onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final activeRecipe = recipe;
    final update = onUpdateRecipe;
    final base = baselineRecipe;
    final showTonerDials =
        activeRecipe != null &&
        update != null &&
        selectedToner != ChemicalTonerType.none;
    final defaultDensity =
        base != null && base.typedDarkroomToner == selectedToner
        ? base.tonerIntensity
        : AppConstants.defaultTonerIntensity;
    final defaultBalance = base?.tonerBalance ?? 0.0;
    return _ChemistryChipSection(
      title: FilmicFilmLabStrings.chemistryTonersSectionTitle,
      chipSpacing: LayoutConstants.space4,
      singleRowScrollable: true,
      chips: ChemicalTonerType.values
          .map((toner) {
            return _ChemistryOptionChip(
              chipKey: FilmicFilmLabKeys.chemicalTonerChip(toner.name),
              label: toner.shortLabel,
              isSelected: toner == selectedToner,
              isOffOption: toner == ChemicalTonerType.none,
              dotColor: toner == ChemicalTonerType.none
                  ? null
                  : toner.accentColor,
              horizontalPadding: LayoutConstants.space4,
              onTap: () => onSelectToner(toner),
            );
          })
          .toList(growable: false),
      trailingDials: showTonerDials
          ? Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                _buildChemistryDialRow(
                  label: FilmicFilmLabStrings.chemistryTonerDensityLabel,
                  iconKind: DialParameterIconKind.droplet,
                  value: activeRecipe.tonerIntensity,
                  min: 0.0,
                  max: 1.0,
                  defaultValue: defaultDensity,
                  formatted: DialReadoutFormat.percent(
                    activeRecipe.tonerIntensity,
                  ),
                  formatValue: DialReadoutFormat.percent,
                  accentColor: FilmicColors.brassDialAccent,
                  onChanged: (val) =>
                      update(activeRecipe.withTonerIntensity(val)),
                ),
                _buildChemistryDialRow(
                  label: FilmicFilmLabStrings.chemistryTonerBalanceLabel,
                  iconKind: DialParameterIconKind.pivot,
                  value: activeRecipe.tonerBalance,
                  min: _minSignedCurveParam,
                  max: _maxSignedCurveParam,
                  defaultValue: defaultBalance,
                  formatted: DialReadoutFormat.signedPercent(
                    activeRecipe.tonerBalance,
                  ),
                  formatValue: DialReadoutFormat.signedPercent,
                  accentColor: FilmicColors.brassDialAccent,
                  onChanged: (val) =>
                      update(activeRecipe.withTonerBalance(val)),
                ),
              ],
            )
          : null,
    );
  }
}

/// Development process look (`E-6 in C-41`, `C-41 in E-6`, `Rich Dye`, `Deep Sky`) selector row.
///
/// Titled `PROCESS` because only the first two modes are true cross-processing
/// baths; `Rich Dye` and `Deep Sky` are neutral-preserving dye-density looks.
/// Legacy recipes with [CrossProcessMode.lumaSkinPro] still show `Portrait` so users can switch off.
class CrossProcessSelectorRow extends StatelessWidget {
  const CrossProcessSelectorRow({
    super.key,
    required this.selectedMode,
    required this.onSelectMode,
  });

  static const String sectionTitle = 'PROCESS';

  /// Default picker modes (excludes deprecated legacy [CrossProcessMode.lumaSkinPro]).
  static const List<CrossProcessMode> defaultVisibleModes = <CrossProcessMode>[
    CrossProcessMode.none,
    CrossProcessMode.e6InC41,
    CrossProcessMode.c41InE6,
    CrossProcessMode.colorChrome,
    CrossProcessMode.colorChromeBlue,
  ];

  final CrossProcessMode selectedMode;
  final ValueChanged<CrossProcessMode> onSelectMode;

  @override
  Widget build(BuildContext context) {
    final visibleModes = selectedMode == CrossProcessMode.lumaSkinPro
        ? CrossProcessMode.values
        : defaultVisibleModes;
    return _ChemistryChipSection(
      title: sectionTitle,
      chipSpacing: LayoutConstants.space4,
      singleRowScrollable: true,
      chips: visibleModes
          .map((mode) {
            return _ChemistryOptionChip(
              chipKey: FilmicFilmLabKeys.crossProcessChip(mode.label),
              label: mode.shortLabel,
              isSelected: mode == selectedMode,
              isOffOption: mode == CrossProcessMode.none,
              dotColor: mode == CrossProcessMode.none ? null : mode.accentColor,
              horizontalPadding: LayoutConstants.space4,
              onTap: () => onSelectMode(mode),
            );
          })
          .toList(growable: false),
    );
  }
}

Widget _buildChemistryDialRow({
  required String label,
  required DialParameterIconKind iconKind,
  required double value,
  required double min,
  required double max,
  required double defaultValue,
  required String formatted,
  required ValueChanged<double> onChanged,
  String Function(double value)? formatValue,
  Key? dialKey,
  double step = LayoutConstants.hslDialStep,
  Color accentColor = FilmicColors.brassDialAccent,
}) {
  final isModified =
      (value - defaultValue).abs() > LayoutConstants.fineFloatComparisonEpsilon;
  return FilmicDialRowPadding(
    child: TactileDialRow(
      dialKey: dialKey,
      label: label,
      iconKind: iconKind,
      value: value,
      min: min,
      max: max,
      step: step,
      defaultValue: defaultValue,
      formatted: formatted,
      formatValue: formatValue,
      accentColor: isModified ? accentColor : FilmicColors.silverHalidePrimary,
      onChanged: onChanged,
    ),
  );
}

/// Negative film scan inversion & 7-parameter optical calibration selector
/// in `Film Lab -> Chemistry`. (`Edge Acutance` lives in `Sensor`.)
class EmulsionCouplerAndScanSection extends StatelessWidget {
  const EmulsionCouplerAndScanSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.showEdgeAcutanceDial = false,
    this.onSampleFilmBorder,
  });

  static const String offChipLabel = 'Off';
  static const String onChipLabel = 'On';

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool showEdgeAcutanceDial;
  final VoidCallback? onSampleFilmBorder;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        NegativeScanSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
          onSampleFilmBorder: onSampleFilmBorder,
        ),
        if (showEdgeAcutanceDial)
          _buildChemistryDialRow(
            dialKey: FilmicFilmLabKeys.chemistryDialEdgeAcutance,
            label: StringConstants.chemistryEdgeAcutanceLabel,
            iconKind: DialParameterIconKind.edgeAcutance,
            value: recipe.dirCouplerStrength,
            min: 0.0,
            max: 1.0,
            defaultValue: baselineRecipe?.dirCouplerStrength ?? 0.0,
            formatted: DialReadoutFormat.percent(recipe.dirCouplerStrength),
            formatValue: DialReadoutFormat.percent,
            accentColor: FilmicColors.brassDialAccent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.withDirCouplerStrength(val)),
          ),
      ],
    );
  }
}

/// Sabattier Solarization tone reversal controls.
class SolarizationDials extends StatelessWidget {
  const SolarizationDials({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final selectedMode = recipe.typedSolarizationMode;
    final isSolarized = selectedMode != SolarizationMode.none;

    return _ChemistryChipSection(
      title: FilmicFilmLabStrings.chemistrySolarizationSectionTitle,
      chips: SolarizationMode.values
          .map((mode) {
            return _ChemistryOptionChip(
              chipKey: FilmicFilmLabKeys.solarizationModeChip(mode.label),
              label: mode.shortLabel,
              isSelected: mode == selectedMode,
              isOffOption: mode == SolarizationMode.none,
              onTap: () => onUpdateRecipe(recipe.withSolarizationMode(mode)),
            );
          })
          .toList(growable: false),
      trailingDials: isSolarized ? _buildDials(selectedMode) : null,
    );
  }

  Widget _buildDials(SolarizationMode selectedMode) {
    final base = baselineRecipe;
    final defaultIntensity =
        base != null && base.typedSolarizationMode == selectedMode
        ? base.solarizationIntensity
        : AppConstants.defaultSolarizationIntensity;
    final defaultThreshold =
        base?.solarizationThreshold ?? _defaultSolarizationThreshold;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistrySolarizationIntensityLabel,
          iconKind: DialParameterIconKind.chemistryIntensity,
          value: recipe.solarizationIntensity,
          min: 0.0,
          max: 1.0,
          defaultValue: defaultIntensity,
          formatted: DialReadoutFormat.percent(recipe.solarizationIntensity),
          accentColor: FilmicColors.brassDialAccent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.withSolarizationIntensity(val)),
        ),
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistrySolarizationThresholdLabel,
          iconKind: DialParameterIconKind.thresholdGate,
          value: recipe.solarizationThreshold,
          min: 0.0,
          max: 1.0,
          defaultValue: defaultThreshold,
          formatted: DialReadoutFormat.percent(recipe.solarizationThreshold),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.withSolarizationThreshold(val)),
        ),
      ],
    );
  }
}

/// Chemical Bleach Bypass (ENR / Silver Retention) continuous slider row.
///
/// All active modes in Rust & WGSL share a single scalar `beta` (`0%..100%`),
/// so this exposes one continuous [TactileDialRow] displaying
/// [FilmRecipeCopyAndTypedAccessX.effectiveBleachBypassBeta] for lossless
/// legacy-recipe compatibility and writing `(full100, beta)` (or `(none, 0)`).
class BleachBypassSelectorRow extends StatelessWidget {
  const BleachBypassSelectorRow({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final effectiveBeta = recipe.effectiveBleachBypassBeta;
    final defaultBeta = baselineRecipe?.effectiveBleachBypassBeta ?? 0.0;
    return _buildChemistryDialRow(
      dialKey: FilmicFilmLabKeys.chemistryDialBleachBypass,
      label: FilmicFilmLabStrings.chemistryBleachBypassLabel,
      iconKind: DialParameterIconKind.chemistryIntensity,
      value: effectiveBeta,
      min: 0.0,
      max: 1.0,
      defaultValue: defaultBeta,
      formatted: DialReadoutFormat.percent(effectiveBeta),
      formatValue: DialReadoutFormat.percent,
      onChanged: (val) => onUpdateRecipe(recipe.withBleachBypassAmount(val)),
    );
  }
}

/// Hurter & Driffield (H&D) Sensitometry Dials (`Gamma`, `Toe Softness`, `Shoulder Roll`).
class SensitometryDials extends StatelessWidget {
  const SensitometryDials({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.showTonerDials = false,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool showTonerDials;

  @override
  Widget build(BuildContext context) {
    final toner = recipe.typedDarkroomToner;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildHdDials(),
        if (showTonerDials && toner != ChemicalTonerType.none)
          _buildTonerDials(toner),
      ],
    );
  }

  Widget _buildHdDials() {
    final defaultGamma = baselineRecipe?.hdGamma ?? _defaultHdGamma;
    final defaultToe = baselineRecipe?.hdToe ?? 0.0;
    final defaultShoulder = baselineRecipe?.hdShoulder ?? 0.0;
    final gammaAccent =
        (recipe.hdGamma - defaultGamma).abs() <=
            LayoutConstants.fineFloatComparisonEpsilon
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.brassDialAccent;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistryHdGammaLabel,
          iconKind: DialParameterIconKind.gamma,
          value: recipe.hdGamma,
          min: _minHdGamma,
          max: _maxHdGamma,
          step: LayoutConstants.splitToneBalanceDialStep,
          defaultValue: defaultGamma,
          formatted:
              '${DialReadoutFormat.decimal(recipe.hdGamma)}${FilmicFilmLabStrings.chemistryGammaUnitSuffix}',
          accentColor: gammaAccent,
          onChanged: (val) => onUpdateRecipe(recipe.withHdGamma(val)),
        ),
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistryToeSoftnessLabel,
          iconKind: DialParameterIconKind.shadow,
          value: recipe.hdToe,
          min: _minSignedCurveParam,
          max: _maxSignedCurveParam,
          defaultValue: defaultToe,
          formatted: DialReadoutFormat.signedPercent(recipe.hdToe),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.withHdToe(val)),
        ),
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistryShoulderRolloffLabel,
          iconKind: DialParameterIconKind.scurve,
          value: recipe.hdShoulder,
          min: _minSignedCurveParam,
          max: _maxSignedCurveParam,
          defaultValue: defaultShoulder,
          formatted: DialReadoutFormat.signedPercent(recipe.hdShoulder),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.withHdShoulder(val)),
        ),
      ],
    );
  }

  Widget _buildTonerDials(ChemicalTonerType toner) {
    final base = baselineRecipe;
    final defaultDensity = base != null && base.typedDarkroomToner == toner
        ? base.tonerIntensity
        : AppConstants.defaultTonerIntensity;
    final defaultBalance = base?.tonerBalance ?? 0.0;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistryTonerDensityLabel,
          iconKind: DialParameterIconKind.droplet,
          value: recipe.tonerIntensity,
          min: 0.0,
          max: 1.0,
          defaultValue: defaultDensity,
          formatted: DialReadoutFormat.percent(recipe.tonerIntensity),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) => onUpdateRecipe(recipe.withTonerIntensity(val)),
        ),
        _buildChemistryDialRow(
          label: FilmicFilmLabStrings.chemistryTonerBalanceLabel,
          iconKind: DialParameterIconKind.pivot,
          value: recipe.tonerBalance,
          min: _minSignedCurveParam,
          max: _maxSignedCurveParam,
          defaultValue: defaultBalance,
          formatted: DialReadoutFormat.signedPercent(recipe.tonerBalance),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.withTonerBalance(val)),
        ),
      ],
    );
  }
}
