import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/fmc_media_naming.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_export_menu.dart';
import 'darkroom_more_menu.dart';

part 'darkroom_exif_and_actions_bar.dart';

/// Standard minimalist Darkroom action button:
/// 100% icon-only vector SVGs across ALL viewports when [iconWidget] is provided
/// and [label] is empty, with `Semantics` and upward-opening `Tooltip`.
class DarkroomActionPill extends StatelessWidget {
  const DarkroomActionPill({
    super.key,
    required this.label,
    required this.isActive,
    required this.onTap,
    this.buttonKey,
    this.accentColor,
    this.iconWidget,
    this.tooltip,
    this.adaptiveLabel,
    this.minTouchWidth = LayoutConstants.minTouchTargetSize,
  });

  static const double _iconTallyWidth = 10.0;

  final Key? buttonKey;
  final String label;
  final bool isActive;
  final VoidCallback onTap;
  final Color? accentColor;
  final Widget? iconWidget;
  final String? tooltip;
  final String? adaptiveLabel;
  final double minTouchWidth;

  Widget _buildIconOnlyContent() {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        const SizedBox(
          height:
              LayoutConstants.proToolsTallyGap +
              LayoutConstants.proToolsTallyThickness,
        ),
        iconWidget!,
        const SizedBox(height: LayoutConstants.proToolsTallyGap),
        FilmicBrassTally(isActive: isActive, width: _iconTallyWidth),
      ],
    );
  }

  Widget _buildLabeledContent({
    required String effectiveLabel,
    required Color activeColor,
  }) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space4,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              if (iconWidget != null) ...<Widget>[
                iconWidget!,
                const SizedBox(width: LayoutConstants.space4),
              ],
              Flexible(
                child: Text(
                  effectiveLabel,
                  maxLines: 1,
                  softWrap: false,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    fontSize: LayoutConstants.fontMicro,
                    color: isActive
                        ? activeColor
                        : (accentColor ?? FilmicColors.seleniumSecondary),
                    fontWeight: isActive ? FontWeight.w600 : FontWeight.w500,
                    letterSpacing: LayoutConstants.badgeLetterSpacing,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.proToolsTallyGap),
          FilmicBrassTally(isActive: isActive),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final activeColor = accentColor ?? FilmicColors.silverHalidePrimary;
    final isIconOnly = iconWidget != null && label.isEmpty;
    final semanticsLabel = isIconOnly
        ? ((tooltip != null && tooltip!.isNotEmpty)
              ? tooltip!
              : (adaptiveLabel ?? ''))
        : label;
    Widget button = InkWell(
      key: buttonKey,
      canRequestFocus: false,
      customBorder: isIconOnly ? const CircleBorder() : null,
      borderRadius: isIconOnly
          ? null
          : BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
          minWidth: isIconOnly
              ? minTouchWidth
              : LayoutConstants.minTouchTargetSize,
        ),
        child: Align(
          widthFactor: LayoutConstants.unscaledCropFactor,
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: isIconOnly
              ? _buildIconOnlyContent()
              : _buildLabeledContent(
                  effectiveLabel: label,
                  activeColor: activeColor,
                ),
        ),
      ),
    );
    if (isIconOnly && semanticsLabel.isNotEmpty) {
      button = Semantics(
        button: true,
        toggled: isActive,
        label: semanticsLabel,
        child: button,
      );
    }
    if (tooltip != null && tooltip!.isNotEmpty) {
      return Tooltip(
        message: tooltip!,
        preferBelow: false,
        excludeFromSemantics: !isIconOnly || semanticsLabel.isNotEmpty,
        child: button,
      );
    }
    return button;
  }
}

