part of 'film_lab_workspace.dart';

/// Strongly-typed resolved Film Lab `(?)` concept-guide input pairing optional
/// ungraded bytes with whether those bytes came from the live viewfinder frame.
@immutable
class FilmLabConceptPreviewInput {
  const FilmLabConceptPreviewInput({this.bytes, this.isLiveFrame = false});

  final Uint8List? bytes;
  final bool isLiveFrame;
}

/// Resolves ungraded preview bytes and source origin for Film Lab `(?)`
/// concept guides.
///
/// When grading a selected photo or video, returns empty (neutral reference
/// scene) whenever the active asset is already graded or lacks ungraded bytes,
/// never leaking an unrelated live viewfinder frame or another photo from the
/// captured roll.
FilmLabConceptPreviewInput resolveFilmLabConceptPreviewSource({
  required FilmicStudioState studioState,
  required Uint8List? analysisSourceBytes,
  required bool analysisSourceAlreadyGraded,
}) {
  if (studioState.filmLabGradesSelectedPhoto) {
    if (analysisSourceAlreadyGraded) {
      return const FilmLabConceptPreviewInput();
    }
    return (analysisSourceBytes != null && analysisSourceBytes.isNotEmpty)
        ? FilmLabConceptPreviewInput(bytes: analysisSourceBytes)
        : const FilmLabConceptPreviewInput();
  }
  final liveFrame = studioState.effectiveLiveViewfinderFrame;
  final liveUngraded = liveFrame?.ungradedBmpBytes;
  if (liveUngraded != null &&
      liveUngraded.isNotEmpty &&
      !identical(liveUngraded, liveFrame?.gradedBmpBytes)) {
    return FilmLabConceptPreviewInput(bytes: liveUngraded, isLiveFrame: true);
  }
  final rollSession = studioState.filmRollSession;
  if (rollSession.isLoaded && rollSession.noPeeking) {
    return const FilmLabConceptPreviewInput();
  }
  for (final record in studioState.capturedRoll) {
    if (record.summary.hasInMemoryUngradedPreview) {
      return FilmLabConceptPreviewInput(
        bytes: record.summary.ungradedBmpBytes,
      );
    }
  }
  return const FilmLabConceptPreviewInput();
}

/// Resolves ungraded preview bytes for Film Lab `(?)` concept guides.
Uint8List? resolveFilmLabConceptPreviewSourceBytes({
  required FilmicStudioState studioState,
  required Uint8List? analysisSourceBytes,
  required bool analysisSourceAlreadyGraded,
}) =>
    resolveFilmLabConceptPreviewSource(
      studioState: studioState,
      analysisSourceBytes: analysisSourceBytes,
      analysisSourceAlreadyGraded: analysisSourceAlreadyGraded,
    ).bytes;

extension _FilmLabWorkspaceLayoutsX on _FilmLabWorkspaceState {
  (double defaultHeight, double expandedHeight) _computePortraitControlsBounds(
    double totalViewportHeight, {
    double topSafeInset = 0.0,
    double bottomSafeInset = 0.0,
    double extraFixedChromeHeight = 0.0,
  }) {
    final fixedBarsHeight = LayoutConstants.filmLabSheetGrabberHeight +
        LayoutConstants.topTelemetryPlateHeight +
        LayoutConstants.filmLabSectionTabsHeight +
        LayoutConstants.fineHairlineThickness +
        bottomSafeInset +
        extraFixedChromeHeight;
    final bodyHeight = totalViewportHeight > fixedBarsHeight
        ? totalViewportHeight - fixedBarsHeight
        : LayoutConstants.filmLabDefaultFallbackBodyHeight;
    const rawMinSheetHeight = LayoutConstants.filmLabStandardSheetMinHeight;
    const rawMaxSheetHeight = LayoutConstants.filmLabTallSheetMaxHeight;
    final maxDefaultHeight =
        rawMaxSheetHeight < bodyHeight ? rawMaxSheetHeight : bodyHeight;
    final minSheetHeight = rawMinSheetHeight < maxDefaultHeight
        ? rawMinSheetHeight
        : maxDefaultHeight;
    final defaultHeight =
        (bodyHeight * LayoutConstants.filmLabStandardSheetHeightFactor)
            .clamp(minSheetHeight, maxDefaultHeight);
    // Keep a dedicated unobstructed live preview band above the expanded phone
    // sheet so users can always see their edits without covering the photo.
    final minPreviewReserve = math.max(
      LayoutConstants.filmLabPortraitExpandedMinPreviewHeight,
      totalViewportHeight *
          LayoutConstants.filmLabPortraitExpandedMinPreviewFraction,
    );
    final maxExpandedBody = math.max(
      defaultHeight,
      bodyHeight - topSafeInset - minPreviewReserve,
    );
    return (defaultHeight, maxExpandedBody);
  }

