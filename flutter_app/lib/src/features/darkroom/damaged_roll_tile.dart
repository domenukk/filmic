import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/damaged_roll_entry.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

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
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          border: Border.all(color: FilmicColors.safelightRedAccent),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            const Icon(
              Icons.broken_image_outlined,
              size: LayoutConstants.space20,
              color: FilmicColors.safelightRedAccent,
            ),
            const SizedBox(width: LayoutConstants.space8),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Text(
                  '${entry.id} · ${StringConstants.rollDamagedTitle}',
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
