import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/scopes.dart' show SyntheticScenePreset;

/// Minimal top camera bar displaying essential exposure settings (`1/125 · ISO 100 · 0.0 EV`),
/// active capture format (`RAW+JPG`), framing grid toggle, and an expandable assist bar.
///
/// Follows the Leica M / Fujifilm X100 mechanical camera rangefinder aesthetic:
/// crisp tabular monospace exposure readouts, vector aperture iris, quiet aspect
/// ratio indicator, and minimalist battery/storage telemetry with zero UI clutter.
class TopTelemetryPlate extends StatelessWidget {
  const TopTelemetryPlate({
    super.key,
    required this.studioState,
    required this.showManualDials,
    required this.showToolsBar,
    required this.showMiniHistogram,
    required this.showLiveScopes,
    this.showLevel = false,
    required this.onToggleManualDials,
    required this.onToggleToolsBar,
    required this.onToggleMiniHistogram,
    required this.onToggleLiveScopes,
    this.onToggleLevel,
    required this.onToggleBayerRaw,
    required this.onToggleFalseColor,
    required this.onToggleZebra,
    required this.onToggleFocusPeaking,
    required this.onCycleGridMode,
    required this.onToggleSplitCompare,
    required this.onCycleCaptureMode,
    this.onToggleFramingViewMode,
    this.onSelectScene,
    this.onToggleCameraSource,
  });

  final FilmicStudioState studioState;
  final bool showManualDials;
  final bool showToolsBar;
  final bool showMiniHistogram;
  final bool showLiveScopes;
  final bool showLevel;
  final VoidCallback onToggleManualDials;
  final VoidCallback onToggleToolsBar;
  final VoidCallback onToggleMiniHistogram;
  final VoidCallback onToggleLiveScopes;
  final VoidCallback? onToggleLevel;
  final VoidCallback onToggleBayerRaw;
  final VoidCallback onToggleFalseColor;
  final VoidCallback onToggleZebra;
  final VoidCallback onToggleFocusPeaking;
  final VoidCallback onCycleGridMode;
  final VoidCallback onToggleSplitCompare;
  final VoidCallback onCycleCaptureMode;
  final VoidCallback? onToggleFramingViewMode;
  final ValueChanged<SyntheticScenePreset>? onSelectScene;
  final VoidCallback? onToggleCameraSource;

