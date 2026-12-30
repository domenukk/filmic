part of 'filmic_controller.dart';

const double _maxEditableLatitudeAbsDeg = 90.0;
const double _maxEditableLongitudeAbsDeg = 180.0;
const int _maxEditableUtcOffsetAbsMinutes = 840;
const Duration _oneShotGpsColdGrantTimeout = Duration(seconds: 4);
const String _clearedVideoLocationTempSuffix = '.loc_scrub.tmp';
const String _webBlobUrlPrefix = 'blob:';
const String _httpUrlPrefix = 'http://';
const String _httpsUrlPrefix = 'https://';

String Function() _buildScrubVideoLocationOnlyFileTask(
  String inputPath,
  String outputPath,
) =>
    () => PhotoMetadataStripper.scrubVideoLocationOnlyFileForShare(
      inputPath,
      outputPath,
    );

typedef _QuickLookTarget = ({
  FilmStockPreset stock,
  FilmRecipe recipe,
  FilmPushPullStop pushPullStop,
});

/// Inline Darkroom metadata editing (`caption`, `captureTimestamp`, `GPS`) and
/// quick film simulation / push-pull application (`S52.2a`) with Quick Undo.
extension FilmicStudioControllerMetadataEditX on FilmicStudioController {
  /// Parses human GPS coordinate input via Rust SSOT [`parseUserGpsCoordinates`].
  GpsCoordinates? parseUserGpsCoordinatesInput(String rawInput) =>
      _bridge.parseUserGpsCoordinates(rawInput);

  /// Parses human civil timestamp input via Rust SSOT [`parseUserCaptureTimestamp`].
  CaptureTimestamp? parseUserCaptureTimestampInput(
    String rawInput, {
    int? defaultUtcOffsetMinutes,
  }) {
    final fallbackOffset =
        defaultUtcOffsetMinutes ??
        _selectedRollItemUtcOffsetMinutes() ??
        _clockNow().timeZoneOffset.inMinutes;
    return _bridge.parseUserCaptureTimestamp(
      rawInput,
      defaultUtcOffsetMinutes: fallbackOffset.clamp(
        -_maxEditableUtcOffsetAbsMinutes,
        _maxEditableUtcOffsetAbsMinutes,
      ),
    );
  }

  int? _selectedRollItemUtcOffsetMinutes() =>
      switch (_currentStateOrNull?.selectedRollItem) {
        PhotoRollItem(:final photo) => photo.utcOffsetMinutes,
        VideoRollItem(:final utcOffsetMinutes) => utcOffsetMinutes,
        null => null,
      };

  Iterable<String?> _basenamesExcluding(String excludedId) sync* {
    final c = _currentStateOrNull;
    if (c == null) return;
    for (final f in <CapturedFrameRecord>[
      ...c.capturedRoll,
      ...c.trashedRoll,
    ]) {
      if (f.id != excludedId) yield f.exportBasename;
    }
    for (final v in <VideoRollItem>[
      ...c.capturedVideoClips,
      ...c.trashedVideoClips,
    ]) {
      if (v.id != excludedId) yield v.exportBasename;
    }
  }

  List<VideoRollItem> _commitVideoUndoAndState({
    required int videoIndex,
    required VideoRollItem previousClip,
    required VideoRollItem updatedClip,
    required String undoLabel,
  }) {
    final banner = _pushPhotoLookOrFrameQuickUndo(
      label: undoLabel,
      previousVideo: previousClip,
      needsArchiveRedevelop: false,
    );
    final updatedVideos = List<VideoRollItem>.of(
      _currentState.capturedVideoClips,
    )..[videoIndex] = updatedClip;
    _commitTrashOrUndoState(
      _currentState.copyWith(
        capturedVideoClips: updatedVideos,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
      ),
    );
    return updatedVideos;
  }

