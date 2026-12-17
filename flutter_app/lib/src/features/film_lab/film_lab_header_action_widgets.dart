import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s92_ui_simplification_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'film_lab_exit_edit_sheet.dart';
import 'film_lab_history_icons.dart';

export 'film_lab_exit_edit_sheet.dart';
export 'film_lab_history_icons.dart';

part 'film_lab_header_buttons.dart';

/// Controls which edge of [FilmLabHeaderBar] renders the dismiss chevron and
/// which direction it points so docked side panels collapse toward their own
/// screen edge.
enum FilmLabDismissPlacement {
  /// Default `<` chevron on the leading (left) edge for bottom sheets.
  leadingBackLeft(isTrailing: false, chevronQuarterTurns: 0),

  /// `>` chevron on the trailing (right) edge for right-docked tablet/book panes.
  trailingCollapseRight(isTrailing: true, chevronQuarterTurns: 2),

  /// `<` chevron on the trailing (right/inner) edge for left-docked tablet panes.
  trailingCollapseLeft(isTrailing: true, chevronQuarterTurns: 0);

  const FilmLabDismissPlacement({
    required this.isTrailing,
    required this.chevronQuarterTurns,
  });

  final bool isTrailing;
  final int chevronQuarterTurns;
}

/// Header bar for `FilmLabWorkspace` with dismiss chevron, active section title,
/// uniform monochrome undo/redo (hold Undo for History), A/B split compare
/// (hold for Original), contextual reset/revert, `Save as Copy`, and `Save`.
class FilmLabHeaderBar extends StatefulWidget {
  const FilmLabHeaderBar({
    super.key,
    required this.studioState,
    required this.controller,
    this.activeSectionTitle,
    required this.showHistoryPanel,
    required this.onNavigateBack,
    this.onCommitSave,
    required this.onTapTitle,
    required this.onToggleHistoryPanel,
    this.inlineLeadingActions,
    this.dismissPlacement = FilmLabDismissPlacement.leadingBackLeft,
    this.isSideDockOverlayActive = false,
    this.onToggleSideDockOverlay,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final String? activeSectionTitle;
  final bool showHistoryPanel;
  final VoidCallback onNavigateBack;
  final VoidCallback? onCommitSave;
  final VoidCallback onTapTitle;
  final VoidCallback onToggleHistoryPanel;

  /// Optional inline action strip (e.g. `Save Preset · Import · Share` on
  /// `Stocks`) rendered directly in the header row so `Stocks` stays a single
  /// compact row instead of stacking two bars.
  final Widget? inlineLeadingActions;

  /// Edge and arrow direction for the collapse/back button.
  final FilmLabDismissPlacement dismissPlacement;

  /// Whether the landscape side dock floats translucently over the full-bleed
  /// photo/preview instead of splitting the viewport horizontally.
  final bool isSideDockOverlayActive;
  final VoidCallback? onToggleSideDockOverlay;

  static const double _compactHeaderWidthThreshold = 460.0;
  static const double _denseEditHeaderWidthThreshold = 430.0;
  static const double _compactActionSlotWidth = 36.0;
  static const double _denseEditActionSlotWidth = 34.0;
  static const double _pinnedTrailingCompactWidth = 34.0;
  static const double _compactBackTargetWidth = 36.0;
  static const double _denseEditBackTargetWidth = 34.0;
  static const double _minTitleTapWidth = 76.0;
  static const double _denseEditTitleTapWidth = 52.0;
  static const double _ultraNarrowTitleTapWidth = 44.0;

  static bool _typedListEquals<T>(List<T> a, List<T> b) {
    if (identical(a, b)) {
      return true;
    }
    if (a.length != b.length) {
      return false;
    }
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) {
        return false;
      }
    }
    return true;
  }

  static bool _floatListEquals(List<double> a, List<double> b) {
    if (identical(a, b)) {
      return true;
    }
    if (a.length != b.length) {
      return false;
    }
    for (var i = 0; i < a.length; i++) {
      if ((a[i] - b[i]).abs() > LayoutConstants.floatComparisonEpsilon) {
        return false;
      }
    }
    return true;
  }

