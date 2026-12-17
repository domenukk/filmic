part of 'filter_stack_panel.dart';

String _formatFilterPercent(double v) =>
    '${(v * FilterStackLayout.percentScale).round()}${FilterStackStrings.percentSuffix}';

String _formatFilterEvStops(double v) =>
    '${v >= 0.0 ? FilterStackStrings.positiveSignPrefix : ''}${v.toStringAsFixed(1)}${FilterStackStrings.evSuffix}';

extension _FilterStackSubParamsX on _FilterStackPanelState {
  Widget _buildOptionStrip<T>({
    required List<(T, String)> items,
    required T selected,
    required ValueChanged<T> onSelect,
  }) {
    return SizedBox(
      height: FilterStackLayout.stripHeight,
      child: HorizontalEdgeFadeMask(
        stops: LayoutConstants.horizontalEdgeFadeShaderStops,
        child: ListView.separated(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.only(right: LayoutConstants.space20),
          itemCount: items.length,
          separatorBuilder: (_, __) =>
              const SizedBox(width: LayoutConstants.space4),
          itemBuilder: (context, idx) {
            final (val, label) = items[idx];
            final active = val == selected;
            return Semantics(
              button: true,
              selected: active,
              label: label,
              child: InkWell(
                canRequestFocus: false,
                onTap: () => onSelect(val),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space4,
                    ),
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: <Widget>[
                        Text(
                          label,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: active
                                ? FilmicColors.silverHalidePrimary
                                : FilmicColors.seleniumSecondary,
                            fontWeight:
                                active ? FontWeight.w700 : FontWeight.w500,
                          ),
                        ),
                        const SizedBox(height: LayoutConstants.space2),
                        FilmicBrassTally(
                          isActive: active,
                          width: FilterStackLayout.tallyWidth,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _buildSubParams(
    FrbRecipeModifier m, {
    required ProviderContainer? container,
  }) {
    return Padding(
      padding: const EdgeInsets.only(
        left: FilterStackLayout.subParamLeftIndent,
        top: LayoutConstants.space2,
        bottom: LayoutConstants.space4,
      ),
      child: switch (m.kind) {
        ModifierKind.filmGrain => _buildOptionStrip<FilmFormatGauge>(
            selected: m.grainGauge,
            items: const <(FilmFormatGauge, String)>[
              (
                FilmFormatGauge.stockDefault,
                StringConstants.filmFormatAutoShort,
              ),
              (FilmFormatGauge.super8, StringConstants.filmFormatSuper8Short),
              (
                FilmFormatGauge.halfFrame18X24,
                StringConstants.filmFormatHalfShort,
              ),
              (
                FilmFormatGauge.fullFrame35Mm,
                StringConstants.filmFormat35mmShort,
              ),
              (FilmFormatGauge.medium6X45, StringConstants.filmFormat645Short),
              (FilmFormatGauge.medium6X7, StringConstants.filmFormat6x7Short),
              (FilmFormatGauge.large4X5, StringConstants.filmFormat4x5Short),
            ],
            onSelect: (g) =>
                widget.onUpdateModifier(_copyModifier(m, grainGauge: g)),
          ),
        ModifierKind.opticalMist => _buildOptionStrip<OpticalMistProfile>(
            selected: m.mistProfile,
            items: const <(OpticalMistProfile, String)>[
              (
                OpticalMistProfile.classicMist,
                FilterStackStrings.mistClassicLabel,
              ),
              (OpticalMistProfile.softMicro, FilterStackStrings.mistMicroLabel),
              (OpticalMistProfile.warmHalo, FilterStackStrings.mistWarmLabel),
              (
                OpticalMistProfile.atmosphericBloom,
                FilterStackStrings.mistBloomLabel,
              ),
            ],
            onSelect: (p) =>
                widget.onUpdateModifier(_copyModifier(m, mistProfile: p)),
          ),
        ModifierKind.paperToner => _buildOptionStrip<DarkroomToner>(
            selected: m.paperToner,
            items: const <(DarkroomToner, String)>[
              (DarkroomToner.selenium, FilterStackStrings.tonerSeleniumLabel),
              (DarkroomToner.sepia, FilterStackStrings.tonerSepiaLabel),
              (DarkroomToner.cyanotype, FilterStackStrings.tonerCyanotypeLabel),
              (
                DarkroomToner.platinumPalladium,
                FilterStackStrings.tonerPlatinumLabel,
              ),
              (DarkroomToner.goldChloride, FilterStackStrings.tonerGoldLabel),
            ],
            onSelect: (t) =>
                widget.onUpdateModifier(_copyModifier(m, paperToner: t)),
          ),
        ModifierKind.crossProcess => _buildOptionStrip<CrossProcessMode>(
            selected: m.crossProcessMode,
            items: <(CrossProcessMode, String)>[
              const (
                CrossProcessMode.e6InC41,
                FilterStackStrings.crossProcessE6C41Label,
              ),
              const (
                CrossProcessMode.c41InE6,
                FilterStackStrings.crossProcessC41E6Label,
              ),
              const (
                CrossProcessMode.colorChrome,
                FilterStackStrings.crossProcessRichDyeLabel,
              ),
              const (
                CrossProcessMode.colorChromeBlue,
                FilterStackStrings.crossProcessDeepSkyLabel,
              ),
              if (m.crossProcessMode == CrossProcessMode.lumaSkinPro)
                const (
                  CrossProcessMode.lumaSkinPro,
                  FilterStackStrings.crossProcessPortraitLabel,
                ),
            ],
            onSelect: (c) =>
                widget.onUpdateModifier(_copyModifier(m, crossProcessMode: c)),
          ),
        ModifierKind.bleachBypass => const SizedBox.shrink(),
        ModifierKind.spectralGlass => _buildOptionStrip<SpectralGlassFilter>(
            selected: m.spectralGlassFilter,
            items: const <(SpectralGlassFilter, String)>[
              (
                SpectralGlassFilter.wratten8Yellow,
                S79GradingStrings.glassFilterYellowLabel,
              ),
              (
                SpectralGlassFilter.wratten21Orange,
                S79GradingStrings.glassFilterOrangeLabel,
              ),
              (
                SpectralGlassFilter.wratten25Red,
                S79GradingStrings.glassFilterRedLabel,
              ),
              (
                SpectralGlassFilter.wratten11Green,
                S79GradingStrings.glassFilterGreenLabel,
              ),
              (
                SpectralGlassFilter.wratten47Blue,
                FilterStackStrings.spectralBlueLabel,
              ),
              (
                SpectralGlassFilter.yellowGreenFoliage,
                FilterStackStrings.spectralFoliageLabel,
              ),
              (
                SpectralGlassFilter.orthochromatic550,
                S79GradingStrings.glassFilterOrtho550Label,
              ),
              (
                SpectralGlassFilter.orthochromatic580,
                S79GradingStrings.glassFilterOrtho580Label,
              ),
              (
                SpectralGlassFilter.didymiumSodiumNotch,
                S79GradingStrings.glassFilterSodium589Label,
              ),
            ],
            onSelect: (f) => widget
                .onUpdateModifier(_copyModifier(m, spectralGlassFilter: f)),
          ),
        ModifierKind.monoContrastGlass => _buildOptionStrip<MonoContrastFilter>(
            selected: m.monoContrastFilter,
            items: const <(MonoContrastFilter, String)>[
              (
                MonoContrastFilter.yellow,
                S79GradingStrings.glassFilterYellowLabel,
              ),
              (
                MonoContrastFilter.orange,
                S79GradingStrings.glassFilterOrangeLabel,
              ),
              (MonoContrastFilter.red, S79GradingStrings.glassFilterRedLabel),
              (
                MonoContrastFilter.green,
                S79GradingStrings.glassFilterGreenLabel,
              ),
            ],
            onSelect: (f) => widget
                .onUpdateModifier(_copyModifier(m, monoContrastFilter: f)),
          ),
        ModifierKind.infrared => _buildOptionStrip<InfraredMode>(
            selected: m.infraredMode,
            items: const <(InfraredMode, String)>[
              (
                InfraredMode.aerochromeEir,
                FilterStackStrings.infraredColorLabel,
              ),
              (InfraredMode.woodEffectBw, FilterStackStrings.infraredWoodLabel),
              (InfraredMode.superColor590, FilterStackStrings.infrared590Label),
            ],
            onSelect: (ir) =>
                widget.onUpdateModifier(_copyModifier(m, infraredMode: ir)),
          ),
        ModifierKind.solarization => _buildOptionStrip<SolarizationMode>(
            selected: m.solarizationMode,
            items: const <(SolarizationMode, String)>[
              (SolarizationMode.subtle, FilterStackStrings.solarSubtleLabel),
              (
                SolarizationMode.dramatic,
                FilterStackStrings.solarDramaticLabel,
              ),
            ],
            onSelect: (s) =>
                widget.onUpdateModifier(_copyModifier(m, solarizationMode: s)),
          ),
        ModifierKind.printFrame => _buildOptionStrip<PhotoFrameStyle>(
            selected: m.printFrameStyle,
            items: const <(PhotoFrameStyle, String)>[
              (
                PhotoFrameStyle.filmRebate35Mm,
                FilterStackStrings.frame35mmLabel,
              ),
              (
                PhotoFrameStyle.galleryWhite,
                FilterStackStrings.frameGalleryLabel,
              ),
              (
                PhotoFrameStyle.obsidianMatte,
                FilterStackStrings.frameObsidianLabel,
              ),
              (
                PhotoFrameStyle.instantCaption,
                FilterStackStrings.frameInstantLabel,
              ),
            ],
            onSelect: (st) =>
                widget.onUpdateModifier(_copyModifier(m, printFrameStyle: st)),
          ),
        ModifierKind.halation => _buildOptionStrip<int>(
            selected: m.halationBounces,
            items: const <(int, String)>[
              (1, FilterStackStrings.bounce1Label),
              (2, FilterStackStrings.bounce2Label),
              (3, FilterStackStrings.bounce3Label),
              (4, FilterStackStrings.bounce4Label),
              (5, FilterStackStrings.bounce5Label),
              (6, FilterStackStrings.bounce6Label),
            ],
            onSelect: (b) =>
                widget.onUpdateModifier(_copyModifier(m, halationBounces: b)),
          ),
        ModifierKind.denoise => Column(
            children: <Widget>[
              TactileDialRow(
                label: FilterStackStrings.denoiseLumaLabel,
                iconKind: DialParameterIconKind.denoiseWavelet,
                value: m.denoiseLuma,
                min: 0.0,
                max: 1.0,
                step: FilterStackLayout.unitStep,
                defaultValue: FilterStackLayout.defaultDenoiseLuma,
                formatted: _formatFilterPercent(m.denoiseLuma),
                formatValue: _formatFilterPercent,
                onChanged: (v) =>
                    widget.onUpdateModifier(_copyModifier(m, denoiseLuma: v)),
              ),
              TactileDialRow(
                label: FilterStackStrings.denoiseChromaLabel,
                iconKind: DialParameterIconKind.chromaDenoise,
                value: m.denoiseChroma,
                min: 0.0,
                max: 1.0,
                step: FilterStackLayout.unitStep,
                defaultValue: FilterStackLayout.defaultDenoiseChroma,
                formatted: _formatFilterPercent(m.denoiseChroma),
                formatValue: _formatFilterPercent,
                onChanged: (v) =>
                    widget.onUpdateModifier(_copyModifier(m, denoiseChroma: v)),
              ),
            ],
          ),
        ModifierKind.lensFlare => _buildLensFlareSubParams(m),
        ModifierKind.customCubeLut => _buildCustomCubeLutSubParams(
            m,
            container: container,
          ),
        ModifierKind.pushPull ||
        ModifierKind.glassDiffusion ||
        ModifierKind.lightLeak ||
        ModifierKind.vignette ||
        ModifierKind.clarity ||
        ModifierKind.dehaze =>
          const SizedBox.shrink(),
      },
    );
  }

  Widget _buildLensFlareSubParams(FrbRecipeModifier m) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        TactileDialRow(
          label: FilterStackStrings.flareStreakLabel,
          iconKind: DialParameterIconKind.clarity,
          value: m.flareAnamorphicStreak.clamp(0.0, 1.0),
          min: 0.0,
          max: 1.0,
          step: FilterStackLayout.unitStep,
          defaultValue: FilterStackLayout.defaultFlareStreak,
          formatted: _formatFilterPercent(m.flareAnamorphicStreak),
          formatValue: _formatFilterPercent,
          onChanged: (v) => widget.onUpdateModifier(
            _copyModifier(m, flareAnamorphicStreak: v),
          ),
        ),
        TactileDialRow(
          label: FilterStackStrings.flareGhostsLabel,
          iconKind: DialParameterIconKind.halation,
          value: m.flareGhostIntensity.clamp(0.0, 1.0),
          min: 0.0,
          max: 1.0,
          step: FilterStackLayout.unitStep,
          defaultValue: FilterStackLayout.defaultFlareGhosts,
          formatted: _formatFilterPercent(m.flareGhostIntensity),
          formatValue: _formatFilterPercent,
          onChanged: (v) => widget.onUpdateModifier(
            _copyModifier(m, flareGhostIntensity: v),
          ),
        ),
        TactileDialRow(
          label: FilterStackStrings.flareDispersionLabel,
          iconKind: DialParameterIconKind.chromaticAberration,
          value: m.flareSpectralDispersion.clamp(0.0, 1.0),
          min: 0.0,
          max: 1.0,
          step: FilterStackLayout.unitStep,
          defaultValue: FilterStackLayout.defaultFlareDispersion,
          formatted: _formatFilterPercent(m.flareSpectralDispersion),
          formatValue: _formatFilterPercent,
          onChanged: (v) => widget.onUpdateModifier(
            _copyModifier(m, flareSpectralDispersion: v),
          ),
        ),
        _buildOptionStrip<rust_optics.AnamorphicCoating>(
          selected: m.flareStreakTint,
          items: const <(rust_optics.AnamorphicCoating, String)>[
            (
              rust_optics.AnamorphicCoating.cookeBlue,
              FilterStackStrings.flareTintBlueLabel,
            ),
            (
              rust_optics.AnamorphicCoating.vintageAmber,
              FilterStackStrings.flareTintAmberLabel,
            ),
            (
              rust_optics.AnamorphicCoating.magentaSciFi,
              FilterStackStrings.flareTintMagentaLabel,
            ),
            (
              rust_optics.AnamorphicCoating.neutralWhite,
              FilterStackStrings.flareTintSilverLabel,
            ),
          ],
          onSelect: (t) =>
              widget.onUpdateModifier(_copyModifier(m, flareStreakTint: t)),
        ),
        _buildOptionStrip<rust_optics.ApertureBladeCount>(
          selected: m.flareApertureBlades,
          items: const <(rust_optics.ApertureBladeCount, String)>[
            (
              rust_optics.ApertureBladeCount.circular,
              FilterStackStrings.flareBladesCircularLabel,
            ),
            (
              rust_optics.ApertureBladeCount.five,
              FilterStackStrings.flareBlades5Label,
            ),
            (
              rust_optics.ApertureBladeCount.six,
              FilterStackStrings.flareBlades6Label,
            ),
            (
              rust_optics.ApertureBladeCount.seven,
              FilterStackStrings.flareBlades7Label,
            ),
            (
              rust_optics.ApertureBladeCount.eight,
              FilterStackStrings.flareBlades8Label,
            ),
            (
              rust_optics.ApertureBladeCount.nine,
              FilterStackStrings.flareBlades9Label,
            ),
          ],
          onSelect: (bl) => widget
              .onUpdateModifier(_copyModifier(m, flareApertureBlades: bl)),
        ),
      ],
    );
  }

  Widget _buildCustomCubeLutSubParams(
    FrbRecipeModifier m, {
    required ProviderContainer? container,
  }) {
    final studioState = container?.read(filmicStudioControllerProvider);
    final savedLuts = widget.savedCubeLuts ??
        studioState?.savedCubeLuts ??
        const <SavedCubeLutEntry>[];
    final activeLutId =
        widget.activeSavedCubeLutId ?? studioState?.activeSavedCubeLutId;
    final liveLutTitle =
        widget.activeCustomLutTitle ?? studioState?.customLutSummary?.title;
    final hasLoadedLut =
        (liveLutTitle != null && liveLutTitle.trim().isNotEmpty) ||
            (m.customLutPath != null && m.customLutPath!.trim().isNotEmpty);
    final displayTitle =
        (liveLutTitle != null && liveLutTitle.trim().isNotEmpty)
            ? liveLutTitle.trim()
            : (hasLoadedLut
                ? m.customLutTitle.trim()
                : FilterStackStrings.noCubeLutLoadedLabel);
    final VoidCallback? pickCallback = widget.onPickCubeLut ??
        (container == null
            ? null
            : () => unawaited(
                  container
                      .read(filmicStudioControllerProvider.notifier)
                      .pickAndBindCubeLutModifier(),
                ));
    final ValueChanged<SavedCubeLutEntry> selectSaved =
        widget.onSelectSavedCubeLut ??
            (entry) {
              if (container != null) {
                unawaited(
                  container
                      .read(filmicStudioControllerProvider.notifier)
                      .applySavedCubeLutToModifier(entry),
                );
              } else {
                widget.onUpdateModifier(
                  _copyModifier(
                    m,
                    customLutTitle: entry.title,
                    customLutPath: entry.id,
                  ),
                );
              }
            };

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Row(
          children: <Widget>[
            Expanded(
              child: Text(
                displayTitle,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: hasLoadedLut
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                ),
              ),
            ),
            Semantics(
              button: true,
              enabled: pickCallback != null,
              label: FilterStackStrings.importCubeLutTooltip,
              child: Tooltip(
                message: FilterStackStrings.importCubeLutTooltip,
                excludeFromSemantics: true,
                child: InkWell(
                  key: FilterStackKeys.importCubeLutButton,
                  canRequestFocus: false,
                  onTap: pickCallback,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minWidth: LayoutConstants.minTouchTargetSize,
                      minHeight: LayoutConstants.minTouchTargetSize,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space6,
                      ),
                      child: Center(
                        child: Text(
                          FilterStackStrings.importCubeLutLabel,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
        if (savedLuts.isNotEmpty)
          SizedBox(
            height: FilterStackLayout.stripHeight,
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: ListView.separated(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.only(right: LayoutConstants.space20),
                itemCount: savedLuts.length,
                separatorBuilder: (_, __) =>
                    const SizedBox(width: LayoutConstants.space6),
                itemBuilder: (context, idx) {
                  final entry = savedLuts[idx];
                  final selected = entry.id == activeLutId ||
                      entry.id == m.customLutPath ||
                      entry.filePath == m.customLutPath;
                  return Semantics(
                    button: true,
                    selected: selected,
                    label: entry.title,
                    child: InkWell(
                      key: FilterStackKeys.savedCubeLutChip(entry.id),
                      canRequestFocus: false,
                      onTap: () => selectSaved(entry),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minWidth: LayoutConstants.minTouchTargetSize,
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space4,
                          ),
                          child: Column(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: <Widget>[
                              Text(
                                entry.title,
                                style: FilmicTheme.microEngravedStyle.copyWith(
                                  color: selected
                                      ? FilmicColors.brassDialAccent
                                      : FilmicColors.seleniumSecondary,
                                  fontWeight: selected
                                      ? FontWeight.w700
                                      : FontWeight.w500,
                                ),
                              ),
                              const SizedBox(height: LayoutConstants.space2),
                              FilmicBrassTally(
                                isActive: selected,
                                width: FilterStackLayout.tallyWidth,
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
      ],
    );
  }
}