  Future<bool> _editSelectedRollItemMetadata({
    required CapturedFrameRecord? Function(CapturedFrameRecord photo) onPhoto,
    required VideoRollItem? Function(VideoRollItem clip) onVideo,
    required String Function(String itemId) buildUndoLabel,
    bool clearFramedCache = false,
  }) async {
    final current = _currentStateOrNull;
    final selected = current?.selectedRollItem;
    if (current == null || selected == null) return false;
    switch (selected) {
      case PhotoRollItem(:final photo):
        if (photo.isDeveloping) return false;
        final idx = current.capturedRoll.indexWhere((r) => r.id == photo.id);
        if (idx < 0) return false;
        final livePhoto = current.capturedRoll[idx];
        final updatedPhoto = onPhoto(livePhoto);
        if (updatedPhoto == null) return true;
        final banner = _pushPhotoLookOrFrameQuickUndo(
          label: buildUndoLabel(livePhoto.id),
          previousPhoto: livePhoto,
          needsArchiveRedevelop: false,
        );
        if (clearFramedCache) _clearFramedPreviewCache();
        final updatedRoll = List<CapturedFrameRecord>.of(current.capturedRoll)
          ..[idx] = updatedPhoto;
        _commitTrashOrUndoState(
          current.copyWith(
            capturedRoll: updatedRoll,
            quickUndoBanner: banner,
            quickUndoStackLabel: banner.label,
          ),
        );
        await _persistEditedPhotoMetadata(updatedPhoto);
        return true;
      case VideoRollItem(:final id):
        final vIdx = current.capturedVideoClips.indexWhere((c) => c.id == id);
        if (vIdx < 0) return false;
        final liveClip = current.capturedVideoClips[vIdx];
        final updatedClip = onVideo(liveClip);
        if (updatedClip == null) return true;
        final updatedVideos = _commitVideoUndoAndState(
          videoIndex: vIdx,
          previousClip: liveClip,
          updatedClip: updatedClip,
          undoLabel: buildUndoLabel(liveClip.id),
        );
        await _persistEditedVideoClips(updatedVideos);
        return true;
    }
  }

  /// Updates (or clears when empty/whitespace) the user caption of the selected
  /// Darkroom photo or video clip, invalidating the framed preview cache and
  /// losslessly re-stamping stored EXIF/XMP metadata on disk.
  Future<bool> updateSelectedRollItemCaption(String rawCaption) {
    final normalized = CapturedFrameRecord.normalizeUserCaption(rawCaption);
    final prefix = normalized != null
        ? StringConstants.undoLabelCaptionPrefix
        : StringConstants.undoLabelClearedCaptionPrefix;
    return _editSelectedRollItemMetadata(
      onPhoto: (p) => p.userCaption == normalized
          ? null
          : p.copyWith(
              userCaption: normalized,
              clearUserCaption: normalized == null,
              hasUnsavedEdits: true,
            ),
      onVideo: (c) => c.userCaption == normalized
          ? null
          : c.copyWith(
              userCaption: normalized,
              clearUserCaption: normalized == null,
              hasUnsavedEdits: true,
            ),
      buildUndoLabel: (id) => '$prefix$id',
      clearFramedCache: true,
    );
  }

  /// Parses [rawInput] via Rust `parseUserCaptureTimestamp` and updates the
  /// selected Darkroom item's UTC capture instant and civil UTC offset.
  Future<bool> updateSelectedRollItemCaptureTimestampInput(String rawInput) {
    final parsed = parseUserCaptureTimestampInput(rawInput);
    if (parsed == null) return SynchronousFuture<bool>(false);
    return _updateSelectedRollItemCaptureDateTime(
      DateTime.fromMillisecondsSinceEpoch(
        parsed.unixEpochMs.toInt(),
        isUtc: true,
      ),
      utcOffsetMinutes: parsed.utcOffsetMinutes,
    );
  }

