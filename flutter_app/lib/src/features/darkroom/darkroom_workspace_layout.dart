part of 'darkroom_workspace.dart';

extension _DarkroomWorkspaceLayoutX on _DarkroomWorkspaceState {
  static const double _embeddedTransportRowHeight = kMinInteractiveDimension;
  static const double _embeddedBannerRowHeight =
      LayoutConstants.minTouchTargetSize;

  Widget? _buildEmbeddedTopRows({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required VideoRollItem? videoClip,
    required bool showVideoDevelopBadge,
    required bool showIntegratedTransport,
  }) {
    final quickUndoBanner = studioState.quickUndoBanner;
    final videoDevelopProgress = videoClip?.developProgress;
    final renderDevelopBadge =
        showVideoDevelopBadge && videoDevelopProgress != null;
    if (quickUndoBanner == null &&
        !renderDevelopBadge &&
        !showIntegratedTransport) {
      return null;
    }
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (quickUndoBanner != null)
          DarkroomQuickUndoBanner(
            banner: quickUndoBanner,
            embeddedInSheet: true,
            onUndo: () => unawaited(controller.undoLastQuickAction()),
            onDismiss: controller.dismissQuickUndoBanner,
          ),
        if (renderDevelopBadge)
          DarkroomVideoDevelopingBadge(
            progress: videoDevelopProgress,
            embeddedInSheet: true,
          ),
        if (showIntegratedTransport)
          ListenableBuilder(
            listenable: _videoTransportBridge,
            builder: (context, _) =>
                _videoTransportBridge.buildTransportRow() ??
                const SizedBox.shrink(),
          ),
      ],
    );
  }

  Widget _buildStudioLayout({
    required BoxConstraints studioConstraints,
    required EdgeInsets safeInsets,
    required DisplayPosture displayPosture,
    required int sidewaysQuarterTurns,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required RollItem? selection,
    required DarkroomActiveDrawer activeDrawer,
    required Widget infoInspectorColumn,
  }) {
    _lastDarkroomViewportSize = Size(
      studioConstraints.maxWidth,
      studioConstraints.maxHeight,
    );
    final hasFoldableSplit =
        displayPosture.resolveFoldLayoutMode(studioConstraints.biggest) !=
        DisplayFoldLayoutMode.standard;
    final isLandscapeStudio =
        !hasFoldableSplit &&
        StudioLayoutGeometry.isLandscapeStudio(studioConstraints);
    _lastDarkroomIsLandscape = isLandscapeStudio;
    final isCompactLandscape = StudioLayoutGeometry.isCompactLandscape(
      studioConstraints,
    );
    final sideDockWidth = StudioLayoutGeometry.resolveSideDockWidth(
      studioConstraints.maxWidth,
    );
    final selectedVideo = selection is VideoRollItem ? selection : null;
    final hasLandscapeTransport =
        selectedVideo != null &&
        (!selectedVideo.isLogOnly ||
            selectedVideo.fileStatus == VideoClipFileStatus.recorded);
    final hasLandscapeDevelopBadge = selectedVideo?.developProgress != null;
    final landscapeDockedBarHeight =
        LayoutConstants.darkroomExifBarHeight +
        safeInsets.bottom +
        (hasLandscapeTransport ? _embeddedTransportRowHeight : 0.0) +
        (hasLandscapeDevelopBadge ? _embeddedBannerRowHeight : 0.0) +
        (studioState.quickUndoBanner != null ? _embeddedBannerRowHeight : 0.0);
    final landscapeBottomBarClearance =
        landscapeDockedBarHeight + LayoutConstants.space8;
    final portraitBottomBarClearance =
        LayoutConstants.darkroomExifBarHeight +
        LayoutConstants.contactSheetHeight +
        safeInsets.bottom;
    final videoBottomClearance = _isChromeHidden || hasFoldableSplit
        ? 0.0
        : (isLandscapeStudio
              ? landscapeBottomBarClearance
              : portraitBottomBarClearance);
    final hasRollItems =
        studioState.unifiedRollItems.isNotEmpty ||
        studioState.damagedRollEntries.isNotEmpty;
    final showRightContactRail =
        isLandscapeStudio &&
        hasRollItems &&
        activeDrawer.keepsLandscapeContactRailVisible;
    final rightRailClearance =
        (showRightContactRail
            ? AppConstants.contactSheetVerticalRailWidth +
                  2 * LayoutConstants.studioFloatingEdgeMargin
            : LayoutConstants.studioFloatingEdgeMargin) +
        safeInsets.right;
    final photoRightDrawerClearance =
        isLandscapeStudio && activeDrawer.isTallInspector && !_isChromeHidden
        ? sideDockWidth +
              safeInsets.right +
              2 * LayoutConstants.studioFloatingEdgeMargin
        : 0.0;
    final videoRightRailClearance = showRightContactRail && !_isChromeHidden
        ? rightRailClearance
        : 0.0;
    final previewArea = DarkroomVideoOverlayScope(
      suppressCenterPlayOverlay:
          (!isLandscapeStudio &&
              !hasFoldableSplit &&
              activeDrawer != DarkroomActiveDrawer.none) ||
          _openPopupMenuCount > 0,
      suppressTopDevelopingBadge: true,
      child: IgnorePointer(
        ignoring: _openPopupMenuCount > 0,
        child: _buildSelectionPreview(
          studioState,
          controller,
          selection,
          activeDrawer: activeDrawer,
          isCompactLandscape: isCompactLandscape,
          videoBottomClearance: videoBottomClearance,
          videoRightClearance: videoRightRailClearance,
          photoRightClearance: photoRightDrawerClearance,
          centerInAvailableBounds: hasFoldableSplit,
          videoTransportBridge: _videoTransportBridge,
          viewportQuarterTurns: sidewaysQuarterTurns,
        ),
      ),
    );
    final defaultInfoSheetHeight =
        (studioConstraints.maxHeight *
                LayoutConstants.darkroomInfoSheetHeightFactor)
            .clamp(
              LayoutConstants.darkroomInfoSheetMinHeight,
              LayoutConstants.darkroomInfoSheetMaxHeight,
            );
    final expandedInfoCap = math.max(
      defaultInfoSheetHeight,
      studioConstraints.maxHeight -
          portraitBottomBarClearance -
          safeInsets.top -
          LayoutConstants.sheetExpandedTopClearance,
    );
    final maxExpandedInfoHeight = math.max(
      defaultInfoSheetHeight,
      math.min(
        expandedInfoCap,
        studioConstraints.maxHeight *
            LayoutConstants.darkroomInfoExpandedHeightFactor,
      ),
    );
    final infoExpandTravelPx = math.max(
      1.0,
      maxExpandedInfoHeight - defaultInfoSheetHeight,
    );
    final maxInfoSheetHeight =
        defaultInfoSheetHeight +
        infoExpandTravelPx * _infoSheetExpandFraction.clamp(0.0, 1.0);
    final exifBar = _buildExifAndActionsBar(
      studioState,
      controller,
      selection,
      activeDrawer: activeDrawer,
      isCompactLandscape: isCompactLandscape,
    );
    if (isLandscapeStudio) {
      return _buildLandscapeStudioLayout(
        studioConstraints: studioConstraints,
        safeInsets: safeInsets,
        studioState: studioState,
        controller: controller,
        selection: selection,
        activeDrawer: activeDrawer,
        infoInspectorColumn: infoInspectorColumn,
        previewArea: previewArea,
        exifBar: exifBar,
        showRightContactRail: showRightContactRail,
        rightRailClearance: rightRailClearance,
        sideDockWidth: sideDockWidth,
        landscapeBottomBarClearance: landscapeBottomBarClearance,
      );
    }

    return _buildPortraitStudioLayout(
      studioConstraints: studioConstraints,
      safeInsets: safeInsets,
      displayPosture: displayPosture,
      hasFoldableSplit: hasFoldableSplit,
      studioState: studioState,
      controller: controller,
      selection: selection,
      activeDrawer: activeDrawer,
      infoInspectorColumn: infoInspectorColumn,
      previewArea: previewArea,
      exifBar: exifBar,
      maxInfoSheetHeight: maxInfoSheetHeight,
      infoExpandTravelPx: infoExpandTravelPx,
    );
  }

  Widget _buildLandscapeStudioLayout({
    required BoxConstraints studioConstraints,
    required EdgeInsets safeInsets,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required RollItem? selection,
    required DarkroomActiveDrawer activeDrawer,
    required Widget infoInspectorColumn,
    required Widget previewArea,
    required Widget exifBar,
    required bool showRightContactRail,
    required double rightRailClearance,
    required double sideDockWidth,
    required double landscapeBottomBarClearance,
  }) {
    final maxInspectorHeight =
        studioConstraints.maxHeight -
        landscapeBottomBarClearance -
        safeInsets.top -
        LayoutConstants.studioFloatingEdgeMargin -
        LayoutConstants.space6;

    final floatingPillsRightClearance = activeDrawer.isTallInspector
        ? rightRailClearance + sideDockWidth + LayoutConstants.space8
        : rightRailClearance;

    final videoClip = selection is VideoRollItem ? selection : null;
    final landscapeTopRows = _buildEmbeddedTopRows(
      studioState: studioState,
      controller: controller,
      videoClip: videoClip,
      showVideoDevelopBadge: true,
      showIntegratedTransport: videoClip != null,
    );

    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        Positioned.fill(
          child: _isChromeHidden
              ? previewArea
              : Padding(
                  padding: EdgeInsets.only(top: safeInsets.top),
                  child: previewArea,
                ),
        ),
        if (showRightContactRail)
          Positioned(
            top: safeInsets.top + LayoutConstants.studioFloatingEdgeMargin,
            right: safeInsets.right + LayoutConstants.studioFloatingEdgeMargin,
            bottom: landscapeBottomBarClearance,
            child: FilmicAnimatedStudioChrome(
              isHidden: _isChromeHidden,
              hiddenSlideOffset: const Offset(
                LayoutConstants.studioChromeSlideFraction,
                0.0,
              ),
              child: Align(
                alignment: Alignment.centerRight,
                child: DarkroomFloatingContactRail(
                  studioState: studioState,
                  maxAvailableHeight: maxInspectorHeight,
                  contactSheetBuilder: (boundedHeight) =>
                      _buildContactSheetSection(
                        studioState,
                        controller,
                        activeDrawer: activeDrawer,
                        scrollDirection: Axis.vertical,
                        explicitExtent:
                            AppConstants.contactSheetVerticalRailWidth,
                        explicitCrossAxisExtent: boundedHeight,
                        transparentSurface: true,
                      ),
                ),
              ),
            ),
          ),
        if (activeDrawer != DarkroomActiveDrawer.none)
          DarkroomLandscapeFloatingDrawer(
            activeDrawer: activeDrawer,
            isChromeHidden: _isChromeHidden,
            studioState: studioState,
            controller: controller,
            sideDockWidth: sideDockWidth,
            maxInspectorHeight: maxInspectorHeight,
            rightRailClearance: rightRailClearance,
            bottomClearance: landscapeBottomBarClearance,
            infoInspectorColumn: infoInspectorColumn,
            compositeBarBuilder: () =>
                _buildCompositeBar(studioState, controller, activeDrawer),
            onCloseDrawer: _closeActiveDrawer,
            safeInsets: safeInsets,
            onTogglePhotoFrame:
                selection is PhotoRollItem &&
                    !selection.photo.isDeveloping &&
                    !selection.photo.isRawOnly
                ? () => _toggleDrawer(
                    DarkroomActiveDrawer.photoFrame,
                    currentEffective: activeDrawer,
                  )
                : null,
          ),
        Positioned(
          left: safeInsets.left + LayoutConstants.studioFloatingEdgeMargin,
          right: floatingPillsRightClearance,
          bottom:
              landscapeBottomBarClearance +
              (activeDrawer == DarkroomActiveDrawer.filmRoll
                  ? LayoutConstants.darkroomFilmRollDrawerHeight +
                        LayoutConstants.space8
                  : (activeDrawer != DarkroomActiveDrawer.none &&
                            !activeDrawer.isTallInspector
                        ? LayoutConstants.darkroomCompositeBarHeight +
                              LayoutConstants.space12
                        : 0.0)) -
              LayoutConstants.space8,
          child: FilmicAnimatedStudioChrome(
            isHidden: _isChromeHidden,
            child: DarkroomFloatingStagePillsColumn(
              studioState: studioState,
              controller: controller,
              selection: selection,
              activeDrawer: activeDrawer,
              isChromeHidden: _isChromeHidden,
              alignQuickUndoEnd: true,
              omitQuickUndoBanner: true,
            ),
          ),
        ),
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom: 0.0,
          child: FilmicAnimatedStudioChrome(
            isHidden: _isChromeHidden,
            child: FilmicFrostedOverlaySurface(
              borderRadius: const BorderRadius.vertical(
                top: Radius.circular(
                  LayoutConstants.frostedOverlayCompactRadius,
                ),
              ),
              child: Padding(
                padding: EdgeInsets.only(
                  left: safeInsets.left,
                  right: safeInsets.right,
                  bottom: safeInsets.bottom,
                ),
                child: landscapeTopRows != null
                    ? Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[landscapeTopRows, exifBar],
                      )
                    : exifBar,
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildPortraitStudioLayout({
    required BoxConstraints studioConstraints,
    required EdgeInsets safeInsets,
    required DisplayPosture displayPosture,
    required bool hasFoldableSplit,
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required RollItem? selection,
    required DarkroomActiveDrawer activeDrawer,
    required Widget infoInspectorColumn,
    required Widget previewArea,
    required Widget exifBar,
    required double maxInfoSheetHeight,
    required double infoExpandTravelPx,
  }) {
    final videoClip = selection is VideoRollItem ? selection : null;
    final noOpenDrawer = activeDrawer == DarkroomActiveDrawer.none;
    final integratedTopRows = _buildEmbeddedTopRows(
      studioState: studioState,
      controller: controller,
      videoClip: videoClip,
      showVideoDevelopBadge: noOpenDrawer || hasFoldableSplit,
      showIntegratedTransport:
          videoClip != null && (noOpenDrawer || hasFoldableSplit),
    );
    final portraitBottomStack = DarkroomPortraitFrostedBottomStack(
      topIntegratedRows: integratedTopRows,
      bottomSafeInset: safeInsets.bottom,
      collapsibleDrawers: DarkroomBottomCollapsibleDrawers(
        outerConstraints: studioConstraints,
        maxInfoSheetHeight: maxInfoSheetHeight,
        infoExpandFraction: _infoSheetExpandFraction,
        infoExpandTravelPx: infoExpandTravelPx,
        onInfoExpandFractionChanged: (next) {
          final clamped = next.clamp(0.0, 1.0);
          if (clamped == _infoSheetExpandFraction) {
            return;
          }
          final crossedDetent =
              (_infoSheetExpandFraction == 0.0 && clamped == 1.0) ||
              (_infoSheetExpandFraction == 1.0 && clamped == 0.0);
          _setInfoSheetExpandFraction(clamped);
          if (crossedDetent) {
            unawaited(FilmicHapticService.instance.triggerDetent());
          }
        },
        studioState: studioState,
        controller: controller,
        infoInspectorColumn: infoInspectorColumn,
        activeDrawer: activeDrawer,
        onCloseDrawer: () {
          _infoSheetExpandFraction = 0.0;
          _closeActiveDrawer();
        },
        compositeBarBuilder: () =>
            _buildCompositeBar(studioState, controller, activeDrawer),
        onTogglePhotoFrame:
            selection is PhotoRollItem &&
                !selection.photo.isDeveloping &&
                !selection.photo.isRawOnly
            ? () => _toggleDrawer(
                DarkroomActiveDrawer.photoFrame,
                currentEffective: activeDrawer,
              )
            : null,
      ),
      exifAndActionsBar: exifBar,
      horizontalContactSheet: _buildContactSheetSection(
        studioState,
        controller,
        activeDrawer: activeDrawer,
        scrollDirection: Axis.horizontal,
        transparentSurface: true,
      ),
    );
    final floatingPills = DarkroomFloatingStagePillsColumn(
      studioState: studioState,
      controller: controller,
      selection: selection,
      activeDrawer: activeDrawer,
      isChromeHidden: _isChromeHidden,
      omitQuickUndoBanner: true,
    );
    final foldableSplit = buildDarkroomFoldableSplitIfActive(
      studioConstraints: studioConstraints,
      displayPosture: displayPosture,
      safeInsets: safeInsets,
      isChromeHidden: _isChromeHidden,
      hasOpenDrawer: !noOpenDrawer,
      previewArea: previewArea,
      floatingPills: floatingPills,
      bottomControls: portraitBottomStack,
    );
    if (foldableSplit != null) {
      return foldableSplit;
    }
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        Positioned.fill(
          child: _isChromeHidden
              ? previewArea
              : Padding(
                  padding: EdgeInsets.only(top: safeInsets.top),
                  child: previewArea,
                ),
        ),
        Positioned(
          left: 0.0,
          right: 0.0,
          bottom: 0.0,
          child: FilmicAnimatedStudioChrome(
            isHidden: _isChromeHidden,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[floatingPills, portraitBottomStack],
            ),
          ),
        ),
      ],
    );
  }
}
