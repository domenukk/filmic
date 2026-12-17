part of 'viewfinder_workspace.dart';

/// Layout metrics and widget-tree assembly helpers for
/// [_ViewfinderWorkspaceState].
extension _ViewfinderWorkspaceLayoutX on _ViewfinderWorkspaceState {
  static double _computeEffectiveDeckHeight({
    required BoxConstraints constraints,
    required bool canOverlayFilmStrip,
    required double fullWidthFrameHeight,
  }) =>
      canOverlayFilmStrip
          ? (constraints.maxHeight -
                  LayoutConstants.topTelemetryPlateHeight -
                  fullWidthFrameHeight)
              .clamp(
              LayoutConstants.minOverlayDeckHeight,
              LayoutConstants.bottomDeckHeight,
            )
          : LayoutConstants.bottomDeckHeight;

  static double _computeRestingControlsHeight({
    required bool canOverlayFilmStrip,
    required double shutterBarHeight,
  }) =>
      LayoutConstants.topTelemetryPlateHeight +
      (canOverlayFilmStrip ? 0.0 : LayoutConstants.filmStockStripHeight) +
      (canOverlayFilmStrip
          ? LayoutConstants.deckLensChromeTopPadding
          : LayoutConstants.deckLensChromeRestingTopPadding) +
      LayoutConstants.deckLensChromeRestingRowHeight +
      LayoutConstants.zoomToShutterClearance +
      shutterBarHeight;

  bool _canOverlayFilmStrip({
    required BoxConstraints constraints,
    required FilmicStudioState studioState,
    required bool isConstrainedHeight,
    required bool isTabletSideShutter,
    required double aspect,
    required double fullWidthFrameHeight,
  }) =>
      ViewfinderWorkspaceBuilders.canOverlayFilmStrip(
        constraints: constraints,
        studioState: studioState,
        isConstrainedHeight: isConstrainedHeight,
        isTabletSideShutter: isTabletSideShutter,
        showManualDials: studioState.showManualDials,
        showLiveScopes: studioState.showLiveScopes,
        showToolsBar: _showToolsBar,
        aspect: aspect,
        fullWidthFrameHeight: fullWidthFrameHeight,
      );