  Future<bool> _updateSelectedRollItemCaptureDateTime(
    DateTime newInstantUtc, {
    required int utcOffsetMinutes,
  }) {
    if (utcOffsetMinutes.abs() > _maxEditableUtcOffsetAbsMinutes) {
      return SynchronousFuture<bool>(false);
    }
    final utc = newInstantUtc.toUtc();
    String nextStem(String id) => FmcMediaNaming.nextUniqueBasename(
      utc,
      _basenamesExcluding(id),
      utcOffsetMinutes: utcOffsetMinutes,
    );
    return _editSelectedRollItemMetadata(
      onPhoto: (p) =>
          (p.capturedAt == utc && p.utcOffsetMinutes == utcOffsetMinutes)
          ? null
          : p.copyWith(
              capturedAt: utc,
              utcOffsetMinutes: utcOffsetMinutes,
              exportBasename: nextStem(p.id),
              hasUnsavedEdits: true,
            ),
      onVideo: (c) =>
          (c.capturedAt == utc && c.utcOffsetMinutes == utcOffsetMinutes)
          ? null
          : c.copyWith(
              capturedAt: utc,
              utcOffsetMinutes: utcOffsetMinutes,
              exportBasename: nextStem(c.id),
              hasUnsavedEdits: true,
            ),
      buildUndoLabel: (id) => '${StringConstants.undoLabelTimestampPrefix}$id',
      clearFramedCache: true,
    );
  }

  static bool _isValidGpsCoordinates(GpsCoordinates c) =>
      c.latitudeDeg.isFinite &&
      c.latitudeDeg.abs() <= _maxEditableLatitudeAbsDeg &&
      c.longitudeDeg.isFinite &&
      c.longitudeDeg.abs() <= _maxEditableLongitudeAbsDeg &&
      (c.altitudeM == null || c.altitudeM!.isFinite);

  /// Updates the geographic coordinates of the selected Darkroom item and
  /// losslessly re-stamps EXIF GPS + XMP `filmic:GpsIso6709` on disk.
  Future<bool> updateSelectedRollItemLocation(GpsCoordinates coordinates) {
    if (!_isValidGpsCoordinates(coordinates)) {
      return SynchronousFuture<bool>(false);
    }
    return _editSelectedRollItemMetadata(
      onPhoto: (p) => p.gps == coordinates
          ? null
          : p.copyWith(gps: coordinates, hasUnsavedEdits: true),
      onVideo: (c) => c.gps == coordinates
          ? null
          : c.copyWith(gps: coordinates, hasUnsavedEdits: true),
      buildUndoLabel: (id) => '${StringConstants.undoLabelLocationPrefix}$id',
    );
  }

  /// Parses [rawInput] via Rust `parseUserGpsCoordinates` and updates location.
  Future<bool> updateSelectedRollItemLocationInput(String rawInput) {
    final parsed = parseUserGpsCoordinatesInput(rawInput);
    return parsed != null
        ? updateSelectedRollItemLocation(parsed)
        : SynchronousFuture<bool>(false);
  }

  /// Clears GPS coordinates from the selected Darkroom item and strips disk EXIF/XMP/video GPS.
  Future<bool> clearSelectedRollItemLocation() async {
    VideoRollItem? clearedVideo;
    final edited = await _editSelectedRollItemMetadata(
      onPhoto: (p) => p.gps == null
          ? null
          : p.copyWith(clearGps: true, hasUnsavedEdits: true),
      onVideo: (c) {
        if (c.gps == null) {
          return null;
        }
        final updated = c.copyWith(clearGps: true, hasUnsavedEdits: true);
        clearedVideo = updated;
        return updated;
      },
      buildUndoLabel: (id) =>
          '${StringConstants.undoLabelClearedLocationPrefix}$id',
    );
    if (edited && clearedVideo != null) {
      await _scrubClearedVideoLocationOnDisk(clearedVideo!);
    }
    return edited;
  }

  /// Scrubs GPS / ISO-6709 location atoms in-place on disk for a Darkroom
  /// video clip whose location was explicitly cleared by the photographer.
  Future<void> _scrubClearedVideoLocationOnDisk(VideoRollItem item) async {
    if (kIsWeb) {
      return;
    }
    final candidatePaths = <String>{
      item.videoFilePath.trim(),
      if (item.developedVideoPath != null) item.developedVideoPath!.trim(),
    };
    for (final path in candidatePaths) {
      final lower = path.toLowerCase();
      if (path.isEmpty ||
          lower.startsWith(_webBlobUrlPrefix) ||
          lower.startsWith(_httpUrlPrefix) ||
          lower.startsWith(_httpsUrlPrefix)) {
        continue;
      }
      if (_recipeIo.fileByteLength(path) <= 0) {
        continue;
      }
      final tempPath = '$path$_clearedVideoLocationTempSuffix';
      try {
        await runNativeRustOffload(
          _buildScrubVideoLocationOnlyFileTask(path, tempPath),
          interactive: false,
        );
        _recipeIo.replaceFileIfExists(
          sourceTempPath: tempPath,
          destinationPath: path,
        );
      } on Object catch (err) {
        _recipeIo.deleteFileIfExists(tempPath);
        debugPrint(
          'FilmicStudioController: video location scrub skipped for ${item.id} ($path): $err',
        );
      }
    }
  }

