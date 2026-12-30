part of 'filmic_controller.dart';

const int _rollBatchSeedPrimeMultiplier = 1009;
const int _stockBatchSeedPrimeMultiplier = 37;
const double _nominalRollDevelopProcessingTimeMs = 1.0;

final class _RollExposureReservation {
  _RollExposureReservation({
    required this.rollNumber,
    required this.rollFrameNumber,
    required this.didAdvanceActiveRoll,
  });

  final int? rollNumber;
  final int rollFrameNumber;
  final bool didAdvanceActiveRoll;
  bool _settled = false;

  bool trySettle() {
    if (_settled) {
      return false;
    }
    _settled = true;
    return true;
  }
}

/// S10 Film Roll Mode controller actions: loading a 24/36-exposure roll,
/// stock locking, exposure countdown, rewinding, push/pull lab development,
/// "No peeking" preview reveal, per-frame "Develop Fresh" toggle, and
/// bordered vs clean JPEG export.
extension FilmicStudioControllerRollModeX on FilmicStudioController {
  (_RollExposureReservation, FilmRollSession) _reserveRollExposureForFrame(
    FilmicStudioState cur,
    int preallocatedFrameNumber,
  ) {
    final (
      :rollNumber,
      :rollFrameNumber,
      :updatedSession,
    ) = _advanceRollSessionForCapture(
      preallocatedFrameNumber,
      baseSession: cur.filmRollSession,
    );
    final reservation = _RollExposureReservation(
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      didAdvanceActiveRoll: cur.filmRollSession.phase == FilmRollPhase.active,
    );
    _reservedRollExposures[preallocatedFrameNumber] = reservation;
    return (reservation, updatedSession);
  }

  void _rollbackReservedExposureForFrame(int? preallocatedFrameNumber) {
    if (preallocatedFrameNumber == null || _session == null) {
      return;
    }
    final reserved = _reservedRollExposures.remove(preallocatedFrameNumber);
    if (reserved == null ||
        !reserved.didAdvanceActiveRoll ||
        !reserved.trySettle()) {
      return;
    }
    final session = _currentState.filmRollSession;
    if (session.rollNumber != reserved.rollNumber ||
        session.exposuresTaken <= 0 ||
        (session.phase != FilmRollPhase.active &&
            session.phase != FilmRollPhase.readyToRewind)) {
      return;
    }
    final prevExposures = session.exposuresTaken - 1;
    final prevPhase = prevExposures < session.capacity.exposures
        ? FilmRollPhase.active
        : session.phase;
    final restored = session.copyWith(
      exposuresTaken: prevExposures,
      phase: prevPhase,
    );
    _setState(_currentState.copyWith(filmRollSession: restored));
    unawaited(_rollStore.persistRollSession(restored));
  }

