import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filter_stack_constants.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/color_science/bleach_bypass.dart';
import '../../rust/color_science/cross_processing.dart';
import '../../rust/color_science/diffusion_psf.dart';
import '../../rust/color_science/infrared.dart';
import '../../rust/color_science/solarization.dart';
import '../../rust/color_science/spectral_filter.dart';
import '../../rust/color_science/toning.dart';
import '../../rust/optics/types.dart' as rust_optics;
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../../state/filmic_controller.dart';
import '../dials/tactile_dial_row.dart';

part 'filter_stack_save_dialog.dart';
part 'filter_stack_subparams.dart';

/// Zero-pill sleek monochrome vector **Modifier Rack** for Layer-3 stackable filters
/// (`+` add to stock / `=` override stock / slashed-circle remove from stock).
class FilterStackPanel extends StatefulWidget {
  const FilterStackPanel({
    super.key,
    required this.modifiers,
    required this.savedStacks,
    required this.isRollStockLocked,
    required this.isEditingVideo,
    this.isEditing10BitLogVideo,
    required this.onToggleOrAddKind,
    required this.onToggleModifier,
    required this.onChangeStrength,
    required this.onCycleBlendMode,
    required this.onUpdateModifier,
    required this.onRemoveModifier,
    required this.onClearAll,
    required this.onApplySavedStack,
    this.onSaveStackPressed,
    this.onReorderModifier,
    this.onPickCubeLut,
    this.onSelectSavedCubeLut,
    this.savedCubeLuts,
    this.activeSavedCubeLutId,
    this.activeCustomLutTitle,
    this.showHeaderLabel = true,
  });

  static const Key panelKey = GradingToolsKeys.filterStackPanel;
  static const Key saveStackButtonKey = GradingToolsKeys.filterStackSaveButton;
  static const Key clearAllButtonKey = GradingToolsKeys.filterStackClearButton;

  static Key railIconKey(ModifierKind kind) =>
      GradingToolsKeys.filterRailIcon(kind.name);
  static Key rowKey(ModifierKind kind) => GradingToolsKeys.filterRow(kind.name);
  static Key toggleButtonKey(ModifierKind kind) =>
      GradingToolsKeys.filterToggleButton(kind.name);
  static Key blendModeButtonKey(ModifierKind kind) =>
      GradingToolsKeys.filterBlendModeButton(kind.name);
  static Key removeButtonKey(ModifierKind kind) =>
      GradingToolsKeys.filterRemoveButton(kind.name);
  static Key expandButtonKey(ModifierKind kind) =>
      FilterStackKeys.expandButton(kind.name);
  static Key moveUpButtonKey(ModifierKind kind) =>
      FilterStackKeys.moveUpButton(kind.name);
  static Key moveDownButtonKey(ModifierKind kind) =>
      FilterStackKeys.moveDownButton(kind.name);

  final List<FrbRecipeModifier> modifiers;
  final List<SavedFilterStackEntry> savedStacks;
  final bool isRollStockLocked;
  final bool isEditingVideo;
  final bool? isEditing10BitLogVideo;
  final ValueChanged<ModifierKind> onToggleOrAddKind;
  final ValueChanged<BigInt> onToggleModifier;
  final void Function(BigInt id, double strength) onChangeStrength;
  final ValueChanged<BigInt> onCycleBlendMode;
  final ValueChanged<FrbRecipeModifier> onUpdateModifier;
  final ValueChanged<BigInt> onRemoveModifier;
  final VoidCallback onClearAll;
  final ValueChanged<FrbSavedFilterStackDocument> onApplySavedStack;
  final VoidCallback? onSaveStackPressed;
  final void Function(int oldIndex, int newIndex)? onReorderModifier;
  final VoidCallback? onPickCubeLut;
  final ValueChanged<SavedCubeLutEntry>? onSelectSavedCubeLut;
  final List<SavedCubeLutEntry>? savedCubeLuts;
  final String? activeSavedCubeLutId;
  final String? activeCustomLutTitle;
  final bool showHeaderLabel;

  @override
  State<FilterStackPanel> createState() => _FilterStackPanelState();
}

class _FilterStackPanelState extends State<FilterStackPanel> {
  final Set<BigInt> _expandedRows = <BigInt>{};

