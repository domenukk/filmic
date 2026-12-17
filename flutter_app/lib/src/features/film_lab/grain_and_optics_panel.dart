import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';
import 'grain_and_optics_subsections.dart';
import 'local_laplacian_section.dart';
import 'optical_mist_and_grad_nd_section.dart';
import 'optics_perspective_and_format_widgets.dart';
import 'spot_heal_retouch_section.dart';

export 'grain_and_optics_subsections.dart';
export 'local_laplacian_section.dart';
export 'optical_mist_and_grad_nd_section.dart';
export 'optics_perspective_and_format_widgets.dart';

const double _unitSliderStep = 0.02;
const double _coarseSliderStep = 0.05;
const double _fineAberrationStep = 0.005;
const double _defaultGrainAmount = 0.0;
const double _defaultGrainRoughness = 1.0;
const double _maxGrainRoughness = 2.0;
const double _defaultVignetteAmount = 0.0;
const double _defaultVignetteShape = 0.5;
const double _minClarity = -1.0;
const double _maxClarity = 1.0;
const double _minLensDistortion = -0.5;
const double _maxLensDistortion = 0.5;

Color _modifiedOpticsAccent(double value, double defaultValue) =>
    (value - defaultValue).abs() > LayoutConstants.fineFloatComparisonEpsilon
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;

