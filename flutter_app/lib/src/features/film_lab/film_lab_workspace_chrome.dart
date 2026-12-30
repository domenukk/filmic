part of 'film_lab_workspace.dart';

extension _FilmLabWorkspaceChromeX on _FilmLabWorkspaceState {
  static const double _expandedDetentThreshold = 0.5;

  Future<void> _exitFilmLabFromChrome(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) async {
    await _navigateBackFromFilmLab(studioState, controller);
    if (!mounted ||
        ref.read(filmicStudioControllerProvider).activeWorkspace !=
            WorkspaceTab.filmLab) {
      clearFilmLabCanvasTool();
    }
  }

  void _onSheetVerticalDragStart(DragStartDetails _) {
    _mutateFilmLabState(() {
      _isDraggingSheet = true;
      _dragStartedExpanded = _sheetExpandFraction > _expandedDetentThreshold;
    });
  }

  void _onSheetVerticalDragUpdate(DragUpdateDetails details) {
    final dy = details.delta.dy;
    final travel = math.max(1.0, _lastExpandTravelPx);
    var nextOffset = _sheetDragOffset;
    var nextExpand = _sheetExpandFraction;
    if (dy < 0.0) {
      if (nextOffset > 0.0) {
        final recover = math.min(nextOffset, -dy);
        nextOffset -= recover;
        final remainingUp = -dy - recover;
        if (remainingUp > 0.0) {
          nextExpand = (nextExpand + remainingUp / travel).clamp(0.0, 1.0);
        }
      } else {
        nextExpand = (nextExpand + (-dy) / travel).clamp(0.0, 1.0);
      }
    } else if (dy > 0.0) {
      if (nextExpand > 0.0) {
        final deltaFrac = dy / travel;
        final consumedFrac = math.min(nextExpand, deltaFrac);
        nextExpand = (nextExpand - consumedFrac).clamp(0.0, 1.0);
        if (!_dragStartedExpanded) {
          final leftoverPx = (deltaFrac - consumedFrac) * travel;
          nextOffset = (nextOffset + leftoverPx).clamp(
            0.0,
            LayoutConstants.deckPanelDragFadeDistance,
          );
        }
      } else if (!_dragStartedExpanded) {
        nextOffset = (nextOffset + dy).clamp(
          0.0,
          LayoutConstants.deckPanelDragFadeDistance,
        );
      }
    }
    if (nextOffset != _sheetDragOffset || nextExpand != _sheetExpandFraction) {
      _mutateFilmLabState(() {
        _sheetDragOffset = nextOffset;
        _sheetExpandFraction = nextExpand;
      });
    }
  }

  void _onSheetVerticalDragEnd(
    DragEndDetails details,
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final velocity = details.primaryVelocity ?? 0.0;
    final wasExpanded = _dragStartedExpanded;
    final curExpand = _sheetExpandFraction;
    final curOffset = _sheetDragOffset;

    if (wasExpanded) {
      final shouldCollapse =
          velocity >= LayoutConstants.sheetExpandFlingVelocity ||
          curExpand <= LayoutConstants.sheetCollapseSnapFraction;
      final target = shouldCollapse ? 0.0 : 1.0;
      _mutateFilmLabState(() {
        _isDraggingSheet = false;
        _sheetDragOffset = 0.0;
        _sheetExpandFraction = target;
      });
      if (shouldCollapse) {
        unawaited(FilmicHapticService.instance.triggerDetent());
      }
      return;
    }

    final shouldExpand =
        velocity <= -LayoutConstants.sheetExpandFlingVelocity ||
        curExpand >= LayoutConstants.sheetExpandSnapFraction;
    if (shouldExpand) {
      _mutateFilmLabState(() {
        _isDraggingSheet = false;
        _sheetDragOffset = 0.0;
        _sheetExpandFraction = 1.0;
      });
      unawaited(FilmicHapticService.instance.triggerDetent());
      return;
    }

    final shouldDismiss =
        curExpand <= 0.0 &&
        (curOffset >= LayoutConstants.deckPanelDismissDistance ||
            velocity >= LayoutConstants.deckPanelDismissVelocity);
    _mutateFilmLabState(() {
      _isDraggingSheet = false;
      _sheetDragOffset = 0.0;
      _sheetExpandFraction = 0.0;
    });
    if (shouldDismiss) {
      unawaited(_exitFilmLabFromChrome(studioState, controller));
    }
  }

