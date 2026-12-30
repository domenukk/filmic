import 'package:flutter/material.dart';

import '../constants/filmic_widget_keys.dart';
import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import '../theme/filmic_theme.dart';

/// The camera UI's single "selected / engaged" mark: a short brass bar under
/// the active item, like the colour-filled index on a machined rangefinder dial.
///
/// Used everywhere a choice is shown (camera tools, dial tabs, quick stops,
/// scope modes, aspect ratios, film stocks, focal lengths) so selection reads
/// the same in every sheet and stays visible in bright daylight. The slot is
/// always reserved, so toggling never shifts the layout.
class FilmicBrassTally extends StatelessWidget {
  const FilmicBrassTally({
    super.key,
    required this.isActive,
    this.width = LayoutConstants.proToolsTallyWidth,
  });

  static const Key activeKey = FilmicViewfinderKeys.proToolActiveTally;

  final bool isActive;
  final double width;

  @override
  Widget build(BuildContext context) {
    return AnimatedContainer(
      key: isActive ? activeKey : null,
      duration: const Duration(
        milliseconds: LayoutConstants.stockBannerAnimationDurationMs,
      ),
      curve: Curves.easeOutCubic,
      width: isActive ? width : LayoutConstants.proToolsTallyThickness,
      height: LayoutConstants.proToolsTallyThickness,
      decoration: BoxDecoration(
        color: isActive ? FilmicColors.brassDialAccent : Colors.transparent,
        borderRadius: BorderRadius.circular(
          LayoutConstants.proToolsTallyThickness,
        ),
      ),
    );
  }
}

/// Text choice with the brass tally beneath it (no pill, no bubble): bright
/// silver + semibold when selected, muted selenium otherwise.
class FilmicTallyChoice extends StatelessWidget {
  const FilmicTallyChoice({
    super.key,
    required this.child,
    required this.isSelected,
  });

  /// Usually a [FilmicTallyChoice.text]; any row (icon + text) works.
  final Widget child;
  final bool isSelected;

  static const double _inactiveLabelAlpha = 0.80;
  static const double _labelShadowAlpha = 0.72;
  static const double _labelShadowBlur = 2.5;
  static const double _labelShadowOffsetY = 0.5;

  /// Standard label text for a tally choice.
  static Widget text(
    String label, {
    required bool isSelected,
    Color? selectedColor,
  }) {
    return Text(
      label,
      maxLines: 1,
      softWrap: false,
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: isSelected
            ? (selectedColor ?? FilmicColors.silverHalidePrimary)
            : FilmicColors.silverHalidePrimary.withValues(
                alpha: _inactiveLabelAlpha,
              ),
        fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
        fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
        letterSpacing: LayoutConstants.chipLetterSpacing,
        shadows: <Shadow>[
          Shadow(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: _labelShadowAlpha,
            ),
            blurRadius: _labelShadowBlur,
            offset: const Offset(0.0, _labelShadowOffsetY),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        child,
        const SizedBox(height: LayoutConstants.proToolsTallyGap),
        FilmicBrassTally(isActive: isSelected),
      ],
    );
  }
}
