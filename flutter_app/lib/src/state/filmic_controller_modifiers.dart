part of 'filmic_controller.dart';

const int _autoSolveMaxSampledVideoFrames = 7;
const double _modifierCompareEpsilon = 1e-3;
const String _defaultSavedFilterStackName = 'Filter Stack';

final Expando<bool> _deferredEditDocDirtyByController =
    Expando<bool>('deferredEditDocDirty');
final Expando<VoidCallback> _editDocReleaseListenerByController =
    Expando<VoidCallback>('editDocReleaseListener');

String _autoSolveHistoryTitle(AutoSolveKind kind) => switch (kind) {
      AutoSolveKind.whiteBalance => 'Auto WB',
      AutoSolveKind.tone => 'Auto Tone',
      AutoSolveKind.denoise => 'Auto Denoise',
      AutoSolveKind.level => 'Auto Level',
      AutoSolveKind.dust => 'Auto Dust',
      AutoSolveKind.negativeDmin => 'Auto Border',
    };

bool _modifiersMatchInlineSpec(
  FrbRecipeModifier existing,
  FrbRecipeModifier parsed,
) {
  if (!existing.enabled ||
      existing.kind != parsed.kind ||
      existing.blendMode != parsed.blendMode) {
    return false;
  }
  if (existing.blendMode == ModifierBlendMode.stripToZero) {
    return true;
  }
  return switch (parsed.kind) {
    ModifierKind.printFrame =>
      existing.printFrameStyle == parsed.printFrameStyle,
    ModifierKind.pushPull =>
      (existing.pushPullStops - parsed.pushPullStops).abs() <=
          _modifierCompareEpsilon,
    ModifierKind.spectralGlass =>
      existing.spectralGlassFilter == parsed.spectralGlassFilter,
    ModifierKind.monoContrastGlass =>
      existing.monoContrastFilter == parsed.monoContrastFilter,
    ModifierKind.crossProcess =>
      existing.crossProcessMode == parsed.crossProcessMode,
    ModifierKind.paperToner => existing.paperToner == parsed.paperToner &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.bleachBypass => existing.bleachBypassMode ==
            parsed.bleachBypassMode &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.infrared => existing.infraredMode == parsed.infraredMode &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.solarization => existing.solarizationMode ==
            parsed.solarizationMode &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.opticalMist => existing.mistProfile == parsed.mistProfile &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.filmGrain => existing.grainGauge == parsed.grainGauge &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.halation => existing.halationBounces ==
            parsed.halationBounces &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.denoise => (existing.denoiseLuma - parsed.denoiseLuma).abs() <=
            _modifierCompareEpsilon &&
        (existing.denoiseChroma - parsed.denoiseChroma).abs() <=
            _modifierCompareEpsilon,
    ModifierKind.lensFlare =>
      (existing.flareAnamorphicStreak - parsed.flareAnamorphicStreak).abs() <=
              _modifierCompareEpsilon &&
          (existing.flareGhostIntensity - parsed.flareGhostIntensity).abs() <=
              _modifierCompareEpsilon,
    ModifierKind.customCubeLut => existing.customLutPath ==
            parsed.customLutPath &&
        (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
    ModifierKind.glassDiffusion ||
    ModifierKind.lightLeak ||
    ModifierKind.vignette ||
    ModifierKind.clarity ||
    ModifierKind.dehaze =>
      (existing.strength - parsed.strength).abs() <= _modifierCompareEpsilon,
  };
}

/// Thin controller bridge delegating 100% of 3-layer [FrbPhotoEditDocument],
/// Layer-3 [FrbRecipeModifier] stack mutations, saved Filter Stack persistence,
/// batch roll application, and one-shot editable Layer-1 Auto-Assist solvers
/// (including flicker-free clip-locked video solves) to the Rust SSOT.
extension FilmicStudioControllerModifiersX on FilmicStudioController {
  bool get _isRollStockLocked =>
      !_currentState.filmLabGradesSelectedPhoto &&
      _currentState.filmRollSession.isStockLocked;

  bool get _shouldDeferEditDocResync =>
      isFilmLabActivelyEditingNotifier.value &&
      _currentState.activeFilmLabSection != FilmLabSection.splitToning;

  void _clearDeferredEditDocResyncTracking({bool detachListener = true}) {
    _deferredEditDocDirtyByController[this] = false;
    if (!detachListener) {
      return;
    }
    final listener = _editDocReleaseListenerByController[this];
    if (listener != null) {
      isFilmLabActivelyEditingNotifier.removeListener(listener);
      _editDocReleaseListenerByController[this] = null;
    }
  }

  void _armDeferredEditDocReleaseFlush() {
    if (_editDocReleaseListenerByController[this] != null) {
      return;
    }
    late final VoidCallback onScrubStateChanged;
    onScrubStateChanged = () {
      if (isFilmLabActivelyEditingNotifier.value) {
        return;
      }
      isFilmLabActivelyEditingNotifier.removeListener(onScrubStateChanged);
      if (identical(
        _editDocReleaseListenerByController[this],
        onScrubStateChanged,
      )) {
        _editDocReleaseListenerByController[this] = null;
      }
      _flushDeferredEditDocumentResyncIfNeeded();
    };
    _editDocReleaseListenerByController[this] = onScrubStateChanged;
    isFilmLabActivelyEditingNotifier.addListener(onScrubStateChanged);
  }

  /// Returns [FilmicStudioState.activeEditDocument] after synchronously flushing
  /// any deferred scrub-time recipe delta (used on capture, save, stash, and switch).
  FrbPhotoEditDocument? _flushedActiveEditDocument() {
    final existing = _currentState.activeEditDocument;
    if (existing == null || _deferredEditDocDirtyByController[this] != true) {
      return existing;
    }
    final synced = _resolveUpdatedEditDocument(
      _currentState.activeRecipe,
      forceImmediate: true,
    );
    return synced.clear ? null : synced.document;
  }

  /// Flushes a deferred scrub-time `activeEditDocument` resync into state.
  void _flushDeferredEditDocumentResyncIfNeeded() {
    if (_session == null ||
        _currentStateOrNull == null ||
        _deferredEditDocDirtyByController[this] != true) {
      return;
    }
    final existing = _currentState.activeEditDocument;
    if (existing == null) {
      _clearDeferredEditDocResyncTracking();
      return;
    }
    final synced = _resolveUpdatedEditDocument(
      _currentState.activeRecipe,
      forceImmediate: true,
    );
    if (synced.document == existing && !synced.clear) {
      return;
    }
    _setState(
      _currentState.copyWith(
        activeEditDocument: synced.document,
        clearActiveEditDocument: synced.clear,
      ),
    );
  }

  /// Resolves the current strongly-typed 3-layer [FrbPhotoEditDocument],
  /// flushing any deferred scrub delta or lazily decomposing [activeRecipe].
  FrbPhotoEditDocument currentEditDocument() {
    final flushed = _flushedActiveEditDocument();
    if (flushed != null) {
      return flushed;
    }
    return decomposeRecipeToEditDocument(recipe: _currentState.activeRecipe);
  }

  /// Resynchronizes [FilmicStudioState.activeEditDocument] when a flat recipe
  /// dial updates [FilmicStudioState.activeRecipe] without an explicit
  /// [editDocumentOverride]. Defers the FFI decompose/compile pass while a
  /// continuous dial/curve/mask drag is in flight outside Filter Stack.
  ({FrbPhotoEditDocument? document, bool clear}) _resolveUpdatedEditDocument(
    FilmRecipe sanitized, {
    FrbPhotoEditDocument? editDocumentOverride,
    bool forceImmediate = false,
  }) {
    if (editDocumentOverride != null) {
      _clearDeferredEditDocResyncTracking();
      return (document: editDocumentOverride, clear: false);
    }
    final previousDoc = _currentState.activeEditDocument;
    if (previousDoc == null) {
      _clearDeferredEditDocResyncTracking();
      return (document: null, clear: false);
    }
    if (!forceImmediate && _shouldDeferEditDocResync) {
      _deferredEditDocDirtyByController[this] = true;
      _armDeferredEditDocReleaseFlush();
      return (document: previousDoc, clear: false);
    }
    _clearDeferredEditDocResyncTracking();
    if (!FilmicBridgeService.isInitialized) {
      return (document: null, clear: true);
    }
    try {
      final decomposed = decomposeRecipeToEditDocument(recipe: sanitized);
      final synced = _mergePreservedModifiersIntoDecomposedDoc(
        previousDoc: previousDoc,
        decomposed: decomposed,
      );
      return (document: synced, clear: false);
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] resync activeEditDocument failed; clearing cache: $err',
      );
      return (document: null, clear: true);
    }
  }

  /// Resynchronizes [FilmicStudioState.activeEditDocument] on [nextState]
  /// whenever [nextState.activeRecipe] differs from the current recipe.
  FilmicStudioState _withResyncedEditDocument(FilmicStudioState nextState) {
    if (identical(nextState.activeRecipe, _currentState.activeRecipe)) {
      return nextState;
    }
    final synced = _resolveUpdatedEditDocument(
      nextState.activeRecipe,
      forceImmediate: true,
    );
    if (synced.document == null && !synced.clear) {
      return nextState;
    }
    return nextState.copyWith(
      activeEditDocument: synced.document,
      clearActiveEditDocument: synced.clear,
    );
  }

  /// Commits [nextState] while keeping `activeEditDocument` synchronized with
  /// [nextState.activeRecipe].
  void _setStateResyncingEditDocument(FilmicStudioState nextState) =>
      _setState(_withResyncedEditDocument(nextState));

  FrbPhotoEditDocument _mergePreservedModifiersIntoDecomposedDoc({
    required FrbPhotoEditDocument previousDoc,
    required FrbPhotoEditDocument decomposed,
  }) {
    if (previousDoc.modifiers.isEmpty) {
      return decomposed;
    }
    final decomposedKinds = decomposed.modifiers.map((m) => m.kind).toSet();
    final carryOver = <FrbRecipeModifier>[];
    FilmRecipe? decomposedCompiled;
    for (final prior in previousDoc.modifiers) {
      if (decomposedKinds.contains(prior.kind)) {
        continue;
      }
      final alwaysCarry = !prior.enabled ||
          _currentState.modifiersBypassed ||
          prior.kind == ModifierKind.printFrame ||
          prior.kind == ModifierKind.customCubeLut;
      if (alwaysCarry) {
        carryOver.add(prior);
        continue;
      }
      if (prior.blendMode == ModifierBlendMode.stripToZero) {
        decomposedCompiled ??= compilePhotoEditDocument(doc: decomposed);
        final probeDoc = _appendModifierWithFreshId(decomposed, prior);
        final probeCompiled = compilePhotoEditDocument(doc: probeDoc);
        if (areFilmRecipesValueEqual(probeCompiled, decomposedCompiled)) {
          carryOver.add(prior);
        }
      }
    }
    if (carryOver.isEmpty) {
      return decomposed;
    }
    var merged = decomposed;
    for (final mod in carryOver) {
      merged = _appendModifierWithFreshId(merged, mod);
    }
    return merged;
  }

  static FrbPhotoEditDocument _appendModifierWithFreshId(
    FrbPhotoEditDocument doc,
    FrbRecipeModifier modifier,
  ) {
    final usedIds = doc.modifiers.map((m) => m.id).toSet();
    final FrbRecipeModifier assigned;
    final BigInt nextId;
    if (modifier.id > BigInt.zero && !usedIds.contains(modifier.id)) {
      assigned = modifier;
      final afterMod = modifier.id + BigInt.one;
      nextId = doc.nextModifierId > afterMod ? doc.nextModifierId : afterMod;
    } else {
      var allocatedId =
          doc.nextModifierId > BigInt.zero ? doc.nextModifierId : BigInt.one;
      while (usedIds.contains(allocatedId)) {
        allocatedId += BigInt.one;
      }
      assigned = _copyModifierFields(modifier, id: allocatedId);
      nextId = allocatedId + BigInt.one;
    }
    return FrbPhotoEditDocument(
      format: doc.format,
      fileExtension: doc.fileExtension,
      nextModifierId: nextId,
      negative: doc.negative,
      stock: doc.stock,
      modifiers: <FrbRecipeModifier>[...doc.modifiers, assigned],
      colorCurves: doc.colorCurves,
      gamutWarningSpace: doc.gamutWarningSpace,
      channelIsolationMode: doc.channelIsolationMode,
      dehazeMode: doc.dehazeMode,
      graduatedNd: doc.graduatedNd,
      localContrastMode: doc.localContrastMode,
      localLaplacianConfig: doc.localLaplacianConfig,
    );
  }

  static FrbRecipeModifier _copyModifierFields(
    FrbRecipeModifier source, {
    BigInt? id,
    bool? enabled,
    double? strength,
    ModifierBlendMode? blendMode,
    String? customLutTitle,
    String? customLutPath,
    bool replaceCustomLutPath = false,
    PhotoFrameStyle? printFrameStyle,
    FrbPrintFrameVisibility? printFrameVisibility,
  }) =>
      FrbRecipeModifier(
        id: id ?? source.id,
        enabled: enabled ?? source.enabled,
        strength: strength ?? source.strength,
        blendMode: blendMode ?? source.blendMode,
        kind: source.kind,
        stageScope: source.stageScope,
        mediaSupport: source.mediaSupport,
        supportsStripToZero: source.supportsStripToZero,
        allowedWhileRollLocked: source.allowedWhileRollLocked,
        grainGauge: source.grainGauge,
        grainRoughness: source.grainRoughness,
        grainColorCorrelation: source.grainColorCorrelation,
        halationBounces: source.halationBounces,
        halationResponseMode: source.halationResponseMode,
        mistProfile: source.mistProfile,
        mistScale: source.mistScale,
        mistWarmth: source.mistWarmth,
        spectralGlassFilter: source.spectralGlassFilter,
        monoContrastFilter: source.monoContrastFilter,
        infraredMode: source.infraredMode,
        flareAnamorphicStreak: source.flareAnamorphicStreak,
        flareStreakTint: source.flareStreakTint,
        flareGhostIntensity: source.flareGhostIntensity,
        flareSpectralDispersion: source.flareSpectralDispersion,
        flareApertureBlades: source.flareApertureBlades,
        denoiseLuma: source.denoiseLuma,
        denoiseChroma: source.denoiseChroma,
        pushPullStops: source.pushPullStops,
        crossProcessMode: source.crossProcessMode,
        bleachBypassMode: source.bleachBypassMode,
        paperToner: source.paperToner,
        paperTonerBalance: source.paperTonerBalance,
        solarizationMode: source.solarizationMode,
        solarizationThreshold: source.solarizationThreshold,
        customLutTitle: customLutTitle ?? source.customLutTitle,
        customLutPath:
            replaceCustomLutPath ? customLutPath : source.customLutPath,
        printFrameStyle: printFrameStyle ?? source.printFrameStyle,
        printFrameVisibility:
            printFrameVisibility ?? source.printFrameVisibility,
        printFrameCaptionLabel: source.printFrameCaptionLabel,
      );

  void _recordCurrentVideoKeyframesInHistory(String clipId) {
    final entry = _currentState.editHistory.currentEntry;
    final clip = _currentState.capturedVideoClips
        .where((c) => c.id == clipId)
        .firstOrNull;
    if (entry == null || clip == null) {
      return;
    }
    _videoStudioCache.reframeByHistoryEntry[entry] =
        _VideoReframeHistorySnapshot(
      reframe: clip.reframe,
      keyframes: List<VideoGradeKeyframe>.unmodifiable(clip.gradeKeyframes),
    );
  }

  void _propagateLayerChangeToVideoClipKeyframes(
    VideoRollItem clip, {
    FilmRecipe? newStockRecipe,
    List<FrbRecipeModifier> modifiersToApply = const <FrbRecipeModifier>[],
    List<ModifierKind> removedModifierKinds = const <ModifierKind>[],
  }) {
    if (clip.gradeKeyframes.isEmpty || !FilmicBridgeService.isInitialized) {
      return;
    }
    final cache = _videoStudioCache;
    final prevEntry = _currentState.editHistory.currentEntry;
    if (prevEntry != null) {
      cache.reframeByHistoryEntry[prevEntry] ??= _VideoReframeHistorySnapshot(
        reframe: clip.reframe,
        keyframes: List<VideoGradeKeyframe>.unmodifiable(clip.gradeKeyframes),
      );
    }
    final propagated = _bridge.applyClipLayerChangeToKeyframes(
      keyframes: clip.gradeKeyframes,
      newStockRecipe: newStockRecipe,
      modifiersToApply: modifiersToApply,
      removedModifierKinds: removedModifierKinds,
    );
    cache.skipNextPinnedKeyframeWriteback = true;
    final baseline =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    _updateVideoClip(clip.id, (c) {
      final drafted = c.copyWith(gradeKeyframes: propagated);
      return drafted.copyWith(
        hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, baseline),
      );
    });
  }

  void _commitEditDocument(
    FrbPhotoEditDocument nextDoc, {
    String? historyLabel,
    bool recordHistory = true,
    bool? modifiersBypassed,
    AutoSolveResult? autoSolveResult,
  }) {
    final previousBypass = _currentState.modifiersBypassed;
    final previousDoc = _currentState.activeEditDocument;
    final bypass = modifiersBypassed ?? previousBypass;
    final compileDoc = bypass
        ? clearDocumentModifiers(doc: nextDoc, isStockLocked: false)
        : nextDoc;
    final compiled = compilePhotoEditDocument(doc: compileDoc);
    final selectedVideo = _currentState.filmLabGradesSelectedPhoto
        ? _currentState.selectedVideoClip
        : null;
    if (selectedVideo != null && selectedVideo.gradeKeyframes.isNotEmpty) {
      final baselineMods = previousBypass
          ? const <FrbRecipeModifier>[]
          : (previousDoc ??
                  decomposeRecipeToEditDocument(
                    recipe: _currentState.activeRecipe,
                  ))
              .modifiers;
      final effectiveNextMods =
          bypass ? const <FrbRecipeModifier>[] : nextDoc.modifiers;
      final nextKinds = effectiveNextMods.map((m) => m.kind).toSet();
      final removedKinds = <ModifierKind>[
        for (final prev in baselineMods)
          if (!nextKinds.contains(prev.kind)) prev.kind,
      ];
      _propagateLayerChangeToVideoClipKeyframes(
        selectedVideo,
        modifiersToApply: effectiveNextMods,
        removedModifierKinds: removedKinds,
      );
    }
    final selectedCap = _currentState.selectedCapture;
    final updatedRoll =
        (_currentState.filmLabGradesSelectedPhoto && selectedCap != null)
            ? _currentState.capturedRoll
                .map(
                  (r) => r.id == selectedCap.id
                      ? r.copyWith(editDocument: nextDoc)
                      : r,
                )
                .toList(growable: false)
            : null;
    updateRecipe(
      compiled,
      historyLabel: historyLabel,
      recordHistory: recordHistory,
      editDocumentOverride: nextDoc,
      modifiersBypassedOverride: bypass,
      autoSolveResultOverride: autoSolveResult,
      capturedRollOverride: updatedRoll,
    );
    if (selectedVideo != null && selectedVideo.gradeKeyframes.isNotEmpty) {
      _recordCurrentVideoKeyframesInHistory(selectedVideo.id);
    }
    _syncPhotoFrameFromEditDocument(
      previousDoc: previousDoc,
      nextDoc: nextDoc,
      bypass: bypass,
    );
    _syncCustomLutFromEditDocument(
      previousDoc: previousDoc,
      nextDoc: nextDoc,
      bypass: bypass,
    );
  }

  /// Toggles or inserts a default modifier for [kind] from the SVG catalog rail.
  bool toggleOrAddModifierKind(ModifierKind kind) {
    final doc = currentEditDocument();
    final existing = doc.modifiers.where((m) => m.kind == kind).firstOrNull;
    if (existing != null) {
      return toggleModifierById(existing.id);
    }
    var defaultMod = createDefaultModifierForKind(kind: kind);
    if (kind == ModifierKind.customCubeLut) {
      final curSummary = _currentState.customLutSummary;
      final curSavedId = _currentState.activeSavedCubeLutId;
      if (curSummary != null && curSummary.latticePoints > 0) {
        defaultMod = _copyModifierFields(
          defaultMod,
          strength: _currentState.proStudioPrefs.customLutMixStrength,
          customLutTitle: curSummary.title,
          customLutPath: curSavedId,
          replaceCustomLutPath: true,
        );
      } else if (_currentState.savedCubeLuts.isNotEmpty) {
        final firstSaved = _currentState.savedCubeLuts.first;
        defaultMod = _copyModifierFields(
          defaultMod,
          strength: _currentState.proStudioPrefs.customLutMixStrength,
          customLutTitle: firstSaved.title,
          customLutPath: firstSaved.id,
          replaceCustomLutPath: true,
        );
      }
    }
    return upsertModifier(defaultMod, label: 'Add ${kind.shortLabel}');
  }

  /// Upserts [modifier] via Rust SSOT (respecting Film Roll lock rules).
  bool upsertModifier(FrbRecipeModifier modifier, {String? label}) {
    try {
      final baseDoc = currentEditDocument();
      final FrbPhotoEditDocument next;
      if (modifier.kind == ModifierKind.customCubeLut &&
          modifier.id > BigInt.zero &&
          baseDoc.modifiers.any((m) => m.id == modifier.id)) {
        next = FrbPhotoEditDocument(
          format: baseDoc.format,
          fileExtension: baseDoc.fileExtension,
          nextModifierId: baseDoc.nextModifierId,
          negative: baseDoc.negative,
          stock: baseDoc.stock,
          modifiers: <FrbRecipeModifier>[
            for (final m in baseDoc.modifiers)
              if (m.id == modifier.id) modifier else m,
          ],
          colorCurves: baseDoc.colorCurves,
          gamutWarningSpace: baseDoc.gamutWarningSpace,
          channelIsolationMode: baseDoc.channelIsolationMode,
          dehazeMode: baseDoc.dehazeMode,
          graduatedNd: baseDoc.graduatedNd,
          localContrastMode: baseDoc.localContrastMode,
          localLaplacianConfig: baseDoc.localLaplacianConfig,
        );
      } else {
        next = upsertDocumentModifier(
          doc: baseDoc,
          modifier: modifier,
          isStockLocked: _isRollStockLocked,
        );
      }
      _commitEditDocument(
        next,
        historyLabel: label ?? 'Filter: ${modifier.kind.shortLabel}',
        modifiersBypassed: false,
      );
      return true;
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] upsertModifier rejected: $err');
      return false;
    }
  }

  /// Toggles `enabled` on the Layer-3 modifier identified by [id].
  bool toggleModifierById(BigInt id) {
    try {
      final next = toggleDocumentModifier(
        doc: currentEditDocument(),
        id: id,
        isStockLocked: _isRollStockLocked,
      );
      _commitEditDocument(next, historyLabel: 'Toggle filter');
      return true;
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] toggleModifierById rejected: $err');
      return false;
    }
  }

  /// Updates [strength] on the Layer-3 modifier identified by [id].
  bool setModifierStrength(
    BigInt id,
    double strength, {
    bool recordHistory = true,
  }) {
    try {
      final next = setDocumentModifierStrength(
        doc: currentEditDocument(),
        id: id,
        strength: strength,
        isStockLocked: _isRollStockLocked,
      );
      _commitEditDocument(
        next,
        historyLabel:
            isFilmLabActivelyEditingNotifier.value ? null : 'Filter strength',
        recordHistory: recordHistory,
        modifiersBypassed: false,
      );
      return true;
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] setModifierStrength rejected: $err');
      return false;
    }
  }

  /// Cycles [ModifierBlendMode] (`+` -> `=` -> `⊘` -> `+`) on modifier [id].
  bool cycleModifierBlendMode(BigInt id) {
    try {
      final next = cycleDocumentModifierBlendMode(
        doc: currentEditDocument(),
        id: id,
        isStockLocked: _isRollStockLocked,
      );
      _commitEditDocument(
        next,
        historyLabel: 'Filter blend mode',
        modifiersBypassed: false,
      );
      return true;
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] cycleModifierBlendMode rejected: $err',
      );
      return false;
    }
  }

  /// Removes modifier [id] from Layer 3.
  bool removeModifierById(BigInt id) {
    try {
      final next = removeDocumentModifier(
        doc: currentEditDocument(),
        id: id,
        isStockLocked: _isRollStockLocked,
      );
      _commitEditDocument(next, historyLabel: 'Remove filter');
      return true;
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] removeModifierById rejected: $err');
      return false;
    }
  }

  /// Reorders a Layer-3 modifier from [fromIndex] to [toIndex].
  void reorderModifier(int fromIndex, int toIndex) {
    final doc = currentEditDocument();
    if (fromIndex < 0 ||
        toIndex < 0 ||
        fromIndex >= doc.modifiers.length ||
        toIndex >= doc.modifiers.length ||
        fromIndex == toIndex) {
      return;
    }
    final next = reorderDocumentModifier(
      doc: doc,
      fromIndex: BigInt.from(fromIndex),
      toIndex: BigInt.from(toIndex),
    );
    _commitEditDocument(next, historyLabel: 'Reorder filters');
  }

  /// Clears all unlocked Layer-3 modifiers in a single Undo step.
  void clearAllUnlockedModifiers() {
    final next = clearDocumentModifiers(
      doc: currentEditDocument(),
      isStockLocked: _isRollStockLocked,
    );
    _commitEditDocument(
      next,
      historyLabel: 'Clear filters',
      modifiersBypassed: false,
    );
  }

  /// Momentarily toggles bypassing all active Layer-3 modifiers on Viewfinder.
  void toggleBypassAllModifiers() {
    final doc = currentEditDocument();
    if (doc.modifiers.isEmpty) {
      return;
    }
    final nextBypass = !_currentState.modifiersBypassed;
    _commitEditDocument(
      doc,
      historyLabel: nextBypass ? 'Bypass filters' : 'Enable filters',
      recordHistory: false,
      modifiersBypassed: nextBypass,
    );
  }

  /// Extracts & persists the current Layer-3 stack as a standalone
  /// `filmic-filter-stack-v1` file and updates [FilmicStudioState.savedFilterStacks].
  SavedFilterStackEntry saveCurrentFilterStack({
    required String name,
    String description = '',
  }) {
    final stack = extractFilterStackFromDocument(
      doc: currentEditDocument(),
      name: name.trim().isEmpty ? _defaultSavedFilterStackName : name.trim(),
      description: description.trim(),
    );
    final entry = _recipeIo.saveFilterStackToFilmicFile(
      stack: stack,
      referenceRecipe: _currentState.activeRecipe,
    );
    final nextList = <SavedFilterStackEntry>[
      entry,
      ..._currentState.savedFilterStacks
          .where((e) => e.filePath != entry.filePath),
    ];
    _setState(_currentState.copyWith(savedFilterStacks: nextList));
    return entry;
  }

  /// Extracts a reusable Film Recipe (`Layer 2 + Layer 3`), optionally including
  /// `POINT COLOR` (`color_slices`), via the Rust SSOT.
  FilmRecipe extractCurrentFilmRecipePreset({bool includePointColor = false}) =>
      extractFilmRecipePresetFromDocument(
        doc: currentEditDocument(),
        includePointColor: includePointColor,
      );

  /// Applies a saved [FrbSavedFilterStackDocument] onto the active document.
  bool applySavedFilterStack(
    FrbSavedFilterStackDocument stack, {
    bool append = false,
  }) {
    try {
      final next = applyFilterStackToDocument(
        doc: currentEditDocument(),
        stack: stack,
        append: append,
        isStockLocked: _isRollStockLocked,
      );
      _commitEditDocument(
        next,
        historyLabel: 'Stack: ${stack.name}',
        modifiersBypassed: false,
      );
      return true;
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] applySavedFilterStack rejected: $err',
      );
      return false;
    }
  }

  /// Quick inline CLI-spec helper (`grain:strip`, `mist:0.25`, `push:+1.0`, `border:35mm`)
  /// reusable across Film Lab and Darkroom quick-action rails. Toggles the
  /// modifier cleanly off when an identical active modifier is already applied.
  bool applyInlineModifierSpec(String spec) {
    try {
      final modifier = parseModifierCliSpec(spec: spec);
      final existingDoc = _flushedActiveEditDocument();
      if (existingDoc != null && !_currentState.modifiersBypassed) {
        final matching = existingDoc.modifiers
            .where((m) => _modifiersMatchInlineSpec(m, modifier))
            .firstOrNull;
        if (matching != null) {
          return removeModifierById(matching.id);
        }
      }
      return upsertModifier(modifier, label: 'Filter: $spec');
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] applyInlineModifierSpec($spec) failed: $err',
      );
      return false;
    }
  }

  /// Runs a one-shot editable Layer-1 Auto-Assist solver off-thread in Rust
  /// (`whiteBalance`, `tone`, `denoise`, `level`, `dust`, `negativeDmin`),
  /// committing the compiled recipe, `activeEditDocument`, and `lastAutoSolveResult`.
  Future<AutoSolveResult?> runLayer1AutoSolve(
    AutoSolveKind kind, {
    Uint8List? explicitPhotoBytes,
    Uint8List? optionalDngBytes,
  }) async {
    final doc = currentEditDocument();
    final iso = _currentState.activeRecipe.iso;
    final selectedVideo = _currentState.filmLabGradesSelectedPhoto
        ? _currentState.selectedVideoClip
        : null;
    try {
      final PhotoAutoSolveOutcome outcome;
      if (selectedVideo != null &&
          selectedVideo.recordedFrameBmps.length >= 2 &&
          explicitPhotoBytes == null) {
        final frames = _sampleEvenlySpacedVideoFrames(
          selectedVideo.recordedFrameBmps,
          maxSamples: _autoSolveMaxSampledVideoFrames,
        );
        outcome = await runVideoClipAutoSolve(
          kind: kind,
          doc: doc,
          encodedFrames: frames,
          iso: iso,
        );
      } else {
        final photoBytes =
            explicitPhotoBytes ?? await _resolveAutoSolvePhotoBytesAsync(kind);
        if (kind != AutoSolveKind.denoise && photoBytes.isEmpty) {
          return null;
        }
        final resolvedDng = optionalDngBytes ??
            (kind == AutoSolveKind.denoise &&
                    _currentState.filmLabGradesSelectedPhoto &&
                    _currentState.selectedCapture != null &&
                    _currentState.selectedCapture!.summary.hasNegative
                ? await _loadRawNegativeForEdit(
                    _currentState.selectedCapture!.id,
                  )
                : null);
        outcome = await runPhotoAutoSolve(
          kind: kind,
          doc: doc,
          photoBytes: photoBytes,
          iso: iso,
          optionalDngBytes: resolvedDng,
        );
      }
      if (_session == null || _currentStateOrNull == null) {
        return outcome.result;
      }
      _commitEditDocument(
        outcome.document,
        historyLabel:
            '${_autoSolveHistoryTitle(kind)}: ${outcome.result.summary}',
        autoSolveResult: outcome.result,
      );
      return outcome.result;
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] runLayer1AutoSolve($kind): $err');
      return null;
    }
  }

  List<Uint8List> _sampleEvenlySpacedVideoFrames(
    List<Uint8List> allFrames, {
    required int maxSamples,
  }) {
    if (allFrames.length <= maxSamples) {
      return allFrames;
    }
    final sampled = <Uint8List>[];
    final last = allFrames.length - 1;
    for (var i = 0; i < maxSamples; i++) {
      final idx = ((i * last) / (maxSamples - 1)).round().clamp(0, last);
      sampled.add(allFrames[idx]);
    }
    return sampled;
  }

  Future<Uint8List> _resolveAutoSolvePhotoBytesAsync(AutoSolveKind kind) async {
    if (_currentState.filmLabGradesSelectedPhoto) {
      final video = _currentState.selectedVideoClip;
      if (video != null) {
        final ungraded = video.ungradedPosterBmpBytes;
        if (ungraded != null && ungraded.isNotEmpty) {
          return ungraded;
        }
        if (video.posterBmpBytes.isNotEmpty) {
          return video.posterBmpBytes;
        }
      }
      final cap = _currentState.selectedCapture;
      if (cap != null) {
        if (cap.summary.hasInMemoryUngradedPreview) {
          return cap.summary.ungradedBmpBytes;
        }
        if (kind != AutoSolveKind.denoise) {
          final loadedUngraded = await _loadUngradedPreviewForEdit(cap, cap.id);
          if (loadedUngraded.isNotEmpty) {
            return loadedUngraded;
          }
        }
        if (cap.summary.previewBmpBytes.isNotEmpty) {
          return cap.summary.previewBmpBytes;
        }
        if (kind != AutoSolveKind.denoise) {
          try {
            final diskJpeg = await _rollStore.readDevelopedJpeg(cap.id);
            if (diskJpeg.isNotEmpty) {
              return diskJpeg;
            }
          } on Object catch (err) {
            debugPrint(
              '[FilmicStudioController] auto-solve disk JPEG fallback skipped: $err',
            );
          }
        }
      }
    }
    final live = _currentState.liveFrame;
    if (live != null) {
      if (live.ungradedBmpBytes.isNotEmpty) {
        return live.ungradedBmpBytes;
      }
      if (live.gradedBmpBytes.isNotEmpty) {
        return live.gradedBmpBytes;
      }
    }
    return Uint8List(0);
  }
}