  /// Returns `true` when the live camera look has been modified away from the
  /// selected built-in stock's factory defaults (or loads a custom 3D LUT /
  /// non-zero push-pull), ignoring camera-runtime fields (`iso`, shutter,
  /// `time`, input domain, monitoring overlays, and framing mask) so `Reset`
  /// only appears when tapping it performs real work.
  static bool hasLiveStockModifications(FilmicStudioState studioState) {
    if (studioState.customLutSummary != null ||
        studioState.activePushPullStop != FilmPushPullStop.boxSpeed) {
      return true;
    }
    final current = studioState.activeRecipe;
    final baseline = studioState.activeStockPreset.recipe;
    if (!_floatListEquals(current.colorMatrix, baseline.colorMatrix) ||
        !_typedListEquals(current.colorSlices, baseline.colorSlices) ||
        !_typedListEquals(current.spotHeals, baseline.spotHeals) ||
        !LocalAdjustmentLayerCopyX.listDeepEquals(
          current.localLayers,
          baseline.localLayers,
        )) {
      return true;
    }
    final expectedReset = baseline.copyWith(
      colorMatrix: current.colorMatrix,
      colorSlices: current.colorSlices,
      spotHeals: current.spotHeals,
      localLayers: current.localLayers,
      iso: current.iso,
      exposureTimeNs: current.exposureTimeNs,
      time: current.time,
      isRaw: current.isRaw,
      falseColorEnabled: current.falseColorEnabled,
      zebraStripesEnabled: current.zebraStripesEnabled,
      peakingSensitivity: current.peakingSensitivity,
      peakingColor: current.peakingColor,
      gamutWarningSpace: current.gamutWarningSpace,
      channelIsolationMode: current.channelIsolationMode,
      framingMask: current.framingMask,
      framingMaskMode: current.framingMaskMode,
    );
    return current != expectedReset;
  }

  @override
  State<FilmLabHeaderBar> createState() => _FilmLabHeaderBarState();
}

class _FilmLabHeaderBarState extends State<FilmLabHeaderBar> {
  Timer? _splitButtonHoldTimer;
  bool _splitButtonHoldFired = false;

  @override
  void dispose() {
    _splitButtonHoldTimer?.cancel();
    super.dispose();
  }

  int _countScrollableActions(FilmicStudioState studioState) {
    final isGradingItem = studioState.filmLabGradesSelectedPhoto &&
        (studioState.selectedCapture != null ||
            studioState.selectedVideoClip != null);
    final showUndoRedo = isGradingItem ||
        studioState.editHistory.entries.length > 1 ||
        widget.showHistoryPanel;
    final showHistoryStack = widget.showHistoryPanel;
    final showOverlayToggle = widget.onToggleSideDockOverlay != null;
    return (showUndoRedo ? 2 : 0) +
        (showHistoryStack ? 1 : 0) +
        (showOverlayToggle ? 1 : 0) +
        1;
  }