/// Compact film format gauge, grain, halation, atmosphere, lens corrections,
/// anamorphic lens flare, framing, and photo/video perspective controls.
class GrainAndOpticsPanel extends StatelessWidget {
  const GrainAndOpticsPanel({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.isEditingPhoto,
    this.isEditingMedia,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.onChangedCropFactor,
    this.onResetFramingToFullSensor,
    this.photoFrameConfig,
    this.onSelectPhotoFramePreset,
    this.onTogglePhotoFrameFilmSim,
    this.onTogglePhotoFrameExif,
    this.onTogglePhotoFrameCaption,
    this.photoBytesForAnalysis,
    this.analysisBytesAlreadyGraded = false,
    this.onAutoSolveLevel,
    this.onAutoSolveDust,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  /// Whether Film Lab is currently grading a selected still photo from the roll.
  /// Controls photo-only crop zoom, spot retouch, and photo border settings.
  final bool? isEditingPhoto;

  /// Whether Film Lab is grading a captured roll item (still photo or video clip).
  /// Enables horizon straighten and vertical/horizontal tilt while keeping live
  /// camera viewfinder uncluttered (`false`).
  final bool? isEditingMedia;
  final double cropFactor;
  final ValueChanged<double>? onChangedCropFactor;
  final VoidCallback? onResetFramingToFullSensor;
  final PhotoFrameConfig? photoFrameConfig;
  final ValueChanged<PhotoFramePreset>? onSelectPhotoFramePreset;
  final ValueChanged<bool>? onTogglePhotoFrameFilmSim;
  final ValueChanged<bool>? onTogglePhotoFrameExif;
  final ValueChanged<bool>? onTogglePhotoFrameCaption;
  final Uint8List? photoBytesForAnalysis;
  final bool analysisBytesAlreadyGraded;
  final Layer1AutoLevelSolver? onAutoSolveLevel;
  final Layer1AutoDustSolver? onAutoSolveDust;

  bool get _showsPhotoGeometry =>
      isEditingPhoto ?? (onChangedCropFactor != null);

  bool get _showsPerspectiveControls => isEditingMedia ?? _showsPhotoGeometry;

  bool get _hasActiveFlare {
    const eps = LayoutConstants.fineFloatComparisonEpsilon;
    return recipe.flareAnamorphicStreak.abs() > eps ||
        recipe.flareGhostIntensity.abs() > eps ||
        recipe.spectralDispersionAmount.abs() > eps;
  }

  @override
  Widget build(BuildContext context) {
    final showPhotoGeometry = _showsPhotoGeometry;
    final showPerspectiveControls = _showsPerspectiveControls;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: FilmicFilmLabStrings.opticsFilmAndGrainHeader,
        ),
        FilmFormatGaugeSelectorRow(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        _FilmAndGrainDials(
          recipe: recipe,
          baselineRecipe: baselineRecipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        const SizedBox(height: LayoutConstants.space8),
        _AtmosphereAndLensDials(
          recipe: recipe,
          baselineRecipe: baselineRecipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        if (isEditingPhoto != false || recipe.spotHeals.isNotEmpty) ...<Widget>[
          const SizedBox(height: LayoutConstants.space8),
          SpotHealRetouchSection(
            recipe: recipe,
            onUpdateRecipe: onUpdateRecipe,
            photoBytes: photoBytesForAnalysis,
            onAutoSolveDust: onAutoSolveDust,
          ),
        ],
        const SizedBox(height: LayoutConstants.space4),
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.opticsFlareDisclosure,
          title: S92UiPolishStrings.opticsFlareTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.darkroomSparkPath,
          hasNonDefaultValue: _hasActiveFlare,
          initiallyExpanded: _hasActiveFlare,
          child: FlareAndDiffractionSubSection(
            recipe: recipe,
            baselineRecipe: baselineRecipe,
            showHeader: false,
            onUpdateRecipe: onUpdateRecipe,
          ),
        ),
        const SizedBox(height: LayoutConstants.space8),
        AnamorphicAndFramingSubSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
          isEditingPhoto: showPhotoGeometry,
          cropFactor: cropFactor,
          onChangedCropFactor: onChangedCropFactor,
          onResetFramingToFullSensor: onResetFramingToFullSensor,
          photoFrameConfig: photoFrameConfig,
          onSelectPhotoFramePreset: onSelectPhotoFramePreset,
          onTogglePhotoFrameFilmSim: onTogglePhotoFrameFilmSim,
          onTogglePhotoFrameExif: onTogglePhotoFrameExif,
          onTogglePhotoFrameCaption: onTogglePhotoFrameCaption,
        ),
        if (showPerspectiveControls) ...<Widget>[
          const SizedBox(height: LayoutConstants.space8),
          HorizonAndKeystoneSubSection(
            recipe: recipe,
            onUpdateRecipe: onUpdateRecipe,
            photoBytes: photoBytesForAnalysis,
            photoBytesAlreadyGraded: analysisBytesAlreadyGraded,
            onAutoSolveLevel: onAutoSolveLevel,
          ),
        ],
        const SizedBox(height: LayoutConstants.space8),
        OpticalMistSubSection(
          recipe: recipe,
          baselineRecipe: baselineRecipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        const SizedBox(height: LayoutConstants.space8),
        GraduatedNdSubSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
        const SizedBox(height: LayoutConstants.space8),
        LocalLaplacianSection(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
      ],
    );
  }
}

class _FilmAndGrainDials extends StatelessWidget {
  const _FilmAndGrainDials({
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static bool _showHalationDetailControls(FilmRecipe recipe) {
    const eps = LayoutConstants.fineFloatComparisonEpsilon;
    return recipe.halationAmount > eps ||
        recipe.halationEnergyConserving != HalationResponseMode.additive ||
        recipe.halationBounces != S79GradingBounds.defaultHalationBounces ||
        recipe.halationHighlightBoost > eps;
  }

  @override
  Widget build(BuildContext context) {
    final base = baselineRecipe;
    final defaultGrain = base?.grainAmount ?? _defaultGrainAmount;
    final defaultRoughness = base?.grainRoughness ?? _defaultGrainRoughness;
    final defaultHalation = base?.halationAmount ?? 0.0;
    final defaultLightLeak = base?.lightLeakIntensity ?? 0.0;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialGrainAmount,
            label: FilmicFilmLabStrings.opticsGrainStrengthLabel,
            iconKind: DialParameterIconKind.grain,
            value: recipe.grainAmount,
            min: 0.0,
            max: 1.0,
            step: _unitSliderStep,
            defaultValue: defaultGrain,
            accentColor:
                _modifiedOpticsAccent(recipe.grainAmount, defaultGrain),
            formatted: DialReadoutFormat.percent(recipe.grainAmount),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(grainAmount: val)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialGrainRoughness,
            label: FilmicFilmLabStrings.opticsGrainSizeLabel,
            iconKind: DialParameterIconKind.grainSize,
            value: recipe.grainRoughness,
            min: 0.0,
            max: _maxGrainRoughness,
            step: _coarseSliderStep,
            defaultValue: defaultRoughness,
            accentColor: _modifiedOpticsAccent(
              recipe.grainRoughness,
              defaultRoughness,
            ),
            formatted: DialReadoutFormat.multiplier(recipe.grainRoughness),
            formatValue: DialReadoutFormat.multiplier,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(grainRoughness: val)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialHalation,
            label: FilmicFilmLabStrings.opticsHalationLabel,
            iconKind: DialParameterIconKind.halation,
            value: recipe.halationAmount,
            min: 0.0,
            max: 1.0,
            step: _unitSliderStep,
            defaultValue: defaultHalation,
            accentColor: _modifiedOpticsAccent(
              recipe.halationAmount,
              defaultHalation,
            ),
            formatted: DialReadoutFormat.percent(recipe.halationAmount),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(halationAmount: val)),
          ),
        ),
        if (_showHalationDetailControls(recipe))
          HalationMultiBounceControls(
            recipe: recipe,
            onUpdateRecipe: onUpdateRecipe,
          ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            label: FilmicFilmLabStrings.opticsLightLeakLabel,
            iconKind: DialParameterIconKind.lightLeak,
            value: recipe.lightLeakIntensity,
            min: 0.0,
            max: 1.0,
            step: _unitSliderStep,
            defaultValue: defaultLightLeak,
            accentColor: _modifiedOpticsAccent(
              recipe.lightLeakIntensity,
              defaultLightLeak,
            ),
            formatted: DialReadoutFormat.percent(recipe.lightLeakIntensity),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(lightLeakIntensity: val)),
          ),
        ),
      ],
    );
  }
}

