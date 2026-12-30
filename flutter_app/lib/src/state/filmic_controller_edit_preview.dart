part of 'filmic_controller.dart';

const int _editCropSignatureFixedPointScale = 10000;
const int _encodedPhotoPreviewCacheMaxEdge =
    AppConstants.dngPreviewSessionMaxLongEdgePx;
final Uint8List _cachedEncodedPhotoSentinel = Uint8List(0);

enum _EncodedPreviewSourceKind { originalJpeg, ungradedPreview }

final class _CachedEncodedPreviewEntry {
  const _CachedEncodedPreviewEntry({
    required this.controllerHash,
    required this.captureId,
    required this.sourceKind,
    required this.byteLength,
    required this.bytesIdentityHash,
    required this.previewMaxLongEdge,
    required this.cacheEpoch,
  });

  final int controllerHash;
  final String captureId;
  final _EncodedPreviewSourceKind sourceKind;
  final int byteLength;
  final int bytesIdentityHash;
  final int previewMaxLongEdge;
  final int cacheEpoch;

  bool matches({
    required int controllerHash,
    required String captureId,
    required _EncodedPreviewSourceKind sourceKind,
    required Uint8List bytes,
    required int previewMaxLongEdge,
    required int currentEpoch,
  }) =>
      this.controllerHash == controllerHash &&
      this.captureId == captureId &&
      this.sourceKind == sourceKind &&
      byteLength == bytes.length &&
      bytesIdentityHash == identityHashCode(bytes) &&
      this.previewMaxLongEdge == previewMaxLongEdge &&
      cacheEpoch == currentEpoch;
}

_CachedEncodedPreviewEntry? _activeCachedEncodedPreview;

int _dngDecodeSignature(FilmRecipe recipe) => Object.hash(
  recipe.dpcThreshold,
  recipe.gicThreshold,
  recipe.highlightReconstruct,
  recipe.lensShadingR,
  recipe.lensShadingG,
  recipe.lensShadingB,
  recipe.blackLevel,
  recipe.captureSharpening,
  recipe.chromaticAberrationAmount,
  recipe.lensCorrection,
);

int _previewFramingSignature(
  String targetId,
  FilmRecipe recipe,
  double cropFactor,
) => Object.hash(
  targetId,
  recipe.framingMask,
  recipe.desqueezeRatio,
  (cropFactor * _editCropSignatureFixedPointScale).round(),
);