  void _onSheetVerticalDragCancel() {
    _mutateFilmLabState(() {
      _isDraggingSheet = false;
      _sheetDragOffset = 0.0;
      _sheetExpandFraction = _sheetExpandFraction >= _expandedDetentThreshold
          ? 1.0
          : 0.0;
    });
  }

  void _onTapSheetHandle(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    if (_sheetExpandFraction > _expandedDetentThreshold) {
      _mutateFilmLabState(() => _sheetExpandFraction = 0.0);
      unawaited(FilmicHapticService.instance.triggerDetent());
      return;
    }
    unawaited(_exitFilmLabFromChrome(studioState, controller));
  }

  Widget _wrapSheetDismissTransform({
    required GlobalKey subtreeKey,
    required Widget child,
  }) {
    final keyedChild = KeyedSubtree(key: subtreeKey, child: child);
    if (_sheetDragOffset <= 0.0) {
      return keyedChild;
    }
    final dragProgress =
        _sheetDragOffset / LayoutConstants.deckPanelDragFadeDistance;
    final dragOpacity =
        (1.0 - dragProgress * (1.0 - LayoutConstants.deckPanelDragMinOpacity))
            .clamp(LayoutConstants.deckPanelDragMinOpacity, 1.0);
    return Transform.translate(
      offset: Offset(0.0, _sheetDragOffset),
      child: Opacity(opacity: dragOpacity, child: keyedChild),
    );
  }

  String _resolveActiveSheetTitle(FilmicStudioState studioState) {
    if (_showHistoryPanel) {
      return FilmicFilmLabStrings.filmLabHistorySheetTitle;
    }
    return studioState.activeFilmLabSection.title;
  }

