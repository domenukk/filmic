import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/display_posture.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_frame_style_bar.dart';
import 'darkroom_trash_sheet.dart';
import 'darkroom_workspace_panels.dart';
import 'film_roll_contact_sheet.dart';

/// Strongly-typed mutually-exclusive inspector drawer state in [DarkroomWorkspace].
enum DarkroomActiveDrawer {
  none(isTallInspector: false, keepsLandscapeContactRailVisible: true),
  info(isTallInspector: true, keepsLandscapeContactRailVisible: false),
  photoFrame(isTallInspector: false, keepsLandscapeContactRailVisible: true),
  composite(isTallInspector: false, keepsLandscapeContactRailVisible: true),
  filmRoll(isTallInspector: false, keepsLandscapeContactRailVisible: true),
  trashBin(isTallInspector: true, keepsLandscapeContactRailVisible: false);

  const DarkroomActiveDrawer({
    required this.isTallInspector,
    required this.keepsLandscapeContactRailVisible,
  });

  final bool isTallInspector;
  final bool keepsLandscapeContactRailVisible;
}

/// Shared `44x44dp` close (`×`) button mounted on every open Darkroom drawer card.
class DarkroomCloseDrawerButton extends StatelessWidget {
  const DarkroomCloseDrawerButton({
    super.key,
    required this.onClose,
  });

