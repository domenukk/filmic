import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

const double _unitSliderStep = 0.02;
const double _coarseSliderStep = 0.05;
const double _apertureIrisIconSize = 12.0;
const double _aspectPillIconSize = 12.0;
const int _minPolygonalApertureBlades = 3;
const double _restingFlareSwatchAlpha = 0.72;
const double _maxInfraredIntensity = 1.0;
const double _defaultInfraredIntensity = 1.0;

/// Anamorphic flare streak tint, aperture diffraction blade count, and dispersion controls.
class FlareAndDiffractionSubSection extends StatelessWidget {
  const FlareAndDiffractionSubSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
    this.showHeader = true,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool showHeader;

  Widget _buildFlareTintRow(FlareAnamorphicTint currentTint) {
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
              FilmicFilmLabStrings.opticsStreakTintLabel,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          Expanded(
            child: Row(
              children: <Widget>[
                for (final tint in FlareAnamorphicTint.values)
                  Expanded(
                    child: _FlareStreakSwatchButton(
                      buttonKey: FilmicFilmLabKeys.flareTint(tint.name),
                      semanticsLabel: tint.label,
                      tintColor: tint.tintColor,
                      isSelected: tint == currentTint,
                      onTap: () => onUpdateRecipe(
                        recipe.copyWith(flareStreakTint: tint.toRust()),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildApertureBladesRow(ApertureBladeCount currentBlades) {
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
              FilmicFilmLabStrings.opticsApertureLabel,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          Expanded(
            child: Row(
              children: <Widget>[
                for (final blade in ApertureBladeCount.values)
                  Expanded(
                    child: _AperturePolygonChip(
                      buttonKey: FilmicFilmLabKeys.apertureBlades(blade.name),
                      semanticsLabel: blade.label,
                      bladeCount: blade.bladeCount,
                      isSelected: blade == currentBlades,
                      onTap: () => onUpdateRecipe(
                        recipe.copyWith(apertureBlades: blade.toRust()),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (showHeader)
          const FilmLabSectionHeaderLabel(
            title: FilmicFilmLabStrings.opticsFlareAndDiffractionHeader,
          ),
        _buildFlareTintRow(recipe.typedFlareStreakTint),
        _buildApertureBladesRow(recipe.typedApertureBlades),
        _FlareDials(
          recipe: recipe,
          baselineRecipe: baselineRecipe,
          onUpdateRecipe: onUpdateRecipe,
        ),
      ],
    );
  }
}

class _FlareStreakSwatchButton extends StatelessWidget {
  const _FlareStreakSwatchButton({
    required this.buttonKey,
    required this.semanticsLabel,
    required this.tintColor,
    required this.isSelected,
    required this.onTap,
  });

  final Key buttonKey;
  final String semanticsLabel;
  final Color tintColor;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = isSelected
        ? tintColor
        : tintColor.withValues(alpha: _restingFlareSwatchAlpha);
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      child: Tooltip(
        message: semanticsLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: SizedBox(
            height: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  AnamorphicStreakVectorIcon(
                    color: effectiveColor,
                    size: LayoutConstants.settingsIconSize,
                    isActive: isSelected,
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: isSelected),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _AperturePolygonChip extends StatelessWidget {
  const _AperturePolygonChip({
    required this.buttonKey,
    required this.semanticsLabel,
    required this.bladeCount,
    required this.isSelected,
    required this.onTap,
  });

  final Key buttonKey;
  final String semanticsLabel;
  final int bladeCount;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final fgColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    final hasPolygonalBlades = bladeCount >= _minPolygonalApertureBlades;
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      child: Tooltip(
        message: semanticsLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: SizedBox(
            height: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space2,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          ApertureIrisIcon(
                            size: _apertureIrisIconSize,
                            bladeCount: bladeCount,
                            color: fgColor,
                          ),
                          if (hasPolygonalBlades) ...<Widget>[
                            const SizedBox(width: LayoutConstants.space2),
                            Text(
                              '$bladeCount',
                              maxLines: 1,
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: fgColor,
                                fontWeight: isSelected
                                    ? FontWeight.w700
                                    : FontWeight.w500,
                                fontFeatures: const <FontFeature>[
                                  FontFeature.tabularFigures(),
                                ],
                              ),
                            ),
                          ],
                        ],
                      ),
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

class _LabeledOptionStripRow extends StatelessWidget {
  const _LabeledOptionStripRow({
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
            child: Text(label, style: FilmicTheme.captionMonoStyle),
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

class _FlareDials extends StatelessWidget {
  const _FlareDials({
    required this.recipe,
    required this.onUpdateRecipe,
    this.baselineRecipe,
  });

  final FilmRecipe recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static Widget _buildDial({
    required Key dialKey,
    required String label,
    required DialParameterIconKind iconKind,
    required double value,
    required double defaultValue,
    required ValueChanged<double> onChanged,
    Color accentColor = FilmicColors.silverHalidePrimary,
  }) {
    return FilmicDialRowPadding(
      child: TactileDialRow(
        dialKey: dialKey,
        label: label,
        iconKind: iconKind,
        value: value,
        min: 0.0,
        max: 1.0,
        step: _unitSliderStep,
        defaultValue: defaultValue,
        formatted:
            '${(value * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}',
        accentColor: accentColor,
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
        _buildDial(
          dialKey: FilmicFilmLabKeys.opticDialAnamorphicStreak,
          label: FilmicFilmLabStrings.opticsStreakFlareLabel,
          iconKind: DialParameterIconKind.flareStreak,
          value: recipe.flareAnamorphicStreak,
          defaultValue: base?.flareAnamorphicStreak ?? 0.0,
          accentColor: recipe.typedFlareStreakTint.tintColor,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(flareAnamorphicStreak: val)),
        ),
        _buildDial(
          dialKey: FilmicFilmLabKeys.opticDialIrisGhosts,
          label: FilmicFilmLabStrings.opticsIrisGhostsLabel,
          iconKind: DialParameterIconKind.irisGhosts,
          value: recipe.flareGhostIntensity,
          defaultValue: base?.flareGhostIntensity ?? 0.0,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(flareGhostIntensity: val)),
        ),
        _buildDial(
          dialKey: FilmicFilmLabKeys.opticDialSpectralDispersion,
          label: FilmicFilmLabStrings.opticsDispersionLabel,
          iconKind: DialParameterIconKind.dispersion,
          value: recipe.spectralDispersionAmount,
          defaultValue: base?.spectralDispersionAmount ?? 0.0,
          onChanged: (val) =>
              onUpdateRecipe(recipe.copyWith(spectralDispersionAmount: val)),
        ),
      ],
    );
  }
}

class FilmLabSectionHeaderLabel extends StatelessWidget {
  const FilmLabSectionHeaderLabel({super.key, required this.title});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space12,
        LayoutConstants.space4,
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

/// Shared borderless rangefinder-style choice item for Film Lab segmented rows
/// (`FilmFormat`, `Lens Fix`, `Desqueeze`, `Aspect`, `Infrared`, `Tonemap`, `Gamut`),
/// using bright silver + [FilmicBrassTally] when selected and calm monochrome
/// selenium at rest with zero filled capsule boxes.
class GrainAndOpticsOptionPill extends StatelessWidget {
  const GrainAndOpticsOptionPill({
    super.key,
    required this.title,
    required this.isSelected,
    required this.onTap,
    this.isOffOption = false,
    this.accentColor = FilmicColors.silverHalidePrimary,
    this.dotColor,
    this.leadingIcon,
    this.pillKey,
    this.useMicroTextStyle = false,
  });

  final String title;
  final bool isSelected;
  final VoidCallback onTap;
  final bool isOffOption;
  final Color accentColor;
  final Color? dotColor;
  final Widget? leadingIcon;
  final Key? pillKey;
  final bool useMicroTextStyle;

  List<Widget> _buildLeadingIndicator() {
    if (leadingIcon != null) {
      return <Widget>[
        leadingIcon!,
        const SizedBox(width: LayoutConstants.space4),
      ];
    }
    if (dotColor != null && isSelected) {
      return <Widget>[
        Container(
          width: LayoutConstants.chemistryDotIndicatorSize,
          height: LayoutConstants.chemistryDotIndicatorSize,
          decoration: BoxDecoration(
            color: dotColor,
            shape: BoxShape.circle,
          ),
        ),
        const SizedBox(width: LayoutConstants.space4),
      ];
    }
    return const <Widget>[];
  }

  @override
  Widget build(BuildContext context) {
    final baseStyle = useMicroTextStyle
        ? FilmicTheme.microEngravedStyle
        : FilmicTheme.captionMonoStyle;
    final fgColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return InkWell(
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
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    ..._buildLeadingIndicator(),
                    Text(
                      title,
                      maxLines: 1,
                      softWrap: false,
                      overflow: TextOverflow.ellipsis,
                      style: baseStyle.copyWith(
                        color: fgColor,
                        fontWeight:
                            isSelected ? FontWeight.w700 : FontWeight.w500,
                        fontFeatures: const <FontFeature>[
                          FontFeature.tabularFigures(),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: LayoutConstants.proToolsTallyGap),
                FilmicBrassTally(isActive: isSelected && !isOffOption),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _EnumOptionRow<T> extends StatelessWidget {
  const _EnumOptionRow({
    required this.values,
    required this.selectedValue,
    required this.labelBuilder,
    required this.keyBuilder,
    required this.onSelect,
    this.dotColorBuilder,
    this.isOffBuilder,
  });

  final List<T> values;
  final T selectedValue;
  final String Function(T) labelBuilder;
  final Key Function(T) keyBuilder;
  final ValueChanged<T> onSelect;
  final Color? Function(T)? dotColorBuilder;
  final bool Function(T)? isOffBuilder;

  @override
  Widget build(BuildContext context) {
    return HorizontalEdgeFadeMask(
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
          children: <Widget>[
            for (final (idx, val) in values.indexed) ...<Widget>[
              if (idx > 0) const SizedBox(width: LayoutConstants.space4),
              GrainAndOpticsOptionPill(
                pillKey: keyBuilder(val),
                title: labelBuilder(val),
                isSelected: selectedValue == val,
                isOffOption: isOffBuilder?.call(val) ?? false,
                dotColor: dotColorBuilder?.call(val),
                onTap: () => onSelect(val),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

/// Non-destructive per-photo crop magnification (`1.0×..8.0×`), anamorphic
/// desqueeze, aspect-ratio framing, and photo border / caption imprint controls.
class AnamorphicAndFramingSubSection extends StatelessWidget {
  const AnamorphicAndFramingSubSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.isEditingPhoto,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.onChangedCropFactor,
    this.onResetFramingToFullSensor,
    this.photoFrameConfig,
    this.onSelectPhotoFramePreset,
    this.onTogglePhotoFrameFilmSim,
    this.onTogglePhotoFrameExif,
    this.onTogglePhotoFrameCaption,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool? isEditingPhoto;
  final double cropFactor;
  final ValueChanged<double>? onChangedCropFactor;
  final VoidCallback? onResetFramingToFullSensor;
  final PhotoFrameConfig? photoFrameConfig;
  final ValueChanged<PhotoFramePreset>? onSelectPhotoFramePreset;
  final ValueChanged<bool>? onTogglePhotoFrameFilmSim;
  final ValueChanged<bool>? onTogglePhotoFrameExif;
  final ValueChanged<bool>? onTogglePhotoFrameCaption;

  @override
  Widget build(BuildContext context) {
    final onChangedCrop = onChangedCropFactor;
    final showCropDial = (isEditingPhoto ?? true) && onChangedCrop != null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: FilmicFilmLabStrings.opticsCropAndFramingHeader,
        ),
        if (showCropDial)
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: FilmicFilmLabKeys.opticDialCropZoom,
              label: FilmicFilmLabStrings.opticsCropZoomLabel,
              iconKind: DialParameterIconKind.cropZoom,
              value: cropFactor.clamp(
                LayoutConstants.minEditCropFactor,
                LayoutConstants.maxEditCropFactor,
              ),
              min: LayoutConstants.minEditCropFactor,
              max: LayoutConstants.maxEditCropFactor,
              step: LayoutConstants.editCropSliderStep,
              defaultValue: LayoutConstants.unscaledCropFactor,
              formatted:
                  '${cropFactor.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}${StringConstants.hslMultiplierSuffix}',
              accentColor: FilmicColors.silverHalidePrimary,
              showsAlignmentGridOnScrub: true,
              onChanged: onChangedCrop,
            ),
          ),
        _LabeledOptionStripRow(
          label: FilmicFilmLabStrings.opticsDesqueezeLabel,
          children: <Widget>[
            for (final (idx, factor)
                in AnamorphicDesqueezeFactor.values.indexed) ...<Widget>[
              if (idx > 0) const SizedBox(width: LayoutConstants.space6),
              GrainAndOpticsOptionPill(
                pillKey: FilmicFilmLabKeys.desqueezePill(factor.name),
                title: factor.shortLabel,
                isSelected: recipe.typedDesqueezeRatio == factor,
                onTap: () => onUpdateRecipe(
                  recipe.copyWith(desqueezeRatio: factor.toRust()),
                ),
              ),
            ],
          ],
        ),
        _LabeledOptionStripRow(
          label: FilmicFilmLabStrings.opticsAspectLabel,
          children: <Widget>[
            for (final (idx, aspect)
                in FramingAspectRatio.values.indexed) ...<Widget>[
              if (idx > 0) const SizedBox(width: LayoutConstants.space6),
              GrainAndOpticsOptionPill(
                pillKey: FilmicFilmLabKeys.framingAspectPill(aspect.name),
                title: aspect.shortLabel,
                isSelected: recipe.typedFramingMask == aspect,
                isOffOption: aspect == FramingAspectRatio.openGate,
                leadingIcon: AspectFrameVectorIcon.forAspect(
                  aspect,
                  size: _aspectPillIconSize,
                  color: recipe.typedFramingMask == aspect
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                ),
                onTap: () => onUpdateRecipe(
                  recipe.copyWith(
                    framingMask: aspect.toRust(),
                    framingMaskMode: FramingMaskOpacity.solid100.toRust(),
                  ),
                ),
              ),
            ],
          ],
        ),
        if (photoFrameConfig != null &&
            onSelectPhotoFramePreset != null) ...<Widget>[
          _LabeledOptionStripRow(
            label: FilmicDarkroomStrings.darkroomMorePhotoBorderLabel,
            children: <Widget>[
              for (final (idx, preset)
                  in PhotoFramePreset.values.indexed) ...<Widget>[
                if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.opticsPhotoFramePill(preset.name),
                  title: preset.label,
                  isSelected: photoFrameConfig!.preset == preset,
                  isOffOption: preset == PhotoFramePreset.off,
                  leadingIcon: PhotoFramePresetVectorIcon(
                    preset: preset,
                    size: _aspectPillIconSize,
                    isActive: photoFrameConfig!.preset == preset,
                    color: photoFrameConfig!.preset == preset
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                  onTap: () => onSelectPhotoFramePreset!(preset),
                ),
              ],
            ],
          ),
          if (photoFrameConfig!.isEnabled &&
              onTogglePhotoFrameFilmSim != null &&
              onTogglePhotoFrameExif != null &&
              onTogglePhotoFrameCaption != null)
            _LabeledOptionStripRow(
              label: StringConstants.settingsFrameFieldsLabel,
              children: <Widget>[
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.opticsFrameInfoFilmSimPill,
                  title: StringConstants.frameFieldFilmSimLabel,
                  isSelected: photoFrameConfig!.showFilmSimulation,
                  onTap: () => onTogglePhotoFrameFilmSim!(
                    !photoFrameConfig!.showFilmSimulation,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.opticsFrameInfoExifPill,
                  title: StringConstants.frameFieldExposureLabel,
                  isSelected: photoFrameConfig!.showExposureMetadata,
                  onTap: () => onTogglePhotoFrameExif!(
                    !photoFrameConfig!.showExposureMetadata,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: FilmicFilmLabKeys.opticsFrameInfoCaptionPill,
                  title: StringConstants.frameFieldCaptionLabel,
                  isSelected: photoFrameConfig!.showCaptionLabel,
                  onTap: () => onTogglePhotoFrameCaption!(
                    !photoFrameConfig!.showCaptionLabel,
                  ),
                ),
              ],
            ),
        ],
      ],
    );
  }
}

/// Infrared & false-color emulsion filtration subsection.
class InfraredSubSection extends StatelessWidget {
  const InfraredSubSection({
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
    final activeMode = recipe.typedInfraredMode;
    final base = baselineRecipe;
    final defaultIntensity =
        base != null && base.typedInfraredMode == activeMode
            ? base.infraredIntensity
            : _defaultInfraredIntensity;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: FilmicFilmLabStrings.opticsInfraredHeader,
        ),
        _EnumOptionRow<InfraredMode>(
          values: InfraredMode.values,
          selectedValue: activeMode,
          labelBuilder: (mode) => mode.shortLabel,
          keyBuilder: (mode) => FilmicFilmLabKeys.irModePill(mode.name),
          dotColorBuilder: (mode) =>
              mode == InfraredMode.none ? null : mode.accentColor,
          isOffBuilder: (mode) => mode == InfraredMode.none,
          onSelect: (mode) => onUpdateRecipe(
            recipe.withInfraredMode(mode),
          ),
        ),
        if (activeMode != InfraredMode.none)
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: FilmicFilmLabKeys.opticDialInfraredIntensity,
              label: FilmicFilmLabStrings.opticsIrResponseLabel,
              iconKind: DialParameterIconKind.chemistryIntensity,
              value: recipe.infraredIntensity,
              min: 0.0,
              max: _maxInfraredIntensity,
              step: _coarseSliderStep,
              defaultValue: defaultIntensity,
              formatted:
                  '${(recipe.infraredIntensity * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}',
              onChanged: (val) => onUpdateRecipe(
                recipe.copyWith(infraredIntensity: val),
              ),
            ),
          ),
      ],
    );
  }
}
