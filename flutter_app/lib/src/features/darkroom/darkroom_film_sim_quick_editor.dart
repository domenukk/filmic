import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_action_pill.dart';
import 'darkroom_more_menu.dart';

typedef _LC = LayoutConstants;
typedef _SC = StringConstants;
typedef _FC = FilmicColors;
typedef _FT = FilmicTheme;

enum _DarkroomQuickFilterPreset {
  noGrain(
    spec: FilmicDarkroomStrings.darkroomQuickFilterNoGrainSpec,
    label: FilmicDarkroomStrings.darkroomQuickFilterNoGrainLabel,
    kind: ModifierKind.filmGrain,
  ),
  mist(
    spec: FilmicDarkroomStrings.darkroomQuickFilterMistSpec,
    label: FilmicDarkroomStrings.darkroomQuickFilterMistLabel,
    kind: ModifierKind.opticalMist,
  ),
  pushOne(
    spec: FilmicDarkroomStrings.darkroomQuickFilterPushSpec,
    label: FilmicDarkroomStrings.darkroomQuickFilterPushLabel,
    kind: ModifierKind.pushPull,
  ),
  border35mm(
    spec: FilmicDarkroomStrings.darkroomQuickFilterFrameSpec,
    label: FilmicDarkroomStrings.darkroomQuickFilterFrameLabel,
    kind: ModifierKind.printFrame,
  );

  const _DarkroomQuickFilterPreset({
    required this.spec,
    required this.label,
    required this.kind,
  });

  final String spec;
  final String label;
  final ModifierKind kind;
}

/// Compact Darkroom Film Simulation section (`S59.3`): displays the film stock
/// and recipe delta used on the selected photo or video, provides 1-tap inline
/// Film Stock quick switching, and toggles [DarkroomDeepLinkPanel] inline.
class DarkroomFilmSimQuickEditor extends StatefulWidget {
  const DarkroomFilmSimQuickEditor({
    super.key,
    required this.studioState,
    required this.controller,
    required this.selection,
    this.deepLinkController,
    this.onShareOrReportFailure,
    this.onShowError,
  });

  static const activeStockLabelKey =
      FilmicDarkroomKeys.darkroomInfoActiveStockLabel;
  static const recipeSummaryLabelKey =
      FilmicDarkroomKeys.darkroomInfoRecipeSummaryLabel;
  static const toggleDeepLinkButtonKey =
      FilmicDarkroomKeys.darkroomToggleDeeplinkButton;

  static Key stockPillKey(FilmStockId id) =>
      FilmicDarkroomKeys.stockPill(id.name);

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final RollItem selection;
  final TextEditingController? deepLinkController;
  final Future<void> Function(Future<bool> share, String failureMessage)?
  onShareOrReportFailure;
  final ValueChanged<String>? onShowError;

  @override
  State<DarkroomFilmSimQuickEditor> createState() =>
      _DarkroomFilmSimQuickEditorState();
}

