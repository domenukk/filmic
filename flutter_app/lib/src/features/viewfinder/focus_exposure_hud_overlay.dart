import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Vertical drag distance in logical pixels corresponding to 1/3 EV stop (`S5`).
const double _pixelsPerEvThirdStop = 12.0;

/// Size of the `⌜ ⌝ ⌞ ⌟` focus reticle box in logical pixels (`S5`).
const double _reticleBoxSize = 68.0;

/// Diameter of the 5×/10× Focus Loupe and Darkroom 1:1 Loupe window (`S5`).
const double _loupeWindowDiameter = 136.0;

/// Interactive S3/S5 Focus & Exposure HUD overlay rendered over the viewfinder:
/// - Tap-to-focus & spot-meter `⌜ ⌝ ⌞ ⌟` reticle (`viewfinder_focus_reticle`), green on AF lock,
///   with HAL focus distance badge and vertical `±3 EV` drag rail (`1/3` stops).
/// - Long-press `AE·AF L` lock badge (`viewfinder_ae_af_lock_badge`).
/// - Two-finger pinch gesture to step through reachable focal length presets (`S3`).
/// - 5×/10× Focus Loupe punch-in (`viewfinder_focus_loupe_overlay`) while turning the `MF` dial.
/// - Thin-lens Zone Focusing DoF badge (`zone_focus_dof_badge`, double-tap = hyperfocal).
/// - Amber hand Camera Shake Hint (`viewfinder_shake_hint_badge`) when shutter `< 1 / (2 × focal)` and gyro moves.
class FocusExposureHudOverlay extends StatefulWidget {
  const FocusExposureHudOverlay({
    super.key = const Key('focus_exposure_hud_overlay'),
    required this.hudState,
    required this.previewBmpBytes,
    required this.onTapFocusAndMeter,
    required this.onDragEvThirdStops,
    required this.onLongPressAeAfLock,
    required this.onPinchScale,
    required this.onToggleLoupeMagnification,
    required this.onSnapHyperfocal,
  });

  final FocusExposureHudState hudState;
  final Uint8List previewBmpBytes;
  final void Function(Offset normalizedPoint, Size viewportSize)
      onTapFocusAndMeter;
  final ValueChanged<int> onDragEvThirdStops;
  final ValueChanged<Offset> onLongPressAeAfLock;
  final ValueChanged<double> onPinchScale;
  final VoidCallback onToggleLoupeMagnification;
  final VoidCallback onSnapHyperfocal;

  @override
  State<FocusExposureHudOverlay> createState() =>
      _FocusExposureHudOverlayState();
}

class _FocusExposureHudOverlayState extends State<FocusExposureHudOverlay> {
  double _dragAccumulatedDy = 0.0;
  bool _pinchSteppedInGesture = false;

  Offset _normalizeOffset(Offset localPosition, Size size) {
    final w = size.width > 0 ? size.width : 1.0;
    final h = size.height > 0 ? size.height : 1.0;
    return Offset(
      (localPosition.dx / w).clamp(0.0, 1.0),
      (localPosition.dy / h).clamp(0.0, 1.0),
    );
  }

