part of 'darkroom_workspace.dart';

extension _DarkroomWorkspaceActionsX on _DarkroomWorkspaceState {
  Future<void> _shareOrReportFailure(
    Future<bool> share,
    String failureMessage,
  ) async {
    final shared = await share;
    if (!shared && mounted) {
      _showErrorSnackBar(failureMessage);
    }
  }

  Widget _buildCompositeBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    DarkroomActiveDrawer activeDrawer,
  ) {
    return DarkroomCompositeBar(
      selectedFrameCount: _selectedCompositeIds.length,
      blendMode: _compositeBlendMode,
      autoEv: _compositeAutoEv,
      isProcessing: _isCompositing,
      onMenuOpenChanged: _handleMenuOpenChanged,
      onSelectBlendMode: (mode) =>
          _mutateWorkspaceState(() => _compositeBlendMode = mode),
      onToggleAutoEv: () =>
          _mutateWorkspaceState(() => _compositeAutoEv = !_compositeAutoEv),
      onClearSelection: () =>
          _mutateWorkspaceState(() => _selectedCompositeIds.clear()),
      copiedLookLabel: studioState.copiedDarkroomLook?.label,
      onBatchPasteLook:
          studioState.copiedDarkroomLook != null &&
              _selectedCompositeIds.isNotEmpty
          ? () async {
              final ids = _selectedCompositeIds.toList(growable: false);
              _mutateWorkspaceState(() => _isCompositing = true);
              try {
                await controller.pasteLookToCaptures(ids);
                if (mounted) {
                  _mutateWorkspaceState(() {
                    _selectedCompositeIds.clear();
                    if (activeDrawer == DarkroomActiveDrawer.composite) {
                      _userActiveDrawer = DarkroomActiveDrawer.none;
                    }
                  });
                }
              } finally {
                if (mounted) {
                  _mutateWorkspaceState(() => _isCompositing = false);
                }
              }
            }
          : null,
      onDevelopComposite: () async {
        final frames = studioState.capturedRoll
            .where((r) => _selectedCompositeIds.contains(r.id))
            .toList();
        if (frames.length < LayoutConstants.minCompositeFrames) {
          return;
        }
        _mutateWorkspaceState(() => _isCompositing = true);
        try {
          await controller.developDarkroomComposite(
            selectedFrames: frames,
            blendMode: _compositeBlendMode,
            autoEv: _compositeAutoEv,
          );
          if (mounted) {
            _mutateWorkspaceState(() {
              _selectedCompositeIds.clear();
              if (activeDrawer == DarkroomActiveDrawer.composite) {
                _userActiveDrawer = DarkroomActiveDrawer.none;
              }
            });
          }
        } on Object catch (error, stackTrace) {
          debugPrint(
            '[DarkroomWorkspace] Composite development failed: $error\n$stackTrace',
          );
          if (mounted) {
            _showErrorSnackBar(
              '${FilmicDarkroomStrings.darkroomCompositeDevelopFailedPrefix}${FilmicErrorSanitizer.sanitize(error)}',
            );
          }
        } finally {
          if (mounted) {
            _mutateWorkspaceState(() => _isCompositing = false);
          }
        }
      },
    );
  }

  Widget _buildContactSheetSection(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required DarkroomActiveDrawer activeDrawer,
    required Axis scrollDirection,
    double? explicitExtent,
    double? explicitCrossAxisExtent,
    bool transparentSurface = false,
  }) {
    final isCompositeActive = activeDrawer == DarkroomActiveDrawer.composite;
    return FilmRollContactSheet(
      key: FilmicDarkroomKeys.filmRollContactSheet,
      studioState: studioState,
      controller: controller,
      scrollDirection: scrollDirection,
      explicitExtent: explicitExtent,
      explicitCrossAxisExtent: explicitCrossAxisExtent,
      transparentSurface: transparentSurface,
      selectedCompositeIds: isCompositeActive ? _selectedCompositeIds : null,
      onToggleCompositeSelection: isCompositeActive
          ? (id) => _mutateWorkspaceState(() {
              if (_selectedCompositeIds.contains(id)) {
                _selectedCompositeIds.remove(id);
              } else {
                _selectedCompositeIds.add(id);
              }
            })
          : null,
    );
  }

  void _ensureUngradedVideoPreviewLoaded(
    FilmicStudioController controller,
    VideoRollItem clip,
  ) {
    final existing = clip.ungradedPosterBmpBytes;
    if (existing != null && existing.isNotEmpty) {
      _rememberUngradedPreview(clip.id, existing);
      return;
    }
    if (_ungradedPreviewLru.containsKey(clip.id) ||
        _loadingUngradedFrameId == clip.id) {
      return;
    }
    final requestedId = clip.id;
    _loadingUngradedFrameId = requestedId;
    _loadedUngradedFrameId = requestedId;
    unawaited(
      controller
          .loadUngradedVideoLogPreview(requestedId)
          .then(
            (bytes) {
              if (_loadingUngradedFrameId == requestedId) {
                _loadingUngradedFrameId = null;
              }
              if (bytes.isEmpty) {
                return;
              }
              _rememberUngradedPreview(requestedId, bytes);
              if (!mounted || _loadedUngradedFrameId != requestedId) {
                return;
              }
              _mutateWorkspaceState(() {
                _loadedUngradedBmpBytes = bytes;
              });
            },
            onError: (Object error, StackTrace _) {
              if (_loadingUngradedFrameId == requestedId) {
                _loadingUngradedFrameId = null;
              }
              debugPrint(
                '[DarkroomWorkspace] Failed to load neutral Log preview for $requestedId: $error',
              );
            },
          ),
    );
  }

  Uint8List? _resolveUngradedVideoBytes(VideoRollItem clip) {
    if (clip.ungradedPosterBmpBytes != null &&
        clip.ungradedPosterBmpBytes!.isNotEmpty) {
      return clip.ungradedPosterBmpBytes;
    }
    if (_loadedUngradedFrameId == clip.id && _loadedUngradedBmpBytes != null) {
      return _loadedUngradedBmpBytes;
    }
    return _ungradedPreviewLru[clip.id];
  }

  Widget _buildSelectionPreview(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    RollItem? selection, {
    required DarkroomActiveDrawer activeDrawer,
    required bool isCompactLandscape,
    required double videoBottomClearance,
    double videoRightClearance = 0.0,
    double photoRightClearance = 0.0,
    bool centerInAvailableBounds = false,
    DarkroomVideoTransportBridge? videoTransportBridge,
    required int viewportQuarterTurns,
  }) {
    if (studioState.filmRollSession.arePreviewsHidden) {
      return NoPeekingHiddenPreviewCard(session: studioState.filmRollSession);
    }
    return switch (selection) {
      final VideoRollItem clip => DarkroomVideoPreview(
        clip: clip,
        controller: controller,
        isChromeHidden: _isChromeHidden,
        splitCompareEnabled:
            clip.is10BitLog && studioState.effectiveSplitCompareEnabled,
        splitCompareRatio: studioState.effectiveSplitCompareRatio,
        holdingOriginalCompare:
            clip.is10BitLog && studioState.holdingOriginalCompare,
        ungradedLogPreviewBytes: _resolveUngradedVideoBytes(clip),
        onUpdateSplitRatio: controller.setSplitCompareRatio,
        bottomOverlayClearance: videoBottomClearance,
        rightOverlayClearance: videoRightClearance,
        transportBridge: videoTransportBridge,
        onSwipeUpInfo: () => _openInfoSheetFromOverview(clip),
        onSwipeDownDismiss: () =>
            _handleOverviewSwipeDown(controller, activeDrawer),
        onSingleTapBackground: () => _handleCanvasSingleTap(activeDrawer),
      ),
      PhotoRollItem(:final photo) => LayoutBuilder(
        builder: (context, previewConstraints) {
          if (previewConstraints.maxWidth.isFinite &&
              previewConstraints.maxHeight.isFinite) {
            _lastDarkroomPreviewViewportSize = Size(
              previewConstraints.maxWidth,
              previewConstraints.maxHeight,
            );
          }
          _lastDarkroomLoupeChromeHidden =
              DarkroomInteractivePhotoArea.resolveLoupeChromeHidden(
                isChromeHidden: _isChromeHidden,
                expandStageWhenChromeHidden: false,
                centerInAvailableBounds: centerInAvailableBounds,
              );
          return DarkroomInteractivePhotoArea(
            interactiveViewerKey: _interactiveViewerKey,
            studioState: studioState,
            controller: controller,
            selectedCapture: photo,
            ungradedBytes: _resolveUngradedBytes(photo),
            fullResZoomBytes: _resolveFullResZoomBytes(photo),
            fullResLoupeRoiCrop: _resolveLoupeRoiCrop(photo),
            fullResLoupeRoiListenable: _loupeRoiNotifier,
            onZoomedChanged: (isZoomed) =>
                _handlePhotoZoomChanged(controller, photo, isZoomed),
            isChromeHidden: _isChromeHidden,
            rightOverlayClearance: photoRightClearance,
            centerInAvailableBounds: centerInAvailableBounds,
            onSwipeUpInfo: () => _openInfoSheetFromOverview(selection),
            onSwipeDownDismiss: () =>
                _handleOverviewSwipeDown(controller, activeDrawer),
            onSingleTap: () => _handleCanvasSingleTap(activeDrawer),
            viewportQuarterTurns: viewportQuarterTurns,
          );
        },
      ),
      null => DarkroomEmptyRollState(
        isRollRestoring: studioState.isRollRestoring,
        onImportPhoto: () => unawaited(controller.pickAndImportExternalPhoto()),
        trashedCount: studioState.trashedCount,
        showTrashBin: activeDrawer == DarkroomActiveDrawer.trashBin,
        onOpenTrash: () => _toggleDrawer(
          DarkroomActiveDrawer.trashBin,
          currentEffective: activeDrawer,
        ),
      ),
    };
  }

  Uint8List _resolveUngradedBytes(CapturedFrameRecord selectedCapture) {
    if (selectedCapture.summary.hasInMemoryUngradedPreview) {
      return selectedCapture.summary.ungradedBmpBytes;
    }
    if (_loadedUngradedFrameId == selectedCapture.id &&
        _loadedUngradedBmpBytes != null) {
      return _loadedUngradedBmpBytes!;
    }
    return _ungradedPreviewLru[selectedCapture.id] ??
        _DarkroomWorkspaceState._emptyBmpBytes;
  }

  Uint8List? _resolveFullResZoomBytes(CapturedFrameRecord photo) =>
      _loadedFullResFrameId == photo.id ? _loadedFullResBytes : null;

  LoupeRoiCropResult? _resolveLoupeRoiCrop(CapturedFrameRecord photo) =>
      _loupeRoiFrameId == photo.id ? _loupeRoiCrop : null;

  void _syncDarkroomLoupeRoi({
    required FilmicStudioController controller,
    required CapturedFrameRecord? selectedCapture,
    required bool loupeActive,
    required Offset viewportNormalized,
  }) {
    if (!loupeActive ||
        selectedCapture == null ||
        selectedCapture.isDeveloping) {
      if (_loupeRoiCrop != null ||
          _loupeRoiFrameId != null ||
          _loupeRoiInFlight ||
          _loupeRoiPendingRefresh) {
        _loupeRoiGeneration += 1;
        _loupeRoiPendingRefresh = false;
        _loupeRoiFrameId = null;
        _loupeRoiCrop = null;
        _loupeRoiNotifier.value = null;
        _lastLoupeRoiPosition = null;
      }
      return;
    }
    final frameId = selectedCapture.id;
    final frameChanged = _loupeRoiFrameId != frameId;
    final posChanged =
        _lastLoupeRoiPosition == null ||
        (viewportNormalized - _lastLoupeRoiPosition!).distance >
            LayoutConstants.fineFloatComparisonEpsilon;
    if (!frameChanged && !posChanged) {
      return;
    }
    if (frameChanged) {
      _loupeRoiGeneration += 1;
      _loupeRoiCrop = null;
      _loupeRoiNotifier.value = null;
    }
    _loupeRoiFrameId = frameId;
    _lastLoupeRoiPosition = viewportNormalized;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      _dispatchDarkroomLoupeRoiRequest(controller);
    });
  }

  void _dispatchDarkroomLoupeRoiRequest(FilmicStudioController controller) {
    final latestState = ref.read(filmicStudioControllerProvider);
    if (!latestState.focusExposureHud.darkroomOneToOneLoupeActive) {
      _loupeRoiGeneration += 1;
      _loupeRoiPendingRefresh = false;
      return;
    }
    final latestCapture = switch (latestState.selectedRollItem) {
      PhotoRollItem(:final photo) => photo,
      VideoRollItem() || null => null,
    };
    if (latestCapture == null || latestCapture.isDeveloping) {
      return;
    }
    if (_loupeRoiInFlight) {
      _loupeRoiPendingRefresh = true;
      return;
    }
    _loupeRoiInFlight = true;
    _loupeRoiPendingRefresh = false;
    final generation = ++_loupeRoiGeneration;
    final frameId = latestCapture.id;
    final viewportNorm = latestState.focusExposureHud.darkroomLoupeNormalized;
    final aspectRatio = latestCapture.summary.height > 0
        ? latestCapture.summary.width / latestCapture.summary.height
        : LayoutConstants.defaultSensorAspectRatio;
    final effectiveViewportSize = _lastDarkroomPreviewViewportSize.isEmpty
        ? _lastDarkroomViewportSize
        : _lastDarkroomPreviewViewportSize;
    final imageNorm =
        DarkroomOneToOneLoupeOverlay.resolveImageNormalizedPosition(
          viewportNormalized: viewportNorm,
          viewportSize: effectiveViewportSize,
          frameAspectRatio: aspectRatio,
          isChromeHidden: _lastDarkroomLoupeChromeHidden,
        );
    final edgePx =
        (DarkroomOneToOneLoupeOverlay.innerLoupeDiameterLogicalPx *
                _lastDarkroomDpr)
            .round()
            .clamp(
              AppConstants.darkroomLoupeRoiMinEdgePx,
              AppConstants.darkroomLoupeRoiMaxEdgePx,
            );
    unawaited(
      controller
          .renderCaptureOneToOneLoupeRoi(
            capture: latestCapture,
            normX: imageNorm.dx,
            normY: imageNorm.dy,
            outWidth: edgePx,
            outHeight: edgePx,
          )
          .then((roi) {
            if (!mounted || generation != _loupeRoiGeneration || roi == null) {
              return;
            }
            final postState = ref.read(filmicStudioControllerProvider);
            if (!postState.focusExposureHud.darkroomOneToOneLoupeActive) {
              return;
            }
            final activeId = switch (postState.selectedRollItem) {
              PhotoRollItem(:final photo) => photo.id,
              VideoRollItem() || null => null,
            };
            if (activeId != frameId) {
              return;
            }
            _loupeRoiFrameId = frameId;
            _loupeRoiCrop = roi;
            _loupeRoiNotifier.value = roi;
          })
          .catchError((Object err, StackTrace _) {
            debugPrint(
              'DarkroomWorkspace: 1:1 ROI loupe render failed for $frameId: $err',
            );
          })
          .whenComplete(() {
            _loupeRoiInFlight = false;
            if (mounted &&
                _loupeRoiPendingRefresh &&
                ref
                    .read(filmicStudioControllerProvider)
                    .focusExposureHud
                    .darkroomOneToOneLoupeActive) {
              _loupeRoiPendingRefresh = false;
              _dispatchDarkroomLoupeRoiRequest(controller);
            }
          }),
    );
  }

  void _handlePhotoZoomChanged(
    FilmicStudioController controller,
    CapturedFrameRecord photo,
    bool isZoomed,
  ) {
    _isPhotoZoomed = isZoomed;
    _syncFullResInspectionNeed(controller, photo);
  }

  void _syncFullResInspectionNeed(
    FilmicStudioController controller,
    CapturedFrameRecord photo,
  ) {
    final needsFullRes = _isPhotoZoomed || _lastLoupeActive;
    if (!needsFullRes) {
      if (_loadedFullResFrameId != null || _loadingFullResFrameId != null) {
        final prevBytes = _loadedFullResBytes;
        _mutateWorkspaceState(() {
          _loadingFullResFrameId = null;
          _loadedFullResFrameId = null;
          _loadedFullResBytes = null;
        });
        if (prevBytes != null) {
          GaplessBmpImage.evict(prevBytes);
        }
      }
      return;
    }
    if (photo.isDeveloping ||
        photo.isRawOnly ||
        photo.photoFormat == PhotoFileFormat.jxl) {
      return;
    }
    final frameId = photo.id;
    if (_loadedFullResFrameId == frameId && _loadedFullResBytes != null) {
      return;
    }
    if (_loadingFullResFrameId == frameId) {
      return;
    }
    _loadingFullResFrameId = frameId;
    unawaited(
      controller
          .loadDevelopedJpeg(frameId)
          .then((bytes) {
            if (!mounted || _loadingFullResFrameId != frameId) {
              return;
            }
            _loadingFullResFrameId = null;
            if (bytes.isEmpty) {
              return;
            }
            final activeId = switch (ref
                .read(filmicStudioControllerProvider)
                .selectedRollItem) {
              PhotoRollItem(:final photo) => photo.id,
              VideoRollItem() || null => null,
            };
            if (activeId != frameId || !(_isPhotoZoomed || _lastLoupeActive)) {
              return;
            }
            final prevBytes = _loadedFullResBytes;
            _mutateWorkspaceState(() {
              _loadedFullResFrameId = frameId;
              _loadedFullResBytes = bytes;
            });
            if (prevBytes != null && !identical(prevBytes, bytes)) {
              GaplessBmpImage.evict(prevBytes);
            }
          })
          .catchError((Object err, StackTrace _) {
            if (_loadingFullResFrameId == frameId) {
              _loadingFullResFrameId = null;
            }
            debugPrint(
              'DarkroomWorkspace: full-res zoom load skipped for $frameId: $err',
            );
          }),
    );
  }

  Widget _buildExifAndActionsBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    RollItem? selection, {
    required DarkroomActiveDrawer activeDrawer,
    required bool isCompactLandscape,
  }) {
    final targetItem = selection ?? studioState.selectedRollItem;
    final targetPhoto = switch (targetItem) {
      PhotoRollItem(:final photo) => photo,
      VideoRollItem() || null => null,
    };
    return DarkroomExifAndActionsBar(
      studioState: studioState,
      controller: controller,
      selection: targetItem,
      showRollControls: activeDrawer == DarkroomActiveDrawer.filmRoll,
      showInfoSheet: activeDrawer == DarkroomActiveDrawer.info,
      showFrameBar: activeDrawer == DarkroomActiveDrawer.photoFrame,
      compositeModeActive: activeDrawer == DarkroomActiveDrawer.composite,
      showTrashBin: activeDrawer == DarkroomActiveDrawer.trashBin,
      isCompactLandscape: isCompactLandscape,
      prunableRawCount: studioState.prunableRawCount,
      prunableRawBytes: studioState.prunableRawBytes,
      onToggleRollControls: () => _toggleDrawer(
        DarkroomActiveDrawer.filmRoll,
        currentEffective: activeDrawer,
      ),
      onToggleInfoSheet: () => _toggleDrawer(
        DarkroomActiveDrawer.info,
        currentEffective: activeDrawer,
      ),
      onShareSelected: () => unawaited(
        DarkroomTargetActionDispatcher.shareSelected(
          controller: controller,
          targetItem: targetItem,
          targetPhoto: targetPhoto,
          onShareOrReportFailure: _shareOrReportFailure,
        ),
      ),
      onSaveSelected: () => unawaited(
        DarkroomTargetActionDispatcher.saveSelected(
          controller: controller,
          targetItem: targetItem,
          targetPhoto: targetPhoto,
        ),
      ),
      onTrashSelected: () => unawaited(
        DarkroomTargetActionDispatcher.trashSelected(
          controller: controller,
          targetItem: targetItem,
          targetPhoto: targetPhoto,
        ),
      ),
      onQuickUndo: () => unawaited(controller.undoLastQuickAction()),
      onToggleTrashBin: () => _toggleDrawer(
        DarkroomActiveDrawer.trashBin,
        currentEffective: activeDrawer,
      ),
      onSelectExportAction: (action) => unawaited(
        DarkroomTargetActionDispatcher.dispatchExportMenuAction(
          controller: controller,
          action: action,
          targetItem: targetItem,
          targetPhoto: targetPhoto,
          onShareOrReportFailure: _shareOrReportFailure,
        ),
      ),
      onSelectMoreAction: (action) =>
          DarkroomTargetActionDispatcher.dispatchMoreMenuAction(
            controller: controller,
            action: action,
            targetItem: targetItem,
            targetPhoto: targetPhoto,
            onToggleDrawer: (drawer) =>
                _toggleDrawer(drawer, currentEffective: activeDrawer),
            onSaveAsRecipe: () => unawaited(
              _promptSaveSelectedLookAsRecipe(
                studioState: studioState,
                controller: controller,
                targetItem: targetItem,
                targetPhoto: targetPhoto,
              ),
            ),
          ),
      onMenuOpenChanged: _handleMenuOpenChanged,
    );
  }

  void _showConfirmationSnackBar(String message) {
    final messenger =
        _messengerKey.currentState ?? ScaffoldMessenger.maybeOf(context);
    if (messenger == null) {
      return;
    }
    messenger.hideCurrentSnackBar();
    final bottomSafeInset = MediaQuery.maybePaddingOf(context)?.bottom ?? 0.0;
    messenger.showSnackBar(
      SnackBar(
        backgroundColor: FilmicColors.dialDeckSurface,
        behavior: SnackBarBehavior.floating,
        margin: EdgeInsets.fromLTRB(
          LayoutConstants.space16,
          0.0,
          LayoutConstants.space16,
          LayoutConstants.darkroomExifBarHeight +
              LayoutConstants.space12 +
              bottomSafeInset,
        ),
        duration: const Duration(
          seconds: LayoutConstants.errorSnackBarDurationSeconds,
        ),
        content: Text(
          message,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.silverHalidePrimary,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
    );
  }

  Future<void> _promptSaveSelectedLookAsRecipe({
    required FilmicStudioState studioState,
    required FilmicStudioController controller,
    required RollItem? targetItem,
    required CapturedFrameRecord? targetPhoto,
  }) async {
    final FilmRecipe sourceRecipe;
    final FilmStockId stockId;
    final String stockName;
    if (targetItem is VideoRollItem) {
      final preset = studioState.filmStockCatalog
          .where((p) => p.id == targetItem.stockId)
          .firstOrNull;
      sourceRecipe = targetItem.recipeSnapshot;
      stockId = targetItem.stockId;
      stockName = preset?.name ?? sourceRecipe.name;
    } else if (targetPhoto != null) {
      sourceRecipe = targetPhoto.recipeSnapshot;
      stockId = targetPhoto.stockPreset.id;
      stockName = targetPhoto.stockPreset.name;
    } else {
      return;
    }
    final currentTrimmed = sourceRecipe.name.trim();
    final isBuiltInName =
        currentTrimmed.isEmpty ||
        studioState.filmStockCatalog.any(
          (p) => p.name.trim().toLowerCase() == currentTrimmed.toLowerCase(),
        );
    final defaultName = stockName.trim().isNotEmpty
        ? '${stockName.trim()}${FilmicFilmLabStrings.recipeSavedDefaultSuffix}'
        : FilmicFilmLabStrings.recipeNameHint;
    final enteredName = await showSaveRecipeDialog(
      context,
      initialName: isBuiltInName ? '' : currentTrimmed,
      fallbackName: isBuiltInName ? defaultName : currentTrimmed,
    );
    if (!mounted || enteredName == null) {
      return;
    }
    final savedName = enteredName.trim().isEmpty
        ? defaultName
        : enteredName.trim();
    try {
      final bridge = ref.read(filmicBridgeServiceProvider);
      final recipeIo = ref.read(filmicRecipeIoServiceProvider);
      final candidate = sourceRecipe.copyWith(
        name: savedName,
        filmStock: stockId,
      );
      final sanitized = bridge.fromJson(bridge.toJson(candidate));
      recipeIo.saveRecipeToFilmicFile(
        recipe: sanitized,
        serializedFilmicJson: bridge.toJson(sanitized),
      );
      controller.refreshSavedFilmicRecipes();
      _showConfirmationSnackBar(
        '${FilmicFilmLabStrings.recipeSavedToastPrefix}'
        '${sanitized.name}'
        '${FilmicFilmLabStrings.recipeSavedToastSuffix}',
      );
    } on Object catch (error, stackTrace) {
      debugPrint(
        '[DarkroomWorkspace] Failed to save capture look as recipe: $error\n$stackTrace',
      );
      _showErrorSnackBar(FilmicErrorSanitizer.sanitize(error));
    }
  }
}
