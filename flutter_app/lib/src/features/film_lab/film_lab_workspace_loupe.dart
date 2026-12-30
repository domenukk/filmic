part of 'film_lab_workspace.dart';

extension _FilmLabWorkspaceLoupeX on _FilmLabWorkspaceState {
  void _ensureUngradedPreviewLoaded(
    FilmicStudioController controller,
    CapturedFrameRecord capture,
  ) {
    if (capture.summary.hasInMemoryUngradedPreview) {
      _loadingUngradedFrameId = null;
      _loadedUngradedFrameId = capture.id;
      _loadedUngradedBmpBytes = capture.summary.ungradedBmpBytes;
      unawaited(GaplessBmpImage.prewarmCache(capture.summary.ungradedBmpBytes));
      return;
    }
    final requestedId = capture.id;
    if (_loadingUngradedFrameId == requestedId ||
        (_loadedUngradedFrameId == requestedId &&
            _loadedUngradedBmpBytes != null)) {
      return;
    }
    _loadingUngradedFrameId = requestedId;
    controller
        .loadUngradedPreview(requestedId)
        .then(
          (bytes) {
            if (_loadingUngradedFrameId == requestedId) {
              _loadingUngradedFrameId = null;
            }
            if (!mounted) {
              return;
            }
            unawaited(GaplessBmpImage.prewarmCache(bytes));
            _mutateFilmLabState(() {
              _loadedUngradedFrameId = requestedId;
              _loadedUngradedBmpBytes = bytes;
            });
          },
          onError: (Object error, StackTrace stackTrace) {
            if (_loadingUngradedFrameId == requestedId) {
              _loadingUngradedFrameId = null;
            }
            debugPrint(
              '[FilmLabWorkspace] Failed to load ungraded preview for ${capture.id}: $error\n$stackTrace',
            );
          },
        );
  }