  static bool _hasProviderScope(BuildContext context) =>
      context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
          null ||
      context.findAncestorWidgetOfExactType<ProviderScope>() != null;

  ProviderContainer? _containerOrNull(BuildContext context) =>
      _hasProviderScope(context)
          ? ProviderScope.containerOf(context, listen: false)
          : null;

  FrbRecipeModifier? _findKind(ModifierKind kind) {
    for (final m in widget.modifiers) {
      if (m.kind == kind) {
        return m;
      }
    }
    return null;
  }

  bool _isSavedStackApplied(FrbSavedFilterStackDocument stack) {
    final stackMods = stack.modifiers;
    if (stackMods.isEmpty || stackMods.length != widget.modifiers.length) {
      return false;
    }
    for (var i = 0; i < stackMods.length; i++) {
      final a = stackMods[i];
      final b = widget.modifiers[i];
      if (a.kind != b.kind ||
          a.enabled != b.enabled ||
          a.blendMode != b.blendMode ||
          (a.strength - b.strength).abs() >
              LayoutConstants.fineFloatComparisonEpsilon) {
        return false;
      }
    }
    return true;
  }

  void Function(int oldIndex, int newIndex)? _resolveReorderCallback(
    ProviderContainer? container,
  ) {
    if (widget.onReorderModifier != null) {
      return widget.onReorderModifier;
    }
    if (container == null) {
      return null;
    }
    return (oldIndex, newIndex) => container
        .read(filmicStudioControllerProvider.notifier)
        .reorderModifier(oldIndex, newIndex);
  }

