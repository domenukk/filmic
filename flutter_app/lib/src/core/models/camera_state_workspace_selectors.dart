part of 'camera_state.dart';

/// Riverpod `.select(...)` wrapper that compares workspaces strictly by their
/// curated dependency [key] while delivering the latest [FilmicStudioState]
/// whenever that key changes.
@immutable
final class WorkspaceStateSlice<TKey extends Object> {
  const WorkspaceStateSlice(this.key, this.state);

  final TKey key;
  final FilmicStudioState state;

  @override
  bool operator ==(Object other) =>
      other is WorkspaceStateSlice<TKey> && key == other.key;

  @override
  int get hashCode => key.hashCode;
}

@immutable
final class _FieldListKey {
  const _FieldListKey(this.fields);

  final List<Object?> fields;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) {
      return true;
    }
    if (other is! _FieldListKey || other.fields.length != fields.length) {
      return false;
    }
    for (var i = 0; i < fields.length; i++) {
      if (fields[i] != other.fields[i]) {
        return false;
      }
    }
    return true;
  }

  @override
  int get hashCode => Object.hashAll(fields);
}

final Expando<FilmRecipe> _aeMaskedRecipeCache =
    Expando<FilmRecipe>('aeMaskedRecipeCache');

FilmRecipe _aeMaskedRecipeFor(FilmRecipe recipe) {
  if (recipe.iso == 0 && recipe.exposureTimeNs == BigInt.zero) {
    return recipe;
  }
  final cached = _aeMaskedRecipeCache[recipe];
  if (cached != null) {
    return cached;
  }
  final masked = recipe.copyWith(iso: 0, exposureTimeNs: BigInt.zero);
  _aeMaskedRecipeCache[recipe] = masked;
  return masked;
}

/// Value key comparing [FilmRecipe] for workspace controls while optionally
/// masking live Auto-Exposure metering fields (`iso`, `exposureTimeNs`) when
/// [ignoreAutoExposureMetering] is `true`, so 30–60 FPS AE ticks do not rebuild
/// static control sheets while manual exposure and all visual/grading/optics/
/// white-balance/EV/LUT parameters still invalidate immediately.
@immutable
final class _RecipeControlsKey {
  _RecipeControlsKey({
    required FilmRecipe recipe,
    required this.ignoreAutoExposureMetering,
  }) : _comparableRecipe =
            ignoreAutoExposureMetering ? _aeMaskedRecipeFor(recipe) : recipe;

  final bool ignoreAutoExposureMetering;
  final FilmRecipe _comparableRecipe;

  @override
  bool operator ==(Object other) =>
      other is _RecipeControlsKey &&
      ignoreAutoExposureMetering == other.ignoreAutoExposureMetering &&
      (identical(_comparableRecipe, other._comparableRecipe) ||
          _comparableRecipe == other._comparableRecipe);

  @override
  int get hashCode =>
      Object.hash(ignoreAutoExposureMetering, _comparableRecipe);
}

/// Compact structural projection of a [CapturedFrameRecord] for Film Lab
/// control panels: retains every metadata, crop, framing, dirty-flag, and
/// version field while omitting `previewBmpBytes`, `ungradedBmpBytes`, and
/// `scopes` so async preview completions rebuild only the canvas, never sliders.
Object _photoControlsKey(CapturedFrameRecord p) => _FieldListKey(<Object?>[
      p.id,
      p.effectiveStackId,
      p.stockPreset.id,
      p.pushPullStop,
      p.developed.width,
      p.developed.height,
      p.cropFactor,
      p.lensFocalMm,
      p.showFullNegative,
      p.frameConfigOverride,
      p.isDeveloping,
      p.isRawOnly,
      p.rawMetadata,
      p.captureTier,
      p.hasUnsavedEdits,
      p.savedCubeLutId,
      p.customLutMixStrength,
      p.userCaption,
      p.developed.previewBmpBytes.isEmpty,
      p.developed.ungradedBmpBytes.isEmpty,
    ]);

