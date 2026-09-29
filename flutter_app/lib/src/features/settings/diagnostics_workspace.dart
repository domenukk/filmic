import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';

/// Compact Engine & Camera Source settings sheet with `← Camera` navigation.
class DiagnosticsWorkspace extends ConsumerWidget {
  const DiagnosticsWorkspace({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final info = studioState.engineInfo;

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
                'Engine & Pipeline',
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
                _DiagRow(
                  label: 'Engine',
                  value: 'filmic_engine v${info.engineVersion}',
                ),
                const Divider(height: 1),
                _DiagRow(
                  label: 'Compute Backend',
                  value: info.activeBackend,
                  valueColor: FilmicColors.rangefinderGreenOk,
                ),
                const Divider(height: 1),
                _DiagRow(
                  label: 'WGSL Kernels',
                  value: '${info.compiledKernelCount} Verified Shaders',
                ),
                const Divider(height: 1),
                _DiagRow(
                  label: 'Film Stocks',
                  value:
                      '${info.filmStockCount} Stocks · ${info.embeddedLutCount} 33³ LUTs',
                ),
                const Divider(height: 1),
                _DiagRow(
                  label: 'Frame Latency',
                  value:
                      '${studioState.liveFrame.processingTimeMs.toStringAsFixed(1)} ms (${studioState.liveFrame.width}×${studioState.liveFrame.height})',
                  valueColor: FilmicColors.brassDialAccent,
                ),
                const Divider(height: 1),
                for (final mode in CameraFeedSourceMode.values) ...<Widget>[
                  _FeedSourceRow(
                    mode: mode,
                    isSelected: studioState.feedSourceMode == mode,
                    onSelect: () => controller.selectFeedSourceMode(mode),
                  ),
                  const Divider(height: 1),
                ],
                for (final (shaderFile, stageTitle, description)
                    in AppConstants.wgslPipelineStages) ...<Widget>[
                  _ShaderStageRow(
                    shaderFile: shaderFile,
                    stageTitle: stageTitle,
                    description: description,
                  ),
                  const Divider(height: 1),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _DiagRow extends StatelessWidget {
  const _DiagRow({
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
            width: 120.0,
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

class _ShaderStageRow extends StatelessWidget {
  const _ShaderStageRow({
    required this.shaderFile,
    required this.stageTitle,
    required this.description,
  });

  final String shaderFile;
  final String stageTitle;
  final String description;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space8,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  stageTitle,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                Text(description, style: FilmicTheme.microEngravedStyle),
              ],
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Text(
            shaderFile,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.brassDialAccent,
            ),
          ),
        ],
      ),
    );
  }
}
