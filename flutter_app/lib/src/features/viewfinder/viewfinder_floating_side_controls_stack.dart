part of 'viewfinder_side_dock_and_banners.dart';

class _FloatingSideControlsStack extends StatefulWidget {
  const _FloatingSideControlsStack({
    required this.constraints,
    required this.studioState,
    required this.liveFrame,
    required this.effectiveAspect,
    required this.showLiveScopes,
    required this.showToolsBar,
    required this.showManualDials,
    this.showFormatSheet = false,
    required this.showSideZoomDock,
    required this.viewfinderBuilder,
    required this.sideShutter,
    required this.sideZoomDock,
    required this.sideControls,
    required this.isPhoneLandscapeDock,
    this.safeInsets = EdgeInsets.zero,
  });

  final BoxConstraints constraints;
  final FilmicStudioState studioState;
  final LiveViewfinderFrame? liveFrame;
  final double effectiveAspect;
  final bool showLiveScopes;
  final bool showToolsBar;
  final bool showManualDials;
  final bool showFormatSheet;
  final bool showSideZoomDock;
  final Widget Function(
    bool externalBelowFrameChrome,
    double overlayBottomInset,
    EdgeInsets overlaySafeInsets,
  )
  viewfinderBuilder;
  final Widget sideShutter;
  final Widget? sideZoomDock;
  final Widget sideControls;
  final bool isPhoneLandscapeDock;
  final EdgeInsets safeInsets;

  @override
  State<_FloatingSideControlsStack> createState() =>
      _FloatingSideControlsStackState();
}

