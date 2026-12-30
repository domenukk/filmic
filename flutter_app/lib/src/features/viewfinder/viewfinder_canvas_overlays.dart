import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/focus_exposure_hud_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api.dart';
import '../../rust/capture/lens.dart';
import 'viewfinder_rangefinder_top_plate.dart';

/// Floating focal-length selector over the device-specific stops planned in Rust
/// (`plan_focal_stops`: each camera native plus 2× crops), with tap/long-press optical vs.
/// digital crop details (`OPT 24` vs `2.0×`).
class FloatingFocalLengthSelector extends StatefulWidget {
  const FloatingFocalLengthSelector({
    super.key,
    required this.stops,
    required this.activeStop,
    required this.onSelectStop,
    this.apertureForStop,
    this.counterRotationTurns = 0.0,
    this.axis = Axis.horizontal,
    this.hasCalibratedFocalLength = true,
    this.mainBaseFocalMm,
  });

  /// Selectable stops, widest first.
  final List<LensRoute> stops;

  /// Stop currently framing the viewfinder.
  final LensRoute? activeStop;
  final ValueChanged<LensRoute> onSelectStop;

  /// Hardware-reported maximum aperture of the camera behind a stop, when known.
  final double? Function(LensRoute stop)? apertureForStop;
  final double counterRotationTurns;
  final Axis axis;

  /// When `false` (webcams, desktop UVC, uncalibrated cameras), renders relative zoom factors
  /// (`.7x`, `1x`, `5x`) instead of guessing `mm` values.
  final bool hasCalibratedFocalLength;

  /// Baseline `1x` framed focal of the primary camera used for relative zoom formatting.
  final double? mainBaseFocalMm;

  @override
  State<FloatingFocalLengthSelector> createState() =>
      _FloatingFocalLengthSelectorState();
}

