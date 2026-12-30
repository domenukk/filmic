import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Thin-lens Zone Focusing depth-of-field badge (`[SVG] 1.1–1.3 m`).
///
/// Hidden while continuous autofocus is idle so the resting viewfinder stays
/// calm; displayed once manual focus / hyperfocal zone distance is active. Tap
/// opens the manual focus dial and double-tap snaps to hyperfocal distance.
class ZoneFocusDofBadge extends StatelessWidget {
  const ZoneFocusDofBadge({
    super.key = FilmicViewfinderKeys.zoneFocusDofBadge,
    required this.dofZone,
    this.onSnapHyperfocal,
    this.onTapFocusBadge,
    this.isAutoFocus = false,
    this.counterRotationTurns = 0.0,
  });

  final DepthOfFieldZone dofZone;
  final VoidCallback? onSnapHyperfocal;
  final VoidCallback? onTapFocusBadge;

  /// When `true`, autofocus is idle and the resting badge stays hidden.
  final bool isAutoFocus;
  final double counterRotationTurns;

  /// Widest manual zone label, used to reserve a stable text width so the
  /// row never reflows as the digits change.
  static const String _widestZoneLabelTemplate = '00.00–00.00 m';

  static const double _textShadowBlurRadius = 4.0;

  static final TextStyle _manualZoneLabelStyle = FilmicTheme.microEngravedStyle
      .copyWith(
        color: FilmicColors.silverHalidePrimary,
        fontWeight: FontWeight.w600,
        fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
        shadows: const <Shadow>[
          Shadow(
            color: FilmicColors.textShadowOverlay,
            blurRadius: _textShadowBlurRadius,
          ),
        ],
      );

  static TextScaler? _cachedZoneLabelTextScaler;
  static double? _cachedZoneLabelWidth;

  static double _reservedZoneLabelWidth(BuildContext context) {
    final textScaler = MediaQuery.textScalerOf(context);
    if (_cachedZoneLabelTextScaler == textScaler &&
        _cachedZoneLabelWidth != null) {
      return _cachedZoneLabelWidth!;
    }
    final painter = TextPainter(
      text: TextSpan(
        text: _widestZoneLabelTemplate,
        style: _manualZoneLabelStyle,
      ),
      textDirection: TextDirection.ltr,
      textScaler: textScaler,
      maxLines: 1,
    )..layout();
    final width = painter.width;
    painter.dispose();
    _cachedZoneLabelTextScaler = textScaler;
    _cachedZoneLabelWidth = width;
    return width;
  }

  @override
  Widget build(BuildContext context) {
    if (isAutoFocus) {
      return const SizedBox.shrink();
    }
    final labelText = Text(
      dofZone.summaryLabel,
      maxLines: 1,
      style: _manualZoneLabelStyle,
    );
    return MouseRegion(
      cursor: (onTapFocusBadge != null || onSnapHyperfocal != null)
          ? SystemMouseCursors.click
          : MouseCursor.defer,
      child: GestureDetector(
        onTap: onTapFocusBadge,
        onDoubleTap: onSnapHyperfocal,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.deckLensChromeRestingRowHeight,
          ),
          child: Align(
            alignment: Alignment.centerLeft,
            widthFactor: LayoutConstants.unscaledCropFactor,
            child: Container(
              height: LayoutConstants.focalSelectorPillHeight,
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
              ),
              alignment: Alignment.center,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  AnimatedRotation(
                    turns: counterRotationTurns,
                    duration: const Duration(
                      milliseconds: LayoutConstants.counterRotationDurationMs,
                    ),
                    child: const DepthOfFieldZoneVectorIcon(
                      size: LayoutConstants.focalSelectorIrisSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.focalSelectorIrisGap),
                  ConstrainedBox(
                    constraints: BoxConstraints(
                      minWidth: _reservedZoneLabelWidth(context),
                    ),
                    child: labelText,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
