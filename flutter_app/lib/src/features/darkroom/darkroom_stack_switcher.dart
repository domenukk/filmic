import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_stack_variant_labels.dart';

export 'darkroom_stack_stage_overlays.dart';
export 'darkroom_stack_variant_labels.dart';

/// Quick action presented on long-press of a non-developing version chip in
/// [DarkroomStackSwitcherPill].
enum DarkroomStackChipAction {
  duplicate(
    label: FilmicDarkroomStrings.darkroomExportDuplicateRenderLabel,
    itemKey: FilmicDarkroomKeys.darkroomStackChipDuplicateItem,
  ),
  deleteVersion(
    label: FilmicDarkroomStrings.darkroomStackChipDeleteLabel,
    itemKey: FilmicDarkroomKeys.darkroomStackChipDeleteItem,
  );

  const DarkroomStackChipAction({
    required this.label,
    required this.itemKey,
  });

  final String label;
  final Key itemKey;
}

/// Compact rangefinder translucent frosted stack switcher pill shown above
/// the Darkroom action bar when a multi-version [PhotoRollItem] or [VideoRollItem]
/// stack is selected (`isStacked`, `!isChromeHidden`, `activeDrawer == none`).
class DarkroomStackSwitcherPill extends StatefulWidget {
  DarkroomStackSwitcherPill({
    super.key,
    required PhotoRollItem item,
    required CapturedFrameRecord selectedCapture,
    required FilmicStudioController controller,
  })  : stackId = item.stackId,
        activeRenderId = selectedCapture.id,
        canAddVariant = !selectedCapture.isDeveloping,
        variants = buildPhotoStackVariantEntries(item),
        onSelectRender = ((renderId) =>
            controller.selectStackRender(item.stackId, renderId)),
        onAddRender = (() => unawaited(
              controller.duplicateCaptureAsNewRender(
                sourceRenderId: selectedCapture.id,
              ),
            )),
        onDuplicateRender = ((renderId) => unawaited(
              controller.duplicateCaptureAsNewRender(sourceRenderId: renderId),
            )),
        onDeleteRender = ((renderId) => unawaited(
              controller.trashRollItemById(item.stackId, renderId: renderId),
            ));

  DarkroomStackSwitcherPill.forVideo({
    super.key,
    required VideoRollItem clip,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
  })  : stackId = clip.effectiveStackId,
        activeRenderId = clip.id,
        canAddVariant = !clip.isDeveloping,
        variants = buildVideoStackVariantEntries(
          clip,
          filmStockCatalog: studioState.filmStockCatalog,
        ),
        onSelectRender = ((renderId) => controller.selectVideoStackRender(
              clip.effectiveStackId,
              renderId,
            )),
        onAddRender = (() => unawaited(
              controller.duplicateVideoClipAsNewRender(sourceClipId: clip.id),
            )),
        onDuplicateRender = ((renderId) => unawaited(
              controller.duplicateVideoClipAsNewRender(sourceClipId: renderId),
            )),
        onDeleteRender = ((renderId) => unawaited(
              controller.trashRollItemById(
                clip.effectiveStackId,
                renderId: renderId,
              ),
            ));

  static const Key pillKey = FilmicDarkroomKeys.darkroomStackSwitcherPill;
  static const Key addRenderButtonKey =
      FilmicDarkroomKeys.darkroomStackAddRenderButton;
  static const Key chipMenuKey = FilmicDarkroomKeys.darkroomStackChipMenu;
  static const Key chipDuplicateItemKey =
      FilmicDarkroomKeys.darkroomStackChipDuplicateItem;
  static const Key chipDeleteItemKey =
      FilmicDarkroomKeys.darkroomStackChipDeleteItem;

  final String stackId;
  final String activeRenderId;
  final bool canAddVariant;
  final List<DarkroomStackVariantEntry> variants;
  final ValueChanged<String> onSelectRender;
  final VoidCallback onAddRender;
  final ValueChanged<String> onDuplicateRender;
  final ValueChanged<String> onDeleteRender;

  static Key renderChipKey(String renderId) =>
      FilmicDarkroomKeys.darkroomStackRenderChip(renderId);

  @override
  State<DarkroomStackSwitcherPill> createState() =>
      _DarkroomStackSwitcherPillState();
}

