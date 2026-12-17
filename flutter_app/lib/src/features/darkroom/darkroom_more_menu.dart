import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/utils/fmc_media_naming.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import '../film_lab/recipe_qr_share_sheet.dart';
import 'darkroom_action_pill.dart';

/// Secondary Darkroom photo & video actions grouped behind a single borderless
/// smoked-glass `More` menu. Every item is scoped to the current media item,
/// written in plain English, and paired with a distinct monochrome vector icon.
enum DarkroomMoreAction {
  duplicate(
    label: FilmicDarkroomStrings.darkroomMoreDuplicateLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportDuplicateRenderItem,
  ),
  photoBorder(
    label: FilmicDarkroomStrings.darkroomMorePhotoBorderLabel,
    itemKey: FilmicDarkroomKeys.darkroomTogglePhotoFrameButton,
  ),
  splitCompare(
    label: FilmicDarkroomStrings.darkroomMoreSplitCompareLabel,
    itemKey: FilmicDarkroomKeys.darkroomMoreSplitCompareButton,
  ),
  copyLook(
    label: FilmicDarkroomStrings.darkroomMoreCopyLookLabel,
    itemKey: FilmicDarkroomKeys.darkroomMoreCopyLookButton,
  ),
  pasteLook(
    label: FilmicDarkroomStrings.darkroomMorePasteLookLabel,
    itemKey: FilmicDarkroomKeys.darkroomMorePasteLookButton,
  ),
  saveAsRecipe(
    label: FilmicDarkroomStrings.darkroomMoreSaveAsRecipeLabel,
    itemKey: FilmicDarkroomKeys.darkroomMoreSaveAsRecipeButton,
  ),
  composite(
    label: FilmicDarkroomStrings.darkroomMoreCompositeLabel,
    itemKey: FilmicDarkroomKeys.darkroomToggleCompositeButton,
  ),
  extractVideoStill(
    label: FilmicDarkroomStrings.darkroomMoreExtractVideoStillLabel,
    itemKey: FilmicDarkroomKeys.darkroomExtractVideoStillButton,
  ),
  fullNegative(
    label: FilmicDarkroomStrings.darkroomMoreShowFullNegativeLabel,
    itemKey: FilmicDarkroomKeys.darkroomShowFullNegativeToggle,
  ),
  exportOriginal(
    label: FilmicDarkroomStrings.darkroomMoreExportRawDngLabel,
    itemKey: FilmicDarkroomKeys.darkroomMoreExportOriginalButton,
  ),
  archiveLosslessDng(
    label: S79GradingStrings.archiveLosslessDngLabel,
    itemKey: S79GradingKeys.darkroomMoreArchiveLosslessDngButton,
  ),
  importPhoto(
    label: FilmicDarkroomStrings.darkroomImportPhotoTooltip,
    itemKey: FilmicDarkroomKeys.darkroomMoreImportPhotoButton,
  ),
  downloadAll(
    label: FilmicDarkroomStrings.darkroomMoreDownloadAllLabel,
    itemKey: FilmicDarkroomKeys.darkroomMoreDownloadAllButton,
  ),
  trashEntireStack(
    itemKey: FilmicDarkroomKeys.darkroomMoreTrashStackButton,
    label: StringConstants.darkroomMoreTrashEntireStackLabel,
  ),
  trashBin(
    itemKey: FilmicDarkroomKeys.darkroomToggleTrashButton,
    label: FilmicDarkroomStrings.darkroomTrashBinLabel,
  );

  const DarkroomMoreAction({
    required this.label,
    required this.itemKey,
  });

  final String label;
  final Key itemKey;

  /// Self-explanatory secondary actions applicable to a selected still photo.
  static const List<DarkroomMoreAction> photoActions = <DarkroomMoreAction>[
    duplicate,
    photoBorder,
    splitCompare,
    copyLook,
    pasteLook,
    saveAsRecipe,
    composite,
    fullNegative,
    exportOriginal,
    archiveLosslessDng,
    downloadAll,
    trashEntireStack,
    trashBin,
  ];

  /// Self-explanatory secondary actions applicable to a selected [VideoRollItem].
  static List<DarkroomMoreAction> videoActionsFor({
    bool canDuplicate = true,
    bool canSplitCompare = false,
    bool canSaveAsRecipe = true,
    bool hasLogMaster = false,
  }) =>
      <DarkroomMoreAction>[
        if (canDuplicate) duplicate,
        if (canSplitCompare) splitCompare,
        copyLook,
        pasteLook,
        if (canSaveAsRecipe) saveAsRecipe,
        extractVideoStill,
        if (hasLogMaster) exportOriginal,
        downloadAll,
        trashEntireStack,
        trashBin,
      ];
}

