import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Pure vector SVG navigation tab bar for switching between the 6 sub-panels
/// of the Film Lab workspace across all viewports.
class FilmLabSectionTabs extends StatelessWidget {
  const FilmLabSectionTabs({
    super.key,
    required this.activeSection,
    required this.onSelectSection,
    this.isHistoryOpen = false,
    this.leading,
  });

  final FilmLabSection? activeSection;
  final bool isHistoryOpen;
  final ValueChanged<FilmLabSection> onSelectSection;
  final Widget? leading;

  static const double _tabIconSize = 18.0;
  static const double _tabTallyWidth = 18.0;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: LayoutConstants.filmLabSectionTabsHeight,
      color: Colors.transparent,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space4),
      child: Row(
        children: <Widget>[
          if (leading != null) ...<Widget>[
            leading!,
            const SizedBox(width: LayoutConstants.space2),
          ],
          for (final section in FilmLabSection.values)
            Expanded(
              child: _buildSectionTab(
                section,
                isSelected: !isHistoryOpen && activeSection == section,
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildSectionTab(
    FilmLabSection section, {
    required bool isSelected,
  }) {
    return Semantics(
      button: true,
      selected: isSelected,
      label: section.title,
      child: Tooltip(
        message: section.title,
        excludeFromSemantics: true,
        preferBelow: false,
        waitDuration: const Duration(
          milliseconds: AppConstants.sectionTabTooltipWaitMs,
        ),
        child: InkWell(
          key: FilmicFilmLabKeys.filmLabSection(section.code),
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: () => onSelectSection(section),
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                FilmLabSectionVectorIcon(
                  section: section,
                  size: _tabIconSize,
                  isActive: isSelected,
                ),
                const SizedBox(height: LayoutConstants.space4),
                FilmicBrassTally(
                  isActive: isSelected,
                  width: _tabTallyWidth,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