class _FloatingFocalLengthSelectorState
    extends State<FloatingFocalLengthSelector> {
  static const double _detailBadgeTopGap = 1.0;
  static const double _indicatorBarTopGap = 2.0;
  static const double _labelShadowBlurRadius = 4.0;
  static const double _unselectedLabelAlpha = 0.78;

  bool _showOpticalCropDetails = false;

  @override
  Widget build(BuildContext context) {
    final active = widget.activeStop;
    final displayedStops = widget.stops.isNotEmpty
        ? widget.stops
        : <LensRoute>[?active];
    final anchorStop = anchorStopForActiveRoute(displayedStops, active);

    final isVertical = widget.axis == Axis.vertical;
    final orderedStops = isVertical
        ? displayedStops.reversed.toList(growable: false)
        : displayedStops;
    return Listener(
      onPointerSignal: (event) {
        if (event is! PointerScrollEvent || displayedStops.length < 2) {
          return;
        }
        final delta = event.scrollDelta.dy != 0.0
            ? event.scrollDelta.dy
            : event.scrollDelta.dx;
        if (delta == 0.0) {
          return;
        }
        GestureBinding.instance.pointerSignalResolver.register(event, (
          resolved,
        ) {
          if (!mounted ||
              resolved is! PointerScrollEvent ||
              displayedStops.length < 2) {
            return;
          }
          final d = resolved.scrollDelta.dy != 0.0
              ? resolved.scrollDelta.dy
              : resolved.scrollDelta.dx;
          final currentIdx = anchorStop != null
              ? displayedStops.indexOf(anchorStop)
              : 0;
          final base = currentIdx < 0 ? 0 : currentIdx;
          final nextIdx = (base + (d < 0.0 ? 1 : -1)).clamp(
            0,
            displayedStops.length - 1,
          );
          if (nextIdx != base) {
            widget.onSelectStop(displayedStops[nextIdx]);
          }
        });
      },
      child: SingleChildScrollView(
        scrollDirection: widget.axis,
        child: Padding(
          padding: EdgeInsets.symmetric(
            horizontal: isVertical
                ? LayoutConstants.space2
                : LayoutConstants.space4,
            vertical: isVertical ? LayoutConstants.space2 : 0.0,
          ),
          child: Flex(
            direction: widget.axis,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              for (final stop in orderedStops)
                _buildLensPill(stop, active: active, anchorStop: anchorStop),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildLensPill(
    LensRoute stop, {
    required LensRoute? active,
    required LensRoute? anchorStop,
  }) {
    final isSelected = stop == anchorStop;
    final isExactMatch = isExactFocalStopMatch(stop, active);
    final isContinuousOverride = isSelected && active != null && !isExactMatch;
    final effectiveRoute = isContinuousOverride ? active : stop;
    final calibrated = widget.hasCalibratedFocalLength;
    final baseMm =
        (widget.mainBaseFocalMm != null &&
            widget.mainBaseFocalMm!.isFinite &&
            widget.mainBaseFocalMm! > 0.0)
        ? widget.mainBaseFocalMm!
        : (widget.stops.isNotEmpty
              ? widget.stops.first.equivalentFocalMm
              : stop.equivalentFocalMm);
    final stopFocal = calibrated
        ? stop.focalLabel
        : stop.relativeZoomLabel(baseMm);
    final displayedFocal = calibrated
        ? effectiveRoute.focalLabel
        : effectiveRoute.relativeZoomLabel(baseMm);
    final labelText = calibrated
        ? (isSelected ? '${displayedFocal}mm' : stopFocal)
        : displayedFocal;
    final descriptor = LensOpticalCropDescriptor(
      stopFocalLabel: stopFocal,
      isPrimaryForPhysicalCamera: effectiveRoute.isNativeStop,
      nativeFocalMm: effectiveRoute.equivalentFocalMm.round(),
      cropFactor: effectiveRoute.cropFactor,
      hasCalibratedFocalLength: calibrated,
    );

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        key: FilmicViewfinderKeys.lensPill(stopFocal),
        behavior: HitTestBehavior.opaque,
        onTap: () {
          if (isSelected && isExactMatch) {
            setState(() => _showOpticalCropDetails = !_showOpticalCropDetails);
          } else {
            widget.onSelectStop(stop);
          }
        },
        onLongPress: () {
          setState(() => _showOpticalCropDetails = !_showOpticalCropDetails);
        },
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: widget.axis == Axis.horizontal
                ? LayoutConstants.deckLensChromeRestingRowHeight
                : LayoutConstants.minTouchTargetSize,
          ),
          child: Center(
            child: Container(
              height: _showOpticalCropDetails
                  ? LayoutConstants.focalSelectorDetailPillHeight
                  : LayoutConstants.focalSelectorPillHeight,
              alignment: Alignment.center,
              padding: EdgeInsets.symmetric(
                horizontal: isSelected
                    ? LayoutConstants.space8
                    : LayoutConstants.space6,
              ),
              // Plain engraved readout (no pill outline) matching every other
              // row on the viewfinder deck: bright silver + solid brass bar
              // under the active focal stop.
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: AnimatedRotation(
                  key: FilmicViewfinderKeys.lensPillRotation(stopFocal),
                  turns: widget.counterRotationTurns,
                  duration: const Duration(
                    milliseconds: LayoutConstants.counterRotationDurationMs,
                  ),
                  curve: Curves.easeOutCubic,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: <Widget>[
                      _buildPrimaryPillLabelRow(
                        effectiveRoute,
                        labelText: labelText,
                        isSelected: isSelected,
                      ),
                      if (_showOpticalCropDetails) ...<Widget>[
                        const SizedBox(height: _detailBadgeTopGap),
                        LensOpticalCropDetailBadge(
                          descriptor: descriptor,
                          isSelected: isSelected,
                        ),
                      ],
                      const SizedBox(height: _indicatorBarTopGap),
                      LensOpticalCropIndicatorBar(
                        isSelected: isSelected,
                        isPrimaryForPhysicalCamera:
                            descriptor.isPrimaryForPhysicalCamera,
                        cropFactor: descriptor.cropFactor,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildPrimaryPillLabelRow(
    LensRoute stop, {
    required String labelText,
    required bool isSelected,
  }) {
    final aperture = widget.apertureForStop?.call(stop);
    final showIris = isSelected && aperture != null;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (showIris) ...<Widget>[
          ApertureIrisIcon(
            size: LayoutConstants.focalSelectorIrisSize,
            fNumber: aperture,
            color: FilmicColors.silverHalidePrimary,
          ),
          const SizedBox(width: LayoutConstants.focalSelectorIrisGap),
        ],
        Text(
          labelText,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isSelected
                ? FilmicColors.silverHalidePrimary
                : FilmicColors.silverHalidePrimary.withValues(
                    alpha: _unselectedLabelAlpha,
                  ),
            fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
            fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
            shadows: const <Shadow>[
              Shadow(
                color: FilmicColors.textShadowOverlay,
                blurRadius: _labelShadowBlurRadius,
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// Top-corner A/B split curtain indicator pill (`Before` / `<Active Stock>`).
class ViewfinderCurtainPill extends StatelessWidget {
  const ViewfinderCurtainPill({
    super.key,
    required this.label,
    this.isHighlighted = false,
    this.showCycleCue = false,
  });

  final String label;
  final bool isHighlighted;
  final bool showCycleCue;

  @override
  Widget build(BuildContext context) {
    final textWidget = Text(
      label,
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: isHighlighted
            ? FilmicColors.brassDialAccent
            : FilmicColors.silverHalidePrimary,
        fontWeight: isHighlighted ? FontWeight.w700 : FontWeight.w600,
      ),
    );
    return FilmicFrostedOverlaySurface(
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
      useBlur: false,
      absorbInertTaps: false,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space4,
      ),
      child: showCycleCue
          ? Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                textWidget,
                const SizedBox(width: LayoutConstants.space4),
                const HudAuxiliaryVectorIcon(
                  kind: HudAuxiliaryVectorKind.swapCycle,
                  size: LayoutConstants.telemetryHeaderPillIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ],
            )
          : textWidget,
    );
  }
}

/// Compact 6-zone false-color IRE legend pill (`<12 24 48 70 80 >84`).
class CompactIreLegendPill extends StatelessWidget {
  const CompactIreLegendPill({super.key});

  static const double _legendBgAlpha =
      LayoutConstants.frostedOverlaySurfaceAlpha;
  static const List<(String, Color)> _zones = <(String, Color)>[
    ('<12', FilmicColors.ireZoneClippedBlack),
    ('24', FilmicColors.ireZoneUnderexposed),
    ('48', FilmicColors.ireZoneMiddleGrey),
    ('70', FilmicColors.ireZoneSkinHighlight),
    ('80', FilmicColors.ireZoneShoulderHighlight),
    ('>84', FilmicColors.ireZoneClippedWhite),
  ];

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space4,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(alpha: _legendBgAlpha),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          for (var i = 0; i < _zones.length; i++) ...<Widget>[
            if (i > 0) const SizedBox(width: LayoutConstants.space6),
            Container(
              width: LayoutConstants.space6,
              height: LayoutConstants.space6,
              decoration: BoxDecoration(
                color: _zones[i].$2,
                shape: BoxShape.circle,
              ),
            ),
            const SizedBox(width: LayoutConstants.space2),
            Text(
              _zones[i].$1,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Clips the left-hand ungraded `Before` frame to `[0, size.width * splitFraction]`.
class LeftCurtainClipper extends CustomClipper<Rect> {
  const LeftCurtainClipper({required this.splitFraction});

  final double splitFraction;

  @override
  Rect getClip(Size size) => Rect.fromLTWH(
    0.0,
    0.0,
    size.width * splitFraction.clamp(0.0, 1.0),
    size.height,
  );

  @override
  bool shouldReclip(covariant LeftCurtainClipper oldClipper) =>
      oldClipper.splitFraction != splitFraction;
}

/// Minimal top pill banner surfaced when a strict No-Peeking film roll
/// reaches capacity (`studioState.showRewindRollPromptBanner`), offering 1-tap
/// `Rewind & Load New Roll` and dismissal.
class ViewfinderRewindRollBanner extends StatelessWidget {
  const ViewfinderRewindRollBanner({
    super.key = FilmicViewfinderKeys.viewfinderRewindRollPromptBanner,
    required this.onRewindAndLoadNewRoll,
    required this.onDismiss,
    this.rollCounterLabel = '24/24',
    this.counterRotationTurns = 0.0,
  });

  static const Key actionButtonKey =
      FilmicViewfinderKeys.viewfinderRewindAndLoadRollButton;
  static const Key dismissButtonKey =
      FilmicViewfinderKeys.viewfinderDismissRewindPromptButton;

  final VoidCallback onRewindAndLoadNewRoll;
  final VoidCallback onDismiss;
  final String rollCounterLabel;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    return ConstrainedBox(
      constraints: const BoxConstraints(
        maxWidth: LayoutConstants.rewindPromptBannerMaxWidth,
      ),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: LayoutConstants.frostedOverlaySurfaceAlpha,
          ),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        ),
        child: Padding(
          padding: const EdgeInsets.only(
            left: LayoutConstants.space12,
            right: LayoutConstants.space4,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              const FilmRollCanisterVectorIcon(
                size: LayoutConstants.space14,
                isActive: true,
                color: FilmicColors.brassDialAccent,
              ),
              const SizedBox(width: LayoutConstants.space4),
              Text(
                rollCounterLabel,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w700,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
              const SizedBox(width: LayoutConstants.space8),
              Flexible(
                child: Semantics(
                  container: true,
                  button: true,
                  label: StringConstants.rewindAndLoadNewRollLabel,
                  child: Tooltip(
                    message: StringConstants.rewindAndLoadNewRollLabel,
                    excludeFromSemantics: true,
                    preferBelow: false,
                    child: InkWell(
                      key: actionButtonKey,
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      onTap: onRewindAndLoadNewRoll,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minHeight: LayoutConstants.minTouchTargetSize,
                          minWidth: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Center(
                          widthFactor: LayoutConstants.unscaledCropFactor,
                          heightFactor: LayoutConstants.unscaledCropFactor,
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: LayoutConstants.space10,
                              vertical: LayoutConstants.space4,
                            ),
                            decoration: BoxDecoration(
                              color: FilmicColors.brassDialAccent.withValues(
                                alpha: LayoutConstants
                                    .borderlessChipSelectedAccentAlpha,
                              ),
                              borderRadius: BorderRadius.circular(
                                LayoutConstants.radiusPill,
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: <Widget>[
                                AnimatedRotation(
                                  turns: counterRotationTurns,
                                  duration: const Duration(
                                    milliseconds: LayoutConstants
                                        .counterRotationDurationMs,
                                  ),
                                  child: const VideoTransportVectorIcon(
                                    kind: VideoTransportIconKind.replay,
                                    size: LayoutConstants.rewindPromptIconSize,
                                    color: FilmicColors.brassDialAccent,
                                  ),
                                ),
                                const SizedBox(width: LayoutConstants.space4),
                                Text(
                                  StringConstants.rewindShortActionLabel,
                                  maxLines: 1,
                                  style: FilmicTheme.microEngravedStyle
                                      .copyWith(
                                        color: FilmicColors.brassDialAccent,
                                        fontWeight: FontWeight.w700,
                                      ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              Tooltip(
                message: StringConstants.rewindRollPromptDismissTooltip,
                preferBelow: false,
                child: InkWell(
                  key: dismissButtonKey,
                  customBorder: const CircleBorder(),
                  onTap: onDismiss,
                  child: const SizedBox(
                    width: LayoutConstants.minTouchTargetSize,
                    height: LayoutConstants.minTouchTargetSize,
                    child: Center(
                      child: ClosePanelVectorIcon(
                        size: LayoutConstants.rewindPromptDismissIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
