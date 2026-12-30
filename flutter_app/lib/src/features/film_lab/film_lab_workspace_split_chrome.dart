part of 'film_lab_workspace.dart';

extension _FilmLabWorkspaceSplitChromeX on _FilmLabWorkspaceState {
  static const double _sideDockSurfaceLiftAlpha = 0.24;

  Widget _buildSideDockTonalSeparation({
    required bool isLeftDocked,
    required Widget child,
    double cornerRadius = LayoutConstants.frostedOverlayCardRadius,
    bool isOverlay = false,
  }) {
    return CustomPaint(
      foregroundPainter: _SideDockSeamEdgePainter(
        isLeftDocked: isLeftDocked,
        cornerRadius: cornerRadius,
      ),
      child: isOverlay
          ? child
          : DecoratedBox(
              decoration: BoxDecoration(
                color: FilmicColors.vulcaniteSurface.withValues(
                  alpha: _sideDockSurfaceLiftAlpha,
                ),
              ),
              child: child,
            ),
    );
  }

  /// Half-open horizontal tabletop layout for Film Lab: live/photo preview
  /// stays strictly above the fold crease while tuning controls sit below it.
  Widget _buildTabletopLayout(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required BoxConstraints studioConstraints,
    required Rect horizontalCrease,
    required EdgeInsets safeInsets,
    required int sidewaysQuarterTurns,
  }) {
    if (_isChromeHidden) {
      return KeyedSubtree(
        key: FilmicFilmLabKeys.filmLabTabletopLayout,
        child: _buildPreviewConsumer(
          controller,
          sidewaysQuarterTurns: sidewaysQuarterTurns,
          centerPreviewInStage: true,
        ),
      );
    }
    final upperHeight = horizontalCrease.top.clamp(
      0.0,
      studioConstraints.maxHeight,
    );
    final creaseGap = math.max(
      horizontalCrease.height,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final lowerHeight = math.max(
      0.0,
      studioConstraints.maxHeight - upperHeight - creaseGap,
    );
    return Column(
      key: FilmicFilmLabKeys.filmLabTabletopLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          height: upperHeight,
          child: _buildPreviewConsumer(
            controller,
            sidewaysQuarterTurns: sidewaysQuarterTurns,
            centerPreviewInStage: true,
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
                bottom: safeInsets.bottom,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  if (_buildDockedVideoTimelineIfActive(studioState, controller)
                      case final Widget videoTimeline)
                    videoTimeline
                  else
                    const SizedBox(height: LayoutConstants.space8),
                  Expanded(
                    child: _buildScrollableControlsArea(
                      studioState,
                      controller,
                    ),
                  ),
                  if (_showsPinnedStocksDock(studioState))
                    _buildPinnedStocksDock(studioState, controller),
                  _buildChromeFooterBars(studioState, controller),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }

  /// Half-open vertical book layout for Film Lab: preview occupies the left
  /// pane and grading controls occupy the right pane, clearing the fold crease.
  Widget _buildBookLayout(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required BoxConstraints studioConstraints,
    required Rect verticalCrease,
    required EdgeInsets safeInsets,
    required int sidewaysQuarterTurns,
  }) {
    if (_isChromeHidden) {
      return KeyedSubtree(
        key: FilmicFilmLabKeys.filmLabBookLayout,
        child: _buildPreviewConsumer(
          controller,
          sidewaysQuarterTurns: sidewaysQuarterTurns,
          centerPreviewInStage: true,
        ),
      );
    }
    final defaultLeftWidth = verticalCrease.left.clamp(
      0.0,
      studioConstraints.maxWidth,
    );
    final creaseGap = math.max(
      verticalCrease.width,
      LayoutConstants.foldableHingeDividerMinThickness,
    );
    final availableForPanes = math.max(
      0.0,
      studioConstraints.maxWidth - creaseGap,
    );
    final defaultRightWidth = math.max(
      0.0,
      availableForPanes - defaultLeftWidth,
    );
    final minControlsWidth = math.min(
      defaultRightWidth,
      math.max(
        LayoutConstants.filmLabSideDockMinWidth,
        availableForPanes * LayoutConstants.filmLabBookMinPaneFraction,
      ),
    );
    final maxControlsWidth = math.max(
      defaultRightWidth,
      math.min(
        LayoutConstants.filmLabSideDockMaxWidth,
        availableForPanes * LayoutConstants.filmLabBookMaxControlsFraction,
      ),
    );
    final rightWidth = _bookControlsWidthOverride == null
        ? defaultRightWidth
        : _bookControlsWidthOverride!.clamp(minControlsWidth, maxControlsWidth);
    final leftWidth = math.max(0.0, availableForPanes - rightWidth);
    final pillAlpha = _isResizingSideDock
        ? LayoutConstants.filmLabSideDockResizePillActiveAlpha
        : LayoutConstants.deckPanelGrabberAlpha;
    final bookResizeHandle = Semantics(
      container: true,
      button: true,
      label: S92UiPolishStrings.filmLabResizeHandleSemantics,
      excludeSemantics: true,
      onLongPress: () {
        if (_bookControlsWidthOverride != null) {
          unawaited(FilmicHapticService.instance.triggerDetent());
          _mutateFilmLabState(() => _bookControlsWidthOverride = null);
        }
      },
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeLeftRight,
        child: GestureDetector(
          key: S92UiPolishKeys.filmLabBookResizeHandle,
          behavior: HitTestBehavior.opaque,
          onDoubleTap: () {
            if (_bookControlsWidthOverride != null) {
              unawaited(FilmicHapticService.instance.triggerDetent());
              _mutateFilmLabState(() => _bookControlsWidthOverride = null);
            }
          },
          onLongPress: () {
            if (_bookControlsWidthOverride != null) {
              unawaited(FilmicHapticService.instance.triggerDetent());
              _mutateFilmLabState(() => _bookControlsWidthOverride = null);
            }
          },
          onHorizontalDragStart: _onSideDockResizeDragStart,
          onHorizontalDragUpdate: (details) {
            final liveRightWidth = _bookControlsWidthOverride == null
                ? defaultRightWidth
                : _bookControlsWidthOverride!.clamp(
                    minControlsWidth,
                    maxControlsWidth,
                  );
            final next = (liveRightWidth - details.delta.dx).clamp(
              minControlsWidth,
              maxControlsWidth,
            );
            if (next != _bookControlsWidthOverride) {
              _mutateFilmLabState(() => _bookControlsWidthOverride = next);
            }
          },
          onHorizontalDragEnd: (_) {
            final cur = _bookControlsWidthOverride;
            final snappedToCrease =
                cur != null &&
                (cur - defaultRightWidth).abs() <=
                    LayoutConstants.filmLabBookCreaseSnapTolerance;
            if (snappedToCrease) {
              unawaited(FilmicHapticService.instance.triggerDetent());
            }
            _mutateFilmLabState(() {
              _isResizingSideDock = false;
              if (snappedToCrease) {
                _bookControlsWidthOverride = null;
              }
            });
          },
          onHorizontalDragCancel: () {
            if (_isResizingSideDock) {
              _mutateFilmLabState(() => _isResizingSideDock = false);
            }
          },
          child: SizedBox(
            width: LayoutConstants.space12,
            child: Align(
              alignment: Alignment.centerLeft,
              child: Padding(
                padding: const EdgeInsets.only(left: LayoutConstants.space4),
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
    return Row(
      key: FilmicFilmLabKeys.filmLabBookLayout,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          width: leftWidth,
          child: _buildPreviewConsumer(
            controller,
            sidewaysQuarterTurns: sidewaysQuarterTurns,
            centerPreviewInStage: true,
          ),
        ),
        SizedBox(width: creaseGap),
        SizedBox(
          width: rightWidth,
          child: ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: _buildSideDockTonalSeparation(
              isLeftDocked: false,
              cornerRadius: 0.0,
              child: Padding(
                padding: EdgeInsets.only(
                  top: safeInsets.top,
                  right: safeInsets.right,
                  bottom: safeInsets.bottom,
                ),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: <Widget>[
                    bookResizeHandle,
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          if (_buildDockedVideoTimelineIfActive(
                                studioState,
                                controller,
                              )
                              case final Widget videoTimeline)
                            videoTimeline
                          else
                            const SizedBox(height: LayoutConstants.space8),
                          Expanded(
                            child: _buildScrollableControlsArea(
                              studioState,
                              controller,
                            ),
                          ),
                          if (_showsPinnedStocksDock(studioState))
                            _buildPinnedStocksDock(studioState, controller),
                          _buildChromeFooterBars(
                            studioState,
                            controller,
                            dismissPlacement:
                                FilmLabDismissPlacement.trailingCollapseRight,
                            horizontalSideDockLeft: false,
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// Paints a crisp hairline specular catch-light strictly along the inner
/// rounded seam of the unfolded/desktop side dock (top arc -> vertical edge ->
/// bottom arc), fading gently at the top and bottom horizontal tangents.
class _SideDockSeamEdgePainter extends CustomPainter {
  const _SideDockSeamEdgePainter({
    required this.isLeftDocked,
    required this.cornerRadius,
  });

  static const double _seamStrokeWidth = 0.75;
  static const double _seamPeakAlpha = 0.085;
  static const double _quarterTurnRadians = math.pi * 0.5;
  static const List<double> _verticalFadeStops = <double>[0.0, 0.04, 0.96, 1.0];

  final bool isLeftDocked;
  final double cornerRadius;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final inset = _seamStrokeWidth * 0.5;
    final maxRadius = math.min(
      size.width - inset,
      math.max(0.0, (size.height - _seamStrokeWidth) * 0.5),
    );
    final radius = cornerRadius.clamp(0.0, maxRadius);
    final path = Path();
    if (isLeftDocked) {
      final edgeX = size.width - inset;
      path.moveTo(edgeX - radius, inset);
      if (radius > 0.0) {
        path.arcTo(
          Rect.fromCircle(
            center: Offset(edgeX - radius, inset + radius),
            radius: radius,
          ),
          -_quarterTurnRadians,
          _quarterTurnRadians,
          false,
        );
      }
      path.lineTo(edgeX, size.height - inset - radius);
      if (radius > 0.0) {
        path.arcTo(
          Rect.fromCircle(
            center: Offset(edgeX - radius, size.height - inset - radius),
            radius: radius,
          ),
          0.0,
          _quarterTurnRadians,
          false,
        );
      }
    } else {
      final edgeX = inset;
      path.moveTo(edgeX + radius, inset);
      if (radius > 0.0) {
        path.arcTo(
          Rect.fromCircle(
            center: Offset(edgeX + radius, inset + radius),
            radius: radius,
          ),
          -_quarterTurnRadians,
          -_quarterTurnRadians,
          false,
        );
      }
      path.lineTo(edgeX, size.height - inset - radius);
      if (radius > 0.0) {
        path.arcTo(
          Rect.fromCircle(
            center: Offset(edgeX + radius, size.height - inset - radius),
            radius: radius,
          ),
          math.pi,
          -_quarterTurnRadians,
          false,
        );
      }
    }
    final edgeColor = FilmicColors.silverHalidePrimary;
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = _seamStrokeWidth
      ..strokeCap = StrokeCap.round
      ..isAntiAlias = true
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        stops: _verticalFadeStops,
        colors: <Color>[
          edgeColor.withValues(alpha: 0.0),
          edgeColor.withValues(alpha: _seamPeakAlpha),
          edgeColor.withValues(alpha: _seamPeakAlpha),
          edgeColor.withValues(alpha: 0.0),
        ],
      ).createShader(Offset.zero & size);
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_SideDockSeamEdgePainter oldDelegate) =>
      oldDelegate.isLeftDocked != isLeftDocked ||
      oldDelegate.cornerRadius != cornerRadius;
}
