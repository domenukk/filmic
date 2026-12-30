import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../../services/haptic_service.dart';
import '../film_lab/film_recipe_shelves.dart' show isUserSavedFilmicRecipe;

/// Horizontal film stock selector strip with auto-centering on active stock,
/// borderless engraved rangefinder scale styling, and custom `.filmic` stock support.
class QuickFilmStockStrip extends StatefulWidget {
  const QuickFilmStockStrip({
    super.key = FilmicViewfinderKeys.quickFilmStockStrip,
    required this.catalog,
    required this.activeStockId,
    required this.onSelectStock,
    this.savedFilmicRecipes = const <SavedFilmicRecipeEntry>[],
    this.activeRecipeName = '',
    this.onSelectSavedFilmicRecipe,
    this.onShareActiveRecipe,
    this.onLongPressStock,
    this.transparentSurface = false,
    this.stripHeight = LayoutConstants.filmStockStripHeight,
  });

  final List<FilmStockPreset> catalog;
  final FilmStockId activeStockId;
  final ValueChanged<FilmStockId> onSelectStock;
  final List<SavedFilmicRecipeEntry> savedFilmicRecipes;
  final String activeRecipeName;
  final ValueChanged<SavedFilmicRecipeEntry>? onSelectSavedFilmicRecipe;
  final VoidCallback? onShareActiveRecipe;
  final ValueChanged<FilmStockId>? onLongPressStock;
  final bool transparentSurface;
  final double stripHeight;

  @override
  State<QuickFilmStockStrip> createState() => _QuickFilmStockStripState();
}

class _QuickFilmStockStripState extends State<QuickFilmStockStrip> {
  static const double _transparentLabelShadowAlpha = 0.72;
  static const double _transparentLabelShadowBlur = 2.5;
  static const double _transparentLabelShadowOffsetY = 0.5;
  static const double _stableWidthSafetyPaddingPx = 2.0;

  static double? _persistedScrollOffset;
  static FilmStockId? _persistedActiveStockId;

  late final ScrollController _scrollController;
  final GlobalKey _stockViewportKey = GlobalKey();
  final Map<FilmStockId, GlobalKey> _itemKeys = <FilmStockId, GlobalKey>{
    for (final id in FilmStockId.values) id: GlobalKey(),
  };
  double _lastViewportWidth = 0.0;
  double _lastStripConstraintWidth = 0.0;
  bool _isProgrammaticScroll = false;
  int _programmaticScrollToken = 0;
  bool _isUserScrubbing = false;
  double? _scrubAnchorGlobalX;

  bool _didCenterInitialStock = false;

  @override
  void initState() {
    super.initState();
    final hasMatchingSavedScroll =
        _persistedScrollOffset != null &&
        _persistedActiveStockId == widget.activeStockId;
    _scrollController = ScrollController(
      initialScrollOffset: hasMatchingSavedScroll
          ? _persistedScrollOffset!
          : 0.0,
    )..addListener(_recordPersistedScrollOffset);
    _scheduleScrollToActive(animate: false);
  }

  void _recordPersistedScrollOffset() {
    if (_scrollController.hasClients) {
      _persistedScrollOffset = _scrollController.offset;
      _persistedActiveStockId = widget.activeStockId;
    }
  }

  @override
  void dispose() {
    _recordPersistedScrollOffset();
    _scrollController
      ..removeListener(_recordPersistedScrollOffset)
      ..dispose();
    super.dispose();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final width = MediaQuery.sizeOf(context).width;
    if (width > 0.0 && (width - _lastViewportWidth).abs() > 1.0) {
      final previousWidth = _lastViewportWidth;
      _lastViewportWidth = width;
      if (previousWidth > 0.0 && !_isUserScrubbing) {
        _scheduleScrollToActive(animate: false);
      }
    }
  }

  @override
  void didUpdateWidget(covariant QuickFilmStockStrip oldWidget) {
    super.didUpdateWidget(oldWidget);
    if ((oldWidget.activeStockId != widget.activeStockId ||
            oldWidget.activeRecipeName != widget.activeRecipeName ||
            oldWidget.catalog.length != widget.catalog.length) &&
        !_isUserScrubbing) {
      _scheduleScrollToActive(animate: _didCenterInitialStock);
    }
  }