  Widget _buildSheetDragHandle(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final sectionTitle = _resolveActiveSheetTitle(studioState);
    return Semantics(
      container: true,
      button: true,
      label:
          '$sectionTitle${StringConstants.settingToastSeparator}'
          '${FilmicFilmLabStrings.filmLabSheetDragHandleSemantics}',
      excludeSemantics: true,
      onTap: () => _onTapSheetHandle(studioState, controller),
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeUpDown,
        child: GestureDetector(
          key: FilmicFilmLabKeys.filmLabSheetDragHandle,
          behavior: HitTestBehavior.opaque,
          onTap: () => _onTapSheetHandle(studioState, controller),
          onVerticalDragStart: _onSheetVerticalDragStart,
          onVerticalDragUpdate: _onSheetVerticalDragUpdate,
          onVerticalDragEnd: (details) =>
              _onSheetVerticalDragEnd(details, studioState, controller),
          onVerticalDragCancel: _onSheetVerticalDragCancel,
          child: SizedBox(
            height: LayoutConstants.filmLabSheetGrabberHeight,
            child: Center(
              child: Container(
                width: LayoutConstants.filmLabSheetDragPillWidth,
                height: LayoutConstants.filmLabSheetDragPillThickness,
                decoration: BoxDecoration(
                  color: FilmicColors.silverHalidePrimary.withValues(
                    alpha: LayoutConstants.deckPanelGrabberAlpha,
                  ),
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.filmLabSheetDragPillThickness,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  (double minWidth, double maxWidth) _sideDockResizeBounds(
    double viewportWidth,
  ) {
    final maxForViewport = math.max(
      LayoutConstants.filmLabSideDockMinWidth,
      viewportWidth * (1.0 - LayoutConstants.filmLabSideDockMinPreviewFraction),
    );
    final maxWidth = math.min(
      LayoutConstants.filmLabSideDockMaxWidth,
      maxForViewport,
    );
    return (LayoutConstants.filmLabSideDockMinWidth, maxWidth);
  }

  double _resolveEffectiveSideDockWidth({
    required double defaultWidth,
    required double viewportWidth,
  }) {
    final override = _sideDockWidthOverride;
    if (override == null) {
      return defaultWidth;
    }
    final (minW, maxW) = _sideDockResizeBounds(viewportWidth);
    return override.clamp(minW, maxW);
  }

  void _onSideDockResizeDragStart(DragStartDetails _) {
    _mutateFilmLabState(() => _isResizingSideDock = true);
  }

  void _onSideDockResizeDragUpdate(
    DragUpdateDetails details, {
    required bool isLeftDocked,
    required double defaultDockWidth,
    required double viewportWidth,
  }) {
    final (minW, maxW) = _sideDockResizeBounds(viewportWidth);
    final currentDockWidth = _resolveEffectiveSideDockWidth(
      defaultWidth: defaultDockWidth,
      viewportWidth: viewportWidth,
    );
    final towardGrow = isLeftDocked ? details.delta.dx : -details.delta.dx;
    if (_sideDockDragOffset > 0.0 && towardGrow > 0.0) {
      final recover = math.min(_sideDockDragOffset, towardGrow);
      final remainingGrow = towardGrow - recover;
      _mutateFilmLabState(() {
        _sideDockDragOffset -= recover;
        if (remainingGrow > 0.0) {
          _sideDockWidthOverride = (currentDockWidth + remainingGrow).clamp(
            minW,
            maxW,
          );
        }
      });
      return;
    }
    final desired = currentDockWidth + towardGrow;
    if (desired < minW) {
      final overflowTowardDismiss = minW - desired;
      _mutateFilmLabState(() {
        _sideDockWidthOverride = minW;
        _sideDockDragOffset = (_sideDockDragOffset + overflowTowardDismiss)
            .clamp(0.0, LayoutConstants.deckPanelDragFadeDistance);
      });
      return;
    }
    final clamped = desired.clamp(minW, maxW);
    if (clamped != _sideDockWidthOverride || _sideDockDragOffset != 0.0) {
      _mutateFilmLabState(() {
        _sideDockWidthOverride = clamped;
        _sideDockDragOffset = 0.0;
      });
    }
  }

  void _onSideDockResizeDragEnd(
    DragEndDetails details,
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required bool isLeftDocked,
  }) {
    final rawVelocity = details.primaryVelocity ?? 0.0;
    final dismissVelocity = isLeftDocked ? -rawVelocity : rawVelocity;
    final shouldDismiss =
        _sideDockDragOffset >= LayoutConstants.deckPanelDismissDistance ||
        (_sideDockDragOffset > 0.0 &&
            dismissVelocity >= LayoutConstants.deckPanelDismissVelocity);
    _mutateFilmLabState(() {
      _isResizingSideDock = false;
      _sideDockDragOffset = 0.0;
    });
    if (shouldDismiss) {
      unawaited(_exitFilmLabFromChrome(studioState, controller));
    }
  }

  void _onSideDockResizeDragCancel() {
    if (_isResizingSideDock || _sideDockDragOffset != 0.0) {
      _mutateFilmLabState(() {
        _isResizingSideDock = false;
        _sideDockDragOffset = 0.0;
      });
    }
  }

  void _resetSideDockWidth() {
    if (_sideDockWidthOverride != null) {
      unawaited(FilmicHapticService.instance.triggerDetent());
      _mutateFilmLabState(() => _sideDockWidthOverride = null);
    }
  }

  void _onSideDockHorizontalDragUpdate(
    DragUpdateDetails details, {
    required bool isLeftDocked,
  }) {
    final towardDismiss = isLeftDocked ? -details.delta.dx : details.delta.dx;
    final nextOffset = (_sideDockDragOffset + towardDismiss).clamp(
      0.0,
      LayoutConstants.deckPanelDragFadeDistance,
    );
    if (nextOffset != _sideDockDragOffset) {
      _mutateFilmLabState(() => _sideDockDragOffset = nextOffset);
    }
  }

  void _onSideDockHorizontalDragEnd(
    DragEndDetails details,
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required bool isLeftDocked,
  }) {
    final rawVelocity = details.primaryVelocity ?? 0.0;
    final dismissVelocity = isLeftDocked ? -rawVelocity : rawVelocity;
    final shouldDismiss =
        _sideDockDragOffset >= LayoutConstants.deckPanelDismissDistance ||
        dismissVelocity >= LayoutConstants.deckPanelDismissVelocity;
    _mutateFilmLabState(() => _sideDockDragOffset = 0.0);
    if (shouldDismiss) {
      unawaited(_exitFilmLabFromChrome(studioState, controller));
    }
  }

  void _onSideDockHorizontalDragCancel() {
    if (_sideDockDragOffset != 0.0) {
      _mutateFilmLabState(() => _sideDockDragOffset = 0.0);
    }
  }

  Widget _wrapSideDockDismissTransform({
    required GlobalKey subtreeKey,
    required bool isLeftDocked,
    required Widget child,
  }) {
    final keyedChild = KeyedSubtree(key: subtreeKey, child: child);
    if (_sideDockDragOffset <= 0.0) {
      return keyedChild;
    }
    final dragProgress =
        _sideDockDragOffset / LayoutConstants.deckPanelDragFadeDistance;
    final dragOpacity =
        (1.0 - dragProgress * (1.0 - LayoutConstants.deckPanelDragMinOpacity))
            .clamp(LayoutConstants.deckPanelDragMinOpacity, 1.0);
    final dx = isLeftDocked ? -_sideDockDragOffset : _sideDockDragOffset;
    return Transform.translate(
      offset: Offset(dx, 0.0),
      child: Opacity(opacity: dragOpacity, child: keyedChild),
    );
  }

  Widget _buildSideDockEdgeHandle(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required bool isLeftDocked,
    required double defaultDockWidth,
    required double viewportWidth,
  }) {
    final sectionTitle = _resolveActiveSheetTitle(studioState);
    final pillAlpha = _isResizingSideDock
        ? LayoutConstants.filmLabSideDockResizePillActiveAlpha
        : LayoutConstants.deckPanelGrabberAlpha;
    return Semantics(
      container: true,
      button: true,
      label:
          '$sectionTitle${StringConstants.settingToastSeparator}'
          '${S92UiPolishStrings.filmLabResizeHandleSemantics}',
      excludeSemantics: true,
      onTap: () => unawaited(_exitFilmLabFromChrome(studioState, controller)),
      onLongPress: _resetSideDockWidth,
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeLeftRight,
        child: GestureDetector(
          key: FilmicFilmLabKeys.filmLabSheetDragHandle,
          behavior: HitTestBehavior.opaque,
          onTap: () =>
              unawaited(_exitFilmLabFromChrome(studioState, controller)),
          onLongPress: _resetSideDockWidth,
          onHorizontalDragStart: _onSideDockResizeDragStart,
          onHorizontalDragUpdate: (details) => _onSideDockResizeDragUpdate(
            details,
            isLeftDocked: isLeftDocked,
            defaultDockWidth: defaultDockWidth,
            viewportWidth: viewportWidth,
          ),
          onHorizontalDragEnd: (details) => _onSideDockResizeDragEnd(
            details,
            studioState,
            controller,
            isLeftDocked: isLeftDocked,
          ),
          onHorizontalDragCancel: _onSideDockResizeDragCancel,
          child: SizedBox(
            width: LayoutConstants.space12,
            child: Align(
              alignment: isLeftDocked
                  ? Alignment.centerRight
                  : Alignment.centerLeft,
              child: Padding(
                padding: EdgeInsets.only(
                  left: isLeftDocked ? 0.0 : LayoutConstants.space4,
                  right: isLeftDocked ? LayoutConstants.space4 : 0.0,
                ),
                child: Container(
                  width: LayoutConstants.filmLabSheetDragPillThickness,
                  height: LayoutConstants.filmLabSheetDragPillWidth,
                  decoration: BoxDecoration(
                    color: _isResizingSideDock
                        ? FilmicColors.brassDialAccent.withValues(
                            alpha: pillAlpha,
                          )
                        : FilmicColors.silverHalidePrimary.withValues(
                            alpha: pillAlpha,
                          ),
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.filmLabSheetDragPillThickness,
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

  Widget _buildChromeFooterBars(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    double bottomSafeInset = 0.0,
    FilmLabDismissPlacement dismissPlacement =
        FilmLabDismissPlacement.leadingBackLeft,
    bool? horizontalSideDockLeft,
    bool isSideDockOverlayActive = false,
    VoidCallback? onToggleSideDockOverlay,
  }) {
    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const Divider(
          height: LayoutConstants.fineHairlineThickness,
          thickness: LayoutConstants.fineHairlineThickness,
          color: FilmicColors.subtleRule,
        ),
        _buildTopBar(
          studioState,
          controller,
          dismissPlacement: dismissPlacement,
          isSideDockOverlayActive: isSideDockOverlayActive,
          onToggleSideDockOverlay: onToggleSideDockOverlay,
        ),
        _buildSectionTabs(studioState, controller),
        if (bottomSafeInset > 0.0) SizedBox(height: bottomSafeInset),
      ],
    );
    if (horizontalSideDockLeft != null) {
      return GestureDetector(
        behavior: HitTestBehavior.translucent,
        excludeFromSemantics: true,
        onHorizontalDragUpdate: (details) => _onSideDockHorizontalDragUpdate(
          details,
          isLeftDocked: horizontalSideDockLeft,
        ),
        onHorizontalDragEnd: (details) => _onSideDockHorizontalDragEnd(
          details,
          studioState,
          controller,
          isLeftDocked: horizontalSideDockLeft,
        ),
        onHorizontalDragCancel: _onSideDockHorizontalDragCancel,
        child: content,
      );
    }
    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      excludeFromSemantics: true,
      onVerticalDragStart: _onSheetVerticalDragStart,
      onVerticalDragUpdate: _onSheetVerticalDragUpdate,
      onVerticalDragEnd: (details) =>
          _onSheetVerticalDragEnd(details, studioState, controller),
      onVerticalDragCancel: _onSheetVerticalDragCancel,
      child: content,
    );
  }

  Widget _buildSectionTabs(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return FilmLabSectionTabs(
      activeSection: studioState.activeFilmLabSection,
      isHistoryOpen: _showHistoryPanel,
      onSelectSection: (section) => _handleSelectSection(section, controller),
    );
  }

  void _handleSelectSection(
    FilmLabSection section,
    FilmicStudioController controller,
  ) {
    if (_showHistoryPanel || _activeStockShelf != FilmStockActiveShelf.none) {
      _mutateFilmLabState(() {
        _showHistoryPanel = false;
        if (section != FilmLabSection.filmStocks) {
          _activeStockShelf = FilmStockActiveShelf.none;
        }
      });
    }
    clearFilmLabCanvasToolIfUnownedBy(section);
    controller.selectFilmLabSection(section);
  }

  Widget _buildScrubFadeFrostedSurface({
    Key? surfaceKey,
    required BorderRadius borderRadius,
    required Widget child,
    bool enableScrubFade = true,
    bool useBlur = true,
  }) {
    if (!enableScrubFade) {
      return FilmicFrostedOverlaySurface(
        key: surfaceKey,
        borderRadius: borderRadius,
        useBlur: false,
        child: child,
      );
    }
    return ValueListenableBuilder<bool>(
      valueListenable: isFilmLabActivelyEditingNotifier,
      builder: (context, isScrubbing, innerChild) {
        return TweenAnimationBuilder<double>(
          tween: Tween<double>(end: isScrubbing ? 1.0 : 0.0),
          duration: const Duration(
            milliseconds: LayoutConstants.filmLabScrubFadeDurationMs,
          ),
          curve: Curves.easeOutCubic,
          builder: (context, t, animatedChild) {
            final alpha =
                ui.lerpDouble(
                  LayoutConstants.frostedOverlaySurfaceAlpha,
                  LayoutConstants.filmLabScrubSurfaceAlpha,
                  t,
                ) ??
                LayoutConstants.frostedOverlaySurfaceAlpha;
            final blur =
                ui.lerpDouble(
                  LayoutConstants.frostedOverlayBlurSigma,
                  LayoutConstants.filmLabScrubBlurSigma,
                  t,
                ) ??
                LayoutConstants.frostedOverlayBlurSigma;
            return FilmicFrostedOverlaySurface(
              key: surfaceKey,
              borderRadius: borderRadius,
              surfaceAlpha: alpha,
              blurSigma: blur,
              useBlur: useBlur,
              child: animatedChild!,
            );
          },
          child: innerChild,
        );
      },
      child: child,
    );
  }

  (ScrollController, String) _resolveActiveScrollBinding(
    FilmLabSection activeSection,
  ) {
    if (_showHistoryPanel) {
      return (
        _historyPanelScrollController,
        _FilmLabWorkspaceState._historyScrollCode,
      );
    }
    return (_sectionScrollControllers[activeSection]!, activeSection.code);
  }

  Widget _buildScrollableControlsArea(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    bool enableScrubDim = false,
  }) {
    final (scrollController, scrollCode) = _resolveActiveScrollBinding(
      studioState.activeFilmLabSection,
    );
    return FilmLabScrubDimScope(
      enableScrubDim: enableScrubDim,
      child: KeyedSubtree(
        key: _scrollableControlsSubtreeKey,
        child: _FilmLabScrollableViewport(
          scrollKey: FilmicFilmLabKeys.filmLabSectionScroll(scrollCode),
          scrollController: scrollController,
          fadeStops: _FilmLabWorkspaceState._controlsScrollFadeStops,
          child: _buildActiveSectionBody(studioState, controller),
        ),
      ),
    );
  }

  Widget _buildTopBar(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    FilmLabDismissPlacement dismissPlacement =
        FilmLabDismissPlacement.leadingBackLeft,
    bool isSideDockOverlayActive = false,
    VoidCallback? onToggleSideDockOverlay,
  }) {
    final inlineStocksActions = _showsPinnedStocksDock(studioState)
        ? FilmStockPresetActionBar(
            catalog: studioState.filmStockCatalog,
            activeShelf: _activeStockShelf,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space2,
            ),
            onToggleShelf: (target) => _setActiveStockShelf(
              _activeStockShelf == target ? FilmStockActiveShelf.none : target,
            ),
            onSharePreset: () => unawaited(
              showRecipeQrShareSheet(context, controller: controller),
            ),
          )
        : null;
    return FilmLabHeaderBar(
      studioState: studioState,
      controller: controller,
      activeSectionTitle: _resolveActiveSheetTitle(studioState),
      showHistoryPanel: _showHistoryPanel,
      inlineLeadingActions: inlineStocksActions,
      dismissPlacement: dismissPlacement,
      isSideDockOverlayActive: isSideDockOverlayActive,
      onToggleSideDockOverlay: onToggleSideDockOverlay,
      onNavigateBack: () =>
          unawaited(_exitFilmLabFromChrome(studioState, controller)),
      onCommitSave: () {
        clearFilmLabCanvasTool();
        _commitFilmLabEditAndReturn(studioState, controller);
      },
      onTapTitle: () => _handleTapHeaderTitle(studioState, controller),
      onToggleHistoryPanel: _toggleHistoryPanel,
    );
  }
}

/// Scrollable Film Lab controls viewport that surfaces a subtle right-edge
/// scroll thumb and a bottom downward cue whenever more controls sit below the
/// fold, making scrollability obvious on first open in portrait mode.
class _FilmLabScrollableViewport extends StatefulWidget {
  const _FilmLabScrollableViewport({
    required this.scrollKey,
    required this.scrollController,
    required this.fadeStops,
    required this.child,
  });

  final Key scrollKey;
  final ScrollController scrollController;
  final List<double> fadeStops;
  final Widget child;

  @override
  State<_FilmLabScrollableViewport> createState() =>
      _FilmLabScrollableViewportState();
}

class _FilmLabScrollableViewportState
    extends State<_FilmLabScrollableViewport> {
  static const double _scrollOverflowEpsilonPx = 4.0;
  static const double _scrollRailThicknessDp = 2.5;
  static const double _scrollRailThumbAlpha = 0.42;
  static const double _scrollRailMinThumbFraction = 0.14;
  static const double _scrollRailMinThumbDp = 20.0;
  static const double _scrollMetricDeltaEpsilon = 0.002;
  static const double _bottomCuePillWidthDp = 44.0;
  static const double _bottomCuePillHeightDp = 20.0;
  static const double _bottomCuePillBgAlpha = 0.84;
  static const double _bottomCuePillBorderAlpha = 0.30;
  static const double _bottomCueIconWidthDp = 12.0;
  static const double _bottomCueIconHeightDp = 7.0;
  static const double _bottomCueIconAlpha = 0.90;
  static const double _scrollMorePageFraction = 0.65;
  static const Duration _cueFadeDuration = Duration(milliseconds: 160);
  static const Duration _scrollMoreAnimDuration = Duration(milliseconds: 220);

  bool _hasOverflow = false;
  bool _canScrollDown = false;
  double _scrollFraction = 0.0;
  double _viewportFraction = 1.0;
  bool _postFrameSyncScheduled = false;
  bool _pendingOverflow = false;
  bool _pendingCanScrollDown = false;
  double _pendingScrollFraction = 0.0;
  double _pendingViewportFraction = 1.0;

  @override
  void initState() {
    super.initState();
    _scheduleControllerSync();
  }

  @override
  void didUpdateWidget(covariant _FilmLabScrollableViewport oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.scrollKey != widget.scrollKey ||
        oldWidget.scrollController != widget.scrollController) {
      _scheduleControllerSync();
    }
  }

  void _scheduleControllerSync() {
    if (_postFrameSyncScheduled) {
      return;
    }
    _postFrameSyncScheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _postFrameSyncScheduled = false;
      if (!mounted) {
        return;
      }
      if (widget.scrollController.hasClients) {
        _applyMetrics(widget.scrollController.position);
      } else if (_hasOverflow || _canScrollDown) {
        setState(() {
          _hasOverflow = false;
          _canScrollDown = false;
          _scrollFraction = 0.0;
          _viewportFraction = 1.0;
        });
      }
    });
  }

  void _computeMetrics(
    ScrollMetrics metrics,
    void Function(bool overflow, bool canDown, double scrollFrac, double vpFrac)
    onComputed,
  ) {
    final maxExtent = metrics.maxScrollExtent;
    final nextOverflow = maxExtent > _scrollOverflowEpsilonPx;
    final nextCanScrollDown =
        nextOverflow && metrics.pixels < maxExtent - _scrollOverflowEpsilonPx;
    final nextScrollFrac = nextOverflow && maxExtent > 0.0
        ? (metrics.pixels / maxExtent).clamp(0.0, 1.0)
        : 0.0;
    final totalExtent = metrics.viewportDimension + maxExtent;
    final nextVpFrac = nextOverflow && totalExtent > 0.0
        ? (metrics.viewportDimension / totalExtent).clamp(
            _scrollRailMinThumbFraction,
            1.0,
          )
        : 1.0;
    onComputed(nextOverflow, nextCanScrollDown, nextScrollFrac, nextVpFrac);
  }

  bool _metricsChanged(
    bool overflow,
    bool canDown,
    double scrollFrac,
    double vpFrac,
  ) {
    return overflow != _hasOverflow ||
        canDown != _canScrollDown ||
        (scrollFrac - _scrollFraction).abs() > _scrollMetricDeltaEpsilon ||
        (vpFrac - _viewportFraction).abs() > _scrollMetricDeltaEpsilon;
  }

  void _updateFromMetrics(ScrollMetrics metrics) {
    if (metrics.axis != Axis.vertical) {
      return;
    }
    _computeMetrics(metrics, (overflow, canDown, scrollFrac, vpFrac) {
      if (!_metricsChanged(overflow, canDown, scrollFrac, vpFrac)) {
        if (_postFrameSyncScheduled) {
          _pendingOverflow = overflow;
          _pendingCanScrollDown = canDown;
          _pendingScrollFraction = scrollFrac;
          _pendingViewportFraction = vpFrac;
        }
        return;
      }
      final inBuildOrLayout =
          SchedulerBinding.instance.schedulerPhase ==
          SchedulerPhase.persistentCallbacks;
      if (inBuildOrLayout) {
        _pendingOverflow = overflow;
        _pendingCanScrollDown = canDown;
        _pendingScrollFraction = scrollFrac;
        _pendingViewportFraction = vpFrac;
        if (!_postFrameSyncScheduled) {
          _postFrameSyncScheduled = true;
          WidgetsBinding.instance.addPostFrameCallback((_) {
            _postFrameSyncScheduled = false;
            if (!mounted) {
              return;
            }
            if (_metricsChanged(
              _pendingOverflow,
              _pendingCanScrollDown,
              _pendingScrollFraction,
              _pendingViewportFraction,
            )) {
              setState(() {
                _hasOverflow = _pendingOverflow;
                _canScrollDown = _pendingCanScrollDown;
                _scrollFraction = _pendingScrollFraction;
                _viewportFraction = _pendingViewportFraction;
              });
            }
          });
        }
        return;
      }
      setState(() {
        _hasOverflow = overflow;
        _canScrollDown = canDown;
        _scrollFraction = scrollFrac;
        _viewportFraction = vpFrac;
      });
    });
  }

  void _applyMetrics(ScrollMetrics metrics) {
    _computeMetrics(metrics, (overflow, canDown, scrollFrac, vpFrac) {
      if (_metricsChanged(overflow, canDown, scrollFrac, vpFrac)) {
        setState(() {
          _hasOverflow = overflow;
          _canScrollDown = canDown;
          _scrollFraction = scrollFrac;
          _viewportFraction = vpFrac;
        });
      }
    });
  }

  void _scrollDownOneStep() {
    final controller = widget.scrollController;
    if (!controller.hasClients) {
      return;
    }
    final pos = controller.position;
    final target =
        (pos.pixels + pos.viewportDimension * _scrollMorePageFraction).clamp(
          pos.minScrollExtent,
          pos.maxScrollExtent,
        );
    if ((target - pos.pixels).abs() <= _scrollOverflowEpsilonPx) {
      return;
    }
    unawaited(
      controller.animateTo(
        target,
        duration: _scrollMoreAnimDuration,
        curve: Curves.easeOutCubic,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        NotificationListener<ScrollMetricsNotification>(
          onNotification: (notification) {
            if (notification.depth == 0) {
              _updateFromMetrics(notification.metrics);
            }
            return false;
          },
          child: NotificationListener<ScrollNotification>(
            onNotification: (notification) {
              if (notification.depth == 0) {
                _updateFromMetrics(notification.metrics);
              }
              return false;
            },
            child: VerticalEdgeFadeMask(
              stops: widget.fadeStops,
              child: SingleChildScrollView(
                key: widget.scrollKey,
                controller: widget.scrollController,
                padding: const EdgeInsets.only(
                  top: LayoutConstants.space4,
                  bottom: LayoutConstants.space48,
                ),
                child: widget.child,
              ),
            ),
          ),
        ),
        Positioned(
          right: LayoutConstants.space2,
          top: LayoutConstants.space4,
          bottom: LayoutConstants.space8,
          width: _scrollRailThicknessDp,
          child: IgnorePointer(
            child: AnimatedOpacity(
              opacity: _hasOverflow ? 1.0 : 0.0,
              duration: _cueFadeDuration,
              curve: Curves.easeOutCubic,
              child: CustomPaint(
                painter: _FilmLabScrollRailPainter(
                  scrollFraction: _scrollFraction,
                  viewportFraction: _viewportFraction,
                  minThumbExtent: _scrollRailMinThumbDp,
                  thumbColor: FilmicColors.silverHalidePrimary.withValues(
                    alpha: _scrollRailThumbAlpha,
                  ),
                ),
              ),
            ),
          ),
        ),
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom: LayoutConstants.space2,
          child: IgnorePointer(
            ignoring: !_canScrollDown,
            child: AnimatedOpacity(
              opacity: _canScrollDown ? 1.0 : 0.0,
              duration: _cueFadeDuration,
              curve: Curves.easeOutCubic,
              child: Align(
                alignment: Alignment.bottomCenter,
                child: Semantics(
                  button: true,
                  label: 'Scroll for more controls',
                  child: GestureDetector(
                    key: FilmicFilmLabKeys.filmLabScrollMoreCue,
                    behavior: HitTestBehavior.opaque,
                    onTap: _scrollDownOneStep,
                    child: Container(
                      width: _bottomCuePillWidthDp,
                      height: _bottomCuePillHeightDp,
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: FilmicColors.obsidianChassis.withValues(
                          alpha: _bottomCuePillBgAlpha,
                        ),
                        borderRadius: BorderRadius.circular(
                          LayoutConstants.radiusPill,
                        ),
                        border: Border.all(
                          color: FilmicColors.silverHalidePrimary.withValues(
                            alpha: _bottomCuePillBorderAlpha,
                          ),
                          width: LayoutConstants.fineHairlineThickness,
                        ),
                      ),
                      child: SizedBox(
                        width: _bottomCueIconWidthDp,
                        height: _bottomCueIconHeightDp,
                        child: CustomPaint(
                          painter: _ScrollMoreChevronPainter(
                            color: FilmicColors.silverHalidePrimary.withValues(
                              alpha: _bottomCueIconAlpha,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _FilmLabScrollRailPainter extends CustomPainter {
  const _FilmLabScrollRailPainter({
    required this.scrollFraction,
    required this.viewportFraction,
    required this.minThumbExtent,
    required this.thumbColor,
  });

  final double scrollFraction;
  final double viewportFraction;
  final double minThumbExtent;
  final Color thumbColor;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.height <= 0.0 || size.width <= 0.0) {
      return;
    }
    final effectiveMin = math.min(minThumbExtent, size.height);
    final thumbHeight = (size.height * viewportFraction).clamp(
      effectiveMin,
      size.height,
    );
    final travel = math.max(0.0, size.height - thumbHeight);
    final top = travel * scrollFraction.clamp(0.0, 1.0);
    final radius = Radius.circular(size.width * 0.5);
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(0.0, top, size.width, thumbHeight),
        radius,
      ),
      Paint()
        ..color = thumbColor
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(_FilmLabScrollRailPainter oldDelegate) =>
      oldDelegate.scrollFraction != scrollFraction ||
      oldDelegate.viewportFraction != viewportFraction ||
      oldDelegate.thumbColor != thumbColor;
}

class _ScrollMoreChevronPainter extends CustomPainter {
  const _ScrollMoreChevronPainter({required this.color});

  static const double _strokeWidthDp = 1.6;
  static const double _insetXFraction = 0.12;
  static const double _insetTopFraction = 0.18;
  static const double _insetBottomFraction = 0.84;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidthDp
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..isAntiAlias = true;
    final path = Path()
      ..moveTo(size.width * _insetXFraction, size.height * _insetTopFraction)
      ..lineTo(size.width * 0.5, size.height * _insetBottomFraction)
      ..lineTo(
        size.width * (1.0 - _insetXFraction),
        size.height * _insetTopFraction,
      );
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_ScrollMoreChevronPainter oldDelegate) =>
      oldDelegate.color != color;
}