/// Compact structural projection of a [VideoRollItem] for Film Lab controls,
/// omitting decoded bitmap buffers (`posterBmpBytes`, `recordedFrameBmps`,
/// `scopes`) while retaining timeline, trim, speed, reframe, and keyframe state.
Object _videoControlsKey(VideoRollItem v) => _FieldListKey(<Object?>[
      v.id,
      v.effectiveStackId,
      v.stockId,
      v.pushPullStop,
      v.fileStatus,
      v.width,
      v.height,
      v.fps,
      v.duration,
      v.is10BitLog,
      v.logSource,
      v.logSourceLabel,
      v.selectedPreviewFrameIndex,
      v.selectedPreviewTimeMs,
      v.recordedFrameBmps.length,
      v.trimStartMs,
      v.trimEndMs,
      v.playbackSpeed,
      v.cropZoom,
      v.panX,
      v.panY,
      v.gradeKeyframes,
      v.developProgress,
      v.developedVideoPath,
      v.developedFromLogClipId,
      v.hasUnsavedEdits,
      v.savedCubeLutId,
      v.customLutMixStrength,
      v.userCaption,
      v.posterBmpBytes.isEmpty,
    ]);

/// Scoped equality key for the actively graded [VideoRollItem] inside
/// `FilmLabWorkspacePreviewStack`, isolating the canvas from background
/// `developProgress` updates on unrelated clips while tracking every displayed
/// poster/scrub bitmap, dimension, reframe, and develop completion state.
Object _videoPreviewCanvasKey(VideoRollItem v) {
  final frameCount = v.recordedFrameBmps.length;
  final clampedIdx =
      frameCount > 0 ? v.selectedPreviewFrameIndex.clamp(0, frameCount - 1) : 0;
  final activeFrameBmp =
      frameCount > 0 ? v.recordedFrameBmps[clampedIdx] : null;
  return _FieldListKey(<Object?>[
    v.id,
    v.effectiveStackId,
    v.stockId,
    v.fileStatus,
    v.width,
    v.height,
    v.is10BitLog,
    v.logSource,
    v.logSourceLabel,
    v.selectedPreviewFrameIndex,
    frameCount,
    v.posterBmpBytes,
    v.ungradedPosterBmpBytes,
    activeFrameBmp,
    v.cropZoom,
    v.panX,
    v.panY,
    v.isDeveloping,
    v.developedVideoPath,
    v.savedCubeLutId,
    v.customLutMixStrength,
  ]);
}

/// Lightweight photo-roll summary for `ViewfinderWorkspace` & `RollThumbnailButton`:
/// tracks count, developing count, and latest thumbnail identity/bytes without
/// hashing the full archived roll on background metadata updates.
Object _viewfinderPhotoRollSummaryKey(List<CapturedFrameRecord> roll) {
  final latest = roll.firstOrNull;
  var developingCount = 0;
  for (final record in roll) {
    if (record.isDeveloping) {
      developingCount += 1;
    }
  }
  return _FieldListKey(<Object?>[
    roll.length,
    developingCount,
    latest?.id,
    latest?.isDeveloping,
    latest?.rollNumber,
    latest?.rollFrameNumber,
    latest?.developed.previewBmpBytes,
  ]);
}

/// Lightweight video-roll summary for `ViewfinderWorkspace`: tracks count,
/// latest clip identity/status/poster, and active developing count while
/// omitting per-percent `developProgress` ticks so background Log transcodes
/// never rebuild Viewfinder chrome.
Object _viewfinderVideoRollSummaryKey(List<VideoRollItem> clips) {
  final latest = clips.firstOrNull;
  var developingCount = 0;
  for (final clip in clips) {
    if (clip.isDeveloping) {
      developingCount += 1;
    }
  }
  return _FieldListKey(<Object?>[
    clips.length,
    developingCount,
    latest?.id,
    latest?.fileStatus,
    latest?.developedVideoPath,
    latest?.posterBmpBytes,
  ]);
}

const int _focusDialQuantizationSteps = 200;