  @override
  Widget build(BuildContext context) {
    final studioState = widget.studioState;
    final controller = widget.controller;
    final activeTitle = (widget.activeSectionTitle != null &&
            widget.activeSectionTitle!.trim().isNotEmpty)
        ? widget.activeSectionTitle!
        : (widget.showHistoryPanel
            ? FilmicFilmLabStrings.filmLabHistorySheetTitle
            : studioState.activeFilmLabSection.title);
    final selectedVideo = studioState.filmLabGradesSelectedPhoto
        ? studioState.selectedVideoClip
        : null;
    final selectedPhoto =
        studioState.filmLabGradesSelectedPhoto && selectedVideo == null
            ? studioState.selectedCapture
            : null;
    final isGradingPhoto = selectedPhoto != null || selectedVideo != null;
    final showLiveReset = !isGradingPhoto &&
        FilmLabHeaderBar.hasLiveStockModifications(studioState);
    final showTrailingReset = isGradingPhoto || showLiveReset;
    final canSaveAsNewRender = (selectedVideo != null &&
            !selectedVideo.isLogOnly &&
            !selectedVideo.isDeveloping) ||
        (selectedPhoto != null &&
            !selectedPhoto.isRawOnly &&
            !selectedPhoto.isDeveloping);

    return LayoutBuilder(
      builder: (context, constraints) {
        final localWidth =
            constraints.maxWidth.isFinite && constraints.maxWidth > 0.0
                ? constraints.maxWidth
                : MediaQuery.sizeOf(context).width;
        final trailingCommitCount =
            (isGradingPhoto ? 1 : 0) + (canSaveAsNewRender ? 1 : 0);
        final isCompactHeader =
            localWidth < FilmLabHeaderBar._compactHeaderWidthThreshold;
        final isDenseEditHeader = trailingCommitCount >= 1 &&
            localWidth < FilmLabHeaderBar._denseEditHeaderWidthThreshold;
        final isUltraNarrow =
            localWidth < AppConstants.compactDialRowBreakpoint320;
        final horizontalPad =
            isCompactHeader ? LayoutConstants.space4 : LayoutConstants.space6;
        final backTargetWidth = isDenseEditHeader
            ? FilmLabHeaderBar._denseEditBackTargetWidth
            : (isCompactHeader
                ? FilmLabHeaderBar._compactBackTargetWidth
                : LayoutConstants.minTouchTargetSize);
        final compactSlotWidth = isDenseEditHeader
            ? FilmLabHeaderBar._denseEditActionSlotWidth
            : (isCompactHeader
                ? FilmLabHeaderBar._compactActionSlotWidth
                : LayoutConstants.minTouchTargetSize);
        final pinnedResetWidth = isDenseEditHeader
            ? FilmLabHeaderBar._pinnedTrailingCompactWidth
            : compactSlotWidth;
        final minTitleW = isUltraNarrow
            ? FilmLabHeaderBar._ultraNarrowTitleTapWidth
            : (trailingCommitCount >= 1
                ? FilmLabHeaderBar._denseEditTitleTapWidth
                : FilmLabHeaderBar._minTitleTapWidth);
        final innerWidth = math.max(0.0, localWidth - (horizontalPad * 2.0));
        const labeledCommitMinWidth = 560.0;
        const labeledCommitSlotWidth = 76.0;
        final showLabeledCommitPills = localWidth >= labeledCommitMinWidth;
        final commitUnitWidth =
            showLabeledCommitPills ? labeledCommitSlotWidth : pinnedResetWidth;
        final resetReserve = showTrailingReset
            ? (pinnedResetWidth + LayoutConstants.space2)
            : 0.0;
        final pinnedTrailingReserve = resetReserve +
            trailingCommitCount * (commitUnitWidth + LayoutConstants.space2);
        final minActionsFloor = widget.onToggleSideDockOverlay != null
            ? math.max(compactSlotWidth, LayoutConstants.minTouchTargetSize)
            : compactSlotWidth;
        final maxActionsWidth = math.max(
          minActionsFloor,
          innerWidth -
              backTargetWidth -
              pinnedTrailingReserve -
              minTitleW -
              LayoutConstants.space4,
        );
        final actionCount = _countScrollableActions(studioState);
        final overlayToggleExtraWidth = widget.onToggleSideDockOverlay != null
            ? math.max(
                0.0,
                LayoutConstants.minTouchTargetSize - compactSlotWidth,
              )
            : 0.0;
        final estimatedActionsWidth = (actionCount * compactSlotWidth) +
            overlayToggleExtraWidth +
            LayoutConstants.space2;
        final needsScrollFade = estimatedActionsWidth > maxActionsWidth;

        final scrollableActions = SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          physics: const BouncingScrollPhysics(),
          child: _buildTopActions(
            studioState,
            controller,
            compactMinWidth: compactSlotWidth,
          ),
        );

        final isTrailingDismiss = widget.dismissPlacement.isTrailing;
        return Container(
          height: LayoutConstants.topTelemetryPlateHeight,
          padding: EdgeInsets.symmetric(horizontal: horizontalPad),
          child: Row(
            children: <Widget>[
              if (!isTrailingDismiss) ...<Widget>[
                _buildTopBackButton(studioState, minWidth: backTargetWidth),
                const SizedBox(width: LayoutConstants.space2),
              ],
              Expanded(
                child: widget.inlineLeadingActions != null
                    ? Align(
                        alignment: Alignment.centerLeft,
                        child: widget.inlineLeadingActions,
                      )
                    : _buildTitleTapTarget(activeTitle: activeTitle),
              ),
              const SizedBox(width: LayoutConstants.space2),
              ConstrainedBox(
                constraints: BoxConstraints(maxWidth: maxActionsWidth),
                child: needsScrollFade
                    ? HorizontalEdgeFadeMask(
                        stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                        child: scrollableActions,
                      )
                    : scrollableActions,
              ),
              if (isGradingPhoto) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _buildRevertPhotoButton(
                  studioState,
                  controller,
                  compactMinWidth: pinnedResetWidth,
                ),
              ] else if (showLiveReset) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _buildResetButton(
                  controller,
                  compactMinWidth: pinnedResetWidth,
                ),
              ],
              if (canSaveAsNewRender) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _HeaderSaveCopyButton(
                  onTap: () => unawaited(controller.saveActiveEditAsNewCopy()),
                  minWidth: pinnedResetWidth,
                  showLabel: showLabeledCommitPills,
                  suppressTooltip: widget.showHistoryPanel,
                ),
              ],
              if (isGradingPhoto) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _HeaderPhotoDoneButton(
                  onTap: widget.onCommitSave ?? widget.onNavigateBack,
                  minWidth: pinnedResetWidth,
                  showLabel: showLabeledCommitPills,
                  suppressTooltip: widget.showHistoryPanel,
                ),
              ],
              if (isTrailingDismiss) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _buildTopBackButton(studioState, minWidth: backTargetWidth),
              ],
            ],
          ),
        );
      },
    );
  }

  Widget _buildTitleTapTarget({required String activeTitle}) {
    return Semantics(
      key: FilmicFilmLabKeys.filmLabTitle,
      button: true,
      label: activeTitle,
      excludeSemantics: true,
      child: Tooltip(
        message: activeTitle,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: widget.onTapTitle,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Align(
              alignment: Alignment.centerLeft,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                ),
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: Text(
                    activeTitle,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w600,
                      letterSpacing: LayoutConstants.titleLetterSpacing,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildTopBackButton(
    FilmicStudioState studioState, {
    required double minWidth,
  }) {
    final returnsToDarkroom = studioState.filmLabGradesSelectedPhoto &&
        (studioState.selectedCapture != null ||
            studioState.selectedVideoClip != null);
    final label = returnsToDarkroom
        ? FilmicFilmLabStrings.filmLabBackToDarkroomTooltip
        : FilmicFilmLabStrings.filmLabBackToCameraTooltip;
    return Semantics(
      button: true,
      label: label,
      child: Tooltip(
        message: label,
        excludeFromSemantics: true,
        preferBelow: false,
        verticalOffset: LayoutConstants.space16,
        child: InkWell(
          key: FilmicWidgetKeys.workspaceNavViewfinder,
          canRequestFocus: false,
          customBorder: const CircleBorder(),
          onTap: widget.onNavigateBack,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: minWidth,
            ),
            child: Center(
              child: Container(
                width: LayoutConstants.toolsButtonSize,
                height: LayoutConstants.toolsButtonSize,
                alignment: Alignment.center,
                child: RotatedBox(
                  quarterTurns: widget.dismissPlacement.chevronQuarterTurns,
                  child: const BackChevronVectorIcon(
                    size: LayoutConstants.toolbarIconSize,
                    color: FilmicColors.silverHalidePrimary,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildTopActions(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) {
    final isGradingPhoto = studioState.filmLabGradesSelectedPhoto &&
        (studioState.selectedCapture != null ||
            studioState.selectedVideoClip != null);
    final showUndoRedo = isGradingPhoto ||
        studioState.editHistory.entries.length > 1 ||
        widget.showHistoryPanel;
    final showHistoryStack = widget.showHistoryPanel;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (showUndoRedo) ...<Widget>[
          _buildUndoButton(
            studioState,
            controller,
            compactMinWidth: compactMinWidth,
          ),
          _buildRedoButton(
            studioState,
            controller,
            compactMinWidth: compactMinWidth,
          ),
        ],
        if (showHistoryStack)
          _buildHistoryButton(
            studioState,
            compactMinWidth: compactMinWidth,
          ),
        _buildSplitCompareButton(
          studioState,
          controller,
          compactMinWidth: compactMinWidth,
        ),
        if (widget.onToggleSideDockOverlay != null)
          _HeaderAdaptiveActionButton(
            buttonKey: S92UiPolishKeys.filmLabSideDockOverlayToggle,
            tooltip: widget.isSideDockOverlayActive
                ? S92UiPolishStrings.filmLabSideDockSplitTooltip
                : S92UiPolishStrings.filmLabSideDockOverlayTooltip,
            isActive: widget.isSideDockOverlayActive,
            suppressTooltip: widget.showHistoryPanel,
            compactMinWidth: LayoutConstants.minTouchTargetSize,
            icon: FilmicHairlineSvgGlyph(
              svgPathData:
                  FilmicSpectralAndLutSvgPaths.sideDockOverlayTogglePath,
              size: LayoutConstants.toolbarIconSize,
              color: widget.isSideDockOverlayActive
                  ? FilmicColors.silverHalidePrimary
                  : FilmicColors.seleniumSecondary,
            ),
            onTap: widget.onToggleSideDockOverlay,
          ),
      ],
    );
  }

  Widget _buildHistoryStepButton({
    required Key buttonKey,
    required String tooltip,
    required bool canStep,
    required double compactMinWidth,
    required Widget Function(Color color) iconBuilder,
    required VoidCallback onStep,
    VoidCallback? onLongPress,
  }) =>
      _HeaderAdaptiveActionButton(
        buttonKey: buttonKey,
        tooltip: tooltip,
        isActive: false,
        compactMinWidth: compactMinWidth,
        icon: iconBuilder(
          canStep
              ? FilmicColors.seleniumSecondary
              : FilmicColors.engravingMuted,
        ),
        onTap: () {
          if (canStep) {
            onStep();
          }
        },
        onLongPress: onLongPress,
      );

  Widget _buildUndoButton(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) =>
      _buildHistoryStepButton(
        buttonKey: FilmicFilmLabKeys.filmLabUndoButton,
        tooltip: FilmicFilmLabStrings.editHistoryUndoTooltip,
        canStep: studioState.canUndoEdit,
        compactMinWidth: compactMinWidth,
        iconBuilder: (color) => UndoVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          color: color,
        ),
        onStep: controller.undoEdit,
        onLongPress: widget.onToggleHistoryPanel,
      );

  Widget _buildRedoButton(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) =>
      _buildHistoryStepButton(
        buttonKey: FilmicFilmLabKeys.filmLabRedoButton,
        tooltip: FilmicFilmLabStrings.editHistoryRedoTooltip,
        canStep: studioState.canRedoEdit,
        compactMinWidth: compactMinWidth,
        iconBuilder: (color) => RedoVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          color: color,
        ),
        onStep: controller.redoEdit,
      );

  Widget _buildHistoryButton(
    FilmicStudioState studioState, {
    required double compactMinWidth,
  }) =>
      _HeaderAdaptiveActionButton(
        buttonKey: FilmicFilmLabKeys.filmLabHistoryButton,
        tooltip: FilmicFilmLabStrings.editHistoryListTooltip,
        isActive: widget.showHistoryPanel,
        suppressTooltip: widget.showHistoryPanel,
        compactMinWidth: compactMinWidth,
        icon: HistoryStackVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          color: widget.showHistoryPanel
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: widget.onToggleHistoryPanel,
      );

  Widget _buildRevertPhotoButton(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) {
    final video = studioState.selectedVideoClip;
    final photo = video == null ? studioState.selectedCapture : null;
    final canRevert =
        studioState.canUndoEdit || controller.hasUnsavedEditSessionChanges;
    return FilmLabResetMenuButton(
      canRevertToSaved: canRevert,
      isLogVideo: video?.is10BitLog ?? false,
      isRawPhoto: photo?.summary.hasNegative ?? false,
      activeStockName: studioState.activeStockPreset.name,
      compactMinWidth: compactMinWidth,
      suppressTooltip: widget.showHistoryPanel,
      onSelect: (option) {
        switch (option) {
          case FilmLabResetOption.revertToSaved:
            controller.revertPhotoEdit();
          case FilmLabResetOption.neutralSource:
            controller.resetEditToNeutralSource();
          case FilmLabResetOption.stockDefaults:
            controller.resetEditToCurrentStockDefaults();
        }
      },
    );
  }

  void _releaseSplitHold(FilmicStudioController controller) {
    _splitButtonHoldTimer?.cancel();
    _splitButtonHoldTimer = null;
    if (_splitButtonHoldFired) {
      controller.setHoldingOriginalCompare(false);
    }
  }

  Widget _buildSplitCompareButton(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) {
    final splitActive = studioState.effectiveSplitCompareEnabled;
    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (_) {
        _splitButtonHoldTimer?.cancel();
        _splitButtonHoldFired = false;
        _splitButtonHoldTimer = Timer(
          const Duration(
            milliseconds: LayoutConstants.originalCompareHoldDelayMs,
          ),
          () {
            if (!mounted) {
              return;
            }
            _splitButtonHoldFired = true;
            controller.setHoldingOriginalCompare(true);
          },
        );
      },
      onPointerUp: (_) => _releaseSplitHold(controller),
      onPointerCancel: (_) => _releaseSplitHold(controller),
      child: _HeaderAdaptiveActionButton(
        buttonKey: FilmicFilmLabKeys.filmLabToggleSplitButton,
        tooltip: FilmicFilmLabStrings.filmLabSplitCompareTooltip,
        isActive: splitActive,
        compactMinWidth: compactMinWidth,
        icon: SplitCompareVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          isActive: splitActive,
          color: splitActive
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: () {
          if (_splitButtonHoldFired) {
            _splitButtonHoldFired = false;
            return;
          }
          controller.toggleSplitCompare();
        },
      ),
    );
  }

  Widget _buildResetButton(
    FilmicStudioController controller, {
    required double compactMinWidth,
  }) {
    return _HeaderAdaptiveActionButton(
      buttonKey: FilmicFilmLabKeys.resetRecipeButton,
      tooltip: FilmicFilmLabStrings.filmLabResetRecipeTooltip,
      isActive: false,
      compactMinWidth: compactMinWidth,
      icon: const ResetRecipeVectorIcon(
        size: LayoutConstants.toolbarIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: controller.resetRecipeToActiveStockDefault,
    );
  }
}
