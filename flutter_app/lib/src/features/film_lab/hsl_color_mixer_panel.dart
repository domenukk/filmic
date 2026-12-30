import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'split_toning_panel.dart';
import 'targeted_color_editor_section.dart';

/// Compact 8-band selective color OKLCH mixer powered by tactile Vernier dials,
/// including `[AWB]` / `[Manual]` vector mode toggle, single-readout `Warmth`
/// (`±K`) vs Manual `Temp`, `Tint`, `Saturation`, and concise per-band dials.
class HslColorMixerPanel extends StatefulWidget {
  const HslColorMixerPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.baselineAwbShiftKelvin = 0.0,
    this.baselineAwbShiftTint = 0.0,
    this.onAutoSolveWb,
    this.showColorBalanceWheels = true,
  });

  static const Key autoWbButtonKey = GradingToolsKeys.colorAutoWbButton;

  static const String warmthShiftLabel = 'Warmth';
  static const String neutralKelvinShiftReadout = '±0K';
  static const String kelvinUnitSuffix = 'K';
  static const String saturationLabel = 'Saturation';
  static const String masterSaturationSemanticsLabel = 'Master Saturation';
  static const String bandHueLabel = 'Hue';
  static const String bandSaturationLabel = 'Saturation';
  static const String bandLuminanceLabel = 'Luminance';

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final double baselineAwbShiftKelvin;
  final double baselineAwbShiftTint;
  final VoidCallback? onAutoSolveWb;
  final bool showColorBalanceWheels;

  @override
  State<HslColorMixerPanel> createState() => _HslColorMixerPanelState();
}

class _HslColorMixerPanelState extends State<HslColorMixerPanel> {
  static const double _neutralWhiteBalanceTempK = 5500.0;
  static const double _temperatureDialStepK = 50.0;
  static const double _tintDialStep = 1.0;
  static const double _neutralTintOffset = 0.0;
  static const double _tempActiveEpsilonK = 1.0;
  static const double _tintActiveEpsilon = 0.5;
  static const double _wbIconSize = 14.0;
  static const double _wbLabelWidth = 28.0;

  HslColorBand _selectedBand = HslColorBand.values.first;

  FilmRecipe get recipe => widget.recipe;

  ValueChanged<FilmRecipe> get onUpdateRecipe => widget.onUpdateRecipe;

  static String _formatTempReadout(double val, {required bool isSmartAwb}) {
    if (!isSmartAwb) {
      return '${val.round()}${HslColorMixerPanel.kelvinUnitSuffix}';
    }
    final offsetK = val.round();
    if (offsetK == 0) {
      return HslColorMixerPanel.neutralKelvinShiftReadout;
    }
    final prefix = offsetK > 0 ? StringConstants.positiveSignPrefix : '';
    return '$prefix$offsetK${HslColorMixerPanel.kelvinUnitSuffix}';
  }

  static String _formatTintReadout(double val) {
    final rounded = val.round();
    if (rounded == 0) {
      return StringConstants.tintNeutralReadout;
    }
    return rounded > 0
        ? '${StringConstants.positiveSignPrefix}$rounded'
        : '$rounded';
  }

  static Color _activeOrNeutralAccent(
    double value,
    double defaultValue,
    Color activeAccent, {
    double epsilon = LayoutConstants.fineFloatComparisonEpsilon,
  }) => (value - defaultValue).abs() <= epsilon
      ? FilmicColors.silverHalidePrimary
      : activeAccent;