  ({
    bool isLandscape,
    bool isConstrainedHeight,
    bool isTabletSideShutter,
    bool isPhoneLandscapeSideShutter,
    double fullWidthFrameHeight,
    bool canOverlayFilmStrip,
    double effectiveDeckHeight,
    double shutterBarHeight,
    double restingControlsHeight,
    bool canPlaceLensChromeInDeck,
    bool forceOverFrameChrome,
  }) _computeWorkspaceLayoutMetrics(
    BoxConstraints constraints,
    FilmicStudioState studioState,
    LiveViewfinderFrame? liveFrame,
  ) {
    final isLandscape = constraints.maxWidth > constraints.maxHeight;
    final isConstrainedHeight = constraints.maxHeight <
        LayoutConstants.minUnconstrainedViewfinderWorkspaceHeight;
    final shortestSide = math.min(constraints.maxWidth, constraints.maxHeight);
    final isTablet =
        constraints.maxWidth >= LayoutConstants.tabletViewportBreakpoint &&
            shortestSide >= LayoutConstants.tabletViewportBreakpoint;
    final isTabletSideShutter = isTablet &&
        isLandscape &&
        studioState.tabletShutterPlacement.isSideDock;
    final isPhoneLandscapeSideShutter = !isTablet && isLandscape;
    final isSideShutter = isTabletSideShutter || isPhoneLandscapeSideShutter;
    final aspect = ViewfinderWorkspaceBuilders.effectiveViewfinderAspect(
      studioState,
      liveFrame,
      constraints,
    );
    final fullWidthFrameHeight =
        aspect > 0.0 ? constraints.maxWidth / aspect : 0.0;
    final showLiveScopes = studioState.showLiveScopes;
    final canOverlayFilmStrip = _canOverlayFilmStrip(
      constraints: constraints,
      studioState: studioState,
      isConstrainedHeight: isConstrainedHeight,
      isTabletSideShutter: isSideShutter,
      aspect: aspect,
      fullWidthFrameHeight: fullWidthFrameHeight,
    );
    final effectiveDeckHeight = _computeEffectiveDeckHeight(
      constraints: constraints,
      canOverlayFilmStrip: canOverlayFilmStrip,
      fullWidthFrameHeight: fullWidthFrameHeight,
    );
    final shutterBarHeight = isSideShutter ? 0.0 : effectiveDeckHeight;
    final restingControlsHeight = _computeRestingControlsHeight(
      canOverlayFilmStrip: canOverlayFilmStrip,
      shutterBarHeight: shutterBarHeight,
    );
    final canPlaceLensChromeInDeck = _canPlaceLensChromeInDeck(
      constraints: constraints,
      liveFrame: liveFrame,
      isConstrainedHeight: isConstrainedHeight,
      isLandscape: isLandscape,
      showLiveScopes: showLiveScopes,
      showManualDials: studioState.showManualDials,
      fullWidthFrameHeight: fullWidthFrameHeight,
      restingControlsHeight: restingControlsHeight,
    );
    return (
      isLandscape: isLandscape,
      isConstrainedHeight: isConstrainedHeight,
      isTabletSideShutter: isTabletSideShutter,
      isPhoneLandscapeSideShutter: isPhoneLandscapeSideShutter,
      fullWidthFrameHeight: fullWidthFrameHeight,
      canOverlayFilmStrip: canOverlayFilmStrip,
      effectiveDeckHeight: effectiveDeckHeight,
      shutterBarHeight: shutterBarHeight,
      restingControlsHeight: restingControlsHeight,
      canPlaceLensChromeInDeck: canPlaceLensChromeInDeck,
      forceOverFrameChrome: false,
    );
  }

