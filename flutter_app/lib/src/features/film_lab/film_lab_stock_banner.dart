import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/presets.dart';

/// Brief in-finder readout naming the active film stock after the user switches
/// emulsions via swipe or the stock strip (`S10`).
///
/// Styled like a camera's film-simulation callout: the stock name in spaced
/// capitals directly on the image with a short accent hairline (no capsule,
/// border, or plate), auto-fading after `1100ms` via a finite
/// [AnimationController] so widget tests settle cleanly without pending
/// `FakeAsync` timers.
class FilmLabStockBanner extends StatefulWidget {
  const FilmLabStockBanner({
    super.key,
    required this.activePreset,
    this.bannerLabel,
    this.bannerKey = FilmicFilmLabKeys.filmLabStockBanner,
    this.alignment = const Alignment(0.0, -0.65),
    this.counterRotationTurns = 0.0,
  });

  final FilmStockPreset activePreset;
  final String? bannerLabel;
  final Key bannerKey;
  final AlignmentGeometry alignment;
  final double counterRotationTurns;

  @override
  State<FilmLabStockBanner> createState() => _FilmLabStockBannerState();
}

class _FilmLabStockBannerState extends State<FilmLabStockBanner>
    with SingleTickerProviderStateMixin {
  static const Duration _fadeDuration = Duration(
    milliseconds: LayoutConstants.stockBannerAnimationDurationMs,
  );
  static const Duration _autoDismissDuration = Duration(milliseconds: 1100);
  static const double _autoFadeStartInterval = 0.76;
  static const double _nameFontSize = 15.0;
  static const double _nameLetterSpacing = 3.2;
  static const double _nameShadowBlur = 6.0;
  static const double _accentHairlineWidth = 18.0;
  static const double _accentHairlineHeight = 1.5;
  static const double _riseOffsetFraction = 0.18;

  late final AnimationController _autoDismissController;
  late final Animation<double> _autoDismissOpacity;

  @override
  void initState() {
    super.initState();
    _autoDismissController = AnimationController(
      vsync: this,
      duration: _autoDismissDuration,
    );
    _autoDismissOpacity = Tween<double>(begin: 1.0, end: 0.0).animate(
      CurvedAnimation(
        parent: _autoDismissController,
        curve:
            const Interval(_autoFadeStartInterval, 1.0, curve: Curves.easeOut),
      ),
    );
    if (widget.bannerLabel != null) {
      _autoDismissController.forward(from: 0.0);
    }
  }

  @override
  void didUpdateWidget(covariant FilmLabStockBanner oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.bannerLabel == null) {
      _autoDismissController.stop();
      _autoDismissController.value = 0.0;
    } else if (widget.bannerLabel != oldWidget.bannerLabel ||
        widget.activePreset.id != oldWidget.activePreset.id) {
      _autoDismissController.forward(from: 0.0);
    }
  }

  @override
  void dispose() {
    _autoDismissController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: Align(
        alignment: widget.alignment,
        child: AnimatedRotation(
          turns: widget.counterRotationTurns,
          duration: const Duration(
            milliseconds: LayoutConstants.counterRotationDurationMs,
          ),
          child: AnimatedOpacity(
            key: widget.bannerKey,
            opacity: widget.bannerLabel == null ? 0.0 : 1.0,
            duration: _fadeDuration,
            curve: Curves.easeOutCubic,
            child: FadeTransition(
              opacity: _autoDismissOpacity,
              child: AnimatedSwitcher(
                duration: _fadeDuration,
                switchInCurve: Curves.easeOutCubic,
                switchOutCurve: Curves.easeInCubic,
                // Only the incoming plate is laid out and painted, so quick stock
                // changes never stack two plates on top of each other.
                layoutBuilder: (currentChild, _) =>
                    currentChild ?? const SizedBox.shrink(),
                transitionBuilder: (child, animation) => FadeTransition(
                  opacity: animation,
                  child: SlideTransition(
                    position: Tween<Offset>(
                      begin: const Offset(0.0, _riseOffsetFraction),
                      end: Offset.zero,
                    ).animate(animation),
                    child: child,
                  ),
                ),
                child: _buildDataPlate(),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildDataPlate() {
    // Rangefinder-style readout (film-simulation callout / optical finder
    // readout): letter-spaced capitals floating on the image with a soft
    // shadow for legibility, and a short accent hairline — no capsule, border, or
    // background plate.
    final accent = widget.activePreset.accentColor;
    return Padding(
      key: ValueKey<String>(widget.activePreset.id.name),
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
      child: FittedBox(
        fit: BoxFit.scaleDown,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text(
              widget.activePreset.name.toUpperCase(),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontSize: _nameFontSize,
                fontWeight: FontWeight.w500,
                letterSpacing: _nameLetterSpacing,
                shadows: const <Shadow>[
                  Shadow(
                    color: Color(0x99000000),
                    blurRadius: _nameShadowBlur,
                  ),
                ],
              ),
            ),
            const SizedBox(height: LayoutConstants.space6),
            Container(
              width: _accentHairlineWidth,
              height: _accentHairlineHeight,
              color: accent,
            ),
          ],
        ),
      ),
    );
  }
}
