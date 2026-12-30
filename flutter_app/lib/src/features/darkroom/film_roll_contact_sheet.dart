import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import 'damaged_roll_tile.dart';
import 'film_roll_contact_sheet_widgets.dart';

export 'film_roll_contact_sheet_widgets.dart';

/// S10 Darkroom contact sheet with 35mm sprocketed film strip, DX edge-print
/// frame numbers (`1A`, `2A`, ...), auto-centering scroll synchronization,
/// tactile start/end roll border hints, and horizontal or vertical rail layout.
class FilmRollContactSheet extends StatefulWidget {
  const FilmRollContactSheet({
    super.key,
    required this.studioState,
    required this.controller,
    this.selectedCompositeIds,
    this.onToggleCompositeSelection,
    this.scrollDirection = Axis.horizontal,
    this.explicitExtent,
    this.explicitCrossAxisExtent,
    this.transparentSurface = false,
  });

  static const Key leftBorderHintKey =
      FilmicDarkroomKeys.contactSheetLeftBorderHint;
  static const Key importButtonKey =
      FilmicDarkroomKeys.contactSheetImportButton;
  static const Key rightBorderHintKey =
      FilmicDarkroomKeys.contactSheetRightBorderHint;
  static const double _pinnedImportVerticalExtent = 40.0;

  /// Computes the tight intrinsic vertical height for [totalCount] contact-sheet
  /// tiles so short rolls (e.g. 1–3 photos) float as a compact glass capsule
  /// instead of stretching an empty full-height rail.
  static double computeIntrinsicVerticalExtent(int totalCount) {
    if (totalCount <= 0) {
      return LayoutConstants.darkroomContactRailMinHeight;
    }
    const cardHeight =
        LayoutConstants.contactSheetHeight - 2 * LayoutConstants.space6;
    const verticalPadding = 2 * LayoutConstants.space8;
    return _pinnedImportVerticalExtent +
        LayoutConstants.fineHairlineThickness +
        verticalPadding +
        totalCount * cardHeight +
        (totalCount - 1) * LayoutConstants.space6;
  }

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final Set<String>? selectedCompositeIds;
  final ValueChanged<String>? onToggleCompositeSelection;
  final Axis scrollDirection;
  final double? explicitExtent;
  final double? explicitCrossAxisExtent;
  final bool transparentSurface;

  @override
  State<FilmRollContactSheet> createState() => _FilmRollContactSheetState();
}

typedef _ContactStripEdgeState = ({
  bool atStartBorder,
  bool atEndBorder,
  double leftOverscrollGlow,
  double rightOverscrollGlow,
});

class _FilmRollContactSheetState extends State<FilmRollContactSheet> {
  static const double _cardWidth = ContactSheetRollCard.cardWidth;
  static const double _verticalCardHeight =
      LayoutConstants.contactSheetHeight - 2 * LayoutConstants.space6;
  static const double _horizontalCardPitch =
      _cardWidth + LayoutConstants.space8;
  static const double _verticalCardPitch =
      _verticalCardHeight + LayoutConstants.space6;
  static const Duration _autoScrollDuration = Duration(milliseconds: 240);
  static const double _scrollBoundaryTolerancePx = 2.0;
  static const double _overscrollExtentRangePx = 48.0;
  static const double _overscrollNotificationScalePx = 42.0;
  static const double _overscrollHapticArmThreshold = 0.35;
  static const double _overscrollHapticResetThreshold = 0.1;
  static const double _overscrollGlowEpsilon = 0.03;
  static const double _minActiveOverscrollGlow = 0.25;
  static const double _minVisibleRailIntensity = 0.01;
  static const double _baseRailWidth = 3.0;
  static const double _maxOverscrollRailWidthGain = 5.0;
  static const double _railMaxAlpha = 0.85;
  static const double _railBorderRadius = 3.0;

  late final ScrollController _scrollController;
  final ValueNotifier<_ContactStripEdgeState> _edgeStateNotifier =
      ValueNotifier<_ContactStripEdgeState>((
        atStartBorder: true,
        atEndBorder: true,
        leftOverscrollGlow: 0.0,
        rightOverscrollGlow: 0.0,
      ));
  String? _lastSelectedId;
  bool _overscrollHapticArmed = true;

  bool get _isVertical => widget.scrollDirection == Axis.vertical;