  @override
  Widget build(BuildContext context) {
    final band = _selectedBand;
    final isSmartAwb = recipe.smartAwb;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildWhiteBalanceRow(isSmartAwb),
        ..._buildMasterColorDials(isSmartAwb),
        const Divider(height: LayoutConstants.hairlineThickness),
        _HslBandSelector(
          recipe: recipe,
          selectedBand: band,
          onSelectBand: (selected) => setState(() => _selectedBand = selected),
        ),
        ..._buildSelectedBandDials(band),
        const Divider(height: LayoutConstants.hairlineThickness),
        TargetedColorEditorSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        if (widget.showColorBalanceWheels) ...<Widget>[
          const Divider(height: LayoutConstants.hairlineThickness),
          SplitToningPanel.buildColorBalanceWheelsForRecipe(
            recipe: recipe,
            baselineRecipe: widget.baselineRecipe,
            onUpdateRecipe: onUpdateRecipe,
          ),
        ],
      ],
    );
  }

  List<Widget> _buildMasterColorDials(bool isSmartAwb) {
    final base = widget.baselineRecipe;
    final tempVal = isSmartAwb ? recipe.awbShiftKelvin : recipe.temperature;
    final tempMin = isSmartAwb
        ? AppConstants.minAwbShiftKelvin
        : AppConstants.minTemperatureK;
    final tempMax = isSmartAwb
        ? AppConstants.maxAwbShiftKelvin
        : AppConstants.maxTemperatureK;
    final tempDefault = isSmartAwb
        ? (base?.awbShiftKelvin ?? widget.baselineAwbShiftKelvin)
        : (base?.temperature ?? _neutralWhiteBalanceTempK);

    final tintVal = isSmartAwb ? recipe.awbShiftTint : recipe.tint;
    final tintMin = isSmartAwb
        ? AppConstants.minAwbShiftTint
        : AppConstants.minTint;
    final tintMax = isSmartAwb
        ? AppConstants.maxAwbShiftTint
        : AppConstants.maxTint;
    final tintDefault = isSmartAwb
        ? (base?.awbShiftTint ?? widget.baselineAwbShiftTint)
        : (base?.tint ?? _neutralTintOffset);

    final satDefault =
        base?.saturation ?? LayoutConstants.hslNeutralMasterSaturation;

    return <Widget>[
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.colorDialTemperature,
          label: isSmartAwb
              ? HslColorMixerPanel.warmthShiftLabel
              : StringConstants.hslTempLabel,
          iconKind: DialParameterIconKind.temperature,
          value: tempVal,
          min: tempMin,
          max: tempMax,
          step: _temperatureDialStepK,
          defaultValue: tempDefault,
          accentColor: _activeOrNeutralAccent(
            tempVal,
            tempDefault,
            FilmicColors.brassDialAccent,
            epsilon: _tempActiveEpsilonK,
          ),
          formatted: _formatTempReadout(tempVal, isSmartAwb: isSmartAwb),
          formatValue: (val) => _formatTempReadout(val, isSmartAwb: isSmartAwb),
          onChanged: (val) => onUpdateRecipe(
            isSmartAwb
                ? recipe.copyWith(awbShiftKelvin: val, smartAwb: true)
                : recipe.copyWith(temperature: val, smartAwb: false),
          ),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.colorDialTint,
          label: FilmicFilmLabStrings.hslTintLabel,
          iconKind: DialParameterIconKind.droplet,
          value: tintVal,
          min: tintMin,
          max: tintMax,
          step: _tintDialStep,
          defaultValue: tintDefault,
          accentColor: _activeOrNeutralAccent(
            tintVal,
            tintDefault,
            FilmicColors.scopeGreenChannel,
            epsilon: _tintActiveEpsilon,
          ),
          formatted: _formatTintReadout(tintVal),
          formatValue: _formatTintReadout,
          onChanged: (val) => onUpdateRecipe(
            isSmartAwb
                ? recipe.copyWith(awbShiftTint: val, smartAwb: true)
                : recipe.copyWith(tint: val, smartAwb: false),
          ),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          label: HslColorMixerPanel.saturationLabel,
          semanticsLabel: HslColorMixerPanel.masterSaturationSemanticsLabel,
          iconKind: DialParameterIconKind.saturation,
          value: recipe.saturation,
          min: AppConstants.minSaturation,
          max: AppConstants.maxSaturation,
          step: LayoutConstants.hslDialStep,
          defaultValue: satDefault,
          formatted: DialReadoutFormat.multiplier(recipe.saturation),
          formatValue: DialReadoutFormat.multiplier,
          onChanged: (val) => onUpdateRecipe(recipe.copyWith(saturation: val)),
        ),
      ),
    ];
  }

  List<Widget> _buildSelectedBandDials(HslColorBand band) {
    final base = widget.baselineRecipe;
    final hueDeg = recipe.hueForBand(band);
    final defaultHue =
        base?.hueForBand(band) ?? LayoutConstants.hslNeutralHueDeg;
    final satVal = recipe.saturationForBand(band);
    final defaultSat =
        base?.saturationForBand(band) ?? LayoutConstants.hslNeutralOffset;
    final lumVal = recipe.luminanceForBand(band);
    final defaultLum =
        base?.luminanceForBand(band) ?? LayoutConstants.hslNeutralOffset;

    return <Widget>[
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.hslBandHueDial,
          label: HslColorMixerPanel.bandHueLabel,
          semanticsLabel: '${band.label} ${HslColorMixerPanel.bandHueLabel}',
          iconKind: DialParameterIconKind.hueWheel,
          value: hueDeg,
          min: AppConstants.minHslBandHueDeg,
          max: AppConstants.maxHslBandHueDeg,
          step: LayoutConstants.hslHueDialStepDeg,
          defaultValue: defaultHue,
          accentColor: _activeOrNeutralAccent(
            hueDeg,
            defaultHue,
            FilmicColors.brassDialAccent,
            epsilon: LayoutConstants.hslHueActiveEpsilonDeg,
          ),
          formatted: DialReadoutFormat.signedDegrees(hueDeg),
          formatValue: DialReadoutFormat.signedDegrees,
          onChanged: (val) => onUpdateRecipe(recipe.withBandHue(band, val)),
        ),
      ),
      _buildBandOffsetDial(
        band: band,
        label: HslColorMixerPanel.bandSaturationLabel,
        iconKind: DialParameterIconKind.saturation,
        value: satVal,
        defaultValue: defaultSat,
        accentColor: _activeOrNeutralAccent(
          satVal,
          defaultSat,
          FilmicColors.brassDialAccent,
        ),
        onChanged: (val) =>
            onUpdateRecipe(recipe.withBandSaturation(band, val)),
      ),
      _buildBandOffsetDial(
        band: band,
        label: HslColorMixerPanel.bandLuminanceLabel,
        iconKind: DialParameterIconKind.exposure,
        value: lumVal,
        defaultValue: defaultLum,
        accentColor: FilmicColors.scopeLumaSilver,
        onChanged: (val) => onUpdateRecipe(recipe.withBandLuminance(band, val)),
      ),
    ];
  }

  Widget _buildBandOffsetDial({
    required HslColorBand band,
    required String label,
    required DialParameterIconKind iconKind,
    required double value,
    required double defaultValue,
    required Color accentColor,
    required ValueChanged<double> onChanged,
  }) {
    return FilmicDialRowPadding(
      verticalPadding: 0.0,
      child: TactileDialRow(
        label: label,
        semanticsLabel: '${band.label} $label',
        iconKind: iconKind,
        value: value,
        min: AppConstants.minHslBandOffset,
        max: AppConstants.maxHslBandOffset,
        step: LayoutConstants.hslDialStep,
        defaultValue: defaultValue,
        accentColor: accentColor,
        formatted: DialReadoutFormat.signedPercent(value),
        formatValue: DialReadoutFormat.signedPercent,
        onChanged: onChanged,
      ),
    );
  }

  Widget _buildWhiteBalanceRow(bool isSmartAwb) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space12),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: _wbLabelWidth,
            child: Text(
              FilmicFilmLabStrings.hslWbHeaderLabel,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          Expanded(
            child: LayoutBuilder(
              builder: (context, constraints) {
                return HorizontalEdgeFadeMask(
                  stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                  child: SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    physics: const BouncingScrollPhysics(),
                    child: ConstrainedBox(
                      constraints: BoxConstraints(
                        minWidth: constraints.maxWidth,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: <Widget>[
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: <Widget>[
                                _WbModePill(
                                  pillKey: FilmicFilmLabKeys.colorAwbModeAuto,
                                  semanticsLabel:
                                      FilmicFilmLabStrings.wbModeAutoSemantics,
                                  label:
                                      StringConstants.modeAutoWhiteBalanceShort,
                                  icon: AwbBadgeVectorIcon(
                                    size: _wbIconSize,
                                    hasShift:
                                        widget.onAutoSolveWb == null &&
                                        recipe.hasCustomAwbShift,
                                    color: isSmartAwb
                                        ? (recipe.hasCustomAwbShift
                                              ? FilmicColors.brassDialAccent
                                              : FilmicColors
                                                    .silverHalidePrimary)
                                        : FilmicColors.seleniumSecondary,
                                  ),
                                  isSelected: isSmartAwb,
                                  onTap: () => onUpdateRecipe(
                                    recipe.copyWith(smartAwb: true),
                                  ),
                                ),
                                const SizedBox(width: LayoutConstants.space4),
                                _WbModePill(
                                  pillKey: FilmicFilmLabKeys.colorAwbModeManual,
                                  semanticsLabel: FilmicFilmLabStrings
                                      .wbModeManualSemantics,
                                  label:
                                      FilmicFilmLabStrings.hslKelvinModeLabel,
                                  icon: KelvinThermometerVectorIcon(
                                    size: _wbIconSize,
                                    color: !isSmartAwb
                                        ? FilmicColors.silverHalidePrimary
                                        : FilmicColors.seleniumSecondary,
                                  ),
                                  isSelected: !isSmartAwb,
                                  onTap: () => onUpdateRecipe(
                                    recipe.copyWith(smartAwb: false),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              if (widget.onAutoSolveWb != null)
                                Semantics(
                                  button: true,
                                  label: GradingToolsStrings.autoWbTooltip,
                                  child: Tooltip(
                                    message: GradingToolsStrings.autoWbTooltip,
                                    excludeFromSemantics: true,
                                    child: InkWell(
                                      key: HslColorMixerPanel.autoWbButtonKey,
                                      canRequestFocus: false,
                                      customBorder: const CircleBorder(),
                                      onTap: widget.onAutoSolveWb,
                                      child: const SizedBox.square(
                                        dimension:
                                            LayoutConstants.minTouchTargetSize,
                                        child: Center(
                                          child: AutoAssistSparkVectorIcon(
                                            size: LayoutConstants
                                                .settingsIconSize,
                                          ),
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ValueListenableBuilder<FilmLabCanvasToolState>(
                                valueListenable: filmLabCanvasToolNotifier,
                                builder: (context, toolState, _) {
                                  final isPickingWb =
                                      toolState.mode ==
                                      FilmLabCanvasToolMode.wbEyedropper;
                                  return _WbModePill(
                                    pillKey:
                                        GradingToolsKeys.wbEyedropperButton,
                                    semanticsLabel:
                                        GradingToolsStrings.wbEyedropperTooltip,
                                    label: GradingToolsStrings
                                        .wbEyedropperShortLabel,
                                    icon: EyedropperVectorIcon(
                                      size: _wbIconSize,
                                      color: isPickingWb
                                          ? FilmicColors.brassDialAccent
                                          : FilmicColors.seleniumSecondary,
                                    ),
                                    isSelected: isPickingWb,
                                    onTap: () => toggleFilmLabCanvasToolMode(
                                      FilmLabCanvasToolMode.wbEyedropper,
                                    ),
                                  );
                                },
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _WbModePill extends StatelessWidget {
  const _WbModePill({
    required this.semanticsLabel,
    required this.label,
    required this.icon,
    required this.isSelected,
    required this.onTap,
    this.pillKey,
  });

  final Key? pillKey;
  final String semanticsLabel;
  final String label;
  final Widget icon;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final fgColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      child: Tooltip(
        message: semanticsLabel,
        excludeFromSemantics: true,
        child: InkWell(
          key: pillKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: LayoutConstants.space4,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        icon,
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          label,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            fontSize:
                                LayoutConstants.chemistryOptionChipFontSize,
                            color: fgColor,
                            fontWeight: isSelected
                                ? FontWeight.w700
                                : FontWeight.w500,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: LayoutConstants.proToolsTallyGap),
                    FilmicBrassTally(isActive: isSelected),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _HslBandSelector extends StatelessWidget {
  const _HslBandSelector({
    required this.recipe,
    required this.selectedBand,
    required this.onSelectBand,
  });

  final FilmRecipe recipe;
  final HslColorBand selectedBand;
  final ValueChanged<HslColorBand> onSelectBand;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
      child: Row(
        children: <Widget>[
          for (final band in HslColorBand.values)
            Expanded(
              child: _HslBandSwatch(
                band: band,
                isSelected: band == selectedBand,
                isModified: recipe.isBandModified(band),
                onTap: () => onSelectBand(band),
              ),
            ),
        ],
      ),
    );
  }
}

class _HslBandSwatch extends StatelessWidget {
  const _HslBandSwatch({
    required this.band,
    required this.isSelected,
    required this.isModified,
    required this.onTap,
  });

  final HslColorBand band;
  final bool isSelected;
  final bool isModified;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: isSelected,
      label: band.label,
      child: Tooltip(
        message: band.label,
        child: InkWell(
          key: FilmicFilmLabKeys.hslBandSwatch(band.name),
          customBorder: const CircleBorder(),
          onTap: onTap,
          child: SizedBox(
            height: LayoutConstants.minTouchTargetSize,
            child: Stack(
              alignment: Alignment.center,
              children: <Widget>[
                Container(
                  width: LayoutConstants.hslBandSwatchDiameter,
                  height: LayoutConstants.hslBandSwatchDiameter,
                  padding: const EdgeInsets.all(
                    LayoutConstants.hslBandSwatchRingGap,
                  ),
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    border: isSelected
                        ? Border.all(
                            color: FilmicColors.brassDialAccent,
                            width: LayoutConstants.hslBandSwatchRingWidth,
                          )
                        : null,
                  ),
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: band.swatchColor,
                    ),
                  ),
                ),
                if (isModified)
                  Positioned(
                    bottom: LayoutConstants.space2,
                    child: Container(
                      key: FilmicFilmLabKeys.hslBandActiveDot(band.name),
                      width: LayoutConstants.hslBandModifiedDotSize,
                      height: LayoutConstants.hslBandModifiedDotSize,
                      decoration: const BoxDecoration(
                        shape: BoxShape.circle,
                        color: FilmicColors.brassDialAccent,
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