class _DarkroomFilmSimQuickEditorState
    extends State<DarkroomFilmSimQuickEditor> {
  static const double _eps = 0.025;
  static const int _summaryMaxLines = 2, _multDec = 2;

  late bool _showDeepLinkPanel;
  TextEditingController? _fallbackCtrl;

  TextEditingController get _deepLinkCtrl =>
      widget.deepLinkController ?? (_fallbackCtrl ??= TextEditingController());

  @override
  void initState() {
    super.initState();
    _showDeepLinkPanel = widget.studioState.lastExportedBundle != null;
  }

  @override
  void didUpdateWidget(covariant DarkroomFilmSimQuickEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.studioState.lastExportedBundle != null &&
        oldWidget.studioState.lastExportedBundle == null) {
      _showDeepLinkPanel = true;
    }
  }

  @override
  void dispose() {
    _fallbackCtrl?.dispose();
    super.dispose();
  }

  FilmStockPreset _presetFor(FilmStockId id) {
    for (final p in widget.studioState.filmStockCatalog) {
      if (p.id == id) return p;
    }
    return widget.studioState.activeStockPreset;
  }

  static bool _matchesStockBase(FilmRecipe u, FilmRecipe b) =>
      (u.contrast - b.contrast).abs() <= _eps &&
      (u.saturation - b.saturation).abs() <= _eps &&
      (u.grainAmount - b.grainAmount).abs() <= _eps &&
      (u.halationAmount - b.halationAmount).abs() <= _eps &&
      (u.vignetteAmount - b.vignetteAmount).abs() <= _eps &&
      (u.vignetteMidpoint - b.vignetteMidpoint).abs() <= _eps &&
      (u.vignetteFeather - b.vignetteFeather).abs() <= _eps &&
      u.darkroomToner == b.darkroomToner &&
      u.crossProcessMode == b.crossProcessMode &&
      u.bleachBypassMode == b.bleachBypassMode &&
      u.infraredMode == b.infraredMode &&
      u.solarizationMode == b.solarizationMode &&
      u.filmFormatGauge == b.filmFormatGauge &&
      u.negativeScanInversion == b.negativeScanInversion &&
      (u.dirCouplerStrength - b.dirCouplerStrength).abs() <= _eps &&
      (u.splitShadowSaturation - b.splitShadowSaturation).abs() <= _eps &&
      (u.splitHighlightSaturation - b.splitHighlightSaturation).abs() <= _eps;

  static String _buildSummary(
    FilmStockPreset stock,
    FilmRecipe r,
    FilmPushPullStop pp,
  ) {
    final u = pp.removeFromRecipe(r), b = stock.recipe;
    if (_matchesStockBase(u, b) && pp == FilmPushPullStop.boxSpeed) {
      return b.explanation;
    }
    final tags = <String>[
      if (pp != FilmPushPullStop.boxSpeed) pp.label,
      if ((u.contrast - b.contrast).abs() > _eps)
        '${_SC.darkroomRecipeContrastPrefix}${r.contrast.toStringAsFixed(_multDec)}${_SC.hslMultiplierSuffix}',
      if ((u.saturation - b.saturation).abs() > _eps)
        '${_SC.darkroomRecipeSaturationPrefix}${r.saturation.toStringAsFixed(_multDec)}${_SC.hslMultiplierSuffix}',
      if ((u.grainAmount - b.grainAmount).abs() > _eps)
        '${_SC.darkroomRecipeGrainPrefix}${(r.grainAmount * _LC.percentScale).round()}${_SC.percentSuffix}',
      if ((u.halationAmount - b.halationAmount).abs() > _eps)
        '${_SC.darkroomRecipeHalationPrefix}${(r.halationAmount * _LC.percentScale).round()}${_SC.percentSuffix}',
      if (r.typedDarkroomToner != ChemicalTonerType.none)
        r.typedDarkroomToner.label,
      if (r.typedBleachBypassMode != BleachBypassMode.none)
        r.typedBleachBypassMode.label,
      if (r.typedInfraredMode != InfraredMode.none) r.typedInfraredMode.label,
      if (!r.typedFilmFormatGauge.isStockDefault) r.typedFilmFormatGauge.label,
      if (r.negativeScanInversion) _SC.chemistryNegativeScanLabel,
    ];
    final ex = r.explanation;
    if (ex.isNotEmpty && ex != b.explanation) {
      return tags.isEmpty
          ? ex
          : '${tags.join(_SC.readoutSeparator)}${_SC.readoutSeparator}$ex';
    }
    return tags.isNotEmpty
        ? tags.join(_SC.readoutSeparator)
        : (ex.isNotEmpty ? ex : _SC.darkroomStockDefaultLabel);
  }

  void _toggleDeepLink() {
    setState(() {
      final next = !_showDeepLinkPanel;
      _showDeepLinkPanel = next;
      final link = widget.studioState.lastExportedDeepLink;
      if (next &&
          _deepLinkCtrl.text.isEmpty &&
          link != null &&
          link.isNotEmpty) {
        _deepLinkCtrl.text = link;
      }
    });
  }

  Widget _buildHeaderRow(FilmStockPreset stock, List<FontFeature> tabular) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        _LC.space12,
        _LC.space2,
        _LC.space8,
        _LC.space2,
      ),
      child: Row(
        children: <Widget>[
          const FilmicBrandMarkVectorIcon(
            size: _LC.menuIconSize,
            color: _FC.seleniumSecondary,
          ),
          const SizedBox(width: _LC.space8),
          Expanded(
            child: Text(
              stock.name,
              key: DarkroomFilmSimQuickEditor.activeStockLabelKey,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: _FT.captionMonoStyle.copyWith(
                color: _FC.silverHalidePrimary,
                fontWeight: FontWeight.w600,
                fontFeatures: tabular,
              ),
            ),
          ),
          DarkroomActionPill(
            buttonKey: DarkroomFilmSimQuickEditor.toggleDeepLinkButtonKey,
            label: '',
            tooltip: _SC.darkroomMoreRecipeLinkLabel,
            isActive: _showDeepLinkPanel,
            iconWidget: RecipeLinkVectorIcon(
              size: _LC.menuIconSize,
              isActive: _showDeepLinkPanel,
              color: _showDeepLinkPanel
                  ? _FC.silverHalidePrimary
                  : _FC.seleniumSecondary,
            ),
            onTap: _toggleDeepLink,
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final (stock, recipe, pp) = switch (widget.selection) {
      PhotoRollItem(:final photo) => (
        photo.stockPreset,
        photo.recipeSnapshot,
        photo.pushPullStop,
      ),
      final VideoRollItem c => (
        _presetFor(c.stockId),
        c.recipeSnapshot,
        c.pushPullStop,
      ),
    };
    const tabular = <FontFeature>[FontFeature.tabularFigures()];
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildHeaderRow(stock, tabular),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: _LC.space12),
          child: Text(
            _buildSummary(stock, recipe, pp),
            key: DarkroomFilmSimQuickEditor.recipeSummaryLabelKey,
            maxLines: _summaryMaxLines,
            overflow: TextOverflow.ellipsis,
            style: _FT.captionMonoStyle.copyWith(
              color: _FC.seleniumSecondary,
              fontFeatures: tabular,
            ),
          ),
        ),
        if (_showDeepLinkPanel)
          DarkroomDeepLinkPanel(
            studioState: widget.studioState,
            controller: widget.controller,
            deepLinkController: _deepLinkCtrl,
            onShareOrReportFailure:
                widget.onShareOrReportFailure ?? (s, _) async => await s,
            onShowError: widget.onShowError ?? (_) {},
            padding: const EdgeInsets.fromLTRB(
              _LC.space12,
              _LC.space6,
              _LC.space12,
              _LC.space2,
            ),
          ),
        const SizedBox(height: _LC.space4),
        _buildStockStrip(stock.id),
        const SizedBox(height: _LC.space2),
        _buildQuickFilterStrip(stock: stock, recipe: recipe, pushPull: pp),
      ],
    );
  }

  List<FrbRecipeModifier> _effectiveEnabledModifiers() {
    if (widget.studioState.modifiersBypassed) {
      return const <FrbRecipeModifier>[];
    }
    if (widget.selection case PhotoRollItem(:final photo)) {
      final doc = photo.editDocument ?? widget.studioState.activeEditDocument;
      if (doc != null) {
        return doc.modifiers.where((m) => m.enabled).toList(growable: false);
      }
    }
    return widget.studioState.enabledModifiers;
  }

  bool _isQuickFilterActive({
    required _DarkroomQuickFilterPreset action,
    required FilmStockPreset stock,
    required FilmRecipe recipe,
    required FilmPushPullStop pushPull,
    required List<FrbRecipeModifier> modifiers,
  }) => switch (action) {
    _DarkroomQuickFilterPreset.noGrain =>
      modifiers.any(
            (m) =>
                m.kind == ModifierKind.filmGrain &&
                m.blendMode == ModifierBlendMode.stripToZero,
          ) ||
          (stock.recipe.grainAmount > _eps &&
              recipe.grainAmount <= _LC.floatComparisonEpsilon),
    _DarkroomQuickFilterPreset.mist =>
      modifiers.any(
            (m) =>
                m.kind == ModifierKind.opticalMist &&
                m.blendMode != ModifierBlendMode.stripToZero &&
                m.strength > _LC.floatComparisonEpsilon,
          ) ||
          recipe.opticalMistStrength > stock.recipe.opticalMistStrength + _eps,
    _DarkroomQuickFilterPreset.pushOne =>
      modifiers.any(
            (m) =>
                m.kind == ModifierKind.pushPull &&
                m.blendMode != ModifierBlendMode.stripToZero &&
                (m.pushPullStops - 1.0).abs() <= _eps,
          ) ||
          pushPull == FilmPushPullStop.push1,
    _DarkroomQuickFilterPreset.border35mm =>
      modifiers.any(
            (m) =>
                m.kind == ModifierKind.printFrame &&
                m.blendMode != ModifierBlendMode.stripToZero &&
                m.printFrameStyle != PhotoFrameStyle.none,
          ) ||
          (switch (widget.selection) {
            PhotoRollItem(:final photo) =>
              (photo.frameConfigOverride ??
                      widget.controller.effectivePhotoFrameConfig)
                  .isEnabled,
            VideoRollItem() => false,
          }),
  };

  Widget _buildQuickFilterStrip({
    required FilmStockPreset stock,
    required FilmRecipe recipe,
    required FilmPushPullStop pushPull,
  }) {
    final isVideoSelection = widget.selection is VideoRollItem;
    final quickActions = _DarkroomQuickFilterPreset.values
        .where((action) => !isVideoSelection || action.kind.supportsVideo)
        .toList(growable: false);
    final modifiers = _effectiveEnabledModifiers();
    final stacks = widget.studioState.savedFilterStacks;
    return HorizontalEdgeFadeMask(
      stops: _LC.horizontalEdgeFadeShaderStops,
      child: SizedBox(
        height: _LC.darkroomQuickFilterStripHeight,
        child: ListView(
          scrollDirection: Axis.horizontal,
          physics: const BouncingScrollPhysics(),
          padding: const EdgeInsets.only(left: _LC.space12, right: _LC.space24),
          children: <Widget>[
            for (final action in quickActions)
              _buildQuickFilterChip(
                action: action,
                isActive: _isQuickFilterActive(
                  action: action,
                  stock: stock,
                  recipe: recipe,
                  pushPull: pushPull,
                  modifiers: modifiers,
                ),
              ),
            for (final entry in stacks)
              Padding(
                padding: const EdgeInsets.only(right: _LC.space8),
                child: Semantics(
                  button: true,
                  label: entry.stack.name,
                  excludeSemantics: true,
                  child: InkWell(
                    canRequestFocus: false,
                    borderRadius: BorderRadius.circular(_LC.radiusMedium),
                    onTap: () => unawaited(
                      widget.controller.applySavedFilterStackToSelectedItem(
                        entry.stack,
                      ),
                    ),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minWidth: _LC.minTouchTargetSize,
                        minHeight: _LC.minTouchTargetSize,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: _LC.space6,
                        ),
                        child: Center(
                          child: FilmicTallyChoice(
                            isSelected: false,
                            child: Text(
                              entry.stack.name,
                              style: _FT.microEngravedStyle.copyWith(
                                color: _FC.seleniumSecondary,
                              ),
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
      ),
    );
  }

  Widget _buildQuickFilterChip({
    required _DarkroomQuickFilterPreset action,
    required bool isActive,
  }) {
    final fg = isActive ? _FC.brassDialAccent : _FC.seleniumSecondary;
    return Padding(
      padding: const EdgeInsets.only(right: _LC.space8),
      child: Semantics(
        button: true,
        toggled: isActive,
        label: action.label,
        excludeSemantics: true,
        child: InkWell(
          key: GradingToolsKeys.darkroomQuickFilter(action.spec),
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(_LC.radiusMedium),
          onTap: () => unawaited(
            widget.controller.applyInlineModifierSpecToSelectedItem(
              action.spec,
              undoLabel: action.label,
            ),
          ),
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: _LC.minTouchTargetSize,
              minHeight: _LC.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: _LC.space6),
              child: Center(
                child: FilmicTallyChoice(
                  isSelected: isActive,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      ModifierKindVectorIcon(
                        kind: action.kind,
                        size: _LC.darkroomQuickFilterIconSize,
                        color: fg,
                        isStripped:
                            action == _DarkroomQuickFilterPreset.noGrain &&
                            isActive,
                      ),
                      const SizedBox(width: _LC.space4),
                      Text(
                        action.label,
                        style: _FT.microEngravedStyle.copyWith(
                          color: fg,
                          fontWeight: isActive
                              ? FontWeight.w700
                              : FontWeight.w500,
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
    );
  }

  Widget _buildStockStrip(FilmStockId activeId) {
    final catalog = widget.studioState.filmStockCatalog;
    return HorizontalEdgeFadeMask(
      stops: LayoutConstants.horizontalEdgeFadeShaderStops,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.only(left: _LC.space12, right: _LC.space24),
        physics: const BouncingScrollPhysics(),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            for (var i = 0; i < catalog.length; i++) ...<Widget>[
              if (i > 0) const SizedBox(width: _LC.space4),
              _buildChoicePill(
                key: DarkroomFilmSimQuickEditor.stockPillKey(catalog[i].id),
                label: catalog[i].name,
                selected: catalog[i].id == activeId,
                onTap: () => unawaited(
                  widget.controller.applyQuickFilmStockToSelectedItem(
                    catalog[i].id,
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildChoicePill({
    required Key key,
    required String label,
    required bool selected,
    required VoidCallback onTap,
    bool expandWidth = false,
  }) {
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      excludeSemantics: true,
      onTap: onTap,
      child: InkWell(
        key: key,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(_LC.radiusMedium),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: _LC.minTouchTargetSize),
          child: Align(
            widthFactor: expandWidth ? null : _LC.unscaledCropFactor,
            heightFactor: _LC.unscaledCropFactor,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: _LC.space6,
                vertical: _LC.space4,
              ),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: FilmicTallyChoice(
                  isSelected: selected,
                  child: FilmicTallyChoice.text(label, isSelected: selected),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