/// Bottom navigation, selection title, EXIF summary, and icon-only action bar
/// for [DarkroomWorkspace].
class DarkroomExifAndActionsBar extends StatelessWidget {
  const DarkroomExifAndActionsBar({
    super.key,
    required this.studioState,
    required this.controller,
    required this.selection,
    required this.showRollControls,
    required this.showInfoSheet,
    this.showDeepLinkBar = false,
    this.showFrameBar = false,
    required this.compositeModeActive,
    required this.showTrashBin,
    this.isCompactLandscape = false,
    this.prunableRawCount,
    this.prunableRawBytes,
    required this.onToggleRollControls,
    required this.onToggleInfoSheet,
    required this.onShareSelected,
    required this.onSaveSelected,
    required this.onTrashSelected,
    required this.onQuickUndo,
    required this.onToggleTrashBin,
    required this.onSelectExportAction,
    required this.onSelectMoreAction,
    this.onMenuOpenChanged,
  });

  static const double _compactReservedTitleAndChromeWidth = 132.0;
  static const double _regularMaxActionsWidthFraction = 0.76;

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final RollItem? selection;
  final bool showRollControls;
  final bool showInfoSheet;
  final bool showDeepLinkBar;
  final bool showFrameBar;
  final bool compositeModeActive;
  final bool showTrashBin;
  final bool isCompactLandscape;
  final int? prunableRawCount;
  final int? prunableRawBytes;
  final VoidCallback onToggleRollControls;
  final VoidCallback onToggleInfoSheet;
  final VoidCallback onShareSelected;
  final VoidCallback onSaveSelected;
  final VoidCallback onTrashSelected;
  final VoidCallback onQuickUndo;
  final VoidCallback onToggleTrashBin;
  final ValueChanged<DarkroomExportAction> onSelectExportAction;
  final ValueChanged<DarkroomMoreAction> onSelectMoreAction;
  final ValueChanged<bool>? onMenuOpenChanged;

  bool get _showBarQuickUndo =>
      studioState.quickUndoBanner == null && studioState.canQuickUndo;

  @override
  Widget build(BuildContext context) {
    final selectionTitle = selection != null
        ? FmcMediaNaming.formatDisplayId(selection!.id)
        : FilmicDarkroomStrings.darkroomWorkspaceTitle;
    return LayoutBuilder(
      builder: (context, constraints) {
        final isCompactPhoneBar =
            constraints.maxWidth <
            AppConstants.regularDarkroomBarWidthThreshold;
        final activeActionCount = switch (selection) {
          final PhotoRollItem photoItem => _countPhotoActions(photoItem),
          final VideoRollItem clip => _countVideoActions(clip),
          null => _countEmptyRollActions(),
        };
        final availCompactActionsWidth = math.max(
          0.0,
          constraints.maxWidth - _compactReservedTitleAndChromeWidth,
        );
        const pillGap = LayoutConstants.space2;
        final totalGapWidth = math.max(0, activeActionCount - 1) * pillGap;
        final netCompactActionsWidth = math.max(
          0.0,
          availCompactActionsWidth - totalGapWidth,
        );
        final minTouchWidth = isCompactPhoneBar
            ? (activeActionCount > 0 &&
                      activeActionCount *
                              AppConstants.compactDarkroomActionWidth >
                          netCompactActionsWidth
                  ? (netCompactActionsWidth / activeActionCount).clamp(
                      LayoutConstants.toolsButtonSize,
                      AppConstants.compactDarkroomActionWidth,
                    )
                  : AppConstants.compactDarkroomActionWidth)
            : LayoutConstants.minTouchTargetSize;

        return switch (selection) {
          null => _buildExifBar(
            constraints: constraints,
            isCompactPhoneBar: isCompactPhoneBar,
            selectionTitle: selectionTitle,
            exifSummary:
                studioState.capturedRoll.isEmpty &&
                    studioState.capturedVideoClips.isEmpty
                ? (studioState.isRollRestoring
                      ? StringConstants.plateRestoringRollTitle
                      : '')
                : FilmicDarkroomStrings.darkroomSelectPhotoPrompt,
            actions: _buildEmptyRollActionsRow(
              minTouchWidth: minTouchWidth,
              pillGap: pillGap,
            ),
            actionCount: activeActionCount,
            minTouchWidth: minTouchWidth,
          ),
          final PhotoRollItem photoItem => _buildExifBar(
            constraints: constraints,
            isCompactPhoneBar: isCompactPhoneBar,
            selectionTitle: selectionTitle,
            exifSummary: <String>[
              AppConstants.formatShutterSpeed(photoItem.photo.shutterSpeedS),
              if (FmcExposureFormat.tryFormatAperture(
                    photoItem.photo.lensApertureF,
                  )
                  case final String apertureText)
                apertureText,
              '${StringConstants.isoPrefix}${photoItem.photo.recipeSnapshot.iso}',
              if (photoItem.photo.hasKnownLensFocalMm)
                photoItem.photo.lensLabel,
            ].join(StringConstants.readoutSeparator),
            actions: _buildPhotoActionRows(
              photoItem,
              minTouchWidth: minTouchWidth,
              pillGap: pillGap,
            ),
            actionCount: activeActionCount,
            minTouchWidth: minTouchWidth,
          ),
          final VideoRollItem clip => _buildExifBar(
            constraints: constraints,
            isCompactPhoneBar: isCompactPhoneBar,
            selectionTitle: selectionTitle,
            exifSummary: <String>[
              clip.durationLabel,
              clip.resolutionLabel,
              clip.fpsLabel,
            ].join(StringConstants.readoutSeparator),
            actions: _buildVideoActionRows(
              clip,
              minTouchWidth: minTouchWidth,
              pillGap: pillGap,
            ),
            actionCount: activeActionCount,
            minTouchWidth: minTouchWidth,
          ),
        };
      },
    );
  }

