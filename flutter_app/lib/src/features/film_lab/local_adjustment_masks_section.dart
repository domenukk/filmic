import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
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
import 'tone_curve_canvas.dart';

/// Non-destructive local adjustment layers (`Magic`, `Sky`, `Skin`, `Linear`,
/// `Radial`, `Luma`) embedded in `ToneCurvesPanel`.
class LocalAdjustmentMasksSection extends StatelessWidget {
  const LocalAdjustmentMasksSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.toolNotifier,
  });

  static const double _localEvStep = 0.05;
  static const double _unitStep = 0.02;

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;

  static FilmLabCanvasToolMode _canvasModeForKind(LocalMaskKind kind) =>
      switch (kind) {
        LocalMaskKind.magicSelect => FilmLabCanvasToolMode.magicMaskSeed,
        LocalMaskKind.linearGradient => FilmLabCanvasToolMode.linearGradient,
        LocalMaskKind.radialGradient => FilmLabCanvasToolMode.radialGradient,
        LocalMaskKind.skyAuto ||
        LocalMaskKind.skinAuto ||
        LocalMaskKind.lumaRange => FilmLabCanvasToolMode.none,
      };

  void _addMaskOfKind(
    LocalMaskKind kind,
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    final layers = List<LocalAdjustmentLayer>.of(recipe.localLayers);
    final newLayer = LocalAdjustmentLayerCopyX.defaultForKind(kind);
    final int targetIdx;
    if (layers.length < GradingToolsBounds.maxLocalAdjustmentLayers) {
      layers.add(newLayer);
      targetIdx = layers.length - 1;
    } else {
      targetIdx = toolState.selectedMaskIndex.clamp(0, layers.length - 1);
      layers[targetIdx] = newLayer;
    }
    notifier.value = toolState.copyWith(
      selectedMaskIndex: targetIdx,
      mode: _canvasModeForKind(kind),
      magicSeedPositive: true,
      clearSelectedSpotIndex: true,
    );
    onUpdateRecipe(recipe.copyWith(localLayers: layers));
  }

  void _updateSelectedLayer(
    int selectedIdx,
    LocalAdjustmentLayer Function(LocalAdjustmentLayer) transform,
  ) {
    final layers = List<LocalAdjustmentLayer>.of(recipe.localLayers);
    if (selectedIdx < 0 || selectedIdx >= layers.length) {
      return;
    }
    layers[selectedIdx] = transform(layers[selectedIdx]);
    onUpdateRecipe(recipe.copyWith(localLayers: layers));
  }

  void _deleteLayerAt(
    int idx,
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    final layers = List<LocalAdjustmentLayer>.of(recipe.localLayers);
    if (idx < 0 || idx >= layers.length) {
      return;
    }
    layers.removeAt(idx);
    final nextIdx = layers.isEmpty
        ? 0
        : toolState.selectedMaskIndex.clamp(0, layers.length - 1);
    final shouldClearCanvas =
        layers.isEmpty ||
        toolState.mode == FilmLabCanvasToolMode.magicMaskSeed ||
        toolState.mode == FilmLabCanvasToolMode.linearGradient ||
        toolState.mode == FilmLabCanvasToolMode.radialGradient;
    notifier.value = toolState.copyWith(
      selectedMaskIndex: nextIdx,
      mode: shouldClearCanvas ? FilmLabCanvasToolMode.none : toolState.mode,
    );
    onUpdateRecipe(recipe.copyWith(localLayers: layers));
  }

  @override
  Widget build(BuildContext context) {
    final notifier = toolNotifier ?? filmLabCanvasToolNotifier;
    return ValueListenableBuilder<FilmLabCanvasToolState>(
      valueListenable: notifier,
      builder: (context, toolState, _) {
        final layers = recipe.localLayers;
        final activeIdx = layers.isEmpty
            ? null
            : toolState.selectedMaskIndex.clamp(0, layers.length - 1);
        final activeLayer = activeIdx != null ? layers[activeIdx] : null;

        return Column(
          key: GradingToolsKeys.localMasksSection,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            _buildHeaderRow(layers.length),
            _buildAddMaskStrip(notifier, toolState),
            if (activeLayer != null && activeIdx != null) ...<Widget>[
              const SizedBox(height: LayoutConstants.space4),
              _buildActiveLayerTabs(layers, activeIdx, notifier, toolState),
              _buildLayerToolbar(activeLayer, activeIdx, notifier, toolState),
              if (activeLayer.kind == LocalMaskKind.magicSelect &&
                  activeLayer.seeds.isEmpty)
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    LayoutConstants.space12,
                    LayoutConstants.space2,
                    LayoutConstants.space12,
                    LayoutConstants.space4,
                  ),
                  child: Text(
                    GradingToolsStrings.emptyMagicSeedsHint,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              _buildActiveLayerDials(activeLayer, activeIdx),
            ],
          ],
        );
      },
    );
  }

  Widget _buildHeaderRow(int count) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space12,
        LayoutConstants.space4,
      ),
      child: Row(
        children: <Widget>[
          Flexible(
            child: Text(
              GradingToolsStrings.localMasksHeader,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.seleniumSecondary,
                letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (count > 0) ...<Widget>[
            const SizedBox(width: LayoutConstants.space6),
            Text(
              '$count/${GradingToolsBounds.maxLocalAdjustmentLayers}',
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.brassDialAccent,
                fontWeight: FontWeight.w700,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildAddMaskStrip(
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    return HorizontalEdgeFadeMask(
      stops: const <double>[0.0, 0.03, 0.89, 1.0],
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        physics: const BouncingScrollPhysics(),
        padding: const EdgeInsets.fromLTRB(
          LayoutConstants.space12,
          LayoutConstants.space2,
          LayoutConstants.space24,
          LayoutConstants.space2,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            for (var i = 0; i < LocalMaskKind.values.length; i++) ...<Widget>[
              if (i > 0) const SizedBox(width: LayoutConstants.space8),
              _buildAddKindButton(LocalMaskKind.values[i], notifier, toolState),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildAddKindButton(
    LocalMaskKind kind,
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    return Semantics(
      button: true,
      label: 'Add ${kind.shortLabel} mask',
      child: InkWell(
        key: GradingToolsKeys.localMaskAddKind(kind.name),
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () => _addMaskOfKind(kind, notifier, toolState),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
              vertical: LayoutConstants.space6,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                LocalMaskKindVectorIcon(
                  kind: kind,
                  size: LayoutConstants.inlineIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
                const SizedBox(width: LayoutConstants.space4),
                Text(
                  kind.shortLabel,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildActiveLayerTabs(
    List<LocalAdjustmentLayer> layers,
    int activeIdx,
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    return HorizontalEdgeFadeMask(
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
            for (var i = 0; i < layers.length; i++) ...<Widget>[
              if (i > 0) const SizedBox(width: LayoutConstants.space8),
              _buildLayerChip(
                index: i,
                layer: layers[i],
                isSelected: i == activeIdx,
                notifier: notifier,
                toolState: toolState,
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildLayerChip({
    required int index,
    required LocalAdjustmentLayer layer,
    required bool isSelected,
    required ValueNotifier<FilmLabCanvasToolState> notifier,
    required FilmLabCanvasToolState toolState,
  }) {
    final label = '${index + 1} · ${layer.kind.shortLabel}';
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        InkWell(
          key: GradingToolsKeys.localMaskLayerChip(index),
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: () {
            final keepOverlayMode =
                layer.kind.hasCanvasOverlayTool &&
                (toolState.mode == FilmLabCanvasToolMode.magicMaskSeed ||
                    toolState.mode == FilmLabCanvasToolMode.linearGradient ||
                    toolState.mode == FilmLabCanvasToolMode.radialGradient);
            notifier.value = toolState.copyWith(
              selectedMaskIndex: index,
              mode: keepOverlayMode
                  ? _canvasModeForKind(layer.kind)
                  : (layer.kind.hasCanvasOverlayTool
                        ? toolState.mode
                        : FilmLabCanvasToolMode.none),
            );
          },
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space6,
              ),
              child: Center(
                child: Opacity(
                  opacity: layer.enabled ? 1.0 : 0.45,
                  child: FilmicTallyChoice(
                    isSelected: isSelected,
                    child: FilmicTallyChoice.text(
                      label,
                      isSelected: isSelected,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        Semantics(
          button: true,
          label: '${FilmicFilmLabStrings.stocksDeletePresetLabel} $label',
          excludeSemantics: true,
          child: Tooltip(
            message: '${FilmicFilmLabStrings.stocksDeletePresetLabel} $label',
            excludeFromSemantics: true,
            child: InkWell(
              key: GradingToolsKeys.localMaskLayerDelete(index),
              canRequestFocus: false,
              customBorder: const CircleBorder(),
              onTap: () => _deleteLayerAt(index, notifier, toolState),
              child: const SizedBox.square(
                dimension: LayoutConstants.minTouchTargetSize,
                child: Center(
                  child: HudAuxiliaryVectorIcon(
                    kind: HudAuxiliaryVectorKind.close,
                    size: LayoutConstants.inlineIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildLayerToolbar(
    LocalAdjustmentLayer layer,
    int activeIdx,
    ValueNotifier<FilmLabCanvasToolState> notifier,
    FilmLabCanvasToolState toolState,
  ) {
    final targetMode = _canvasModeForKind(layer.kind);
    final isEditingCanvas =
        targetMode != FilmLabCanvasToolMode.none &&
        toolState.mode == targetMode;

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space12),
      child: Wrap(
        spacing: LayoutConstants.space8,
        runSpacing: LayoutConstants.space2,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: <Widget>[
          if (layer.kind.hasCanvasOverlayTool)
            InkWell(
              key: GradingToolsKeys.localMaskCanvasEditButton,
              canRequestFocus: false,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: () => notifier.value = toolState.copyWith(
                selectedMaskIndex: activeIdx,
                mode: isEditingCanvas ? FilmLabCanvasToolMode.none : targetMode,
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      LocalMaskKindVectorIcon(
                        kind: layer.kind,
                        size: LayoutConstants.inlineIconSize,
                        color: isEditingCanvas
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.seleniumSecondary,
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      Text(
                        isEditingCanvas
                            ? GradingToolsStrings.editingOnPhotoLabel
                            : GradingToolsStrings.editOnPhotoLabel,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: isEditingCanvas
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.seleniumSecondary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          InkWell(
            key: GradingToolsKeys.localMaskOverlayToggle,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(showMaskOverlay: !l.showMaskOverlay),
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: LayoutConstants.space6,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    RangeMaskEyeVectorIcon(
                      size: LayoutConstants.inlineIconSize,
                      isActive: layer.showMaskOverlay,
                      color: layer.showMaskOverlay
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.seleniumSecondary,
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    Text(
                      GradingToolsStrings.showMaskLabel,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: layer.showMaskOverlay
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
          InkWell(
            key: GradingToolsKeys.localMaskInvertToggle,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(invert: !l.invert),
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: LayoutConstants.space6,
                ),
                child: Center(
                  widthFactor: 1.0,
                  child: FilmicTallyChoice(
                    isSelected: layer.invert,
                    child: FilmicTallyChoice.text(
                      GradingToolsStrings.invertMaskLabel,
                      isSelected: layer.invert,
                    ),
                  ),
                ),
              ),
            ),
          ),
          InkWell(
            key: GradingToolsKeys.localMaskEnabledToggle,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(enabled: !l.enabled),
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: LayoutConstants.space6,
                ),
                child: Center(
                  widthFactor: 1.0,
                  child: FilmicTallyChoice(
                    isSelected: layer.enabled,
                    child: FilmicTallyChoice.text(
                      layer.enabled
                          ? GradingToolsStrings.layerEnabledOnLabel
                          : GradingToolsStrings.layerEnabledOffLabel,
                      isSelected: layer.enabled,
                    ),
                  ),
                ),
              ),
            ),
          ),
          if (layer.hasAnyGradingDelta)
            InkWell(
              key: GradingToolsKeys.localMaskResetDialsButton,
              canRequestFocus: false,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: () => _updateSelectedLayer(
                activeIdx,
                (l) => l.copyWith(
                  exposureEv: 0.0,
                  contrast: 0.0,
                  highlights: 0.0,
                  shadows: 0.0,
                  tempShift: 0.0,
                  tintShift: 0.0,
                  saturation: 0.0,
                  clarity: 0.0,
                  dehaze: 0.0,
                  opacity: 1.0,
                ),
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Center(
                    widthFactor: 1.0,
                    child: Text(
                      GradingToolsStrings.resetLayerLabel,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          if (layer.kind == LocalMaskKind.magicSelect && layer.seeds.isNotEmpty)
            InkWell(
              key: GradingToolsKeys.localMaskClearSeedsButton,
              canRequestFocus: false,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: () => _updateSelectedLayer(
                activeIdx,
                (l) => l.copyWith(seeds: const <MagicMaskSeed>[]),
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Center(
                    widthFactor: 1.0,
                    child: Text(
                      GradingToolsStrings.clearSeedsLabel,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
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

  Widget _buildLocalDial({
    required Key dialKey,
    required String label,
    required DialParameterIconKind iconKind,
    required double value,
    required double min,
    required double max,
    required double defaultValue,
    required String formatted,
    required ValueChanged<double> onChanged,
    double step = _unitStep,
  }) {
    final isEdited =
        (value - defaultValue).abs() >
        LayoutConstants.fineFloatComparisonEpsilon;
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
        accentColor: isEdited
            ? FilmicColors.brassDialAccent
            : FilmicColors.silverHalidePrimary,
        formatted: formatted,
        onChanged: onChanged,
      ),
    );
  }

  Widget _buildActiveLayerDials(LocalAdjustmentLayer layer, int activeIdx) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (layer.kind.usesSelectivity)
          _buildLocalDial(
            dialKey: GradingToolsKeys.localMaskSelectivityDial,
            label: GradingToolsStrings.maskSelectivityLabel,
            iconKind: DialParameterIconKind.sharpening,
            value: layer.selectivity,
            min: GradingToolsBounds.minLocalSelectivity,
            max: 1.0,
            defaultValue: GradingToolsBounds.defaultLocalSelectivity,
            formatted: DialReadoutFormat.percent(layer.selectivity),
            onChanged: (v) => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(selectivity: v),
            ),
          ),
        if (layer.kind == LocalMaskKind.lumaRange) ...<Widget>[
          _buildLocalDial(
            dialKey: GradingToolsKeys.localMaskLumaMinDial,
            label: GradingToolsStrings.maskLumaMinLabel,
            iconKind: DialParameterIconKind.shadow,
            value: layer.lumaMin,
            min: 0.0,
            max: 1.0,
            defaultValue: 0.55,
            formatted: DialReadoutFormat.percent(layer.lumaMin),
            onChanged: (v) => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(
                lumaMin: v,
                lumaMax: l.lumaMax < v ? v : l.lumaMax,
              ),
            ),
          ),
          _buildLocalDial(
            dialKey: GradingToolsKeys.localMaskLumaMaxDial,
            label: GradingToolsStrings.maskLumaMaxLabel,
            iconKind: DialParameterIconKind.headroom,
            value: layer.lumaMax,
            min: 0.0,
            max: 1.0,
            defaultValue: 1.0,
            formatted: DialReadoutFormat.percent(layer.lumaMax),
            onChanged: (v) => _updateSelectedLayer(
              activeIdx,
              (l) => l.copyWith(
                lumaMax: v,
                lumaMin: l.lumaMin > v ? v : l.lumaMin,
              ),
            ),
          ),
        ],
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskFeatherDial,
          label: GradingToolsStrings.maskFeatherLabel,
          iconKind: DialParameterIconKind.vignette,
          value: layer.feather,
          min: GradingToolsBounds.minLocalFeather,
          max: 1.0,
          defaultValue: GradingToolsBounds.defaultLocalFeather,
          formatted: DialReadoutFormat.percent(layer.feather),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(feather: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskExposureDial,
          label: GradingToolsStrings.localExposureLabel,
          iconKind: DialParameterIconKind.exposure,
          value: layer.exposureEv,
          min: -GradingToolsBounds.maxLocalExposureEv,
          max: GradingToolsBounds.maxLocalExposureEv,
          step: _localEvStep,
          defaultValue: 0.0,
          formatted: AppConstants.formatSignedEv(layer.exposureEv),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(exposureEv: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskContrastDial,
          label: GradingToolsStrings.localContrastLabel,
          iconKind: DialParameterIconKind.contrast,
          value: layer.contrast,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.contrast),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(contrast: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskHighlightsDial,
          label: GradingToolsStrings.localHighlightsLabel,
          iconKind: DialParameterIconKind.headroom,
          value: layer.highlights,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.highlights),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(highlights: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskShadowsDial,
          label: GradingToolsStrings.localShadowsLabel,
          iconKind: DialParameterIconKind.shadow,
          value: layer.shadows,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.shadows),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(shadows: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskTempDial,
          label: GradingToolsStrings.localTempLabel,
          iconKind: DialParameterIconKind.temperature,
          value: layer.tempShift,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.tempShift),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(tempShift: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskTintDial,
          label: GradingToolsStrings.localTintLabel,
          iconKind: DialParameterIconKind.hueWheel,
          value: layer.tintShift,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.tintShift),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(tintShift: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskSaturationDial,
          label: GradingToolsStrings.localSaturationLabel,
          iconKind: DialParameterIconKind.saturation,
          value: layer.saturation,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.saturation),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(saturation: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskClarityDial,
          label: GradingToolsStrings.localClarityLabel,
          iconKind: DialParameterIconKind.clarity,
          value: layer.clarity,
          min: -1.0,
          max: 1.0,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.clarity),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(clarity: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskDehazeDial,
          label: GradingToolsStrings.localDehazeLabel,
          iconKind: DialParameterIconKind.dehaze,
          value: layer.dehaze,
          min: GradingToolsBounds.minLocalDehaze,
          max: GradingToolsBounds.maxLocalDehaze,
          defaultValue: 0.0,
          formatted: DialReadoutFormat.signedPercent(layer.dehaze),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(dehaze: v)),
        ),
        _buildLocalDial(
          dialKey: GradingToolsKeys.localMaskOpacityDial,
          label: GradingToolsStrings.maskOpacityLabel,
          iconKind: DialParameterIconKind.vignette,
          value: layer.opacity,
          min: 0.0,
          max: 1.0,
          defaultValue: 1.0,
          formatted: DialReadoutFormat.percent(layer.opacity),
          onChanged: (v) =>
              _updateSelectedLayer(activeIdx, (l) => l.copyWith(opacity: v)),
        ),
      ],
    );
  }
}