/// Alias matching Darkroom action bar button naming.
typedef DarkroomMoreMenuButton = DarkroomMoreMenu;

/// `More` button opening a clean, height-bounded menu of [DarkroomMoreAction]s.
class DarkroomMoreMenu extends StatelessWidget {
  const DarkroomMoreMenu({
    super.key,
    required this.activeActions,
    required this.onSelect,
    required this.showTrashBin,
    required this.trashedCount,
    required this.onToggleTrashBin,
    this.canDuplicate = true,
    this.canShowPhotoBorder = true,
    this.canSplitCompare = false,
    this.canComposite = true,
    this.canShowFullNegative = false,
    this.canExportOriginal = false,
    this.canSaveAsRecipe = true,
    this.hasCopiedLook = false,
    this.copiedLookLabel,
    this.stackRenderCount = 1,
    this.actions = DarkroomMoreAction.photoActions,
    this.isVideo = false,
    this.minTouchWidth = LayoutConstants.minTouchTargetSize,
    this.onMenuOpenChanged,
  });

  static const Key buttonKey = FilmicDarkroomKeys.darkroomMoreButton;
  static const double _menuLeadingIconSize = LayoutConstants.menuIconSize;
  static const double _minPopupMenuWidth = 180.0;

  final Set<DarkroomMoreAction> activeActions;
  final ValueChanged<DarkroomMoreAction> onSelect;
  final bool showTrashBin;
  final int trashedCount;
  final VoidCallback onToggleTrashBin;
  final bool canDuplicate;
  final bool canShowPhotoBorder;
  final bool canSplitCompare;
  final bool canComposite;
  final bool canShowFullNegative;
  final bool canExportOriginal;
  final bool canSaveAsRecipe;
  final bool hasCopiedLook;
  final String? copiedLookLabel;
  final int stackRenderCount;
  final List<DarkroomMoreAction> actions;
  final bool isVideo;
  final double minTouchWidth;
  final ValueChanged<bool>? onMenuOpenChanged;

  bool _isActionVisible(DarkroomMoreAction action) => switch (action) {
        DarkroomMoreAction.duplicate => canDuplicate,
        DarkroomMoreAction.photoBorder => !isVideo && canShowPhotoBorder,
        DarkroomMoreAction.splitCompare => canSplitCompare,
        DarkroomMoreAction.composite => !isVideo && canComposite,
        DarkroomMoreAction.fullNegative => !isVideo && canShowFullNegative,
        DarkroomMoreAction.exportOriginal => canExportOriginal && !kIsWeb,
        DarkroomMoreAction.archiveLosslessDng =>
          !isVideo && canExportOriginal && !kIsWeb,
        DarkroomMoreAction.saveAsRecipe => canSaveAsRecipe,
        DarkroomMoreAction.pasteLook => hasCopiedLook,
        DarkroomMoreAction.downloadAll => kIsWeb,
        DarkroomMoreAction.trashEntireStack => stackRenderCount > 1,
        DarkroomMoreAction.trashBin => trashedCount > 0 || showTrashBin,
        DarkroomMoreAction.extractVideoStill => isVideo,
        DarkroomMoreAction.copyLook || DarkroomMoreAction.importPhoto => true,
      };

  List<DarkroomMoreAction> get _visibleActions => <DarkroomMoreAction>[
        for (final action in actions)
          if (_isActionVisible(action)) action,
      ];

  bool _isActionActive(DarkroomMoreAction action) =>
      (action == DarkroomMoreAction.trashBin && showTrashBin) ||
      activeActions.contains(action);

  String _labelForAction(DarkroomMoreAction action) {
    if (action == DarkroomMoreAction.duplicate && isVideo) {
      return FilmicDarkroomStrings.darkroomExportNewVideoVersionLabel;
    }
    if (action == DarkroomMoreAction.exportOriginal && isVideo) {
      return FilmicDarkroomStrings.darkroomMoreExportLogVideoLabel;
    }
    if (action == DarkroomMoreAction.pasteLook &&
        copiedLookLabel != null &&
        copiedLookLabel!.isNotEmpty) {
      return '${action.label}${StringConstants.readoutSeparator}$copiedLookLabel';
    }
    if (action == DarkroomMoreAction.trashEntireStack && stackRenderCount > 1) {
      return '${action.label} ($stackRenderCount)';
    }
    if (action == DarkroomMoreAction.trashBin && trashedCount > 0) {
      return '${FilmicDarkroomStrings.darkroomTrashBinCountPrefix}'
          '$trashedCount'
          '${FilmicDarkroomStrings.darkroomTrashBinCountSuffix}';
    }
    return action.label;
  }