  @override
  Widget build(BuildContext context) {
    final container = _containerOrNull(context);
    final reorderCallback = _resolveReorderCallback(container);
    final is10BitLogVideo = widget.isEditing10BitLogVideo ??
        (widget.isEditingVideo &&
            (container
                    ?.read(filmicStudioControllerProvider)
                    .selectedVideoClip
                    ?.is10BitLog ??
                false));
    final isEditingSdrVideo = widget.isEditingVideo && !is10BitLogVideo;
    final visibleKinds = ModifierKindPresentationX.catalogOrder
        .where(
          (k) =>
              (!widget.isEditingVideo || k.supportsVideo) &&
              (!isEditingSdrVideo || k != ModifierKind.denoise),
        )
        .toList(growable: false);
    final activeCount = widget.modifiers.where((m) => m.enabled).length;
    final hasHeaderActions = widget.modifiers.isNotEmpty;
    final showHeaderRow = widget.showHeaderLabel || hasHeaderActions;
    final headerTitle = activeCount > 0
        ? '${GradingToolsStrings.filterStackHeader}${FilterStackStrings.activeCountSeparator}$activeCount'
        : GradingToolsStrings.filterStackHeader;

    return Column(
      key: FilterStackPanel.panelKey,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (showHeaderRow)
          Padding(
            padding: const EdgeInsets.fromLTRB(
              LayoutConstants.space12,
              LayoutConstants.space4,
              LayoutConstants.space8,
              LayoutConstants.space2,
            ),
            child: Row(
              children: <Widget>[
                if (widget.showHeaderLabel)
                  Text(
                    headerTitle,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
                const Spacer(),
                if (widget.onSaveStackPressed != null &&
                    widget.modifiers.isNotEmpty)
                  Semantics(
                    button: true,
                    label: GradingToolsStrings.filterStackSaveTooltip,
                    onTap: widget.onSaveStackPressed,
                    excludeSemantics: true,
                    child: Tooltip(
                      message: GradingToolsStrings.filterStackSaveTooltip,
                      excludeFromSemantics: true,
                      child: InkWell(
                        key: FilterStackPanel.saveStackButtonKey,
                        canRequestFocus: false,
                        onTap: widget.onSaveStackPressed,
                        child: const SizedBox(
                          width: LayoutConstants.minTouchTargetSize,
                          height: LayoutConstants.minTouchTargetSize,
                          child: Center(
                            child: BookmarkPlusVectorIcon(
                              size: LayoutConstants.settingsIconSize,
                              color: FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                if (widget.modifiers.isNotEmpty)
                  Semantics(
                    button: true,
                    label: GradingToolsStrings.filterStackResetTooltip,
                    onTap: widget.onClearAll,
                    excludeSemantics: true,
                    child: Tooltip(
                      message: GradingToolsStrings.filterStackResetTooltip,
                      excludeFromSemantics: true,
                      child: InkWell(
                        key: FilterStackPanel.clearAllButtonKey,
                        canRequestFocus: false,
                        onTap: widget.onClearAll,
                        child: const SizedBox(
                          width: LayoutConstants.minTouchTargetSize,
                          height: LayoutConstants.minTouchTargetSize,
                          child: Center(
                            child: ResetRecipeVectorIcon(
                              size: LayoutConstants.inlineIconSize,
                              color: FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        SizedBox(
          height: FilterStackLayout.railHeight,
          child: HorizontalEdgeFadeMask(
            stops: LayoutConstants.horizontalEdgeFadeShaderStops,
            child: ListView.builder(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.only(
                left: LayoutConstants.space8,
                right: LayoutConstants.space24,
              ),
              itemCount: visibleKinds.length,
              itemBuilder: (context, index) =>
                  _buildRailItem(visibleKinds[index]),
            ),
          ),
        ),
        if (widget.savedStacks.isNotEmpty) ...<Widget>[
          const Divider(
            height: LayoutConstants.fineHairlineThickness,
            color: FilmicColors.subtleRule,
          ),
          SizedBox(
            height: FilterStackLayout.stripHeight,
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: ListView.separated(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.only(
                  left: LayoutConstants.space12,
                  right: LayoutConstants.space24,
                ),
                itemCount: widget.savedStacks.length,
                separatorBuilder: (_, __) =>
                    const SizedBox(width: LayoutConstants.space8),
                itemBuilder: (context, index) {
                  final entry = widget.savedStacks[index];
                  final applied = _isSavedStackApplied(entry.stack);
                  return Semantics(
                    button: true,
                    selected: applied,
                    label: entry.stack.name,
                    child: InkWell(
                      key: FilterStackKeys.savedStackChip(index),
                      canRequestFocus: false,
                      onTap: () => widget.onApplySavedStack(entry.stack),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minWidth: LayoutConstants.minTouchTargetSize,
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space4,
                          ),
                          child: Center(
                            child: Text(
                              entry.stack.name,
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: applied
                                    ? FilmicColors.brassDialAccent
                                    : FilmicColors.seleniumSecondary,
                                fontWeight:
                                    applied ? FontWeight.w700 : FontWeight.w500,
                              ),
                            ),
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
        if (widget.modifiers.isNotEmpty) ...<Widget>[
          const Divider(
            height: LayoutConstants.fineHairlineThickness,
            color: FilmicColors.subtleRule,
          ),
          for (var i = 0; i < widget.modifiers.length; i++) ...<Widget>[
            if (i > 0)
              const Divider(
                height: LayoutConstants.fineHairlineThickness,
                color: FilmicColors.subtleRule,
              ),
            _buildActiveModifierRow(
              widget.modifiers[i],
              index: i,
              totalCount: widget.modifiers.length,
              onReorder: reorderCallback,
              container: container,
            ),
          ],
        ],
      ],
    );
  }

  Widget _buildRailItem(ModifierKind kind) {
    final existing = _findKind(kind);
    final isActive = existing != null && existing.enabled;
    final isLocked = widget.isRollStockLocked && !kind.allowedWhileRollLocked;
    final isStripped =
        existing != null && existing.blendMode == ModifierBlendMode.stripToZero;
    final isBypassed = isLocked || (existing != null && !existing.enabled);
    final tooltipText = isLocked
        ? '${kind.shortLabel}${FilterStackStrings.activeCountSeparator}${GradingToolsStrings.filterStackRollLockedTooltip}'
        : kind.shortLabel;

    return Semantics(
      button: true,
      selected: isActive,
      label: tooltipText,
      child: Tooltip(
        message: tooltipText,
        excludeFromSemantics: true,
        child: InkWell(
          key: FilterStackPanel.railIconKey(kind),
          canRequestFocus: false,
          onTap: isLocked ? null : () => widget.onToggleOrAddKind(kind),
          child: SizedBox(
            width: FilterStackLayout.railItemWidth,
            height: FilterStackLayout.railHeight,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Stack(
                  clipBehavior: Clip.none,
                  children: <Widget>[
                    ModifierKindVectorIcon(
                      kind: kind,
                      size: LayoutConstants.toolbarIconSize,
                      color: isActive
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.seleniumSecondary,
                      isStripped: isStripped,
                      isBypassed: isBypassed,
                    ),
                    if (isLocked)
                      const Positioned(
                        right: FilterStackLayout.railLockOffsetRight,
                        top: FilterStackLayout.railLockOffsetTop,
                        child: RollLockMicroVectorIcon(
                          size: FilterStackLayout.railLockBadgeSize,
                        ),
                      ),
                  ],
                ),
                const SizedBox(height: LayoutConstants.space2),
                Text(
                  kind.shortLabel,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    fontSize: FilterStackLayout.railLabelFontSize,
                    color: isActive
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
                const SizedBox(height: LayoutConstants.space2),
                FilmicBrassTally(
                  isActive: isActive,
                  width: FilterStackLayout.tallyWidth,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  bool _hasSubParams(ModifierKind kind) => switch (kind) {
        ModifierKind.filmGrain ||
        ModifierKind.opticalMist ||
        ModifierKind.halation ||
        ModifierKind.paperToner ||
        ModifierKind.crossProcess ||
        ModifierKind.spectralGlass ||
        ModifierKind.monoContrastGlass ||
        ModifierKind.infrared ||
        ModifierKind.lensFlare ||
        ModifierKind.solarization ||
        ModifierKind.denoise ||
        ModifierKind.printFrame ||
        ModifierKind.customCubeLut =>
          true,
        ModifierKind.bleachBypass ||
        ModifierKind.pushPull ||
        ModifierKind.glassDiffusion ||
        ModifierKind.lightLeak ||
        ModifierKind.vignette ||
        ModifierKind.clarity ||
        ModifierKind.dehaze =>
          false,
      };

  Widget _buildActiveModifierRow(
    FrbRecipeModifier m, {
    required int index,
    required int totalCount,
    required void Function(int oldIndex, int newIndex)? onReorder,
    required ProviderContainer? container,
  }) {
    final isLocked = widget.isRollStockLocked && !m.allowedWhileRollLocked;
    final isStripped = m.blendMode == ModifierBlendMode.stripToZero;
    final hasSub = _hasSubParams(m.kind);
    final isExpanded = _expandedRows.contains(m.id);
    final canMoveUp = !isLocked && onReorder != null && index > 0;
    final canMoveDown =
        !isLocked && onReorder != null && index < totalCount - 1;
    final isSigned = m.kind == ModifierKind.clarity ||
        m.kind == ModifierKind.dehaze ||
        (m.blendMode == ModifierBlendMode.relativeDelta &&
            (m.kind == ModifierKind.filmGrain ||
                m.kind == ModifierKind.halation ||
                m.kind == ModifierKind.vignette));
    final minVal = isSigned ? -1.0 : 0.0;
    final maxVal = m.kind == ModifierKind.opticalMist
        ? FilterStackLayout.maxOpticalMistStrength
        : 1.0;

    final toggleLabel = m.enabled
        ? '${GradingToolsStrings.filterStackBypassPrefix}${m.kind.shortLabel}'
        : '${GradingToolsStrings.filterStackEnablePrefix}${m.kind.shortLabel}';
    final removeLabel =
        '${GradingToolsStrings.filterStackRemovePrefix}${m.kind.shortLabel}';
    final optionsLabel =
        '${GradingToolsStrings.filterStackOptionsPrefix}${m.kind.shortLabel}';
    final moveUpLabel =
        '${FilterStackStrings.moveUpPrefix}${m.kind.shortLabel}';
    final moveDownLabel =
        '${FilterStackStrings.moveDownPrefix}${m.kind.shortLabel}';
    final blendIconColor = m.blendMode == ModifierBlendMode.relativeDelta
        ? FilmicColors.seleniumSecondary
        : FilmicColors.brassDialAccent;

    void toggleExpanded() => setState(() {
          if (isExpanded) {
            _expandedRows.remove(m.id);
          } else {
            _expandedRows.add(m.id);
          }
        });

    return Padding(
      key: FilterStackPanel.rowKey(m.kind),
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space2,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Semantics(
                button: true,
                toggled: m.enabled,
                enabled: !isLocked,
                label: toggleLabel,
                onTap: isLocked ? null : () => widget.onToggleModifier(m.id),
                excludeSemantics: true,
                child: Tooltip(
                  message: toggleLabel,
                  excludeFromSemantics: true,
                  child: InkWell(
                    key: FilterStackPanel.toggleButtonKey(m.kind),
                    canRequestFocus: false,
                    onTap:
                        isLocked ? null : () => widget.onToggleModifier(m.id),
                    child: SizedBox(
                      width: LayoutConstants.minTouchTargetSize,
                      height: LayoutConstants.minTouchTargetSize,
                      child: Center(
                        child: ModifierKindVectorIcon(
                          kind: m.kind,
                          size: LayoutConstants.settingsIconSize,
                          color: m.enabled
                              ? FilmicColors.silverHalidePrimary
                              : FilmicColors.seleniumSecondary,
                          isStripped: isStripped,
                          isBypassed: !m.enabled,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              Expanded(
                child: Text(
                  m.kind.shortLabel,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: m.enabled
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              if (canMoveUp)
                _buildRowIconAction(
                  buttonKey: FilterStackPanel.moveUpButtonKey(m.kind),
                  label: moveUpLabel,
                  onTap: () => onReorder(index, index - 1),
                  child: const RotatedBox(
                    quarterTurns: FilterStackLayout.moveUpChevronQuarterTurns,
                    child: BackChevronVectorIcon(
                      size: LayoutConstants.inlineIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              if (canMoveDown)
                _buildRowIconAction(
                  buttonKey: FilterStackPanel.moveDownButtonKey(m.kind),
                  label: moveDownLabel,
                  onTap: () => onReorder(index, index + 1),
                  child: const RotatedBox(
                    quarterTurns: FilterStackLayout.moveDownChevronQuarterTurns,
                    child: BackChevronVectorIcon(
                      size: LayoutConstants.inlineIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              Semantics(
                button: true,
                enabled: !isLocked,
                label: m.blendMode.tooltip,
                onTap: isLocked ? null : () => widget.onCycleBlendMode(m.id),
                excludeSemantics: true,
                child: Tooltip(
                  message: m.blendMode.tooltip,
                  excludeFromSemantics: true,
                  child: InkWell(
                    key: FilterStackPanel.blendModeButtonKey(m.kind),
                    canRequestFocus: false,
                    onTap:
                        isLocked ? null : () => widget.onCycleBlendMode(m.id),
                    child: SizedBox(
                      width: LayoutConstants.minTouchTargetSize,
                      height: LayoutConstants.minTouchTargetSize,
                      child: Center(
                        child: SizedBox.square(
                          dimension: LayoutConstants.inlineIconSize,
                          child: CustomPaint(
                            painter: _ModifierBlendModePainter(
                              mode: m.blendMode,
                              color: blendIconColor,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              if (hasSub && !isStripped)
                Semantics(
                  button: true,
                  toggled: isExpanded,
                  label: optionsLabel,
                  onTap: toggleExpanded,
                  excludeSemantics: true,
                  child: Tooltip(
                    message: optionsLabel,
                    excludeFromSemantics: true,
                    child: InkWell(
                      key: FilterStackPanel.expandButtonKey(m.kind),
                      canRequestFocus: false,
                      onTap: toggleExpanded,
                      child: SizedBox(
                        width: LayoutConstants.minTouchTargetSize,
                        height: LayoutConstants.minTouchTargetSize,
                        child: Center(
                          child: RotatedBox(
                            quarterTurns: isExpanded
                                ? FilterStackLayout.expandedChevronQuarterTurns
                                : FilterStackLayout
                                    .collapsedChevronQuarterTurns,
                            child: const BackChevronVectorIcon(
                              size: LayoutConstants.inlineIconSize,
                              color: FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              if (isLocked)
                const SizedBox(
                  width: LayoutConstants.minTouchTargetSize,
                  height: LayoutConstants.minTouchTargetSize,
                  child: Center(
                    child: RollLockMicroVectorIcon(
                      size: LayoutConstants.inlineIconSize,
                    ),
                  ),
                )
              else
                _buildRowIconAction(
                  buttonKey: FilterStackPanel.removeButtonKey(m.kind),
                  label: removeLabel,
                  onTap: () => widget.onRemoveModifier(m.id),
                  child: const HudAuxiliaryVectorIcon(
                    kind: HudAuxiliaryVectorKind.close,
                    size: LayoutConstants.inlineIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
            ],
          ),
          if (isStripped)
            Padding(
              padding: const EdgeInsets.only(
                left: FilterStackLayout.strippedReadoutLeftIndent,
                bottom: LayoutConstants.space2,
              ),
              child: Text(
                GradingToolsStrings.filterStackStrippedReadout,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.brassDialAccent,
                ),
              ),
            )
          else if (m.enabled && m.kind == ModifierKind.pushPull)
            TactileDialRow(
              label: FilterStackStrings.stopsLabel,
              iconKind: DialParameterIconKind.exposure,
              value: m.pushPullStops,
              min: FilterStackLayout.minPushPullStops,
              max: FilterStackLayout.maxPushPullStops,
              step: FilterStackLayout.pushPullStep,
              defaultValue: 0.0,
              formatted: _formatFilterEvStops(m.pushPullStops),
              formatValue: _formatFilterEvStops,
              onChanged: (v) => widget.onUpdateModifier(
                _copyModifier(m, pushPullStops: v),
              ),
            )
          else if (m.enabled && m.kind == ModifierKind.bleachBypass)
            Builder(
              builder: (context) {
                final effectiveBeta = (switch (m.bleachBypassMode) {
                          BleachBypassMode.none => 0.0,
                          BleachBypassMode.subtle25 => 0.25,
                          BleachBypassMode.moderate50 => 0.50,
                          BleachBypassMode.full100 => 1.0,
                        } *
                        m.strength)
                    .clamp(0.0, 1.0);
                return TactileDialRow(
                  label: FilterStackStrings.strengthLabel,
                  iconKind: DialParameterIconKind.chemistryIntensity,
                  value: effectiveBeta,
                  min: 0.0,
                  max: 1.0,
                  step: FilterStackLayout.unitStep,
                  defaultValue: 0.0,
                  formatted: _formatFilterPercent(effectiveBeta),
                  formatValue: _formatFilterPercent,
                  onChanged: (v) => widget.onUpdateModifier(
                    _copyModifier(
                      m,
                      bleachBypassMode: BleachBypassMode.full100,
                      strength: v.clamp(0.0, 1.0),
                    ),
                  ),
                );
              },
            )
          else if (m.enabled &&
              m.kind != ModifierKind.spectralGlass &&
              m.kind != ModifierKind.monoContrastGlass &&
              m.kind != ModifierKind.crossProcess &&
              m.kind != ModifierKind.printFrame &&
              m.kind != ModifierKind.lensFlare &&
              m.kind != ModifierKind.denoise)
            TactileDialRow(
              label: FilterStackStrings.strengthLabel,
              iconKind: DialParameterIconKind.clarity,
              value: m.strength.clamp(minVal, maxVal),
              min: minVal,
              max: maxVal,
              step: FilterStackLayout.unitStep,
              defaultValue: 0.0,
              formatted: _formatFilterPercent(m.strength),
              formatValue: _formatFilterPercent,
              onChanged: (v) => widget.onChangeStrength(m.id, v),
            ),
          if ((isExpanded ||
                  (m.kind == ModifierKind.customCubeLut &&
                      m.enabled &&
                      (m.customLutPath == null ||
                          m.customLutPath!.trim().isEmpty))) &&
              !isStripped)
            _buildSubParams(m, container: container),
        ],
      ),
    );
  }

  Widget _buildRowIconAction({
    required Key buttonKey,
    required String label,
    required VoidCallback onTap,
    required Widget child,
  }) {
    return Semantics(
      button: true,
      label: label,
      onTap: onTap,
      excludeSemantics: true,
      child: Tooltip(
        message: label,
        excludeFromSemantics: true,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          onTap: onTap,
          child: SizedBox(
            width: LayoutConstants.minTouchTargetSize,
            height: LayoutConstants.minTouchTargetSize,
            child: Center(child: child),
          ),
        ),
      ),
    );
  }
}
