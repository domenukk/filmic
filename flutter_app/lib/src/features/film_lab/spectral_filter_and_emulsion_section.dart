import 'dart:async';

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
import '../../core/widgets/filmic_concept_preview_renderer.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/color_science/spectral_filter.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart' show SyntheticScenePreset;
import '../dials/tactile_dial_row.dart';
import 'grain_and_optics_subsections.dart';

const double _nmStep = 5.0;
const double _unitStep = 0.02;
const double _ccStep = 0.05;
const double _printEvStep = 0.1;
const double _preflashStep = 0.5;
const double _minBandGapNm = 5.0;
const double _enlargerPillGlyphSize = 13.0;

/// Borderless physical optical Glass Filter selector (all 10 spectral glass
/// profiles plus optional parametric `Custom Band` bandpass/shortpass/longpass/notch).
class SpectralGlassFilterSection extends StatelessWidget {
  const SpectralGlassFilterSection({
    super.key = S79GradingKeys.spectralGlassSection,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  static String _formatNm(double nm) =>
      '${nm.round()}${S79GradingStrings.nanometerSuffix}';

  @override
  Widget build(BuildContext context) {
    final custom = recipe.spectralCustomFilter;
    final customActive = custom != null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const FilmLabSectionHeaderLabel(
          title: S79GradingStrings.glassFilterHeader,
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
                for (final (idx, filter)
                    in SpectralGlassFilter.values.indexed) ...<Widget>[
                  if (idx > 0) const SizedBox(width: LayoutConstants.space4),
                  GrainAndOpticsOptionPill(
                    pillKey: S79GradingKeys.spectralGlassPill(filter.name),
                    title: filter.shortLabel,
                    isSelected:
                        !customActive && recipe.spectralGlassFilter == filter,
                    isOffOption: filter == SpectralGlassFilter.none,
                    dotColor: filter.activeDotColor,
                    onTap: () => onUpdateRecipe(
                      recipe.copyWith(
                        spectralGlassFilter: filter,
                        clearSpectralCustomFilter: true,
                      ),
                    ),
                  ),
                ],
                const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: S79GradingKeys.spectralCustomTogglePill,
                  title: S79GradingStrings.glassFilterCustomBandLabel,
                  isSelected: customActive,
                  onTap: () => onUpdateRecipe(
                    customActive
                        ? recipe.copyWith(clearSpectralCustomFilter: true)
                        : recipe.copyWith(
                            spectralGlassFilter: SpectralGlassFilter.none,
                            spectralCustomFilter:
                                SpectralCustomFilterCopyX.defaultActive,
                          ),
                  ),
                ),
              ],
            ),
          ),
        ),
        if (customActive) _buildCustomBandControls(custom),
      ],
    );
  }

  Widget _buildCustomBandControls(SpectralCustomFilter custom) {
    void updateCustom(SpectralCustomFilter next) =>
        onUpdateRecipe(recipe.copyWith(spectralCustomFilter: next));

    final showLoNm = custom.shape != SpectralFilterShape.shortpass;
    final showHiNm = custom.shape != SpectralFilterShape.longpass;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
            vertical: LayoutConstants.space2,
          ),
          child: Row(
            children: <Widget>[
              SizedBox(
                width: LayoutConstants.opticsSelectorLabelWidth,
                child: Text(
                  S79GradingStrings.customFilterShapeLabel,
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
                        for (final (idx, shape)
                            in SpectralFilterShape.values.indexed) ...<Widget>[
                          if (idx > 0)
                            const SizedBox(width: LayoutConstants.space4),
                          GrainAndOpticsOptionPill(
                            pillKey: S79GradingKeys.spectralCustomShapePill(
                              shape.name,
                            ),
                            title: shape.shortLabel,
                            isSelected: custom.shape == shape,
                            onTap: () => updateCustom(
                              custom.copyWith(shape: shape),
                            ),
                          ),
                        ],
                        const SizedBox(width: LayoutConstants.space6),
                        GrainAndOpticsOptionPill(
                          pillKey: S79GradingKeys.spectralCustomAutoEvToggle,
                          title: S79GradingStrings.customFilterAutoEvLabel,
                          isSelected: custom.compensateExposure,
                          onTap: () => updateCustom(
                            custom.copyWith(
                              compensateExposure: !custom.compensateExposure,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        if (showLoNm)
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.spectralCustomLoNmDial,
              label: S79GradingStrings.customFilterLowNmLabel,
              iconKind: DialParameterIconKind.hueWheel,
              value: custom.loNm.clamp(
                S79GradingBounds.spectralMinNm,
                S79GradingBounds.spectralMaxNm,
              ),
              min: S79GradingBounds.spectralMinNm,
              max: S79GradingBounds.spectralMaxNm,
              step: _nmStep,
              defaultValue: S79GradingBounds.spectralDefaultLoNm,
              formatted: _formatNm(custom.loNm),
              formatValue: _formatNm,
              onChanged: (v) => updateCustom(
                custom.copyWith(
                  loNm: v,
                  hiNm: custom.hiNm < v + _minBandGapNm
                      ? (v + _minBandGapNm).clamp(
                          S79GradingBounds.spectralMinNm,
                          S79GradingBounds.spectralMaxNm,
                        )
                      : custom.hiNm,
                ),
              ),
            ),
          ),
        if (showHiNm)
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.spectralCustomHiNmDial,
              label: S79GradingStrings.customFilterHighNmLabel,
              iconKind: DialParameterIconKind.hueWheel,
              value: custom.hiNm.clamp(
                S79GradingBounds.spectralMinNm,
                S79GradingBounds.spectralMaxNm,
              ),
              min: S79GradingBounds.spectralMinNm,
              max: S79GradingBounds.spectralMaxNm,
              step: _nmStep,
              defaultValue: S79GradingBounds.spectralDefaultHiNm,
              formatted: _formatNm(custom.hiNm),
              formatValue: _formatNm,
              onChanged: (v) => updateCustom(
                custom.copyWith(
                  hiNm: v,
                  loNm: custom.loNm > v - _minBandGapNm
                      ? (v - _minBandGapNm).clamp(
                          S79GradingBounds.spectralMinNm,
                          S79GradingBounds.spectralMaxNm,
                        )
                      : custom.loNm,
                ),
              ),
            ),
          ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S79GradingKeys.spectralCustomStrengthDial,
            label: S79GradingStrings.customFilterStrengthLabel,
            iconKind: DialParameterIconKind.chemistryIntensity,
            value: custom.strength.clamp(0.0, 1.0),
            min: 0.0,
            max: 1.0,
            step: _unitStep,
            defaultValue: S79GradingBounds.spectralDefaultActiveStrength,
            accentColor: FilmicColors.brassDialAccent,
            formatted: DialReadoutFormat.percent(custom.strength),
            formatValue: DialReadoutFormat.percent,
            onChanged: (v) => updateCustom(custom.copyWith(strength: v)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S79GradingKeys.spectralCustomFloorDial,
            label: S79GradingStrings.customFilterFloorLabel,
            iconKind: DialParameterIconKind.thresholdGate,
            value: custom.floor.clamp(0.0, 1.0),
            min: 0.0,
            max: 1.0,
            step: _unitStep,
            defaultValue: S79GradingBounds.spectralDefaultFloor,
            formatted: DialReadoutFormat.percent(custom.floor),
            formatValue: DialReadoutFormat.percent,
            onChanged: (v) => updateCustom(custom.copyWith(floor: v)),
          ),
        ),
      ],
    );
  }
}