class _FloatingSideControlsStackState
    extends State<_FloatingSideControlsStack> {
  static const double _maxStageOverlayFraction = 0.45;
  static const double _minWidescreenGutterAspect = 1.48;
  static const double _sideShutterDockEstimatedHeight = 324.0;
  static const double _minStandardSensorPortraitAspect = 0.58;
  static const double _maxStandardSensorPortraitAspect = 0.85;
  static const double _minStandardSensorLandscapeAspect = 1.18;
  static const double _maxStandardSensorLandscapeAspect = 1.72;

  /// Normalizes minor per-lens native sensor aspect variations (e.g. `4:3` main
  /// `1.333` vs `1.453` 5× tele vs `1.558` cover selfie) to canonical `4:3` /
  /// `3:4` for HUD rail placement so switching zoom stops never pushes the zoom
  /// rail, shutter dock, or bottom bar across gutter-threshold cliffs.
  static double _normalizeDockReferenceAspect(double aspect) {
    if (aspect >= _minStandardSensorPortraitAspect &&
        aspect <= _maxStandardSensorPortraitAspect) {
      return LayoutConstants.defaultSensorAspectRatio;
    }
    if (aspect >= _minStandardSensorLandscapeAspect &&
        aspect <= _maxStandardSensorLandscapeAspect) {
      return LayoutConstants.defaultSensorLandscapeAspectRatio;
    }
    return aspect;
  }

  /// Live in-flight normalized `(xFrac, bottomFrac)` during an active drag gesture;
  /// committed into [FilmicStudioState.floatingHudPosition] on `onPanEnd`.
  (double, double)? _liveDragPosition;
  bool _isDragging = false;
  bool _isHoveringHandle = false;

  FilmicStudioController? _maybeController(BuildContext context) {
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
            null ||
        context.findAncestorWidgetOfExactType<ProviderScope>() != null) {
      return ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier);
    }
    return null;
  }

  (double, double)? get _effectiveNormalizedPosition =>
      _liveDragPosition ?? widget.studioState.floatingHudPosition;

  void _resetCustomPosition(BuildContext context) {
    if (_liveDragPosition != null ||
        widget.studioState.floatingHudPosition != null ||
        _isDragging) {
      setState(() {
        _liveDragPosition = null;
        _isDragging = false;
      });
      _maybeController(context)?.setFloatingHudPosition(null);
    }
  }

  void _commitDragEnd(BuildContext context) {
    final committed = _liveDragPosition;
    setState(() {
      _isDragging = false;
      if (_maybeController(context) != null) {
        _liveDragPosition = null;
      }
    });
    if (committed != null) {
      _maybeController(context)?.setFloatingHudPosition(committed);
    }
  }

  Widget _buildDragHandle({
    required BuildContext context,
    required double minLeft,
    required double maxLeft,
    required double minBottom,
    required double maxBottom,
    required double currentLeft,
    required double currentBottom,
  }) {
    final gripColor = FilmicColors.silverHalidePrimary.withValues(
      alpha: (_isDragging || _isHoveringHandle)
          ? LayoutConstants.floatingHudDragGripActiveAlpha
          : LayoutConstants.floatingHudDragGripAlpha,
    );
    return Tooltip(
      message: StringConstants.floatingHudDragHandleTooltip,
      waitDuration: const Duration(
        milliseconds: LayoutConstants.tooltipWaitDurationMs,
      ),
      child: MouseRegion(
        cursor: _isDragging
            ? SystemMouseCursors.grabbing
            : SystemMouseCursors.grab,
        onEnter: (_) => setState(() => _isHoveringHandle = true),
        onExit: (_) => setState(() => _isHoveringHandle = false),
        child: GestureDetector(
          key: FilmicViewfinderKeys.viewfinderFloatingHudDragHandle,
          behavior: HitTestBehavior.opaque,
          onDoubleTap: () => _resetCustomPosition(context),
          onPanStart: (_) => setState(() => _isDragging = true),
          onPanUpdate: (details) {
            final spanX = math.max(0.0, maxLeft - minLeft);
            final spanBottom = math.max(0.0, maxBottom - minBottom);
            final nextLeft = (currentLeft + details.delta.dx).clamp(
              minLeft,
              maxLeft,
            );
            final nextBottom = (currentBottom - details.delta.dy).clamp(
              minBottom,
              maxBottom,
            );
            final nextPos = (
              spanX > 0.0 ? (nextLeft - minLeft) / spanX : 0.0,
              spanBottom > 0.0 ? (nextBottom - minBottom) / spanBottom : 0.0,
            );
            if (_liveDragPosition == nextPos) {
              return;
            }
            setState(() {
              _liveDragPosition = nextPos;
            });
          },
          onPanEnd: (_) => _commitDragEnd(context),
          onPanCancel: () => _commitDragEnd(context),
          child: SizedBox(
            height: LayoutConstants.floatingHudDragBarHeight,
            child: Center(
              child: Container(
                width: LayoutConstants.floatingHudDragGripWidth,
                height: LayoutConstants.floatingHudDragGripHeight,
                decoration: BoxDecoration(
                  color: gripColor,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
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
    final viewport = widget.constraints.biggest;
    final stage = StudioStageGeometry.solve(
      viewport,
      sensorPortraitAspect: widget.effectiveAspect,
      sensorLandscapeAspect: widget.effectiveAspect,
    );
    final dockAspect = _normalizeDockReferenceAspect(widget.effectiveAspect);
    final dockStage = dockAspect == widget.effectiveAspect
        ? stage
        : StudioStageGeometry.solve(
            viewport,
            sensorPortraitAspect: dockAspect,
            sensorLandscapeAspect: dockAspect,
          );
    final isLeftSide =
        !widget.isPhoneLandscapeDock &&
        widget.studioState.tabletShutterPlacement ==
            TabletShutterPlacement.leftSide;
    final isRestingCluster =
        !widget.showLiveScopes &&
        !widget.showToolsBar &&
        !widget.showManualDials &&
        !widget.showFormatSheet;
    final rawBaseHeight = ViewfinderBottomDeck.estimateActiveBottomDeckHeight(
      studioState: widget.studioState,
      liveFrame: widget.liveFrame,
      showLiveScopes: widget.showLiveScopes,
      showToolsBar: widget.showToolsBar,
      showManualDials: widget.showManualDials,
      showFormatSheet: widget.showFormatSheet,
      hideFilmStockStrip: false,
      showDeckLensChrome: false,
      shutterBarHeight: 0.0,
      compactGrabber: !widget.isPhoneLandscapeDock,
    );
    const restingHeightDelta =
        (LayoutConstants.topTelemetryPlateHeight -
            LayoutConstants.floatingRestingTelemetryHeight) +
        (LayoutConstants.filmStockStripHeight -
            LayoutConstants.floatingRestingStockStripHeight);
    final baseControlsHeight = isRestingCluster
        ? math.max(0.0, rawBaseHeight - restingHeightDelta)
        : rawBaseHeight;
    final showDragHandle = !widget.isPhoneLandscapeDock;
    final controlsHeight =
        baseControlsHeight +
        (showDragHandle ? LayoutConstants.floatingHudDragBarHeight : 0.0);
    final safeInsets = widget.safeInsets;
    const edgeMargin = LayoutConstants.space12;
    const railGap = LayoutConstants.space8;
    const zoomFrameInset = LayoutConstants.space8;
    const minEdgePad = LayoutConstants.space4;
    const overlappingRailGap = LayoutConstants.space6;
    const zoomSlotW = AppConstants.sideZoomDockSlotWidth;
    const shutterW = ShutterControlDeck.sideDockWidth;
    final leftMargin = edgeMargin + safeInsets.left;
    final rightMargin = edgeMargin + safeInsets.right;
    final topMargin = edgeMargin + safeInsets.top;
    final hasSideZoomDock = widget.sideZoomDock != null;
    final stageLeft = dockStage.sensorStageRect.left;
    final stageRight = dockStage.sensorStageRect.right;
    var shutterLeft = isLeftSide
        ? leftMargin
        : viewport.width - rightMargin - shutterW;
    double? zoomLeft;
    var usesOverlappingRailGap = false;
    if (isLeftSide) {
      final leftGutter = stageLeft - safeInsets.left;
      if (hasSideZoomDock) {
        const pairW = shutterW + zoomSlotW;
        if (leftGutter >= pairW) {
          final spare = leftGutter - pairW;
          shutterLeft = safeInsets.left + spare * 0.5;
          zoomLeft = shutterLeft + shutterW;
        } else if (stageLeft > shutterW + minEdgePad) {
          shutterLeft = safeInsets.left + (leftGutter - shutterW) * 0.5;
          zoomLeft = stageLeft + zoomFrameInset;
        } else {
          zoomLeft = shutterLeft + shutterW + overlappingRailGap;
          usesOverlappingRailGap = true;
        }
      } else if (leftGutter >= shutterW + 2 * minEdgePad) {
        shutterLeft = safeInsets.left + (leftGutter - shutterW) * 0.5;
      }
    } else {
      final rightGutter = viewport.width - safeInsets.right - stageRight;
      if (hasSideZoomDock) {
        const pairW = zoomSlotW + shutterW;
        if (rightGutter >= pairW) {
          final spare = rightGutter - pairW;
          zoomLeft = stageRight + spare * 0.5;
          shutterLeft = zoomLeft + zoomSlotW;
        } else if (rightGutter >= shutterW + 2 * minEdgePad) {
          shutterLeft = stageRight + (rightGutter - shutterW) * 0.5;
          zoomLeft = math.max(
            stageLeft + zoomFrameInset,
            stageRight - zoomFrameInset - zoomSlotW,
          );
        } else {
          zoomLeft = shutterLeft - zoomSlotW - overlappingRailGap;
          usesOverlappingRailGap = true;
        }
      } else if (rightGutter >= shutterW + 2 * minEdgePad) {
        shutterLeft = stageRight + (rightGutter - shutterW) * 0.5;
      }
    }
    final effectiveRailWidth =
        shutterW +
        (widget.showSideZoomDock
            ? zoomSlotW + (usesOverlappingRailGap ? overlappingRailGap : 0.0)
            : 0.0);
    final clearWidth = math.max(
      0.0,
      viewport.width - leftMargin - rightMargin - effectiveRailWidth - railGap,
    );
    final clearLeft = isLeftSide
        ? leftMargin + effectiveRailWidth + railGap
        : leftMargin;
    final oppositeGutterWidth = !isLeftSide
        ? math.max(0.0, dockStage.sensorStageRect.left - leftMargin)
        : math.max(
            0.0,
            viewport.width - dockStage.sensorStageRect.right - rightMargin,
          );
    final isWidescreenViewport =
        viewport.height > 0.0 &&
        (viewport.width / viewport.height) >= _minWidescreenGutterAspect;
    final useOppositeSideGutter =
        isWidescreenViewport &&
        oppositeGutterWidth >=
            LayoutConstants.sideGutterCompactControlsMinWidth +
                LayoutConstants.space4;

    final activeCustomPos = _effectiveNormalizedPosition;
    final isWidePanel =
        widget.showToolsBar || widget.showFormatSheet || widget.showManualDials;
    final clearRight = clearLeft + clearWidth;
    final stageCenterX = stage.sensorStageRect.center.dx;
    final symmetricStageSpan =
        2.0 *
        math.min(
          math.max(0.0, clearRight - stageCenterX),
          math.max(0.0, stageCenterX - clearLeft),
        );
    final double desiredControlsWidth;
    if (isWidePanel) {
      desiredControlsWidth = math.min(
        LayoutConstants.landscapeProToolsCenteredMaxWidth,
        math.max(
          LayoutConstants.landscapeProToolsMinWidth,
          math.min(stage.sensorStageRect.width, symmetricStageSpan),
        ),
      );
    } else if (useOppositeSideGutter &&
        !widget.showLiveScopes &&
        activeCustomPos == null) {
      desiredControlsWidth = math.min(
        LayoutConstants.tabletSideControlsMaxWidth,
        math.max(
          LayoutConstants.sideGutterCompactControlsMinWidth,
          oppositeGutterWidth - LayoutConstants.space4,
        ),
      );
    } else {
      desiredControlsWidth =
          viewport.width > LayoutConstants.tabletMaxViewportWidth
          ? LayoutConstants.desktopSideControlsMaxWidth
          : (isRestingCluster
                ? LayoutConstants.tabletRestingControlsMaxWidth
                : LayoutConstants.tabletSideControlsMaxWidth);
    }
    final controlsWidth = math.min(desiredControlsWidth, clearWidth);
    final minLeft = clearLeft;
    final maxLeft = math.max(clearLeft, clearLeft + clearWidth - controlsWidth);

    final stageBottomGutter = math.max(
      0.0,
      viewport.height - dockStage.sensorStageRect.bottom,
    );
    final minBottom = math.max(
      LayoutConstants.studioFloatingEdgeMargin + safeInsets.bottom,
      stageBottomGutter > LayoutConstants.space4 && !useOppositeSideGutter
          ? stageBottomGutter + LayoutConstants.space8
          : 0.0,
    );
    final maxBottom = math.max(
      minBottom,
      viewport.height - topMargin - controlsHeight,
    );

    final safeAvailHeight = math.max(
      0.0,
      viewport.height - safeInsets.top - safeInsets.bottom,
    );
    final estimatedSideRailBottom =
        safeInsets.top +
        (safeAvailHeight + _sideShutterDockEstimatedHeight) * 0.5;
    final restingControlsTop = viewport.height - minBottom - controlsHeight;
    final clearsSideRailsVertically =
        isRestingCluster &&
        restingControlsTop >= estimatedSideRailBottom + LayoutConstants.space8;
    final centeredMinLeft = clearsSideRailsVertically ? leftMargin : minLeft;
    final centeredMaxLeft = clearsSideRailsVertically
        ? math.max(leftMargin, viewport.width - rightMargin - controlsWidth)
        : maxLeft;

    final isEmptyPlate = widget.liveFrame == null;
    final emptyDockReserve = isEmptyPlate
        ? effectiveRailWidth + railGap + (isLeftSide ? leftMargin : rightMargin)
        : 0.0;
    final hasPillarboxStage = oppositeGutterWidth > LayoutConstants.space24;
    final centerOverStageAtRest =
        !widget.isPhoneLandscapeDock &&
        !useOppositeSideGutter &&
        (isEmptyPlate ||
            isWidescreenViewport ||
            viewport.width > LayoutConstants.tabletMaxViewportWidth ||
            hasPillarboxStage);
    final double smartDefaultLeft;
    if (isEmptyPlate && !useOppositeSideGutter) {
      final plateLeft =
          stage.sensorStageRect.left + (isLeftSide ? emptyDockReserve : 0.0);
      final plateRight =
          stage.sensorStageRect.right - (isLeftSide ? 0.0 : emptyDockReserve);
      smartDefaultLeft = ((plateLeft + plateRight - controlsWidth) * 0.5).clamp(
        minLeft,
        maxLeft,
      );
    } else if (isWidePanel || centerOverStageAtRest) {
      smartDefaultLeft = (stage.sensorStageRect.center.dx - controlsWidth * 0.5)
          .clamp(centeredMinLeft, centeredMaxLeft);
    } else if (useOppositeSideGutter) {
      smartDefaultLeft = !isLeftSide ? minLeft : maxLeft;
    } else {
      smartDefaultLeft = isLeftSide ? minLeft : maxLeft;
    }

    final double controlsLeft = activeCustomPos != null
        ? (minLeft + (maxLeft - minLeft) * activeCustomPos.$1).clamp(
            minLeft,
            maxLeft,
          )
        : smartDefaultLeft;
    final double controlsBottom = activeCustomPos != null
        ? (minBottom + (maxBottom - minBottom) * activeCustomPos.$2).clamp(
            minBottom,
            maxBottom,
          )
        : minBottom;
    final controlsTop = math.max(
      topMargin,
      viewport.height - controlsBottom - controlsHeight,
    );
    final controlsRect = Rect.fromLTWH(
      controlsLeft,
      controlsTop,
      controlsWidth,
      math.max(0.0, viewport.height - controlsBottom - controlsTop),
    );
    final double overlapBottom = stage.sensorStageRect.overlaps(controlsRect)
        ? (stage.sensorStageRect.bottom - controlsTop + LayoutConstants.space8)
              .clamp(
                0.0,
                stage.sensorStageRect.height * _maxStageOverlayFraction,
              )
              .toDouble()
        : 0.0;

    final maxAvailableHeight = math.max(
      0.0,
      viewport.height - controlsBottom - topMargin,
    );
    final baseSideControls = SizedBox(
      width: controlsWidth,
      child: widget.sideControls,
    );
    final scopedControls = showDragHandle
        ? ViewfinderFloatingDragHandleScope(
            dragHandle: _buildDragHandle(
              context: context,
              minLeft: minLeft,
              maxLeft: maxLeft,
              minBottom: minBottom,
              maxBottom: maxBottom,
              currentLeft: controlsLeft,
              currentBottom: controlsBottom,
            ),
            child: baseSideControls,
          )
        : baseSideControls;
    final controlsBody = controlsHeight > maxAvailableHeight
        ? ConstrainedBox(
            constraints: BoxConstraints(maxHeight: maxAvailableHeight),
            child: SingleChildScrollView(
              physics: const BouncingScrollPhysics(),
              child: scopedControls,
            ),
          )
        : scopedControls;

    final scrollableShutter = SingleChildScrollView(
      clipBehavior: Clip.none,
      physics: const BouncingScrollPhysics(),
      child: widget.sideShutter,
    );
    final Widget? scrollableZoom = widget.sideZoomDock == null
        ? null
        : SingleChildScrollView(
            physics: const BouncingScrollPhysics(),
            child: widget.sideZoomDock,
          );

    final overlaySafeInsets = EdgeInsets.only(
      left: math.max(
        isLeftSide ? emptyDockReserve : 0.0,
        safeInsets.left - stage.sensorStageRect.left,
      ),
      top: math.max(0.0, safeInsets.top - stage.sensorStageRect.top),
      right: math.max(
        isLeftSide ? 0.0 : emptyDockReserve,
        safeInsets.right - (viewport.width - stage.sensorStageRect.right),
      ),
      bottom: math.max(
        0.0,
        safeInsets.bottom - (viewport.height - stage.sensorStageRect.bottom),
      ),
    );

    final zoomOverlapsStage =
        zoomLeft != null &&
        zoomLeft < stageRight - 1.0 &&
        zoomLeft + zoomSlotW > stageLeft + 1.0;
    final shutterOverlapsStage =
        shutterLeft < stageRight - 1.0 &&
        shutterLeft + shutterW > stageLeft + 1.0;
    final estimatedSideRailTop =
        safeInsets.top +
        (safeAvailHeight - _sideShutterDockEstimatedHeight) * 0.5;
    final sideDockOcclusion = shutterOverlapsStage
        ? ViewfinderSideOverlayOcclusion(
            leftInset: isLeftSide
                ? (shutterLeft + shutterW - stage.sensorStageRect.left)
                      .clamp(0.0, stage.sensorStageRect.width)
                      .toDouble()
                : 0.0,
            rightInset: !isLeftSide
                ? (stage.sensorStageRect.right - shutterLeft)
                      .clamp(0.0, stage.sensorStageRect.width)
                      .toDouble()
                : 0.0,
            bandTop: estimatedSideRailTop - stage.sensorStageRect.top,
            bandBottom: estimatedSideRailBottom - stage.sensorStageRect.top,
          )
        : ViewfinderSideOverlayOcclusion.none;

    final double railSafeLeft = isLeftSide && !clearsSideRailsVertically
        ? math.max(
            leftMargin,
            (zoomLeft != null ? zoomLeft + zoomSlotW : shutterLeft + shutterW) +
                railGap,
          )
        : leftMargin;
    final double railSafeRight = !isLeftSide && !clearsSideRailsVertically
        ? math.min(
            viewport.width - rightMargin,
            (zoomLeft ?? shutterLeft) - railGap,
          )
        : viewport.width - rightMargin;
    final railSafeWidth = math.max(0.0, railSafeRight - railSafeLeft);
    final resolvedControlsWidth = math.min(controlsWidth, railSafeWidth);
    final resolvedControlsLeft = controlsLeft
        .clamp(
          railSafeLeft,
          math.max(railSafeLeft, railSafeRight - resolvedControlsWidth),
        )
        .toDouble();

    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        Positioned.fromRect(
          rect: stage.sensorStageRect,
          child: ViewfinderSideOverlayOcclusionScope(
            occlusion: sideDockOcclusion,
            child: widget.viewfinderBuilder(
              widget.showSideZoomDock,
              overlapBottom,
              overlaySafeInsets,
            ),
          ),
        ),
        Positioned(
          left: resolvedControlsLeft,
          width: resolvedControlsWidth,
          bottom: controlsBottom,
          child: controlsBody,
        ),
        if (scrollableZoom != null && zoomLeft != null)
          Positioned(
            top: safeInsets.top,
            bottom: safeInsets.bottom,
            left: zoomLeft,
            child: Center(
              child: zoomOverlapsStage
                  ? FilmicFrostedOverlaySurface(
                      surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
                      useBlur: false,
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      child: scrollableZoom,
                    )
                  : scrollableZoom,
            ),
          ),
        Positioned(
          top: safeInsets.top,
          bottom: safeInsets.bottom,
          left: shutterLeft,
          child: Center(
            child: ViewfinderSideShutterSurfaceScope(
              overlapsLiveImage: shutterOverlapsStage,
              child: scrollableShutter,
            ),
          ),
        ),
      ],
    );
  }
}
