import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_export_menu.dart';
import 'darkroom_more_menu.dart';
import 'darkroom_stack_switcher.dart';
import 'darkroom_workspace_panels.dart';

Widget _buildCompactFrostedPillRow({
  required Widget leading,
  required String label,
  required FontWeight fontWeight,
}) {
  return Padding(
    padding: const EdgeInsets.symmetric(
      horizontal: LayoutConstants.space12,
      vertical: LayoutConstants.space6,
    ),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        leading,
        const SizedBox(width: LayoutConstants.space8),
        Flexible(
          child: FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.centerLeft,
            child: Text(
              label,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: fontWeight,
                fontFeatures: const <ui.FontFeature>[
                  ui.FontFeature.tabularFigures(),
                ],
              ),
            ),
          ),
        ),
      ],
    ),
  );
}

/// Sleek compact frosted CTA pill shown when viewing an undeveloped `RAW-only`
/// negative (`selectedCapture.isRawOnly && !selectedCapture.isDeveloping`),
/// opening Film Lab in 1 tap (`controller.openSelectedPhotoInFilmLab()`).
class DarkroomRawOnlyDevelopPill extends StatelessWidget {
  const DarkroomRawOnlyDevelopPill({
    super.key,
    required this.onDevelopInFilmLab,
    this.label = StringConstants.darkroomRawOnlyDevelopCtaLabel,
    this.tooltip = FilmicDarkroomStrings.darkroomRawOnlyDevelopTooltip,
    this.pillWidgetKey = pillKey,
  });

  static const Key pillKey = FilmicDarkroomKeys.darkroomRawOnlyDevelopPill;

