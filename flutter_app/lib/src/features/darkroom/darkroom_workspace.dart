import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';
import '../scopes/scopes_hud_panel.dart';
import '../viewfinder/viewfinder_canvas.dart';
import 'raw_metadata_inspector.dart';

/// Phone-first Darkroom & Roll viewer:
/// - Full-screen photo preview as the dominant centerpiece
/// - Single-line EXIF & non-destructive re-develop strip
/// - Optional collapsible `Info` sheet for DNG/CFA metadata and scopes
/// - Bottom thumbnail filmstrip roll
class DarkroomWorkspace extends ConsumerStatefulWidget {
  const DarkroomWorkspace({super.key});

  @override
  ConsumerState<DarkroomWorkspace> createState() => _DarkroomWorkspaceState();
}

class _DarkroomWorkspaceState extends ConsumerState<DarkroomWorkspace> {
  late final TextEditingController _deepLinkController;
  bool _showDeepLinkBar = false;
  bool _showInfoSheet = false;

  @override
  void initState() {
    super.initState();
    _deepLinkController = TextEditingController();
  }

  @override
  void dispose() {
    _deepLinkController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final selectedCapture = studioState.selectedCapture;

    if (_deepLinkController.text.isEmpty &&
        studioState.lastExportedDeepLink != null) {
      _deepLinkController.text = studioState.lastExportedDeepLink!;
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildTopBar(studioState, controller, selectedCapture),
        if (_showDeepLinkBar) _buildDeepLinkPanel(studioState, controller),
        Expanded(
          child: ViewfinderCanvas(
            gradedBmpBytes: studioState.activeGradedPreviewBmp,
            ungradedBmpBytes: studioState.activeUngradedPreviewBmp,
            gridMode: ViewfinderGridMode.none,
            lensPreset: selectedCapture?.lensPreset ?? studioState.lensPreset,
            splitCompareEnabled: studioState.splitCompareEnabled,
            splitCompareRatio: studioState.splitCompareRatio,
            falseColorEnabled: false,
            focusDistanceM:
                selectedCapture?.focusDistanceM ?? studioState.focusDistanceM,
            focusSharpnessScore: selectedCapture
                    ?.developedResult.scopes.focusSharpnessScore ??
                studioState.liveFrame.scopes.focusSharpnessScore,
            stockCode: selectedCapture?.stockPreset.code ??
                studioState.activeStockPreset.code,
            stockName: selectedCapture?.stockPreset.name ??
                studioState.activeStockPreset.name,
            onUpdateSplitRatio: controller.setSplitCompareRatio,
          ),
        ),
        _buildExifAndActionsBar(studioState, controller, selectedCapture),
        if (_showInfoSheet)
          SizedBox(
            height: 312.0,
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  const Divider(height: 1),
                  RawMetadataInspector(
                    capture: selectedCapture,
                    fallbackDngMetadata: studioState.inspectedDngMetadata,
                  ),
                  ScopesHudPanel(
                    scopes: selectedCapture?.developedResult.scopes ??
                        studioState.liveFrame.scopes,
                    displayMode: studioState.scopeDisplayMode,
                    awbAlgorithm: studioState.awbAlgorithm,
                    onSelectDisplayMode: controller.selectScopeDisplayMode,
                    onSelectAwbAlgorithm: controller.selectAwbAlgorithm,
                    onCalibrateOneShotAwb:
                        controller.triggerOneShotAwbCalibration,
                    compact: true,
                  ),
                ],
              ),
            ),
          ),
        const Divider(height: 1),
        _buildContactSheetRoll(studioState, controller),
      ],
    );
  }

  Widget _buildTopBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    CapturedFrameRecord? selectedCapture,
  ) {
    return Container(
      height: LayoutConstants.topTelemetryPlateHeight,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
      child: Row(
        children: <Widget>[
          InkWell(
            key: const Key('workspace_nav_viewfinder'),
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => controller.selectWorkspace(WorkspaceTab.viewfinder),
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
          Expanded(
            child: Text(
              selectedCapture != null
                  ? '${selectedCapture.id} · ${selectedCapture.stockPreset.name}'
                  : 'Darkroom',
              textAlign: TextAlign.center,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.bodyMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          _TopActionPill(
            buttonKey: const Key('darkroom_toggle_split_button'),
            label: 'A/B',
            isActive: studioState.splitCompareEnabled,
            onTap: controller.toggleSplitCompare,
          ),
          const SizedBox(width: LayoutConstants.space6),
          _TopActionPill(
            buttonKey: const Key('darkroom_toggle_info_button'),
            label: 'Info',
            isActive: _showInfoSheet,
            onTap: () => setState(() => _showInfoSheet = !_showInfoSheet),
          ),
          const SizedBox(width: LayoutConstants.space6),
          _TopActionPill(
            buttonKey: const Key('darkroom_toggle_deeplink_button'),
            label: 'Recipe',
            isActive: _showDeepLinkBar,
            onTap: () {
              _deepLinkController.text =
                  studioState.lastExportedDeepLink ?? '';
              setState(() => _showDeepLinkBar = !_showDeepLinkBar);
            },
          ),
          const SizedBox(width: LayoutConstants.space6),
          _TopActionPill(
            buttonKey: const Key('darkroom_share_photo_button'),
            label: 'Share',
            isActive: false,
            accentColor: FilmicColors.tungstenBlueInfo,
            onTap: controller.shareSelectedCapture,
          ),
        ],
      ),
    );
  }

  Widget _buildExifAndActionsBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    CapturedFrameRecord? rec,
  ) {
    final exifSummary = rec != null
        ? '${AppConstants.formatShutterSpeed(rec.shutterSpeedS)} · ISO ${rec.recipeSnapshot.iso} · ${rec.lensPreset.code}'
        : '16-Bit Linear DNG';

    return Container(
      height: 38.0,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space12),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              exifSummary,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.seleniumSecondary,
              ),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          _TopActionPill(
            buttonKey: const Key('darkroom_redevelop_button'),
            label: 'Grade ${studioState.activeStockPreset.code}',
            isActive: false,
            accentColor: FilmicColors.brassDialAccent,
            onTap: controller.redevelopSelectedCaptureWithActiveRecipe,
          ),
          const SizedBox(width: LayoutConstants.space6),
          _TopActionPill(
            buttonKey: const Key('darkroom_export_bundle_button'),
            label: 'Export',
            isActive: false,
            accentColor: FilmicColors.rangefinderGreenOk,
            onTap: () => controller.exportSelectedCaptureBundle(),
          ),
          const SizedBox(width: LayoutConstants.space6),
          _TopActionPill(
            buttonKey: const Key('darkroom_burst_stack_button'),
            label: '4× Burst',
            isActive: false,
            onTap: () {
              controller.selectCaptureMode(CaptureMode.burstStack4x);
              controller.triggerShutterCapture();
            },
          ),
        ],
      ),
    );
  }

  Widget _buildDeepLinkPanel(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return Container(
      color: FilmicColors.dialDeckSurface,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space6,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: TextField(
                  key: const Key('recipe_deep_link_text_field'),
                  controller: _deepLinkController,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                  ),
                  decoration: const InputDecoration(
                    isDense: true,
                    filled: true,
                    fillColor: FilmicColors.obsidianChassis,
                    border: OutlineInputBorder(
                      borderSide: BorderSide(color: FilmicColors.hairlineDivider),
                    ),
                    hintText: 'filmic://recipe?json=..., .filmic path, or /path/to/photo.dng',
                    hintStyle: FilmicTheme.microEngravedStyle,
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                      vertical: LayoutConstants.space6,
                    ),
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space8),
              _TopActionPill(
                buttonKey: const Key('apply_deep_link_button'),
                label: 'Apply .filmic',
                isActive: true,
                onTap: () => controller.importRecipeDeepLinkOrJson(
                  _deepLinkController.text,
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              _TopActionPill(
                buttonKey: const Key('darkroom_import_photo_button'),
                label: 'Import Photo',
                isActive: true,
                accentColor: FilmicColors.rangefinderGreenOk,
                onTap: () => controller.importExternalPhotoFile(
                  _deepLinkController.text,
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space4),
          Wrap(
            spacing: LayoutConstants.space6,
            runSpacing: LayoutConstants.space4,
            children: <Widget>[
              _TopActionPill(
                buttonKey: const Key('darkroom_save_filmic_button'),
                label: 'Save .filmic',
                isActive: false,
                accentColor: FilmicColors.brassDialAccent,
                onTap: () => controller.saveActiveRecipeAsFilmicFile(),
              ),
              _TopActionPill(
                buttonKey: const Key('darkroom_copy_link_button'),
                label: 'Share filmic://',
                isActive: false,
                accentColor: FilmicColors.tungstenBlueInfo,
                onTap: () async {
                  final link =
                      await controller.copyActiveRecipeDeepLinkToClipboard();
                  _deepLinkController.text = link;
                  await controller.shareActiveRecipe();
                },
              ),
              _TopActionPill(
                buttonKey: const Key('darkroom_copy_json_button'),
                label: 'Copy .filmic JSON',
                isActive: false,
                accentColor: FilmicColors.rangefinderGreenOk,
                onTap: () async {
                  final json =
                      await controller.copyActiveRecipeFilmicJsonToClipboard();
                  _deepLinkController.text = json;
                },
              ),
            ],
          ),
          if (studioState.lastExportedBundle != null) ...<Widget>[
            const SizedBox(height: LayoutConstants.space4),
            Text(
              'Exported: ${studioState.lastExportedBundle!.jpgPath}',
              key: const Key('last_exported_bundle_label'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.rangefinderGreenOk,
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildContactSheetRoll(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return Container(
      height: 58.0,
      color: FilmicColors.vulcaniteSurface,
      child: ListView.separated(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
          vertical: LayoutConstants.space6,
        ),
        itemCount: studioState.capturedRoll.length,
        separatorBuilder: (context, index) =>
            const SizedBox(width: LayoutConstants.space8),
        itemBuilder: (context, index) {
          final item = studioState.capturedRoll[index];
          final isSelected = index == studioState.selectedCaptureIndex;
          return InkWell(
            key: Key('contact_sheet_item_${item.id}'),
            borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
            onTap: () => controller.selectCapturedFrame(index),
            child: Container(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space8,
                vertical: LayoutConstants.space4,
              ),
              decoration: BoxDecoration(
                color: isSelected
                    ? FilmicColors.elevatedRowSurface
                    : Colors.transparent,
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                border: Border.all(
                  color: isSelected
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.hairlineDivider,
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  ClipRRect(
                    borderRadius: BorderRadius.circular(3.0),
                    child: Image.memory(
                      item.developedResult.previewBmpBytes,
                      width: 28.0,
                      height: 36.0,
                      fit: BoxFit.cover,
                      gaplessPlayback: true,
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: <Widget>[
                      Text(
                        '${item.id} · ${item.stockPreset.code}',
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: isSelected
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      Text(
                        '${item.captureMode.code} · ${(item.jpegSizeBytes / 1024).toStringAsFixed(0)} KB',
                        style: FilmicTheme.microEngravedStyle,
                      ),
                    ],
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class _TopActionPill extends StatelessWidget {
  const _TopActionPill({
    required this.label,
    required this.isActive,
    required this.onTap,
    this.buttonKey,
    this.accentColor,
  });

  final Key? buttonKey;
  final String label;
  final bool isActive;
  final VoidCallback onTap;
  final Color? accentColor;

  @override
  Widget build(BuildContext context) {
    final activeColor = accentColor ?? FilmicColors.brassDialAccent;
    return InkWell(
      key: buttonKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isActive ? FilmicColors.elevatedRowSurface : Colors.transparent,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isActive || accentColor != null
                ? activeColor
                : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          label,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isActive || accentColor != null
                ? activeColor
                : FilmicColors.seleniumSecondary,
          ),
        ),
      ),
    );
  }
}
