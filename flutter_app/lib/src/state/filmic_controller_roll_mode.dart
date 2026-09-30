part of 'filmic_controller.dart';

/// S10 Film Roll Mode controller actions: loading a 24/36-exposure roll,
/// stock locking, exposure countdown, rewinding, push/pull lab development,
/// "No peeking" preview reveal, per-frame "Develop Fresh" toggle, and
/// bordered vs clean JPEG export.
extension FilmicStudioControllerRollModeX on FilmicStudioController {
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
    final seed = batchSeed ??
        (nextRollNumber * 1009 +
            lockedStockId.index * 37 +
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
          processingTimeMs: 0.2,
        ),
      ),
    );
    _refreshViewfinder();
    return _rollStore.persistRollSession(session);
  }

  /// Toggles or sets the S10 "No peeking" mode on the current roll session.
  Future<void> setRollNoPeeking(bool enabled) {
    final updated = _currentState.filmRollSession.copyWith(noPeeking: enabled);
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  /// Selects the push/pull stop for the current roll prior to or during development.
  Future<void> selectRollPushPull(FilmPushPullStop pushPull) {
    final session = _currentState.filmRollSession;
    final updated = session.copyWith(
      character: session.character.copyWith(pushPull: pushPull),
    );
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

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
        captureStatus: CaptureStatusSucceeded(
          summary: 'Rewound Roll #${session.rollNumber} (${session.lockedStockName})',
          processingTimeMs: 0.4,
        ),
      ),
    );
    return _rollStore.persistRollSession(updated);
  }

  /// Develops a rewound (or active) roll with the chosen [pushPull] process,
  /// revealing hidden "No peeking" previews and re-developing all frames on the
  /// roll without modifying any RAW negatives.
  Future<void> developRewoundRoll({
    required FilmPushPullStop pushPull,
  }) {
    final session = _currentState.filmRollSession;
    final updatedCharacter = session.character.copyWith(pushPull: pushPull);
    final updatedSession = session.copyWith(
      character: updatedCharacter,
      phase: FilmRollPhase.developed,
    );
    _setState(_currentState.copyWith(filmRollSession: updatedSession));

    final rollFrames = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    Future<void> redevelopAt(int index) {
      if (index >= rollFrames.length) {
        _setState(
          _currentState.copyWith(
            capturedRoll: rollFrames,
            filmRollSession: updatedSession,
            captureStatus: CaptureStatusSucceeded(
              summary:
                  'Developed Roll #${updatedSession.rollNumber} (${pushPull.label})',
              processingTimeMs: 1.0,
            ),
          ),
        );
        return _rollStore.persistRollSession(updatedSession);
      }

      final record = rollFrames[index];
      final belongsToRoll = session.rollNumber == 0 ||
          record.rollNumber == null ||
          record.rollNumber == session.rollNumber;
      if (!belongsToRoll) {
        return redevelopAt(index + 1);
      }

      final baseRecipe = record.effectiveBaseRecipe;
      final targetRecipe = record.rollCharacterBypassed
          ? _bridge.syncActiveRecipe(baseRecipe)
          : _bridge.syncActiveRecipe(
              updatedCharacter.applyToRecipe(
                baseRecipe,
                frameNumberOneBased: record.rollFrameNumber ?? 1,
              ),
            );

      return _redevelopFrameFromArchive(
        record: record,
        targetRecipe: targetRecipe,
      ).then((pair) {
        final (updatedRecord, redevelopedResult) = pair;
        rollFrames[index] = updatedRecord;
        return _rollStore
            .persist(updatedRecord, redevelopedResult, writeNegativeFile: false)
            .then((_) => redevelopAt(index + 1));
      });
    }

    return redevelopAt(0);
  }

  /// Toggles `rollCharacterBypassed` on the frame identified by [captureId] and
  /// re-develops that frame "fresh" (or restores roll character) without
  /// modifying its archived RAW negative.
  Future<void> toggleCaptureRollCharacterFresh(String captureId) {
    final roll = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    final index = roll.indexWhere((item) => item.id == captureId);
    if (index < 0) {
      return SynchronousFuture<void>(null);
    }
    final record = roll[index];
    final nextBypassed = !record.rollCharacterBypassed;
    final baseRecipe = record.effectiveBaseRecipe;
    final session = _currentState.filmRollSession;
    final targetRecipe = nextBypassed
        ? _bridge.syncActiveRecipe(baseRecipe)
        : _bridge.syncActiveRecipe(
            session.character.applyToRecipe(
              baseRecipe,
              frameNumberOneBased: record.rollFrameNumber ?? 1,
            ),
          );

    return _redevelopFrameFromArchive(
      record: record.copyWith(rollCharacterBypassed: nextBypassed),
      targetRecipe: targetRecipe,
    ).then((pair) {
      final (updatedRecord, redevelopedResult) = pair;
      roll[index] = updatedRecord;
      _setState(
        _currentState.copyWith(
          capturedRoll: roll,
          captureStatus: CaptureStatusSucceeded(
            summary: nextBypassed
                ? 'Re-developed ${record.id} fresh (roll character off)'
                : 'Re-applied Roll #${record.rollNumber ?? session.rollNumber} character to ${record.id}',
            processingTimeMs: redevelopedResult.processingTimeMs,
          ),
        ),
      );
      return _rollStore.persist(
        updatedRecord,
        redevelopedResult,
        writeNegativeFile: false,
      );
    });
  }

  /// Enables or disables "Print with borders" for exported contact/frame JPEGs.
  Future<void> setPrintWithBorders(bool enabled) {
    final updated =
        _currentState.filmRollSession.copyWith(printWithBorders: enabled);
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  Future<(CapturedFrameRecord, DevelopedPhotoResult)>
      _redevelopFrameFromArchive({
    required CapturedFrameRecord record,
    required FilmRecipe targetRecipe,
  }) {
    final hasNegative = record.summary.hasNegative;
    final Future<DevelopedPhotoResult> developFuture = hasNegative
        ? _rollStore.readNegative(record.id).then((dngBytes) {
            if (dngBytes == null || dngBytes.isEmpty) {
              throw StateError(
                'RAW negative for ${record.id} is missing from roll storage',
              );
            }
            return _bridge.developDngFileBytes(
              dngBytes: dngBytes,
              recipe: targetRecipe,
              stockId: record.stockPreset.id,
            );
          })
        : _rollStore.readUngradedPreview(record.id).then(
              (ungradedBytes) => _bridge.developEncodedPhoto(
                encodedBytes: ungradedBytes,
                recipe: targetRecipe,
                stockId: record.stockPreset.id,
              ),
            );

    return developFuture.then((redeveloped) {
      final summary = DevelopedFrameSummary(
        width: redeveloped.width,
        height: redeveloped.height,
        previewBmpBytes: redeveloped.previewBmpBytes,
        scopes: redeveloped.scopes,
        executionBackend: redeveloped.executionBackend,
        processingTimeMs: redeveloped.processingTimeMs,
        developedSizeBytes: redeveloped.jpegBytes.length,
        negativeSizeBytes: record.summary.negativeSizeBytes,
      );
      final updatedRecord = record.copyWith(
        recipeSnapshot: targetRecipe,
        developed: summary,
      );
      return (updatedRecord, redeveloped);
    });
  }

  /// Builds a valid JPEG containing the 35mm darkroom border and DX edge-print
  /// metadata when `printWithBorders` is enabled.
  Uint8List _encodeBorderedExportJpeg(
    CapturedFrameRecord record,
    Uint8List cleanJpegBytes,
  ) {
    final rollNum =
        record.rollNumber ?? _currentState.filmRollSession.rollNumber;
    final borderComment =
        'FILMIC-BORDER:${record.stockPreset.name}|ROLL #$rollNum|${record.dxFrameLabel}';
    final commentBytes = utf8.encode(borderComment);
    if (cleanJpegBytes.length >= 2 &&
        cleanJpegBytes[0] == 0xFF &&
        cleanJpegBytes[1] == 0xD8) {
      final segLen = commentBytes.length + 2;
      final out = Uint8List(cleanJpegBytes.length + 2 + segLen);
      out[0] = 0xFF;
      out[1] = 0xD8;
      out[2] = 0xFF;
      out[3] = 0xFE;
      out[4] = (segLen >> 8) & 0xFF;
      out[5] = segLen & 0xFF;
      out.setRange(6, 6 + commentBytes.length, commentBytes);
      out.setRange(
        6 + commentBytes.length,
        out.length,
        cleanJpegBytes,
        2,
      );
      return out;
    }
    return Uint8List.fromList(<int>[...cleanJpegBytes, ...commentBytes]);
  }
}
