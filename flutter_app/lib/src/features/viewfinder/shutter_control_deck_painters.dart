part of 'shutter_control_deck.dart';

/// Clean, high-contrast monospace film stock indicator and colored emulsion pip.
class _FilmLabLauncherButton extends StatelessWidget {
  const _FilmLabLauncherButton({
    required this.stockCode,
    required this.isoSpeed,
    required this.accentColor,
    required this.onTap,
  });

  final String stockCode;
  final int isoSpeed;
  final Color accentColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: const Key('workspace_nav_filmLab'),
      borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
      onTap: onTap,
      child: Container(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
          vertical: LayoutConstants.space6,
        ),
        decoration: BoxDecoration(
          color: FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
          border: Border.all(
            color: FilmicColors.hairlineDivider.withValues(alpha: 0.6),
            width: 0.8,
          ),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            // Bespoke 35mm film canister with emulsion accent band
            FilmCanisterIcon(
              size: 18.0,
              color: FilmicColors.silverHalidePrimary.withValues(alpha: 0.85),
              accentColor: accentColor,
            ),
            const SizedBox(width: LayoutConstants.space8),
            Flexible(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    stockCode,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontSize: 11.5,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  Text(
                    'ASA $isoSpeed',
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontSize: LayoutConstants.fontMicro,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            const Icon(
              Icons.tune,
              size: 13.5,
              color: FilmicColors.brassDialAccent,
            ),
          ],
        ),
      ),
    );
  }
}