/// Borderless Print Enlarger (`Standard` vs `Print Enlarger`) mode toggle and
/// CMY dichroic head, print exposure, preflash, and exhaustion controls.
class SpectralEmulsionPrintEnlargerSection extends StatelessWidget {
  const SpectralEmulsionPrintEnlargerSection({
    super.key = S79GradingKeys.spectralEmulsionSection,
    required this.recipe,
    required this.onUpdateRecipe,
    this.collapsible = false,
    this.previewSource,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool collapsible;
  final FilmicConceptPreviewSource? previewSource;

  static String _formatPreflash(double ev) =>
      ev <= S79GradingBounds.enlargerPreflashActiveMinEv
          ? S79GradingStrings.enlargerPreflashOffReadout
          : AppConstants.formatSignedEv(ev);

  static String _formatPaperGrade(double contrast) =>
      '${contrast.toStringAsFixed(2)}${StringConstants.hslMultiplierSuffix}';

  static String _formatPaperGlare(double glare) =>
      '${(glare * LayoutConstants.percentScale).toStringAsFixed(1)}${StringConstants.percentSuffix}';

  static String _modeSvgPath(SpectralEmulsionMode mode) => switch (mode) {
        SpectralEmulsionMode.standard =>
          FilmicSpectralAndLutSvgPaths.modeStandardPath,
        SpectralEmulsionMode.analyticalPrintCascade =>
          FilmicSpectralAndLutSvgPaths.modeEnlargerPath,
        SpectralEmulsionMode.spectral41BandCascade =>
          FilmicSpectralAndLutSvgPaths.modeSpectral41Path,
      };

  static String _negativeLabel(NegativeEmulsionProfile profile) =>
      switch (profile) {
        NegativeEmulsionProfile.balancedColorNeg =>
          S91LutAndSpectralStrings.negBalancedLabel,
        NegativeEmulsionProfile.portraitSoftNeg =>
          S91LutAndSpectralStrings.negPortraitLabel,
        NegativeEmulsionProfile.vividColorNeg =>
          S91LutAndSpectralStrings.negVividLabel,
        NegativeEmulsionProfile.tungstenCineNeg =>
          S91LutAndSpectralStrings.negTungstenLabel,
      };

  static String _negativeSvgPath(NegativeEmulsionProfile profile) =>
      switch (profile) {
        NegativeEmulsionProfile.balancedColorNeg =>
          FilmicSpectralAndLutSvgPaths.negBalancedPath,
        NegativeEmulsionProfile.portraitSoftNeg =>
          FilmicSpectralAndLutSvgPaths.negPortraitSoftPath,
        NegativeEmulsionProfile.vividColorNeg =>
          FilmicSpectralAndLutSvgPaths.negVividPath,
        NegativeEmulsionProfile.tungstenCineNeg =>
          FilmicSpectralAndLutSvgPaths.negTungstenCinePath,
      };

  static String _paperLabel(PrintPaperProfile paper) => switch (paper) {
        PrintPaperProfile.standardPrint =>
          S91LutAndSpectralStrings.paperRa4Label,
        PrintPaperProfile.portraitSoftPrint =>
          S91LutAndSpectralStrings.paperPortraitLabel,
        PrintPaperProfile.displayGlossPrint =>
          S91LutAndSpectralStrings.paperGlossLabel,
        PrintPaperProfile.warmFiberPrint =>
          S91LutAndSpectralStrings.paperWarmFiberLabel,
        PrintPaperProfile.directNegativeScan =>
          S91LutAndSpectralStrings.paperDirectScanLabel,
      };

  static String _paperSvgPath(PrintPaperProfile paper) => switch (paper) {
        PrintPaperProfile.standardPrint =>
          FilmicSpectralAndLutSvgPaths.paperStandardRa4Path,
        PrintPaperProfile.portraitSoftPrint =>
          FilmicSpectralAndLutSvgPaths.paperPortraitSoftPath,
        PrintPaperProfile.displayGlossPrint =>
          FilmicSpectralAndLutSvgPaths.paperDisplayGlossPath,
        PrintPaperProfile.warmFiberPrint =>
          FilmicSpectralAndLutSvgPaths.paperWarmFiberPath,
        PrintPaperProfile.directNegativeScan =>
          FilmicSpectralAndLutSvgPaths.paperDirectScanPath,
      };

  void _updateEnlarger(SpectralEnlargerConfig next) {
    final targetMode = recipe.spectralEmulsionMode ==
            SpectralEmulsionMode.spectral41BandCascade
        ? SpectralEmulsionMode.spectral41BandCascade
        : SpectralEmulsionMode.analyticalPrintCascade;
    onUpdateRecipe(
      recipe.copyWith(
        spectralEmulsionMode: targetMode,
        spectralEnlargerConfig: next,
      ),
    );
  }

  void _selectMode(SpectralEmulsionMode mode) {
    final cfg = recipe.effectiveSpectralEnlargerConfig;
    onUpdateRecipe(
      mode != SpectralEmulsionMode.standard
          ? recipe.copyWith(
              spectralEmulsionMode: mode,
              spectralEnlargerConfig: cfg,
            )
          : recipe.copyWith(spectralEmulsionMode: mode),
    );
  }

  void _showEnlargerGuide(BuildContext context) {
    final cfg = recipe.effectiveSpectralEnlargerConfig;
    unawaited(
      showFilmicConceptGuideSheet<SpectralEmulsionMode>(
        context: context,
        title: S92UiPolishStrings.enlargerGuideTitle,
        subtitle: S92UiPolishStrings.enlargerGuideSubtitle,
        activeValue: recipe.spectralEmulsionMode,
        previewSource: previewSource,
        fallbackPreviewScene: SyntheticScenePreset.goldenHourPortrait,
        items: <FilmicConceptGuideItem<SpectralEmulsionMode>>[
          for (final mode in SpectralEmulsionMode.values)
            FilmicConceptGuideItem<SpectralEmulsionMode>(
              value: mode,
              id: mode.name,
              title: mode.shortLabel,
              description: switch (mode) {
                SpectralEmulsionMode.standard =>
                  S92UiPolishStrings.enlargerOffDesc,
                SpectralEmulsionMode.analyticalPrintCascade =>
                  S92UiPolishStrings.enlargerFastDesc,
                SpectralEmulsionMode.spectral41BandCascade =>
                  S92UiPolishStrings.enlargerSpectralDesc,
              },
              diagramSvgPath: _modeSvgPath(mode),
              previewRecipe: mode != SpectralEmulsionMode.standard
                  ? recipe.copyWith(
                      spectralEmulsionMode: mode,
                      spectralEnlargerConfig: cfg,
                    )
                  : recipe.copyWith(spectralEmulsionMode: mode),
              isDefault: mode == SpectralEmulsionMode.standard,
              showAxes: false,
            ),
        ],
        onSelect: _selectMode,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final isEnlarger =
        recipe.spectralEmulsionMode != SpectralEmulsionMode.standard;
    final cfg = recipe.effectiveSpectralEnlargerConfig;
    final isDirectScan = cfg.printPaper == PrintPaperProfile.directNegativeScan;
    final paperContrast = cfg.paperContrast.clamp(
      S91LutAndSpectralBounds.minPaperContrast,
      S91LutAndSpectralBounds.maxPaperContrast,
    );
    final printGlare = cfg.printGlare.clamp(
      S91LutAndSpectralBounds.minPrintGlare,
      S91LutAndSpectralBounds.maxPrintGlare,
    );
    final controls = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (!collapsible)
          Row(
            children: <Widget>[
              const Expanded(
                child: FilmLabSectionHeaderLabel(
                  title: S79GradingStrings.printEnlargerHeader,
                ),
              ),
              FilmicConceptInfoButton(
                buttonKey: S92UiPolishKeys.printEnlargerGuideButton,
                topicLabel: S92UiPolishStrings.chemistryPrintEnlargerTitle,
                onPressed: () => _showEnlargerGuide(context),
              ),
            ],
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
                for (final (idx, mode)
                    in SpectralEmulsionMode.values.indexed) ...<Widget>[
                  if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                  GrainAndOpticsOptionPill(
                    pillKey: S79GradingKeys.spectralEmulsionModePill(mode.name),
                    title: mode.shortLabel,
                    isSelected: recipe.spectralEmulsionMode == mode,
                    isOffOption: mode == SpectralEmulsionMode.standard,
                    leadingIcon: FilmicHairlineSvgGlyph(
                      svgPathData: _modeSvgPath(mode),
                      size: _enlargerPillGlyphSize,
                      color: recipe.spectralEmulsionMode == mode
                          ? (mode == SpectralEmulsionMode.standard
                              ? FilmicColors.silverHalidePrimary
                              : FilmicColors.brassDialAccent)
                          : FilmicColors.seleniumSecondary,
                    ),
                    onTap: () => _selectMode(mode),
                  ),
                ],
              ],
            ),
          ),
        ),
        if (isEnlarger) ...<Widget>[
          _EnlargerLabeledOptionRow(
            label: S91LutAndSpectralStrings.negativeRowLabel,
            children: <Widget>[
              for (final (idx, neg)
                  in NegativeEmulsionProfile.values.indexed) ...<Widget>[
                if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: S91LutAndSpectralKeys.negativeProfilePill(neg.name),
                  title: _negativeLabel(neg),
                  isSelected: cfg.negativeProfile == neg,
                  useMicroTextStyle: true,
                  leadingIcon: FilmicHairlineSvgGlyph(
                    svgPathData: _negativeSvgPath(neg),
                    size: _enlargerPillGlyphSize,
                    color: cfg.negativeProfile == neg
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
                  ),
                  onTap: () =>
                      _updateEnlarger(cfg.copyWith(negativeProfile: neg)),
                ),
              ],
            ],
          ),
          _EnlargerLabeledOptionRow(
            label: S91LutAndSpectralStrings.paperRowLabel,
            children: <Widget>[
              for (final (idx, paper)
                  in PrintPaperProfile.values.indexed) ...<Widget>[
                if (idx > 0) const SizedBox(width: LayoutConstants.space6),
                GrainAndOpticsOptionPill(
                  pillKey: S91LutAndSpectralKeys.printPaperPill(paper.name),
                  title: _paperLabel(paper),
                  isSelected: cfg.printPaper == paper,
                  useMicroTextStyle: true,
                  leadingIcon: FilmicHairlineSvgGlyph(
                    svgPathData: _paperSvgPath(paper),
                    size: _enlargerPillGlyphSize,
                    color: cfg.printPaper == paper
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
                  ),
                  onTap: () => _updateEnlarger(cfg.copyWith(printPaper: paper)),
                ),
              ],
            ],
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S91LutAndSpectralKeys.enlargerPaperContrastDial,
              label: S91LutAndSpectralStrings.paperGradeLabel,
              iconKind: DialParameterIconKind.contrast,
              value: paperContrast,
              min: S91LutAndSpectralBounds.minPaperContrast,
              max: S91LutAndSpectralBounds.maxPaperContrast,
              step: S91LutAndSpectralBounds.paperContrastStep,
              defaultValue: S91LutAndSpectralBounds.defaultPaperContrast,
              accentColor:
                  (paperContrast - S91LutAndSpectralBounds.defaultPaperContrast)
                              .abs() >
                          LayoutConstants.fineFloatComparisonEpsilon
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.silverHalidePrimary,
              formatted: _formatPaperGrade(paperContrast),
              formatValue: _formatPaperGrade,
              onChanged: (v) => _updateEnlarger(cfg.copyWith(paperContrast: v)),
            ),
          ),
          if (!isDirectScan)
            FilmicDialRowPadding(
              child: TactileDialRow(
                dialKey: S91LutAndSpectralKeys.enlargerPrintGlareDial,
                label: S91LutAndSpectralStrings.paperGlareLabel,
                iconKind: DialParameterIconKind.highlightRoll,
                value: printGlare,
                min: S91LutAndSpectralBounds.minPrintGlare,
                max: S91LutAndSpectralBounds.maxPrintGlare,
                step: S91LutAndSpectralBounds.printGlareStep,
                defaultValue: S91LutAndSpectralBounds.defaultPrintGlare,
                accentColor:
                    printGlare > LayoutConstants.fineFloatComparisonEpsilon
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.silverHalidePrimary,
                formatted: _formatPaperGlare(printGlare),
                formatValue: _formatPaperGlare,
                onChanged: (v) => _updateEnlarger(cfg.copyWith(printGlare: v)),
              ),
            ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerCyanDial,
              label: S79GradingStrings.enlargerCyanLabel,
              iconKind: DialParameterIconKind.droplet,
              value: cfg.filterC.clamp(
                S79GradingBounds.enlargerMinFilterCc,
                S79GradingBounds.enlargerMaxFilterCc,
              ),
              min: S79GradingBounds.enlargerMinFilterCc,
              max: S79GradingBounds.enlargerMaxFilterCc,
              step: _ccStep,
              defaultValue: 0.0,
              formatted: DialReadoutFormat.decimal(cfg.filterC),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateEnlarger(cfg.copyWith(filterC: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerMagentaDial,
              label: S79GradingStrings.enlargerMagentaLabel,
              iconKind: DialParameterIconKind.droplet,
              value: cfg.filterM.clamp(
                S79GradingBounds.enlargerMinFilterCc,
                S79GradingBounds.enlargerMaxFilterCc,
              ),
              min: S79GradingBounds.enlargerMinFilterCc,
              max: S79GradingBounds.enlargerMaxFilterCc,
              step: _ccStep,
              defaultValue: 0.0,
              formatted: DialReadoutFormat.decimal(cfg.filterM),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateEnlarger(cfg.copyWith(filterM: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerYellowDial,
              label: S79GradingStrings.enlargerYellowLabel,
              iconKind: DialParameterIconKind.droplet,
              value: cfg.filterY.clamp(
                S79GradingBounds.enlargerMinFilterCc,
                S79GradingBounds.enlargerMaxFilterCc,
              ),
              min: S79GradingBounds.enlargerMinFilterCc,
              max: S79GradingBounds.enlargerMaxFilterCc,
              step: _ccStep,
              defaultValue: 0.0,
              formatted: DialReadoutFormat.decimal(cfg.filterY),
              formatValue: DialReadoutFormat.decimal,
              onChanged: (v) => _updateEnlarger(cfg.copyWith(filterY: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerPrintEvDial,
              label: S79GradingStrings.enlargerPrintEvLabel,
              iconKind: DialParameterIconKind.exposure,
              value: cfg.printExposureEv.clamp(
                S79GradingBounds.enlargerMinPrintEv,
                S79GradingBounds.enlargerMaxPrintEv,
              ),
              min: S79GradingBounds.enlargerMinPrintEv,
              max: S79GradingBounds.enlargerMaxPrintEv,
              step: _printEvStep,
              defaultValue: 0.0,
              accentColor: FilmicColors.brassDialAccent,
              formatted: AppConstants.formatSignedEv(cfg.printExposureEv),
              formatValue: AppConstants.formatSignedEv,
              onChanged: (v) =>
                  _updateEnlarger(cfg.copyWith(printExposureEv: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerPreflashEvDial,
              label: S79GradingStrings.enlargerPreflashEvLabel,
              iconKind: DialParameterIconKind.shadow,
              value: cfg.preflashEv.clamp(
                S79GradingBounds.enlargerMinPreflashEv,
                S79GradingBounds.enlargerMaxPreflashEv,
              ),
              min: S79GradingBounds.enlargerMinPreflashEv,
              max: S79GradingBounds.enlargerMaxPreflashEv,
              step: _preflashStep,
              defaultValue: S79GradingBounds.enlargerMinPreflashEv,
              formatted: _formatPreflash(cfg.preflashEv),
              formatValue: _formatPreflash,
              onChanged: (v) => _updateEnlarger(cfg.copyWith(preflashEv: v)),
            ),
          ),
          FilmicDialRowPadding(
            child: TactileDialRow(
              dialKey: S79GradingKeys.enlargerExhaustionDial,
              label: S79GradingStrings.enlargerExhaustionLabel,
              iconKind: DialParameterIconKind.chemistryIntensity,
              value: cfg.developerExhaustion.clamp(0.0, 1.0),
              min: 0.0,
              max: 1.0,
              step: _unitStep,
              defaultValue: S79GradingBounds.enlargerDefaultExhaustion,
              formatted: DialReadoutFormat.percent(cfg.developerExhaustion),
              formatValue: DialReadoutFormat.percent,
              onChanged: (v) =>
                  _updateEnlarger(cfg.copyWith(developerExhaustion: v)),
            ),
          ),
        ],
      ],
    );
    if (!collapsible) {
      return controls;
    }
    return FilmicAdvancedDisclosure(
      headerKey: S92UiPolishKeys.chemistryPrintEnlargerDisclosure,
      title: S92UiPolishStrings.chemistryPrintEnlargerTitle,
      svgPathData: FilmicSpectralAndLutSvgPaths.modeEnlargerPath,
      summary: isEnlarger ? recipe.spectralEmulsionMode.shortLabel : null,
      hasNonDefaultValue: isEnlarger,
      initiallyExpanded: isEnlarger,
      infoButton: FilmicConceptInfoButton(
        buttonKey: S92UiPolishKeys.printEnlargerGuideButton,
        topicLabel: S92UiPolishStrings.chemistryPrintEnlargerTitle,
        onPressed: () => _showEnlargerGuide(context),
      ),
      child: controls,
    );
  }
}

class _EnlargerLabeledOptionRow extends StatelessWidget {
  const _EnlargerLabeledOptionRow({
    required this.label,
    required this.children,
  });

  final String label;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.only(
            left: LayoutConstants.space12,
            right: LayoutConstants.space12,
            top: LayoutConstants.space6,
            bottom: LayoutConstants.space2,
          ),
          child: Text(
            label,
            maxLines: 1,
            softWrap: false,
            overflow: TextOverflow.ellipsis,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.engravingMuted,
              letterSpacing: LayoutConstants.headerLetterSpacing,
            ),
          ),
        ),
        HorizontalEdgeFadeMask(
          stops: LayoutConstants.horizontalEdgeFadeShaderStops,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const BouncingScrollPhysics(),
            padding: const EdgeInsets.only(
              left: LayoutConstants.space12,
              right: LayoutConstants.space16,
              bottom: LayoutConstants.space2,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: children,
            ),
          ),
        ),
      ],
    );
  }
}