  @override
  void initState() {
    super.initState();
    _scrollController = ScrollController()..addListener(_onScrollChanged);
    _lastSelectedId = widget.studioState.selectedRollItem?.id;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _syncBorderFlags();
        _scrollToSelectedItem(animate: false);
      }
    });
  }

  @override
  void didUpdateWidget(covariant FilmRollContactSheet oldWidget) {
    super.didUpdateWidget(oldWidget);
    final nextSelectedId = widget.studioState.selectedRollItem?.id;
    if (nextSelectedId != _lastSelectedId ||
        oldWidget.scrollDirection != widget.scrollDirection) {
      _lastSelectedId = nextSelectedId;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _scrollToSelectedItem(
            animate: oldWidget.scrollDirection == widget.scrollDirection,
          );
        }
      });
    }
  }

  @override
  void dispose() {
    _scrollController
      ..removeListener(_onScrollChanged)
      ..dispose();
    _edgeStateNotifier.dispose();
    super.dispose();
  }

  void _onScrollChanged() {
    _syncBorderFlags();
  }

  void _syncBorderFlags() {
    if (!_scrollController.hasClients) {
      return;
    }
    final pos = _scrollController.position;
    if (!pos.hasContentDimensions) {
      return;
    }
    final nextAtStart =
        pos.pixels <= pos.minScrollExtent + _scrollBoundaryTolerancePx;
    final nextAtEnd =
        pos.pixels >= pos.maxScrollExtent - _scrollBoundaryTolerancePx;
    final leftOver = pos.pixels < pos.minScrollExtent
        ? ((pos.minScrollExtent - pos.pixels) / _overscrollExtentRangePx).clamp(
            0.0,
            1.0,
          )
        : 0.0;
    final rightOver = pos.pixels > pos.maxScrollExtent
        ? ((pos.pixels - pos.maxScrollExtent) / _overscrollExtentRangePx).clamp(
            0.0,
            1.0,
          )
        : 0.0;

    final maxOver = math.max(leftOver, rightOver);
    if (maxOver >= _overscrollHapticArmThreshold && _overscrollHapticArmed) {
      _overscrollHapticArmed = false;
      unawaited(FilmicHapticService.instance.triggerDetent());
    } else if (maxOver < _overscrollHapticResetThreshold) {
      _overscrollHapticArmed = true;
    }

    final prev = _edgeStateNotifier.value;
    if (nextAtStart != prev.atStartBorder ||
        nextAtEnd != prev.atEndBorder ||
        (leftOver - prev.leftOverscrollGlow).abs() > _overscrollGlowEpsilon ||
        (rightOver - prev.rightOverscrollGlow).abs() > _overscrollGlowEpsilon) {
      _edgeStateNotifier.value = (
        atStartBorder: nextAtStart,
        atEndBorder: nextAtEnd,
        leftOverscrollGlow: leftOver,
        rightOverscrollGlow: rightOver,
      );
    }
  }

  void _scrollToSelectedItem({required bool animate}) {
    if (!_scrollController.hasClients) {
      return;
    }
    final pos = _scrollController.position;
    if (!pos.hasContentDimensions || pos.maxScrollExtent <= 0.0) {
      return;
    }
    final selectedId = _lastSelectedId;
    if (selectedId == null) {
      return;
    }
    final rollItems = widget.studioState.unifiedRollItems;
    final index = rollItems.indexWhere(
      (item) =>
          item.id == selectedId ||
          (item is PhotoRollItem && item.stackId == selectedId) ||
          (item is VideoRollItem && item.effectiveStackId == selectedId),
    );
    if (index < 0) {
      return;
    }
    final pitch = _isVertical ? _verticalCardPitch : _horizontalCardPitch;
    final cardSpan = _isVertical ? _verticalCardHeight : _cardWidth;
    final leadPad = _isVertical
        ? LayoutConstants.space8
        : LayoutConstants.space16;
    final itemCenter = leadPad + index * pitch + cardSpan * 0.5;
    final targetOffset = (itemCenter - pos.viewportDimension * 0.5).clamp(
      pos.minScrollExtent,
      pos.maxScrollExtent,
    );
    if ((targetOffset - pos.pixels).abs() < _scrollBoundaryTolerancePx) {
      return;
    }
    if (animate) {
      unawaited(
        _scrollController.animateTo(
          targetOffset,
          duration: _autoScrollDuration,
          curve: Curves.easeOutCubic,
        ),
      );
    } else {
      _scrollController.jumpTo(targetOffset);
    }
  }

  void _applyOverscrollDelta({
    required bool isStart,
    required double overscrollMagnitude,
  }) {
    final prev = _edgeStateNotifier.value;
    final currentGlow = isStart
        ? prev.leftOverscrollGlow
        : prev.rightOverscrollGlow;
    final next =
        (currentGlow + overscrollMagnitude / _overscrollNotificationScalePx)
            .clamp(_minActiveOverscrollGlow, 1.0);
    if (_overscrollHapticArmed && next >= _overscrollHapticArmThreshold) {
      _overscrollHapticArmed = false;
      unawaited(FilmicHapticService.instance.triggerDetent());
    }
    _edgeStateNotifier.value = (
      atStartBorder: prev.atStartBorder,
      atEndBorder: prev.atEndBorder,
      leftOverscrollGlow: isStart ? next : prev.leftOverscrollGlow,
      rightOverscrollGlow: isStart ? prev.rightOverscrollGlow : next,
    );
  }

  bool _handleScrollNotification(ScrollNotification notification) {
    if (notification is OverscrollNotification) {
      if (notification.overscroll < 0) {
        _applyOverscrollDelta(
          isStart: true,
          overscrollMagnitude: -notification.overscroll,
        );
      } else if (notification.overscroll > 0) {
        _applyOverscrollDelta(
          isStart: false,
          overscrollMagnitude: notification.overscroll,
        );
      }
    } else if (notification is ScrollEndNotification) {
      _overscrollHapticArmed = true;
      final prev = _edgeStateNotifier.value;
      if (prev.leftOverscrollGlow > 0.0 || prev.rightOverscrollGlow > 0.0) {
        _edgeStateNotifier.value = (
          atStartBorder: prev.atStartBorder,
          atEndBorder: prev.atEndBorder,
          leftOverscrollGlow: 0.0,
          rightOverscrollGlow: 0.0,
        );
      }
    }
    return false;
  }

  Widget _buildEdgeBorderRailContent({
    required Key railKey,
    required bool isStart,
    required bool isAtBorder,
    required double overscrollGlow,
  }) {
    final intensity = overscrollGlow.clamp(0.0, 1.0);
    if (intensity <= _minVisibleRailIntensity) {
      return isAtBorder
          ? SizedBox.shrink(key: railKey)
          : const SizedBox.shrink();
    }
    final thickness =
        _baseRailWidth + _maxOverscrollRailWidthGain * overscrollGlow;
    if (_isVertical) {
      return IgnorePointer(
        child: Container(
          key: railKey,
          height: thickness,
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: isStart ? Alignment.topCenter : Alignment.bottomCenter,
              end: isStart ? Alignment.bottomCenter : Alignment.topCenter,
              colors: <Color>[
                FilmicColors.brassDialAccent.withValues(
                  alpha: _railMaxAlpha * intensity,
                ),
                FilmicColors.brassDialAccent.withValues(alpha: 0.0),
              ],
            ),
            borderRadius: BorderRadius.vertical(
              top: isStart
                  ? Radius.zero
                  : const Radius.circular(_railBorderRadius),
              bottom: isStart
                  ? const Radius.circular(_railBorderRadius)
                  : Radius.zero,
            ),
          ),
        ),
      );
    }
    return IgnorePointer(
      child: Container(
        key: railKey,
        width: thickness,
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: isStart ? Alignment.centerLeft : Alignment.centerRight,
            end: isStart ? Alignment.centerRight : Alignment.centerLeft,
            colors: <Color>[
              FilmicColors.brassDialAccent.withValues(
                alpha: _railMaxAlpha * intensity,
              ),
              FilmicColors.brassDialAccent.withValues(alpha: 0.0),
            ],
          ),
          borderRadius: BorderRadius.horizontal(
            left: isStart
                ? Radius.zero
                : const Radius.circular(_railBorderRadius),
            right: isStart
                ? const Radius.circular(_railBorderRadius)
                : Radius.zero,
          ),
        ),
      ),
    );
  }

  Widget _buildEdgeBorderRail({required Key railKey, required bool isStart}) {
    final listenable = ValueListenableBuilder<_ContactStripEdgeState>(
      valueListenable: _edgeStateNotifier,
      builder: (context, edge, _) => _buildEdgeBorderRailContent(
        railKey: railKey,
        isStart: isStart,
        isAtBorder: isStart ? edge.atStartBorder : edge.atEndBorder,
        overscrollGlow: isStart
            ? edge.leftOverscrollGlow
            : edge.rightOverscrollGlow,
      ),
    );
    if (_isVertical) {
      return Positioned(
        top: isStart ? 0.0 : null,
        bottom: isStart ? null : 0.0,
        left: LayoutConstants.space6,
        right: LayoutConstants.space6,
        child: listenable,
      );
    }
    return Positioned(
      left: isStart ? 0.0 : null,
      right: isStart ? null : 0.0,
      top: LayoutConstants.space6,
      bottom: LayoutConstants.space6,
      child: listenable,
    );
  }

  Widget _buildPhotoItem({
    required PhotoRollItem stackItem,
    required FilmRollSession session,
  }) {
    final item = stackItem.photo;
    if (!item.hasLoadedPreview && !item.isDeveloping) {
      unawaited(
        widget.controller.ensureCapturePreviewLoaded(
          item.id,
          hydrateScopes: false,
        ),
      );
    }
    final studioState = widget.studioState;
    final compositeToggle = widget.onToggleCompositeSelection;
    final selectedItem = studioState.selectedRollItem;
    return ContactSheetRollCard(
      cardKey: FilmicDarkroomKeys.contactSheetItem(stackItem.id),
      frameId: stackItem.id,
      caption: item.dxFrameLabel,
      isSelected:
          selectedItem is PhotoRollItem &&
          selectedItem.stackId == stackItem.stackId,
      isCompositeSelected:
          widget.selectedCompositeIds?.contains(item.id) ?? false,
      onTap: compositeToggle != null
          ? (item.isDeveloping ? null : () => compositeToggle(item.id))
          : () => widget.controller.selectRollItemById(stackItem.id),
      session: session,
      previewBytes: item.summary.previewBmpBytes,
      isDeveloping: item.isDeveloping,
      stackRenderCount: stackItem.renderCount,
      isRawOnly: stackItem.isRawOnly,
    );
  }

  static const int _uhdLongEdgePx = 3840;
  static const int _uhdShortEdgePx = 2160;
  static const int _qhdShortEdgePx = 1440;
  static const int _fhdShortEdgePx = 1080;
  static const int _hdShortEdgePx = 720;
  static const String _uhd4kLabel = '4K';
  static const String _progressiveScanSuffix = 'p';

  static String _formatCompactVideoCardCaption(VideoRollItem clip) {
    final shortEdge = math.min(clip.width, clip.height);
    final longEdge = math.max(clip.width, clip.height);
    if (shortEdge <= 0) {
      return clip.durationLabel;
    }
    final String tier;
    if (longEdge >= _uhdLongEdgePx || shortEdge >= _uhdShortEdgePx) {
      tier = _uhd4kLabel;
    } else if (shortEdge >= _qhdShortEdgePx) {
      tier = '$_qhdShortEdgePx$_progressiveScanSuffix';
    } else if (shortEdge >= _fhdShortEdgePx) {
      tier = '$_fhdShortEdgePx$_progressiveScanSuffix';
    } else if (shortEdge >= _hdShortEdgePx) {
      tier = '$_hdShortEdgePx$_progressiveScanSuffix';
    } else {
      tier = '$shortEdge$_progressiveScanSuffix';
    }
    return '${clip.durationLabel}${StringConstants.readoutSeparator}$tier';
  }

  Widget _buildVideoItem({
    required VideoRollItem clip,
    required FilmRollSession session,
  }) {
    final studioState = widget.studioState;
    final selectedVideo = studioState.selectedVideoClip;
    return ContactSheetRollCard(
      cardKey: FilmicDarkroomKeys.contactSheetVideo(clip.id),
      frameId: clip.id,
      caption: _formatCompactVideoCardCaption(clip),
      isSelected:
          selectedVideo != null &&
          selectedVideo.effectiveStackId == clip.effectiveStackId,
      isCompositeSelected: false,
      isVideoClip: true,
      onTap: widget.onToggleCompositeSelection == null
          ? () => widget.controller.selectRollItemById(clip.effectiveStackId)
          : null,
      session: session,
      previewBytes: clip.posterBmpBytes,
      isDeveloping: clip.isDeveloping,
      stackRenderCount: clip.renderCount,
    );
  }

  Widget _buildStripItem({
    required int index,
    required FilmicStudioState studioState,
    required FilmRollSession session,
    required List<RollItem> rollItems,
  }) {
    if (index >= rollItems.length) {
      final damaged = studioState.damagedRollEntries[index - rollItems.length];
      return RepaintBoundary(
        child: DamagedRollTile(
          key: FilmicDarkroomKeys.damagedRollItem(damaged.id),
          entry: damaged,
        ),
      );
    }
    return RepaintBoundary(
      child: switch (rollItems[index]) {
        final PhotoRollItem stackItem => _buildPhotoItem(
          stackItem: stackItem,
          session: session,
        ),
        final VideoRollItem clip => _buildVideoItem(
          clip: clip,
          session: session,
        ),
      },
    );
  }

  Widget _buildStripListView({
    required FilmicStudioState studioState,
    required FilmRollSession session,
    required List<RollItem> rollItems,
    required int totalCount,
  }) {
    final prefetchExtent =
        (_isVertical ? _verticalCardPitch : _horizontalCardPitch) *
        LayoutConstants.contactSheetPrefetchCardCount;
    final listView = RepaintBoundary(
      child: NotificationListener<ScrollNotification>(
        onNotification: _handleScrollNotification,
        child: ListView.separated(
          controller: _scrollController,
          primary: false,
          cacheExtent: prefetchExtent,
          physics: const BouncingScrollPhysics(
            parent: AlwaysScrollableScrollPhysics(),
          ),
          scrollDirection: widget.scrollDirection,
          padding: _isVertical
              ? const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space6,
                  vertical: LayoutConstants.space8,
                )
              : const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space12,
                  vertical: LayoutConstants.space6,
                ),
          itemCount: totalCount,
          separatorBuilder: (context, index) => _isVertical
              ? const SizedBox(height: LayoutConstants.space6)
              : const SizedBox(width: LayoutConstants.space8),
          itemBuilder: (context, index) => _buildStripItem(
            index: index,
            studioState: studioState,
            session: session,
            rollItems: rollItems,
          ),
        ),
      ),
    );
    if (_isVertical) {
      return ClipRect(child: VerticalEdgeFadeMask(child: listView));
    }
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space6),
      child: Listener(
        behavior: HitTestBehavior.translucent,
        onPointerSignal: (event) {
          if (event is PointerScrollEvent &&
              event.scrollDelta.dy != 0.0 &&
              event.scrollDelta.dx == 0.0 &&
              _scrollController.hasClients) {
            GestureBinding.instance.pointerSignalResolver.register(event, (
              resolved,
            ) {
              if (!mounted ||
                  resolved is! PointerScrollEvent ||
                  !_scrollController.hasClients) {
                return;
              }
              final pos = _scrollController.position;
              final target = (pos.pixels + resolved.scrollDelta.dy).clamp(
                pos.minScrollExtent,
                pos.maxScrollExtent,
              );
              if ((target - pos.pixels).abs() >
                  LayoutConstants.fineFloatComparisonEpsilon) {
                _scrollController.jumpTo(target);
              }
            });
          }
        },
        child: ClipRect(child: HorizontalEdgeFadeMask(child: listView)),
      ),
    );
  }

  Widget _buildPinnedImportButton() {
    return Semantics(
      button: true,
      label: FilmicDarkroomStrings.darkroomImportPhotoTooltip,
      child: Tooltip(
        message: FilmicDarkroomStrings.darkroomImportPhotoTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: FilmRollContactSheet.importButtonKey,
            onTap: () =>
                unawaited(widget.controller.pickAndImportExternalPhoto()),
            child: SizedBox(
              width: _isVertical
                  ? double.infinity
                  : LayoutConstants.minTouchTargetSize,
              height: _isVertical
                  ? FilmRollContactSheet._pinnedImportVerticalExtent
                  : double.infinity,
              child: const Center(
                child: ImportPhotoVectorIcon(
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

  @override
  Widget build(BuildContext context) {
    final studioState = widget.studioState;
    final session = studioState.filmRollSession;
    final rollItems = studioState.unifiedRollItems;
    final totalCount = rollItems.length + studioState.damagedRollEntries.length;
    final showQuickImport =
        widget.onToggleCompositeSelection == null && totalCount > 0;

    final stripStack = Stack(
      fit: StackFit.expand,
      children: <Widget>[
        _buildStripListView(
          studioState: studioState,
          session: session,
          rollItems: rollItems,
          totalCount: totalCount,
        ),
        if (totalCount > 0)
          _buildEdgeBorderRail(
            railKey: FilmRollContactSheet.leftBorderHintKey,
            isStart: true,
          ),
        if (totalCount > 0)
          _buildEdgeBorderRail(
            railKey: FilmRollContactSheet.rightBorderHintKey,
            isStart: false,
          ),
      ],
    );

    return Container(
      width: _isVertical
          ? (widget.explicitExtent ??
                AppConstants.contactSheetVerticalRailWidth)
          : widget.explicitCrossAxisExtent,
      height: _isVertical
          ? widget.explicitCrossAxisExtent
          : (widget.explicitExtent ?? LayoutConstants.contactSheetHeight),
      decoration: BoxDecoration(
        color: widget.transparentSurface
            ? Colors.transparent
            : FilmicColors.vulcaniteSurface,
      ),
      child: !showQuickImport
          ? stripStack
          : (_isVertical
                ? Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      _buildPinnedImportButton(),
                      Expanded(child: stripStack),
                    ],
                  )
                : Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      _buildPinnedImportButton(),
                      Expanded(child: stripStack),
                    ],
                  )),
    );
  }
}