  /// Queries current device GPS coordinates (requesting permission first when
  /// needed) and applies them if locked; returns `false` if denied/unavailable,
  /// superseded by a newer tap, or if the user switched to another Darkroom item.
  ///
  /// When continuous GPS tagging is off (`GpsTaggingMode.off`) and no fresh
  /// cached fix is immediately available after a cold permission grant, opens a
  /// temporary subscription on [_gpsLocationService.locationStream] inside
  /// `try/finally` until the first locked fix (or [coldFixTimeout]) and tears
  /// it down unconditionally so continuous GPS tracking never leaks.
  Future<bool> applyCurrentDeviceGpsToSelectedItem({
    @visibleForTesting Duration coldFixTimeout = _oneShotGpsColdGrantTimeout,
  }) async {
    final initial = _currentStateOrNull;
    final selected = initial?.selectedRollItem;
    if (initial == null ||
        selected == null ||
        (selected is PhotoRollItem && selected.photo.isDeveloping)) {
      return false;
    }
    final session = _session;
    final targetItemId = selected.id;
    _cancelActiveOneShotGpsWait?.call();
    final requestEpoch = ++_oneShotGpsRequestEpoch;

    bool isRequestStillValid() =>
        session != null &&
        identical(_session, session) &&
        requestEpoch == _oneShotGpsRequestEpoch &&
        _currentState.selectedRollItem?.id == targetItemId;

    if (initial.gpsFixStatus != GpsFixStatus.locked) {
      final outcome = await _gpsLocationService.requestLocationPermission();
      if (!outcome.isGranted || !isRequestStillValid()) {
        return false;
      }
    }
    var snapshot = await _gpsLocationService.queryCurrentLocation();
    if (!isRequestStillValid()) {
      return false;
    }
    if (!snapshot.hasFix && initial.gpsFixStatus == GpsFixStatus.locked) {
      final outcome = await _gpsLocationService.requestLocationPermission();
      if (!outcome.isGranted || !isRequestStillValid()) {
        return false;
      }
      snapshot = await _gpsLocationService.queryCurrentLocation();
      if (!isRequestStillValid()) {
        return false;
      }
    }
    if (!snapshot.hasFix &&
        snapshot.status != GpsFixStatus.denied &&
        isRequestStillValid()) {
      snapshot = await _awaitOneShotLockedGpsFix(
        initialSnapshot: snapshot,
        timeout: coldFixTimeout,
      );
    }
    if (!isRequestStillValid() ||
        !snapshot.hasFix ||
        snapshot.coordinates == null) {
      return false;
    }
    return updateSelectedRollItemLocation(snapshot.coordinates!);
  }

  Future<GpsLocationSnapshot> _awaitOneShotLockedGpsFix({
    required GpsLocationSnapshot initialSnapshot,
    required Duration timeout,
  }) async {
    final completer = Completer<GpsLocationSnapshot>();
    void cancelWait() {
      if (!completer.isCompleted) {
        completer.complete(initialSnapshot);
      }
    }

    _cancelActiveOneShotGpsWait = cancelWait;
    StreamSubscription<GpsLocationSnapshot>? tempSub;
    Timer? timeoutTimer;
    try {
      tempSub = _gpsLocationService.locationStream.listen(
        (update) {
          if (completer.isCompleted) {
            return;
          }
          if (update.hasFix || update.status == GpsFixStatus.denied) {
            completer.complete(update);
          }
        },
        onError: (Object err, StackTrace st) {
          debugPrint(
            'FilmicStudioController: one-shot GPS warmup stream error: $err\n$st',
          );
          if (!completer.isCompleted) {
            completer.complete(initialSnapshot);
          }
        },
      );
      timeoutTimer = Timer(timeout, () {
        if (!completer.isCompleted) {
          completer.complete(initialSnapshot);
        }
      });
      return await completer.future;
    } finally {
      if (identical(_cancelActiveOneShotGpsWait, cancelWait)) {
        _cancelActiveOneShotGpsWait = null;
      }
      timeoutTimer?.cancel();
      if (tempSub != null) {
        await tempSub.cancel();
      }
    }
  }

