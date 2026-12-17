import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/film_roll_session.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'chroma_and_spline_curves_section.dart';
import 'emulsion_chemistry_panel.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'local_adjustment_masks_section.dart';
import 'tone_curve_canvas.dart';

export 'chroma_and_spline_curves_section.dart';
export 'emulsion_chemistry_panel.dart';
export 'local_adjustment_masks_section.dart';
export 'tone_curve_canvas.dart';

const double _exposureThirdStopStep = 1.0 / 3.0;
const double _defaultContrast = 1.0;
const double _defaultHighlightRolloff = 0.15;
const double _minShadowLift = -1.0;
const double _maxShadowLift = 1.0;
const double _minMidpointPivot = 0.1;
const double _maxMidpointPivot = 0.9;
const double _defaultMidpointPivot = 0.5;
const double _minChannelCurveOffset = -1.0;
const double _maxChannelCurveOffset = 1.0;
const double _rgbSwatchDiameter = 18.0;
const String _channelSemanticsSuffix = ' channel';

/// Marker enum for modified-indicator dots on [ToneRgbCurveChannel] swatches.
enum ToneRgbCurveModifiedDot {
  red,
  green,
  blue,
}

/// Strongly-typed per-channel RGB tone curve selector (`R`, `G`, `B`).
enum ToneRgbCurveChannel {
  red(
    shortCode: 'R',
    label: 'Red',
    swatchColor: FilmicColors.scopeRedChannel,
    modifiedDot: ToneRgbCurveModifiedDot.red,
  ),
  green(
    shortCode: 'G',
    label: 'Green',
    swatchColor: FilmicColors.scopeGreenChannel,
    modifiedDot: ToneRgbCurveModifiedDot.green,
  ),
  blue(
    shortCode: 'B',
    label: 'Blue',
    swatchColor: FilmicColors.scopeBlueChannel,
    modifiedDot: ToneRgbCurveModifiedDot.blue,
  );

  const ToneRgbCurveChannel({
    required this.shortCode,
    required this.label,
    required this.swatchColor,
    required this.modifiedDot,
  });

  final String shortCode;
  final String label;
  final Color swatchColor;
  final ToneRgbCurveModifiedDot modifiedDot;

  ValueKey<ToneRgbCurveChannel> get swatchKey =>
      ValueKey<ToneRgbCurveChannel>(this);

  ValueKey<ToneRgbCurveModifiedDot> get activeDotKey =>
      ValueKey<ToneRgbCurveModifiedDot>(modifiedDot);

  double toeOf(FilmRecipe recipe) => switch (this) {
        ToneRgbCurveChannel.red => recipe.curvesToeR,
        ToneRgbCurveChannel.green => recipe.curvesToeG,
        ToneRgbCurveChannel.blue => recipe.curvesToeB,
      };

  double shoulderOf(FilmRecipe recipe) => switch (this) {
        ToneRgbCurveChannel.red => recipe.curvesShoulderR,
        ToneRgbCurveChannel.green => recipe.curvesShoulderG,
        ToneRgbCurveChannel.blue => recipe.curvesShoulderB,
      };

  double defaultToeOf(FilmRecipe? baseline) =>
      baseline != null ? toeOf(baseline) : 0.0;

  double defaultShoulderOf(FilmRecipe? baseline) =>
      baseline != null ? shoulderOf(baseline) : 0.0;

  bool isModified(FilmRecipe recipe, {FilmRecipe? baseline}) {
    final toeDelta = (toeOf(recipe) - defaultToeOf(baseline)).abs();
    final shoulderDelta =
        (shoulderOf(recipe) - defaultShoulderOf(baseline)).abs();
    return toeDelta > LayoutConstants.fineFloatComparisonEpsilon ||
        shoulderDelta > LayoutConstants.fineFloatComparisonEpsilon;
  }

  FilmRecipe withToe(FilmRecipe recipe, double value) => switch (this) {
        ToneRgbCurveChannel.red => recipe.copyWith(curvesToeR: value),
        ToneRgbCurveChannel.green => recipe.copyWith(curvesToeG: value),
        ToneRgbCurveChannel.blue => recipe.copyWith(curvesToeB: value),
      };