  bool _showsPinnedStocksDock(FilmicStudioState studioState) =>
      !_showHistoryPanel &&
      studioState.activeFilmLabSection == FilmLabSection.filmStocks;

  Widget _buildPinnedStocksDock(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return FilmStockThumbDock(
      catalog: studioState.filmStockCatalog,
      activeStockId: studioState.activeStockId,
      activeRecipeExplanation: studioState.activeRecipe.explanation,
      customLutSummary: studioState.customLutSummary,
      activeShelf: _activeStockShelf,
      onActiveShelfChanged: _setActiveStockShelf,
      showActionBar: false,
      onImportCustomCubeLut: (text) =>
          unawaited(controller.saveAndApplyCustomCubeLut(text)),
      onImportCustomCubeLutFromFile: (path) =>
          unawaited(controller.saveAndApplyCustomCubeLutFromFile(path)),
    );
  }

  Widget _buildStocksCatalog(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required FilmStockCatalogDisplayMode displayMode,
  }) {
    return FilmStockCatalogPanel(
      displayMode: displayMode,
      catalog: studioState.filmStockCatalog,
      activeStockId: studioState.activeStockId,
      activeRecipeExplanation: studioState.activeRecipe.explanation,
      customLutSummary: studioState.customLutSummary,
      onSelectStock: controller.selectFilmStock,
      onImportCustomCubeLut: (text) =>
          unawaited(controller.saveAndApplyCustomCubeLut(text)),
      onClearCustomCubeLut: controller.clearCustomCubeLut,
      onImportCustomCubeLutFromFile: (path) =>
          unawaited(controller.saveAndApplyCustomCubeLutFromFile(path)),
      activeShelf: _activeStockShelf,
      onActiveShelfChanged: _setActiveStockShelf,
      savedCubeLuts: studioState.savedCubeLuts,
      activeSavedCubeLutId: studioState.activeSavedCubeLutId,
      customLutMixStrength: studioState.proStudioPrefs.customLutMixStrength,
      onSelectSavedCubeLut: (entry) =>
          unawaited(controller.applySavedCubeLut(entry)),
      onDeleteSavedCubeLut: controller.deleteSavedCubeLut,
      onChangeCustomLutMixStrength: controller.setCustomLutMixStrength,
    );
  }

  Widget _buildPreviewConsumer(
    FilmicStudioController controller, {
    required int sidewaysQuarterTurns,
    double overlayLeftInset = 0.0,
    double overlayRightInset = 0.0,
    double overlayBottomInset = 0.0,
    bool centerPreviewInStage = false,
  }) {
    _lastFilmLabLoupeChromeHidden =
        DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
      isChromeHidden: _isChromeHidden,
      expandStageWhenChromeHidden: false,
      centerInAvailableBounds: centerPreviewInStage,
    );
    return LayoutBuilder(
      builder: (context, previewConstraints) {
        if (previewConstraints.maxWidth.isFinite &&
            previewConstraints.maxHeight.isFinite) {
          _lastFilmLabPreviewViewportSize = Size(
            previewConstraints.maxWidth,
            previewConstraints.maxHeight,
          );
        }
        return FilmLabLivePreviewConsumer(
          controller: controller,
          photoViewerKey: _photoViewerKey,
          loadedUngradedFrameId: _loadedUngradedFrameId,
          loadedUngradedBmpBytes: _loadedUngradedBmpBytes,
          loadedFullResFrameId: _loadedFullResFrameId,
          loadedFullResBytes: _loadedFullResBytes,
          resolveLoupeRoiCrop: _resolveFilmLabLoupeRoiCrop,
          loupeRoiListenable: _loupeRoiNotifier,
          stockBannerLabel: _stockBannerLabel,
          isChromeHidden: _isChromeHidden,
          viewportQuarterTurns: sidewaysQuarterTurns,
          overlayLeftInset: overlayLeftInset,
          overlayRightInset: overlayRightInset,
          overlayBottomInset: overlayBottomInset,
          centerPreviewInStage: centerPreviewInStage,
          onSingleTap: _handleCanvasSingleTap,
          onStepFilmStock: (delta) =>
              _stepFilmStockWithBanner(controller, delta),
        );
      },
    );
  }

  Widget? _buildDockedVideoTimelineIfActive(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final clip = studioState.filmLabGradesSelectedPhoto
        ? studioState.selectedVideoClip
        : null;
    if (clip == null || clip.effectiveTimelineStopCount < 2) {
      return null;
    }
    return VideoTimelineScrubberBar(
      clip: clip,
      onSelectFrame: controller.selectVideoEditPreviewFrame,
      onSeekTimeMs: controller.seekVideoEditPreviewTimeMs,
      onStepFrame: controller.stepVideoEditSingleFrame,
      onDragTrimStartMs: controller.setVideoTrimStartMs,
      onDragTrimEndMs: controller.setVideoTrimEndMs,
      onSelectSpeed: controller.setVideoPlaybackSpeed,
      onUpdateReframe: controller.setVideoReframe,
      onReframeGestureActiveChanged: controller.setVideoReframeGestureActive,
      onToggleKeyframe: controller.toggleVideoGradeKeyframeAtCurrentFrame,
      isKeyframeAtCurrentFrame:
          controller.hasVideoGradeKeyframeAtCurrentFrame(clip),
      activeKeyframeEasing: controller.activeVideoGradeKeyframeEasing(clip),
      onSelectKeyframeEasing:
          controller.setVideoGradeKeyframeEasingAtCurrentFrame,
      onToggleTrimStart: controller.toggleVideoTrimStartAtCurrentFrame,
      onToggleTrimEnd: controller.toggleVideoTrimEndAtCurrentFrame,
      isTrimStartAtCurrentFrame:
          controller.isVideoTrimStartAtCurrentFrame(clip),
      isTrimEndAtCurrentFrame: controller.isVideoTrimEndAtCurrentFrame(clip),
    );
  }

  Widget _buildTabletLayout(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required EdgeInsets safeInsets,
    required int sidewaysQuarterTurns,
    required double sideDockWidth,
    required double defaultSideDockWidth,
    required double viewportWidth,
  }) {
    final isLeftDocked =
        studioState.tabletShutterPlacement == TabletShutterPlacement.leftSide;
    final edgeSafeInset = isLeftDocked ? safeInsets.left : safeInsets.right;
    final isOverlay = _sideDockOverlayMode;
    final isImmersive = _isChromeHidden || isOverlay;
    final hudClearance = isImmersive ? 0.0 : sideDockWidth + edgeSafeInset;
    final activeOverlayInset =
        (isOverlay && !_isChromeHidden) ? sideDockWidth + edgeSafeInset : 0.0;
    // Docked, the preview also stays clear of a cutout on the edge opposite
    // the dock (the Dynamic Island when the phone is turned the other way).
    final farEdgeSafeInset =
        isImmersive ? 0.0 : (isLeftDocked ? safeInsets.right : safeInsets.left);
    final previewWidget = _buildPreviewConsumer(
      controller,
      sidewaysQuarterTurns: sidewaysQuarterTurns,
      overlayLeftInset: isLeftDocked ? activeOverlayInset : 0.0,
      overlayRightInset: !isLeftDocked ? activeOverlayInset : 0.0,
      centerPreviewInStage: !isOverlay,
    );
    final dismissPlacement = isLeftDocked
        ? FilmLabDismissPlacement.trailingCollapseLeft
        : FilmLabDismissPlacement.trailingCollapseRight;
    final edgeHandle = _buildSideDockEdgeHandle(
      studioState,
      controller,
      isLeftDocked: isLeftDocked,
      defaultDockWidth: defaultSideDockWidth,
      viewportWidth: viewportWidth,
    );
    final controlsColumn = Expanded(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          const SizedBox(height: LayoutConstants.space8),
          if (_buildDockedVideoTimelineIfActive(
            studioState,
            controller,
          )
              case final Widget videoTimeline)
            videoTimeline,
          Expanded(
            child: _buildScrollableControlsArea(
              studioState,
              controller,
              enableScrubDim: isOverlay,
            ),
          ),
          if (_showsPinnedStocksDock(studioState))
            _buildPinnedStocksDock(studioState, controller),
          _buildChromeFooterBars(
            studioState,
            controller,
            dismissPlacement: dismissPlacement,
            horizontalSideDockLeft: isLeftDocked,
            isSideDockOverlayActive: isOverlay,
            onToggleSideDockOverlay: () {
              unawaited(FilmicHapticService.instance.triggerDetent());
              _mutateFilmLabState(
                () => _sideDockOverlayMode = !_sideDockOverlayMode,
              );
            },
          ),
        ],
      ),
    );

    return Stack(
      key: FilmicFilmLabKeys.filmLabTabletSplitLayout,
      fit: StackFit.expand,
      children: <Widget>[
        AnimatedPositioned(
          duration: _isResizingSideDock
              ? Duration.zero
              : const Duration(
                  milliseconds: LayoutConstants.studioImmersiveChromeDurationMs,
                ),
          curve: Curves.easeOutCubic,
          left: isLeftDocked ? hudClearance : farEdgeSafeInset,
          top: 0.0,
          bottom: 0.0,
          right: isLeftDocked ? farEdgeSafeInset : hudClearance,
          child: Builder(
            builder: (studioContext) => MediaQuery.removePadding(
              context: studioContext,
              removeLeft: !isImmersive,
              removeRight: !isImmersive,
              child: previewWidget,
            ),
          ),
        ),
        Positioned(
          top: 0.0,
          left: isLeftDocked ? 0.0 : null,
          right: isLeftDocked ? null : 0.0,
          bottom: 0.0,
          width: sideDockWidth + edgeSafeInset,
          child: RepaintBoundary(
            child: FilmicAnimatedStudioChrome(
              isHidden: _isChromeHidden,
              hiddenSlideOffset: Offset(
                isLeftDocked
                    ? -LayoutConstants.studioChromeSlideFraction
                    : LayoutConstants.studioChromeSlideFraction,
                0.0,
              ),
              child: _wrapSideDockDismissTransform(
                subtreeKey: _tabletSheetSubtreeKey,
                isLeftDocked: isLeftDocked,
                child: _buildScrubFadeFrostedSurface(
                  enableScrubFade: isOverlay,
                  borderRadius: isLeftDocked
                      ? const BorderRadius.horizontal(
                          right: Radius.circular(
                            LayoutConstants.frostedOverlayCardRadius,
                          ),
                        )
                      : const BorderRadius.horizontal(
                          left: Radius.circular(
                            LayoutConstants.frostedOverlayCardRadius,
                          ),
                        ),
                  child: _buildSideDockTonalSeparation(
                    isLeftDocked: isLeftDocked,
                    isOverlay: isOverlay,
                    child: KeyedSubtree(
                      key: _tabletSideDockInteriorKey,
                      child: Padding(
                        padding: EdgeInsets.only(
                          top: safeInsets.top,
                          left: isLeftDocked ? safeInsets.left : 0.0,
                          right: isLeftDocked ? 0.0 : safeInsets.right,
                          bottom: safeInsets.bottom,
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: isLeftDocked
                              ? <Widget>[controlsColumn, edgeHandle]
                              : <Widget>[edgeHandle, controlsColumn],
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

  Widget _buildPhoneLayout(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required EdgeInsets safeInsets,
    required BoxConstraints studioConstraints,
    required int sidewaysQuarterTurns,
  }) {
    final rawTotalHeight = studioConstraints.maxHeight.isFinite &&
            studioConstraints.maxHeight > 0.0
        ? studioConstraints.maxHeight
        : MediaQuery.sizeOf(context).height;
    final keyboardInset = MediaQuery.viewInsetsOf(context).bottom;
    final effectiveBottomSafe = keyboardInset > 0.0 ? 0.0 : safeInsets.bottom;
    final availableHeight = math.max(
      LayoutConstants.filmLabStandardSheetMinHeight,
      rawTotalHeight - keyboardInset,
    );
    final hasPinnedDock = _showsPinnedStocksDock(studioState);
    final dockedVideoTimeline = _buildDockedVideoTimelineIfActive(
      studioState,
      controller,
    );
    final videoTimelineHeight =
        dockedVideoTimeline != null ? LayoutConstants.minTouchTargetSize : 0.0;

    return ValueListenableBuilder<bool>(
      valueListenable: videoMotionDrawerOpenNotifier,
      builder: (context, motionDrawerOpen, _) {
        final motionExtra = (dockedVideoTimeline != null && motionDrawerOpen)
            ? kVideoMotionDrawerHeight
            : 0.0;
        final extraVideoChromeHeight = videoTimelineHeight + motionExtra;
        final (defaultHeight, expandedHeight) = _computePortraitControlsBounds(
          availableHeight,
          topSafeInset: safeInsets.top,
          bottomSafeInset: effectiveBottomSafe,
          extraFixedChromeHeight: extraVideoChromeHeight,
        );
        _lastExpandTravelPx = math.max(1.0, expandedHeight - defaultHeight);
        final fixedSheetChromeHeight = extraVideoChromeHeight +
            LayoutConstants.filmLabSheetGrabberHeight +
            LayoutConstants.fineHairlineThickness +
            LayoutConstants.topTelemetryPlateHeight +
            LayoutConstants.filmLabSectionTabsHeight +
            effectiveBottomSafe;
        final maxKeyboardBody = math.max(
          0.0,
          availableHeight - (fixedSheetChromeHeight - effectiveBottomSafe),
        );
        final controlsHeight = keyboardInset > 0.0
            ? math.min(defaultHeight, maxKeyboardBody)
            : (ui.lerpDouble(
                  defaultHeight,
                  expandedHeight,
                  _sheetExpandFraction.clamp(0.0, 1.0),
                ) ??
                defaultHeight);
        final effectiveTotalSheet = math.min(
          availableHeight,
          controlsHeight + fixedSheetChromeHeight,
        );
        return ValueListenableBuilder<FilmLabCanvasToolState>(
          valueListenable: filmLabCanvasToolNotifier,
          builder: (context, toolState, _) {
            final isPhonePickerActive =
                toolState.mode != FilmLabCanvasToolMode.none;
            final isSheetHidden = _isChromeHidden || isPhonePickerActive;
            final previewTopInset = isSheetHidden ? 0.0 : safeInsets.top;
            final previewBottomInset = isSheetHidden
                ? 0.0
                : math.min(
                    rawTotalHeight,
                    effectiveTotalSheet + keyboardInset,
                  );
            final previewWidget = MediaQuery.removePadding(
              context: context,
              removeTop: !isSheetHidden,
              removeBottom: !isSheetHidden,
              child: _buildPreviewConsumer(
                controller,
                sidewaysQuarterTurns: sidewaysQuarterTurns,
                overlayBottomInset: 0.0,
                centerPreviewInStage: true,
              ),
            );

            return Stack(
              fit: StackFit.expand,
              children: <Widget>[
                AnimatedPositioned(
                  duration: _isDraggingSheet
                      ? Duration.zero
                      : const Duration(
                          milliseconds:
                              LayoutConstants.studioImmersiveChromeDurationMs,
                        ),
                  curve: Curves.easeOutCubic,
                  left: 0.0,
                  right: 0.0,
                  top: previewTopInset,
                  bottom: previewBottomInset,
                  child: previewWidget,
                ),
                Positioned(
                  left: 0.0,
                  right: 0.0,
                  bottom: keyboardInset,
                  child: RepaintBoundary(
                    child: FilmicAnimatedStudioChrome(
                      isHidden: isSheetHidden,
                      child: _wrapSheetDismissTransform(
                        subtreeKey: _phoneSheetSubtreeKey,
                        child: _buildScrubFadeFrostedSurface(
                          surfaceKey: FilmicFilmLabKeys.filmLabOverlaySheet,
                          useBlur: false,
                          borderRadius: const BorderRadius.vertical(
                            top: Radius.circular(
                              LayoutConstants.frostedOverlayCardRadius,
                            ),
                          ),
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: <Widget>[
                              FilmLabScrubGhostChrome(
                                child: _buildSheetDragHandle(
                                  studioState,
                                  controller,
                                ),
                              ),
                              if (dockedVideoTimeline != null)
                                FilmLabScrubGhostChrome(
                                  stayOpaqueFor:
                                      FilmLabInteractiveEditKind.videoTimeline,
                                  child: dockedVideoTimeline,
                                ),
                              AnimatedContainer(
                                duration: _isDraggingSheet
                                    ? Duration.zero
                                    : const Duration(
                                        milliseconds: LayoutConstants
                                            .studioImmersiveChromeDurationMs,
                                      ),
                                curve: Curves.easeOutCubic,
                                height: controlsHeight,
                                child: hasPinnedDock
                                    ? Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.stretch,
                                        children: <Widget>[
                                          Expanded(
                                            child: _buildScrollableControlsArea(
                                              studioState,
                                              controller,
                                              enableScrubDim: true,
                                            ),
                                          ),
                                          FilmLabScrubGhostChrome(
                                            child: _buildPinnedStocksDock(
                                              studioState,
                                              controller,
                                            ),
                                          ),
                                        ],
                                      )
                                    : _buildScrollableControlsArea(
                                        studioState,
                                        controller,
                                        enableScrubDim: true,
                                      ),
                              ),
                              FilmLabScrubGhostChrome(
                                child: _buildChromeFooterBars(
                                  studioState,
                                  controller,
                                  bottomSafeInset: effectiveBottomSafe,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            );
          },
        );
      },
    );
  }

  void _updateRecipeFromLabControls(
    FilmicStudioController controller,
    FilmRecipe updated,
  ) {
    final latest = ref.read(filmicStudioControllerProvider);
    final effective =
        latest.isAutoExposure && !latest.filmLabGradesSelectedPhoto
            ? updated.copyWith(
                iso: latest.activeRecipe.iso,
                exposureTimeNs: latest.activeRecipe.exposureTimeNs,
              )
            : updated;
    controller.updateRecipe(effective);
  }

  Widget _buildActiveSectionBody(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    void updateRecipe(FilmRecipe updated) =>
        _updateRecipeFromLabControls(controller, updated);
    ({Uint8List? bytes, bool alreadyGraded}) resolveAnalysisPhotoSource(
      FilmicStudioState targetState,
    ) {
      if (!targetState.filmLabGradesSelectedPhoto) {
        return (bytes: null, alreadyGraded: false);
      }
      final clip = targetState.selectedVideoClip;
      if (clip != null) {
        if (clip.ungradedPosterBmpBytes != null &&
            clip.ungradedPosterBmpBytes!.isNotEmpty) {
          return (bytes: clip.ungradedPosterBmpBytes, alreadyGraded: false);
        }
        return (
          bytes: clip.posterBmpBytes.isNotEmpty ? clip.posterBmpBytes : null,
          alreadyGraded: true,
        );
      }
      final cap = targetState.selectedCapture;
      if (cap == null) {
        return (bytes: null, alreadyGraded: false);
      }
      if (cap.summary.hasInMemoryUngradedPreview) {
        return (bytes: cap.summary.ungradedBmpBytes, alreadyGraded: false);
      }
      if (_loadedUngradedFrameId == cap.id &&
          _loadedUngradedBmpBytes != null &&
          _loadedUngradedBmpBytes!.isNotEmpty) {
        return (bytes: _loadedUngradedBmpBytes, alreadyGraded: false);
      }
      return (
        bytes: cap.summary.previewBmpBytes.isNotEmpty
            ? cap.summary.previewBmpBytes
            : null,
        alreadyGraded: true,
      );
    }

    final analysisSource = resolveAnalysisPhotoSource(studioState);
    FilmLabConceptPreviewInput resolveLatestConceptPreviewSource() {
      if (!mounted) {
        return const FilmLabConceptPreviewInput();
      }
      final latestState = ref.read(filmicStudioControllerProvider);
      final latestAnalysis = resolveAnalysisPhotoSource(latestState);
      return resolveFilmLabConceptPreviewSource(
        studioState: latestState,
        analysisSourceBytes: latestAnalysis.bytes,
        analysisSourceAlreadyGraded: latestAnalysis.alreadyGraded,
      );
    }

    final conceptPreviewWorker = ref.read(filmicCaptureWorkerProvider);
    final conceptPreviewSource = conceptPreviewWorker
            is PlatformExtendedCaptureWorker
        ? FilmicConceptPreviewSource(
            worker: conceptPreviewWorker,
            resolveSourceBytes: () => resolveLatestConceptPreviewSource().bytes,
            // A live frame stays registered with the real world inside the
            // sideways-rotated stage, like the live preview itself.
            resolveSourceQuarterTurns: () =>
                resolveLatestConceptPreviewSource().isLiveFrame
                    ? -_sidewaysQuarterTurns
                    : 0,
          )
        : null;

    final Widget body;
    if (_showHistoryPanel) {
      body = FilmLabHistoryPanel(
        history: studioState.editHistory,
        onUndo: controller.undoEdit,
        onRedo: controller.redoEdit,
        onSelectIndex: controller.jumpToEditHistory,
        onClose: _toggleHistoryPanel,
      );
    } else {
      body = switch (studioState.activeFilmLabSection) {
        FilmLabSection.filmStocks => _buildStocksCatalog(
            studioState,
            controller,
            displayMode: FilmStockCatalogDisplayMode.scrollableListOnly,
          ),
        FilmLabSection.toneCurves => ToneCurvesPanel(
            recipe: studioState.activeRecipe,
            baselineRecipe: studioState.activeStockPreset.recipe,
            curveSamples: studioState.toneCurveSamples,
            onUpdateRecipe: updateRecipe,
            selectedPushPullStop: studioState.activePushPullStop,
            onSelectPushPullStop: controller.selectPushPullStop,
            onAutoSolveTone: () =>
                unawaited(controller.runLayer1AutoSolve(AutoSolveKind.tone)),
          ),
        FilmLabSection.hslColorMixer => HslColorMixerPanel(
            recipe: studioState.activeRecipe,
            baselineRecipe: studioState.activeStockPreset.recipe,
            onUpdateRecipe: updateRecipe,
            baselineAwbShiftKelvin:
                studioState.activeStockPreset.recipe.awbShiftKelvin,
            baselineAwbShiftTint:
                studioState.activeStockPreset.recipe.awbShiftTint,
            onAutoSolveWb: () => unawaited(
              controller.runLayer1AutoSolve(AutoSolveKind.whiteBalance),
            ),
          ),
        FilmLabSection.splitToning => SplitToningPanel(
            recipe: studioState.activeRecipe,
            baselineRecipe: studioState.activeStockPreset.recipe,
            onUpdateRecipe: updateRecipe,
            showColorWheels: false,
            previewSource: conceptPreviewSource,
            onSampleNegativeBorder: studioState.filmLabGradesSelectedPhoto
                ? () => unawaited(
                      controller.runLayer1AutoSolve(AutoSolveKind.negativeDmin),
                    )
                : null,
            filterStackHeader: FilmicAdvancedDisclosure(
              headerKey: S92UiPolishKeys.chemistryFilterStackDisclosure,
              title: S92UiPolishStrings.chemistryFilterStackTitle,
              svgPathData: FilmicSpectralAndLutSvgPaths.layersDetailPath,
              summary: studioState.activeModifiers.isEmpty
                  ? null
                  : '${studioState.activeModifiers.where((m) => m.enabled).length}',
              hasNonDefaultValue: studioState.activeModifiers.isNotEmpty,
              initiallyExpanded: studioState.activeModifiers.isNotEmpty,
              child: FilterStackPanel(
                showHeaderLabel: false,
                modifiers: studioState.activeModifiers,
                savedStacks: studioState.savedFilterStacks,
                isRollStockLocked: !studioState.filmLabGradesSelectedPhoto &&
                    studioState.filmRollSession.isStockLocked,
                isEditingVideo: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip != null,
                onToggleOrAddKind: controller.toggleOrAddModifierKind,
                onToggleModifier: controller.toggleModifierById,
                onChangeStrength: controller.setModifierStrength,
                onCycleBlendMode: controller.cycleModifierBlendMode,
                onUpdateModifier: controller.upsertModifier,
                onRemoveModifier: controller.removeModifierById,
                onClearAll: controller.clearAllUnlockedModifiers,
                onApplySavedStack: controller.applySavedFilterStack,
                onSaveStackPressed: () => unawaited(
                  showDualSaveRecipeOrStackDialog(
                    context,
                    suggestedName:
                        '${studioState.activeStockPreset.name} Stack',
                    hasPointColorSlices:
                        studioState.activeRecipe.colorSlices.isNotEmpty,
                  ).then((res) {
                    if (res == null) return;
                    if (res.choice == DualSaveDocumentChoice.filterStack) {
                      controller.saveCurrentFilterStack(name: res.name);
                    } else {
                      final presetRecipe = controller
                          .extractCurrentFilmRecipePreset(
                            includePointColor: res.includePointColor,
                          )
                          .copyWith(name: res.name);
                      controller.updateRecipe(presetRecipe);
                    }
                  }),
                ),
              ),
            ),
          ),
        FilmLabSection.grainAndOptics => GrainAndOpticsPanel(
            recipe: studioState.activeRecipe,
            baselineRecipe: studioState.activeStockPreset.recipe,
            isEditingPhoto: studioState.filmLabGradesSelectedPhoto &&
                studioState.selectedVideoClip == null &&
                studioState.selectedCapture != null,
            isEditingMedia: studioState.filmLabGradesSelectedPhoto &&
                (studioState.selectedCapture != null ||
                    studioState.selectedVideoClip != null),
            onUpdateRecipe: updateRecipe,
            cropFactor: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip == null
                ? (studioState.selectedCapture?.cropFactor ??
                    LayoutConstants.unscaledCropFactor)
                : studioState.effectiveViewfinderCropFactor,
            onChangedCropFactor: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip != null
                ? null
                : controller.setFramingCropFactor,
            onResetFramingToFullSensor:
                studioState.filmLabGradesSelectedPhoto &&
                        studioState.selectedVideoClip != null
                    ? null
                    : controller.resetFramingToFullSensor,
            photoFrameConfig: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip != null
                ? null
                : controller.effectivePhotoFrameConfig,
            onSelectPhotoFramePreset: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip != null
                ? null
                : controller.setPhotoFramePreset,
            onTogglePhotoFrameFilmSim:
                controller.setPhotoFrameShowFilmSimulation,
            onTogglePhotoFrameExif:
                controller.setPhotoFrameShowExposureMetadata,
            onTogglePhotoFrameCaption: controller.setPhotoFrameShowCaptionLabel,
            photoBytesForAnalysis: analysisSource.bytes,
            analysisBytesAlreadyGraded: analysisSource.alreadyGraded,
            onAutoSolveLevel: studioState.filmLabGradesSelectedPhoto
                ? () async {
                    final res = await controller.runLayer1AutoSolve(
                      AutoSolveKind.level,
                    );
                    if (res == null) {
                      return null;
                    }
                    return (
                      horizonRollDeg: res.horizonRollDeg,
                      keystonePitch: res.keystonePitch,
                      confidence: res.confidence,
                    );
                  }
                : null,
            onAutoSolveDust: studioState.filmLabGradesSelectedPhoto &&
                    studioState.selectedVideoClip == null &&
                    studioState.selectedCapture != null
                ? () async {
                    final res = await controller.runLayer1AutoSolve(
                      AutoSolveKind.dust,
                    );
                    return res?.addedDustSpots;
                  }
                : null,
          ),
        FilmLabSection.rawSensorPreDemosaic => RawSensorPanel(
            recipe: studioState.activeRecipe,
            baselineRecipe: studioState.activeStockPreset.recipe,
            onUpdateRecipe: updateRecipe,
            previewSource: conceptPreviewSource,
            editingVideoClip: studioState.filmLabGradesSelectedPhoto
                ? studioState.selectedVideoClip
                : null,
            onStepVideoMotionGrain: controller.stepVideoMotionGrainSeed,
            onAutoSolveDenoise: () => unawaited(
              controller.runLayer1AutoSolve(AutoSolveKind.denoise),
            ),
            hasBayerRawInput: studioState.filmLabGradesSelectedPhoto
                ? (studioState.selectedVideoClip == null &&
                    (studioState.selectedCapture?.summary.hasNegative ?? false))
                : studioState.canUseRawCaptureModes,
          ),
      };
    }

    final showMonoFilterStrip = !_showHistoryPanel &&
        studioState.activeRecipe.monochromeMode &&
        (studioState.activeFilmLabSection == FilmLabSection.filmStocks ||
            studioState.activeFilmLabSection == FilmLabSection.hslColorMixer);
    final Widget effectiveBody;
    if (showMonoFilterStrip) {
      final placeMonoFilterAfterBody =
          studioState.activeFilmLabSection == FilmLabSection.filmStocks;
      final monoFilterStrip = MonoContrastFilterSelectorRow(
        selectedFilter: MonoContrastFilterSelectorRow.fromRecipeFilter(
          studioState.activeRecipe.monoContrastFilter,
        ),
        onSelectFilter: controller.setMonoContrastFilter,
      );
      effectiveBody = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: placeMonoFilterAfterBody
            ? <Widget>[
                body,
                const SizedBox(height: LayoutConstants.space6),
                monoFilterStrip,
              ]
            : <Widget>[
                monoFilterStrip,
                const SizedBox(height: LayoutConstants.space4),
                body,
              ],
      );
    } else {
      effectiveBody = body;
    }

    return KeyedSubtree(
      key: FilmicFilmLabKeys.filmLabSectionBody(
        sectionCode: studioState.activeFilmLabSection.code,
        showHistoryPanel: _showHistoryPanel,
      ),
      child: effectiveBody,
    );
  }
}