  int _countEmptyRollActions() {
    var count = 1; // More
    if (studioState.filmRollSession.isLoaded) {
      count += 1;
    }
    if (_showBarQuickUndo) {
      count += 1;
    }
    return count;
  }

  int _countPhotoActions(PhotoRollItem photoItem) {
    final targetPhoto = photoItem.photo;
    var count = 3; // Details, Delete, More
    if (!targetPhoto.isDeveloping) {
      count += 1; // Edit
      if (!targetPhoto.isRawOnly) {
        count += 1; // Share
        if (kIsWeb ||
            targetPhoto.needsLibrarySave ||
            targetPhoto.hasUnsavedEdits) {
          count += 1; // Save to Photos / Download
        }
      }
    }
    if (studioState.filmRollSession.isLoaded) {
      count += 1;
    }
    if (_showBarQuickUndo) {
      count += 1;
    }
    return count;
  }

  int _countVideoActions(VideoRollItem clip) {
    var count = 4; // Details, Edit, Delete, More
    if (studioState.filmRollSession.isLoaded) {
      count += 1;
    }
    if (_showBarQuickUndo) {
      count += 1;
    }
    if (clip.isLogOnly) {
      count += 1;
    }
    if (clip.sharePaths.isNotEmpty && !clip.isLogOnly) {
      count += 1; // Share
      if (kIsWeb || clip.needsLibrarySave || clip.hasUnsavedEdits) {
        count += 1; // Save Video / Download
      }
    }
    return count;
  }