  FilmRecipe withShoulder(FilmRecipe recipe, double value) => switch (this) {
        ToneRgbCurveChannel.red => recipe.copyWith(curvesShoulderR: value),
        ToneRgbCurveChannel.green => recipe.copyWith(curvesShoulderG: value),
        ToneRgbCurveChannel.blue => recipe.copyWith(curvesShoulderB: value),
      };
}

/// Strongly-typed RGB channel curve parameters (`Toe` and `Shoulder`).
enum ToneRgbCurveControl {
  toe(
    label: 'Toe',
    iconKind: DialParameterIconKind.shadow,
  ),
  shoulder(
    label: 'Shoulder',
    iconKind: DialParameterIconKind.scurve,
  );

  const ToneRgbCurveControl({
    required this.label,
    required this.iconKind,
  });

  final String label;
  final DialParameterIconKind iconKind;

  ValueKey<ToneRgbCurveControl> get dialKey =>
      ValueKey<ToneRgbCurveControl>(this);
}

/// Interactive Tone Curve & Sensitometry editor pairing a direct-manipulation
/// master/RGB curve canvas with primary tone dials, push/pull development, and
/// curve-shape fine tuning.
class ToneCurvesPanel extends StatefulWidget {
  const ToneCurvesPanel({
    super.key,
    required this.recipe,
    required this.curveSamples,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.selectedPushPullStop = FilmPushPullStop.boxSpeed,
    this.onSelectPushPullStop,
    this.toolNotifier,
    this.onAutoSolveTone,
  });

  static const Key autoToneButtonKey = GradingToolsKeys.toneAutoButton;

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ToneCurveSamples curveSamples;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final FilmPushPullStop selectedPushPullStop;
  final ValueChanged<FilmPushPullStop>? onSelectPushPullStop;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;
  final VoidCallback? onAutoSolveTone;

  @override
  State<ToneCurvesPanel> createState() => _ToneCurvesPanelState();
}

class _ToneCurvesPanelState extends State<ToneCurvesPanel> {
  static const Divider _sectionDivider =
      Divider(height: LayoutConstants.hairlineThickness);
  static const String _masterCurveChipLabel = 'All';
  static const String _masterCurveChipSemantics = 'Master luminance curve';

  ToneRgbCurveChannel? _activeRgbChannel;

  ToneCurveEditTarget get _editTarget => switch (_activeRgbChannel) {
        null => ToneCurveEditTarget.master,
        ToneRgbCurveChannel.red => ToneCurveEditTarget.red,
        ToneRgbCurveChannel.green => ToneCurveEditTarget.green,
        ToneRgbCurveChannel.blue => ToneCurveEditTarget.blue,
      };