  Widget _buildWorkspaceContent(
    BuildContext context,
    BoxConstraints constraints,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame,
  ) {
    final displayPosture = watchEffectiveDisplayPosture(context, ref);
    final safeInsets = displayPosture.mergeOcclusionInsets(
      MediaQuery.paddingOf(context),
      constraints.biggest,
    );
    final m = _computeWorkspaceLayoutMetrics(
      constraints,
      studioState,
      liveFrame,
    );
    _checkOrientationChange(controller, m.isLandscape);
    final foldMode = displayPosture.resolveFoldLayoutMode(constraints.biggest);
    Widget wrapRotationScope(
      Widget child, {
      required bool hasFoldableSplit,
    }) =>
        ViewfinderRotationScope(
          viewportSize: constraints.biggest,
          hasFoldableSplit: hasFoldableSplit,
          child: child,
        );
    if (foldMode == DisplayFoldLayoutMode.tabletop) {
      final crease =
          displayPosture.primaryHorizontalCrease(constraints.biggest);
      if (crease != null) {
        return wrapRotationScope(
          _buildTabletopWorkspace(
            context,
            constraints,
            studioState,
            controller,
            liveFrame,
            horizontalCrease: crease,
            effectiveDeckHeight: m.effectiveDeckHeight,
            safeInsets: safeInsets,
          ),
          hasFoldableSplit: true,
        );
      }
    }
    if (foldMode == DisplayFoldLayoutMode.book) {
      final crease = displayPosture.primaryVerticalCrease(constraints.biggest);
      if (crease != null) {
        return wrapRotationScope(
          _buildBookWorkspace(
            context,
            constraints,
            studioState,
            controller,
            liveFrame,
            verticalCrease: crease,
            effectiveDeckHeight: m.effectiveDeckHeight,
            safeInsets: safeInsets,
          ),
          hasFoldableSplit: true,
        );
      }
    }
    if (m.isTabletSideShutter || m.isPhoneLandscapeSideShutter) {
      return wrapRotationScope(
        _buildTabletSideWorkspace(
          context,
          constraints,
          studioState,
          controller,
          liveFrame,
          effectiveDeckHeight: m.effectiveDeckHeight,
          forceOverFrameChrome: m.forceOverFrameChrome,
          isPhoneLandscapeDock: m.isPhoneLandscapeSideShutter,
          safeInsets: safeInsets,
        ),
        hasFoldableSplit: false,
      );
    }
    if (m.isConstrainedHeight) {
      return wrapRotationScope(
        _buildConstrainedHeightWorkspace(
          context,
          constraints,
          studioState,
          controller,
          liveFrame,
          effectiveDeckHeight: m.effectiveDeckHeight,
          forceOverFrameChrome: m.forceOverFrameChrome,
          safeInsets: safeInsets,
        ),
        hasFoldableSplit: false,
      );
    }
    return wrapRotationScope(
      ViewfinderWorkspaceBuilders.buildOverlayStackLayout(
        constraints: constraints,
        studioState: studioState,
        controller: controller,
        liveFrame: liveFrame,
        isLandscape: m.isLandscape,
        showLiveScopes: studioState.showLiveScopes,
        showToolsBar: _showToolsBar,
        showManualDials: studioState.showManualDials,
        isAspectPickerOpen: _isAspectPickerOpen,
        showFormatSheet: _showFormatSheet,
        fullWidthFrameHeight: m.fullWidthFrameHeight,
        canOverlayFilmStrip: m.canOverlayFilmStrip,
        shutterBarHeight: m.shutterBarHeight,
        restingControlsHeight: m.restingControlsHeight,
        canPlaceLensChromeInDeck: m.canPlaceLensChromeInDeck,
        forceOverFrameChrome: m.forceOverFrameChrome,
        topSafeInset: safeInsets.top,
        bottomSafeInset: safeInsets.bottom,
        useLivePreviewConsumer: true,
        viewfinderBuilder: (overlayInset, overlaySafeInsets) =>
            _buildExpandedViewfinder(
          studioState,
          controller,
          liveFrame,
          overlayFilmStockStrip: m.canOverlayFilmStrip,
          externalBelowFrameChrome: m.canPlaceLensChromeInDeck,
          forceOverFrameChrome: m.forceOverFrameChrome,
          overlayBottomInset: overlayInset,
          overlaySafeInsets: overlaySafeInsets,
        ),
        bottomDeckBuilder: (isFloatingOverlay, restingMetrics) =>
            _buildOverlayBottomDeck(
          context,
          studioState,
          controller,
          liveFrame,
          canOverlayFilmStrip: m.canOverlayFilmStrip,
          effectiveDeckHeight: m.effectiveDeckHeight,
          canPlaceLensChromeInDeck: m.canPlaceLensChromeInDeck,
          isFloatingOverlay: isFloatingOverlay,
          bottomSafeInset: safeInsets.bottom,
          restingMetrics: restingMetrics,
        ),
      ),
      hasFoldableSplit: false,
    );
  }

  bool _canPlaceLensChromeInDeck({
    required BoxConstraints constraints,
    required LiveViewfinderFrame? liveFrame,
    required bool isConstrainedHeight,
    required bool isLandscape,
    required bool showLiveScopes,
    required bool showManualDials,
    required double fullWidthFrameHeight,
    required double restingControlsHeight,
  }) =>
      ViewfinderWorkspaceBuilders.canPlaceLensChromeInDeck(
        constraints: constraints,
        liveFrame: liveFrame,
        isConstrainedHeight: isConstrainedHeight,
        isLandscape: isLandscape,
        showLiveScopes: showLiveScopes,
        showManualDials: showManualDials,
        fullWidthFrameHeight: fullWidthFrameHeight,
        restingControlsHeight: restingControlsHeight,
      );

