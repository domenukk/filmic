import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/scopes.dart' show SyntheticScenePreset;

/// Minimal top camera bar displaying essential exposure settings (`1/125 · ISO 100 · 0.0 EV`),
/// active capture format (`RAW+JPG`), framing grid toggle, and an expandable assist bar.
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
    final evText = AppConstants.formatSignedEv(recipe.exposureCompensation);

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Container(
          height: LayoutConstants.topTelemetryPlateHeight,
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space10,
          ),
          child: Row(
            children: <Widget>[
              InkWell(
                key: const Key('toggle_manual_dials_button'),
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: onToggleManualDials,
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space10,
                    vertical: LayoutConstants.space4,
                  ),
                  decoration: BoxDecoration(
                    color: showManualDials
                        ? FilmicColors.elevatedRowSurface
                        : FilmicColors.vulcaniteSurface,
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                    border: Border.all(
                      color: showManualDials
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.hairlineDivider,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Text(
                        '$shutterText · ISO ${recipe.iso}',
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                        ),
                      ),
                      if (recipe.exposureCompensation.abs() > 0.01) ...<Widget>[
                        const SizedBox(width: LayoutConstants.space6),
                        Text(
                          evText,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.brassDialAccent,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              Expanded(
                child: Align(
                  alignment: Alignment.centerRight,
                  child: SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        if (studioState.splitCompareEnabled)
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: _TopPill(
                              label: 'A/B',
                              isActive: true,
                              activeColor: FilmicColors.brassDialAccent,
                              onTap: onToggleSplitCompare,
                            ),
                          ),
                        if (peakingActive)
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: _TopPill(
                              label: 'Peak',
                              isActive: true,
                              activeColor: recipe.typedPeakingColor.color,
                              onTap: onToggleFocusPeaking,
                            ),
                          ),
                        if (recipe.zebraStripesEnabled)
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: _TopPill(
                              label: 'Zebra',
                              isActive: true,
                              activeColor: FilmicColors.brassDialAccent,
                              onTap: onToggleZebra,
                            ),
                          ),
                        if (recipe.falseColorEnabled)
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: _TopPill(
                              label: 'IRE',
                              isActive: true,
                              activeColor: FilmicColors.safelightRedAccent,
                              onTap: onToggleFalseColor,
                            ),
                          ),
                        if (showLevel)
                          Padding(
                            padding: const EdgeInsets.only(
                              right: LayoutConstants.space4,
                            ),
                            child: _TopPill(
                              label:
                                  '${studioState.horizonRollDegrees.toStringAsFixed(1)}°',
                              isActive: true,
                              activeColor: FilmicColors.rangefinderGreenOk,
                              onTap: onToggleLevel ?? () {},
                            ),
                          ),
                        _TopPill(
                          pillKey: const Key('capture_mode_toggle_button'),
                          label: studioState.captureMode == CaptureMode.video
                              ? 'VIDEO'
                              : studioState.captureMode.code,
                          isActive: studioState.captureMode == CaptureMode.video ||
                              studioState.captureMode.includesDng,
                          activeColor: studioState.captureMode == CaptureMode.video
                              ? FilmicColors.safelightRedAccent
                              : FilmicColors.brassDialAccent,
                          onTap: onCycleCaptureMode,
                        ),
                        const SizedBox(width: LayoutConstants.space6),
                        _TopPill(
                          pillKey: const Key('toggle_framing_view_mode_button'),
                          label: studioState.framingViewMode.code,
                          isActive: studioState.framingViewMode ==
                              FramingViewMode.frameLines,
                          activeColor: FilmicColors.brassDialAccent,
                          onTap: onToggleFramingViewMode ?? () {},
                        ),
                        const SizedBox(width: LayoutConstants.space6),
                        _TopPill(
                          pillKey: const Key('cycle_grid_mode_button'),
                          label: studioState.gridMode == ViewfinderGridMode.none
                              ? 'Grid'
                              : studioState.gridMode.code,
                          isActive:
                              studioState.gridMode != ViewfinderGridMode.none,
                          activeColor: FilmicColors.silverHalidePrimary,
                          onTap: onCycleGridMode,
                        ),
                        const SizedBox(width: LayoutConstants.space6),
                        InkWell(
                          key: const Key('toggle_viewfinder_tools_button'),
                          borderRadius:
                              BorderRadius.circular(LayoutConstants.radiusPill),
                          onTap: onToggleToolsBar,
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: LayoutConstants.space8,
                              vertical: LayoutConstants.space4,
                            ),
                            decoration: BoxDecoration(
                              color: showToolsBar
                                  ? FilmicColors.elevatedRowSurface
                                  : FilmicColors.vulcaniteSurface,
                              borderRadius: BorderRadius.circular(
                                LayoutConstants.radiusPill,
                              ),
                              border: Border.all(
                                color: showToolsBar
                                    ? FilmicColors.brassDialAccent
                                    : FilmicColors.hairlineDivider,
                              ),
                            ),
                            child: AnimatedRotation(
                              key: const Key(
                                'viewfinder_orientation_counter_rotation',
                              ),
                              turns: studioState
                                  .captureOrientation.counterRotationTurns,
                              duration: const Duration(
                                milliseconds:
                                    LayoutConstants.counterRotationDurationMs,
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
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: <Widget>[
            _TopPill(
              pillKey: const Key('assist_toggle_split'),
              label: 'A/B',
              isActive: studioState.splitCompareEnabled,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleSplitCompare,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_peaking'),
              label: 'Peak',
              isActive: peakingActive,
              activeColor: recipe.typedPeakingColor.color,
              onTap: onToggleFocusPeaking,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_zebra'),
              label: 'Zebra',
              isActive: recipe.zebraStripesEnabled,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleZebra,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_false_color'),
              label: 'IRE',
              isActive: recipe.falseColorEnabled,
              activeColor: FilmicColors.safelightRedAccent,
              onTap: onToggleFalseColor,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_scopes_hud'),
              label: 'Scopes',
              isActive: showLiveScopes,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleLiveScopes,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_level'),
              label: 'Level',
              isActive: showLevel,
              activeColor: FilmicColors.rangefinderGreenOk,
              onTap: onToggleLevel ?? () {},
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_histogram'),
              label: 'Hist',
              isActive: showMiniHistogram,
              activeColor: FilmicColors.silverHalidePrimary,
              onTap: onToggleMiniHistogram,
            ),
            const SizedBox(width: LayoutConstants.space6),
            _TopPill(
              pillKey: const Key('assist_toggle_bayer'),
              label: studioState.useBayerRawPipeline ? 'RAW' : 'sRGB',
              isActive: studioState.useBayerRawPipeline,
              activeColor: FilmicColors.brassDialAccent,
              onTap: onToggleBayerRaw,
            ),
            if (onToggleCameraSource != null) ...<Widget>[
              const SizedBox(width: LayoutConstants.space6),
              _TopPill(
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
                _TopPill(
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

class _TopPill extends StatelessWidget {
  const _TopPill({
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
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isActive
              ? FilmicColors.elevatedRowSurface
              : FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isActive ? activeColor : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          label,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isActive ? activeColor : FilmicColors.seleniumSecondary,
            fontWeight: isActive ? FontWeight.w600 : FontWeight.w500,
          ),
        ),
      ),
    );
  }
}
