import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Darkroom toolbar for compositing multiple selected negative frames into a single image.
class DarkroomCompositeBar extends StatelessWidget {
  const DarkroomCompositeBar({
    required this.selectedFrameCount,
    required this.blendMode,
    required this.autoEv,
    required this.isProcessing,
    required this.onSelectBlendMode,
    required this.onToggleAutoEv,
    required this.onDevelopComposite,
    required this.onClearSelection,
    this.onBatchPasteLook,
    this.copiedLookLabel,
    this.onMenuOpenChanged,
    super.key,
  });

  final int selectedFrameCount;
  final CompositeBlendMode blendMode;
  final bool autoEv;
  final bool isProcessing;
  final ValueChanged<CompositeBlendMode> onSelectBlendMode;
  final VoidCallback onToggleAutoEv;
  final VoidCallback onDevelopComposite;
  final VoidCallback onClearSelection;
  final VoidCallback? onBatchPasteLook;
  final String? copiedLookLabel;
  final ValueChanged<bool>? onMenuOpenChanged;

  @override
  Widget build(BuildContext context) {
    final canDevelop = selectedFrameCount >= LayoutConstants.minCompositeFrames;

    return Container(
      height: LayoutConstants.darkroomCompositeBarHeight,
      color: Colors.transparent,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space2,
      ),
      child: HorizontalEdgeFadeMask(
        stops: LayoutConstants.horizontalEdgeFadeShaderStops,
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          physics: const BouncingScrollPhysics(),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              _CountBadge(count: selectedFrameCount),
              const SizedBox(width: LayoutConstants.space6),
              _BlendModeDropdown(
                blendMode: blendMode,
                onSelectBlendMode: onSelectBlendMode,
                onMenuOpenChanged: onMenuOpenChanged,
              ),
              const SizedBox(width: LayoutConstants.space6),
              _AutoEvChip(autoEv: autoEv, onToggleAutoEv: onToggleAutoEv),
              if (selectedFrameCount > 0) ...<Widget>[
                const SizedBox(width: LayoutConstants.space6),
                _ClearSelectionButton(onClearSelection: onClearSelection),
              ],
              if (onBatchPasteLook != null &&
                  selectedFrameCount > 0) ...<Widget>[
                const SizedBox(width: LayoutConstants.space4),
                InkWell(
                  key: FilmicDarkroomKeys.darkroomCompositeBatchPasteLookButton,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: isProcessing ? null : onBatchPasteLook,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minWidth: LayoutConstants.minTouchTargetSize,
                      minHeight: LayoutConstants.minTouchTargetSize,
                    ),
                    child: Center(
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space8,
                        ),
                        child: Text(
                          copiedLookLabel != null && copiedLookLabel!.isNotEmpty
                              ? '${FilmicDarkroomStrings.darkroomBatchPasteLookLabel} ($copiedLookLabel)'
                              : FilmicDarkroomStrings
                                    .darkroomBatchPasteLookLabel,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ],
              const SizedBox(width: LayoutConstants.space6),
              _DevelopCompositeButton(
                isProcessing: isProcessing,
                canDevelop: canDevelop,
                onDevelopComposite: onDevelopComposite,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _CountBadge extends StatelessWidget {
  const _CountBadge({required this.count});

  final int count;

  @override
  Widget build(BuildContext context) {
    final hasSelection = count > 0;
    final foregroundColor = hasSelection
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    final backgroundColor = hasSelection
        ? FilmicColors.brassDialAccent.withValues(
            alpha: LayoutConstants.selectedChipBgAlpha,
          )
        : FilmicColors.silverHalidePrimary.withValues(
            alpha: LayoutConstants.borderlessActionChipRestingAlpha,
          );
    final badgeText = count == 0
        ? FilmicDarkroomStrings.compositeZeroHintLabel
        : (count == 1
              ? '1 · ${FilmicDarkroomStrings.compositePickMoreHintLabel}'
              : '$count ${FilmicDarkroomStrings.compositeFramesShortSuffix}');
    return Semantics(
      label: '$count${FilmicDarkroomStrings.compositeFramesSelectedSuffix}',
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: backgroundColor,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            CompositeStackVectorIcon(
              size: LayoutConstants.space12,
              isActive: hasSelection,
              color: foregroundColor,
            ),
            const SizedBox(width: LayoutConstants.space4),
            Text(
              badgeText,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: foregroundColor,
                fontWeight: hasSelection ? FontWeight.w700 : FontWeight.w500,
                fontSize: LayoutConstants.fontMicro,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _BlendModeDropdown extends StatelessWidget {
  const _BlendModeDropdown({
    required this.blendMode,
    required this.onSelectBlendMode,
    this.onMenuOpenChanged,
  });

  static const Key triggerKey =
      FilmicDarkroomKeys.darkroomCompositeBlendModeButton;

  final CompositeBlendMode blendMode;
  final ValueChanged<CompositeBlendMode> onSelectBlendMode;
  final ValueChanged<bool>? onMenuOpenChanged;

  @override
  Widget build(BuildContext context) {
    final maxMenuH = StudioLayoutGeometry.maxPopupMenuHeight(context);
    return MenuAnchor(
      alignmentOffset: const Offset(0.0, -LayoutConstants.space4),
      consumeOutsideTap: true,
      onOpen: () => onMenuOpenChanged?.call(true),
      onClose: () => onMenuOpenChanged?.call(false),
      style: const MenuStyle(
        backgroundColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        shadowColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        surfaceTintColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        elevation: WidgetStatePropertyAll<double>(0.0),
        padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(EdgeInsets.zero),
      ),
      menuChildren: <Widget>[
        ConstrainedBox(
          constraints: BoxConstraints(maxHeight: maxMenuH),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
            ),
            child: FilmicFrostedOverlaySurface(
              borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
              padding: const EdgeInsets.symmetric(
                vertical: LayoutConstants.space4,
              ),
              child: SingleChildScrollView(
                primary: false,
                child: IntrinsicWidth(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      for (final mode in CompositeBlendMode.values)
                        _buildBlendMenuItem(mode),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
      builder: (context, menuController, _) {
        final isOpen = menuController.isOpen;
        final labelText =
            '${FilmicDarkroomStrings.darkroomCompositeSelectBlendTooltip}: ${blendMode.label}';
        final trigger = Semantics(
          button: true,
          label: labelText,
          child: InkWell(
            key: triggerKey,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () =>
                isOpen ? menuController.close() : menuController.open(),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
                minWidth: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: LayoutConstants.space4,
                  ),
                  decoration: BoxDecoration(
                    color: FilmicColors.silverHalidePrimary.withValues(
                      alpha: isOpen
                          ? LayoutConstants.borderlessChipSelectedNeutralAlpha
                          : LayoutConstants.borderlessActionChipRestingAlpha,
                    ),
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.radiusPill,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      CompositeBlendModeVectorIcon(
                        mode: blendMode,
                        size: LayoutConstants.space14,
                        color: isOpen
                            ? FilmicColors.silverHalidePrimary
                            : FilmicColors.seleniumSecondary,
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      Text(
                        blendMode.label,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: isOpen
                              ? FilmicColors.silverHalidePrimary
                              : FilmicColors.seleniumSecondary,
                          fontSize: LayoutConstants.fontMicro,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      const HudAuxiliaryVectorIcon(
                        kind: HudAuxiliaryVectorKind.dropdownChevron,
                        size: LayoutConstants.space12,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
        if (isOpen) {
          return trigger;
        }
        return Tooltip(
          message: labelText,
          excludeFromSemantics: true,
          preferBelow: false,
          child: trigger,
        );
      },
    );
  }

  Widget _buildBlendMenuItem(CompositeBlendMode mode) {
    final isSelected = mode == blendMode;
    final iconColor = isSelected
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    final labelColor = isSelected
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;
    return MenuItemButton(
      key: FilmicDarkroomKeys.compositeBlendItem(mode.name),
      style: const ButtonStyle(
        minimumSize: WidgetStatePropertyAll<Size>(
          Size(0.0, LayoutConstants.minTouchTargetSize),
        ),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      onPressed: () => onSelectBlendMode(mode),
      leadingIcon: CompositeBlendModeVectorIcon(
        mode: mode,
        size: LayoutConstants.inlineIconSize,
        color: iconColor,
      ),
      child: Text(
        mode.label,
        style: FilmicTheme.captionMonoStyle.copyWith(
          color: labelColor,
          fontWeight: isSelected ? FontWeight.w700 : FontWeight.w400,
        ),
      ),
    );
  }
}

class _AutoEvChip extends StatelessWidget {
  const _AutoEvChip({required this.autoEv, required this.onToggleAutoEv});

  final bool autoEv;
  final VoidCallback onToggleAutoEv;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      toggled: autoEv,
      label: FilmicDarkroomStrings.compositeAutoEvSemantics,
      child: Tooltip(
        message: FilmicDarkroomStrings.compositeAutoEvSemantics,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicDarkroomKeys.darkroomCompositeAutoEvChip,
          onTap: onToggleAutoEv,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: LayoutConstants.space4,
                ),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  color: autoEv
                      ? FilmicColors.silverHalidePrimary.withValues(
                          alpha: LayoutConstants
                              .borderlessChipSelectedNeutralAlpha,
                        )
                      : Colors.transparent,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    DialParameterVectorIcon(
                      kind: DialParameterIconKind.exposure,
                      size: LayoutConstants.space12,
                      color: autoEv
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.seleniumSecondary,
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    Text(
                      FilmicDarkroomStrings.compositeAutoEvShortLabel,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: autoEv
                            ? FilmicColors.silverHalidePrimary
                            : FilmicColors.seleniumSecondary,
                        fontSize: LayoutConstants.fontMicro,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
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

class _ClearSelectionButton extends StatelessWidget {
  const _ClearSelectionButton({required this.onClearSelection});

  final VoidCallback onClearSelection;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: FilmicDarkroomStrings.darkroomCompositeClearSelectionTooltip,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomCompositeClearSelectionTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicDarkroomKeys.darkroomCompositeClearSelectionButton,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onClearSelection,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                ),
                child: Text(
                  FilmicDarkroomStrings.compositeClearShortLabel,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontSize: LayoutConstants.fontMicro,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _DevelopCompositeButton extends StatelessWidget {
  const _DevelopCompositeButton({
    required this.isProcessing,
    required this.canDevelop,
    required this.onDevelopComposite,
  });

  final bool isProcessing;
  final bool canDevelop;
  final VoidCallback onDevelopComposite;

  @override
  Widget build(BuildContext context) {
    final enabled = !isProcessing && canDevelop;
    return Semantics(
      button: true,
      enabled: enabled,
      label: FilmicDarkroomStrings.compositeDevelopSemantics,
      child: Tooltip(
        message: FilmicDarkroomStrings.compositeDevelopSemantics,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicDarkroomKeys.darkroomCompositeDevelopButton,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: enabled ? onDevelopComposite : null,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space10,
                  vertical: LayoutConstants.space4,
                ),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  color: enabled
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.silverHalidePrimary.withValues(
                          alpha:
                              LayoutConstants.frostedOverlayInnerRowTintAlpha,
                        ),
                ),
                child: isProcessing
                    ? const SizedBox(
                        width: LayoutConstants.compositeProgressSpinnerSize,
                        height: LayoutConstants.compositeProgressSpinnerSize,
                        child: CircularProgressIndicator(
                          strokeWidth: LayoutConstants.fineProgressStroke,
                          color: FilmicColors.brassDialAccent,
                        ),
                      )
                    : Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          RedevelopSparkVectorIcon(
                            size: LayoutConstants.space14,
                            isActive: enabled,
                            color: enabled
                                ? FilmicColors.obsidianChassis
                                : FilmicColors.engravingMuted,
                            accentColor: FilmicColors.obsidianChassis,
                          ),
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            FilmicDarkroomStrings.compositeMergeShortLabel,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: enabled
                                  ? FilmicColors.obsidianChassis
                                  : FilmicColors.engravingMuted,
                              fontSize: LayoutConstants.fontMicro,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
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
