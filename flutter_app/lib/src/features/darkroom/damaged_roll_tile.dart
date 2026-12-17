import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/damaged_roll_entry.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Contact-sheet tile for a roll entry that exists in storage but could not
/// be restored. The tooltip carries the error and where the files are kept.
class DamagedRollTile extends StatelessWidget {
  const DamagedRollTile({super.key, required this.entry});

  final DamagedRollEntry entry;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: '${entry.detail}\n${entry.location}',
      child: Container(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: FilmicColors.safelightRedAccent.withValues(
            alpha: LayoutConstants.borderlessChipSelectedNeutralAlpha,
          ),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            const HudAuxiliaryVectorIcon(
              kind: HudAuxiliaryVectorKind.damagedFrame,
              size: LayoutConstants.space20,
              color: FilmicColors.safelightRedAccent,
            ),
            const SizedBox(width: LayoutConstants.space8),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Text(
                  '${entry.id} · ${FilmicDarkroomStrings.rollDamagedTitle}',
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.safelightRedAccent,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                Text(entry.kind.label, style: FilmicTheme.microEngravedStyle),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