  void _scheduleScrollToActive({bool animate = true}) {
    final token = ++_programmaticScrollToken;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted ||
          _isUserScrubbing ||
          token != _programmaticScrollToken ||
          !_scrollController.hasClients) {
        return;
      }
      final targetObj = _itemKeys[widget.activeStockId]?.currentContext
          ?.findRenderObject();
      final viewportObj = _stockViewportKey.currentContext?.findRenderObject();
      if (targetObj is! RenderBox ||
          !targetObj.hasSize ||
          viewportObj is! RenderBox ||
          !viewportObj.hasSize) {
        return;
      }
      final itemCenterDx = targetObj
          .localToGlobal(
            Offset(targetObj.size.width * 0.5, 0.0),
            ancestor: viewportObj,
          )
          .dx;
      final viewportCenterDx = viewportObj.size.width * 0.5;
      final position = _scrollController.position;
      final targetOffset =
          (_scrollController.offset + (itemCenterDx - viewportCenterDx)).clamp(
            position.minScrollExtent,
            position.maxScrollExtent,
          );
      _didCenterInitialStock = true;
      if ((targetOffset - _scrollController.offset).abs() <= 0.5) {
        return;
      }
      _isProgrammaticScroll = true;
      if (!animate) {
        _scrollController.jumpTo(targetOffset);
        if (token == _programmaticScrollToken) {
          _isProgrammaticScroll = false;
        }
        return;
      }
      unawaited(
        _scrollController
            .animateTo(
              targetOffset,
              duration: const Duration(
                milliseconds: LayoutConstants.quickStockStripSnapDurationMs,
              ),
              curve: Curves.easeOutCubic,
            )
            .whenComplete(() {
              if (token == _programmaticScrollToken) {
                _isProgrammaticScroll = false;
              }
            }),
      );
    });
  }

  double? _measurePillCenterGlobalX(FilmStockId id) {
    final pillObj = _itemKeys[id]?.currentContext?.findRenderObject();
    if (pillObj is RenderBox && pillObj.hasSize) {
      return pillObj.localToGlobal(Offset(pillObj.size.width * 0.5, 0.0)).dx;
    }
    return null;
  }

  /// Centre of the scrolling stock viewport, where scrubbing selects and the
  /// active stock rests.
  double? _stripCenterGlobalX() {
    final stripObj = _stockViewportKey.currentContext?.findRenderObject();
    if (stripObj is RenderBox && stripObj.hasSize) {
      return stripObj.localToGlobal(Offset(stripObj.size.width * 0.5, 0.0)).dx;
    }
    return null;
  }

  double? _resolveVisibleScrubAnchorX() =>
      _stripCenterGlobalX() ?? _measurePillCenterGlobalX(widget.activeStockId);

  bool _handleScrollNotification(ScrollNotification notification) {
    if (notification.metrics.axis != Axis.horizontal ||
        widget.catalog.isEmpty) {
      return false;
    }
    if (notification is ScrollStartNotification) {
      if (notification.dragDetails != null) {
        _programmaticScrollToken += 1;
        _isProgrammaticScroll = false;
        _isUserScrubbing = true;
        _scrubAnchorGlobalX = _resolveVisibleScrubAnchorX();
      }
      return false;
    }
    if (notification is ScrollUpdateNotification) {
      if (notification.dragDetails != null && !_isUserScrubbing) {
        _programmaticScrollToken += 1;
        _isProgrammaticScroll = false;
        _isUserScrubbing = true;
        _scrubAnchorGlobalX = _resolveVisibleScrubAnchorX();
      }
      if (_isUserScrubbing && !_isProgrammaticScroll) {
        _selectStockClosestToAnchor();
      }
      return false;
    }
    if (notification is ScrollEndNotification) {
      if (_isUserScrubbing) {
        _isUserScrubbing = false;
        _scrubAnchorGlobalX = null;
        _scheduleScrollToActive();
      }
    }
    return false;
  }

  void _selectStockClosestToAnchor() {
    final anchorX = _scrubAnchorGlobalX ?? _stripCenterGlobalX();
    FilmStockPreset? bestCandidate;
    var bestDistance = double.infinity;
    if (anchorX != null) {
      for (final preset in widget.catalog) {
        final centerX = _measurePillCenterGlobalX(preset.id);
        if (centerX != null) {
          final dist = (centerX - anchorX).abs();
          if (dist < bestDistance) {
            bestDistance = dist;
            bestCandidate = preset;
          }
        }
      }
    }
    if (bestCandidate == null && _scrollController.hasClients) {
      final idx =
          (_scrollController.offset / LayoutConstants.quickStockStripItemExtent)
              .round()
              .clamp(0, widget.catalog.length - 1);
      bestCandidate = widget.catalog[idx];
    }
    if (bestCandidate != null && bestCandidate.id != widget.activeStockId) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
      widget.onSelectStock(bestCandidate.id);
    }
  }

  double _wheelAccumulatedPx = 0.0;

  void _stepStockFromWheelDelta(double d) {
    _wheelAccumulatedPx += d;
    if (_wheelAccumulatedPx.abs() <
        LayoutConstants.stockWheelStepDeltaThreshold) {
      return;
    }
    final step = _wheelAccumulatedPx > 0.0 ? 1 : -1;
    _wheelAccumulatedPx = 0.0;
    final currentIdx = widget.catalog.indexWhere(
      (p) => p.id == widget.activeStockId,
    );
    final base = currentIdx < 0 ? 0 : currentIdx;
    final nextIdx =
        (base + step + widget.catalog.length) % widget.catalog.length;
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    widget.onSelectStock(widget.catalog[nextIdx].id);
    _scheduleScrollToActive();
  }

  void _handleWheelSignal(PointerSignalEvent event) {
    if (event is! PointerScrollEvent || widget.catalog.isEmpty) {
      return;
    }
    final useHorizontal =
        event.scrollDelta.dx.abs() >= event.scrollDelta.dy.abs() &&
        event.scrollDelta.dx != 0.0;
    final rawDelta = useHorizontal
        ? event.scrollDelta.dx
        : event.scrollDelta.dy;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      if (!mounted ||
          resolved is! PointerScrollEvent ||
          widget.catalog.isEmpty) {
        return;
      }
      final resolvedDelta =
          resolved.scrollDelta.dx.abs() >= resolved.scrollDelta.dy.abs() &&
              resolved.scrollDelta.dx != 0.0
          ? resolved.scrollDelta.dx
          : resolved.scrollDelta.dy;
      if (resolvedDelta != 0.0) {
        _stepStockFromWheelDelta(resolvedDelta);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final customSavedRecipes = <SavedFilmicRecipeEntry>[
      for (final entry in widget.savedFilmicRecipes)
        if (isUserSavedFilmicRecipe(entry, widget.catalog)) entry,
    ];
    return ColoredBox(
      key: _stockViewportKey,
      color: widget.transparentSurface
          ? Colors.transparent
          : FilmicColors.obsidianChassis,
      child: SizedBox(
        height: widget.stripHeight,
        child: _buildStockScroller(customSavedRecipes),
      ),
    );
  }

  bool get _isCompactStrip =>
      widget.stripHeight < LayoutConstants.compactFilmStripThresholdHeight;

  double get _innerStripHeight => math.max(0.0, widget.stripHeight);

  Widget _buildStockScroller(List<SavedFilmicRecipeEntry> customSavedRecipes) {
    return HorizontalEdgeFadeMask(
      stops: LayoutConstants.quickStockStripEdgeFadeStops,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final stripWidth = constraints.maxWidth;
          if (stripWidth > 0.0 &&
              (stripWidth - _lastStripConstraintWidth).abs() > 1.0) {
            _lastStripConstraintWidth = stripWidth;
            if (!_isUserScrubbing) {
              _scheduleScrollToActive(animate: false);
            }
          }
          // Scrubbing selects the stock nearest the strip centre, so every stock —
          // including the first and last — must be able to reach the centre. Pad
          // each end by half the viewport minus half a typical stock label.
          final centerInset = math.max(
            LayoutConstants.space16,
            stripWidth * 0.5 - LayoutConstants.quickStockStripItemExtent * 0.5,
          );
          return NotificationListener<ScrollNotification>(
            onNotification: _handleScrollNotification,
            child: SingleChildScrollView(
              controller: _scrollController,
              scrollDirection: Axis.horizontal,
              physics: const BouncingScrollPhysics(
                parent: AlwaysScrollableScrollPhysics(),
              ),
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerSignal: _handleWheelSignal,
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    minWidth: stripWidth,
                    minHeight: _innerStripHeight,
                  ),
                  child: Padding(
                    padding: EdgeInsets.symmetric(horizontal: centerInset),
                    child: () {
                      final hasActiveCustomRecipe = customSavedRecipes.any(
                        (entry) => entry.recipe.name == widget.activeRecipeName,
                      );
                      return Row(
                        children: <Widget>[
                          for (final preset in widget.catalog)
                            _buildStockPill(
                              context,
                              preset,
                              hasActiveCustomRecipe: hasActiveCustomRecipe,
                            ),
                          if (customSavedRecipes.isNotEmpty) ...<Widget>[
                            Container(
                              width: LayoutConstants.savedRecipeDividerWidth,
                              height: LayoutConstants.savedRecipeDividerHeight,
                              margin: const EdgeInsets.symmetric(
                                horizontal: LayoutConstants.space6,
                              ),
                              color: FilmicColors.hairlineDivider,
                            ),
                            for (final entry in customSavedRecipes)
                              _buildSavedRecipePill(context, entry),
                          ],
                        ],
                      );
                    }(),
                  ),
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  List<Shadow>? get _labelShadows => widget.transparentSurface
      ? <Shadow>[
          Shadow(
            color: FilmicColors.obsidianChassis.withValues(
              alpha: _transparentLabelShadowAlpha,
            ),
            blurRadius: _transparentLabelShadowBlur,
            offset: const Offset(0.0, _transparentLabelShadowOffsetY),
          ),
        ]
      : null;

  Color _labelColor({required bool isActive}) => isActive
      ? FilmicColors.silverHalidePrimary
      : FilmicColors.seleniumSecondary;

  double _measureLabelWeightWidth(
    BuildContext context,
    TextStyle baseStyle,
    String text,
    FontWeight fontWeight,
  ) {
    final painter = TextPainter(
      text: TextSpan(
        text: text,
        style: baseStyle.copyWith(fontWeight: fontWeight),
      ),
      strutStyle: StrutStyle.fromTextStyle(baseStyle, forceStrutHeight: true),
      maxLines: 1,
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    )..layout();
    final measured = painter.width;
    painter.dispose();
    return measured;
  }

  double _measureStableLabelWidth(
    BuildContext context,
    TextStyle baseStyle,
    String text,
  ) {
    final regularWidth = _measureLabelWeightWidth(
      context,
      baseStyle,
      text,
      FontWeight.w400,
    );
    final boldWidth = _measureLabelWeightWidth(
      context,
      baseStyle,
      text,
      FontWeight.w700,
    );
    return math.max(regularWidth, boldWidth).ceilToDouble() +
        _stableWidthSafetyPaddingPx;
  }

  Widget _buildStableWidthPillText(
    BuildContext context,
    String text, {
    required bool isActive,
  }) {
    final baseStyle = DefaultTextStyle.of(
      context,
    ).style.merge(FilmicTheme.captionMonoStyle);
    return SizedBox(
      width: _measureStableLabelWidth(context, baseStyle, text),
      child: Center(
        child: Text(
          text,
          maxLines: 1,
          softWrap: false,
          overflow: TextOverflow.visible,
          strutStyle: StrutStyle.fromTextStyle(
            baseStyle,
            forceStrutHeight: true,
          ),
          style: baseStyle.copyWith(
            color: _labelColor(isActive: isActive),
            fontWeight: isActive ? FontWeight.w700 : FontWeight.w400,
            shadows: _labelShadows,
          ),
        ),
      ),
    );
  }

  Widget _buildStockPill(
    BuildContext context,
    FilmStockPreset preset, {
    required bool hasActiveCustomRecipe,
  }) {
    final isActive =
        !hasActiveCustomRecipe && preset.id == widget.activeStockId;
    return _buildStripStockItem(
      itemKey: _itemKeys[preset.id],
      inkKey: FilmicViewfinderKeys.quickStock(preset.slug),
      isActive: isActive,
      onTap: () => widget.onSelectStock(preset.id),
      onLongPress: widget.onLongPressStock == null
          ? null
          : () {
              widget.onSelectStock(preset.id);
              widget.onLongPressStock!(preset.id);
            },
      labelChild: _buildStableWidthPillText(
        context,
        preset.name,
        isActive: isActive,
      ),
    );
  }

  Widget _buildSavedRecipePill(
    BuildContext context,
    SavedFilmicRecipeEntry entry,
  ) {
    final isActive = entry.recipe.name == widget.activeRecipeName;
    final activeIconColor = _labelColor(isActive: isActive);
    return _buildStripStockItem(
      inkKey: FilmicViewfinderKeys.quickSavedFilmic(entry.fileName),
      isActive: isActive,
      onTap: () => widget.onSelectSavedFilmicRecipe?.call(entry),
      labelChild: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          FilmicBrandMarkVectorIcon(
            size: LayoutConstants.telemetryHeaderPillIconSize,
            isActive: isActive,
            color: activeIconColor,
            accentColor: activeIconColor,
          ),
          const SizedBox(width: LayoutConstants.space4),
          _buildStableWidthPillText(
            context,
            entry.recipe.name,
            isActive: isActive,
          ),
        ],
      ),
    );
  }

  Widget _buildStripStockItem({
    Key? itemKey,
    required Key inkKey,
    required bool isActive,
    required VoidCallback onTap,
    VoidCallback? onLongPress,
    required Widget labelChild,
  }) {
    return Padding(
      key: itemKey,
      padding: const EdgeInsets.only(right: LayoutConstants.space6),
      child: RepaintBoundary(
        child: InkWell(
          key: inkKey,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          onTap: onTap,
          onLongPress: onLongPress,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: math.min(
                LayoutConstants.minTouchTargetSize,
                _innerStripHeight,
              ),
            ),
            child: Center(
              child: Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: _isCompactStrip
                      ? LayoutConstants.space2
                      : LayoutConstants.space4,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: <Widget>[
                    labelChild,
                    const SizedBox(height: LayoutConstants.space2),
                    FilmicBrassTally(isActive: isActive),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Black & White contrast glass filter selector strip (`S9`).
class MonoContrastFilterStrip extends StatelessWidget {
  const MonoContrastFilterStrip({
    super.key,
    required this.activeFilter,
    required this.onSelectFilter,
  });

  final MonoContrastGlassFilter activeFilter;
  final ValueChanged<MonoContrastGlassFilter> onSelectFilter;

  @override
  Widget build(BuildContext context) {
    return _OpticalFilterChipStrip(
      stripKey: FilmicViewfinderKeys.monoContrastFilterStrip,
      children: <Widget>[
        for (final filter in MonoContrastGlassFilter.values)
          _OpticalFilterChip(
            chipKey: FilmicViewfinderKeys.monoFilterChip(filter.name),
            label: filter.label,
            isActive: filter == activeFilter,
            isOffOption: filter == MonoContrastGlassFilter.none,
            dotColor: filter == MonoContrastGlassFilter.none
                ? null
                : filter.glassColor,
            onTap: () => onSelectFilter(filter),
          ),
      ],
    );
  }
}

/// Infrared / Aerochrome false-color optical glass filter strip.
class InfraredFilterGlassStrip extends StatelessWidget {
  const InfraredFilterGlassStrip({
    super.key,
    required this.activeMode,
    required this.onSelectMode,
  });

  final InfraredMode activeMode;
  final ValueChanged<InfraredMode> onSelectMode;

  @override
  Widget build(BuildContext context) {
    return _OpticalFilterChipStrip(
      stripKey: FilmicViewfinderKeys.infraredFilterGlassStrip,
      children: <Widget>[
        for (final mode in InfraredMode.values)
          _OpticalFilterChip(
            chipKey: FilmicViewfinderKeys.irModeChip(mode.name),
            label: mode.shortLabel,
            isActive: mode == activeMode,
            dotColor: mode == InfraredMode.none ? null : mode.accentColor,
            onTap: () => onSelectMode(mode),
          ),
      ],
    );
  }
}

class _OpticalFilterChipStrip extends StatefulWidget {
  const _OpticalFilterChipStrip({
    required this.stripKey,
    required this.children,
  });

  final Key stripKey;
  final List<Widget> children;

  @override
  State<_OpticalFilterChipStrip> createState() =>
      _OpticalFilterChipStripState();
}

class _OpticalFilterChipStripState extends State<_OpticalFilterChipStrip> {
  static const int _leftFadeStopIndex = 1;
  static const int _rightFadeStopIndex = 2;

  final ScrollController _scrollController = ScrollController();
  double _lastMaxScrollExtent = 0.0;

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  bool _handleScrollMetrics(ScrollMetricsNotification notification) {
    if (notification.metrics.axis != Axis.horizontal) {
      return false;
    }
    final nextMax = notification.metrics.maxScrollExtent;
    if ((nextMax - _lastMaxScrollExtent).abs() >
        LayoutConstants.floatComparisonEpsilon) {
      setState(() {
        _lastMaxScrollExtent = nextMax;
      });
    }
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final scrollChild = Center(
      child: Container(
        decoration: BoxDecoration(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: LayoutConstants.frostedOverlayRailAlpha,
          ),
          borderRadius: BorderRadius.circular(
            LayoutConstants.sleekHudFrameRadius,
          ),
        ),
        child: SingleChildScrollView(
          controller: _scrollController,
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space4,
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: widget.children),
        ),
      ),
    );
    return SizedBox(
      key: widget.stripKey,
      height: LayoutConstants.topAssistRowHeight,
      child: NotificationListener<ScrollMetricsNotification>(
        onNotification: _handleScrollMetrics,
        child: ListenableBuilder(
          listenable: _scrollController,
          child: scrollChild,
          builder: (context, child) {
            final hasClients =
                _scrollController.hasClients &&
                _scrollController.position.hasContentDimensions;
            final maxExtent = hasClients
                ? _scrollController.position.maxScrollExtent
                : _lastMaxScrollExtent;
            final offset = hasClients ? _scrollController.offset : 0.0;
            final fadeLeft =
                maxExtent > LayoutConstants.floatComparisonEpsilon &&
                offset > LayoutConstants.floatComparisonEpsilon;
            final fadeRight =
                (maxExtent - offset) > LayoutConstants.floatComparisonEpsilon;
            return HorizontalEdgeFadeMask(
              stops: <double>[
                0.0,
                fadeLeft
                    ? LayoutConstants
                          .quickStockStripEdgeFadeStops[_leftFadeStopIndex]
                    : 0.0,
                fadeRight
                    ? LayoutConstants
                          .quickStockStripEdgeFadeStops[_rightFadeStopIndex]
                    : 1.0,
                1.0,
              ],
              child: child!,
            );
          },
        ),
      ),
    );
  }
}

class _OpticalFilterChip extends StatelessWidget {
  const _OpticalFilterChip({
    required this.chipKey,
    required this.label,
    required this.isActive,
    required this.onTap,
    this.isOffOption = false,
    this.dotColor,
  });

  final Key chipKey;
  final String label;
  final bool isActive;
  final bool isOffOption;
  final Color? dotColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final showColoredDot = isActive && dotColor != null;
    return InkWell(
      key: chipKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Center(
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
              vertical: LayoutConstants.space4,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    if (showColoredDot) ...<Widget>[
                      Container(
                        width: LayoutConstants.space6,
                        height: LayoutConstants.space6,
                        decoration: BoxDecoration(
                          color: dotColor,
                          shape: BoxShape.circle,
                        ),
                      ),
                      const SizedBox(width: LayoutConstants.space4),
                    ],
                    Text(
                      label,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: isActive
                            ? FilmicColors.silverHalidePrimary
                            : FilmicColors.seleniumSecondary,
                        fontWeight: isActive
                            ? FontWeight.w700
                            : FontWeight.w500,
                      ),
                    ),
                  ],
                ),
                FilmicBrassTally(isActive: isActive && !isOffOption),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