  void _syncFullResLoupeNeed(
    FilmicStudioController controller,
    FilmicStudioState studioState,
    CapturedFrameRecord? photo,
    bool loupeActive,
  ) {
    final eligible =
        loupeActive &&
        photo != null &&
        !controller.hasUncommittedFilmLabEdits(photo) &&
        !studioState.editHistory.canUndo &&
        studioState.activeRecipe == photo.recipeSnapshot &&
        studioState.activeStockId == photo.stockPreset.id &&
        !photo.isDeveloping &&
        !photo.isRawOnly &&
        photo.photoFormat != PhotoFileFormat.jxl;
    if (!eligible) {
      if (_loadedFullResFrameId != null || _loadingFullResFrameId != null) {
        final prevBytes = _loadedFullResBytes;
        _mutateFilmLabState(() {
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
            final state = ref.read(filmicStudioControllerProvider);
            final currentPhoto = state.selectedCapture;
            if (currentPhoto?.id != frameId ||
                !state.focusExposureHud.darkroomOneToOneLoupeActive ||
                controller.hasUncommittedFilmLabEdits(currentPhoto!) ||
                state.editHistory.canUndo ||
                state.activeRecipe != currentPhoto.recipeSnapshot ||
                state.activeStockId != currentPhoto.stockPreset.id) {
              return;
            }
            final prevBytes = _loadedFullResBytes;
            _mutateFilmLabState(() {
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
              '[FilmLabWorkspace] Full-res loupe load skipped for $frameId: $err',
            );
          }),
    );
  }

  LoupeRoiCropResult? _resolveFilmLabLoupeRoiCrop(
    FilmicStudioState studioState,
    CapturedFrameRecord? selectedCapture,
  ) {
    if (selectedCapture == null ||
        _loupeRoiFrameId != selectedCapture.id ||
        _loupeRoiRenderedRecipe != studioState.activeRecipe ||
        _loupeRoiRenderedStockId != studioState.activeStockId) {
      return null;
    }
    return _loupeRoiCrop;
  }

  void _syncFilmLabLoupeRoi({
    required FilmicStudioController controller,
    required FilmicStudioState studioState,
    required CapturedFrameRecord? selectedCapture,
    required bool loupeActive,
    Offset? viewportNormalizedOverride,
  }) {
    if (!loupeActive ||
        selectedCapture == null ||
        selectedCapture.isDeveloping ||
        studioState.selectedVideoClip != null) {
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
        _lastLoupeRoiRecipe = null;
        _lastLoupeRoiStockId = null;
        _loupeRoiRenderedRecipe = null;
        _loupeRoiRenderedStockId = null;
      }
      return;
    }
    final frameId = selectedCapture.id;
    final viewportNormalized =
        viewportNormalizedOverride ??
        studioState.focusExposureHud.darkroomLoupeNormalized;
    final frameChanged = _loupeRoiFrameId != frameId;
    final posChanged =
        _lastLoupeRoiPosition == null ||
        (viewportNormalized - _lastLoupeRoiPosition!).distance >
            LayoutConstants.fineFloatComparisonEpsilon;
    final lookChanged =
        _lastLoupeRoiRecipe != studioState.activeRecipe ||
        _lastLoupeRoiStockId != studioState.activeStockId;
    if (!frameChanged && !posChanged && !lookChanged) {
      return;
    }
    if (frameChanged || lookChanged) {
      _loupeRoiGeneration += 1;
      _loupeRoiCrop = null;
      _loupeRoiNotifier.value = null;
    }
    _loupeRoiFrameId = frameId;
    _lastLoupeRoiPosition = viewportNormalized;
    _lastLoupeRoiRecipe = studioState.activeRecipe;
    _lastLoupeRoiStockId = studioState.activeStockId;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _dispatchFilmLabLoupeRoiRequest(controller);
      }
    });
  }

  void _dispatchFilmLabLoupeRoiRequest(FilmicStudioController controller) {
    final latestState = ref.read(filmicStudioControllerProvider);
    if (!latestState.focusExposureHud.darkroomOneToOneLoupeActive ||
        !latestState.filmLabGradesSelectedPhoto ||
        latestState.selectedVideoClip != null) {
      _loupeRoiGeneration += 1;
      _loupeRoiPendingRefresh = false;
      return;
    }
    final latestCapture = latestState.selectedCapture;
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
    final requestedRecipe = latestState.activeRecipe;
    final requestedStockId = latestState.activeStockId;
    final viewportNorm = latestState.focusExposureHud.darkroomLoupeNormalized;
    final aspectRatio = latestCapture.summary.height > 0
        ? latestCapture.summary.width / latestCapture.summary.height
        : LayoutConstants.defaultSensorAspectRatio;
    final effectiveViewportSize = _lastFilmLabPreviewViewportSize.isEmpty
        ? _lastFilmLabViewportSize
        : _lastFilmLabPreviewViewportSize;
    final imageNorm =
        DarkroomOneToOneLoupeOverlay.resolveImageNormalizedPosition(
          viewportNormalized: viewportNorm,
          viewportSize: effectiveViewportSize,
          frameAspectRatio: aspectRatio,
          isChromeHidden: _lastFilmLabLoupeChromeHidden,
        );
    final edgePx =
        (DarkroomOneToOneLoupeOverlay.innerLoupeDiameterLogicalPx *
                _lastFilmLabDpr)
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
            recipeOverride: requestedRecipe,
            stockIdOverride: requestedStockId,
          )
          .then((roi) {
            if (!mounted || generation != _loupeRoiGeneration || roi == null) {
              return;
            }
            final postState = ref.read(filmicStudioControllerProvider);
            if (!postState.focusExposureHud.darkroomOneToOneLoupeActive ||
                !postState.filmLabGradesSelectedPhoto ||
                postState.selectedCapture?.id != frameId ||
                postState.activeRecipe != requestedRecipe ||
                postState.activeStockId != requestedStockId) {
              return;
            }
            _loupeRoiFrameId = frameId;
            _loupeRoiRenderedRecipe = requestedRecipe;
            _loupeRoiRenderedStockId = requestedStockId;
            _loupeRoiCrop = roi;
            _loupeRoiNotifier.value = roi;
          })
          .catchError((Object err, StackTrace _) {
            debugPrint(
              '[FilmLabWorkspace] 1:1 ROI loupe render failed for $frameId: $err',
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
              _dispatchFilmLabLoupeRoiRequest(controller);
            }
          }),
    );
  }
}
