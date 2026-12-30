import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import 'film_lab_history_icons.dart';

/// User decision when leaving a Film Lab photo or video edit with unsaved changes.
enum FilmLabExitDecision { saveAsCopy, overwrite, discard, keepEditing }

/// Non-destructive reset options in the Film Lab header when grading a photo or video.
enum FilmLabResetOption {
  revertToSaved(itemKey: FilmicFilmLabKeys.filmLabRevertToSavedItem),
  neutralSource(itemKey: FilmicFilmLabKeys.filmLabResetToNeutralItem),
  stockDefaults(itemKey: FilmicFilmLabKeys.filmLabResetStockDefaultsItem);

  const FilmLabResetOption({required this.itemKey});

  final Key itemKey;
}

/// Shows a clean, borderless frosted confirmation sheet when navigating back
/// from Film Lab with uncommitted photo or video edits so users explicitly
/// choose between saving a new copy, overwriting in place, or discarding.
Future<FilmLabExitDecision> showFilmLabExitEditSheet(
  BuildContext context, {
  required bool isLogVideo,
  required bool isRawPhoto,
  required bool canSaveAsCopy,
}) async {
  final choice = await showModalBottomSheet<FilmLabExitDecision>(
    context: context,
    backgroundColor: Colors.transparent,
    barrierColor: FilmicColors.obsidianChassis.withValues(
      alpha: _FilmLabExitEditSheet._barrierScrimAlpha,
    ),
    isScrollControlled: true,
    useSafeArea: true,
    builder: (sheetContext) => _FilmLabExitEditSheet(
      isLogVideo: isLogVideo,
      isRawPhoto: isRawPhoto,
      canSaveAsCopy: canSaveAsCopy,
    ),
  );
  return choice ?? FilmLabExitDecision.keepEditing;
}

class _FilmLabExitEditSheet extends StatelessWidget {
  const _FilmLabExitEditSheet({
    required this.isLogVideo,
    required this.isRawPhoto,
    required this.canSaveAsCopy,
  });

  static const double _maxSheetWidth = 420.0;
  static const double _leadingIconSize = 17.0;
  static const double _barrierScrimAlpha = 0.56;

  final bool isLogVideo;
  final bool isRawPhoto;
  final bool canSaveAsCopy;