class _AtmosphereAndLensDials extends StatelessWidget {
  const _AtmosphereAndLensDials({
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const SizedBox(height: LayoutConstants.space6),
        const FilmLabSectionHeaderLabel(
          title: FilmicFilmLabStrings.opticsAtmosphereHeader,
        ),
        ..._buildAtmosphereDials(),
        const SizedBox(height: LayoutConstants.space6),
        _buildLensCorrectionRow(),
        FilmicAdvancedDisclosure(
          headerKey: S92UiPolishKeys.opticsLensGeometryDisclosure,
          title: S92UiPolishStrings.opticsLensGeometryTitle,
          svgPathData: FilmicSpectralAndLutSvgPaths.lensGeometryPrismPath,
          hasNonDefaultValue: _hasCustomLensGeometry,
          initiallyExpanded: _hasCustomLensGeometry,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              ..._buildOpticalCorrectionDials(),
              ..._buildGeometricOptics(),
            ],
          ),
        ),
      ],
    );
  }

  bool get _hasCustomLensGeometry {
    final base = baselineRecipe;
    const eps = LayoutConstants.fineFloatComparisonEpsilon;
    return (recipe.defringeAmount - (base?.defringeAmount ?? 0.0)).abs() >
            eps ||
        (recipe.moireSuppression - (base?.moireSuppression ?? 0.0)).abs() >
            eps ||
        (recipe.chromaticAberrationAmount -
                    (base?.chromaticAberrationAmount ?? 0.0))
                .abs() >
            eps ||
        (recipe.lensDistortionAmount - (base?.lensDistortionAmount ?? 0.0))
                .abs() >
            eps ||
        (recipe.lensDistortionK2 - (base?.lensDistortionK2 ?? 0.0)).abs() > eps;
  }

  List<Widget> _buildAtmosphereDials() {
    final base = baselineRecipe;
    final defaultClarity = base?.clarity ?? 0.0;
    final defaultDiffusion = base?.diffusionAmount ?? 0.0;
    final defaultDehaze = base?.dehazeAmount ?? 0.0;
    final defaultVignette = base?.vignetteAmount ?? _defaultVignetteAmount;
    final defaultVignetteMidpoint =
        base?.vignetteMidpoint ?? _defaultVignetteShape;
    final defaultVignetteFeather =
        base?.vignetteFeather ?? _defaultVignetteShape;
    const eps = LayoutConstants.fineFloatComparisonEpsilon;
    final showVignetteShapeDials = recipe.vignetteAmount > eps ||
        (recipe.vignetteMidpoint - _defaultVignetteShape).abs() > eps ||
        (recipe.vignetteFeather - _defaultVignetteShape).abs() > eps;
    return <Widget>[
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialClarity,
          label: FilmicFilmLabStrings.opticsClarityLabel,
          iconKind: DialParameterIconKind.clarity,
          value: recipe.clarity,
          min: _minClarity,
          max: _maxClarity,
          step: _coarseSliderStep,
          defaultValue: defaultClarity,
          accentColor: _modifiedOpticsAccent(recipe.clarity, defaultClarity),
          formatted: DialReadoutFormat.signedPercent(recipe.clarity),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.copyWith(clarity: val)),
        ),
      ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialDiffusion,
          label: FilmicFilmLabStrings.opticsDiffusionLabel,
          iconKind: DialParameterIconKind.atmosphere,
          value: recipe.diffusionAmount,
          min: 0.0,
          max: 1.0,
          step: _unitSliderStep,
          defaultValue: defaultDiffusion,
          accentColor: _modifiedOpticsAccent(
            recipe.diffusionAmount,
            defaultDiffusion,
          ),
          formatted: DialReadoutFormat.percent(recipe.diffusionAmount),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) => onUpdateRecipe(recipe.withDiffusionAmount(val)),
        ),
      ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialDehaze,
          label: FilmicFilmLabStrings.opticsDehazeLabel,
          iconKind: DialParameterIconKind.dehaze,
          value: recipe.dehazeAmount,
          min: AppConstants.minDehazeAmount,
          max: AppConstants.maxDehazeAmount,
          step: _coarseSliderStep,
          defaultValue: defaultDehaze,
          accentColor:
              _modifiedOpticsAccent(recipe.dehazeAmount, defaultDehaze),
          formatted: DialReadoutFormat.signedPercent(recipe.dehazeAmount),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) => onUpdateRecipe(recipe.withDehazeAmount(val)),
        ),
      ),
      if (recipe.dehazeAmount.abs() >
              LayoutConstants.fineFloatComparisonEpsilon ||
          recipe.dehazeMode != DehazeMode.localContrast)
        DehazeModeSelectorRow(
          recipe: recipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialVignette,
          label: FilmicFilmLabStrings.opticsVignetteLabel,
          iconKind: DialParameterIconKind.vignette,
          value: recipe.vignetteAmount,
          min: 0.0,
          max: 1.0,
          step: _unitSliderStep,
          defaultValue: defaultVignette,
          accentColor: _modifiedOpticsAccent(
            recipe.vignetteAmount,
            defaultVignette,
          ),
          formatted: DialReadoutFormat.percent(recipe.vignetteAmount),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(vignetteAmount: val)),
        ),
      ),
      if (showVignetteShapeDials) ...<Widget>[
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicQrAndExposureKeys.opticDialVignetteMidpoint,
            label: FilmicQrAndExposureStrings.opticsVignetteMidpointLabel,
            iconKind: DialParameterIconKind.vignette,
            value: recipe.vignetteMidpoint,
            min: 0.0,
            max: 1.0,
            step: _coarseSliderStep,
            defaultValue: defaultVignetteMidpoint,
            accentColor: _modifiedOpticsAccent(
              recipe.vignetteMidpoint,
              defaultVignetteMidpoint,
            ),
            formatted: DialReadoutFormat.percent(recipe.vignetteMidpoint),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(vignetteMidpoint: val)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicQrAndExposureKeys.opticDialVignetteFeather,
            label: FilmicQrAndExposureStrings.opticsVignetteFeatherLabel,
            iconKind: DialParameterIconKind.vignette,
            value: recipe.vignetteFeather,
            min: 0.0,
            max: 1.0,
            step: _coarseSliderStep,
            defaultValue: defaultVignetteFeather,
            accentColor: _modifiedOpticsAccent(
              recipe.vignetteFeather,
              defaultVignetteFeather,
            ),
            formatted: DialReadoutFormat.percent(recipe.vignetteFeather),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(vignetteFeather: val)),
          ),
        ),
      ],
    ];
  }

  Widget _buildLensCorrectionRow() {
    final isAuto = recipe.lensCorrection == LensCorrectionMode.auto;
    return FilmicInlineCheckToggleRow(
      toggleKey:
          FilmicFilmLabKeys.lensCorrectionPill(LensCorrectionMode.auto.name),
      label: S92UiPolishStrings.opticsLensFixTitle,
      svgPathData: FilmicSpectralAndLutSvgPaths.lensFixGridPath,
      isChecked: isAuto,
      onChanged: (enabled) => onUpdateRecipe(
        recipe.withLensCorrection(
          enabled ? LensCorrectionMode.auto : LensCorrectionMode.off,
        ),
      ),
    );
  }

  List<Widget> _buildOpticalCorrectionDials() {
    final base = baselineRecipe;
    final defaultDefringe = base?.defringeAmount ?? 0.0;
    final defaultMoire = base?.moireSuppression ?? 0.0;
    return <Widget>[
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialDefringe,
          label: FilmicFilmLabStrings.opticsDefringeLabel,
          iconKind: DialParameterIconKind.lensPrism,
          value: recipe.defringeAmount,
          min: 0.0,
          max: 1.0,
          step: _unitSliderStep,
          defaultValue: defaultDefringe,
          accentColor: _modifiedOpticsAccent(
            recipe.defringeAmount,
            defaultDefringe,
          ),
          formatted: DialReadoutFormat.percent(recipe.defringeAmount),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) => onUpdateRecipe(recipe.withDefringeAmount(val)),
        ),
      ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialMoire,
          label: FilmicFilmLabStrings.opticsMoireLabel,
          iconKind: DialParameterIconKind.moire,
          value: recipe.moireSuppression,
          min: 0.0,
          max: 1.0,
          step: _unitSliderStep,
          defaultValue: defaultMoire,
          accentColor: _modifiedOpticsAccent(
            recipe.moireSuppression,
            defaultMoire,
          ),
          formatted: DialReadoutFormat.percent(recipe.moireSuppression),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) => onUpdateRecipe(recipe.withMoireSuppression(val)),
        ),
      ),
    ];
  }

  static String _formatAberrationPercent(double value) =>
      DialReadoutFormat.percent(value / LayoutConstants.opticsAberrationMax);

  List<Widget> _buildGeometricOptics() {
    final base = baselineRecipe;
    final defaultCa = base?.chromaticAberrationAmount ?? 0.0;
    final defaultK1 = base?.lensDistortionAmount ?? 0.0;
    final defaultK2 = base?.lensDistortionK2 ?? 0.0;
    return <Widget>[
      FilmicDialRowPadding(
        child: TactileDialRow(
          label: FilmicFilmLabStrings.opticsAberrationLabel,
          iconKind: DialParameterIconKind.chromaticAberration,
          value: recipe.chromaticAberrationAmount,
          min: 0.0,
          max: LayoutConstants.opticsAberrationMax,
          step: _fineAberrationStep,
          defaultValue: defaultCa,
          accentColor: _modifiedOpticsAccent(
            recipe.chromaticAberrationAmount,
            defaultCa,
          ),
          formatted: _formatAberrationPercent(recipe.chromaticAberrationAmount),
          formatValue: _formatAberrationPercent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(chromaticAberrationAmount: val)),
        ),
      ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialDistortionK1,
          label: FilmicFilmLabStrings.opticsDistortionLabel,
          iconKind: DialParameterIconKind.lensDistortion,
          value: recipe.lensDistortionAmount,
          min: _minLensDistortion,
          max: _maxLensDistortion,
          step: _unitSliderStep,
          defaultValue: defaultK1,
          accentColor: _modifiedOpticsAccent(
            recipe.lensDistortionAmount,
            defaultK1,
          ),
          formatted:
              DialReadoutFormat.signedPercent(recipe.lensDistortionAmount),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(lensDistortionAmount: val)),
        ),
      ),
      FilmicDialRowPadding(
        child: TactileDialRow(
          dialKey: FilmicFilmLabKeys.opticDialDistortionK2,
          label: FilmicFilmLabStrings.opticsEdgeDistortionLabel,
          iconKind: DialParameterIconKind.edgeDistortion,
          value: recipe.lensDistortionK2,
          min: _minLensDistortion,
          max: _maxLensDistortion,
          step: _unitSliderStep,
          defaultValue: defaultK2,
          accentColor:
              _modifiedOpticsAccent(recipe.lensDistortionK2, defaultK2),
          formatted: DialReadoutFormat.signedPercent(recipe.lensDistortionK2),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(lensDistortionK2: val)),
        ),
      ),
    ];
  }
}
