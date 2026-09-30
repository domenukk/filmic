import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';
import '../scopes/scopes_hud_panel.dart';
import '../viewfinder/focus_exposure_hud_overlay.dart';
import '../viewfinder/viewfinder_canvas.dart';
import '../viewfinder/viewfinder_plate.dart';
import 'film_roll_contact_sheet.dart';
import 'raw_metadata_inspector.dart';
import 'video_clip_player_card.dart';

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
  static final Uint8List _emptyBmpBytes = Uint8List(0);

  late final TextEditingController _deepLinkController;
  bool _showDeepLinkBar = false;
  bool _showInfoSheet = false;
  bool _showRollControls = false;
  String? _loadedUngradedFrameId;
  Uint8List? _loadedUngradedBmpBytes;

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

  void _ensureUngradedPreviewLoaded(
    FilmicStudioController controller,
    CapturedFrameRecord capture,
  ) {
    if (_loadedUngradedFrameId == capture.id &&
        _loadedUngradedBmpBytes != null) {
      return;
    }
    final requestedId = capture.id;
    _loadedUngradedFrameId = requestedId;
    var resolvedSynchronously = false;
    controller.loadUngradedPreview(requestedId).then(
      (bytes) {
        if (!mounted || _loadedUngradedFrameId != requestedId) {
          return;
        }
        if (!resolvedSynchronously) {
          _loadedUngradedBmpBytes = bytes;
        } else {
          setState(() {
            _loadedUngradedBmpBytes = bytes;
          });
        }
      },
      onError: (Object _) {},
    );
    resolvedSynchronously = true;
  }

  @override
  Widget build(BuildContext context) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final selectedCapture = studioState.selectedCapture;
    final selectedVideoClip = studioState.selectedVideoClip;

    if (studioState.splitCompareEnabled && selectedCapture != null) {
      _ensureUngradedPreviewLoaded(controller, selectedCapture);
    }

    if (_deepLinkController.text.isEmpty &&
        studioState.lastExportedDeepLink != null) {
      _deepLinkController.text = studioState.lastExportedDeepLink!;
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildTopBar(studioState, controller, selectedCapture),
        if (studioState.filmRollSession.isLoaded ||
            studioState.filmRollSession.phase != FilmRollPhase.unloaded ||
            _showRollControls)
          FilmRollModeControls(
            studioState: studioState,
            controller: controller,
          ),
        if (selectedVideoClip != null)
          VideoClipPlayerCard(
            clip: selectedVideoClip,
            controller: controller,
            allClips: studioState.capturedVideoClips,
          ),
        if (_showDeepLinkBar) _buildDeepLinkPanel(studioState, controller),
        Expanded(
          child: studioState.filmRollSession.arePreviewsHidden
              ? NoPeekingHiddenPreviewCard(
                  session: studioState.filmRollSession,
                )
              : switch (selectedCapture) {
                  final CapturedFrameRecord capture => LayoutBuilder(
                      builder: (context, constraints) {
                        Offset normalizePos(Offset local) {
                          final w = constraints.maxWidth > 0
                              ? constraints.maxWidth
                              : 360.0;
                          final h = constraints.maxHeight > 0
                              ? constraints.maxHeight
                              : 480.0;
                          return Offset(
                            (local.dx / w).clamp(0.0, 1.0),
                            (local.dy / h).clamp(0.0, 1.0),
                          );
                        }

                        return GestureDetector(
                          key: const Key('darkroom_loupe_gesture_detector'),
                          behavior: HitTestBehavior.opaque,
                          onLongPressStart: (details) =>
                              controller.setDarkroomOneToOneLoupe(
                            active: true,
                            normalizedPosition:
                                normalizePos(details.localPosition),
                          ),
                          onLongPressMoveUpdate: (details) =>
                              controller.setDarkroomOneToOneLoupe(
                            active: true,
                            normalizedPosition:
                                normalizePos(details.localPosition),
                          ),
                          onLongPressEnd: (_) =>
                              controller.setDarkroomOneToOneLoupe(
                            active: false,
                          ),
                          onLongPressCancel: () =>
                              controller.setDarkroomOneToOneLoupe(
                            active: false,
                          ),
                          child: Stack(
                            fit: StackFit.expand,
                            children: <Widget>[
                              ViewfinderCanvas(
                                gradedBmpBytes: capture.summary.previewBmpBytes,
                                ungradedBmpBytes:
                                    _loadedUngradedFrameId == capture.id
                                        ? (_loadedUngradedBmpBytes ??
                                            _emptyBmpBytes)
                                        : _emptyBmpBytes,
                                gridMode: ViewfinderGridMode.none,
                                lensPreset: capture.lensPreset,
                                framingViewMode: capture.showFullNegative
                                    ? FramingViewMode.frameLines
                                    : FramingViewMode.cropView,
                                cropFactor: studioState
                                        .routeForPreset(capture.lensPreset)
                                        ?.cropFactor ??
                                    LayoutConstants.unscaledCropFactor,
                                splitCompareEnabled:
                                    studioState.splitCompareEnabled,
                                splitCompareRatio:
                                    studioState.splitCompareRatio,
                                falseColorEnabled: false,
                                focusDistanceM: capture.focusDistanceM,
                                focusSharpnessScore: capture
                                    .summary.scopes.focusSharpnessScore,
                                stockCode: capture.stockPreset.code,
                                stockName: capture.stockPreset.name,
                                onUpdateSplitRatio:
                                    controller.setSplitCompareRatio,
                              ),
                              if (studioState
                                  .focusExposureHud.darkroomOneToOneLoupeActive)
                                DarkroomOneToOneLoupeOverlay(
                                  normalizedPosition: studioState
                                      .focusExposureHud.darkroomLoupeNormalized,
                                  previewBmpBytes:
                                      capture.summary.previewBmpBytes,
                                ),
                            ],
                          ),
                        );
                      },
                    ),
                  null => const ViewfinderPlate(
                      key: Key('viewfinder_plate_emptyRoll'),
                      kind: ViewfinderPlateKind.emptyRoll,
                    ),
                },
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
                  if (selectedCapture != null)
                    ScopesHudPanel(
                      scopes: selectedCapture.summary.scopes,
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
        FilmRollContactSheet(
          key: const Key('film_roll_contact_sheet'),
          studioState: studioState,
          controller: controller,
        ),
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
              selectedCapture?.id ?? 'Darkroom',
              textAlign: TextAlign.center,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w700,
                letterSpacing: 0.3,
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space4),
          Flexible(
            flex: 2,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerRight,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  _TopActionPill(
                    buttonKey: const Key('darkroom_toggle_roll_controls_button'),
                    label: studioState.filmRollSession.isLoaded
                        ? 'Roll'
                        : (_showRollControls ? 'Hide' : '+ Roll'),
                    isActive:
                        studioState.filmRollSession.isLoaded || _showRollControls,
                    onTap: () =>
                        setState(() => _showRollControls = !_showRollControls),
                  ),
                const SizedBox(width: LayoutConstants.space4),
                _TopActionPill(
                  buttonKey: const Key('darkroom_show_full_negative_toggle'),
                  label: StringConstants.darkroomFullNegativeLabel,
                  isActive: selectedCapture?.showFullNegative ?? false,
                  onTap: controller.toggleSelectedCaptureFullNegative,
                ),
                const SizedBox(width: LayoutConstants.space4),
                _TopActionPill(
                  buttonKey: const Key('darkroom_toggle_split_button'),
                  label: 'A/B',
                  isActive: studioState.splitCompareEnabled,
                  onTap: controller.toggleSplitCompare,
                ),
                const SizedBox(width: LayoutConstants.space4),
                _TopActionPill(
                  buttonKey: const Key('darkroom_toggle_info_button'),
                  label: 'Info',
                  isActive: _showInfoSheet,
                  onTap: () =>
                      setState(() => _showInfoSheet = !_showInfoSheet),
                ),
                const SizedBox(width: LayoutConstants.space4),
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
                const SizedBox(width: LayoutConstants.space4),
                _TopActionPill(
                  buttonKey: const Key('darkroom_share_photo_button'),
                  label: 'Share',
                  isActive: false,
                  accentColor: FilmicColors.tungstenBlueInfo,
                  onTap: controller.shareSelectedCapture,
                ),
              ],
            ),
          ),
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