  @override
  Widget build(BuildContext context) {
    final hud = widget.hudState;
    return LayoutBuilder(
      builder: (context, constraints) {
        final viewportSize = Size(
          constraints.maxWidth > 0 ? constraints.maxWidth : 360.0,
          constraints.maxHeight > 0 ? constraints.maxHeight : 480.0,
        );
        final reticleNorm = hud.focusReticleNormalized;

        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            Positioned(
              left: 0,
              right: 0,
              top: 0,
              bottom: 44.0,
              child: GestureDetector(
                key: const Key('focus_exposure_hud_gesture_area'),
                behavior: HitTestBehavior.translucent,
                onTapUp: (details) {
                  final norm =
                      _normalizeOffset(details.localPosition, viewportSize);
                  widget.onTapFocusAndMeter(norm, viewportSize);
                },
                onLongPressStart: (details) {
                  final norm =
                      _normalizeOffset(details.localPosition, viewportSize);
                  widget.onLongPressAeAfLock(norm);
                },
                onScaleStart: (_) {
                  _dragAccumulatedDy = 0.0;
                  _pinchSteppedInGesture = false;
                },
                onScaleUpdate: (details) {
                  if (details.pointerCount >= 2 ||
                      (details.scale - 1.0).abs() > 0.04) {
                    if (!_pinchSteppedInGesture &&
                        (details.scale > pinchStepLongerThreshold ||
                            details.scale < pinchStepWiderThreshold)) {
                      _pinchSteppedInGesture = true;
                      widget.onPinchScale(details.scale);
                    }
                    return;
                  }
                  _dragAccumulatedDy -= details.focalPointDelta.dy;
                  if (_dragAccumulatedDy.abs() >= _pixelsPerEvThirdStop) {
                    final thirdStops =
                        (_dragAccumulatedDy / _pixelsPerEvThirdStop).truncate();
                    _dragAccumulatedDy -= thirdStops * _pixelsPerEvThirdStop;
                    widget.onDragEvThirdStops(thirdStops);
                  }
                },
                child: const SizedBox.expand(),
              ),
            ),
            if (reticleNorm != null)
              _buildFocusReticle(reticleNorm, viewportSize, hud),
            if (hud.aeAfLocked)
              Positioned(
                top: LayoutConstants.space10,
                left: 0,
                right: 0,
                child: IgnorePointer(
                  child: Center(
                    child: Container(
                      key: const Key('viewfinder_ae_af_lock_badge'),
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space8,
                        vertical: LayoutConstants.space4,
                      ),
                      decoration: BoxDecoration(
                        color: FilmicColors.obsidianChassis
                            .withValues(alpha: 0.82),
                        borderRadius: BorderRadius.circular(
                          LayoutConstants.radiusPill,
                        ),
                        border: Border.all(
                          color: FilmicColors.brassDialAccent,
                        ),
                      ),
                      child: Text(
                        'AE·AF L',
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.brassDialAccent,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            if (hud.cameraShakeWarning)
              Positioned(
                top: LayoutConstants.space10,
                left: LayoutConstants.space10,
                child: IgnorePointer(
                  child: Container(
                    key: const Key('viewfinder_shake_hint_badge'),
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space4,
                    ),
                    decoration: BoxDecoration(
                      color:
                          FilmicColors.obsidianChassis.withValues(alpha: 0.82),
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      border: Border.all(
                        color: FilmicColors.brassDialAccent,
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        const Icon(
                          Icons.pan_tool_alt_outlined,
                          size: 13.0,
                          color: FilmicColors.brassDialAccent,
                        ),
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          'SHAKE',
                          style: FilmicTheme.microEngravedStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            if (hud.isMfDialActive)
              Center(
                child: _buildFocusLoupeWindow(hud),
              ),
              Positioned(
                left: LayoutConstants.space10,
                bottom: 54.0,
                child: GestureDetector(
                  key: const Key('zone_focus_dof_badge'),
                  onDoubleTap: widget.onSnapHyperfocal,
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space4,
                    ),
                    decoration: BoxDecoration(
                      color:
                          FilmicColors.obsidianChassis.withValues(alpha: 0.78),
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      border: Border.all(
                        color: hud.isMfDialActive
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.hairlineDivider,
                      ),
                    ),
                    child: Text(
                      hud.dofZone.summaryLabel,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.silverHalidePrimary,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          );
      },
    );
  }

  Widget _buildFocusReticle(
    Offset reticleNorm,
    Size viewportSize,
    FocusExposureHudState hud,
  ) {
    final left = (reticleNorm.dx * viewportSize.width - _reticleBoxSize * 0.5)
        .clamp(4.0, (viewportSize.width - _reticleBoxSize - 44.0).clamp(4.0, double.infinity));
    final top = (reticleNorm.dy * viewportSize.height - _reticleBoxSize * 0.5)
        .clamp(4.0, (viewportSize.height - _reticleBoxSize - 24.0).clamp(4.0, double.infinity));
    final reticleColor = hud.afLocked
        ? FilmicColors.rangefinderGreenOk
        : FilmicColors.brassDialAccent;
    final distanceLabel = hud.halFocusDistanceM != null
        ? (hud.focusScale == FocusScaleMode.metric
            ? '${hud.halFocusDistanceM!.toStringAsFixed(1)} m'
            : '${hud.halFocusDistanceM!.toStringAsFixed(1)} ${hud.focusScale.label}')
        : hud.focusScale.label;
    final evSign = hud.exposureBiasEv >= 0.0 ? '+' : '';
    final evLabel = '$evSign${hud.exposureBiasEv.toStringAsFixed(1)} EV';

    return Positioned(
      left: left,
      top: top,
      child: IgnorePointer(
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: <Widget>[
            Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Container(
                  key: const Key('viewfinder_focus_reticle'),
                  width: _reticleBoxSize,
                  height: _reticleBoxSize,
                  decoration: BoxDecoration(
                    border: Border.all(color: reticleColor, width: 1.6),
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusSmall),
                  ),
                  alignment: Alignment.center,
                  child: Text(
                    '⌜ ⌝\n⌞ ⌟',
                    textAlign: TextAlign.center,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: reticleColor,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
                const SizedBox(height: LayoutConstants.space2),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space4,
                    vertical: 1.0,
                  ),
                  decoration: BoxDecoration(
                    color: FilmicColors.obsidianChassis.withValues(alpha: 0.78),
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusSmall),
                  ),
                  child: Text(
                    distanceLabel,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: reticleColor,
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(width: LayoutConstants.space4),
            Container(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space4,
                vertical: LayoutConstants.space2,
              ),
              decoration: BoxDecoration(
                color: FilmicColors.obsidianChassis.withValues(alpha: 0.78),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
                border: Border.all(color: FilmicColors.hairlineDivider),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const Icon(
                    Icons.wb_sunny_outlined,
                    size: 11.0,
                    color: FilmicColors.brassDialAccent,
                  ),
                  const SizedBox(height: 2.0),
                  Text(
                    evLabel,
                    key: const Key('viewfinder_ev_bias_label'),
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.brassDialAccent,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildFocusLoupeWindow(FocusExposureHudState hud) {
    final scale = hud.activeLoupe == FocusLoupeMagnification.off
        ? FocusLoupeMagnification.x5.scale
        : hud.activeLoupe.scale;
    final loupeLabel = hud.activeLoupe == FocusLoupeMagnification.off
        ? FocusLoupeMagnification.x5.label
        : hud.activeLoupe.label;

    return Container(
      key: const Key('viewfinder_focus_loupe_overlay'),
      width: _loupeWindowDiameter,
      height: _loupeWindowDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: FilmicColors.obsidianChassis,
        border: Border.all(
          color: FilmicColors.brassDialAccent,
          width: 2.0,
        ),
      ),
      child: ClipOval(
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            if (widget.previewBmpBytes.isNotEmpty)
              Transform.scale(
                scale: scale,
                child: Image.memory(
                  widget.previewBmpBytes,
                  fit: BoxFit.cover,
                  gaplessPlayback: true,
                  filterQuality: FilterQuality.none,
                ),
              ),
            Positioned(
              bottom: LayoutConstants.space6,
              left: 0,
              right: 0,
              child: Center(
                child: GestureDetector(
                  key: const Key('toggle_focus_loupe_magnification_button'),
                  onTap: widget.onToggleLoupeMagnification,
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space6,
                      vertical: 2.0,
                    ),
                    decoration: BoxDecoration(
                      color:
                          FilmicColors.obsidianChassis.withValues(alpha: 0.85),
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      border: Border.all(color: FilmicColors.brassDialAccent),
                    ),
                    child: Text(
                      '$loupeLabel PEAK',
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Darkroom 1:1 100% inspection loupe overlay rendered on press-and-hold (`S5`).
class DarkroomOneToOneLoupeOverlay extends StatelessWidget {
  const DarkroomOneToOneLoupeOverlay({
    super.key = const Key('darkroom_one_to_one_loupe_overlay'),
    required this.normalizedPosition,
    required this.previewBmpBytes,
  });

  final Offset normalizedPosition;
  final Uint8List previewBmpBytes;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final w = constraints.maxWidth > 0 ? constraints.maxWidth : 360.0;
        final h = constraints.maxHeight > 0 ? constraints.maxHeight : 480.0;
        final left = (normalizedPosition.dx * w - _loupeWindowDiameter * 0.5)
            .clamp(4.0, (w - _loupeWindowDiameter - 4.0).clamp(4.0, double.infinity));
        final top = (normalizedPosition.dy * h - _loupeWindowDiameter * 0.5)
            .clamp(4.0, (h - _loupeWindowDiameter - 4.0).clamp(4.0, double.infinity));
        final alignX = (normalizedPosition.dx * 2.0 - 1.0).clamp(-1.0, 1.0);
        final alignY = (normalizedPosition.dy * 2.0 - 1.0).clamp(-1.0, 1.0);

        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            Positioned(
              left: left,
              top: top,
              child: Container(
                width: _loupeWindowDiameter,
                height: _loupeWindowDiameter,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: FilmicColors.obsidianChassis,
                  border: Border.all(
                    color: FilmicColors.brassDialAccent,
                    width: 2.0,
                  ),
                ),
                child: ClipOval(
                  child: Stack(
                    fit: StackFit.expand,
                    children: <Widget>[
                      if (previewBmpBytes.isNotEmpty)
                        Transform.scale(
                          scale: 4.0,
                          alignment: Alignment(alignX, alignY),
                          child: Image.memory(
                            previewBmpBytes,
                            fit: BoxFit.cover,
                            gaplessPlayback: true,
                            filterQuality: FilterQuality.none,
                          ),
                        ),
                      Positioned(
                        bottom: LayoutConstants.space6,
                        left: 0,
                        right: 0,
                        child: Center(
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: LayoutConstants.space6,
                              vertical: 2.0,
                            ),
                            decoration: BoxDecoration(
                              color: FilmicColors.obsidianChassis
                                  .withValues(alpha: 0.85),
                              borderRadius: BorderRadius.circular(
                                LayoutConstants.radiusPill,
                              ),
                            ),
                            child: Text(
                              '1:1 100%',
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: FilmicColors.brassDialAccent,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