  @override
  Widget build(BuildContext context) {
    final subtitle = isLogVideo
        ? FilmicFilmLabStrings.filmLabExitSheetLogSubtitle
        : (isRawPhoto
              ? FilmicFilmLabStrings.filmLabExitSheetRawSubtitle
              : FilmicFilmLabStrings.filmLabExitSheetStandardSubtitle);
    return SafeArea(
      child: Padding(
        padding: const EdgeInsets.all(LayoutConstants.space12),
        child: Center(
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: _maxSheetWidth),
            child: FilmicFrostedOverlaySurface(
              key: FilmicFilmLabKeys.filmLabExitEditSheet,
              surfaceAlpha: LayoutConstants.frostedSheetBackgroundAlpha,
              borderRadius: BorderRadius.circular(
                LayoutConstants.frostedOverlayCardRadius,
              ),
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space16,
                LayoutConstants.space16,
                LayoutConstants.space16,
                LayoutConstants.space10,
              ),
              child: SingleChildScrollView(
                primary: false,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: <Widget>[
                    Text(
                      FilmicFilmLabStrings.filmLabExitSheetTitle,
                      style: FilmicTheme.bodyMonoStyle.copyWith(
                        color: FilmicColors.silverHalidePrimary,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: LayoutConstants.space4),
                    Text(
                      subtitle,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                    const SizedBox(height: LayoutConstants.space12),
                    if (canSaveAsCopy)
                      _buildDecisionRow(
                        context,
                        rowKey: FilmicFilmLabKeys.filmLabExitSaveCopyButton,
                        decision: FilmLabExitDecision.saveAsCopy,
                        title: FilmicFilmLabStrings.filmLabExitSaveCopyLabel,
                        subtitle:
                            FilmicFilmLabStrings.filmLabExitSaveCopySubtitle,
                        titleColor: FilmicColors.brassDialAccent,
                        icon: const StackAddRenderVectorIcon(
                          size: _leadingIconSize,
                          color: FilmicColors.brassDialAccent,
                        ),
                      ),
                    _buildDecisionRow(
                      context,
                      rowKey: FilmicFilmLabKeys.filmLabExitOverwriteButton,
                      decision: FilmLabExitDecision.overwrite,
                      title: FilmicFilmLabStrings.filmLabExitOverwriteLabel,
                      subtitle:
                          FilmicFilmLabStrings.filmLabExitOverwriteSubtitle,
                      titleColor: canSaveAsCopy
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.brassDialAccent,
                      icon: HudAuxiliaryVectorIcon(
                        kind: HudAuxiliaryVectorKind.check,
                        size: _leadingIconSize,
                        color: canSaveAsCopy
                            ? FilmicColors.seleniumSecondary
                            : FilmicColors.brassDialAccent,
                      ),
                    ),
                    const Padding(
                      padding: EdgeInsets.symmetric(
                        vertical: LayoutConstants.space4,
                      ),
                      child: Divider(
                        height: LayoutConstants.fineHairlineThickness,
                        color: FilmicColors.subtleRule,
                      ),
                    ),
                    _buildDecisionRow(
                      context,
                      rowKey: FilmicFilmLabKeys.filmLabExitDiscardButton,
                      decision: FilmLabExitDecision.discard,
                      title: FilmicFilmLabStrings.filmLabExitDiscardLabel,
                      titleColor: FilmicColors.safelightRedAccent,
                      icon: const UndoVectorIcon(
                        size: _leadingIconSize,
                        color: FilmicColors.safelightRedAccent,
                      ),
                    ),
                    _buildDecisionRow(
                      context,
                      rowKey: FilmicFilmLabKeys.filmLabExitKeepEditingButton,
                      decision: FilmLabExitDecision.keepEditing,
                      title: FilmicFilmLabStrings.filmLabExitKeepEditingLabel,
                      titleColor: FilmicColors.seleniumSecondary,
                      icon: const ClosePanelVectorIcon(
                        size: LayoutConstants.inlineIconSize,
                        color: FilmicColors.seleniumSecondary,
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

  Widget _buildDecisionRow(
    BuildContext context, {
    required Key rowKey,
    required FilmLabExitDecision decision,
    required String title,
    String? subtitle,
    required Color titleColor,
    required Widget icon,
  }) {
    return Material(
      type: MaterialType.transparency,
      child: InkWell(
        key: rowKey,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        onTap: () => Navigator.of(context).pop(decision),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
              vertical: LayoutConstants.space8,
            ),
            child: Row(
              children: <Widget>[
                SizedBox(
                  width: LayoutConstants.space20,
                  child: Center(child: icon),
                ),
                const SizedBox(width: LayoutConstants.space10),
                Expanded(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        title,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: titleColor,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      if (subtitle != null)
                        Text(
                          subtitle,
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: FilmicColors.seleniumSecondary,
                          ),
                        ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Upward-opening 3-option reset menu (`Revert to Saved`, `Neutral Log/RAW`,
/// `Reset <Stock> Defaults`) for non-destructive photo and video editing.
class FilmLabResetMenuButton extends StatelessWidget {
  const FilmLabResetMenuButton({
    super.key,
    required this.canRevertToSaved,
    required this.isLogVideo,
    required this.isRawPhoto,
    required this.activeStockName,
    required this.compactMinWidth,
    required this.suppressTooltip,
    required this.onSelect,
  });

  static const double _menuIconSize = LayoutConstants.menuIconSize;
  static const int _menuItemCount = 3;
  static const double _menuItemBaseHeight = LayoutConstants.space48;
  static const double _menuItemVerticalPad = LayoutConstants.space20;
  static const double _menuClearanceGap = LayoutConstants.space12;
  static const double _menuMaxWidthMargin = LayoutConstants.space24;
  static const double _maxUpwardViewportFraction = 0.65;
  static const double _resetMenuTallyWidth = LayoutConstants.space10;

  final bool canRevertToSaved;
  final bool isLogVideo;
  final bool isRawPhoto;
  final String activeStockName;
  final double compactMinWidth;
  final bool suppressTooltip;
  final ValueChanged<FilmLabResetOption> onSelect;

  String get _neutralLabel => isLogVideo
      ? FilmicFilmLabStrings.filmLabResetMenuNeutralLogLabel
      : (isRawPhoto
            ? FilmicFilmLabStrings.filmLabResetMenuNeutralRawLabel
            : FilmicFilmLabStrings.filmLabResetMenuNeutralLabel);

  double _computeAdaptiveUpwardOffset(BuildContext context) {
    final scaledLine = MediaQuery.textScalerOf(
      context,
    ).scale(LayoutConstants.fontCaption);
    final rowHeight = scaledLine + _menuItemVerticalPad > _menuItemBaseHeight
        ? scaledLine + _menuItemVerticalPad
        : _menuItemBaseHeight;
    final menuHeight =
        _menuItemCount * rowHeight +
        2.0 * LayoutConstants.space4 +
        _menuClearanceGap;
    final viewportHeight = MediaQuery.sizeOf(context).height;
    final maxOffset = viewportHeight > 0.0
        ? viewportHeight * _maxUpwardViewportFraction
        : menuHeight;
    return -(menuHeight < maxOffset ? menuHeight : maxOffset);
  }

  @override
  Widget build(BuildContext context) {
    final stockDefaultsLabel =
        '${FilmicFilmLabStrings.filmLabResetMenuStockDefaultsPrefix}'
        '$activeStockName'
        '${FilmicFilmLabStrings.filmLabResetMenuStockDefaultsSuffix}';
    final upwardOffset = _computeAdaptiveUpwardOffset(context);
    final screenWidth = MediaQuery.sizeOf(context).width;
    final maxMenuWidth = screenWidth > _menuMaxWidthMargin
        ? screenWidth - _menuMaxWidthMargin
        : screenWidth;
    return MenuAnchor(
      alignmentOffset: Offset(0.0, upwardOffset),
      consumeOutsideTap: true,
      style: const MenuStyle(
        backgroundColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        shadowColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        surfaceTintColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        elevation: WidgetStatePropertyAll<double>(0.0),
        padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(EdgeInsets.zero),
      ),
      menuChildren: <Widget>[
        Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space10,
          ),
          child: ConstrainedBox(
            constraints: BoxConstraints(maxWidth: maxMenuWidth),
            child: FilmicFrostedOverlaySurface(
              borderRadius: BorderRadius.circular(
                LayoutConstants.frostedOverlayCompactRadius,
              ),
              padding: const EdgeInsets.symmetric(
                vertical: LayoutConstants.space4,
              ),
              absorbInertTaps: false,
              child: IntrinsicWidth(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: <Widget>[
                    _buildItem(
                      option: FilmLabResetOption.revertToSaved,
                      label:
                          FilmicFilmLabStrings.filmLabResetMenuRevertSavedLabel,
                      enabled: canRevertToSaved,
                      icon: UndoVectorIcon(
                        size: _menuIconSize,
                        color: canRevertToSaved
                            ? FilmicColors.seleniumSecondary
                            : FilmicColors.engravingMuted,
                      ),
                    ),
                    _buildItem(
                      option: FilmLabResetOption.neutralSource,
                      label: _neutralLabel,
                      enabled: true,
                      icon: const RawNegativeVectorIcon(
                        size: _menuIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                    _buildItem(
                      option: FilmLabResetOption.stockDefaults,
                      label: stockDefaultsLabel,
                      enabled: true,
                      icon: const ResetRecipeVectorIcon(
                        size: _menuIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
      builder: (context, menuController, _) {
        final isOpen = menuController.isOpen;
        final button = InkWell(
          key: FilmicFilmLabKeys.filmLabPhotoRevertButton,
          canRequestFocus: false,
          customBorder: const CircleBorder(),
          onTap: () => isOpen ? menuController.close() : menuController.open(),
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: compactMinWidth,
            ),
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const SizedBox(
                    height:
                        LayoutConstants.proToolsTallyGap +
                        LayoutConstants.proToolsTallyThickness,
                  ),
                  ResetRecipeVectorIcon(
                    size: LayoutConstants.toolbarIconSize,
                    color: isOpen
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(
                    isActive: isOpen,
                    width: _resetMenuTallyWidth,
                  ),
                ],
              ),
            ),
          ),
        );
        return Semantics(
          button: true,
          toggled: isOpen,
          label: FilmicFilmLabStrings.filmLabRevertPhotoTooltip,
          child: suppressTooltip || isOpen
              ? button
              : Tooltip(
                  message: FilmicFilmLabStrings.filmLabRevertPhotoTooltip,
                  excludeFromSemantics: true,
                  preferBelow: false,
                  verticalOffset: LayoutConstants.space16,
                  child: button,
                ),
        );
      },
    );
  }

  Widget _buildItem({
    required FilmLabResetOption option,
    required String label,
    required bool enabled,
    required Widget icon,
  }) {
    return MenuItemButton(
      key: option.itemKey,
      onPressed: enabled ? () => onSelect(option) : null,
      leadingIcon: SizedBox(
        width: LayoutConstants.settingsIconSize,
        child: icon,
      ),
      child: Text(
        label,
        style: FilmicTheme.captionMonoStyle.copyWith(
          color: enabled
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.engravingMuted,
        ),
      ),
    );
  }
}