/// Interactive Darkroom-to-Film-Lab preview grading and cached linear DNG
/// preview session lifecycle for [FilmicStudioController].
extension FilmicStudioControllerEditPreviewX on FilmicStudioController {
  /// Grades the photo being edited from its compact ungraded preview buffer
  /// using a single-slot latest-wins coalescer while the user scrubs sliders.
  ///
  /// Full-resolution redevelopment is deliberately *not* triggered here: it
  /// runs once when the edit session is committed ([finishPhotoEdit]), so a
  /// slow full-res result can never overwrite a newer preview, and the worker
  /// stays free for previews while scrubbing.
  void _scheduleInteractivePhotoPreviewGrade() {
    _fullResRedevelopDebounceTimer?.cancel();
    final selectedVideo = _currentState.selectedVideoClip;
    final videoClip = selectedVideo == null
        ? null
        : (_currentState.capturedVideoClips
                  .where((c) => c.id == selectedVideo.id)
                  .firstOrNull ??
              (selectedVideo.isStacked
                  ? selectedVideo.copyWith()
                  : selectedVideo));
    if (videoClip != null) {
      _scheduleInteractiveVideoPreviewGrade(videoClip);
      return;
    }
    final current = _currentState.selectedCapture;
    if (current == null) {
      return;
    }
    if (_isGradingPhotoPreview) {
      _pendingPhotoPreviewGrade = true;
      return;
    }
    final targetId = current.id;
    final gradedRecipe = _sanitizeStillPhotoRecipe(_currentState.activeRecipe);
    final gradedStock = _currentState.activeStockPreset;
    final gradedPushPull = _currentState.activePushPullStop;
    final activeLut = _snapshotActiveCustomLut();
    final previewLutId = activeLut.hasActiveLut
        ? activeLut.activeSavedCubeLutId
        : null;
    final previewLutMix = activeLut.hasActiveLut ? activeLut.mixStrength : null;
    if (_captureWorker.runsSynchronouslyInTests) {
      _replaceRollRecord(
        current.copyWith(
          stockPreset: gradedStock,
          recipeSnapshot: gradedRecipe,
          pushPullStop: gradedPushPull,
          savedCubeLutId: previewLutId,
          clearSavedCubeLutId: previewLutId == null,
          customLutMixStrength: previewLutMix,
          clearCustomLutMixStrength: previewLutMix == null,
        ),
      );
    }
    _isGradingPhotoPreview = true;
    _pendingPhotoPreviewGrade = false;
    final generation = ++_photoPreviewGeneration;
    final baseEffectiveRecipe = current.showFullNegative
        ? gradedRecipe.copyWith(
            framingMask: FramingAspectRatio.openGate.toRust(),
          )
        : gradedRecipe;
    final isScrubbing = isFilmLabActivelyEditingNotifier.value;
    final effectiveRecipe = isScrubbing
        ? FilmLabInteractiveEditTracker.resolvePreviewRecipe(
            baseEffectiveRecipe,
          )
        : baseEffectiveRecipe;
    if (isScrubbing) {
      _armInteractiveLodReleaseRefresh();
    }

    final Future<DevelopedPhotoResult> gradeFuture = _developPhotoPreviewGrade(
      current: current,
      targetId: targetId,
      effectiveRecipe: effectiveRecipe,
      stockId: gradedStock.id,
      isScrubbing: isScrubbing,
    );

    unawaited(
      gradeFuture
          .then(
            (previewResult) => _applyPhotoPreviewGradeResult(
              targetId: targetId,
              generation: generation,
              gradedStock: gradedStock,
              gradedRecipe: gradedRecipe,
              gradedPushPull: gradedPushPull,
              previewResult: previewResult,
              isScrubbing: isScrubbing,
            ),
            onError: (Object err, StackTrace _) {
              debugPrint(
                'FilmicStudioController: interactive photo preview grade failed: $err',
              );
            },
          )
          .whenComplete(() {
            _isGradingPhotoPreview = false;
            if (_pendingPhotoPreviewGrade && _session != null) {
              _pendingPhotoPreviewGrade = false;
              _scheduleInteractivePhotoPreviewGrade();
            }
          }),
    );
  }

  /// Active DNG preview grade long-edge cap resolved via Rust `lod_interact` SSOT
  /// (returns the cached half-res scrub long edge during drags and the full idle
  /// session long edge on pointer-up, without closing/reopening the session).
  @visibleForTesting
  int? get debugActiveDngPreviewSessionMaxEdge =>
      _activeDngGradeMaxEdgeByController[this] ??
      _activeDngSessionMaxEdgeByController[this];

  /// Active cached Rust linear DNG preview session handle (stays constant across
  /// slider pointer-down, half-res LOD scrubbing, and pointer-up full-res settle).
  @visibleForTesting
  BigInt? get debugActiveDngPreviewSessionId => _activeDngPreviewSessionId;

  /// Closes and frees any cached Rust linear DNG preview session, invalidating
  /// in-flight opens so a late worker completion immediately closes itself.
  ///
  /// Pass `detachLodReleaseListener: false` during mid-scrub session reopens
  /// (e.g. RAW `dpcThreshold`/`gicThreshold`/`blackLevel` or LOD edge changes)
  /// so pointer-up / pointer-cancel always triggers the full-quality re-render.
  /// Invalidates encoded non-DNG preview sentinel tracking owned by `this` controller.
  void _clearEncodedPhotoPreviewCache() {
    if (_activeCachedEncodedPreview?.controllerHash == identityHashCode(this)) {
      _activeCachedEncodedPreview = null;
    }
    _originalJpegEditCache[this] = null;
  }

