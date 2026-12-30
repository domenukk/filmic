import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import 'darkroom_interactive_viewer.dart';
import 'darkroom_viewer_painters.dart';

/// Top-right minimap and scale readout pill shown while a photo is zoomed.
class DarkroomZoomHudPill extends StatelessWidget {
  const DarkroomZoomHudPill({
    super.key,
    required this.pillKey,
    required this.scale,
    required this.viewportRect,
    required this.leftContact,
    required this.rightContact,
    required this.topContact,
    required this.bottomContact,
    required this.onTapReset,
  });

  final Key pillKey;
  final double scale;
  final Rect viewportRect;
  final bool leftContact;
  final bool rightContact;
  final bool topContact;
  final bool bottomContact;
  final VoidCallback onTapReset;

  static const double _hudPillBgAlpha = 0.84;
  static const int _scaleFractionDigits = 1;

  @override
  Widget build(BuildContext context) {
    final anyEdge = leftContact || rightContact || topContact || bottomContact;
    final quarterTurns = DarkroomViewportQuarterTurnsScope.quarterTurnsOf(
      context,
    );
    final sidewaysSafePadding = quarterTurns != 0
        ? const EdgeInsets.only(
            top: LayoutConstants.space8,
            right: LayoutConstants.space24,
          )
        : EdgeInsets.zero;
    return Padding(
      padding: sidewaysSafePadding,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          key: pillKey,
          behavior: HitTestBehavior.opaque,
          onTap: onTapReset,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: LayoutConstants.space4,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.obsidianChassis.withValues(
                    alpha: _hudPillBgAlpha,
                  ),
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    SizedBox(
                      width: LayoutConstants.darkroomZoomMinimapWidth,
                      height: LayoutConstants.darkroomZoomMinimapHeight,
                      child: RepaintBoundary(
                        child: CustomPaint(
                          painter: ZoomMinimapPainter(
                            viewportRect: viewportRect,
                            leftContact: leftContact,
                            rightContact: rightContact,
                            topContact: topContact,
                            bottomContact: bottomContact,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: LayoutConstants.space6),
                    SizedBox(
                      width: LayoutConstants.darkroomZoomScaleReadoutWidth,
                      child: Text(
                        '${scale.toStringAsFixed(_scaleFractionDigits)}${StringConstants.hslMultiplierSuffix}',
                        maxLines: 1,
                        softWrap: false,
                        textAlign: TextAlign.right,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: anyEdge
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w700,
                          fontFeatures: const <FontFeature>[
                            FontFeature.tabularFigures(),
                          ],
                        ),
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
}