  Widget _buildOverlayBottomDeck(
    BuildContext context,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required bool canOverlayFilmStrip,
    required double effectiveDeckHeight,
    required bool canPlaceLensChromeInDeck,
    required bool isFloatingOverlay,
    double bottomSafeInset = 0.0,
    RestingPortraitDeckMetrics? restingMetrics,
  }) =>
      _buildBottomDeck(
        context,
        studioState,
        controller,
        liveFrame,
        hideFilmStockStrip: canOverlayFilmStrip,
        deckHeight: effectiveDeckHeight,
        showDeckLensChrome: canPlaceLensChromeInDeck,
        isFloatingOverlay: isFloatingOverlay,
        bottomSafeInset: bottomSafeInset,
        restingMetrics: restingMetrics,
      );

  /// Half-open tabletop / Flex Mode layout for foldables (dual-screen & Android foldables):
  /// live viewfinder stays strictly above the horizontal fold crease while all
  /// camera controls and shutter release sit flat on the lower pane.
  Widget _buildTabletopWorkspace(
    BuildContext context,
    BoxConstraints constraints,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required Rect horizontalCrease,
    required double effectiveDeckHeight,
    required EdgeInsets safeInsets,
  }) {
    final upperHeight = horizontalCrease.top.clamp(0.0, constraints.maxHeight);
    final creaseGap = math.max(
      horizontalCrease.height,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final lowerHeight = math.max(
      0.0,
      constraints.maxHeight - upperHeight - creaseGap,
    );
    return Column(
      key: FilmicViewfinderKeys.viewfinderTabletopLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          key: FilmicViewfinderKeys.viewfinderTabletopUpperPane,
          height: upperHeight,
          child: _buildExpandedViewfinder(
            studioState,
            controller,
            liveFrame,
            externalBelowFrameChrome: true,
            overlaySafeInsets: EdgeInsets.only(
              left: safeInsets.left,
              top: safeInsets.top,
              right: safeInsets.right,
            ),
          ),
        ),
        SizedBox(height: creaseGap),
        SizedBox(
          key: FilmicViewfinderKeys.viewfinderTabletopLowerPane,
          height: lowerHeight,
          child: ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                left: safeInsets.left,
                top: LayoutConstants.space8,
                right: safeInsets.right,
              ),
              child: Align(
                alignment: Alignment.center,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    maxWidth: LayoutConstants.tabletControlDeckMaxWidth,
                  ),
                  child: SingleChildScrollView(
                    primary: false,
                    child: _buildBottomDeck(
                      context,
                      studioState,
                      controller,
                      liveFrame,
                      deckHeight: effectiveDeckHeight,
                      showDeckLensChrome: liveFrame != null,
                      isFloatingOverlay: false,
                      bottomSafeInset: safeInsets.bottom,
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

  /// Half-open vertical book layout for foldables (dual-screen & Android foldables):
  /// keeps the live viewfinder cleanly on the left pane and tactile camera
  /// controls + shutter release on the right pane without straddling the fold.
  Widget _buildBookWorkspace(
    BuildContext context,
    BoxConstraints constraints,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required Rect verticalCrease,
    required double effectiveDeckHeight,
    required EdgeInsets safeInsets,
  }) {
    final leftWidth = verticalCrease.left.clamp(0.0, constraints.maxWidth);
    final creaseGap = math.max(
      verticalCrease.width,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final rightWidth = math.max(
      0.0,
      constraints.maxWidth - leftWidth - creaseGap,
    );
    return Row(
      key: FilmicViewfinderKeys.viewfinderBookLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          key: FilmicViewfinderKeys.viewfinderBookLeftPane,
          width: leftWidth,
          child: _buildExpandedViewfinder(
            studioState,
            controller,
            liveFrame,
            externalBelowFrameChrome: true,
            overlaySafeInsets: EdgeInsets.only(
              left: safeInsets.left,
              top: safeInsets.top,
              bottom: safeInsets.bottom,
            ),
          ),
        ),
        SizedBox(width: creaseGap),
        SizedBox(
          key: FilmicViewfinderKeys.viewfinderBookRightPane,
          width: rightWidth,
          child: ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: Padding(
              padding: EdgeInsets.only(
                top: safeInsets.top,
                right: safeInsets.right,
              ),
              child: Align(
                alignment: Alignment.center,
                child: SingleChildScrollView(
                  primary: false,
                  child: _buildBottomDeck(
                    context,
                    studioState,
                    controller,
                    liveFrame,
                    deckHeight: effectiveDeckHeight,
                    showDeckLensChrome: liveFrame != null,
                    isFloatingOverlay: false,
                    bottomSafeInset: safeInsets.bottom,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildConstrainedHeightWorkspace(
    BuildContext context,
    BoxConstraints constraints,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required double effectiveDeckHeight,
    required bool forceOverFrameChrome,
    EdgeInsets safeInsets = EdgeInsets.zero,
  }) {
    final constrainedViewfinderHeight =
        (constraints.maxHeight - effectiveDeckHeight).clamp(
      LayoutConstants.constrainedViewfinderFallbackHeight,
      LayoutConstants.minViewfinderHeight,
    );
    return SingleChildScrollView(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          _buildExpandedViewfinder(
            studioState,
            controller,
            liveFrame,
            isConstrainedHeight: true,
            constrainedViewfinderHeight: constrainedViewfinderHeight,
            forceOverFrameChrome: forceOverFrameChrome,
            overlaySafeInsets: EdgeInsets.only(
              left: safeInsets.left,
              top: safeInsets.top,
              right: safeInsets.right,
            ),
          ),
          _buildBottomDeck(
            context,
            studioState,
            controller,
            liveFrame,
            deckHeight: effectiveDeckHeight,
            bottomSafeInset: safeInsets.bottom,
          ),
        ],
      ),
    );
  }

  Widget _buildTabletSideWorkspace(
    BuildContext context,
    BoxConstraints constraints,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required double effectiveDeckHeight,
    required bool forceOverFrameChrome,
    bool isPhoneLandscapeDock = false,
    EdgeInsets safeInsets = EdgeInsets.zero,
  }) {
    final showSideZoomDock = liveFrame != null && !forceOverFrameChrome;
    return ViewfinderWorkspaceBuilders.buildTabletSideShutterStack(
      constraints: constraints,
      studioState: studioState,
      liveFrame: liveFrame,
      showLiveScopes: studioState.showLiveScopes,
      showToolsBar: _showToolsBar,
      showManualDials: studioState.showManualDials,
      showSideZoomDock: showSideZoomDock,
      showFormatSheet: _showFormatSheet,
      isPhoneLandscapeDock: isPhoneLandscapeDock,
      safeInsets: safeInsets,
      viewfinderBuilder: (externalChrome, overlapBottom, overlaySafeInsets) =>
          _buildExpandedViewfinder(
        studioState,
        controller,
        liveFrame,
        externalBelowFrameChrome: externalChrome,
        forceOverFrameChrome: forceOverFrameChrome,
        overlayBottomInset: overlapBottom,
        overlaySafeInsets: overlaySafeInsets,
      ),
      sideShutter: _buildShutterControlDeckWidget(
        studioState,
        controller,
        deckHeight: effectiveDeckHeight,
        axis: Axis.vertical,
        isPhoneLandscapeDock: isPhoneLandscapeDock,
      ),
      sideZoomDock: showSideZoomDock
          ? ViewfinderWorkspaceBuilders.buildTabletSideZoomDock(
              studioState: studioState,
              controller: controller,
              dofBadge: _buildDofBadge(studioState, controller),
            )
          : null,
      sideControls: _buildBottomDeck(
        context,
        studioState,
        controller,
        liveFrame,
        deckHeight: effectiveDeckHeight,
        showDeckLensChrome: false,
        hideShutterControlDeck: true,
        isFloatingOverlay: true,
        isSideCluster: true,
      ),
    );
  }

  Widget _buildExpandedViewfinder(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    bool isConstrainedHeight = false,
    double? constrainedViewfinderHeight,
    bool overlayFilmStockStrip = false,
    bool externalBelowFrameChrome = false,
    bool forceOverFrameChrome = false,
    double overlayBottomInset = 0.0,
    EdgeInsets overlaySafeInsets = EdgeInsets.zero,
  }) =>
      Stack(
        fit: StackFit.passthrough,
        children: <Widget>[
          _buildExpandedViewfinderCore(
            studioState,
            controller,
            liveFrame,
            isConstrainedHeight: isConstrainedHeight,
            constrainedViewfinderHeight: constrainedViewfinderHeight,
            overlayFilmStockStrip: overlayFilmStockStrip,
            externalBelowFrameChrome: externalBelowFrameChrome,
            forceOverFrameChrome: forceOverFrameChrome,
            overlayBottomInset: overlayBottomInset,
            overlaySafeInsets: overlaySafeInsets,
          ),
          Positioned.fill(
            child: Padding(
              padding: EdgeInsets.only(
                left: overlaySafeInsets.left,
                top: overlaySafeInsets.top,
                right: overlaySafeInsets.right,
              ),
              child: Builder(
                builder: (toastContext) => ViewfinderSettingToast(
                  label: _settingToastLabel,
                  alignment: ViewfinderWorkspaceBuilders.stockBannerAlignment,
                  counterRotationTurns:
                      resolveViewfinderUiCounterRotationTurnsForContext(
                    toastContext,
                    studioState,
                  ),
                ),
              ),
            ),
          ),
          // Tapping (or swiping down on) the image closes transient modal
          // pickers (tools / format sheet / aspect picker). Manual Dials and
          // live scopes stay open so photographers can tap-to-focus, pinch-zoom,
          // and drag EV directly on the live viewfinder.
          if (_hasDismissScrimPanelOpen)
            Positioned.fill(
              child: GestureDetector(
                key: FilmicViewfinderKeys.viewfinderDismissPanelsScrim,
                behavior: HitTestBehavior.opaque,
                excludeFromSemantics: true,
                onTap: _closeDismissScrimPanels,
                onVerticalDragEnd: (details) {
                  if ((details.primaryVelocity ?? 0.0) >= 0.0) {
                    _closeDismissScrimPanels();
                  }
                },
              ),
            ),
        ],
      );

  Widget _buildExpandedViewfinderCore(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    required bool isConstrainedHeight,
    required double? constrainedViewfinderHeight,
    required bool overlayFilmStockStrip,
    required bool externalBelowFrameChrome,
    required bool forceOverFrameChrome,
    required double overlayBottomInset,
    required EdgeInsets overlaySafeInsets,
  }) =>
      ViewfinderWorkspaceBuilders.buildExpandedViewfinder(
        studioState: studioState,
        controller: controller,
        liveFrame: liveFrame,
        viewfinderBoxKey: _viewfinderBoxKey,
        showManualDials: studioState.showManualDials,
        showMiniHistogram: studioState.showMiniHistogram,
        showLiveScopes: studioState.showLiveScopes,
        stockBannerLabel: _stockBannerLabel,
        isShutterSnapBadgeActive:
            _snappedRecord != null && _shutterAnimController.isAnimating,
        dofBadge: _buildDofBadge(studioState, controller),
        isConstrainedHeight: isConstrainedHeight,
        constrainedViewfinderHeight: constrainedViewfinderHeight,
        overlayFilmStockStrip: overlayFilmStockStrip,
        externalBelowFrameChrome: externalBelowFrameChrome,
        forceOverFrameChrome: forceOverFrameChrome,
        overlayBottomInset: overlayBottomInset,
        overlaySafeInsets: overlaySafeInsets,
        useLivePreviewConsumer: true,
      );

  Widget _buildBottomDeck(
    BuildContext context,
    FilmicStudioState studioState,
    FilmicStudioController controller,
    LiveViewfinderFrame? liveFrame, {
    bool hideFilmStockStrip = false,
    double deckHeight = LayoutConstants.bottomDeckHeight,
    bool showDeckLensChrome = false,
    bool hideShutterControlDeck = false,
    bool isFloatingOverlay = false,
    bool isSideCluster = false,
    double bottomSafeInset = 0.0,
    RestingPortraitDeckMetrics? restingMetrics,
  }) {
    final shutterDeck = _buildShutterControlDeckWidget(
      studioState,
      controller,
      deckHeight: restingMetrics?.shutterDeckHeight ?? deckHeight,
      shutterOuterDiameter: restingMetrics?.shutterOuterDiameter ??
          LayoutConstants.shutterButtonOuterDiameter,
    );
    final dofBadge = _buildDofBadge(studioState, controller);
    Widget buildDeckForFrame(
      LiveViewfinderFrame? effectiveFrame,
      Widget resolvedShutterDeck,
    ) =>
        ViewfinderBottomDeck(
          studioState: studioState,
          controller: controller,
          liveFrame: effectiveFrame,
          showManualDials: studioState.showManualDials,
          showToolsBar: _showToolsBar,
          showFormatSheet: _showFormatSheet,
          showLiveScopes: studioState.showLiveScopes,
          onToggleManualDials: () =>
              _toggleManualDials(studioState, controller),
          onToggleToolsBar: () => _toggleToolsBar(studioState, controller),
          onOpenFormatSheet: () => _openFormatSheet(studioState, controller),
          onCloseFormatSheet: _closeFormatSheet,
          onToggleLiveScopes: () => _toggleLiveScopes(studioState, controller),
          onCloseLiveScopes: () => controller.setShowLiveScopes(false),
          isAspectPickerOpen: _isAspectPickerOpen,
          onAspectPickerOpenChanged: (open) =>
              _setAspectPickerOpen(open, studioState, controller),
          dofBadge: dofBadge,
          shutterDeck: resolvedShutterDeck,
          hideFilmStockStrip: hideFilmStockStrip,
          showDeckLensChrome: showDeckLensChrome,
          hideShutterControlDeck: hideShutterControlDeck,
          isFloatingOverlay: isFloatingOverlay,
          isSideCluster: isSideCluster,
          bottomSafeInset: bottomSafeInset,
          restingMetrics: restingMetrics,
        );
    final needsLiveScopesStream =
        studioState.showLiveScopes && !_hasTransientPanelOpen(studioState);
    return RepaintBoundary(
      child: needsLiveScopesStream
          ? Consumer(
              child: shutterDeck,
              builder: (context, ref, child) {
                final latestFrame = ref
                    .watch(
                      filmicStudioControllerProvider.select(
                        FilmicStudioWorkspaceSelectorsX
                            .selectViewfinderLiveScopesFrame,
                      ),
                    )
                    .state
                    .effectiveLiveViewfinderFrame;
                return buildDeckForFrame(latestFrame, child!);
              },
            )
          : buildDeckForFrame(liveFrame, shutterDeck),
    );
  }

  Widget? _buildDofBadge(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) =>
      ViewfinderWorkspaceBuilders.buildDofBadge(
        studioState: studioState,
        controller: controller,
        onOpenManualFocusDial: () => _openManualDials(studioState, controller),
      );

  Widget _buildShutterControlDeckWidget(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required double deckHeight,
    double shutterOuterDiameter = LayoutConstants.shutterButtonOuterDiameter,
    Axis axis = Axis.horizontal,
    bool isPhoneLandscapeDock = false,
  }) =>
      ViewfinderWorkspaceBuilders.buildShutterControlDeckWidget(
        studioState: studioState,
        controller: controller,
        showManualDials: studioState.showManualDials,
        onToggleManualDials: controller.toggleManualDials,
        shutterAnimation: _shutterAnimController,
        rollThumbnailKey: _rollThumbBoxKey,
        inFlightSnappedRecord: _snappedRecord,
        previousCaptureBeforeSnap: _previousCaptureBeforeSnap,
        previousRollCountBeforeSnap: _previousRollCountBeforeSnap,
        deckHeight: deckHeight,
        shutterOuterDiameter: shutterOuterDiameter,
        axis: axis,
        isPhoneLandscapeDock: isPhoneLandscapeDock,
      );
}
