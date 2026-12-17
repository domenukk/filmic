part of 'filter_stack_panel.dart';

FrbRecipeModifier _copyModifier(
  FrbRecipeModifier m, {
  double? strength,
  FilmFormatGauge? grainGauge,
  int? halationBounces,
  OpticalMistProfile? mistProfile,
  SpectralGlassFilter? spectralGlassFilter,
  MonoContrastFilter? monoContrastFilter,
  InfraredMode? infraredMode,
  double? flareAnamorphicStreak,
  rust_optics.AnamorphicCoating? flareStreakTint,
  double? flareGhostIntensity,
  double? flareSpectralDispersion,
  rust_optics.ApertureBladeCount? flareApertureBlades,
  double? denoiseLuma,
  double? denoiseChroma,
  double? pushPullStops,
  CrossProcessMode? crossProcessMode,
  BleachBypassMode? bleachBypassMode,
  DarkroomToner? paperToner,
  SolarizationMode? solarizationMode,
  String? customLutTitle,
  String? customLutPath,
  PhotoFrameStyle? printFrameStyle,
}) =>
    FrbRecipeModifier(
      id: m.id,
      enabled: m.enabled,
      strength: strength ?? m.strength,
      blendMode: m.blendMode,
      kind: m.kind,
      stageScope: m.stageScope,
      mediaSupport: m.mediaSupport,
      supportsStripToZero: m.supportsStripToZero,
      allowedWhileRollLocked: m.allowedWhileRollLocked,
      grainGauge: grainGauge ?? m.grainGauge,
      grainRoughness: m.grainRoughness,
      grainColorCorrelation: m.grainColorCorrelation,
      halationBounces: halationBounces ?? m.halationBounces,
      halationResponseMode: m.halationResponseMode,
      mistProfile: mistProfile ?? m.mistProfile,
      mistScale: m.mistScale,
      mistWarmth: m.mistWarmth,
      spectralGlassFilter: spectralGlassFilter ?? m.spectralGlassFilter,
      monoContrastFilter: monoContrastFilter ?? m.monoContrastFilter,
      infraredMode: infraredMode ?? m.infraredMode,
      flareAnamorphicStreak: flareAnamorphicStreak ?? m.flareAnamorphicStreak,
      flareStreakTint: flareStreakTint ?? m.flareStreakTint,
      flareGhostIntensity: flareGhostIntensity ?? m.flareGhostIntensity,
      flareSpectralDispersion:
          flareSpectralDispersion ?? m.flareSpectralDispersion,
      flareApertureBlades: flareApertureBlades ?? m.flareApertureBlades,
      denoiseLuma: denoiseLuma ?? m.denoiseLuma,
      denoiseChroma: denoiseChroma ?? m.denoiseChroma,
      pushPullStops: pushPullStops ?? m.pushPullStops,
      crossProcessMode: crossProcessMode ?? m.crossProcessMode,
      bleachBypassMode: bleachBypassMode ?? m.bleachBypassMode,
      paperToner: paperToner ?? m.paperToner,
      paperTonerBalance: m.paperTonerBalance,
      solarizationMode: solarizationMode ?? m.solarizationMode,
      solarizationThreshold: m.solarizationThreshold,
      customLutTitle: customLutTitle ?? m.customLutTitle,
      customLutPath: customLutPath ?? m.customLutPath,
      printFrameStyle: printFrameStyle ?? m.printFrameStyle,
      printFrameVisibility: m.printFrameVisibility,
      printFrameCaptionLabel: m.printFrameCaptionLabel,
    );

/// Crisp 1.5px vector icon replacing text glyphs for [ModifierBlendMode]
/// (plus, equals, and slashed circle).
final class _ModifierBlendModePainter extends CustomPainter {
  const _ModifierBlendModePainter({
    required this.mode,
    required this.color,
  });

  final ModifierBlendMode mode;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final cx = size.width * LayoutConstants.verticalCenterRatio;
    final cy = size.height * LayoutConstants.verticalCenterRatio;
    final arm = size.shortestSide * FilterStackLayout.blendGlyphArmFraction;

