import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/api.dart';
import '../../rust/scopes.dart';
import '../../state/filmic_controller.dart';
import '../dials/tactile_dial_row.dart';

/// Photographer-centric Camera Settings workspace (`← Camera` navigation)
/// with camera source selection, capture format, framing grid, color gamut,
/// auto white balance mode, and quick emulsion dials.
class DiagnosticsWorkspace extends ConsumerWidget {
  const DiagnosticsWorkspace({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final info = studioState.engineInfo;
    final recipe = studioState.activeRecipe;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Container(
          height: LayoutConstants.topTelemetryPlateHeight,
          padding:
              const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
          child: Row(
            children: <Widget>[
              InkWell(
                key: const Key('workspace_nav_viewfinder'),
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: () =>
                    controller.selectWorkspace(WorkspaceTab.viewfinder),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                    vertical: LayoutConstants.space4,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      const Icon(
                        Icons.arrow_back_ios_new,
                        size: 13.0,
                        color: FilmicColors.silverHalidePrimary,
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                      Text(
                        'Camera',
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              const Spacer(),
              Text(
                'Camera Settings',
                style: FilmicTheme.bodyMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const Spacer(),
              const SizedBox(width: 48.0),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                const _SectionLabel(
                  title: StringConstants.settingsCameraSourceSection,
                ),
                for (final mode in CameraFeedSourceMode.values) ...<Widget>[
                  _FeedSourceRow(
                    mode: mode,
                    isSelected: studioState.feedSourceMode == mode,
                    onSelect: () => controller.selectFeedSourceMode(mode),
                  ),
                  const Divider(height: 1),
                ],
                _SummaryRow(
                  label: StringConstants.settingsLiveStatusLabel,
                  value: _liveStatusText(studioState.liveCameraStatus),
                  valueColor: _liveStatusColor(studioState.liveCameraStatus),
                ),
                const Divider(height: 1),
                if (studioState.feedSourceMode ==
                    CameraFeedSourceMode.calibrationBench) ...<Widget>[
                  _SettingsPillRow(
                    label: StringConstants.settingsBenchSceneLabel,
                    children: <Widget>[
                      for (final scene in SyntheticScenePreset.values)
                        _ChoicePill(
                          pillKey: Key('bench_scene_${scene.name}'),
                          label: scene.code,
                          isSelected: studioState.scenePreset == scene,
                          onTap: () => controller.selectScenePreset(scene),
                        ),
                    ],
                  ),
                  const Divider(height: 1),
                ],
                const _SectionLabel(title: 'CAPTURE & FRAMING'),
                _SettingsPillRow(
                  label: 'Format',
                  children: <Widget>[
                    for (final mode in CaptureMode.values)
                      _ChoicePill(
                        label: mode.code,
                        isSelected: studioState.captureMode == mode,
                        onTap: () => controller.selectCaptureMode(mode),
                      ),
                  ],
                ),
                const Divider(height: 1),
                _SettingsPillRow(
                  label: StringConstants.settingsOutputResolutionLabel,
                  children: <Widget>[
                    for (final res in OutputResolution.values)
                      _ChoicePill(
                        pillKey: Key('output_resolution_${res.name}'),
                        label: res.code,
                        isSelected: studioState.outputResolution == res,
                        onTap: () => controller.setOutputResolution(res),
                      ),
                  ],
                ),
                const Divider(height: 1),
                _SettingsPillRow(
                  label: 'Framing Grid',
                  children: <Widget>[
                    for (final grid in ViewfinderGridMode.values)
                      _ChoicePill(
                        label: grid.code,
                        isSelected: studioState.gridMode == grid,
                        onTap: () => controller.selectGridMode(grid),
                      ),
                  ],
                ),
                const Divider(height: 1),
                _SettingsPillRow(
                  label: 'Color Space',
                  children: <Widget>[
                    for (final space in OutputColorSpace.values)
                      _ChoicePill(
                        label: space.code,
                        isSelected: recipe.typedColorSpace == space,
                        onTap: () => controller.updateRecipe(
                          recipe.copyWith(colorSpace: space.rustKey),
                        ),
                      ),
                  ],
                ),
                const Divider(height: 1),
                _SettingsPillRow(
                  label: 'Auto WB',
                  children: <Widget>[
                    for (final algo in AwbAlgorithm.values)
                      _ChoicePill(
                        label: algo.code,
                        isSelected: studioState.awbAlgorithm == algo,
                        onTap: () => controller.selectAwbAlgorithm(algo),
                      ),
                  ],
                ),
                const Divider(height: 1),
                const _SectionLabel(title: 'EMULSION & OPTICS'),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                    vertical: LayoutConstants.space2,
                  ),
                  child: TactileDialRow(
                    label: 'Grain Strength',
                    value: recipe.grainAmount,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                    defaultValue: 0.15,
                    formatted: '${(recipe.grainAmount * 100).round()}%',
                    onChanged: controller.setGrainAmount,
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                    vertical: LayoutConstants.space2,
                  ),
                  child: TactileDialRow(
                    label: 'Grain Size',
                    value: recipe.grainRoughness,
                    min: 0.0,
                    max: 2.0,
                    step: 0.05,
                    defaultValue: 0.45,
                    formatted: '${recipe.grainRoughness.toStringAsFixed(2)}×',
                    onChanged: controller.setGrainRoughness,
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                    vertical: LayoutConstants.space2,
                  ),
                  child: TactileDialRow(
                    label: 'Halation',
                    value: recipe.halationAmount,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                    defaultValue: 0.0,
                    accentColor: FilmicColors.safelightRedAccent,
                    formatted: '${(recipe.halationAmount * 100).round()}%',
                    onChanged: controller.setHalationAmount,
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                    vertical: LayoutConstants.space2,
                  ),
                  child: TactileDialRow(
                    label: 'Vignette',
                    value: recipe.vignetteAmount,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                    defaultValue: 0.18,
                    formatted: '${(recipe.vignetteAmount * 100).round()}%',
                    onChanged: controller.setVignetteAmount,
                  ),
                ),
                const Divider(height: 1),
                const _SectionLabel(title: 'STUDIO SUMMARY'),
                _SummaryRow(
                  label: 'Active Stock',
                  value:
                      '${studioState.activeStockPreset.name} · ISO ${studioState.activeStockPreset.isoNative}',
                  valueColor: FilmicColors.brassDialAccent,
                ),
                const Divider(height: 1),
                _SummaryRow(
                  label: 'Film Library',
                  value:
                      '${info.filmStockCount} Stocks · ${info.embeddedLutCount} Built-in Color Profiles',
                ),
                const Divider(height: 1),
                _SummaryRow(
                  label: 'Sensor Mode',
                  value:
                      '${studioState.useBayerRawPipeline ? "RAW" : "Standard"} (${_frameSizeText(studioState.liveFrame)})',
                  valueColor: FilmicColors.rangefinderGreenOk,
                ),
                const Divider(height: 1),
                _SummaryRow(
                  label: 'Captured Roll',
                  value: '${studioState.capturedRoll.length} Frames',
                ),
                const Divider(height: 1),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

String _liveStatusText(LiveCameraStatus status) => switch (status) {
      LiveCameraIdle() => StringConstants.liveStatusIdle,
      LiveCameraConnecting() => StringConstants.liveStatusConnecting,
      LiveCameraStreaming() => StringConstants.liveStatusStreaming,
      LiveCameraUnavailable(:final reason) =>
        '${StringConstants.liveStatusUnavailable}: $reason',
    };

Color _liveStatusColor(LiveCameraStatus status) => switch (status) {
      LiveCameraStreaming() => FilmicColors.rangefinderGreenOk,
      LiveCameraUnavailable() => FilmicColors.safelightRedAccent,
      LiveCameraIdle() || LiveCameraConnecting() =>
        FilmicColors.seleniumSecondary,
    };

String _frameSizeText(LiveViewfinderFrame? frame) => switch (frame) {
      final LiveViewfinderFrame live => '${live.width}×${live.height}',
      null => StringConstants.sensorModeNoFrame,
    };

class _SectionLabel extends StatelessWidget {
  const _SectionLabel({required this.title});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Container(
      color: FilmicColors.obsidianChassis,
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space10,
        LayoutConstants.space12,
        LayoutConstants.space6,
      ),
      child: Text(
        title,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.seleniumSecondary,
          letterSpacing: 0.5,
        ),
      ),
    );
  }
}

class _SettingsPillRow extends StatelessWidget {
  const _SettingsPillRow({
    required this.label,
    required this.children,
  });

  final String label;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: 96.0,
            child: Text(label, style: FilmicTheme.captionMonoStyle),
          ),
          Expanded(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: <Widget>[
                  for (final child in children)
                    Padding(
                      padding:
                          const EdgeInsets.only(right: LayoutConstants.space6),
                      child: child,
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ChoicePill extends StatelessWidget {
  const _ChoicePill({
    required this.label,
    required this.isSelected,
    required this.onTap,
    this.pillKey,
  });

  final Key? pillKey;
  final String label;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: pillKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isSelected
              ? FilmicColors.elevatedRowSurface
              : FilmicColors.vulcaniteSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          label,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.seleniumSecondary,
            fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
          ),
        ),
      ),
    );
  }
}

class _SummaryRow extends StatelessWidget {
  const _SummaryRow({
    required this.label,
    required this.value,
    this.valueColor = FilmicColors.silverHalidePrimary,
  });

  final String label;
  final String value;
  final Color valueColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space10,
      ),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: 112.0,
            child: Text(label, style: FilmicTheme.captionMonoStyle),
          ),
          Expanded(
            child: Text(
              value,
              textAlign: TextAlign.right,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: valueColor,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _FeedSourceRow extends StatelessWidget {
  const _FeedSourceRow({
    required this.mode,
    required this.isSelected,
    required this.onSelect,
  });

  final CameraFeedSourceMode mode;
  final bool isSelected;
  final VoidCallback onSelect;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: Key('feed_source_${mode.name}'),
      onTap: onSelect,
      child: Container(
        color: isSelected
            ? FilmicColors.elevatedRowSurface
            : FilmicColors.vulcaniteSurface,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
          vertical: LayoutConstants.space10,
        ),
        child: Row(
          children: <Widget>[
            Icon(
              isSelected
                  ? Icons.radio_button_checked
                  : Icons.radio_button_unchecked,
              size: 14.0,
              color: isSelected
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.engravingMuted,
            ),
            const SizedBox(width: LayoutConstants.space10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    mode.label,
                    style: FilmicTheme.bodyMonoStyle.copyWith(
                      color: isSelected
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  Text(mode.description, style: FilmicTheme.microEngravedStyle),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