  @override
  Widget build(BuildContext context) {
    final recipe = studioState.activeRecipe;
    final peakingActive = recipe.peakingSensitivity > 0.01;
    final shutterText =
        AppConstants.formatShutterSpeed(studioState.shutterSpeedS);
    final apertureText = studioState.lensPreset.maxApertureF.toStringAsFixed(1);
    final evText = AppConstants.formatSignedEv(recipe.exposureCompensation);
    final aspectLabel =
        studioState.gridMode == ViewfinderGridMode.aspect235Cinema
            ? '2.35:1'
            : '3:2';

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Container(
          height: LayoutConstants.topTelemetryPlateHeight,
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space8,
          ),
          decoration: const BoxDecoration(
            color: FilmicColors.obsidianChassis,
            border: Border(
              bottom: BorderSide(
                color: FilmicColors.hairlineDivider,
                width: 0.6,
              ),
            ),
          ),
          child: Row(
            children: <Widget>[
              // Left: Handcrafted vector aperture iris alongside crisp monospace exposure text.
              InkWell(
                key: const Key('toggle_manual_dials_button'),
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                onTap: onToggleManualDials,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space4,
                    vertical: LayoutConstants.space4,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      ApertureIrisIcon(
                        size: 14.0,
                        color: showManualDials
                            ? FilmicColors.brassDialAccent
                            : FilmicColors.silverHalidePrimary,
                        fNumber: studioState.lensPreset.maxApertureF,
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      Text(
                        '$shutterText · ƒ/$apertureText · ISO ${recipe.iso}',
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: showManualDials
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.silverHalidePrimary,
                          fontSize: 10.5,
                          fontWeight: FontWeight.w600,
                          letterSpacing: 0.1,
                        ),
                      ),
                      if (recipe.exposureCompensation.abs() > 0.01) ...<Widget>[
                        const SizedBox(width: LayoutConstants.space4),
                        Text(
                          evText,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                            fontSize: 10.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),

              const SizedBox(width: LayoutConstants.space4),

              // Center: Quiet, understated 35mm rangefinder aspect ratio indicator.
              Text(
                aspectLabel,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                  fontSize: 10.0,
                  fontWeight: FontWeight.w600,
                  letterSpacing: 0.5,
                ),
              ),

              const SizedBox(width: LayoutConstants.space4),

              // Right: Clean control buttons & minimalist battery/storage telemetry.
              Expanded(
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      _TelemetryHeaderButton(
                        pillKey: const Key('capture_mode_toggle_button'),
                        label: studioState.captureMode == CaptureMode.video
                            ? 'REC'
                            : studioState.captureMode.code,
                        isActive: studioState.captureMode ==
                                CaptureMode.video ||
                            studioState.captureMode.includesDng,
                        activeColor:
                            studioState.captureMode == CaptureMode.video
                                ? FilmicColors.safelightRedAccent
                                : FilmicColors.brassDialAccent,
                        onTap: onCycleCaptureMode,
                      ),
                      const SizedBox(width: LayoutConstants.space2),
                      _TelemetryHeaderButton(
                        pillKey: const Key('toggle_framing_view_mode_button'),
                        label: studioState.framingViewMode.code,
                        isActive: studioState.framingViewMode ==
                            FramingViewMode.frameLines,
                        activeColor: FilmicColors.brassDialAccent,
                        onTap: onToggleFramingViewMode ?? () {},
                      ),
                      const SizedBox(width: LayoutConstants.space2),
                      _TelemetryHeaderButton(
                        pillKey: const Key('cycle_grid_mode_button'),
                        label: studioState.gridMode ==
                                ViewfinderGridMode.none
                            ? 'GRID'
                            : studioState.gridMode.code,
                        isActive: studioState.gridMode !=
                            ViewfinderGridMode.none,
                        activeColor: FilmicColors.silverHalidePrimary,
                        onTap: onCycleGridMode,
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      const RangefinderBatteryIcon(
                        level: 0.98,
                        width: 12.0,
                        height: 7.0,
                        color: FilmicColors.seleniumSecondary,
                      ),
                      const SizedBox(width: LayoutConstants.space2),
                      InkWell(
                        key: const Key('toggle_viewfinder_tools_button'),
                        borderRadius: BorderRadius.circular(
                          LayoutConstants.radiusSmall,
                        ),
                        onTap: onToggleToolsBar,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space4,
                            vertical: LayoutConstants.space4,
                          ),
                          child: AnimatedRotation(
                            key: const Key(
                              'viewfinder_orientation_counter_rotation',
                            ),
                            turns: studioState
                                .captureOrientation.counterRotationTurns,
                            duration: const Duration(
                              milliseconds: LayoutConstants
                                  .counterRotationDurationMs,
                            ),
                            child: Icon(
                              Icons.more_horiz,
                              size: 16.0,
                              color: showToolsBar
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.seleniumSecondary,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        if (showToolsBar) _buildExpandableAssistRow(peakingActive),
      ],
    );
  }

  Widget _buildExpandableAssistRow(bool peakingActive) {
    final recipe = studioState.activeRecipe;
    return Container(
      height: 36.0,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
      color: FilmicColors.dialDeckSurface,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: <Widget>[
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_split'),
              label: 'A/B',
              isActive: studioState.splitCompareEnabled,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleSplitCompare,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_peaking'),
              label: 'Peak',
              isActive: peakingActive,
              activeColor: recipe.typedPeakingColor.color,
              onTap: onToggleFocusPeaking,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_zebra'),
              label: 'Zebra',
              isActive: recipe.zebraStripesEnabled,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleZebra,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_false_color'),
              label: 'IRE',
              isActive: recipe.falseColorEnabled,
              activeColor: FilmicColors.safelightRedAccent,
              onTap: onToggleFalseColor,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_scopes_hud'),
              label: 'Scopes',
              isActive: showLiveScopes,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleLiveScopes,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_level'),
              label: 'Level',
              isActive: showLevel,
              activeColor: FilmicColors.rangefinderGreenOk,
              onTap: onToggleLevel ?? () {},
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_histogram'),
              label: 'Hist',
              isActive: showMiniHistogram,
              activeColor: FilmicColors.silverHalidePrimary,
              onTap: onToggleMiniHistogram,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TelemetryHeaderButton(
              pillKey: const Key('assist_toggle_bayer'),
              label: studioState.useBayerRawPipeline ? 'RAW' : 'sRGB',
              isActive: studioState.useBayerRawPipeline,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleBayerRaw,
            ),
            if (onToggleCameraSource != null) ...<Widget>[
              const SizedBox(width: LayoutConstants.space6),
              _TelemetryHeaderButton(
                pillKey: const Key('assist_toggle_live_camera'),
                label: 'Live Cam',
                isActive: studioState.feedSourceMode ==
                    CameraFeedSourceMode.webOrDeviceCamera,
                activeColor: FilmicColors.rangefinderGreenOk,
                onTap: onToggleCameraSource!,
              ),
            ],
            if (onSelectScene != null) ...<Widget>[
              const SizedBox(width: LayoutConstants.space8),
              for (final scene in SyntheticScenePreset.values) ...<Widget>[
                _TelemetryHeaderButton(
                  pillKey: Key('scene_chip_${scene.name}'),
                  label: scene.code,
                  isActive: studioState.scenePreset == scene,
                  activeColor: FilmicColors.brassDialAccent,
                  onTap: () => onSelectScene!(scene),
                ),
                const SizedBox(width: LayoutConstants.space4),
              ],
            ],
          ],
        ),
      ),
    );
  }
}

/// Minimalist rangefinder header button with crisp typography (>= 10pt)
/// and quiet, borderless active state.
class _TelemetryHeaderButton extends StatelessWidget {
  const _TelemetryHeaderButton({
    required this.label,
    required this.isActive,
    required this.activeColor,
    required this.onTap,
    this.pillKey,
  });

  final Key? pillKey;
  final String label;
  final bool isActive;
  final Color activeColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: pillKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      onTap: onTap,
      child: Container(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        alignment: Alignment.center,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space6,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isActive
              ? activeColor.withValues(alpha: 0.16)
              : Colors.transparent,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
        ),
        child: Text(
          label,
          style: FilmicTheme.captionMonoStyle.copyWith(
            fontSize: 10.5,
            color: isActive ? activeColor : FilmicColors.seleniumSecondary,
            fontWeight: isActive ? FontWeight.w700 : FontWeight.w500,
            letterSpacing: 0.4,
          ),
        ),
      ),
    );
  }
}