  Future<DevelopedPhotoResult> _developEncodedPreviewWithCache({
    required String targetId,
    required _EncodedPreviewSourceKind sourceKind,
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId stockId,
    required double cropFactor,
    required int jpegQuality,
  }) async {
    final ctrlHash = identityHashCode(this);
    final cached = _activeCachedEncodedPreview;
    if (encodedBytes.isNotEmpty &&
        cached != null &&
        cached.matches(
          controllerHash: ctrlHash,
          captureId: targetId,
          sourceKind: sourceKind,
          bytes: encodedBytes,
          previewMaxLongEdge: _encodedPhotoPreviewCacheMaxEdge,
          currentEpoch: FilmicBridgeService.decodedPhotoCacheEpoch,
        )) {
      try {
        return await _captureWorker.developEncodedPhotoCropped(
          encodedBytes: _cachedEncodedPhotoSentinel,
          recipe: recipe,
          stockId: stockId,
          cropFactor: cropFactor,
          jpegQuality: jpegQuality,
        );
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: cached encoded preview sentinel miss for $targetId ($err); retrying with full bytes',
        );
        if (identical(_activeCachedEncodedPreview, cached)) {
          _activeCachedEncodedPreview = null;
        }
      }
    }
    final result = await _captureWorker.developEncodedPhotoCropped(
      encodedBytes: encodedBytes,
      recipe: recipe,
      stockId: stockId,
      cropFactor: cropFactor,
      jpegQuality: jpegQuality,
    );
    if (encodedBytes.isNotEmpty && _session != null) {
      _activeCachedEncodedPreview = _CachedEncodedPreviewEntry(
        controllerHash: ctrlHash,
        captureId: targetId,
        sourceKind: sourceKind,
        byteLength: encodedBytes.length,
        bytesIdentityHash: identityHashCode(encodedBytes),
        previewMaxLongEdge: _encodedPhotoPreviewCacheMaxEdge,
        cacheEpoch: FilmicBridgeService.decodedPhotoCacheEpoch,
      );
    }
    return result;
  }

  void _closeActiveDngPreviewSession({bool detachLodReleaseListener = true}) {
    if (detachLodReleaseListener) {
      _clearEncodedPhotoPreviewCache();
      final lodListener = _lodReleaseListenerByController[this];
      if (lodListener != null) {
        isFilmLabActivelyEditingNotifier.removeListener(lodListener);
        _lodReleaseListenerByController[this] = null;
      }
    }
    _dngPreviewSessionEpoch += 1;
    final sessionId = _activeDngPreviewSessionId;
    _activeDngPreviewSessionId = null;
    _activeDngPreviewSessionCaptureId = null;
    _activeDngDecodeSignature = null;
    _activeDngSessionMaxEdgeByController[this] = null;
    _activeDngGradeMaxEdgeByController[this] = null;
    _activeDngUngradedFramingSignature = null;
    _inFlightDngPreviewSessionOpen = null;
    if (sessionId != null && RustLib.instance.initialized) {
      unawaited(
        _captureWorker.closeDngPreviewSession(sessionId).catchError((
          Object err,
        ) {
          debugPrint(
            'FilmicStudioController: closeDngPreviewSession($sessionId) failed: $err',
          );
          return false;
        }),
      );
    }
  }

  int _resolveInteractiveDngSessionMaxEdge(CapturedFrameRecord current) {
    final preEdit = _photoRecordBeforeEdit?.id == current.id
        ? _photoRecordBeforeEdit!
        : current;
    final srcW = math.max(
      AppConstants.dngPreviewSessionMaxLongEdgePx,
      preEdit.developed.width,
    );
    final srcH = math.max(
      AppConstants.dngPreviewSessionMaxLongEdgePx,
      preEdit.developed.height,
    );
    final (lodW, lodH) = FilmLabInteractiveEditTracker.resolvePreviewDims(
      fullWidth: srcW,
      fullHeight: srcH,
      targetMaxEdge: AppConstants.dngPreviewSessionMaxLongEdgePx,
    );
    return math.max(lodW, lodH);
  }

  Future<BigInt?> _ensureDngPreviewSessionId({
    required String targetId,
    required Uint8List rawBytes,
    required FilmRecipe recipe,
    required int maxLongEdge,
  }) async {
    final decodeSig = _dngDecodeSignature(recipe);
    if (_activeDngPreviewSessionCaptureId == targetId &&
        _activeDngDecodeSignature == decodeSig &&
        _activeDngSessionMaxEdgeByController[this] == maxLongEdge) {
      final existingId = _activeDngPreviewSessionId;
      if (existingId != null) {
        return existingId;
      }
      final inFlight = _inFlightDngPreviewSessionOpen;
      if (inFlight != null) {
        return inFlight;
      }
    } else if (_activeDngPreviewSessionId != null ||
        _inFlightDngPreviewSessionOpen != null) {
      _closeActiveDngPreviewSession(detachLodReleaseListener: false);
    }

    final epoch = _dngPreviewSessionEpoch;
    _activeDngPreviewSessionCaptureId = targetId;
    _activeDngDecodeSignature = decodeSig;
    _activeDngSessionMaxEdgeByController[this] = maxLongEdge;
    final openFuture = () async {
      try {
        final info = await _captureWorker.openDngPreviewSession(
          dngBytes: rawBytes,
          recipe: recipe,
          maxLongEdge: maxLongEdge,
        );
        if (_session == null || epoch != _dngPreviewSessionEpoch) {
          if (RustLib.instance.initialized) {
            unawaited(
              _captureWorker.closeDngPreviewSession(info.sessionId).catchError((
                Object err,
              ) {
                debugPrint(
                  'FilmicStudioController: closing stale DNG session ${info.sessionId} failed: $err',
                );
                return false;
              }),
            );
          }
          return null;
        }
        _activeDngPreviewSessionId = info.sessionId;
        return info.sessionId;
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: openDngPreviewSession($targetId) failed: $err',
        );
        if (epoch == _dngPreviewSessionEpoch) {
          _activeDngPreviewSessionCaptureId = null;
          _activeDngDecodeSignature = null;
          _activeDngSessionMaxEdgeByController[this] = null;
        }
        return null;
      } finally {
        if (epoch == _dngPreviewSessionEpoch) {
          _inFlightDngPreviewSessionOpen = null;
        }
      }
    }();
    _inFlightDngPreviewSessionOpen = openFuture;
    return openFuture;
  }

  Future<DevelopedPhotoResult> _developPhotoPreviewGrade({
    required CapturedFrameRecord current,
    required String targetId,
    required FilmRecipe effectiveRecipe,
    required FilmStockId stockId,
    required bool isScrubbing,
  }) async {
    final effectiveCropFactor = current.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : current.cropFactor;
    final framingSig = _previewFramingSignature(
      targetId,
      effectiveRecipe,
      effectiveCropFactor,
    );
    final previewQuality =
        (_activeDngUngradedFramingSignature != framingSig ||
            !current.developed.hasInMemoryUngradedPreview)
        ? AppConstants.livePreviewJpegQuality
        : AppConstants.livePreviewGradedOnlyQuality;
    if (current.summary.hasNegative) {
      final rawBytes = await _loadRawNegativeForEdit(targetId);
      if (rawBytes != null && rawBytes.isNotEmpty) {
        const sessionMaxEdge = AppConstants.dngPreviewSessionMaxLongEdgePx;
        final interactiveLongEdge = isScrubbing
            ? _resolveInteractiveDngSessionMaxEdge(current)
            : 0;
        final scrubMaxLongEdge =
            (isScrubbing &&
                interactiveLongEdge > 0 &&
                interactiveLongEdge < sessionMaxEdge)
            ? interactiveLongEdge
            : 0;
        final sessionId = await _ensureDngPreviewSessionId(
          targetId: targetId,
          rawBytes: rawBytes,
          recipe: effectiveRecipe,
          maxLongEdge: sessionMaxEdge,
        );
        if (sessionId != null) {
          _activeDngGradeMaxEdgeByController[this] = scrubMaxLongEdge > 0
              ? scrubMaxLongEdge
              : sessionMaxEdge;
          try {
            return await _captureWorker.gradeDngPreviewSessionWithLod(
              sessionId: sessionId,
              recipe: effectiveRecipe,
              stockId: stockId,
              cropFactor: effectiveCropFactor,
              jpegQuality: previewQuality,
              scrubMaxLongEdge: scrubMaxLongEdge,
            );
          } on Object catch (err) {
            debugPrint(
              'FilmicStudioController: gradeDngPreviewSession($sessionId) failed ($err); reopening once',
            );
            _closeActiveDngPreviewSession(detachLodReleaseListener: false);
            final reopenedId = await _ensureDngPreviewSessionId(
              targetId: targetId,
              rawBytes: rawBytes,
              recipe: effectiveRecipe,
              maxLongEdge: sessionMaxEdge,
            );
            if (reopenedId != null) {
              _activeDngGradeMaxEdgeByController[this] = scrubMaxLongEdge > 0
                  ? scrubMaxLongEdge
                  : sessionMaxEdge;
              return _captureWorker.gradeDngPreviewSessionWithLod(
                sessionId: reopenedId,
                recipe: effectiveRecipe,
                stockId: stockId,
                cropFactor: effectiveCropFactor,
                jpegQuality: AppConstants.livePreviewJpegQuality,
                scrubMaxLongEdge: scrubMaxLongEdge,
              );
            }
          }
        }
        return _captureWorker.developDngFileBytesCropped(
          dngBytes: rawBytes,
          recipe: effectiveRecipe,
          stockId: stockId,
          cropFactor: effectiveCropFactor,
          jpegQuality: previewQuality,
        );
      }
    }
    final preEdit = _photoRecordBeforeEdit?.id == targetId
        ? _photoRecordBeforeEdit!
        : current;
    final originalCrop = preEdit.cropFactor;
    final preEditRecipe = preEdit.recipeSnapshot;
    final needsOriginalSource =
        (effectiveCropFactor - originalCrop).abs() >
            LayoutConstants.fineFloatComparisonEpsilon ||
        effectiveRecipe.typedFramingMask != FramingAspectRatio.openGate ||
        effectiveRecipe.typedDesqueezeRatio !=
            AnamorphicDesqueezeFactor.spherical1_0x ||
        preEdit.cropFactor >
            LayoutConstants.unscaledCropFactor +
                LayoutConstants.fineFloatComparisonEpsilon ||
        preEditRecipe.typedFramingMask != FramingAspectRatio.openGate ||
        preEditRecipe.typedDesqueezeRatio !=
            AnamorphicDesqueezeFactor.spherical1_0x;
    if (needsOriginalSource) {
      final cachedOriginal = _originalJpegEditCache[this];
      final Uint8List? originalJpeg;
      if (cachedOriginal != null && cachedOriginal.id == targetId) {
        originalJpeg = cachedOriginal.bytes;
      } else {
        originalJpeg = await _rollStore.readOriginalJpeg(targetId);
        if (originalJpeg != null && originalJpeg.isNotEmpty) {
          _originalJpegEditCache[this] = (id: targetId, bytes: originalJpeg);
        }
      }
      if (originalJpeg != null && originalJpeg.isNotEmpty) {
        return _developEncodedPreviewWithCache(
          targetId: targetId,
          sourceKind: _EncodedPreviewSourceKind.originalJpeg,
          encodedBytes: originalJpeg,
          recipe: effectiveRecipe,
          stockId: stockId,
          cropFactor: effectiveCropFactor,
          jpegQuality: previewQuality,
        );
      }
    }
    final ungradedBytes = await _loadUngradedPreviewForEdit(current, targetId);
    final relativeCrop = originalCrop > 0.0
        ? (effectiveCropFactor / originalCrop).clamp(
            LayoutConstants.unscaledCropFactor,
            LayoutConstants.maxEditCropFactor,
          )
        : LayoutConstants.unscaledCropFactor;
    return _developEncodedPreviewWithCache(
      targetId: targetId,
      sourceKind: _EncodedPreviewSourceKind.ungradedPreview,
      encodedBytes: ungradedBytes,
      recipe: effectiveRecipe,
      stockId: stockId,
      cropFactor: relativeCrop,
      jpegQuality: previewQuality,
    );
  }

  void _applyPhotoPreviewGradeResult({
    required String targetId,
    required int generation,
    required FilmStockPreset gradedStock,
    required FilmRecipe gradedRecipe,
    required FilmPushPullStop gradedPushPull,
    required DevelopedPhotoResult previewResult,
    required bool isScrubbing,
  }) {
    if (_session == null ||
        generation != _photoPreviewGeneration ||
        !_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    final idx = _currentState.capturedRoll.indexWhere(
      (record) => record.id == targetId,
    );
    if (idx < 0) {
      return;
    }
    final record = _currentState.capturedRoll[idx];
    if (!isScrubbing && previewResult.ungradedBmpBytes.isNotEmpty) {
      final effectiveRecipe = record.showFullNegative
          ? gradedRecipe.copyWith(
              framingMask: FramingAspectRatio.openGate.toRust(),
            )
          : gradedRecipe;
      final effectiveCrop = record.showFullNegative
          ? LayoutConstants.unscaledCropFactor
          : record.cropFactor;
      _activeDngUngradedFramingSignature = _previewFramingSignature(
        targetId,
        effectiveRecipe,
        effectiveCrop,
      );
    }
    final updatedLut = _snapshotActiveCustomLut();
    final updatedLutId = updatedLut.hasActiveLut
        ? updatedLut.activeSavedCubeLutId
        : null;
    final updatedLutMix = updatedLut.hasActiveLut
        ? updatedLut.mixStrength
        : null;
    final updatedRecord = record.copyWith(
      stockPreset: gradedStock,
      recipeSnapshot: gradedRecipe,
      pushPullStop: gradedPushPull,
      savedCubeLutId: updatedLutId,
      clearSavedCubeLutId: updatedLutId == null,
      customLutMixStrength: updatedLutMix,
      clearCustomLutMixStrength: updatedLutMix == null,
      developed: DevelopedFrameSummary(
        width: previewResult.width > 0
            ? previewResult.width
            : record.developed.width,
        height: previewResult.height > 0
            ? previewResult.height
            : record.developed.height,
        previewBmpBytes: previewResult.previewBmpBytes,
        ungradedBmpBytes: previewResult.ungradedBmpBytes.isNotEmpty
            ? previewResult.ungradedBmpBytes
            : (record.developed.ungradedBmpBytes.isNotEmpty
                  ? record.developed.ungradedBmpBytes
                  : (_cachedUngradedPreviewId == targetId
                        ? _cachedUngradedPreviewBytes
                        : null)),
        scopes: previewResult.scopes,
        executionBackend: previewResult.executionBackend,
        processingTimeMs: previewResult.processingTimeMs,
        developedSizeBytes: record.developed.developedSizeBytes,
        negativeSizeBytes: record.developed.negativeSizeBytes,
      ),
    );
    _replaceRollRecord(updatedRecord);
  }

  Future<Uint8List?> _loadRawNegativeForEdit(String targetId) async {
    if (_cachedRawNegativeId == targetId &&
        _cachedRawNegativeBytes != null &&
        _cachedRawNegativeBytes!.isNotEmpty) {
      return _cachedRawNegativeBytes;
    }
    try {
      final bytes = await _rollStore.readNegative(targetId);
      if (bytes != null && bytes.isNotEmpty) {
        _cachedRawNegativeId = targetId;
        _cachedRawNegativeBytes = bytes;
        return bytes;
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: reading RAW negative for edit ($targetId) failed: $err',
      );
    }
    final fallbackPath = _fileBackedCapturePaths[targetId]?.dngPath;
    if (fallbackPath != null) {
      final diskBytes = await _recipeIo.tryReadBinaryFileAsync(fallbackPath);
      if (diskBytes != null && diskBytes.isNotEmpty) {
        _cachedRawNegativeId = targetId;
        _cachedRawNegativeBytes = diskBytes;
        return diskBytes;
      }
    }
    return null;
  }

  Future<Uint8List> _loadUngradedPreviewForEdit(
    CapturedFrameRecord current,
    String targetId,
  ) {
    if (_cachedUngradedPreviewId == targetId &&
        _cachedUngradedPreviewBytes != null &&
        _cachedUngradedPreviewBytes!.isNotEmpty) {
      return SynchronousFuture<Uint8List>(_cachedUngradedPreviewBytes!);
    }
    final preEdit = _photoRecordBeforeEdit;
    if (preEdit != null &&
        preEdit.id == targetId &&
        preEdit.developed.ungradedBmpBytes.isNotEmpty) {
      _cachedUngradedPreviewId = targetId;
      _cachedUngradedPreviewBytes = preEdit.developed.ungradedBmpBytes;
      return SynchronousFuture<Uint8List>(preEdit.developed.ungradedBmpBytes);
    }
    return _rollStore.readUngradedPreview(targetId).then((bytes) {
      if (bytes.isNotEmpty) {
        _cachedUngradedPreviewId = targetId;
        _cachedUngradedPreviewBytes = bytes;
        return bytes;
      }
      if (current.developed.ungradedBmpBytes.isNotEmpty) {
        _cachedUngradedPreviewId = targetId;
        _cachedUngradedPreviewBytes = current.developed.ungradedBmpBytes;
        return current.developed.ungradedBmpBytes;
      }
      return bytes;
    });
  }

  void _armInteractiveLodReleaseRefresh() {
    if (_lodReleaseListenerByController[this] != null) {
      return;
    }
    late final VoidCallback onEditStateChanged;
    onEditStateChanged = () {
      if (isFilmLabActivelyEditingNotifier.value) {
        return;
      }
      isFilmLabActivelyEditingNotifier.removeListener(onEditStateChanged);
      if (identical(
        _lodReleaseListenerByController[this],
        onEditStateChanged,
      )) {
        _lodReleaseListenerByController[this] = null;
      }
      if (_session != null && _currentState.filmLabGradesSelectedPhoto) {
        _scheduleInteractivePhotoPreviewGrade();
      }
    };
    _lodReleaseListenerByController[this] = onEditStateChanged;
    isFilmLabActivelyEditingNotifier.addListener(onEditStateChanged);
  }

  void _scheduleInteractiveVideoPreviewGrade(VideoRollItem videoClip) =>
      _gradeInteractiveVideoPreview(videoClip);
}

final Expando<({String id, Uint8List bytes})> _originalJpegEditCache =
    Expando<({String id, Uint8List bytes})>('originalJpegEditCache');
final Expando<VoidCallback> _lodReleaseListenerByController =
    Expando<VoidCallback>('lodReleaseListenerByController');
final Expando<int> _activeDngSessionMaxEdgeByController = Expando<int>(
  'activeDngSessionMaxEdge',
);
final Expando<int> _activeDngGradeMaxEdgeByController = Expando<int>(
  'activeDngGradeMaxEdge',
);
