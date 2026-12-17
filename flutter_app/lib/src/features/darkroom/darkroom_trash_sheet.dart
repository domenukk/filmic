import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/fmc_media_naming.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';

/// Collapsible Darkroom Trash Bin drawer listing soft-deleted photos and videos
/// with single-row compact icon actions for `Restore`, `Delete Forever`,
/// `Restore All`, and `Empty Trash`.
class DarkroomTrashSheet extends StatelessWidget {
  const DarkroomTrashSheet({
    super.key,
    required this.studioState,
    required this.controller,
    this.onClose,
  });

  static const Key sheetKey = FilmicDarkroomKeys.darkroomTrashSheet;
  static const Key restoreAllButtonKey =
      FilmicDarkroomKeys.trashRestoreAllButton;
  static const Key emptyAllButtonKey = FilmicDarkroomKeys.trashEmptyAllButton;
  static const Key closeButtonKey = FilmicDarkroomKeys.trashCloseSheetButton;

  static const double _maxListHeight = 224.0;
  static const double _confirmDialogMaxWidth = 304.0;
  static const double _headerIconSize = LayoutConstants.menuIconSize;
  static const double _actionIconSize = LayoutConstants.menuIconSize;
  static const double _thumbWidth = 40.0;
  static const double _thumbHeight = 46.0;
  static const double _placeholderIconSize = LayoutConstants.menuIconSize;
  static const double _videoBadgeDiameter = 20.0;
  static const double _videoBadgeIconSize = LayoutConstants.space12;
  static const double _videoBadgeBgAlpha = 0.72;
  static const double _disabledActionAlpha = 0.42;

  Future<void> _confirmAndEmptyTrash(BuildContext context) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => Dialog(
        key: FilmicDarkroomKeys.trashEmptyConfirmDialog,
        backgroundColor: Colors.transparent,
        surfaceTintColor: Colors.transparent,
        shadowColor: Colors.transparent,
        elevation: 0.0,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: _confirmDialogMaxWidth),
          child: FilmicFrostedOverlaySurface(
            borderRadius: BorderRadius.circular(
              LayoutConstants.frostedOverlayCardRadius,
            ),
            padding: const EdgeInsets.fromLTRB(
              LayoutConstants.space16,
              LayoutConstants.space16,
              LayoutConstants.space12,
              LayoutConstants.space8,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Text(
                  FilmicDarkroomStrings.darkroomTrashEmptyConfirmTitle,
                  style: FilmicTheme.bodyMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w700,
                  ),
                ),
                const SizedBox(height: LayoutConstants.space6),
                Text(
                  FilmicDarkroomStrings.darkroomTrashEmptyConfirmBody,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
                const SizedBox(height: LayoutConstants.space8),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: <Widget>[
                    _buildDialogActionButton(
                      buttonKey: FilmicDarkroomKeys.trashEmptyCancelButton,
                      label: FilmicDarkroomStrings.darkroomTrashCancelLabel,
                      color: FilmicColors.seleniumSecondary,
                      fontWeight: FontWeight.w500,
                      onTap: () => Navigator.of(dialogContext).pop(false),
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    _buildDialogActionButton(
                      buttonKey: FilmicDarkroomKeys.trashEmptyConfirmButton,
                      label: FilmicDarkroomStrings.darkroomTrashEmptyLabel,
                      color: FilmicColors.safelightRedAccent,
                      fontWeight: FontWeight.w700,
                      onTap: () => Navigator.of(dialogContext).pop(true),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
    if (confirmed == true) {
      await controller.emptyTrash();
    }
  }

  static Widget _buildDialogActionButton({
    required Key buttonKey,
    required String label,
    required Color color,
    required FontWeight fontWeight,
    required VoidCallback onTap,
  }) {
    return InkWell(
      key: buttonKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
          ),
          child: Center(
            widthFactor: LayoutConstants.unscaledCropFactor,
            child: Text(
              label,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: color,
                fontWeight: fontWeight,
              ),
            ),
          ),
        ),
      ),
    );
  }

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final trashedItems = studioState.trashedRollItems;
    final hasItems = studioState.hasTrashedItems;