  @override
  Widget build(BuildContext context) {
    final recipe = widget.recipe;
    final baseline = widget.baselineRecipe;
    final selectedRgb = _activeRgbChannel;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (widget.onAutoSolveTone != null)
          Padding(
            padding: const EdgeInsets.only(right: LayoutConstants.space4),
            child: Align(
              alignment: Alignment.centerRight,
              child: Semantics(
                button: true,
                label: GradingToolsStrings.autoToneTooltip,
                child: Tooltip(
                  message: GradingToolsStrings.autoToneTooltip,
                  excludeFromSemantics: true,
                  child: InkWell(
                    key: ToneCurvesPanel.autoToneButtonKey,
                    canRequestFocus: false,
                    customBorder: const CircleBorder(),
                    onTap: widget.onAutoSolveTone,
                    child: const SizedBox.square(
                      dimension: LayoutConstants.minTouchTargetSize,
                      child: Center(
                        child: AutoAssistSparkVectorIcon(
                          size: LayoutConstants.settingsIconSize,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ToneCurveCanvasCard(
          curveSamples: widget.curveSamples,
          midpointPivot: recipe.curvesMidpoint,
          toner: recipe.typedDarkroomToner,
          recipe: recipe,
          baselineRecipe: baseline,
          onUpdateRecipe: widget.onUpdateRecipe,
          editTarget: _editTarget,
        ),
        _MasterToneDials(
          recipe: recipe,
          baselineRecipe: baseline,
          onUpdateRecipe: widget.onUpdateRecipe,
        ),
        _sectionDivider,
        LocalAdjustmentMasksSection(
          recipe: recipe,
          onUpdateRecipe: widget.onUpdateRecipe,
          toolNotifier: widget.toolNotifier,
        ),
        if (widget.onSelectPushPullStop != null) ...<Widget>[
          _sectionDivider,
          PushPullProcessSelectorRow(
            selectedStop: widget.selectedPushPullStop,
            onSelectStop: widget.onSelectPushPullStop!,
          ),
        ],
        _sectionDivider,
        const _ToneSectionHeader(
          title: FilmicFilmLabStrings.toneSensitometrySectionHeader,
        ),
        SensitometryDials(
          recipe: recipe,
          baselineRecipe: baseline,
          onUpdateRecipe: widget.onUpdateRecipe,
        ),
        _sectionDivider,
        const _ToneSectionHeader(
          title: FilmicFilmLabStrings.toneRgbChannelsSectionHeader,
        ),
        _RgbToeShoulderDials(
          recipe: recipe,
          baselineRecipe: baseline,
          selectedChannel: selectedRgb,
          masterChipLabel: _masterCurveChipLabel,
          masterChipSemantics: _masterCurveChipSemantics,
          onSelectChannel: (ch) => setState(() => _activeRgbChannel = ch),
          onUpdateRecipe: widget.onUpdateRecipe,
        ),
        _sectionDivider,
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.toneFineCurvesDisclosure,
          title: S92UiPolishStrings.toneFineCurvesTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.colorPipelineCurvePath,
          hasNonDefaultValue: _hasCustomFineCurves(recipe),
          initiallyExpanded: _hasCustomFineCurves(recipe),
          child: ChromaAndSplineCurvesSection(
            recipe: recipe,
            onUpdateRecipe: widget.onUpdateRecipe,
          ),
        ),
      ],
    );
  }

  static bool _hasCustomFineCurves(FilmRecipe recipe) {
    final cfg = recipe.colorCurves;
    if (cfg == null) {
      return false;
    }
    if (cfg.guidedOklabChromaSmooth.abs() >
        LayoutConstants.fineFloatComparisonEpsilon) {
      return true;
    }
    for (final ch in FreeformCurveChannel.values) {
      final pts = cfg.effectiveSplineFor(ch).points;
      if (pts.length > 2) {
        return true;
      }
      if (pts.length == 2 &&
          ((pts[0].x).abs() > LayoutConstants.fineFloatComparisonEpsilon ||
              (pts[0].y).abs() > LayoutConstants.fineFloatComparisonEpsilon ||
              (pts[1].x - 1.0).abs() >
                  LayoutConstants.fineFloatComparisonEpsilon ||
              (pts[1].y - 1.0).abs() >
                  LayoutConstants.fineFloatComparisonEpsilon)) {
        return true;
      }
    }
    return cfg.chromaByLuma != null || cfg.chromaByChroma != null;
  }
}

class _ToneSectionHeader extends StatelessWidget {
  const _ToneSectionHeader({required this.title});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space12,
        LayoutConstants.space2,
      ),
      child: Text(
        title,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.seleniumSecondary,
          letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}

class _MasterToneDials extends StatelessWidget {
  const _MasterToneDials({
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static Color _activeOrNeutralAccent(
    double value,
    double defaultValue,
    Color activeAccent,
  ) =>
      (value - defaultValue).abs() <= LayoutConstants.fineFloatComparisonEpsilon
          ? FilmicColors.silverHalidePrimary
          : activeAccent;

  Widget _buildMasterToneDial({
    required Key dialKey,
    required String label,
    required DialParameterIconKind iconKind,
    required double value,
    required double min,
    required double max,
    required double defaultValue,
    required String formatted,
    required ValueChanged<double> onChanged,
    double step = LayoutConstants.hslDialStep,
    Color accentColor = FilmicColors.brassDialAccent,
    String Function(double value)? formatValue,
  }) {
    return CurveDialPadding(
      child: TactileDialRow(
        dialKey: dialKey,
        label: label,
        iconKind: iconKind,
        value: value,
        min: min,
        max: max,
        step: step,
        defaultValue: defaultValue,
        accentColor: _activeOrNeutralAccent(value, defaultValue, accentColor),
        formatted: formatted,
        formatValue: formatValue,
        onChanged: onChanged,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final base = baselineRecipe;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildMasterToneDial(
          dialKey: FilmicFilmLabKeys.toneDialExposure,
          label: FilmicFilmLabStrings.toneExposureLabel,
          iconKind: DialParameterIconKind.exposure,
          value: recipe.exposureCompensation,
          min: AppConstants.minExposureCompEv,
          max: AppConstants.maxExposureCompEv,
          step: _exposureThirdStopStep,
          defaultValue: base?.exposureCompensation ?? recipe.defaultExposureEv,
          formatted: AppConstants.formatSignedEv(recipe.exposureCompensation),
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(exposureCompensation: val)),
        ),
        _buildMasterToneDial(
          dialKey: FilmicFilmLabKeys.toneDialContrast,
          label: FilmicFilmLabStrings.toneContrastLabel,
          iconKind: DialParameterIconKind.contrast,
          value: recipe.contrast,
          min: AppConstants.minContrast,
          max: AppConstants.maxContrast,
          defaultValue: base?.contrast ?? _defaultContrast,
          formatted: DialReadoutFormat.multiplier(recipe.contrast),
          formatValue: DialReadoutFormat.multiplier,
          onChanged: (val) => onUpdateRecipe(recipe.copyWith(contrast: val)),
        ),
        _buildMasterToneDial(
          dialKey: FilmicFilmLabKeys.toneDialHighlights,
          label: FilmicFilmLabStrings.toneHighlightsLabel,
          iconKind: DialParameterIconKind.highlightRoll,
          value: recipe.highlightRolloff,
          min: 0.0,
          max: 1.0,
          defaultValue: base?.highlightRolloff ?? _defaultHighlightRolloff,
          formatted: DialReadoutFormat.percent(recipe.highlightRolloff),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(highlightRolloff: val)),
        ),
        _buildMasterToneDial(
          dialKey: FilmicFilmLabKeys.toneDialShadows,
          label: FilmicFilmLabStrings.toneShadowsLabel,
          iconKind: DialParameterIconKind.shadow,
          value: recipe.shadowLift,
          min: _minShadowLift,
          max: _maxShadowLift,
          defaultValue: base?.shadowLift ?? 0.0,
          formatted: DialReadoutFormat.signedPercent(recipe.shadowLift),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.copyWith(shadowLift: val)),
        ),
        _buildMasterToneDial(
          dialKey: FilmicFilmLabKeys.toneDialPivot,
          label: FilmicFilmLabStrings.tonePivotLabel,
          iconKind: DialParameterIconKind.pivot,
          value: recipe.curvesMidpoint,
          min: _minMidpointPivot,
          max: _maxMidpointPivot,
          defaultValue: base?.curvesMidpoint ?? _defaultMidpointPivot,
          formatted: DialReadoutFormat.percent(recipe.curvesMidpoint),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(curvesMidpoint: val)),
        ),
      ],
    );
  }
}

class _RgbToeShoulderDials extends StatelessWidget {
  const _RgbToeShoulderDials({
    required this.recipe,
    required this.selectedChannel,
    required this.masterChipLabel,
    required this.masterChipSemantics,
    required this.onSelectChannel,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ToneRgbCurveChannel? selectedChannel;
  final String masterChipLabel;
  final String masterChipSemantics;
  final ValueChanged<ToneRgbCurveChannel?> onSelectChannel;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  Widget _buildChannelOffsetDial({
    required ToneRgbCurveControl control,
    required ToneRgbCurveChannel channel,
    required double value,
    required double defaultValue,
    required ValueChanged<double> onChanged,
  }) {
    final effectiveAccent = (value - defaultValue).abs() <=
            LayoutConstants.fineFloatComparisonEpsilon
        ? FilmicColors.silverHalidePrimary
        : channel.swatchColor;
    return CurveDialPadding(
      child: TactileDialRow(
        dialKey: control.dialKey,
        label: control.label,
        semanticsLabel: '${channel.label} ${control.label}',
        iconKind: control.iconKind,
        value: value,
        min: _minChannelCurveOffset,
        max: _maxChannelCurveOffset,
        step: LayoutConstants.hslDialStep,
        defaultValue: defaultValue,
        formatted: DialReadoutFormat.signedPercent(value),
        formatValue: DialReadoutFormat.signedPercent,
        accentColor: effectiveAccent,
        onChanged: onChanged,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final dialChannel = selectedChannel ?? ToneRgbCurveChannel.red;
    final isMasterSelected = selectedChannel == null;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
          ),
          child: Row(
            children: <Widget>[
              Semantics(
                button: true,
                selected: isMasterSelected,
                label: masterChipSemantics,
                child: InkWell(
                  key: FilmicFilmLabKeys.toneCurveMasterTargetButton,
                  canRequestFocus: false,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                  onTap: () => onSelectChannel(null),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minWidth: LayoutConstants.minTouchTargetSize,
                      minHeight: LayoutConstants.minTouchTargetSize,
                    ),
                    child: Center(
                      child: Text(
                        masterChipLabel,
                        maxLines: 1,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: isMasterSelected
                              ? FilmicColors.silverHalidePrimary
                              : FilmicColors.seleniumSecondary,
                          fontWeight: isMasterSelected
                              ? FontWeight.w700
                              : FontWeight.w500,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              for (final ch in ToneRgbCurveChannel.values)
                Expanded(
                  child: _RgbChannelSwatch(
                    channel: ch,
                    isSelected: ch == selectedChannel,
                    isModified: ch.isModified(recipe, baseline: baselineRecipe),
                    onTap: () => onSelectChannel(
                      selectedChannel == ch ? null : ch,
                    ),
                  ),
                ),
            ],
          ),
        ),
        _buildChannelOffsetDial(
          control: ToneRgbCurveControl.toe,
          channel: dialChannel,
          value: dialChannel.toeOf(recipe),
          defaultValue: dialChannel.defaultToeOf(baselineRecipe),
          onChanged: (val) => onUpdateRecipe(
            dialChannel.withToe(recipe, val),
          ),
        ),
        _buildChannelOffsetDial(
          control: ToneRgbCurveControl.shoulder,
          channel: dialChannel,
          value: dialChannel.shoulderOf(recipe),
          defaultValue: dialChannel.defaultShoulderOf(baselineRecipe),
          onChanged: (val) => onUpdateRecipe(
            dialChannel.withShoulder(recipe, val),
          ),
        ),
      ],
    );
  }
}

class _RgbChannelSwatch extends StatelessWidget {
  const _RgbChannelSwatch({
    required this.channel,
    required this.isSelected,
    required this.isModified,
    required this.onTap,
  });

  final ToneRgbCurveChannel channel;
  final bool isSelected;
  final bool isModified;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final textColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${channel.label}$_channelSemanticsSuffix',
      child: Tooltip(
        message: channel.label,
        excludeFromSemantics: true,
        child: InkWell(
          key: channel.swatchKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: SizedBox(
            height: LayoutConstants.minTouchTargetSize,
            child: Stack(
              alignment: Alignment.center,
              children: <Widget>[
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Container(
                      width: _rgbSwatchDiameter,
                      height: _rgbSwatchDiameter,
                      padding: const EdgeInsets.all(
                        LayoutConstants.hslBandSwatchRingGap,
                      ),
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        border: isSelected
                            ? Border.all(
                                color: FilmicColors.silverHalidePrimary,
                                width: LayoutConstants.hslBandSwatchRingWidth,
                              )
                            : null,
                      ),
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: channel.swatchColor,
                        ),
                      ),
                    ),
                    const SizedBox(width: LayoutConstants.space6),
                    Text(
                      channel.shortCode,
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: textColor,
                        fontWeight:
                            isSelected ? FontWeight.w700 : FontWeight.w500,
                        fontFeatures: const <FontFeature>[
                          FontFeature.tabularFigures(),
                        ],
                      ),
                    ),
                  ],
                ),
                if (isModified)
                  Positioned(
                    bottom: LayoutConstants.space2,
                    child: Container(
                      key: channel.activeDotKey,
                      width: LayoutConstants.hslBandModifiedDotSize,
                      height: LayoutConstants.hslBandModifiedDotSize,
                      decoration: const BoxDecoration(
                        shape: BoxShape.circle,
                        color: FilmicColors.silverHalidePrimary,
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