    switch (mode) {
      case ModifierBlendMode.relativeDelta:
        canvas
          ..drawLine(Offset(cx - arm, cy), Offset(cx + arm, cy), paint)
          ..drawLine(Offset(cx, cy - arm), Offset(cx, cy + arm), paint);
      case ModifierBlendMode.override:
        final gap =
            size.shortestSide * FilterStackLayout.blendEqualsGapFraction;
        canvas
          ..drawLine(
            Offset(cx - arm, cy - gap),
            Offset(cx + arm, cy - gap),
            paint,
          )
          ..drawLine(
            Offset(cx - arm, cy + gap),
            Offset(cx + arm, cy + gap),
            paint,
          );
      case ModifierBlendMode.stripToZero:
        final radius =
            size.shortestSide * FilterStackLayout.blendCircleRadiusFraction;
        final diag = radius * FilterStackLayout.blendSlashUnitFactor;
        canvas
          ..drawCircle(Offset(cx, cy), radius, paint)
          ..drawLine(
            Offset(cx - diag, cy + diag),
            Offset(cx + diag, cy - diag),
            paint,
          );
    }
  }

  @override
  bool shouldRepaint(_ModifierBlendModePainter oldDelegate) =>
      oldDelegate.mode != mode || oldDelegate.color != color;
}

/// Choice emitted by [showDualSaveRecipeOrStackDialog].
enum DualSaveDocumentChoice {
  filmRecipe,
  filterStack,
}

/// Result returned when the user confirms [showDualSaveRecipeOrStackDialog].
@immutable
class DualSaveDialogResult {
  const DualSaveDialogResult({
    required this.choice,
    required this.name,
    required this.includePointColor,
  });

  final DualSaveDocumentChoice choice;
  final String name;
  final bool includePointColor;
}

/// Clean 2-row borderless choice dialog separating **Save Preset** (*Base stock
/// + active filters*, optional *Point Color*) from **Save Filter Stack**
/// (*Reusable filters only*).
Future<DualSaveDialogResult?> showDualSaveRecipeOrStackDialog(
  BuildContext context, {
  required String suggestedName,
  required bool hasPointColorSlices,
  DualSaveDocumentChoice initialChoice = DualSaveDocumentChoice.filterStack,
}) {
  return showDialog<DualSaveDialogResult>(
    context: context,
    builder: (ctx) => _DualSaveDialog(
      suggestedName: suggestedName,
      hasPointColorSlices: hasPointColorSlices,
      initialChoice: initialChoice,
    ),
  );
}

class _DualSaveDialog extends StatefulWidget {
  const _DualSaveDialog({
    required this.suggestedName,
    required this.hasPointColorSlices,
    required this.initialChoice,
  });

  final String suggestedName;
  final bool hasPointColorSlices;
  final DualSaveDocumentChoice initialChoice;

  @override
  State<_DualSaveDialog> createState() => _DualSaveDialogState();
}

class _DualSaveDialogState extends State<_DualSaveDialog> {
  late final TextEditingController _nameController =
      TextEditingController(text: widget.suggestedName);
  late DualSaveDocumentChoice _choice = widget.initialChoice;
  bool _includePointColor = false;

  static const OutlineInputBorder _borderlessFieldBorder = OutlineInputBorder(
    borderSide: BorderSide.none,
    borderRadius:
        BorderRadius.all(Radius.circular(LayoutConstants.radiusSmall)),
  );