  final VoidCallback onDevelopInFilmLab;
  final String label;
  final String tooltip;
  final Key pillWidgetKey;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(
      LayoutConstants.frostedOverlayCompactRadius,
    );
    return Semantics(
      key: pillWidgetKey,
      container: true,
      button: true,
      excludeSemantics: true,
      label: label,
      onTap: onDevelopInFilmLab,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: FilmicFrostedOverlaySurface(
          borderRadius: radius,
          child: Material(
            type: MaterialType.transparency,
            child: InkWell(
              borderRadius: radius,
              onTap: onDevelopInFilmLab,
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: _buildCompactFrostedPillRow(
                  leading: const RawNegativeBadgeVectorIcon(
                    size: LayoutConstants.settingsIconSize,
                    color: FilmicColors.brassDialAccent,
                  ),
                  label: label,
                  fontWeight: FontWeight.w700,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Non-blocking compact frosted status indicator shown when viewing a queued or
/// developing frame (`selectedCapture.isDeveloping && !isChromeHidden`),
/// surfacing the live Rust/queue stage, queue depth, tabular elapsed seconds
/// once `>= 1.5 s`, and an explicit borderless `Cancel` action.
class DarkroomDevelopingStatusPill extends StatefulWidget {
  const DarkroomDevelopingStatusPill({
    super.key,
    required this.developingCount,
    this.stageDescription,
    this.startedAt,
    this.onCancel,
  });

  static const Key badgeKey = FilmicDarkroomKeys.darkroomDevelopingStatusBadge;
  static const Key cancelButtonKey =
      FilmicDarkroomKeys.darkroomDevelopingCancelButton;
  static const double elapsedDisplayThresholdSeconds = 1.5;

  final int developingCount;
  final String? stageDescription;
  final DateTime? startedAt;
  final VoidCallback? onCancel;

  @override
  State<DarkroomDevelopingStatusPill> createState() =>
      _DarkroomDevelopingStatusPillState();
}

class _DarkroomDevelopingStatusPillState
    extends State<DarkroomDevelopingStatusPill> {
  static const Duration _elapsedTickInterval = Duration(milliseconds: 250);
  static const double _elapsedReadoutWidth = 38.0;
  static const double _millisPerSecond = 1000.0;

  late DateTime _anchorTime;
  Timer? _elapsedTimer;
  double _elapsedSeconds = 0.0;

  @override
  void initState() {
    super.initState();
    _anchorTime = widget.startedAt?.toUtc() ?? DateTime.now().toUtc();
    _elapsedSeconds = _computeElapsedSeconds();
    _elapsedTimer = Timer.periodic(_elapsedTickInterval, (_) {
      if (!mounted) {
        return;
      }
      final nextSeconds = _computeElapsedSeconds();
      final wasVisible =
          _elapsedSeconds >=
          DarkroomDevelopingStatusPill.elapsedDisplayThresholdSeconds;
      final isVisible =
          nextSeconds >=
          DarkroomDevelopingStatusPill.elapsedDisplayThresholdSeconds;
      if (isVisible || wasVisible) {
        setState(() {
          _elapsedSeconds = nextSeconds;
        });
      }
    });
  }

  @override
  void didUpdateWidget(covariant DarkroomDevelopingStatusPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.startedAt != widget.startedAt && widget.startedAt != null) {
      _anchorTime = widget.startedAt!.toUtc();
      _elapsedSeconds = _computeElapsedSeconds();
    }
  }

  @override
  void dispose() {
    _elapsedTimer?.cancel();
    super.dispose();
  }

  double _computeElapsedSeconds() {
    final diffMs = DateTime.now()
        .toUtc()
        .difference(_anchorTime)
        .inMilliseconds;
    return diffMs <= 0 ? 0.0 : diffMs / _millisPerSecond;
  }

  String _resolveStatusText() {
    final stage = widget.stageDescription?.trim();
    final baseLabel = (stage != null && stage.isNotEmpty)
        ? stage
        : FilmicDarkroomStrings.darkroomDevelopingStatusLabel;
    if (widget.developingCount > 1) {
      return '$baseLabel (${widget.developingCount}'
          '${StringConstants.darkroomDevelopingQueueCountSuffix}';
    }
    return baseLabel;
  }

  @override
  Widget build(BuildContext context) {
    final statusText = _resolveStatusText();
    final showElapsed =
        _elapsedSeconds >=
        DarkroomDevelopingStatusPill.elapsedDisplayThresholdSeconds;
    final elapsedText = '${_elapsedSeconds.toStringAsFixed(1)}s';
    final onCancel = widget.onCancel;

    final row = Padding(
      padding: EdgeInsets.only(
        left: LayoutConstants.space12,
        right: onCancel != null
            ? LayoutConstants.space4
            : LayoutConstants.space12,
        top: onCancel != null ? 0.0 : LayoutConstants.space6,
        bottom: onCancel != null ? 0.0 : LayoutConstants.space6,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          const SizedBox.square(
            dimension: LayoutConstants.developingStatusSpinnerSize,
            child: CircularProgressIndicator(
              strokeWidth: LayoutConstants.fineProgressStroke,
              color: FilmicColors.brassDialAccent,
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Flexible(
            child: Text(
              statusText,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
                fontFeatures: const <ui.FontFeature>[
                  ui.FontFeature.tabularFigures(),
                ],
              ),
            ),
          ),
          if (showElapsed) ...<Widget>[
            const SizedBox(width: LayoutConstants.space6),
            SizedBox(
              width: _elapsedReadoutWidth,
              child: Text(
                elapsedText,
                textAlign: TextAlign.right,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                  fontFeatures: const <ui.FontFeature>[
                    ui.FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ),
          ],
          if (onCancel != null) ...<Widget>[
            const SizedBox(width: LayoutConstants.space4),
            Tooltip(
              message: FilmicDarkroomStrings.darkroomDevelopingCancelTooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              child: Material(
                type: MaterialType.transparency,
                child: InkWell(
                  key: DarkroomDevelopingStatusPill.cancelButtonKey,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: onCancel,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minWidth: LayoutConstants.minTouchTargetSize,
                      minHeight: LayoutConstants.minTouchTargetSize,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space8,
                      ),
                      child: Center(
                        child: Text(
                          FilmicDarkroomStrings.darkroomDevelopingCancelLabel,
                          maxLines: 1,
                          softWrap: false,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.seleniumSecondary,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ],
      ),
    );

    final pill = FilmicFrostedOverlaySurface(
      borderRadius: BorderRadius.circular(
        LayoutConstants.frostedOverlayCompactRadius,
      ),
      absorbInertTaps: onCancel != null,
      child: row,
    );

    return Semantics(
      key: DarkroomDevelopingStatusPill.badgeKey,
      container: true,
      label: statusText,
      child: onCancel != null ? pill : IgnorePointer(child: pill),
    );
  }
}

/// Subtle borderless 1-tap exit pill shown in Darkroom while A/B split compare
/// is active so touch and tablet photographers can exit without a hardware key.
class DarkroomSplitCompareExitPill extends StatelessWidget {
  const DarkroomSplitCompareExitPill({
    super.key,
    required this.onExitSplitCompare,
  });

  static const Key pillKey = FilmicDarkroomKeys.darkroomExitSplitComparePill;

  final VoidCallback onExitSplitCompare;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(
      LayoutConstants.frostedOverlayCompactRadius,
    );
    return Semantics(
      key: pillKey,
      container: true,
      button: true,
      excludeSemantics: true,
      label: FilmicDarkroomStrings.darkroomExitSplitCompareTooltip,
      onTap: onExitSplitCompare,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomExitSplitCompareTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: FilmicFrostedOverlaySurface(
          borderRadius: radius,
          child: Material(
            type: MaterialType.transparency,
            child: InkWell(
              borderRadius: radius,
              onTap: onExitSplitCompare,
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minWidth: LayoutConstants.minTouchTargetSize,
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      const SplitCompareVectorIcon(
                        size: LayoutConstants.inlineIconSize,
                        isActive: true,
                        color: FilmicColors.brassDialAccent,
                      ),
                      const SizedBox(width: LayoutConstants.space8),
                      Text(
                        FilmicDarkroomStrings.darkroomExitSplitCompareLabel,
                        maxLines: 1,
                        softWrap: false,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space6),
                      const HudAuxiliaryVectorIcon(
                        kind: HudAuxiliaryVectorKind.close,
                        size: LayoutConstants.toolsCloseIconSize,
                        color: FilmicColors.seleniumSecondary,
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
}

/// Vertically ordered floating Darkroom stage pills (`Developing…`, `RAW-Only`
/// CTA, `DarkroomSplitCompareExitPill`, `DarkroomStackSwitcherPill`, and
/// `DarkroomQuickUndoBanner`) positioned cleanly above the bottom action bar
/// with zero overlap.
class DarkroomFloatingStagePillsColumn extends StatelessWidget {
  const DarkroomFloatingStagePillsColumn({
    super.key,
    required this.studioState,
    required this.controller,
    required this.selection,
    required this.activeDrawer,
    required this.isChromeHidden,
    this.alignQuickUndoEnd = false,
    this.omitQuickUndoBanner = false,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final RollItem? selection;
  final DarkroomActiveDrawer activeDrawer;
  final bool isChromeHidden;
  final bool alignQuickUndoEnd;
  final bool omitQuickUndoBanner;

  @override
  Widget build(BuildContext context) {
    final photoItem = selection is PhotoRollItem
        ? selection as PhotoRollItem
        : null;
    final videoClip = selection is VideoRollItem
        ? selection as VideoRollItem
        : null;
    final selectedCapture = photoItem?.photo;
    final showDevelopingPill =
        !isChromeHidden &&
        selectedCapture != null &&
        selectedCapture.isDeveloping;
    final showRawOnlyPill =
        !isChromeHidden &&
        activeDrawer == DarkroomActiveDrawer.none &&
        selectedCapture != null &&
        selectedCapture.isRawOnly &&
        !selectedCapture.isDeveloping;
    final showLogOnlyPill =
        !isChromeHidden &&
        activeDrawer == DarkroomActiveDrawer.none &&
        videoClip != null &&
        videoClip.isLogOnly;
    final showPhotoStackSwitcher =
        !isChromeHidden &&
        activeDrawer == DarkroomActiveDrawer.none &&
        photoItem != null &&
        photoItem.isStacked &&
        selectedCapture != null;
    final showVideoStackSwitcher =
        !isChromeHidden &&
        activeDrawer == DarkroomActiveDrawer.none &&
        videoClip != null &&
        videoClip.isStacked;
    final showSplitCompareExitPill =
        !isChromeHidden &&
        studioState.splitCompareEnabled &&
        ((selectedCapture != null &&
                !selectedCapture.isDeveloping &&
                !selectedCapture.isRawOnly) ||
            (videoClip != null &&
                videoClip.is10BitLog &&
                !videoClip.isDeveloping));
    final banner = studioState.quickUndoBanner;

    final activeStageDescription = switch (studioState.captureStatus) {
      CaptureStatusInProgress(:final stageDescription) => stageDescription,
      _ => null,
    };
    final pills = <Widget>[
      if (showDevelopingPill)
        DarkroomDevelopingStatusPill(
          developingCount: countActiveDevelopingCaptures(studioState),
          stageDescription: activeStageDescription,
          startedAt: selectedCapture.capturedAt,
          onCancel: () =>
              unawaited(controller.trashPhotoById(selectedCapture.id)),
        ),
      if (showSplitCompareExitPill)
        DarkroomSplitCompareExitPill(
          onExitSplitCompare: controller.toggleSplitCompare,
        ),
      if (showRawOnlyPill)
        DarkroomRawOnlyDevelopPill(
          onDevelopInFilmLab: controller.openSelectedPhotoInFilmLab,
        ),
      if (showLogOnlyPill)
        DarkroomRawOnlyDevelopPill(
          pillWidgetKey: FilmicDarkroomKeys.darkroomLogOnlyDevelopPill,
          label: StringConstants.darkroomLogOnlyDevelopCtaLabel,
          tooltip: FilmicDarkroomStrings.darkroomLogOnlyDevelopTooltip,
          onDevelopInFilmLab: controller.openSelectedPhotoInFilmLab,
        ),
      if (showPhotoStackSwitcher)
        DarkroomStackSwitcherPill(
          item: photoItem,
          selectedCapture: selectedCapture,
          controller: controller,
        ),
      if (showVideoStackSwitcher)
        DarkroomStackSwitcherPill.forVideo(
          clip: videoClip,
          studioState: studioState,
          controller: controller,
        ),
      if (!omitQuickUndoBanner && banner != null)
        DarkroomQuickUndoBanner(
          banner: banner,
          onUndo: () => unawaited(controller.undoLastQuickAction()),
          onDismiss: controller.dismissQuickUndoBanner,
        ),
    ];

    if (pills.isEmpty) {
      return const SizedBox.shrink();
    }

    final isFlushStripOnly =
        !alignQuickUndoEnd &&
        pills.length == 1 &&
        pills.first is DarkroomQuickUndoBanner;
    return Padding(
      padding: isFlushStripOnly
          ? EdgeInsets.zero
          : const EdgeInsets.fromLTRB(
              LayoutConstants.space12,
              0.0,
              LayoutConstants.space12,
              LayoutConstants.space8,
            ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          for (var i = 0; i < pills.length; i++) ...<Widget>[
            if (i > 0) const SizedBox(height: LayoutConstants.space6),
            if (pills[i] is DarkroomQuickUndoBanner && !alignQuickUndoEnd)
              pills[i]
            else
              Align(
                alignment:
                    alignQuickUndoEnd && pills[i] is DarkroomQuickUndoBanner
                    ? Alignment.centerRight
                    : Alignment.center,
                child: pills[i],
              ),
          ],
        ],
      ),
    );
  }
}

/// Target-ID-bound Darkroom action dispatcher ensuring Save, Share, Export,
/// Redevelop, Remove Render, Prune RAW, Remove Library Copy, Trash, and Space
/// Reclamation always act on the exact snapshotted [targetItem] / [targetPhoto].
abstract final class DarkroomTargetActionDispatcher {
  static Future<void> shareSelected({
    required FilmicStudioController controller,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
    required Future<void> Function(Future<bool> share, String failureMessage)
    onShareOrReportFailure,
  }) async {
    if (targetItem is VideoRollItem) {
      await onShareOrReportFailure(
        controller.shareSelectedVideoClip(),
        StringConstants.darkroomShareVideoFailed,
      );
      return;
    }
    if (targetPhoto == null) {
      return;
    }
    await onShareOrReportFailure(
      controller.shareCaptureById(targetPhoto.id),
      StringConstants.darkroomSharePhotoFailed,
    );
  }

  static Future<void> saveSelected({
    required FilmicStudioController controller,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
  }) async {
    if (targetItem is VideoRollItem) {
      await controller.exportSelectedVideoClip();
      return;
    }
    if (targetPhoto == null) {
      return;
    }
    await controller.saveCaptureToLibraryById(targetPhoto.id);
  }

  static Future<void> trashSelected({
    required FilmicStudioController controller,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
  }) => targetItem != null
      ? controller.trashRollItemById(targetItem.id, renderId: targetPhoto?.id)
      : controller.trashSelectedRollItem();

  static Future<void> _duplicateTarget({
    required FilmicStudioController controller,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
  }) async {
    if (targetItem is VideoRollItem) {
      await controller.duplicateVideoClipAsNewRender(
        sourceClipId: targetItem.id,
      );
    } else if (targetPhoto != null) {
      await controller.duplicateCaptureAsNewRender(
        sourceRenderId: targetPhoto.id,
      );
    }
  }

  static Future<void> dispatchExportMenuAction({
    required FilmicStudioController controller,
    required DarkroomExportAction action,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
    required Future<void> Function(Future<bool> share, String failureMessage)
    onShareOrReportFailure,
  }) async {
    switch (action) {
      case DarkroomExportAction.saveToLibrary:
        if (targetPhoto != null) {
          await controller.saveCaptureToLibraryById(targetPhoto.id);
        }
      case DarkroomExportAction.saveCopy:
        if (targetItem is VideoRollItem) {
          await controller.exportVideoClipById(targetItem.id, saveAsCopy: true);
        } else if (targetPhoto != null) {
          await controller.saveCaptureToLibraryById(
            targetPhoto.id,
            saveAsCopy: true,
          );
        }
      case DarkroomExportAction.duplicateNewRender:
        await _duplicateTarget(
          controller: controller,
          targetItem: targetItem,
          targetPhoto: targetPhoto,
        );
      case DarkroomExportAction.exportRawDng:
        await controller.exportSelectedRawNegative();
      case DarkroomExportAction.exportLogVideo:
        if (targetItem is VideoRollItem) {
          await controller.exportSelectedVideoLogMaster(clipId: targetItem.id);
        }
      case DarkroomExportAction.sharePhoto:
        if (targetPhoto != null) {
          await onShareOrReportFailure(
            controller.shareCaptureById(targetPhoto.id),
            StringConstants.darkroomSharePhotoFailed,
          );
        }
      case DarkroomExportAction.shareRawDng:
        await onShareOrReportFailure(
          controller.shareSelectedRawNegative(),
          FilmicDarkroomStrings.darkroomShareRawFailed,
        );
      case DarkroomExportAction.shareLogVideo:
        if (targetItem is VideoRollItem) {
          await onShareOrReportFailure(
            controller.shareSelectedVideoLogMaster(clipId: targetItem.id),
            FilmicDarkroomStrings.darkroomShareLogFailed,
          );
        }
      case DarkroomExportAction.removeRender:
        if (targetItem is VideoRollItem) {
          await controller.removeVideoClipRenderById(targetItem.id);
        } else if (targetPhoto != null) {
          await controller.removeCaptureRenderById(targetPhoto.id);
        }
      case DarkroomExportAction.pruneRawNegative:
        if (targetPhoto != null) {
          await controller.pruneCaptureRawNegativeById(targetPhoto.id);
        }
      case DarkroomExportAction.removeExport:
        if (targetItem is VideoRollItem) {
          await controller.removeVideoClipExportById(targetItem.id);
        } else if (targetPhoto != null) {
          await controller.removeCaptureExportById(targetPhoto.id);
        }
      case DarkroomExportAction.saveVideoToLibrary:
        await controller.exportSelectedVideoClip();
      case DarkroomExportAction.shareVideo:
        await onShareOrReportFailure(
          controller.shareSelectedVideoClip(),
          StringConstants.darkroomShareVideoFailed,
        );
    }
  }

  static void dispatchMoreMenuAction({
    required FilmicStudioController controller,
    required DarkroomMoreAction action,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
    required ValueChanged<DarkroomActiveDrawer> onToggleDrawer,
    VoidCallback? onSaveAsRecipe,
  }) {
    switch (action) {
      case DarkroomMoreAction.duplicate:
        unawaited(
          _duplicateTarget(
            controller: controller,
            targetItem: targetItem,
            targetPhoto: targetPhoto,
          ),
        );
      case DarkroomMoreAction.photoBorder:
        onToggleDrawer(DarkroomActiveDrawer.photoFrame);
      case DarkroomMoreAction.splitCompare:
        controller.toggleSplitCompare();
      case DarkroomMoreAction.fullNegative:
        unawaited(controller.toggleSelectedCaptureFullNegative());
      case DarkroomMoreAction.exportOriginal:
        if (targetItem is VideoRollItem) {
          unawaited(
            controller.exportSelectedVideoLogMaster(clipId: targetItem.id),
          );
        } else {
          unawaited(controller.exportSelectedRawNegative());
        }
      case DarkroomMoreAction.archiveLosslessDng:
        if (targetPhoto != null) {
          unawaited(controller.archiveCaptureDngLosslessById(targetPhoto.id));
        } else {
          unawaited(controller.archiveSelectedCaptureDngLossless());
        }
      case DarkroomMoreAction.saveAsRecipe:
        onSaveAsRecipe?.call();
      case DarkroomMoreAction.copyLook:
        controller.copySelectedCaptureLook();
      case DarkroomMoreAction.pasteLook:
        unawaited(controller.pasteLookToSelectedCapture());
      case DarkroomMoreAction.extractVideoStill:
        unawaited(controller.extractStillFromSelectedVideoClip());
      case DarkroomMoreAction.composite:
        onToggleDrawer(DarkroomActiveDrawer.composite);
      case DarkroomMoreAction.importPhoto:
        unawaited(controller.pickAndImportExternalPhoto());
      case DarkroomMoreAction.downloadAll:
        unawaited(controller.downloadAllRollItemsForWeb());
      case DarkroomMoreAction.trashEntireStack:
        if (targetItem is VideoRollItem) {
          unawaited(
            controller.trashEntireVideoStackById(targetItem.effectiveStackId),
          );
        } else if (targetItem is PhotoRollItem) {
          unawaited(controller.trashEntireStackById(targetItem.stackId));
        }
      case DarkroomMoreAction.trashBin:
        onToggleDrawer(DarkroomActiveDrawer.trashBin);
    }
  }
}
