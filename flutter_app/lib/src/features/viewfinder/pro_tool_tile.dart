import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';

/// Icon-over-caption body shared by every camera tools tile.
///
/// Active-state concept ("brass tally"): like the engraved, colour-filled
/// index marks on a rangefinder dial, an engaged tool lights up in bright
/// silver with a short brass bar beneath its caption — the same brass accent
/// the lens pills use for the active focal length. Idle tools sit back in
/// muted selenium grey with no mark. The tally slot is always reserved, so
/// toggling never shifts the layout, and the brass-on-black mark stays
/// readable in bright daylight where a white-vs-grey shift alone would not.
class ProToolTileBody extends StatelessWidget {
  const ProToolTileBody({
    super.key,
    required this.icon,
    required this.caption,
    required this.isActive,
    this.captionTrailing,
  });

  final Widget icon;
  final String caption;
  final bool isActive;

  /// Optional tiny glyph after the caption (e.g. the ✕ "return to single
  /// photo" hint while a special drive mode is active).
  final Widget? captionTrailing;

  static const Key activeTallyKey = FilmicBrassTally.activeKey;

  @override
  Widget build(BuildContext context) {
    final captionText = ProToolCaption(text: caption, isActive: isActive);
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        SizedBox(
          height: LayoutConstants.proToolsIconSlotHeight,
          child: Center(child: icon),
        ),
        const SizedBox(height: LayoutConstants.proToolsCaptionGap),
        if (captionTrailing == null)
          captionText
        else
          Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Flexible(child: captionText),
              const SizedBox(width: LayoutConstants.proToolsCaptionGap),
              captionTrailing!,
            ],
          ),
        const SizedBox(height: LayoutConstants.proToolsTallyGap),
        FilmicBrassTally(isActive: isActive),
      ],
    );
  }
}

/// Short tool caption under a camera tools icon (decorative: the control's
/// own semantics label already names it). Bright silver when active, muted
/// selenium when idle.
class ProToolCaption extends StatelessWidget {
  const ProToolCaption({
    super.key,
    required this.text,
    required this.isActive,
  });

  final String text;
  final bool isActive;

  static const double _captionShadowAlpha = 0.72;
  static const double _captionShadowBlur = 2.5;
  static const double _captionShadowOffsetY = 0.5;

  @override
  Widget build(BuildContext context) {
    return ExcludeSemantics(
      child: SizedBox(
        height: LayoutConstants.proToolsCaptionHeight,
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Text(
            text,
            maxLines: 1,
            softWrap: false,
            style: FilmicTheme.captionMonoStyle.copyWith(
              fontSize: LayoutConstants.proToolsCaptionFontSize,
              letterSpacing: LayoutConstants.proToolsCaptionLetterSpacing,
              fontWeight: isActive ? FontWeight.w700 : FontWeight.w500,
              color: isActive
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.seleniumSecondary,
              shadows: <Shadow>[
                Shadow(
                  color: FilmicColors.obsidianChassis.withValues(
                    alpha: _captionShadowAlpha,
                  ),
                  blurRadius: _captionShadowBlur,
                  offset: const Offset(0.0, _captionShadowOffsetY),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