  static const Key closeButtonKey =
      FilmicDarkroomKeys.darkroomCloseActiveDrawerButton;
  static const double _iconSize = 13.0;

  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: FilmicDarkroomStrings.darkroomCloseDrawerLabel,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomCloseDrawerLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: closeButtonKey,
            customBorder: const CircleBorder(),
            onTap: onClose,
            child: const SizedBox.square(
              dimension: LayoutConstants.minTouchTargetSize,
              child: Center(
                child: ClosePanelVectorIcon(
                  size: _iconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Compact inline row pairing a compact horizontal/card Darkroom drawer with
/// an explicit `44x44dp` [DarkroomCloseDrawerButton].
class DarkroomCompactDrawerDismissRow extends StatelessWidget {
  const DarkroomCompactDrawerDismissRow({
    super.key,
    required this.child,
    required this.onClose,
  });

  final Widget child;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: <Widget>[
        Flexible(child: child),
        DarkroomCloseDrawerButton(onClose: onClose),
      ],
    );
  }
}

/// Compact drag-handle header + scrollable inspector body for `DarkroomActiveDrawer.info`.
/// Supports dragging up to near-full height and dragging down to collapse or close.
class DarkroomInfoInspectorHeaderAndBody extends StatefulWidget {
  const DarkroomInfoInspectorHeaderAndBody({
    super.key,
    required this.infoInspectorColumn,
    required this.onClose,
    this.onTogglePhotoFrame,
    this.isPhotoFrameEnabled = false,
    this.expandFraction = 0.0,
    this.expandTravelPx = 240.0,
    this.onExpandFractionChanged,
    this.showTopDragHandle = true,
  });

  static const Key headerDragKey = FilmicDarkroomKeys.darkroomInfoSheetHeader;
  static const Key dragHandleKey =
      FilmicDarkroomKeys.darkroomInfoSheetDragHandle;

  final Widget infoInspectorColumn;
  final VoidCallback onClose;
  final VoidCallback? onTogglePhotoFrame;
  final bool isPhotoFrameEnabled;
  final double expandFraction;
  final double expandTravelPx;
  final ValueChanged<double>? onExpandFractionChanged;
  final bool showTopDragHandle;

  @override
  State<DarkroomInfoInspectorHeaderAndBody> createState() =>
      _DarkroomInfoInspectorHeaderAndBodyState();
}

class _DarkroomInfoInspectorHeaderAndBodyState
    extends State<DarkroomInfoInspectorHeaderAndBody> {
  static const double _expandedDetentThreshold = 0.5;

  double _accumulatedDownwardDy = 0.0;
  bool _startedExpanded = false;

  void _handleDragStart(DragStartDetails _) {
    _accumulatedDownwardDy = 0.0;
    _startedExpanded = widget.expandFraction > _expandedDetentThreshold;
  }

  void _handleDragUpdate(DragUpdateDetails details) {
    final onExpand = widget.onExpandFractionChanged;
    final dy = details.delta.dy;
    if (onExpand != null && widget.expandTravelPx > 1.0) {
      final travel = widget.expandTravelPx;
      final cur = widget.expandFraction;
      if (dy < 0.0) {
        if (_accumulatedDownwardDy > 0.0) {
          final rec = math.min(_accumulatedDownwardDy, -dy);
          _accumulatedDownwardDy -= rec;
          final rem = -dy - rec;
          if (rem > 0.0) {
            onExpand((cur + rem / travel).clamp(0.0, 1.0));
          }
        } else {
          onExpand((cur + (-dy) / travel).clamp(0.0, 1.0));
        }
        return;
      }
      if (cur > 0.0) {
        final next = (cur - dy / travel).clamp(0.0, 1.0);
        onExpand(next);
        return;
      }
      if (_startedExpanded) {
        return;
      }
    }
    _accumulatedDownwardDy += dy;
  }

  void _handleDragEnd(DragEndDetails details) {
    final velocityY = details.primaryVelocity ?? 0.0;
    final onExpand = widget.onExpandFractionChanged;
    final cur = widget.expandFraction;
    if (onExpand != null) {
      if (_startedExpanded) {
        final collapse =
            velocityY >= LayoutConstants.sheetExpandFlingVelocity ||
                cur <= LayoutConstants.sheetCollapseSnapFraction;
        onExpand(collapse ? 0.0 : 1.0);
        _accumulatedDownwardDy = 0.0;
        return;
      }
      if (velocityY <= -LayoutConstants.sheetExpandFlingVelocity ||
          cur >= LayoutConstants.sheetExpandSnapFraction) {
        onExpand(1.0);
        _accumulatedDownwardDy = 0.0;
        return;
      }
      if (cur > 0.0) {
        onExpand(0.0);
      }
    }
    final draggedDownEnough = _accumulatedDownwardDy >=
        LayoutConstants.darkroomSheetDragCloseMinDistance;
    final flungDownEnough = cur <= 0.0 &&
        velocityY >= LayoutConstants.darkroomSheetDragCloseMinVelocity;
    _accumulatedDownwardDy = 0.0;
    if (draggedDownEnough || flungDownEnough) {
      widget.onClose();
    }
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        MouseRegion(
          cursor: SystemMouseCursors.resizeUpDown,
          child: GestureDetector(
            key: DarkroomInfoInspectorHeaderAndBody.headerDragKey,
            behavior: HitTestBehavior.opaque,
            onVerticalDragStart: _handleDragStart,
            onVerticalDragUpdate: _handleDragUpdate,
            onVerticalDragEnd: _handleDragEnd,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                if (widget.showTopDragHandle)
                  Padding(
                    padding: const EdgeInsets.only(top: LayoutConstants.space6),
                    child: Center(
                      child: DecoratedBox(
                        key: DarkroomInfoInspectorHeaderAndBody.dragHandleKey,
                        decoration: BoxDecoration(
                          color: FilmicColors.silverHalidePrimary.withValues(
                            alpha: LayoutConstants.darkroomSheetDragHandleAlpha,
                          ),
                          borderRadius:
                              BorderRadius.circular(LayoutConstants.radiusPill),
                        ),
                        child: const SizedBox(
                          width: LayoutConstants.darkroomSheetDragHandleWidth,
                          height: LayoutConstants.darkroomSheetDragHandleHeight,
                        ),
                      ),
                    ),
                  ),
                Padding(
                  padding: EdgeInsets.only(
                    left: LayoutConstants.space12,
                    right: LayoutConstants.space4,
                    top:
                        widget.showTopDragHandle ? 0.0 : LayoutConstants.space8,
                  ),
                  child: Row(
                    children: <Widget>[
                      Expanded(
                        child: Text(
                          FilmicDarkroomStrings.darkroomInfoDrawerHeaderTitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: FilmicTheme.captionMonoStyle.copyWith(
                            color: FilmicColors.silverHalidePrimary,
                            fontWeight: FontWeight.w600,
                            letterSpacing: LayoutConstants.titleLetterSpacing,
                          ),
                        ),
                      ),
                      DarkroomCloseDrawerButton(onClose: widget.onClose),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
        Flexible(child: widget.infoInspectorColumn),
      ],
    );
  }
}

/// Intrinsic-height semi-transparent frosted-glass floating vertical contact-sheet
/// strip for landscape Darkroom studios (`alpha: 0.54`).
class DarkroomFloatingContactRail extends StatelessWidget {
  const DarkroomFloatingContactRail({
    super.key,
    required this.studioState,
    required this.maxAvailableHeight,
    required this.contactSheetBuilder,
  });

  final FilmicStudioState studioState;
  final double maxAvailableHeight;
  final Widget Function(double boundedHeight) contactSheetBuilder;

  @override
  Widget build(BuildContext context) {
    final totalCount = studioState.unifiedRollItems.length +
        studioState.damagedRollEntries.length;
    final intrinsicHeight =
        FilmRollContactSheet.computeIntrinsicVerticalExtent(totalCount);
    final upperBound = math.max(
      LayoutConstants.darkroomContactRailMinHeight,
      maxAvailableHeight,
    );
    final railHeight = intrinsicHeight.clamp(
      LayoutConstants.darkroomContactRailMinHeight,
      upperBound,
    );

    return FilmicFrostedOverlaySurface(
      surfaceAlpha: LayoutConstants.frostedOverlayRailAlpha,
      borderRadius:
          BorderRadius.circular(LayoutConstants.frostedOverlayCompactRadius),
      child: contactSheetBuilder(railHeight),
    );
  }
}

/// Intrinsic-sized frosted-glass floating drawer for landscape [DarkroomWorkspace]:
/// - Compact drawers (`composite`, `filmRoll`) float as compact (`~56–90dp`)
///   frosted cards right above the bottom bar without painting a full-height
///   black column or hiding the vertical contact sheet.
/// - Tall inspector drawers (`info`, `trashBin`) float on the right with
///   `mainAxisSize: MainAxisSize.min` bounded above the bottom bar.
class DarkroomLandscapeFloatingDrawer extends StatelessWidget {
  const DarkroomLandscapeFloatingDrawer({
    super.key,
    required this.activeDrawer,
    required this.isChromeHidden,
    required this.studioState,
    required this.controller,
    required this.sideDockWidth,
    required this.maxInspectorHeight,
    required this.rightRailClearance,
    required this.bottomClearance,
    required this.infoInspectorColumn,
    required this.compositeBarBuilder,
    required this.onCloseDrawer,
    this.safeInsets = EdgeInsets.zero,
    this.onTogglePhotoFrame,
  });

  static const Key splitLayoutKey =
      FilmicDarkroomKeys.darkroomTabletSplitLayout;

  final DarkroomActiveDrawer activeDrawer;
  final bool isChromeHidden;
  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final double sideDockWidth;
  final double maxInspectorHeight;
  final double rightRailClearance;
  final double bottomClearance;
  final Widget infoInspectorColumn;
  final Widget Function() compositeBarBuilder;
  final VoidCallback onCloseDrawer;
  final EdgeInsets safeInsets;
  final VoidCallback? onTogglePhotoFrame;

  @override
  Widget build(BuildContext context) {
    if (activeDrawer == DarkroomActiveDrawer.none) {
      return const SizedBox.shrink();
    }
    if (activeDrawer.isTallInspector) {
      final Widget tallBody = switch (activeDrawer) {
        DarkroomActiveDrawer.info => DarkroomInfoInspectorHeaderAndBody(
            infoInspectorColumn: infoInspectorColumn,
            onClose: onCloseDrawer,
            onTogglePhotoFrame: onTogglePhotoFrame,
            isPhotoFrameEnabled: studioState.photoFrameConfig.isEnabled,
            showTopDragHandle: false,
          ),
        DarkroomActiveDrawer.trashBin => SingleChildScrollView(
            primary: false,
            child: DarkroomTrashSheet(
              studioState: studioState,
              controller: controller,
              onClose: onCloseDrawer,
            ),
          ),
        DarkroomActiveDrawer.none ||
        DarkroomActiveDrawer.photoFrame ||
        DarkroomActiveDrawer.composite ||
        DarkroomActiveDrawer.filmRoll =>
          const SizedBox.shrink(),
      };
      return Positioned(
        top: safeInsets.top + LayoutConstants.studioFloatingEdgeMargin,
        right: safeInsets.right + LayoutConstants.studioFloatingEdgeMargin,
        width: sideDockWidth,
        child: FilmicAnimatedStudioChrome(
          isHidden: isChromeHidden,
          hiddenSlideOffset: const Offset(
            LayoutConstants.studioChromeSlideFraction,
            0.0,
          ),
          child: ConstrainedBox(
            key: splitLayoutKey,
            constraints: BoxConstraints(
              maxHeight: math.max(
                LayoutConstants.minTouchTargetSize,
                maxInspectorHeight,
              ),
            ),
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              excludeFromSemantics: true,
              onHorizontalDragEnd: (details) {
                final velocity = details.primaryVelocity ?? 0.0;
                if (velocity >= LayoutConstants.deckPanelDismissVelocity) {
                  onCloseDrawer();
                }
              },
              child: FilmicFrostedOverlaySurface(
                borderRadius: BorderRadius.circular(
                  LayoutConstants.frostedOverlayCardRadius,
                ),
                child: tallBody,
              ),
            ),
          ),
        ),
      );
    }

    final Widget compactBody = switch (activeDrawer) {
      DarkroomActiveDrawer.photoFrame => DarkroomFrameStyleBar(
          studioState: studioState,
          controller: controller,
        ),
      DarkroomActiveDrawer.filmRoll => FilmRollModeControls(
          studioState: studioState,
          controller: controller,
        ),
      DarkroomActiveDrawer.composite => compositeBarBuilder(),
      DarkroomActiveDrawer.none ||
      DarkroomActiveDrawer.info ||
      DarkroomActiveDrawer.trashBin =>
        const SizedBox.shrink(),
    };

    return Positioned(
      left: safeInsets.left + LayoutConstants.studioFloatingEdgeMargin,
      right: rightRailClearance,
      bottom: bottomClearance,
      child: FilmicAnimatedStudioChrome(
        isHidden: isChromeHidden,
        child: Align(
          alignment: Alignment.bottomCenter,
          child: ConstrainedBox(
            key: splitLayoutKey,
            constraints: BoxConstraints(
              maxWidth: LayoutConstants.darkroomFloatingCardMaxWidth,
              maxHeight: math.max(
                LayoutConstants.minTouchTargetSize,
                maxInspectorHeight,
              ),
            ),
            child: FilmicFrostedOverlaySurface(
              borderRadius: BorderRadius.circular(
                LayoutConstants.frostedOverlayCompactRadius,
              ),
              child: SingleChildScrollView(
                primary: false,
                child: DarkroomCompactDrawerDismissRow(
                  onClose: onCloseDrawer,
                  child: compactBody,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Portrait Darkroom frosted bottom overlay combining collapsible drawers,
/// EXIF/action bar, and horizontal 35mm contact sheet inside one half-transparent
/// blurred glass surface.
class DarkroomPortraitFrostedBottomStack extends StatelessWidget {
  const DarkroomPortraitFrostedBottomStack({
    super.key,
    this.topIntegratedRows,
    required this.collapsibleDrawers,
    required this.exifAndActionsBar,
    required this.horizontalContactSheet,
    this.bottomSafeInset = 0.0,
  });

  final Widget? topIntegratedRows;
  final Widget collapsibleDrawers;
  final Widget exifAndActionsBar;
  final Widget horizontalContactSheet;
  final double bottomSafeInset;

  @override
  Widget build(BuildContext context) {
    return FilmicFrostedOverlaySurface(
      borderRadius: const BorderRadius.vertical(
        top: Radius.circular(LayoutConstants.frostedOverlayCardRadius),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          if (topIntegratedRows != null) topIntegratedRows!,
          collapsibleDrawers,
          exifAndActionsBar,
          horizontalContactSheet,
          if (bottomSafeInset > 0.0) SizedBox(height: bottomSafeInset),
        ],
      ),
    );
  }
}

/// Half-open horizontal tabletop layout for Darkroom (dual-screen & Android
/// foldables): keeps the photo/video viewer strictly above the crease while
/// placing EXIF controls, active drawers, and the 35mm contact sheet below it.
/// Resolves Tabletop (horizontal crease) or Book (vertical crease) Darkroom
/// split layout when a foldable is half-open, or returns `null` for standard
/// flat layouts.
Widget? buildDarkroomFoldableSplitIfActive({
  required BoxConstraints studioConstraints,
  required DisplayPosture displayPosture,
  required EdgeInsets safeInsets,
  required bool isChromeHidden,
  required Widget previewArea,
  required Widget floatingPills,
  required Widget bottomControls,
  bool hasOpenDrawer = false,
}) {
  final foldMode =
      displayPosture.resolveFoldLayoutMode(studioConstraints.biggest);
  if (foldMode == DisplayFoldLayoutMode.tabletop) {
    final crease =
        displayPosture.primaryHorizontalCrease(studioConstraints.biggest);
    if (crease != null) {
      return DarkroomTabletopSplitLayout(
        viewportHeight: studioConstraints.maxHeight,
        horizontalCrease: crease,
        safeInsets: safeInsets,
        isChromeHidden: isChromeHidden,
        hasOpenDrawer: hasOpenDrawer,
        previewArea: previewArea,
        floatingPills: floatingPills,
        bottomControls: bottomControls,
      );
    }
  }
  if (foldMode == DisplayFoldLayoutMode.book) {
    final crease =
        displayPosture.primaryVerticalCrease(studioConstraints.biggest);
    if (crease != null) {
      return DarkroomBookSplitLayout(
        viewportWidth: studioConstraints.maxWidth,
        verticalCrease: crease,
        safeInsets: safeInsets,
        isChromeHidden: isChromeHidden,
        hasOpenDrawer: hasOpenDrawer,
        previewArea: previewArea,
        floatingPills: floatingPills,
        bottomControls: bottomControls,
      );
    }
  }
  return null;
}

class DarkroomTabletopSplitLayout extends StatelessWidget {
  const DarkroomTabletopSplitLayout({
    super.key,
    required this.viewportHeight,
    required this.horizontalCrease,
    required this.safeInsets,
    required this.isChromeHidden,
    required this.previewArea,
    required this.floatingPills,
    required this.bottomControls,
    this.hasOpenDrawer = false,
  });

  final double viewportHeight;
  final Rect horizontalCrease;
  final EdgeInsets safeInsets;
  final bool isChromeHidden;
  final bool hasOpenDrawer;
  final Widget previewArea;
  final Widget floatingPills;
  final Widget bottomControls;

  @override
  Widget build(BuildContext context) {
    if (isChromeHidden) {
      return KeyedSubtree(
        key: FilmicDarkroomKeys.darkroomTabletopLayout,
        child: previewArea,
      );
    }
    final topSafePreview = Padding(
      padding: EdgeInsets.only(top: safeInsets.top),
      child: previewArea,
    );
    if (!hasOpenDrawer) {
      return Column(
        key: FilmicDarkroomKeys.darkroomTabletopLayout,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Expanded(
            child: Stack(
              fit: StackFit.expand,
              children: <Widget>[
                Positioned.fill(child: topSafePreview),
                Positioned(
                  left: safeInsets.left,
                  right: safeInsets.right,
                  bottom: LayoutConstants.space6,
                  child: floatingPills,
                ),
              ],
            ),
          ),
          ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                left: safeInsets.left,
                right: safeInsets.right,
              ),
              child: bottomControls,
            ),
          ),
        ],
      );
    }
    final upperHeight = horizontalCrease.top.clamp(0.0, viewportHeight);
    final creaseGap = math.max(
      horizontalCrease.height,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final lowerHeight = math.max(0.0, viewportHeight - upperHeight - creaseGap);
    return Column(
      key: FilmicDarkroomKeys.darkroomTabletopLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          height: upperHeight,
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              Positioned.fill(child: topSafePreview),
              Positioned(
                left: safeInsets.left,
                right: safeInsets.right,
                bottom: LayoutConstants.space6,
                child: floatingPills,
              ),
            ],
          ),
        ),
        SizedBox(height: creaseGap),
        SizedBox(
          height: lowerHeight,
          child: ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                left: safeInsets.left,
                right: safeInsets.right,
              ),
              child: Align(
                alignment: Alignment.bottomCenter,
                child: SingleChildScrollView(
                  primary: false,
                  reverse: true,
                  child: bottomControls,
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// Half-open vertical book layout for Darkroom (dual-screen & Android
/// foldables): left page shows the photo/video viewer cleanly while the right
/// page holds EXIF actions, active drawers, and the 35mm contact sheet.
class DarkroomBookSplitLayout extends StatelessWidget {
  const DarkroomBookSplitLayout({
    super.key,
    required this.viewportWidth,
    required this.verticalCrease,
    required this.safeInsets,
    required this.isChromeHidden,
    required this.previewArea,
    required this.floatingPills,
    required this.bottomControls,
    this.hasOpenDrawer = false,
  });

  final double viewportWidth;
  final Rect verticalCrease;
  final EdgeInsets safeInsets;
  final bool isChromeHidden;
  final bool hasOpenDrawer;
  final Widget previewArea;
  final Widget floatingPills;
  final Widget bottomControls;

  @override
  Widget build(BuildContext context) {
    if (isChromeHidden) {
      return KeyedSubtree(
        key: FilmicDarkroomKeys.darkroomBookLayout,
        child: previewArea,
      );
    }
    final topSafePreview = Padding(
      padding: EdgeInsets.only(top: safeInsets.top),
      child: previewArea,
    );
    if (!hasOpenDrawer) {
      return Column(
        key: FilmicDarkroomKeys.darkroomBookLayout,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Expanded(
            child: Stack(
              fit: StackFit.expand,
              children: <Widget>[
                Positioned.fill(child: topSafePreview),
                Positioned(
                  left: safeInsets.left,
                  right: safeInsets.right,
                  bottom: LayoutConstants.space6,
                  child: floatingPills,
                ),
              ],
            ),
          ),
          ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                left: safeInsets.left,
                right: safeInsets.right,
              ),
              child: bottomControls,
            ),
          ),
        ],
      );
    }
    final leftWidth = verticalCrease.left.clamp(0.0, viewportWidth);
    final creaseGap = math.max(
      verticalCrease.width,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final rightWidth = math.max(0.0, viewportWidth - leftWidth - creaseGap);
    return Row(
      key: FilmicDarkroomKeys.darkroomBookLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          width: leftWidth,
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              Positioned.fill(child: topSafePreview),
              Positioned(
                left: safeInsets.left,
                right: LayoutConstants.space6,
                bottom: safeInsets.bottom + LayoutConstants.space6,
                child: floatingPills,
              ),
            ],
          ),
        ),
        SizedBox(width: creaseGap),
        SizedBox(
          width: rightWidth,
          child: ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                top: safeInsets.top,
                right: safeInsets.right,
              ),
              child: Align(
                alignment: Alignment.bottomCenter,
                child: SingleChildScrollView(
                  primary: false,
                  reverse: true,
                  child: bottomControls,
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}