  Widget _buildMenuItem(DarkroomMoreAction action) {
    return MenuItemButton(
      key: action.itemKey,
      style: const ButtonStyle(
        minimumSize: WidgetStatePropertyAll<Size>(
          Size(0.0, LayoutConstants.minTouchTargetSize),
        ),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      onPressed: action == DarkroomMoreAction.trashBin
          ? onToggleTrashBin
          : () => onSelect(action),
      leadingIcon: SizedBox(
        width: LayoutConstants.space20,
        child: Center(child: _buildLeadingIcon(action)),
      ),
      child: Text(
        _labelForAction(action),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: FilmicTheme.captionMonoStyle.copyWith(
          color: FilmicColors.silverHalidePrimary,
          fontFeatures: const <ui.FontFeature>[
            ui.FontFeature.tabularFigures(),
          ],
        ),
      ),
    );
  }

  Widget _buildLeadingIcon(DarkroomMoreAction action) {
    if (_isActionActive(action)) {
      return const HudAuxiliaryVectorIcon(
        kind: HudAuxiliaryVectorKind.check,
        size: _menuLeadingIconSize,
        color: FilmicColors.brassDialAccent,
      );
    }
    return switch (action) {
      DarkroomMoreAction.duplicate => const StackAddRenderVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.photoBorder => const PhotoFramePresetVectorIcon(
          preset: PhotoFramePreset.filmRebate35mm,
          size: _menuLeadingIconSize,
          isActive: false,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.splitCompare => const SplitCompareVectorIcon(
          size: _menuLeadingIconSize,
          isActive: false,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.copyLook => const CopyEditsVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.pasteLook => const ClipboardPasteVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.saveAsRecipe => const PresetBookmarkVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.composite => const CompositeStackVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.extractVideoStill => const ExtractVideoStillVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.fullNegative => const FramingViewModeVectorIcon(
          isFrameLines: true,
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.exportOriginal => const RawNegativeSaveVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.archiveLosslessDng =>
        const ArchiveLosslessDngVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.importPhoto => const ImportPhotoVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.downloadAll => const SaveToLibraryVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.trashEntireStack => const StackLayersVectorIcon(
          size: _menuLeadingIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
      DarkroomMoreAction.trashBin => const RestoreFromTrashVectorIcon(
          size: _menuLeadingIconSize,
          isActive: false,
          color: FilmicColors.seleniumSecondary,
        ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final visible = _visibleActions;
    if (visible.isEmpty) {
      return const SizedBox.shrink();
    }
    final maxMenuH = StudioLayoutGeometry.maxPopupMenuHeight(context);
    final maxMenuW = math.max(
      _minPopupMenuWidth,
      MediaQuery.sizeOf(context).width - 2 * LayoutConstants.space12,
    );
    return MenuAnchor(
      alignmentOffset: const Offset(
        -LayoutConstants.space8,
        -LayoutConstants.space8,
      ),
      consumeOutsideTap: true,
      onOpen: () => onMenuOpenChanged?.call(true),
      onClose: () => onMenuOpenChanged?.call(false),
      style: const MenuStyle(
        backgroundColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        shadowColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        surfaceTintColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        elevation: WidgetStatePropertyAll<double>(0.0),
        padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(EdgeInsets.zero),
      ),
      menuChildren: <Widget>[
        ConstrainedBox(
          constraints: BoxConstraints(maxHeight: maxMenuH, maxWidth: maxMenuW),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
              vertical: LayoutConstants.space4,
            ),
            child: FilmicFrostedOverlaySurface(
              borderRadius: BorderRadius.circular(
                LayoutConstants.frostedOverlayCardRadius,
              ),
              padding:
                  const EdgeInsets.symmetric(vertical: LayoutConstants.space4),
              child: SingleChildScrollView(
                primary: false,
                child: IntrinsicWidth(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      for (final action in visible) _buildMenuItem(action),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
      builder: (context, menuController, child) {
        final isOpen = menuController.isOpen;
        final hasActiveToggle = activeActions.isNotEmpty || showTrashBin;
        final moreLabel = isVideo
            ? FilmicDarkroomStrings.darkroomMoreVideoTooltip
            : FilmicDarkroomStrings.darkroomMoreTooltip;
        return DarkroomActionPill(
          buttonKey: buttonKey,
          label: '',
          adaptiveLabel: moreLabel,
          tooltip: isOpen ? null : moreLabel,
          minTouchWidth: minTouchWidth,
          isActive: isOpen || hasActiveToggle,
          iconWidget: ProToolChipVectorIcon(
            kind: ProToolVectorKind.toolsMenu,
            size: LayoutConstants.toolbarIconSize,
            color: isOpen || hasActiveToggle
                ? FilmicColors.silverHalidePrimary
                : FilmicColors.seleniumSecondary,
          ),
          onTap: () => isOpen ? menuController.close() : menuController.open(),
        );
      },
    );
  }
}

/// Collapsible Darkroom preset link bar with icon-only SVG action circles.
class DarkroomDeepLinkPanel extends StatelessWidget {
  const DarkroomDeepLinkPanel({
    super.key,
    required this.studioState,
    required this.controller,
    required this.deepLinkController,
    required this.onShareOrReportFailure,
    required this.onShowError,
    this.padding = const EdgeInsets.symmetric(
      horizontal: LayoutConstants.space12,
      vertical: LayoutConstants.space6,
    ),
  });

  static const double _singleRowControlsMinWidth = 360.0;

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final TextEditingController deepLinkController;
  final Future<void> Function(Future<bool> share, String failureMessage)
      onShareOrReportFailure;
  final ValueChanged<String> onShowError;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final useSingleRowControls = constraints.maxWidth.isFinite &&
            constraints.maxWidth >= _singleRowControlsMinWidth;
        return Container(
          color: Colors.transparent,
          padding: padding,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              if (useSingleRowControls)
                _buildSingleRowDeepLinkControls()
              else ...<Widget>[
                _buildDeepLinkInputRow(),
                const SizedBox(height: LayoutConstants.space4),
                _buildDeepLinkActionsWrap(),
              ],
              if (studioState.lastExportedBundle != null) ...<Widget>[
                const SizedBox(height: LayoutConstants.space4),
                _buildExportedBundleStatusRow(
                  studioState.lastExportedBundle!.jpgPath,
                ),
              ],
            ],
          ),
        );
      },
    );
  }

  Widget _buildExportedBundleStatusRow(String jpgPath) {
    final displayName = FmcMediaNaming.formatPathBasename(jpgPath);
    final statusLabel = Text(
      '${FilmicDarkroomStrings.darkroomLastExportedPrefix}$displayName',
      key: FilmicDarkroomKeys.lastExportedBundleLabel,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: FilmicColors.brassDialAccent,
      ),
    );
    final removeBundlePill = DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.removeLastExportedBundleButton,
      label: '',
      tooltip: FilmicDarkroomStrings.darkroomRemoveBundleLabel,
      isActive: false,
      iconWidget: const UnsaveExportVectorIcon(
        size: LayoutConstants.menuIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: () => unawaited(controller.removeLastExportedBundle()),
    );
    return Row(
      children: <Widget>[
        Expanded(child: statusLabel),
        const SizedBox(width: LayoutConstants.space4),
        removeBundlePill,
      ],
    );
  }

  Widget _buildDeepLinkTextField() {
    return TextField(
      key: FilmicDarkroomKeys.recipeDeepLinkTextField,
      controller: deepLinkController,
      onSubmitted: (value) => controller.importRecipeDeepLinkOrJson(
        value,
        applyToSelectedRollItem: true,
      ),
      style: FilmicTheme.captionMonoStyle.copyWith(
        color: FilmicColors.silverHalidePrimary,
      ),
      decoration: InputDecoration(
        isDense: true,
        filled: true,
        fillColor: FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
        ),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          borderSide: BorderSide.none,
        ),
        hintText: FilmicDarkroomStrings.darkroomRecipeInputHint,
        hintStyle: FilmicTheme.microEngravedStyle,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space8,
        ),
      ),
    );
  }

  Widget _buildDeepLinkInputRow() {
    final pastePill = DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.darkroomPasteRecipeButton,
      label: '',
      tooltip: FilmicDarkroomStrings.darkroomPasteRecipeLabel,
      isActive: false,
      iconWidget: const ClipboardPasteVectorIcon(
        size: LayoutConstants.menuIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: () => unawaited(_handlePasteRecipe()),
    );
    final applyPill = DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.applyDeepLinkButton,
      label: '',
      tooltip: FilmicDarkroomStrings.darkroomApplyRecipeLabel,
      isActive: false,
      iconWidget: const HudAuxiliaryVectorIcon(
        kind: HudAuxiliaryVectorKind.check,
        size: LayoutConstants.menuIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: () => controller.importRecipeDeepLinkOrJson(
        deepLinkController.text,
        applyToSelectedRollItem: true,
      ),
    );
    return Row(
      children: <Widget>[
        Expanded(child: _buildDeepLinkTextField()),
        const SizedBox(width: LayoutConstants.space4),
        pastePill,
        applyPill,
      ],
    );
  }

  Future<void> _handleShareRecipeLink() async {
    try {
      final link = await controller.copyActiveRecipeDeepLinkToClipboard(
        preferSelectedRollItem: true,
      );
      deepLinkController.text = link;
      await onShareOrReportFailure(
        controller.shareActiveRecipe(preferSelectedRollItem: true),
        StringConstants.darkroomShareRecipeFailed,
      );
    } on Object catch (error, stackTrace) {
      debugPrint(
        '[DarkroomWorkspace] Failed to share recipe link: $error\n$stackTrace',
      );
      onShowError(
        '${FilmicDarkroomStrings.darkroomShareRecipeErrorPrefix}${FilmicErrorSanitizer.sanitize(error)}',
      );
    }
  }

  Future<void> _handleCopyRecipeJson() async {
    try {
      final json = await controller.copyActiveRecipeFilmicJsonToClipboard(
        preferSelectedRollItem: true,
      );
      deepLinkController.text = json;
    } on Object catch (error, stackTrace) {
      debugPrint(
        '[DarkroomWorkspace] Failed to copy recipe JSON: $error\n$stackTrace',
      );
      onShowError(
        '${FilmicDarkroomStrings.darkroomCopyRecipeJsonErrorPrefix}${FilmicErrorSanitizer.sanitize(error)}',
      );
    }
  }

  Future<void> _handlePasteRecipe() async {
    final clipboardText = await controller.readClipboardRecipePayload();
    if (clipboardText.isNotEmpty) {
      deepLinkController.text = clipboardText;
      controller.importRecipeDeepLinkOrJson(
        clipboardText,
        saveToLibrary: true,
        applyToSelectedRollItem: true,
      );
    } else {
      controller.importRecipeDeepLinkOrJson(
        deepLinkController.text,
        applyToSelectedRollItem: true,
      );
    }
  }

  List<Widget> _buildSecondaryRecipeActionPills() {
    return <Widget>[
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomSaveFilmicButton,
        label: '',
        tooltip: FilmicDarkroomStrings.darkroomSaveRecipeLabel,
        isActive: false,
        iconWidget: const PresetBookmarkVectorIcon(
          size: LayoutConstants.menuIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
        onTap: () => controller.saveActiveRecipeAsFilmicFile(
          preferSelectedRollItem: true,
        ),
      ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomCopyLinkButton,
        label: '',
        tooltip: FilmicDarkroomStrings.darkroomShareRecipeLinkLabel,
        isActive: false,
        iconWidget: const ShareVectorIcon(
          size: LayoutConstants.menuIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
        onTap: () => unawaited(_handleShareRecipeLink()),
      ),
      Builder(
        builder: (pillCtx) => DarkroomActionPill(
          buttonKey: FilmicQrAndExposureKeys.darkroomShareRecipeQrButton,
          label: '',
          tooltip: FilmicQrAndExposureStrings.shareSheetTitle,
          isActive: false,
          iconWidget: const ExportShareVectorIcon(
            size: LayoutConstants.menuIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
          onTap: () => unawaited(
            showRecipeQrShareSheet(
              pillCtx,
              controller: controller,
              preferSelectedRollItem: true,
            ),
          ),
        ),
      ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomCopyJsonButton,
        label: '',
        tooltip: FilmicDarkroomStrings.darkroomCopyRecipeJsonLabel,
        isActive: false,
        iconWidget: const RecipeFileExportVectorIcon(
          size: LayoutConstants.menuIconSize,
          color: FilmicColors.seleniumSecondary,
        ),
        onTap: () => unawaited(_handleCopyRecipeJson()),
      ),
    ];
  }

  Widget _buildSingleRowDeepLinkControls() {
    return Row(
      children: <Widget>[
        Expanded(child: _buildDeepLinkInputRow()),
        ..._buildSecondaryRecipeActionPills(),
      ],
    );
  }

  Widget _buildDeepLinkActionsWrap() {
    return Wrap(
      spacing: LayoutConstants.space4,
      runSpacing: LayoutConstants.space2,
      children: _buildSecondaryRecipeActionPills(),
    );
  }
}
