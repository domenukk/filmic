import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_concept_preview_renderer.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart' show SyntheticScenePreset;
import '../../services/filmic_bridge_service.dart';
import '../../services/hardware_camera_models.dart';
import '../dials/tactile_dial_row.dart';
import 'grain_and_optics_subsections.dart';
import 'raw_highlight_reconstruct_section.dart';

const double _unitSliderStep = 0.02;
const double _coarseUnitSliderStep = 0.05;
const double _maxSharpening = 2.0;
const double _headroomPositiveEpsilon = 0.01;
const double _couplerGuideMinPreviewStrength = 0.75;

/// Consolidated Sensor & Output Pipeline panel (`FilmLabSection.rawSensorPreDemosaic` / `Sensor`):
/// Color & HDR Pipeline (`Tonemap`, `Gamut`, `Headroom`, `Local Tone`),
/// Detail & Sharpening (`Capture Detail` on RAW, `Edge Acutance`, `Sharpening`),
/// Noise Reduction (`Luminance`, `Color`), and RAW-only `Lens Shading`.
class RawSensorPanel extends StatelessWidget {
  const RawSensorPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.hasBayerRawInput = true,
    this.editingVideoClip,
    this.onStepVideoMotionGrain,
    this.onAutoSolveDenoise,
    this.previewSource,
  });

  static const Key autoDenoiseButtonKey = GradingToolsKeys.rawAutoDenoiseButton;

  static const String lumaDenoiseLabel = 'Luminance';
  static const String chromaDenoiseLabel = 'Color';
  static const String lumaDenoiseSemanticsLabel = 'Luminance noise reduction';
  static const String chromaDenoiseSemanticsLabel = 'Color noise reduction';
  static const String _appleTransferKeyword = 'APPLE';

  static const Divider _sectionDivider = Divider(
    height: LayoutConstants.space8,
    color: FilmicColors.subtleRule,
  );

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool hasBayerRawInput;
  final FilmicConceptPreviewSource? previewSource;
  final VideoRollItem? editingVideoClip;
  final VoidCallback? onStepVideoMotionGrain;
  final VoidCallback? onAutoSolveDenoise;

  static String formatVideoTransferAndShutterReadout(VideoRollItem clip) {
    final denom =
        const FilmicBridgeService().default180DegreeShutterDenominator(
      clip.fps,
    );
    final shutterText =
        '${FilmicFilmLabStrings.videoShutterUnitFractionPrefix}$denom'
        '${FilmicFilmLabStrings.videoShutterSecondsSuffix}'
        '${FilmicFilmLabStrings.video180DegreeShutterSuffix}';
    if (!clip.is10BitLog) {
      return '${FilmicFilmLabStrings.videoEightBitSdrUpperLabel}'
          '${StringConstants.readoutSeparator}$shutterText';
    }
    final String transferText = switch (clip.logSource) {
      HardwareLogSource.appleLog =>
        FilmicFilmLabStrings.videoAppleLogUpperLabel,
      HardwareLogSource.hlg10 =>
        '${StringConstants.videoTenBitPrefix}${FilmicFilmLabStrings.videoHlg10UpperLabel}',
      HardwareLogSource.filmicLogFromRaw || HardwareLogSource.none => () {
          final raw = clip.logSourceLabel.trim().toUpperCase();
          if (raw.isEmpty) {
            return '${StringConstants.videoTenBitPrefix}${FilmicFilmLabStrings.videoAcesCctUpperLabel}';
          }
          if (raw.contains(_appleTransferKeyword) ||
              raw.startsWith(StringConstants.videoTenBitPrefix)) {
            return raw;
          }
          return '${StringConstants.videoTenBitPrefix}$raw';
        }(),
    };
    return '$transferText${StringConstants.readoutSeparator}$shutterText';
  }

  bool get _hasNonDefaultPipeline =>
      recipe.typedTonemapMode != TonemapCurveMode.agxDefault ||
      recipe.typedColorSpace != OutputColorSpace.sRgb ||
      recipe.dirCouplerMode != DirCouplerMode.edgeOnly;

  String get _pipelineSummary {
    final parts = <String>[
      recipe.typedTonemapMode.code,
      if (recipe.typedColorSpace != OutputColorSpace.sRgb)
        S92UiPolishStrings.displayP3ShortSummary,
      if (recipe.dirCouplerMode != DirCouplerMode.edgeOnly)
        recipe.dirCouplerMode.shortLabel,
    ];
    return parts.join(S92UiPolishStrings.summaryJoiner);
  }

  bool get _hasCustomCalibration {
    final base = baselineRecipe;
    const eps = LayoutConstants.fineFloatComparisonEpsilon;
    final dpcBase =
        base?.dpcThreshold ?? S79GradingBounds.rawDefaultDpcThreshold;
    final gicBase =
        base?.gicThreshold ?? S79GradingBounds.rawDefaultGicThreshold;
    return (recipe.dpcThreshold - dpcBase).abs() > eps ||
        (recipe.gicThreshold - gicBase).abs() > eps ||
        (recipe.blackLevel - (base?.blackLevel ?? 0.0)).abs() > eps ||
        (recipe.lensShadingR - (base?.lensShadingR ?? 0.0)).abs() > eps ||
        (recipe.lensShadingG - (base?.lensShadingG ?? 0.0)).abs() > eps ||
        (recipe.lensShadingB - (base?.lensShadingB ?? 0.0)).abs() > eps;
  }

  bool get _hasActiveDiagnostics =>
      recipe.gamutWarningSpace != GamutWarningSpace.off ||
      recipe.channelIsolationMode != ChannelIsolationMode.off;

  String get _diagnosticsSummary {
    final parts = <String>[
      if (recipe.gamutWarningSpace != GamutWarningSpace.off)
        recipe.gamutWarningSpace.shortLabel,
      if (recipe.channelIsolationMode != ChannelIsolationMode.off)
        recipe.channelIsolationMode.shortLabel,
    ];
    return parts.join(S92UiPolishStrings.summaryJoiner);
  }

  static String _tonemapCurveSvgPath(TonemapCurveMode mode) => switch (mode) {
        TonemapCurveMode.agxDefault =>
          FilmicSpectralAndLutSvgPaths.curveAgxPath,
        TonemapCurveMode.acesFilmic =>
          FilmicSpectralAndLutSvgPaths.curveAcesPath,
        TonemapCurveMode.reinhardExtended =>
          FilmicSpectralAndLutSvgPaths.curveReinhardPath,
        TonemapCurveMode.sigmoid =>
          FilmicSpectralAndLutSvgPaths.curveSigmoidPath,
      };

  static String _tonemapDescription(TonemapCurveMode mode) => switch (mode) {
        TonemapCurveMode.agxDefault => S92UiPolishStrings.tonemapAgxDesc,
        TonemapCurveMode.acesFilmic => S92UiPolishStrings.tonemapAcesDesc,
        TonemapCurveMode.reinhardExtended =>
          S92UiPolishStrings.tonemapReinhardDesc,
        TonemapCurveMode.sigmoid => S92UiPolishStrings.tonemapSigmoidDesc,
      };

  static String _couplerSvgPath(DirCouplerMode mode) => switch (mode) {
        DirCouplerMode.edgeOnly => FilmicSpectralAndLutSvgPaths.dirEdgePath,
        DirCouplerMode.fullDensityNeutralPreserving =>
          FilmicSpectralAndLutSvgPaths.dirFullPath,
        DirCouplerMode.asymmetricHighExposure =>
          FilmicSpectralAndLutSvgPaths.dirHighlightPath,
        DirCouplerMode.positiveSlideComplement =>
          FilmicSpectralAndLutSvgPaths.dirSlidePath,
      };

  static String _couplerDescription(DirCouplerMode mode) => switch (mode) {
        DirCouplerMode.edgeOnly => S92UiPolishStrings.couplerEdgeDesc,
        DirCouplerMode.fullDensityNeutralPreserving =>
          S92UiPolishStrings.couplerFullDesc,
        DirCouplerMode.asymmetricHighExposure =>
          S92UiPolishStrings.couplerHighlightDesc,
        DirCouplerMode.positiveSlideComplement =>
          S92UiPolishStrings.couplerSlideDesc,
      };

  void _showTonemapGuide(BuildContext context) {
    unawaited(
      showFilmicConceptGuideSheet<TonemapCurveMode>(
        context: context,
        title: S92UiPolishStrings.tonemapGuideTitle,
        subtitle: S92UiPolishStrings.tonemapGuideSubtitle,
        activeValue: recipe.typedTonemapMode,
        previewSource: previewSource,
        fallbackPreviewScene: SyntheticScenePreset.goldenHourPortrait,
        items: <FilmicConceptGuideItem<TonemapCurveMode>>[
          for (final mode in TonemapCurveMode.values)
            FilmicConceptGuideItem<TonemapCurveMode>(
              value: mode,
              id: mode.code,
              title: mode.code,
              description: _tonemapDescription(mode),
              diagramSvgPath: _tonemapCurveSvgPath(mode),
              previewRecipe: recipe.copyWith(tonemapMode: mode.toRust()),
              isDefault: mode == TonemapCurveMode.agxDefault,
            ),
        ],
        onSelect: (mode) =>
            onUpdateRecipe(recipe.copyWith(tonemapMode: mode.toRust())),
      ),
    );
  }

  void _showCouplerGuide(BuildContext context) {
    final previewCouplerStrength =
        recipe.dirCouplerStrength >= _couplerGuideMinPreviewStrength
            ? recipe.dirCouplerStrength
            : _couplerGuideMinPreviewStrength;
    unawaited(
      showFilmicConceptGuideSheet<DirCouplerMode>(
        context: context,
        title: S92UiPolishStrings.couplerGuideTitle,
        subtitle: S92UiPolishStrings.couplerGuideSubtitle,
        activeValue: recipe.dirCouplerMode,
        previewSource: previewSource,
        fallbackPreviewScene: SyntheticScenePreset.colorCheckerStudio,
        items: <FilmicConceptGuideItem<DirCouplerMode>>[
          for (final mode in DirCouplerMode.values)
            FilmicConceptGuideItem<DirCouplerMode>(
              value: mode,
              id: mode.name,
              title: mode.shortLabel,
              description: _couplerDescription(mode),
              diagramSvgPath: _couplerSvgPath(mode),
              previewRecipe: recipe.copyWith(
                dirCouplerMode: mode,
                dirCouplerStrength: previewCouplerStrength,
              ),
              isDefault: mode == DirCouplerMode.edgeOnly,
              showAxes: false,
            ),
        ],
        onSelect: (mode) =>
            onUpdateRecipe(recipe.copyWith(dirCouplerMode: mode)),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final videoClip = editingVideoClip;
    final hlCfg = recipe.highlightReconstruct;
    final defaultHlCfg = baselineRecipe?.highlightReconstruct ??
        HighlightReconstructConfigCopyX.defaultConfig;
    final hlModified = hlCfg != defaultHlCfg;
    final calActive = _hasCustomCalibration;
    final diagActive = _hasActiveDiagnostics;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (videoClip != null) ...<Widget>[
          _VideoLogAndMotionRow(
            clip: videoClip,
            onStepMotionGrain: onStepVideoMotionGrain,
          ),
          _sectionDivider,
        ],
        _buildHeadroomDial(),
        _buildLocalToneDial(),
        ..._buildDetailSliders(),
        if (videoClip == null) ...<Widget>[
          _sectionDivider,
          Row(
            children: <Widget>[
              const Expanded(
                child: FilmLabSectionHeaderLabel(
                  title: FilmicFilmLabStrings.sensorNoiseReductionHeader,
                ),
              ),
              if (onAutoSolveDenoise != null)
                Padding(
                  padding: const EdgeInsets.only(right: LayoutConstants.space4),
                  child: Semantics(
                    button: true,
                    label: GradingToolsStrings.autoDenoiseTooltip,
                    child: Tooltip(
                      message: GradingToolsStrings.autoDenoiseTooltip,
                      excludeFromSemantics: true,
                      child: InkWell(
                        key: RawSensorPanel.autoDenoiseButtonKey,
                        canRequestFocus: false,
                        customBorder: const CircleBorder(),
                        onTap: onAutoSolveDenoise,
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
            ],
          ),
          ..._buildNoiseReductionSliders(),
        ],
        _sectionDivider,
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.sensorColorPipelineDisclosure,
          title: S92UiPolishStrings.sensorColorPipelineTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.colorPipelineCurvePath,
          summary: _pipelineSummary,
          hasNonDefaultValue: _hasNonDefaultPipeline,
          infoButton: FilmicConceptInfoButton(
            buttonKey: S92UiPolishKeys.tonemapGuideButton,
            topicLabel: StringConstants.rawTonemapLabel,
            onPressed: () => _showTonemapGuide(context),
          ),
          child: _buildColorPipelineSelectors(context),
        ),
        if (hasBayerRawInput) ...<Widget>[
          _sectionDivider,
          FilmicAdvancedDisclosure(
            headerKey: S92UiPolishKeys.sensorHighlightRecoveryDisclosure,
            title: S92UiPolishStrings.sensorHighlightRecoveryTitle,
            svgPathData: FilmicSpectralAndLutSvgPaths.highlightRecoverPath,
            summary: hlCfg.mode.shortLabel,
            hasNonDefaultValue: hlModified,
            initiallyExpanded: hlModified,
            child: RawHighlightReconstructSection(
              recipe: recipe,
              baselineRecipe: baselineRecipe,
              showHeader: false,
              onUpdateRecipe: onUpdateRecipe,
            ),
          ),
          _sectionDivider,
          FilmicAdvancedDisclosure(
            headerKey: S92UiPolishKeys.sensorCalibrationDisclosure,
            title: S92UiPolishStrings.sensorCalibrationTitle,
            svgPathData: FilmicSpectralAndLutSvgPaths.sensorGridPath,
            hasNonDefaultValue: calActive,
            initiallyExpanded: calActive,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                ..._buildSensorCalibrationSliders(),
                ..._buildLensShadingSliders(),
              ],
            ),
          ),
        ],
        _sectionDivider,
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.sensorDiagnosticsDisclosure,
          title: S92UiPolishStrings.sensorDiagnosticsTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.diagnosticsEyePath,
          summary: diagActive ? _diagnosticsSummary : null,
          hasNonDefaultValue: diagActive,
          initiallyExpanded: diagActive,
          child: _buildMonitoringOverlaySelectors(),
        ),
      ],
    );
  }

  static Widget _buildRawDialRow({
    required String label,
    required DialParameterIconKind iconKind,
    required double value,
    required double min,
    required double max,
    required String formatted,
    required ValueChanged<double> onChanged,
    String? semanticsLabel,
    String Function(double value)? formatValue,
    Key? dialKey,
    double? defaultValue,
    double? step,
    Color activeAccentColor = FilmicColors.brassDialAccent,
  }) {
    final origin = defaultValue ?? (min < 0.0 && max > 0.0 ? 0.0 : min);
    final isModified =
        (value - origin).abs() > LayoutConstants.fineFloatComparisonEpsilon;
    return FilmicDialRowPadding(
      child: TactileDialRow(
        dialKey: dialKey,
        label: label,
        iconKind: iconKind,
        semanticsLabel: semanticsLabel,
        value: value,
        min: min,
        max: max,
        defaultValue: defaultValue,
        step: step,
        formatted: formatted,
        formatValue: formatValue,
        accentColor:
            isModified ? activeAccentColor : FilmicColors.silverHalidePrimary,
        onChanged: onChanged,
      ),
    );
  }

  static String _formatUnitPercent(double value) =>
      '${(value * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}';

  static String _formatHeadroomStops(double val) {
    final clamped = val.clamp(
      AppConstants.minFilmicHdrHeadroomStops,
      AppConstants.maxFilmicHdrHeadroomStops,
    );
    final sign = clamped > _headroomPositiveEpsilon
        ? FilmicFilmLabStrings.headroomPositivePrefix
        : '';
    return '$sign${clamped.toStringAsFixed(1)}${FilmicFilmLabStrings.headroomEvUnitSuffix}';
  }

  Widget _buildHeadroomDial() {
    final stops = recipe.hdrHeadroom.clamp(
      AppConstants.minFilmicHdrHeadroomStops,
      AppConstants.maxFilmicHdrHeadroomStops,
    );
    final defaultStops =
        (baselineRecipe?.hdrHeadroom ?? AppConstants.minFilmicHdrHeadroomStops)
            .clamp(
      AppConstants.minFilmicHdrHeadroomStops,
      AppConstants.maxFilmicHdrHeadroomStops,
    );
    return _buildRawDialRow(
      dialKey: FilmicFilmLabKeys.opticDialHdrHeadroom,
      label: FilmicFilmLabStrings.opticsHighlightHeadroomDialLabel,
      iconKind: DialParameterIconKind.headroom,
      value: stops,
      min: AppConstants.minFilmicHdrHeadroomStops,
      max: AppConstants.maxFilmicHdrHeadroomStops,
      step: AppConstants.filmicHdrHeadroomStepStops,
      defaultValue: defaultStops,
      formatted: _formatHeadroomStops(stops),
      formatValue: _formatHeadroomStops,
      onChanged: (val) => onUpdateRecipe(recipe.withHdrHeadroom(val)),
    );
  }

  Widget _buildLocalToneDial() {
    return _buildRawDialRow(
      label: FilmicFilmLabStrings.rawLocalToneLabel,
      iconKind: DialParameterIconKind.localTone,
      value: recipe.localTonemapStrength,
      min: 0.0,
      max: 1.0,
      defaultValue: baselineRecipe?.localTonemapStrength ?? 0.0,
      step: _coarseUnitSliderStep,
      formatted: _formatUnitPercent(recipe.localTonemapStrength),
      formatValue: _formatUnitPercent,
      onChanged: (val) =>
          onUpdateRecipe(recipe.copyWith(localTonemapStrength: val)),
    );
  }

  List<Widget> _buildDetailSliders() {
    final base = baselineRecipe;
    return <Widget>[
      if (hasBayerRawInput)
        _buildRawDialRow(
          dialKey: FilmicFilmLabKeys.rawDialCaptureDetail,
          label: StringConstants.rawCaptureDetailLabel,
          iconKind: DialParameterIconKind.captureDetail,
          value: recipe.captureSharpening,
          min: 0.0,
          max: 1.0,
          defaultValue: base?.captureSharpening ?? 0.0,
          step: _unitSliderStep,
          formatted: _formatUnitPercent(recipe.captureSharpening),
          formatValue: _formatUnitPercent,
          onChanged: (val) => onUpdateRecipe(recipe.withCaptureSharpening(val)),
        ),
      _buildRawDialRow(
        dialKey: FilmicFilmLabKeys.chemistryDialEdgeAcutance,
        label: StringConstants.chemistryEdgeAcutanceLabel,
        iconKind: DialParameterIconKind.edgeAcutance,
        value: recipe.dirCouplerStrength,
        min: 0.0,
        max: 1.0,
        defaultValue: base?.dirCouplerStrength ?? 0.0,
        step: _unitSliderStep,
        formatted: _formatUnitPercent(recipe.dirCouplerStrength),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.withDirCouplerStrength(val)),
      ),
      _buildRawDialRow(
        dialKey: FilmicFilmLabKeys.opticDialSharpening,
        label: FilmicFilmLabStrings.opticsSharpeningLabel,
        iconKind: DialParameterIconKind.sharpening,
        value: recipe.sharpening,
        min: 0.0,
        max: _maxSharpening,
        defaultValue: base?.sharpening ?? 0.0,
        step: _coarseUnitSliderStep,
        formatted: _formatUnitPercent(recipe.sharpening),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(sharpening: val)),
      ),
    ];
  }

  List<Widget> _buildNoiseReductionSliders() {
    final base = baselineRecipe;
    return <Widget>[
      _buildRawDialRow(
        dialKey: FilmicFilmLabKeys.opticDialLumaNr,
        label: lumaDenoiseLabel,
        semanticsLabel: lumaDenoiseSemanticsLabel,
        iconKind: DialParameterIconKind.denoiseWavelet,
        value: recipe.denoiseLuma,
        min: 0.0,
        max: 1.0,
        defaultValue: base?.denoiseLuma ?? 0.0,
        step: _unitSliderStep,
        formatted: _formatUnitPercent(recipe.denoiseLuma),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(denoiseLuma: val)),
      ),
      _buildRawDialRow(
        dialKey: FilmicFilmLabKeys.opticDialChromaNr,
        label: chromaDenoiseLabel,
        semanticsLabel: chromaDenoiseSemanticsLabel,
        iconKind: DialParameterIconKind.chromaDenoise,
        value: recipe.denoiseChroma,
        min: 0.0,
        max: 1.0,
        defaultValue: base?.denoiseChroma ?? 0.0,
        step: _unitSliderStep,
        formatted: _formatUnitPercent(recipe.denoiseChroma),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(denoiseChroma: val)),
      ),
    ];
  }

  List<Widget> _buildLensShadingSliders() {
    final base = baselineRecipe;
    final channels = <(String, double, double, Color, ValueChanged<double>)>[
      (
        FilmicFilmLabStrings.rawShadingRLabel,
        recipe.lensShadingR,
        base?.lensShadingR ?? 0.0,
        FilmicColors.scopeRedChannel,
        (val) => onUpdateRecipe(recipe.copyWith(lensShadingR: val)),
      ),
      (
        FilmicFilmLabStrings.rawShadingGLabel,
        recipe.lensShadingG,
        base?.lensShadingG ?? 0.0,
        FilmicColors.scopeGreenChannel,
        (val) => onUpdateRecipe(recipe.copyWith(lensShadingG: val)),
      ),
      (
        FilmicFilmLabStrings.rawShadingBLabel,
        recipe.lensShadingB,
        base?.lensShadingB ?? 0.0,
        FilmicColors.scopeBlueChannel,
        (val) => onUpdateRecipe(recipe.copyWith(lensShadingB: val)),
      ),
    ];
    return <Widget>[
      for (final (label, value, defaultVal, color, onChanged) in channels)
        _buildRawDialRow(
          label: label,
          iconKind: DialParameterIconKind.lensShading,
          value: value,
          min: 0.0,
          max: 1.0,
          defaultValue: defaultVal,
          step: _unitSliderStep,
          formatted: _formatUnitPercent(value),
          formatValue: _formatUnitPercent,
          activeAccentColor: color,
          onChanged: onChanged,
        ),
    ];
  }

  Widget _buildColorPipelineSelectors(BuildContext context) {
    final activeTonemap = recipe.typedTonemapMode;
    final activeSpace = recipe.typedColorSpace;

    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _SegmentedOptionRow(
            label: StringConstants.rawTonemapLabel,
            children: <Widget>[
              for (final mode in TonemapCurveMode.values)
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.rawTonemap(mode.code),
                  title: mode.code,
                  isSelected: mode == activeTonemap,
                  leadingIcon: FilmicHairlineSvgGlyph(
                    svgPathData: _tonemapCurveSvgPath(mode),
                    size: LayoutConstants.space12,
                    color: mode == activeTonemap
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
                  ),
                  onTap: () => onUpdateRecipe(
                    recipe.copyWith(tonemapMode: mode.toRust()),
                  ),
                ),
            ],
          ),
          _SegmentedOptionRow(
            label: StringConstants.rawGamutLabel,
            children: <Widget>[
              for (final space in OutputColorSpace.values)
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.rawGamut(space.code),
                  title: space.code,
                  isSelected: space == activeSpace,
                  onTap: () => onUpdateRecipe(
                    recipe.copyWith(colorSpace: space.toRust()),
                  ),
                ),
            ],
          ),
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  S92UiPolishStrings.colorCouplingLabel,
                  maxLines: 1,
                  softWrap: false,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle,
                ),
              ),
              FilmicConceptInfoButton(
                buttonKey: S92UiPolishKeys.couplerGuideButton,
                topicLabel: S92UiPolishStrings.colorCouplingLabel,
                onPressed: () => _showCouplerGuide(context),
              ),
            ],
          ),
          HorizontalEdgeFadeMask(
            stops: LayoutConstants.horizontalEdgeFadeShaderStops,
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              physics: const BouncingScrollPhysics(),
              padding: const EdgeInsets.only(right: LayoutConstants.space12),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  for (final (idx, mode)
                      in DirCouplerMode.values.indexed) ...<Widget>[
                    if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                    GrainAndOpticsOptionPill(
                      pillKey: S79GradingKeys.dirCouplerModePill(mode.name),
                      title: mode.shortLabel,
                      isSelected: recipe.dirCouplerMode == mode,
                      useMicroTextStyle: true,
                      leadingIcon: FilmicHairlineSvgGlyph(
                        svgPathData: _couplerSvgPath(mode),
                        size: LayoutConstants.space12,
                        color: recipe.dirCouplerMode == mode
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.seleniumSecondary,
                      ),
                      onTap: () => onUpdateRecipe(
                        recipe.copyWith(dirCouplerMode: mode),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  List<Widget> _buildSensorCalibrationSliders() {
    final base = baselineRecipe;
    return <Widget>[
      _buildRawDialRow(
        dialKey: S79GradingKeys.rawDialDpcThreshold,
        label: S79GradingStrings.rawHotPixelsLabel,
        iconKind: DialParameterIconKind.thresholdGate,
        value: recipe.dpcThreshold.clamp(0.0, 1.0),
        min: 0.0,
        max: 1.0,
        defaultValue:
            base?.dpcThreshold ?? S79GradingBounds.rawDefaultDpcThreshold,
        step: _unitSliderStep,
        formatted: _formatUnitPercent(recipe.dpcThreshold),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(dpcThreshold: val)),
      ),
      _buildRawDialRow(
        dialKey: S79GradingKeys.rawDialGicThreshold,
        label: S79GradingStrings.rawGreenBalanceLabel,
        iconKind: DialParameterIconKind.denoiseWavelet,
        value: recipe.gicThreshold.clamp(0.0, 1.0),
        min: 0.0,
        max: 1.0,
        defaultValue:
            base?.gicThreshold ?? S79GradingBounds.rawDefaultGicThreshold,
        step: _unitSliderStep,
        formatted: _formatUnitPercent(recipe.gicThreshold),
        formatValue: _formatUnitPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(gicThreshold: val)),
      ),
      _buildRawDialRow(
        dialKey: S79GradingKeys.rawDialBlackLevel,
        label: S79GradingStrings.rawBlackLevelLabel,
        iconKind: DialParameterIconKind.shadow,
        value: recipe.blackLevel.clamp(
          S79GradingBounds.rawMinBlackLevel,
          S79GradingBounds.rawMaxBlackLevel,
        ),
        min: S79GradingBounds.rawMinBlackLevel,
        max: S79GradingBounds.rawMaxBlackLevel,
        defaultValue: base?.blackLevel ?? 0.0,
        step: _unitSliderStep,
        formatted: DialReadoutFormat.signedPercent(recipe.blackLevel),
        formatValue: DialReadoutFormat.signedPercent,
        onChanged: (val) => onUpdateRecipe(recipe.copyWith(blackLevel: val)),
      ),
    ];
  }

  Widget _buildMonitoringOverlaySelectors() {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _SegmentedOptionRow(
            label: S79GradingStrings.gamutCheckLabel,
            children: <Widget>[
              for (final space in GamutWarningSpace.values)
                GrainAndOpticsOptionPill(
                  pillKey: S79GradingKeys.gamutWarningSpacePill(space.name),
                  title: space.shortLabel,
                  isSelected: recipe.gamutWarningSpace == space,
                  isOffOption: space == GamutWarningSpace.off,
                  onTap: () => onUpdateRecipe(
                    recipe.copyWith(gamutWarningSpace: space),
                  ),
                ),
            ],
          ),
          _SegmentedOptionRow(
            label: S79GradingStrings.channelViewLabel,
            children: <Widget>[
              for (final mode in ChannelIsolationMode.values)
                GrainAndOpticsOptionPill(
                  pillKey: S79GradingKeys.channelIsolationPill(mode.name),
                  title: mode.shortLabel,
                  isSelected: recipe.channelIsolationMode == mode,
                  isOffOption: mode == ChannelIsolationMode.off,
                  onTap: () => onUpdateRecipe(
                    recipe.copyWith(channelIsolationMode: mode),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class _SegmentedOptionRow extends StatelessWidget {
  const _SegmentedOptionRow({
    required this.label,
    required this.children,
  });

  final String label;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Row(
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
                children: <Widget>[
                  for (var i = 0; i < children.length; i++) ...<Widget>[
                    if (i > 0) const SizedBox(width: LayoutConstants.space6),
                    children[i],
                  ],
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _VideoLogAndMotionRow extends StatelessWidget {
  const _VideoLogAndMotionRow({
    required this.clip,
    required this.onStepMotionGrain,
  });

  static const double _motionGrainIconSize = LayoutConstants.inlineIconSize;

  final VideoRollItem clip;
  final VoidCallback? onStepMotionGrain;

  @override
  Widget build(BuildContext context) {
    final readout = RawSensorPanel.formatVideoTransferAndShutterReadout(clip);
    return Padding(
      key: FilmicFilmLabKeys.videoLogAndMotionHeader,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerLeft,
              child: Text(
                readout,
                key: FilmicFilmLabKeys.videoLogShutterReadout,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w600,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Semantics(
            button: true,
            enabled: onStepMotionGrain != null,
            label: FilmicFilmLabStrings.videoMotionGrainTooltip,
            child: Tooltip(
              message: FilmicFilmLabStrings.videoMotionGrainTooltip,
              excludeFromSemantics: true,
              child: InkWell(
                key: FilmicFilmLabKeys.videoStepMotionGrainButton,
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: onStepMotionGrain,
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
                        horizontal: LayoutConstants.space8,
                        vertical: LayoutConstants.space4,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          const MotionGrainStepVectorIcon(
                            size: _motionGrainIconSize,
                            color: FilmicColors.seleniumSecondary,
                          ),
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            FilmicFilmLabStrings.videoMotionGrainLabel,
                            maxLines: 1,
                            softWrap: false,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: FilmicColors.seleniumSecondary,
                              fontWeight: FontWeight.w500,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