    return Container(
      key: sheetKey,
      color: Colors.transparent,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildHeader(context, hasItems: hasItems),
          const SizedBox(height: LayoutConstants.space4),
          if (!hasItems || trashedItems.isEmpty)
            _buildEmptyTrashMessage()
          else
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: _maxListHeight),
              child: ListView.separated(
                shrinkWrap: true,
                primary: false,
                physics: const ClampingScrollPhysics(),
                itemCount: trashedItems.length,
                separatorBuilder: (context, index) =>
                    const SizedBox(height: LayoutConstants.space4),
                itemBuilder: (context, index) => _TrashRollItemRow(
                  item: trashedItems[index],
                  controller: controller,
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildHeader(BuildContext context, {required bool hasItems}) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          const TrashCanVectorIcon(
            size: _headerIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
          const SizedBox(width: LayoutConstants.space6),
          Expanded(
            child: Text(
              '${FilmicDarkroomStrings.darkroomTrashDrawerTitle}'
              '${FilmicDarkroomStrings.darkroomTrashDrawerCountOpen}'
              '${studioState.trashedCount}'
              '${FilmicDarkroomStrings.darkroomTrashDrawerCountClose}',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w700,
                letterSpacing: LayoutConstants.headerLetterSpacing,
                fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
              ),
            ),
          ),
          _TrashIconButton(
            buttonKey: restoreAllButtonKey,
            semanticsLabel: FilmicDarkroomStrings.darkroomTrashRestoreAllLabel,
            enabled: hasItems,
            icon: RestoreFromTrashVectorIcon(
              size: _actionIconSize,
              color: hasItems
                  ? FilmicColors.seleniumSecondary
                  : FilmicColors.engravingMuted,
            ),
            onTap: () => unawaited(controller.restoreAllTrashedItems()),
          ),
          _TrashIconButton(
            buttonKey: emptyAllButtonKey,
            semanticsLabel: FilmicDarkroomStrings.darkroomTrashEmptyLabel,
            enabled: hasItems,
            icon: TrashCanVectorIcon(
              size: _actionIconSize,
              color: hasItems
                  ? FilmicColors.safelightRedAccent
                  : FilmicColors.engravingMuted,
            ),
            onTap: () => unawaited(_confirmAndEmptyTrash(context)),
          ),
          if (onClose != null)
            KeyedSubtree(
              key: FilmicDarkroomKeys.darkroomCloseActiveDrawerButton,
              child: Semantics(
                button: true,
                label: FilmicDarkroomStrings.darkroomTrashCloseLabel,
                child: Tooltip(
                  message: FilmicDarkroomStrings.darkroomTrashCloseLabel,
                  excludeFromSemantics: true,
                  preferBelow: false,
                  child: InkWell(
                    key: closeButtonKey,
                    customBorder: const CircleBorder(),
                    onTap: onClose,
                    child: const SizedBox(
                      width: LayoutConstants.minTouchTargetSize,
                      height: LayoutConstants.minTouchTargetSize,
                      child: Center(
                        child: ClosePanelVectorIcon(
                          size: _actionIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildEmptyTrashMessage() {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space16,
        vertical: LayoutConstants.space20,
      ),
      child: Center(
        child: Text(
          StringConstants.darkroomTrashEmptyStateMessage,
          textAlign: TextAlign.center,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.seleniumSecondary,
          ),
        ),
      ),
    );
  }
}

class _TrashRollItemRow extends StatelessWidget {
  const _TrashRollItemRow({
    required this.item,
    required this.controller,
  });

  final RollItem item;
  final FilmicStudioController controller;

  String _resolveSubtitle() {
    return switch (item) {
      PhotoRollItem(:final photo) => <String>[
          photo.stockPreset.name,
          photo.archiveFormatBadge,
        ].join(StringConstants.readoutSeparator),
      final VideoRollItem clip => <String>[
          clip.durationLabel,
          clip.resolutionLabel,
        ].join(StringConstants.readoutSeparator),
    };
  }

  Uint8List _resolvePreviewBytes() {
    return switch (item) {
      PhotoRollItem(:final photo) => photo.summary.previewBmpBytes,
      final VideoRollItem clip => clip.posterBmpBytes,
    };
  }

  Widget _buildThumbnail() {
    final bytes = _resolvePreviewBytes();
    final isVideo = item is VideoRollItem;
    return ClipRRect(
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      child: SizedBox(
        width: DarkroomTrashSheet._thumbWidth,
        height: DarkroomTrashSheet._thumbHeight,
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            if (bytes.isNotEmpty)
              Image.memory(
                bytes,
                fit: BoxFit.cover,
                gaplessPlayback: true,
                cacheWidth: LayoutConstants.contactSheetThumbCacheWidth,
                filterQuality: FilterQuality.medium,
                errorBuilder: (context, error, stackTrace) {
                  debugPrint(
                    '[DarkroomTrashSheet] Preview decode failed for ${item.id}: $error',
                  );
                  return _buildPlaceholderThumb();
                },
              )
            else
              _buildPlaceholderThumb(),
            if (isVideo)
              Center(
                child: Container(
                  width: DarkroomTrashSheet._videoBadgeDiameter,
                  height: DarkroomTrashSheet._videoBadgeDiameter,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: FilmicColors.obsidianChassis.withValues(
                      alpha: DarkroomTrashSheet._videoBadgeBgAlpha,
                    ),
                  ),
                  alignment: Alignment.center,
                  child: const VideoTransportVectorIcon(
                    kind: VideoTransportIconKind.play,
                    size: DarkroomTrashSheet._videoBadgeIconSize,
                    color: FilmicColors.silverHalidePrimary,
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildPlaceholderThumb() {
    return ColoredBox(
      color: FilmicColors.obsidianChassis.withValues(
        alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
      ),
      child: const Center(
        child: TrashCanVectorIcon(
          size: DarkroomTrashSheet._placeholderIconSize,
          color: FilmicColors.engravingMuted,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (item case PhotoRollItem(:final photo)
        when !photo.hasLoadedPreview && !photo.isDeveloping) {
      unawaited(
        controller.ensureCapturePreviewLoaded(photo.id, hydrateScopes: false),
      );
    }
    return Container(
      key: FilmicDarkroomKeys.trashItemCard(item.id),
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space4,
      ),
      child: Row(
        children: <Widget>[
          _buildThumbnail(),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  FmcMediaNaming.formatDisplayId(item.id),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w700,
                    fontFeatures: const <FontFeature>[
                      FontFeature.tabularFigures(),
                    ],
                  ),
                ),
                const SizedBox(height: LayoutConstants.space2),
                Text(
                  _resolveSubtitle(),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: LayoutConstants.space4),
          _TrashIconButton(
            buttonKey: FilmicDarkroomKeys.trashRestoreItem(item.id),
            semanticsLabel: FilmicDarkroomStrings.darkroomTrashRestoreLabel,
            tooltip: FilmicDarkroomStrings.darkroomTrashRestoreTooltip,
            enabled: true,
            icon: const RestoreFromTrashVectorIcon(
              size: DarkroomTrashSheet._actionIconSize,
              color: FilmicColors.seleniumSecondary,
            ),
            onTap: () => unawaited(controller.restoreTrashedItem(item.id)),
          ),
          _TrashIconButton(
            buttonKey: FilmicDarkroomKeys.trashDeletePermanentlyItem(item.id),
            semanticsLabel:
                FilmicDarkroomStrings.darkroomTrashDeleteForeverLabel,
            tooltip: FilmicDarkroomStrings.darkroomTrashDeleteForeverTooltip,
            enabled: true,
            icon: const TrashCanVectorIcon(
              size: DarkroomTrashSheet._actionIconSize,
              color: FilmicColors.safelightRedAccent,
            ),
            onTap: () =>
                unawaited(controller.permanentlyDeleteTrashedItem(item.id)),
          ),
        ],
      ),
    );
  }
}

class _TrashIconButton extends StatelessWidget {
  const _TrashIconButton({
    required this.buttonKey,
    required this.semanticsLabel,
    required this.enabled,
    required this.icon,
    required this.onTap,
    this.tooltip,
  });

  final Key buttonKey;
  final String semanticsLabel;
  final bool enabled;
  final Widget icon;
  final VoidCallback onTap;
  final String? tooltip;

  @override
  Widget build(BuildContext context) {
    final effectiveTooltip = tooltip ?? semanticsLabel;

    return Semantics(
      button: true,
      enabled: enabled,
      label: semanticsLabel,
      child: Tooltip(
        message: effectiveTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Opacity(
          opacity: enabled ? 1.0 : DarkroomTrashSheet._disabledActionAlpha,
          child: InkWell(
            key: buttonKey,
            customBorder: const CircleBorder(),
            onTap: enabled ? onTap : null,
            child: SizedBox(
              width: LayoutConstants.minTouchTargetSize,
              height: LayoutConstants.minTouchTargetSize,
              child: Center(child: icon),
            ),
          ),
        ),
      ),
    );
  }
}