  Future<Uint8List> _regradeVideoPosterForQuickEdit({
    required VideoRollItem clip,
    required FilmRecipe targetRecipe,
    required FilmStockId stockId,
  }) async {
    final frameCount = clip.recordedFrameBmps.length;
    final clampedIdx = frameCount > 0
        ? clip.selectedPreviewFrameIndex.clamp(0, frameCount - 1)
        : 0;
    final sourceBmp = frameCount > 0
        ? clip.recordedFrameBmps[clampedIdx]
        : clip.posterBmpBytes;
    if (sourceBmp.isEmpty) return clip.posterBmpBytes;
    try {
      if (clip.is10BitLog) {
        final effectiveSource = _resolveEffectiveLogSource(
          clip.logSource,
          clip.logSourceLabel,
        );
        final graded = await _tryDevelopLogPosterFrame(
          sourceClip: clip.copyWith(posterBmpBytes: sourceBmp),
          effectiveRecipe: targetRecipe,
          resolvedLogSource: effectiveSource,
          effectiveStockId: stockId,
        );
        return (graded != null && graded.isNotEmpty)
            ? graded
            : clip.posterBmpBytes;
      }
      final previewRecipe =
          targetRecipe.typedLogMode == SensorLogMode.linearScene
          ? targetRecipe
          : targetRecipe.copyWith(logMode: SensorLogMode.linearScene.toRust());
      final developed = await _captureWorker.developEncodedPhoto(
        encodedBytes: sourceBmp,
        recipe: previewRecipe,
        stockId: stockId,
        jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
      );
      return developed.previewBmpBytes.isNotEmpty
          ? developed.previewBmpBytes
          : clip.posterBmpBytes;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: quick video poster grade fallback for ${clip.id}: $err',
      );
      return clip.posterBmpBytes;
    }
  }

  Future<void> _applySelectedRollItemQuickLook({
    required String undoLabel,
    bool forceVideoApply = false,
    required _QuickLookTarget? Function(
      FilmStockId stockId,
      FilmRecipe recipe,
      FilmPushPullStop pushPullStop,
    )
    resolveTarget,
  }) async {
    final current = _currentStateOrNull;
    final selected = current?.selectedRollItem;
    if (current == null || selected == null) return;
    switch (selected) {
      case PhotoRollItem(:final photo):
        if (photo.isDeveloping) return;
        final idx = current.capturedRoll.indexWhere((r) => r.id == photo.id);
        if (idx < 0) return;
        final livePhoto = current.capturedRoll[idx];
        final target = resolveTarget(
          livePhoto.stockPreset.id,
          livePhoto.recipeSnapshot,
          livePhoto.pushPullStop,
        );
        if (target == null) return;
        final optimisticRoll = List<CapturedFrameRecord>.of(
          current.capturedRoll,
        );
        optimisticRoll[idx] = livePhoto.copyWith(
          stockPreset: target.stock,
          pushPullStop: target.pushPullStop,
          recipeSnapshot: target.recipe,
          clearEditDocument: true,
          hasUnsavedEdits: true,
        );
        final banner = _pushPhotoLookOrFrameQuickUndo(
          label: undoLabel,
          previousPhoto: livePhoto,
          needsArchiveRedevelop: true,
          coalesceRedevelopForFrameId: livePhoto.id,
        );
        _clearFramedPreviewCache();
        _runWithImplicitRedevelopSuppressed(() {
          _commitTrashOrUndoState(
            current.copyWith(
              capturedRoll: optimisticRoll,
              quickUndoBanner: banner,
              quickUndoStackLabel: banner.label,
            ),
          );
        });
        await _redevelopCapture(
          captureId: livePhoto.id,
          recipe: target.recipe,
          stock: target.stock,
          pushPullStop: target.pushPullStop,
          clearEditDocument: true,
        );
      case VideoRollItem(:final id):
        final vIdx = current.capturedVideoClips.indexWhere((c) => c.id == id);
        if (vIdx < 0) return;
        final liveClip = current.capturedVideoClips[vIdx];
        final target = resolveTarget(
          liveClip.stockId,
          liveClip.recipeSnapshot,
          liveClip.pushPullStop,
        );
        if (target == null) return;
        if (!forceVideoApply &&
            liveClip.stockId == target.stock.id &&
            liveClip.pushPullStop == target.pushPullStop &&
            _bridge.toJson(liveClip.recipeSnapshot) ==
                _bridge.toJson(target.recipe)) {
          return;
        }
        final nextPoster = await _regradeVideoPosterForQuickEdit(
          clip: liveClip,
          targetRecipe: target.recipe,
          stockId: target.stock.id,
        );
        if (_session == null) return;
        final latestIdx = _currentState.capturedVideoClips.indexWhere(
          (c) => c.id == id,
        );
        if (latestIdx < 0) return;
        final nextScopes = _bridge.computeScopesFromBmpBytes(
          nextPoster,
          awbAlgorithm: _currentState.awbAlgorithm,
        );
        final updatedClip = _currentState.capturedVideoClips[latestIdx]
            .copyWith(
              stockId: target.stock.id,
              pushPullStop: target.pushPullStop,
              recipeSnapshot: target.recipe,
              posterBmpBytes: nextPoster,
              scopes: nextScopes,
              hasUnsavedEdits: true,
            );
        final updatedVideos = _commitVideoUndoAndState(
          videoIndex: latestIdx,
          previousClip: liveClip,
          updatedClip: updatedClip,
          undoLabel: undoLabel,
        );
        await _persistEditedVideoClips(updatedVideos);
        if (_session != null &&
            liveClip.fileStatus == VideoClipFileStatus.recorded &&
            _cameraService.supportsVideoDevelop) {
          unawaited(
            cancelVideoDevelop(
              liveClip.id,
            ).then((_) => developVideoClip(liveClip.id)),
          );
        }
    }
  }

  /// Applies [stockId] to the selected Darkroom photo or video clip in place
  /// without mutating the live camera's viewfinder film stock.
  Future<void> applyQuickFilmStockToSelectedItem(FilmStockId stockId) {
    final preset = _bridge.presetForStock(stockId);
    return _applySelectedRollItemQuickLook(
      undoLabel: '${StringConstants.undoLabelStockPrefix}${preset.name}',
      resolveTarget: (curStockId, curRecipe, curPushPull) {
        final unpushed = curPushPull.removeFromRecipe(curRecipe);
        final merged = preset.recipe.applyFilmSimPreservingRawDevelop(unpushed);
        final recipe = _bridge.sanitize(curPushPull.applyToBaseRecipe(merged));
        if (curStockId == stockId &&
            _bridge.toJson(recipe) == _bridge.toJson(curRecipe)) {
          return null;
        }
        return (stock: preset, recipe: recipe, pushPullStop: curPushPull);
      },
    );
  }

  /// Applies [stop] (`Pull −1`, `Normal`, `Push +1`, `Push +2`) to the selected
  /// Darkroom photo or video clip in place without mutating the live camera look.
  Future<void> applyQuickPushPullToSelectedItem(FilmPushPullStop stop) =>
      _applySelectedRollItemQuickLook(
        undoLabel: '${StringConstants.undoLabelProcessPrefix}${stop.label}',
        resolveTarget: (curStockId, curRecipe, curPushPull) {
          if (curPushPull == stop) return null;
          final unpushed = curPushPull.removeFromRecipe(curRecipe);
          return (
            stock: _bridge.presetForStock(curStockId),
            recipe: _bridge.sanitize(stop.applyToBaseRecipe(unpushed)),
            pushPullStop: stop,
          );
        },
      );

  static PhotoFrameConfig? _resolveSelectedPhotoPrintFrameOverride({
    required FrbPhotoEditDocument previousDoc,
    required FrbPhotoEditDocument nextDoc,
    required PhotoFrameConfig baseConfig,
  }) {
    final hadFrame = previousDoc.modifiers.any(
      (m) => m.kind == ModifierKind.printFrame,
    );
    final frameMod = nextDoc.modifiers
        .where((m) => m.kind == ModifierKind.printFrame)
        .lastOrNull;
    if (!hadFrame && frameMod == null) {
      return null;
    }
    final isActive =
        frameMod != null &&
        frameMod.enabled &&
        frameMod.blendMode != ModifierBlendMode.stripToZero &&
        frameMod.printFrameStyle != PhotoFrameStyle.none;
    final preset = isActive
        ? _photoFramePresetFromRustStyle(frameMod.printFrameStyle)
        : PhotoFramePreset.off;
    return baseConfig.copyWith(
      preset: preset,
      lastActivePreset: preset == PhotoFramePreset.off
          ? baseConfig.lastActivePreset
          : preset,
      showFilmSimulation: isActive
          ? frameMod.printFrameVisibility.showFilmSimulation
          : baseConfig.showFilmSimulation,
      showExposureMetadata: isActive
          ? frameMod.printFrameVisibility.showExposureMetadata
          : baseConfig.showExposureMetadata,
      showCaptionLabel: isActive
          ? frameMod.printFrameVisibility.showCaptionLabel
          : baseConfig.showCaptionLabel,
    );
  }

  /// Applies an inline CLI-spec modifier (`grain:strip`, `mist:0.25`,
  /// `push:+1.0`, `border:35mm`) strictly onto the selected Darkroom photo or
  /// video clip (toggling off if already active) with Quick Undo and archive
  /// redevelopment, without mutating the live camera's `activeRecipe`.
  Future<bool> applyInlineModifierSpecToSelectedItem(
    String spec, {
    String? undoLabel,
  }) async {
    try {
      final modifier = parseModifierCliSpec(spec: spec);
      return await _applyEditDocumentMutationToSelectedItem(
        undoLabel: undoLabel ?? 'Filter: ${modifier.kind.shortLabel}',
        transform: (doc) {
          final matching = doc.modifiers
              .where((m) => _modifiersMatchInlineSpec(m, modifier))
              .firstOrNull;
          if (matching != null) {
            return removeDocumentModifier(
              doc: doc,
              id: matching.id,
              isStockLocked: false,
            );
          }
          return upsertDocumentModifier(
            doc: doc,
            modifier: modifier,
            isStockLocked: false,
          );
        },
      );
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] applyInlineModifierSpecToSelectedItem($spec) failed: $err',
      );
      return false;
    }
  }

  /// Applies a saved [FrbSavedFilterStackDocument] strictly onto the selected
  /// Darkroom photo or video clip with Quick Undo and archive redevelopment,
  /// without mutating the live camera's `activeRecipe`.
  Future<bool> applySavedFilterStackToSelectedItem(
    FrbSavedFilterStackDocument stack, {
    bool append = false,
  }) async {
    try {
      return await _applyEditDocumentMutationToSelectedItem(
        undoLabel: 'Stack: ${stack.name}',
        transform: (doc) => applyFilterStackToDocument(
          doc: doc,
          stack: stack,
          append: append,
          isStockLocked: false,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] applySavedFilterStackToSelectedItem(${stack.name}) failed: $err',
      );
      return false;
    }
  }

  Future<bool> _applyEditDocumentMutationToSelectedItem({
    required String undoLabel,
    required FrbPhotoEditDocument Function(FrbPhotoEditDocument doc) transform,
  }) async {
    final current = _currentStateOrNull;
    final selected = current?.selectedRollItem;
    if (current == null || selected == null) {
      return false;
    }
    switch (selected) {
      case PhotoRollItem(:final photo):
        if (photo.isDeveloping) {
          return false;
        }
        final idx = current.capturedRoll.indexWhere((r) => r.id == photo.id);
        if (idx < 0) {
          return false;
        }
        final livePhoto = current.capturedRoll[idx];
        final baseDoc =
            livePhoto.editDocument ??
            decomposeRecipeToEditDocument(recipe: livePhoto.recipeSnapshot);
        final nextDoc = transform(baseDoc);
        final compiled = _bridge.sanitize(
          _sanitizeStillPhotoRecipe(compilePhotoEditDocument(doc: nextDoc)),
        );
        final currentFrameConfig = frameConfigForCapture(livePhoto);
        final nextFrameConfig = _resolveSelectedPhotoPrintFrameOverride(
          previousDoc: baseDoc,
          nextDoc: nextDoc,
          baseConfig: currentFrameConfig,
        );
        final recipeChanged = !areFilmRecipesValueEqual(
          compiled,
          livePhoto.recipeSnapshot,
        );
        final frameChanged =
            nextFrameConfig != null && nextFrameConfig != currentFrameConfig;
        if (!recipeChanged &&
            !frameChanged &&
            nextDoc == livePhoto.editDocument) {
          return true;
        }
        final updatedPhoto = livePhoto.copyWith(
          recipeSnapshot: compiled,
          editDocument: nextDoc,
          frameConfigOverride: frameChanged
              ? nextFrameConfig
              : livePhoto.frameConfigOverride,
          hasUnsavedEdits: true,
        );
        final updatedRoll = List<CapturedFrameRecord>.of(current.capturedRoll)
          ..[idx] = updatedPhoto;
        final banner = _pushPhotoLookOrFrameQuickUndo(
          label: undoLabel,
          previousPhoto: livePhoto,
          needsArchiveRedevelop: recipeChanged,
          coalesceRedevelopForFrameId: recipeChanged ? livePhoto.id : null,
        );
        _clearFramedPreviewCache();
        _runWithImplicitRedevelopSuppressed(() {
          _commitTrashOrUndoState(
            current.copyWith(
              capturedRoll: updatedRoll,
              quickUndoBanner: banner,
              quickUndoStackLabel: banner.label,
            ),
          );
        });
        if (recipeChanged) {
          await _redevelopCapture(
            captureId: livePhoto.id,
            recipe: compiled,
            stock: livePhoto.stockPreset,
            pushPullStop: livePhoto.pushPullStop,
            editDocumentOverride: nextDoc,
          );
        } else {
          await _persistEditedPhotoMetadata(updatedPhoto);
        }
        return true;
      case VideoRollItem(:final id):
        final vIdx = current.capturedVideoClips.indexWhere((c) => c.id == id);
        if (vIdx < 0) {
          return false;
        }
        final liveClip = current.capturedVideoClips[vIdx];
        final baseDoc = decomposeRecipeToEditDocument(
          recipe: liveClip.recipeSnapshot,
        );
        final nextDoc = transform(baseDoc);
        final compiled = _bridge.sanitize(
          compilePhotoEditDocument(doc: nextDoc),
        );
        if (areFilmRecipesValueEqual(compiled, liveClip.recipeSnapshot)) {
          return true;
        }
        final nextPoster = await _regradeVideoPosterForQuickEdit(
          clip: liveClip,
          targetRecipe: compiled,
          stockId: liveClip.stockId,
        );
        if (_session == null) {
          return false;
        }
        final latestIdx = _currentState.capturedVideoClips.indexWhere(
          (c) => c.id == id,
        );
        if (latestIdx < 0) {
          return false;
        }
        final nextScopes = _bridge.computeScopesFromBmpBytes(
          nextPoster,
          awbAlgorithm: _currentState.awbAlgorithm,
        );
        final updatedClip = _currentState.capturedVideoClips[latestIdx]
            .copyWith(
              recipeSnapshot: compiled,
              posterBmpBytes: nextPoster,
              scopes: nextScopes,
              hasUnsavedEdits: true,
            );
        final updatedVideos = _commitVideoUndoAndState(
          videoIndex: latestIdx,
          previousClip: liveClip,
          updatedClip: updatedClip,
          undoLabel: undoLabel,
        );
        await _persistEditedVideoClips(updatedVideos);
        if (_session != null &&
            liveClip.fileStatus == VideoClipFileStatus.recorded &&
            _cameraService.supportsVideoDevelop) {
          unawaited(
            cancelVideoDevelop(
              liveClip.id,
            ).then((_) => developVideoClip(liveClip.id)),
          );
        }
        return true;
    }
  }
}