  Widget _buildTopBackButton(double minTouchWidth) {
    return Semantics(
      button: true,
      label: FilmicDarkroomStrings.darkroomBackToCameraTooltip,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomBackToCameraTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicWidgetKeys.workspaceNavViewfinder,
          customBorder: const CircleBorder(),
          onTap: () => controller.selectWorkspace(WorkspaceTab.viewfinder),
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: minTouchWidth,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              child: Container(
                width: LayoutConstants.toolsButtonSize,
                height: LayoutConstants.toolsButtonSize,
                alignment: Alignment.center,
                child: const BackChevronVectorIcon(
                  size: LayoutConstants.toolbarIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildExifBar({
    required BoxConstraints constraints,
    required bool isCompactPhoneBar,
    required String selectionTitle,
    required String exifSummary,
    required Widget actions,
    required int actionCount,
    required double minTouchWidth,
  }) {
    final isCompactBar =
        constraints.maxWidth < LayoutConstants.tabletViewportBreakpoint;
    final horizontalPad = isCompactPhoneBar
        ? LayoutConstants.space4
        : LayoutConstants.space6;
    final maxActionsWidth = isCompactPhoneBar
        ? math.max(
            0.0,
            constraints.maxWidth - _compactReservedTitleAndChromeWidth,
          )
        : constraints.maxWidth * _regularMaxActionsWidthFraction;
    final estimatedActionsWidth = actionCount * minTouchWidth;
    final needsFade =
        isCompactBar &&
        selection != null &&
        estimatedActionsWidth > maxActionsWidth;
    final scrollableActions = SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      physics: isCompactBar
          ? const BouncingScrollPhysics()
          : const ClampingScrollPhysics(),
      child: actions,
    );
    return Container(
      height: LayoutConstants.darkroomExifBarHeight,
      padding: EdgeInsets.symmetric(horizontal: horizontalPad),
      child: Row(
        children: <Widget>[
          _buildTopBackButton(minTouchWidth),
          const SizedBox(width: LayoutConstants.space4),
          Expanded(
            child: MouseRegion(
              cursor: selection != null
                  ? SystemMouseCursors.click
                  : MouseCursor.defer,
              child: GestureDetector(
                key: FilmicDarkroomKeys.darkroomExifSummaryTapTarget,
                behavior: HitTestBehavior.opaque,
                onTap: selection != null ? onToggleInfoSheet : null,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: _buildExifSummaryText(
                      selectionTitle,
                      exifSummary,
                      isCompactBar: isCompactBar,
                    ),
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space4),
          Flexible(
            flex: 0,
            child: ConstrainedBox(
              constraints: BoxConstraints(maxWidth: maxActionsWidth),
              child: needsFade
                  ? HorizontalEdgeFadeMask(
                      stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                      child: scrollableActions,
                    )
                  : scrollableActions,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildExifSummaryText(
    String selectionTitle,
    String exifSummary, {
    required bool isCompactBar,
  }) {
    const tabular = <ui.FontFeature>[ui.FontFeature.tabularFigures()];
    if (isCompactBar) {
      return Column(
        mainAxisSize: MainAxisSize.min,
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.centerLeft,
            child: Text(
              selectionTitle,
              key: FilmicDarkroomKeys.darkroomSelectionTitle,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w700,
                letterSpacing: LayoutConstants.titleLetterSpacing,
                fontFeatures: tabular,
              ),
            ),
          ),
          if (exifSummary.isNotEmpty)
            FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerLeft,
              child: Text(
                exifSummary,
                key: FilmicDarkroomKeys.darkroomExifSummary,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                  fontFeatures: tabular,
                ),
              ),
            ),
        ],
      );
    }
    return FittedBox(
      fit: BoxFit.scaleDown,
      alignment: Alignment.centerLeft,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Text(
            selectionTitle,
            key: FilmicDarkroomKeys.darkroomSelectionTitle,
            maxLines: 1,
            softWrap: false,
            overflow: TextOverflow.ellipsis,
            style: FilmicTheme.captionMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w700,
              letterSpacing: LayoutConstants.titleLetterSpacing,
              fontFeatures: tabular,
            ),
          ),
          if (exifSummary.isNotEmpty) ...<Widget>[
            const SizedBox(width: LayoutConstants.space6),
            Text(
              exifSummary,
              key: FilmicDarkroomKeys.darkroomExifSummary,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.seleniumSecondary,
                fontFeatures: tabular,
              ),
            ),
          ],
        ],
      ),
    );
  }
}
