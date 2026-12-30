part of 'film_lab_header_action_widgets.dart';

class _HeaderAdaptiveActionButton extends StatelessWidget {
  const _HeaderAdaptiveActionButton({
    required this.buttonKey,
    required this.tooltip,
    required this.isActive,
    required this.icon,
    required this.onTap,
    this.onLongPress,
    this.compactMinWidth = LayoutConstants.minTouchTargetSize,
    this.suppressTooltip = false,
  });

  static const double _headerActionTallyWidth = 10.0;

  final Key buttonKey;
  final String tooltip;
  final bool isActive;
  final Widget icon;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final double compactMinWidth;
  final bool suppressTooltip;

  @override
  Widget build(BuildContext context) {
    final button = InkWell(
      key: buttonKey,
      canRequestFocus: false,
      customBorder: const CircleBorder(),
      onTap: onTap,
      onLongPress: onLongPress,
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
              icon,
              const SizedBox(height: LayoutConstants.proToolsTallyGap),
              FilmicBrassTally(
                isActive: isActive,
                width: _headerActionTallyWidth,
              ),
            ],
          ),
        ),
      ),
    );
    return Semantics(
      button: true,
      enabled: onTap != null,
      toggled: isActive,
      label: tooltip,
      child: suppressTooltip
          ? button
          : Tooltip(
              message: tooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              verticalOffset: LayoutConstants.space16,
              child: button,
            ),
    );
  }
}

class _HeaderSaveCopyButton extends StatelessWidget {
  const _HeaderSaveCopyButton({
    required this.onTap,
    this.minWidth = LayoutConstants.minTouchTargetSize,
    this.showLabel = false,
    this.suppressTooltip = false,
  });

  final VoidCallback onTap;
  final double minWidth;
  final bool showLabel;
  final bool suppressTooltip;

  @override
  Widget build(BuildContext context) {
    final content = showLabel
        ? Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const StackAddRenderVectorIcon(
                  size: LayoutConstants.menuIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
                const SizedBox(width: LayoutConstants.space4),
                Text(
                  FilmicFilmLabStrings.filmLabCopyShortLabel,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ),
          )
        : const SizedBox.square(
            dimension: LayoutConstants.toolsButtonSize,
            child: Center(
              child: StackAddRenderVectorIcon(
                size: LayoutConstants.toolbarIconSize,
                color: FilmicColors.seleniumSecondary,
              ),
            ),
          );
    final button = InkWell(
      key: FilmicFilmLabKeys.filmLabSaveNewRenderButton,
      canRequestFocus: false,
      customBorder: showLabel ? null : const CircleBorder(),
      borderRadius: showLabel
          ? BorderRadius.circular(LayoutConstants.radiusPill)
          : null,
      onTap: onTap,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
          minWidth: minWidth,
        ),
        child: Center(widthFactor: 1.0, child: content),
      ),
    );
    return Semantics(
      button: true,
      label: FilmicFilmLabStrings.filmLabSaveAsNewCopyTooltip,
      child: suppressTooltip
          ? button
          : Tooltip(
              message: FilmicFilmLabStrings.filmLabSaveAsNewCopyTooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              verticalOffset: LayoutConstants.space16,
              child: button,
            ),
    );
  }
}

class _HeaderPhotoDoneButton extends StatelessWidget {
  const _HeaderPhotoDoneButton({
    required this.onTap,
    this.minWidth = LayoutConstants.minTouchTargetSize,
    this.showLabel = false,
    this.suppressTooltip = false,
  });

  static const double _labelIconSize = LayoutConstants.menuIconSize;

  final VoidCallback onTap;
  final double minWidth;
  final bool showLabel;
  final bool suppressTooltip;

  @override
  Widget build(BuildContext context) {
    final content = showLabel
        ? Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const HudAuxiliaryVectorIcon(
                  kind: HudAuxiliaryVectorKind.check,
                  size: _labelIconSize,
                  color: FilmicColors.brassDialAccent,
                ),
                const SizedBox(width: LayoutConstants.space4),
                Text(
                  FilmicFilmLabStrings.filmLabSaveShortLabel,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.brassDialAccent,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
          )
        : const SizedBox.square(
            dimension: LayoutConstants.toolsButtonSize,
            child: Center(
              child: HudAuxiliaryVectorIcon(
                kind: HudAuxiliaryVectorKind.check,
                size: LayoutConstants.toolbarIconSize,
                color: FilmicColors.brassDialAccent,
              ),
            ),
          );
    final button = InkWell(
      key: FilmicFilmLabKeys.filmLabPhotoDoneButton,
      canRequestFocus: false,
      customBorder: showLabel ? null : const CircleBorder(),
      borderRadius: showLabel
          ? BorderRadius.circular(LayoutConstants.radiusPill)
          : null,
      onTap: onTap,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
          minWidth: minWidth,
        ),
        child: Center(widthFactor: 1.0, child: content),
      ),
    );
    return Semantics(
      button: true,
      label: FilmicFilmLabStrings.filmLabDoneSaveSemantics,
      child: suppressTooltip
          ? button
          : Tooltip(
              message: FilmicFilmLabStrings.filmLabDoneEditingTooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              verticalOffset: LayoutConstants.space16,
              child: button,
            ),
    );
  }
}