class _DarkroomStackSwitcherPillState extends State<DarkroomStackSwitcherPill> {
  static const double _overflowExtentEpsilonPx = 0.5;
  static const double _activeChipScrollAlignment = 0.5;
  static const double _chipMenuMinWidth = 172.0;
  static const double _chipMenuIconSize = LayoutConstants.menuIconSize;

  final ScrollController _scrollController = ScrollController();
  final Map<(String, String), GlobalKey> _chipKeys =
      <(String, String), GlobalKey>{};
  bool _hasHorizontalOverflow = false;
  bool _overflowSyncScheduled = false;
  double _lastMediaWidth = 0.0;

  @override
  void initState() {
    super.initState();
    _schedulePostFrameSync(
      ensureVisible: _resolveActiveIndex() > 0,
      immediate: true,
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final width = MediaQuery.sizeOf(context).width;
    if (width > 0.0 &&
        (width - _lastMediaWidth).abs() > _overflowExtentEpsilonPx) {
      final hadPrevious = _lastMediaWidth > 0.0;
      _lastMediaWidth = width;
      if (hadPrevious) {
        _hasHorizontalOverflow = false;
        _schedulePostFrameSync(ensureVisible: true, immediate: true);
      }
    }
  }

  @override
  void didUpdateWidget(covariant DarkroomStackSwitcherPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    _pruneStaleChipKeys();
    final stackChanged = widget.stackId != oldWidget.stackId;
    final countChanged = widget.variants.length != oldWidget.variants.length;
    final activeChanged = widget.activeRenderId != oldWidget.activeRenderId;
    if (stackChanged) {
      _hasHorizontalOverflow = false;
      if (_scrollController.hasClients) {
        _scrollController.jumpTo(0.0);
      }
    } else if (widget.variants.length < oldWidget.variants.length) {
      _hasHorizontalOverflow = false;
    }
    if (stackChanged || countChanged || activeChanged) {
      _schedulePostFrameSync(
        ensureVisible: true,
        immediate: stackChanged || countChanged,
      );
    }
  }

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  void _schedulePostFrameSync({
    required bool ensureVisible,
    required bool immediate,
  }) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      _syncOverflowFromController();
      if (ensureVisible) {
        _ensureActiveChipVisible(immediate: immediate);
      }
    });
  }

  GlobalKey _keyForVariant(String renderId) =>
      _chipKeys.putIfAbsent((widget.stackId, renderId), GlobalKey.new);

  void _pruneStaleChipKeys() {
    final activeKeys = <(String, String)>{
      for (final variant in widget.variants) (widget.stackId, variant.id),
    };
    _chipKeys.removeWhere((key, _) => !activeKeys.contains(key));
  }

  int _resolveActiveIndex() {
    final renders = widget.variants;
    final rawIdx = renders.indexWhere((r) => r.id == widget.activeRenderId);
    return rawIdx >= 0 ? rawIdx : (renders.isEmpty ? 0 : renders.length - 1);
  }

  void _syncOverflowFromController() {
    if (_scrollController.hasClients) {
      _applyOverflowFlag(
        _scrollController.position.maxScrollExtent > _overflowExtentEpsilonPx,
      );
    }
  }

  void _handleHorizontalMetrics(ScrollMetrics metrics) {
    if (metrics.axis != Axis.horizontal) {
      return;
    }
    final nextOverflow = metrics.maxScrollExtent > _overflowExtentEpsilonPx;
    if (nextOverflow == _hasHorizontalOverflow) {
      return;
    }
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      if (!_overflowSyncScheduled) {
        _overflowSyncScheduled = true;
        _schedulePostFrameSync(ensureVisible: false, immediate: true);
        WidgetsBinding.instance.addPostFrameCallback((_) {
          _overflowSyncScheduled = false;
        });
      }
      return;
    }
    _applyOverflowFlag(nextOverflow);
  }

  void _applyOverflowFlag(bool nextOverflow) {
    if (nextOverflow == _hasHorizontalOverflow || !mounted) {
      return;
    }
    setState(() => _hasHorizontalOverflow = nextOverflow);
    if (nextOverflow) {
      _schedulePostFrameSync(ensureVisible: true, immediate: true);
    }
  }

  void _ensureActiveChipVisible({required bool immediate}) {
    final renders = widget.variants;
    if (renders.isEmpty) {
      return;
    }
    final activeId = renders[_resolveActiveIndex()].id;
    final targetContext = _chipKeys[(widget.stackId, activeId)]?.currentContext;
    if (targetContext == null) {
      return;
    }
    unawaited(
      Scrollable.ensureVisible(
        targetContext,
        alignment: _activeChipScrollAlignment,
        duration: immediate
            ? Duration.zero
            : const Duration(
                milliseconds: LayoutConstants.dialAutoScrollDurationMs,
              ),
        curve: Curves.easeOutCubic,
      ),
    );
  }

  Widget _buildChipMenuLeadingIcon(DarkroomStackChipAction action) =>
      switch (action) {
        DarkroomStackChipAction.duplicate => const StackAddRenderVectorIcon(
            size: _chipMenuIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
        DarkroomStackChipAction.deleteVersion => const TrashCanVectorIcon(
            size: _chipMenuIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
      };

  void _dispatchChipAction(DarkroomStackChipAction action, String renderId) {
    switch (action) {
      case DarkroomStackChipAction.duplicate:
        widget.onDuplicateRender(renderId);
      case DarkroomStackChipAction.deleteVersion:
        widget.onDeleteRender(renderId);
    }
  }

  Widget _buildChipMenuItem({
    required DarkroomStackChipAction action,
    required DarkroomStackVariantEntry render,
  }) {
    return MenuItemButton(
      key: action.itemKey,
      style: const ButtonStyle(
        minimumSize: WidgetStatePropertyAll<Size>(
          Size(0.0, LayoutConstants.minTouchTargetSize),
        ),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      onPressed: render.isDeveloping
          ? null
          : () => _dispatchChipAction(action, render.id),
      leadingIcon: SizedBox(
        width: LayoutConstants.space20,
        child: Center(child: _buildChipMenuLeadingIcon(action)),
      ),
      child: Text(
        action.label,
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

  Widget _buildRenderVariantChip({
    required DarkroomStackVariantEntry render,
    required bool isActive,
  }) {
    final label = render.label;
    final labelText = FilmicTallyChoice.text(label, isSelected: isActive);
    final choiceChild = render.isDeveloping
        ? Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              const SizedBox.square(
                dimension: LayoutConstants.developingStatusSpinnerSize,
                child: CircularProgressIndicator(
                  strokeWidth: LayoutConstants.fineProgressStroke,
                  color: FilmicColors.brassDialAccent,
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              labelText,
            ],
          )
        : labelText;

    void selectThisRender() => widget.onSelectRender(render.id);
    final canOpenQuickActions = !render.isDeveloping;
    final tooltipMessage = canOpenQuickActions
        ? '$label${StringConstants.readoutSeparator}'
            '${FilmicDarkroomStrings.darkroomStackChipActionsHint}'
        : label;

    return MenuAnchor(
      alignmentOffset: const Offset(0.0, -LayoutConstants.space4),
      consumeOutsideTap: true,
      style: const MenuStyle(
        backgroundColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        shadowColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        surfaceTintColor: WidgetStatePropertyAll<Color>(Colors.transparent),
        elevation: WidgetStatePropertyAll<double>(0.0),
        padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(EdgeInsets.zero),
      ),
      menuChildren: <Widget>[
        FilmicFrostedOverlaySurface(
          key: DarkroomStackSwitcherPill.chipMenuKey,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
          padding: const EdgeInsets.symmetric(vertical: LayoutConstants.space4),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minWidth: _chipMenuMinWidth),
            child: IntrinsicWidth(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  for (final action in DarkroomStackChipAction.values)
                    _buildChipMenuItem(action: action, render: render),
                ],
              ),
            ),
          ),
        ),
      ],
      builder: (context, menuController, _) {
        void toggleQuickActionsMenu() {
          if (!canOpenQuickActions) {
            return;
          }
          if (menuController.isOpen) {
            menuController.close();
          } else {
            unawaited(FilmicHapticService.instance.triggerDetent());
            menuController.open();
          }
        }

        return Semantics(
          key: DarkroomStackSwitcherPill.renderChipKey(render.id),
          container: true,
          button: true,
          selected: isActive,
          excludeSemantics: true,
          label: label,
          onTap: selectThisRender,
          onLongPress: canOpenQuickActions ? toggleQuickActionsMenu : null,
          onLongPressHint: canOpenQuickActions
              ? FilmicDarkroomStrings.darkroomStackChipActionsHint
              : null,
          child: Tooltip(
            message: tooltipMessage,
            excludeFromSemantics: true,
            preferBelow: false,
            triggerMode: TooltipTriggerMode.manual,
            child: Material(
              key: _keyForVariant(render.id),
              type: MaterialType.transparency,
              child: InkWell(
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                onTap: selectThisRender,
                onLongPress:
                    canOpenQuickActions ? toggleQuickActionsMenu : null,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Center(
                    widthFactor: LayoutConstants.unscaledCropFactor,
                    heightFactor: LayoutConstants.unscaledCropFactor,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space6,
                        vertical: LayoutConstants.space4,
                      ),
                      child: FilmicTallyChoice(
                        isSelected: isActive,
                        child: choiceChild,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _buildAddRenderButton() {
    final addStackedRender = widget.onAddRender;

    return Semantics(
      key: DarkroomStackSwitcherPill.addRenderButtonKey,
      container: true,
      button: true,
      excludeSemantics: true,
      label: FilmicDarkroomStrings.darkroomStackAddRenderTooltip,
      onTap: addStackedRender,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomStackAddRenderTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: addStackedRender,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: const Center(
                widthFactor: LayoutConstants.unscaledCropFactor,
                heightFactor: LayoutConstants.unscaledCropFactor,
                child: PlusHairlineVectorIcon(
                  size: LayoutConstants.stackSwitcherAddIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final renders = widget.variants;
    final activeIdx = _resolveActiveIndex();
    final exceedsThreshold =
        renders.length > LayoutConstants.stackSwitcherScrollChipThreshold;
    final countText =
        '${activeIdx + 1}${FilmicDarkroomStrings.darkroomStackCountSeparator}${renders.length}';
    final showCount = exceedsThreshold || _hasHorizontalOverflow;
    final headerSemantics =
        '${FilmicDarkroomStrings.darkroomStackVersionsLabel} $countText';
    final headerStyle = FilmicTheme.microEngravedStyle.copyWith(
      fontSize: LayoutConstants.fontMicro,
      color: FilmicColors.seleniumSecondary,
      fontWeight: FontWeight.w600,
      fontFeatures: const <ui.FontFeature>[
        ui.FontFeature.tabularFigures(),
      ],
    );

    final chipsRow = NotificationListener<ScrollMetricsNotification>(
      onNotification: (notification) {
        _handleHorizontalMetrics(notification.metrics);
        return false;
      },
      child: NotificationListener<ScrollNotification>(
        onNotification: (notification) {
          _handleHorizontalMetrics(notification.metrics);
          return false;
        },
        child: SingleChildScrollView(
          controller: _scrollController,
          scrollDirection: Axis.horizontal,
          primary: false,
          physics: const BouncingScrollPhysics(),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              for (var i = 0; i < renders.length; i++) ...<Widget>[
                if (i > 0) const SizedBox(width: LayoutConstants.space4),
                _buildRenderVariantChip(
                  render: renders[i],
                  isActive: i == activeIdx,
                ),
              ],
            ],
          ),
        ),
      ),
    );

    return ConstrainedBox(
      constraints: const BoxConstraints(
        maxWidth: LayoutConstants.stackSwitcherMaxWidth,
      ),
      child: FilmicFrostedOverlaySurface(
        key: DarkroomStackSwitcherPill.pillKey,
        borderRadius: BorderRadius.circular(
          LayoutConstants.frostedOverlayCompactRadius,
        ),
        child: Padding(
          padding: const EdgeInsets.only(
            left: LayoutConstants.space12,
            right: LayoutConstants.space6,
            top: LayoutConstants.space2,
            bottom: LayoutConstants.space2,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Semantics(
                label: headerSemantics,
                child: Tooltip(
                  message: headerSemantics,
                  excludeFromSemantics: true,
                  preferBelow: false,
                  child: Padding(
                    padding: const EdgeInsets.only(
                      bottom: LayoutConstants.proToolsTallyGap +
                          LayoutConstants.proToolsTallyThickness,
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        const StackLayersVectorIcon(
                          size: LayoutConstants.menuIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                        if (showCount) ...<Widget>[
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            countText,
                            maxLines: 1,
                            softWrap: false,
                            style: headerStyle,
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              Flexible(
                child: HorizontalEdgeFadeMask(
                  stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                  child: chipsRow,
                ),
              ),
              if (widget.canAddVariant) ...<Widget>[
                const SizedBox(width: LayoutConstants.space2),
                _buildAddRenderButton(),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