  @override
  void dispose() {
    _nameController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final dialogTitle = _choice == DualSaveDocumentChoice.filmRecipe
        ? StringConstants.savePresetLabel.toUpperCase()
        : GradingToolsStrings.filterStackSaveTooltip.toUpperCase();

    return Dialog(
      backgroundColor: FilmicColors.vulcaniteSurface,
      surfaceTintColor: Colors.transparent,
      insetPadding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space16,
        vertical: LayoutConstants.space24,
      ),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(
          LayoutConstants.sleekHudFrameRadius,
        ),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          maxWidth: FilterStackLayout.saveDialogMaxWidth,
        ),
        child: Padding(
          padding: const EdgeInsets.all(LayoutConstants.space16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text(
                dialogTitle,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                  letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                ),
              ),
              const SizedBox(height: LayoutConstants.space10),
              TextField(
                key: FilterStackKeys.saveDialogNameField,
                controller: _nameController,
                autofocus: false,
                cursorColor: FilmicColors.brassDialAccent,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                ),
                decoration: InputDecoration(
                  isDense: true,
                  filled: true,
                  fillColor: FilmicColors.obsidianChassis,
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space10,
                    vertical: LayoutConstants.space10,
                  ),
                  hintText: FilterStackStrings.saveDialogNameHint,
                  hintStyle: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                  border: _borderlessFieldBorder,
                  enabledBorder: _borderlessFieldBorder,
                  focusedBorder: _borderlessFieldBorder,
                ),
              ),
              const SizedBox(height: LayoutConstants.space12),
              _buildChoiceRow(
                choice: DualSaveDocumentChoice.filmRecipe,
                title: GradingToolsStrings.saveChoiceRecipeTitle,
                subtitle: GradingToolsStrings.saveChoiceRecipeSubtitle,
              ),
              const Divider(
                height: LayoutConstants.fineHairlineThickness,
                color: FilmicColors.subtleRule,
              ),
              _buildChoiceRow(
                choice: DualSaveDocumentChoice.filterStack,
                title: GradingToolsStrings.saveChoiceStackTitle,
                subtitle: GradingToolsStrings.saveChoiceStackSubtitle,
              ),
              if (widget.hasPointColorSlices &&
                  _choice == DualSaveDocumentChoice.filmRecipe) ...<Widget>[
                const Divider(
                  height: LayoutConstants.fineHairlineThickness,
                  color: FilmicColors.subtleRule,
                ),
                _buildIncludePointColorRow(),
              ],
              const SizedBox(height: LayoutConstants.space12),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: <Widget>[
                  TextButton(
                    key: FilterStackKeys.saveDialogCancelButton,
                    style: TextButton.styleFrom(
                      minimumSize: const Size(
                        LayoutConstants.minTouchTargetSize,
                        LayoutConstants.minTouchTargetSize,
                      ),
                    ),
                    onPressed: () => Navigator.of(context).pop(),
                    child: Text(
                      FilmicFilmLabStrings.recipeCancelLabel,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  TextButton(
                    key: FilterStackKeys.saveDialogConfirmButton,
                    style: TextButton.styleFrom(
                      minimumSize: const Size(
                        LayoutConstants.minTouchTargetSize,
                        LayoutConstants.minTouchTargetSize,
                      ),
                    ),
                    onPressed: () {
                      final trimmed = _nameController.text.trim();
                      Navigator.of(context).pop(
                        DualSaveDialogResult(
                          choice: _choice,
                          name:
                              trimmed.isEmpty ? widget.suggestedName : trimmed,
                          includePointColor:
                              _choice == DualSaveDocumentChoice.filmRecipe &&
                                  _includePointColor,
                        ),
                      );
                    },
                    child: Text(
                      FilterStackStrings.saveDialogConfirmLabel,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildIncludePointColorRow() {
    void toggle() => setState(() => _includePointColor = !_includePointColor);
    return Semantics(
      button: true,
      toggled: _includePointColor,
      label: GradingToolsStrings.includePointColorLabel,
      onTap: toggle,
      excludeSemantics: true,
      child: InkWell(
        key: FilterStackKeys.saveDialogIncludePointColorToggle,
        canRequestFocus: false,
        onTap: toggle,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  GradingToolsStrings.includePointColorLabel,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: _includePointColor
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
                    fontWeight:
                        _includePointColor ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space8),
              SizedBox.square(
                dimension: FilterStackLayout.toggleBoxSize,
                child: CustomPaint(
                  painter: _DialogCheckMarkPainter(
                    color: _includePointColor
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
                    isChecked: _includePointColor,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildChoiceRow({
    required DualSaveDocumentChoice choice,
    required String title,
    required String subtitle,
  }) {
    final selected = _choice == choice;
    return Semantics(
      button: true,
      selected: selected,
      label: '$title${FilterStackStrings.activeCountSeparator}$subtitle',
      child: InkWell(
        canRequestFocus: false,
        onTap: () => setState(() => _choice = choice),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              vertical: LayoutConstants.space10,
            ),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        title,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: selected
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.silverHalidePrimary,
                          fontWeight:
                              selected ? FontWeight.w700 : FontWeight.w500,
                        ),
                      ),
                      Text(
                        subtitle,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.seleniumSecondary,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: LayoutConstants.space8),
                SizedBox.square(
                  dimension: LayoutConstants.settingsIconSize,
                  child: selected
                      ? const CustomPaint(
                          painter: _DialogCheckMarkPainter(
                            color: FilmicColors.brassDialAccent,
                            isChecked: true,
                          ),
                        )
                      : null,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

final class _DialogCheckMarkPainter extends CustomPainter {
  const _DialogCheckMarkPainter({
    required this.color,
    required this.isChecked,
  });

  final Color color;
  final bool isChecked;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    if (!isChecked) {
      final r = size.shortestSide * FilterStackLayout.blendCircleRadiusFraction;
      final center = Offset(
        size.width * LayoutConstants.verticalCenterRatio,
        size.height * LayoutConstants.verticalCenterRatio,
      );
      canvas.drawCircle(center, r, paint);
      return;
    }
    final path = Path()
      ..moveTo(
        size.width * FilterStackLayout.checkStartXFraction,
        size.height * FilterStackLayout.checkStartYFraction,
      )
      ..lineTo(
        size.width * FilterStackLayout.checkMidXFraction,
        size.height * FilterStackLayout.checkMidYFraction,
      )
      ..lineTo(
        size.width * FilterStackLayout.checkEndXFraction,
        size.height * FilterStackLayout.checkEndYFraction,
      );
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_DialogCheckMarkPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isChecked != isChecked;
}