  /// Loads a new 24- or 36-exposure film roll, locking the currently active
  /// [FilmStockId] for the duration of the roll and persisting to storage.
  Future<void> loadFilmRoll({
    required FilmRollCapacity capacity,
    FilmExpiryLevel expiry = FilmExpiryLevel.fresh,
    bool authenticLeader = false,
    bool? noPeeking,
    int? batchSeed,
  }) {
    final current = _currentState;
    final nextRollNumber = current.filmRollSession.rollNumber + 1;
    final lockedStockId = current.activeStockId;
    final lockedStockName = current.activeStockPreset.name;
    final effectiveNoPeeking = noPeeking ?? current.filmRollSession.noPeeking;
    final seed =
        batchSeed ??
        (nextRollNumber * _rollBatchSeedPrimeMultiplier +
            lockedStockId.index * _stockBatchSeedPrimeMultiplier +
            capacity.exposures);

    final session = FilmRollSession(
      rollNumber: nextRollNumber,
      capacity: capacity,
      lockedStockId: lockedStockId,
      lockedStockName: lockedStockName,
      exposuresTaken: 0,
      phase: FilmRollPhase.active,
      character: FilmRollCharacterConfig(
        batchSeed: seed,
        expiry: expiry,
        pushPull: FilmPushPullStop.boxSpeed,
        authenticLeader: authenticLeader,
      ),
      noPeeking: effectiveNoPeeking,
      printWithBorders: current.filmRollSession.printWithBorders,
    );

    _setState(
      current.copyWith(
        filmRollSession: session,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Loaded Roll #$nextRollNumber (${capacity.label}, $lockedStockName)',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    _persistActiveCameraSession();
    _refreshViewfinder();
    return _rollStore.persistRollSession(session);
  }

  /// Unloads any active or finished S10 film roll (`Off`), unlocking free film
  /// stock selection and returning to normal shooting without modifying already
  /// captured frames.
  Future<void> unloadFilmRoll() {
    final current = _currentState;
    if (!current.filmRollSession.isLoaded) {
      return SynchronousFuture<void>(null);
    }
    final unloaded = FilmRollSession.unloaded(
      rollNumber: current.filmRollSession.rollNumber,
      noPeeking: current.filmRollSession.noPeeking,
      printWithBorders: current.filmRollSession.printWithBorders,
    );
    _setState(
      current.copyWith(
        filmRollSession: unloaded,
        captureStatus: const CaptureStatusSucceeded(
          summary: 'Film Roll Mode Off',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    _persistActiveCameraSession();
    _refreshViewfinder();
    return _rollStore.persistRollSession(unloaded);
  }

  Future<void> _updateAndPersistRollSession(
    FilmRollSession Function(FilmRollSession current) transform,
  ) {
    final updated = transform(_currentState.filmRollSession);
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  /// Toggles or sets the S10 "No peeking" mode on the current roll session.
  Future<void> setRollNoPeeking(bool enabled) =>
      _updateAndPersistRollSession((s) => s.copyWith(noPeeking: enabled));

  /// Selects the push/pull stop for the current roll prior to or during development.
  Future<void> selectRollPushPull(FilmPushPullStop pushPull) =>
      _updateAndPersistRollSession(
        (s) => s.copyWith(character: s.character.copyWith(pushPull: pushPull)),
      );

  /// Rewinds the active or finished film roll.
  ///
  /// Transitions to [FilmRollPhase.rewoundUndeveloped] when `noPeeking` is active
  /// (so previews stay hidden until [developRewoundRoll] is triggered), or
  /// directly to [FilmRollPhase.developed] otherwise.
  Future<void> rewindFilmRoll() {
    final session = _currentState.filmRollSession;
    if (session.phase == FilmRollPhase.unloaded) {
      return SynchronousFuture<void>(null);
    }
    final nextPhase = session.noPeeking
        ? FilmRollPhase.rewoundUndeveloped
        : FilmRollPhase.developed;
    final updated = session.copyWith(phase: nextPhase);
    _setState(
      _currentState.copyWith(
        filmRollSession: updated,
        showRewindRollPromptBanner: false,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Rewound Roll #${session.rollNumber} (${session.lockedStockName})',
          processingTimeMs: AppConstants.nominalRecipeProcessingTimeMs,
        ),
      ),
    );
    return _rollStore.persistRollSession(updated);
  }

  /// 1-tap inline Viewfinder action when a strict "No Peeking" roll reaches
  /// capacity: develops/rewinds the finished roll and immediately loads the
  /// next roll (`rollNumber + 1`) so the photographer can keep shooting.
  Future<void> rewindAndLoadNewRoll() async {
    final session = _currentState.filmRollSession;
    if (session.phase == FilmRollPhase.unloaded) {
      return;
    }
    if (session.arePreviewsHidden) {
      await developRewoundRoll(pushPull: session.character.pushPull);
    }
    await loadFilmRoll(
      capacity: session.capacity,
      expiry: session.character.expiry,
      authenticLeader: session.character.authenticLeader,
      noPeeking: session.noPeeking,
    );
    _setState(_currentState.copyWith(showRewindRollPromptBanner: false));
  }

  FilmRecipe _resolveRollCharacterTargetRecipe({
    required CapturedFrameRecord record,
    required FilmRollCharacterConfig character,
    required bool bypassed,
  }) {
    final baseRecipe = record.effectiveBaseRecipe;
    if (bypassed) {
      return _bridge.sanitize(baseRecipe);
    }
    return _bridge.sanitize(
      character.applyToRecipe(
        baseRecipe,
        frameNumberOneBased: record.rollFrameNumber ?? 1,
      ),
    );
  }

  /// Develops a rewound (or active) roll with the chosen [pushPull] process,
  /// revealing hidden "No peeking" previews and re-developing all frames on the
  /// roll without modifying any RAW negatives or clobbering concurrent roll edits.
  Future<void> developRewoundRoll({required FilmPushPullStop pushPull}) async {
    final session = _currentState.filmRollSession;
    final updatedCharacter = session.character.copyWith(pushPull: pushPull);
    final updatedSession = session.copyWith(
      character: updatedCharacter,
      phase: FilmRollPhase.developed,
    );
    final targetIds = <String>{
      for (final record in _currentState.capturedRoll)
        if ((session.rollNumber == 0 ||
                record.rollNumber == null ||
                record.rollNumber == session.rollNumber) &&
            !record.isDeveloping &&
            !_isFrameCancelledOrTrashed(record.id))
          record.id,
    };
    final markedDevelopingRoll = <CapturedFrameRecord>[
      for (final record in _currentState.capturedRoll)
        targetIds.contains(record.id)
            ? record.copyWith(isDeveloping: true)
            : record,
    ];
    _redevelopingPersistedFrameIds.addAll(targetIds);
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        _currentState.copyWith(
          capturedRoll: markedDevelopingRoll,
          filmRollSession: updatedSession,
          captureStatus: CaptureStatusInProgress(
            stageDescription:
                'Developing Roll #${updatedSession.rollNumber} (${pushPull.label})…',
          ),
        ),
      );
    });

    final redevelopedPairs = <(String, Uint8List)>[];
    try {
      for (final frameId in targetIds) {
        if (_session == null || _isFrameCancelledOrTrashed(frameId)) {
          _redevelopingPersistedFrameIds.remove(frameId);
          continue;
        }
        final liveRecord = _currentState.capturedRoll
            .where((r) => r.id == frameId)
            .firstOrNull;
        if (liveRecord == null) {
          _redevelopingPersistedFrameIds.remove(frameId);
          continue;
        }

        final targetRecipe = _resolveRollCharacterTargetRecipe(
          record: liveRecord,
          character: updatedCharacter,
          bypassed: liveRecord.rollCharacterBypassed,
        );

        final (
          updatedRecord,
          redevelopedResult,
        ) = await _redevelopFrameFromArchive(
          record: liveRecord.copyWith(isDeveloping: false),
          targetRecipe: targetRecipe,
        );
        _redevelopingPersistedFrameIds.remove(frameId);
        if (_session == null ||
            _isFrameCancelledOrTrashed(frameId) ||
            !_currentState.capturedRoll.any((r) => r.id == frameId)) {
          continue;
        }
        final finalizedRecord = updatedRecord.copyWith(isDeveloping: false);
        _clearFramedPreviewCache();
        _replaceRollRecordIfPresent(finalizedRecord);
        redevelopedPairs.add((frameId, redevelopedResult.jpegBytes));
        await _rollStore.persist(
          finalizedRecord,
          redevelopedResult,
          writeNegativeFile: false,
        );
      }
    } finally {
      _redevelopingPersistedFrameIds.removeAll(targetIds);
    }

    if (_session == null) {
      return;
    }
    _clearFramedPreviewCache();
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        _currentState.copyWith(
          filmRollSession: updatedSession,
          captureStatus: CaptureStatusSucceeded(
            summary:
                'Developed Roll #${updatedSession.rollNumber} (${pushPull.label})',
            processingTimeMs: _nominalRollDevelopProcessingTimeMs,
          ),
        ),
      );
    });
    for (final (frameId, restampedBytes) in redevelopedPairs) {
      if (_session == null) {
        break;
      }
      if (_isFrameCancelledOrTrashed(frameId)) {
        continue;
      }
      final latestRecord = _currentState.capturedRoll
          .where((r) => r.id == frameId && !r.isTrashed)
          .firstOrNull;
      if (latestRecord != null && !latestRecord.isImported) {
        await _autoSaveRecordToSystemLibrary(
          latestRecord,
          cleanJpegBytes: restampedBytes,
        );
      }
    }
    await _rollStore.persistRollSession(updatedSession);
  }

  /// Toggles `rollCharacterBypassed` on the frame identified by [captureId] and
  /// re-develops that frame "fresh" (or restores roll character) without
  /// modifying its archived RAW negative.
  Future<void> toggleCaptureRollCharacterFresh(String captureId) async {
    final roll = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    final index = roll.indexWhere((item) => item.id == captureId);
    if (index < 0) {
      return;
    }
    final record = roll[index];
    final nextBypassed = !record.rollCharacterBypassed;
    final session = _currentState.filmRollSession;
    final targetRecipe = _resolveRollCharacterTargetRecipe(
      record: record,
      character: session.character,
      bypassed: nextBypassed,
    );
    final optimisticRecord = record.copyWith(
      rollCharacterBypassed: nextBypassed,
      hasUnsavedEdits: true,
    );
    roll[index] = optimisticRecord;
    final undoBanner = _pushPhotoLookOrFrameQuickUndo(
      label: nextBypassed
          ? '${StringConstants.undoLabelFreshLookPrefix}${record.id}'
          : '${StringConstants.undoLabelRollCharacterPrefix}${record.id}',
      previousPhoto: record,
      needsArchiveRedevelop: true,
    );
    _clearFramedPreviewCache();
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        _currentState.copyWith(
          capturedRoll: roll,
          quickUndoBanner: undoBanner,
          quickUndoStackLabel: undoBanner.label,
          captureStatus: CaptureStatusInProgress(
            stageDescription: nextBypassed
                ? 'Re-developing ${record.id} fresh…'
                : 'Applying roll character to ${record.id}…',
          ),
        ),
      );
    });

    final CapturedFrameRecord updatedRecord;
    final DevelopedPhotoResult redevelopedResult;
    try {
      (updatedRecord, redevelopedResult) = await _redevelopFrameFromArchive(
        record: optimisticRecord,
        targetRecipe: targetRecipe,
      );
    } on Object catch (err) {
      if (_session != null) {
        final revertRoll = List<CapturedFrameRecord>.of(
          _currentState.capturedRoll,
        );
        final revertIdx = revertRoll.indexWhere((item) => item.id == captureId);
        if (revertIdx >= 0 &&
            identical(revertRoll[revertIdx], optimisticRecord)) {
          revertRoll[revertIdx] = record;
          _clearFramedPreviewCache();
          _runWithImplicitRedevelopSuppressed(() {
            _setState(
              _currentState.copyWith(
                capturedRoll: revertRoll,
                captureStatus: CaptureStatusFailed(
                  errorMessage: 'Failed re-developing ${record.id}: $err',
                ),
              ),
            );
          });
        }
      }
      rethrow;
    }
    if (_session == null) {
      return;
    }
    final latestRoll = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    final latestIdx = latestRoll.indexWhere((item) => item.id == captureId);
    if (latestIdx < 0 || !identical(latestRoll[latestIdx], optimisticRecord)) {
      return;
    }
    latestRoll[latestIdx] = updatedRecord;
    _clearFramedPreviewCache();
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        _currentState.copyWith(
          capturedRoll: latestRoll,
          captureStatus: CaptureStatusSucceeded(
            summary: nextBypassed
                ? 'Re-developed ${record.id} fresh (roll character off)'
                : 'Re-applied Roll #${record.rollNumber ?? session.rollNumber} character to ${record.id}',
            processingTimeMs: redevelopedResult.processingTimeMs,
          ),
        ),
      );
    });
    await _rollStore.persist(
      updatedRecord,
      redevelopedResult,
      writeNegativeFile: false,
    );
  }

  /// Enables or disables "Print with borders" for exported contact/frame JPEGs,
  /// keeping [PhotoFrameConfig] synchronized as a Single Source of Truth.
  Future<void> setPrintWithBorders(bool enabled) async {
    final targetPreset = enabled
        ? _currentState.photoFrameConfig.lastActivePreset
        : PhotoFramePreset.off;
    setPhotoFramePreset(targetPreset);
  }
}