Object _viewfinderControlsHudKey(FilmicStudioState s) {
  final hud = s.focusExposureHud;
  return _FieldListKey(<Object?>[
    hud.focusReticleNormalized != null,
    hud.aeAfLocked,
    hud.activeLoupe,
    hud.isMfDialActive,
    if (!s.isAutoFocus) hud.dofZone,
    hud.activePhysicalCameraId,
    hud.afTrackingMode,
    hud.focusScale,
  ]);
}

Object? _quantizedFocusDistanceKey(FilmicStudioState s) {
  if (s.isAutoFocus &&
      (!s.showManualDials ||
          s.activeDial != ManualDialParameter.focusDistance)) {
    return null;
  }
  return (
    AppConstants.formatFocusDistance(s.focusDistanceM),
    (AppConstants.focusDistanceToNormalized(s.focusDistanceM) *
            _focusDialQuantizationSteps)
        .round(),
  );
}

Object _recordingStateDisplayKey(RecordingState state) => switch (state) {
      RecordingActive(
        :final elapsed,
        :final droppedFrames,
        :final audioMutedByPermission,
      ) =>
        (
          RecordingActive,
          elapsed.inSeconds,
          droppedFrames,
          audioMutedByPermission,
        ),
      _ => state,
    };

/// Curated per-workspace Riverpod `.select(...)` projections preventing high-frequency
/// viewfinder frames, 60 Hz IMU ticks, and unrelated workspace edits from triggering
/// unnecessary widget rebuilds.
extension FilmicStudioWorkspaceSelectorsX on FilmicStudioState {
  /// Selects only the fields rendered by `FilmStockCatalogPanel`.
  static WorkspaceStateSlice<Object> selectRecipeStudioSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.filmStockCatalog,
          s.savedFilmicRecipes,
          s.lastSavedFilmicPath,
          s.lastExportedDeepLink,
          s.customLutSummary,
          s.captureStatus,
          s.filmLabGradesSelectedPhoto,
          s.selectedCapture?.id,
          s.selectedVideoClip?.id,
          s.liveFrame != null,
        ]),
        s,
      );

  /// Selects only the fields rendered by `DiagnosticsWorkspace`, ignoring live
  /// viewfinder frames, 60 Hz IMU orientation/horizon ticks, and live AF state.
  static WorkspaceStateSlice<Object> selectDiagnosticsSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.captureOrientation,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.feedSourceMode,
          s.scenePreset,
          s.useBayerRawPipeline,
          s.liveCameraStatus,
          s.lastCaptureFailureMessage,
          s.hardwareCapabilities,
          s.availablePhysicalCameras,
          s.captureMode,
          s.preferredSinglePhotoMode,
          s.photoFileFormat,
          s.photoCompressionQuality,
          s.outputResolution,
          s.maxResolutionCaptureEnabled,
          s.autoMacroEnabled,
          s.qrScannerEnabled,
          s.saveRawDngToLibrary,
          s.webAutoDownloadCaptures,
          s.photoFrameConfig,
          s.gridMode,
          s.framingViewMode,
          s.pinchZoomMode,
          s.showLevelIndicator,
          s.showMiniHistogram,
          s.showLiveScopes,
          s.showRangefinderHistogram,
          s.scopeDisplayMode,
          s.splitCompareEnabled,
          s.tabletShutterPlacement,
          s.flashMode,
          s.afAssistLightMode,
          s.autoExposureGuardrails,
          s.exposureControlMode,
          s.awbAlgorithm,
          s.filmRollSession,
          s.gpsTaggingMode,
          s.lastGpsCoordinates,
          s.gpsFixStatus,
          s.logRecordingEnabled,
          s.logSourceLabel,
          s.canEnableLogRecording,
          s.storageBreakdown,
          s.capturedRoll,
          s.trashedRoll,
          s.capturedVideoClips,
          s.trashedVideoClips,
          s.focusExposureHud.afTrackingMode,
          s.proStudioPrefs,
          s.rollRestore,
        ]),
        s,
      );

  /// Selects only the fields rendered by `DarkroomWorkspace`, ignoring live
  /// viewfinder frames, 60 Hz IMU telemetry, and live recording ticks.
  static WorkspaceStateSlice<Object> selectDarkroomSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.captureOrientation,
          s.capturedRoll,
          s.trashedRoll,
          s.capturedVideoClips,
          s.trashedVideoClips,
          s.selectedCaptureIndex,
          s.selectedVideoClipId,
          s.selectedRollItemId,
          s.activeRenderIdByStackId,
          s.damagedRollEntries,
          s.rollRestore,
          s.filmRollSession,
          s.photoFrameConfig,
          s.framedPreviewRevision,
          s.savedFilterStacks,
          s.splitCompareEnabled,
          s.splitCompareRatio,
          s.splitCompareBaseline,
          s.holdingOriginalCompare,
          s.scopeDisplayMode,
          s.quickUndoBanner,
          s.quickUndoStackLabel,
          s.lastExportedDeepLink,
          s.lastExportedBundle,
          s.lastSavedFilmicPath,
          s.inspectedDngMetadata,
          s.captureStatus,
          s.storageBreakdown,
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.filmStockCatalog,
          s.photoFileFormat,
          s.saveRawDngToLibrary,
          s.multiExposureSession,
          s.focusExposureHud.darkroomOneToOneLoupeActive,
          s.editHistory,
          s.proStudioPrefs,
          s.copiedDarkroomLook,
          s.hardwareCapabilities,
          s.feedSourceMode,
          s.inFlightCaptureFrameId,
          s.inFlightCapturedAt,
          s.inFlightPreviewFrame,
        ]),
        s,
      );

  /// Selects only the fields rendered by `FilmLabWorkspace`'s controls sheet,
  /// excluding 30–60 FPS live camera frames, live sensor telemetry (`liveFrame`,
  /// `liveFrameCameraId`, `livePreviewSurface`, `previewTextureId`,
  /// `previewRenderMode`, `liveFrameCropFactor`, `focusDistanceM`, `shutterSpeedS`),
  /// and live Auto-Exposure-only `activeRecipe.{iso,exposureTimeNs}` mutations
  /// when `isAutoExposure == true`, while retaining `s.liveFrame == null` so
  /// missing-frame plate geometry stays exact.
  static WorkspaceStateSlice<Object> selectFilmLabControlsSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.captureOrientation,
          s.activeFilmLabSection,
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          if (s.activeFilmLabSection == FilmLabSection.toneCurves)
            s.toneCurveSamples,
          s.filmStockCatalog,
          s.activePushPullStop,
          s.monoContrastFilter,
          s.customLutSummary,
          s.savedCubeLuts,
          s.activeSavedCubeLutId,
          s.proStudioPrefs,
          s.photoFrameConfig,
          s.splitCompareEnabled,
          s.splitCompareBaseline,
          s.holdingOriginalCompare,
          s.editHistory,
          s.activeEditDocument,
          s.savedFilterStacks,
          s.modifiersBypassed,
          s.lastAutoSolveResult,
          s.filmLabGradesSelectedPhoto,
          s.rollRestore,
          s.capturedRoll.length,
          if (s.selectedCapture case final CapturedFrameRecord p)
            _photoControlsKey(p),
          s.selectedCaptureIndex,
          s.selectedRollItemId,
          s.activeRenderIdByStackId,
          s.capturedVideoClips.length,
          if (s.selectedVideoClip case final VideoRollItem v)
            _videoControlsKey(v),
          s.selectedVideoClipId,
          s.filmRollSession,
          s.focusExposureHud.darkroomOneToOneLoupeActive,
          s.focusExposureHud.activePhysicalCameraId,
          s.savedFilmicRecipes,
          s.lastSavedFilmicPath,
          s.captureStatus,
          s.feedSourceMode,
          s.hardwareCapabilities,
          s.availablePhysicalCameras,
          s.lensFocalMm,
          s.useBayerRawPipeline,
          s.framingViewMode,
          s.tabletShutterPlacement,
          s.liveFrame == null,
        ]),
        s,
      );

  /// Selects only the fields rendered by `FilmLabWorkspacePreviewStack`,
  /// suppressing live-frame rebuilds whenever `filmLabGradesSelectedPhoto` is active.
  static WorkspaceStateSlice<Object> selectFilmLabSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.captureOrientation,
          s.activeFilmLabSection,
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.filmStockCatalog,
          s.activePushPullStop,
          s.monoContrastFilter,
          s.customLutSummary,
          s.savedCubeLuts,
          s.activeSavedCubeLutId,
          s.proStudioPrefs,
          s.photoFrameConfig,
          s.splitCompareEnabled,
          s.splitCompareRatio,
          s.splitCompareBaseline,
          s.holdingOriginalCompare,
          s.scopeDisplayMode,
          s.modifiersBypassed,
          s.lastAutoSolveResult,
          s.filmLabGradesSelectedPhoto,
          s.rollRestore,
          if (s.filmLabGradesSelectedPhoto) ...<Object?>[
            s.capturedRoll.length,
            s.selectedCapture,
            s.selectedCaptureIndex,
            s.selectedRollItemId,
            s.activeRenderIdByStackId,
            s.capturedVideoClips.length,
            if (s.selectedVideoClip case final VideoRollItem v)
              _videoPreviewCanvasKey(v),
            s.selectedVideoClipId,
          ],
          s.focusExposureHud.darkroomOneToOneLoupeActive,
          s.focusExposureHud.activePhysicalCameraId,
          s.savedFilmicRecipes,
          s.lastSavedFilmicPath,
          s.captureStatus,
          s.feedSourceMode,
          s.liveCameraStatus,
          s.logRecordingEnabled,
          s.logFlatViewEnabled,
          s.logSourceLabel,
          s.hardwareCapabilities,
          s.availablePhysicalCameras,
          s.lensFocalMm,
          s.activeDial,
          s.useBayerRawPipeline,
          s.scenePreset,
          s.autoExposureGuardrails,
          s.isAutoExposure,
          s.isAutoFocus,
          s.hasManualEvOverride,
          s.hasManualWbOverride,
          s.framingViewMode,
          if (!s.filmLabGradesSelectedPhoto) ...<Object?>[
            s.focusDistanceM,
            s.shutterSpeedS,
            s.captureMode,
            _recordingStateDisplayKey(s.recordingState),
            if (_livePreviewConsumesBitmapPixels(s))
              s.liveFrame
            else ...<Object?>[
              s.liveFrame != null,
              s.liveFrame?.width,
              s.liveFrame?.height,
            ],
            s.liveFrameCameraId,
            s.livePreviewSurface,
            s.previewTextureId,
            s.previewTextureWidth,
            s.previewTextureHeight,
            s.previewRenderMode,
            s.liveFrameCropFactor,
          ],
        ]),
        s,
      );

  /// Selects only the shell/chrome fields rendered by `ViewfinderWorkspace`,
  /// isolating 30–60 FPS `liveFrame` pixels/scopes, 60 Hz IMU horizon/plumb
  /// ticks, rangefinder patch telemetry, and GPU surface updates into
  /// [selectViewfinderSlice] (`ViewfinderLivePreviewConsumer`) and scoped
  /// consumers (mirroring `selectFilmLabControlsSlice` / `selectFilmLabSlice`).
  static WorkspaceStateSlice<Object> selectViewfinderControlsSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.liveFrame != null,
          s.liveFrame?.width,
          s.liveFrame?.height,
          s.previewTextureId,
          s.previewTextureWidth,
          s.previewTextureHeight,
          s.livePreviewSurface,
          if (s.liveFrame != null &&
              (s.liveFrame!.width <= 0 || s.liveFrame!.height <= 0))
            s.liveFrame?.gradedBmpBytes,
          s.liveCameraStatus,
          s.captureOrientation,
          s.displayRotationDegrees,
          s.isLandscape,
          s.showLevelIndicator,
          s.showMiniHistogram,
          s.showLiveScopes,
          s.showManualDials,
          s.showRangefinderHistogram,
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.filmStockCatalog,
          s.savedFilmicRecipes,
          s.monoContrastFilter,
          s.activeDial,
          s.captureMode,
          s.preferredSinglePhotoMode,
          s.gridMode,
          s.framingViewMode,
          s.lensFocalMm,
          s.scopeDisplayMode,
          s.feedSourceMode,
          s.scenePreset,
          _quantizedFocusDistanceKey(s),
          s.isAutoFocus,
          s.isAutoExposure,
          s.exposureControlMode,
          s.hasManualEvOverride,
          s.hasManualWbOverride,
          s.selfTimer,
          s.flashMode,
          s.afAssistLightMode,
          s.modifiersBypassed,
          s.activeEditDocument,
          s.useBayerRawPipeline,
          s.splitCompareEnabled,
          s.splitCompareRatio,
          s.splitCompareBaseline,
          s.holdingOriginalCompare,
          s.captureStatus,
          _viewfinderPhotoRollSummaryKey(s.capturedRoll),
          _viewfinderVideoRollSummaryKey(s.capturedVideoClips),
          s.rollRestore,
          s.photoFileFormat,
          s.hardwareCapabilities,
          s.maxResolutionCaptureEnabled,
          s.autoMacroEnabled,
          s.qrScannerEnabled,
          s.detectedViewfinderQr,
          s.pinchZoomMode,
          s.tabletShutterPlacement,
          s.floatingHudPosition,
          s.filmRollSession,
          s.availablePhysicalCameras,
          s.cameraApertureFNumbers,
          s.liveApertureFNumber,
          _viewfinderControlsHudKey(s),
          _recordingStateDisplayKey(s.recordingState),
          s.proStudioPrefs,
          s.liveAudioTelemetry != LiveAudioLevelTelemetry.silent,
          s.logRecordingEnabled,
          s.logFlatViewEnabled,
          s.canEnableLogRecording,
          s.logSourceLabel,
          s.multiExposureSession,
          s.gpsTaggingMode,
          s.gpsFixStatus,
          s.shutterReleaseSeq,
          s.inFlightCaptureFrameId,
          s.inFlightCapturedAt,
          s.autoExposureGuardrails,
          s.isAutoExposureBounded,
          s.isAutoExposureShutterBounded,
          s.isAutoExposureIsoBounded,
          s.photoFrameConfig,
          s.showRewindRollPromptBanner,
          s.outputResolution,
        ]),
        s,
      );

  static bool _livePreviewConsumesBitmapPixels(FilmicStudioState s) =>
      s.livePreviewSurface != LivePreviewSurface.flutterTexture ||
      s.splitCompareEnabled ||
      s.holdingOriginalCompare ||
      ((s.captureMode == CaptureMode.video ||
              s.recordingState is RecordingActive) &&
          s.logFlatViewEnabled) ||
      s.activeRecipe.falseColorEnabled ||
      s.focusExposureHud.darkroomOneToOneLoupeActive ||
      s.focusExposureHud.activeLoupe != FocusLoupeMagnification.off ||
      (s.inFlightCaptureFrameId != null && s.liveFrame == null);

  static bool _viewfinderConsumesLiveFramePixels(FilmicStudioState s) =>
      _livePreviewConsumesBitmapPixels(s);

  /// Selects the high-frequency live preview canvas slice watched by
  /// `ViewfinderLivePreviewConsumer` (30–60 FPS `liveFrame` pixels & corner
  /// histogram scopes, GPU surface texture, 60 Hz horizon/plumb IMU state,
  /// and rangefinder patch telemetry), mirroring `selectFilmLabSlice`.
  static WorkspaceStateSlice<Object> selectViewfinderSlice(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          if (_viewfinderConsumesLiveFramePixels(s))
            s.liveFrame
          else ...<Object?>[
            s.liveFrame != null,
            s.liveFrame?.width,
            s.liveFrame?.height,
            if (s.showMiniHistogram && !s.showLiveScopes) s.liveFrame?.scopes,
          ],
          s.liveFrameCropFactor,
          s.liveFrameCameraId,
          s.livePreviewSurface,
          s.previewTextureId,
          s.previewTextureWidth,
          s.previewTextureHeight,
          s.previewRenderMode,
          s.liveCameraStatus,
          s.captureOrientation,
          s.displayRotationDegrees,
          s.showLevelIndicator,
          s.showMiniHistogram,
          s.showLiveScopes,
          s.showRangefinderHistogram,
          s.activeStockId,
          _RecipeControlsKey(
            recipe: s.activeRecipe,
            ignoreAutoExposureMetering: s.isAutoExposure,
          ),
          s.filmStockCatalog,
          s.savedFilmicRecipes,
          s.monoContrastFilter,
          s.gridMode,
          s.framingViewMode,
          s.lensFocalMm,
          s.feedSourceMode,
          s.scenePreset,
          s.focusDistanceM,
          s.isAutoFocus,
          s.hasManualEvOverride,
          s.useBayerRawPipeline,
          s.splitCompareEnabled,
          s.splitCompareRatio,
          s.splitCompareBaseline,
          s.holdingOriginalCompare,
          s.captureMode,
          _recordingStateDisplayKey(s.recordingState),
          s.logFlatViewEnabled,
          s.hardwareCapabilities,
          s.availablePhysicalCameras,
          s.cameraApertureFNumbers,
          s.liveApertureFNumber,
          s.focusExposureHud,
          s.multiExposureSession,
          s.rangefinderPatch,
          s.detectedViewfinderQr,
          s.captureStatus,
          s.rollRestore,
        ]),
        s,
      );

  /// Isolated 60 Hz IMU horizon/plumb selector consumed exclusively by the
  /// leaf `ViewfinderHorizonLevelConsumer` `RepaintBoundary` so hand tremor
  /// never rebuilds `ViewfinderCanvas`, `Texture`, or sibling chrome.
  static WorkspaceStateSlice<Object> selectViewfinderHorizonSlice(
    FilmicStudioState s,
  ) {
    final visible = s.showLevelIndicator &&
        s.canUseHorizonLevel &&
        !s.activeRecipe.falseColorEnabled &&
        !s.splitCompareEnabled &&
        !s.holdingOriginalCompare;
    return WorkspaceStateSlice<Object>(
      _FieldListKey(<Object?>[
        visible,
        if (visible) ...<Object?>[
          s.horizonRollDegrees,
          s.horizonLevel,
          s.isHorizonLevelSettled,
          s.captureOrientation,
          s.displayRotationDegrees,
          s.focusExposureHud.isMfDialActive,
          s.focusExposureHud.overlapsCentralHorizonRegion(
            isAutoFocus: s.isAutoFocus,
          ),
          s.isRecordingVideo
              ? FramingAspectRatio.openGate
              : s.activeRecipe.typedFramingMask,
          s.activeRecipe.typedDesqueezeRatio,
          s.framingViewMode,
          s.displayedViewfinderCropFactor,
        ],
      ]),
      s,
    );
  }

  /// Selects live scopes for `ViewfinderRangefinderTopPlateBand` without
  /// rebuilding the outer `ViewfinderWorkspace` shell.
  static WorkspaceStateSlice<Object> selectViewfinderRangefinderTopPlateScopes(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.showRangefinderHistogram && !s.showLiveScopes
              ? s.liveFrame?.scopes
              : s.liveFrame?.scopes.dynamicRangeStops.toStringAsFixed(1),
        ]),
        s,
      );

  /// Selects live scope frames for the bottom-deck `ScopesHudPanel` while
  /// live scopes are open without rebuilding `ViewfinderWorkspace`.
  static WorkspaceStateSlice<Object> selectViewfinderLiveScopesFrame(
    FilmicStudioState s,
  ) =>
      WorkspaceStateSlice<Object>(
        _FieldListKey(<Object?>[
          s.liveFrame?.scopes,
          s.previewTextureId,
          s.livePreviewSurface,
          s.liveCameraStatus,
        ]),
        s,
      );
}
