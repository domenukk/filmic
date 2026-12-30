part of 'capture_roll_store.dart';

/// Persisted live-camera film simulation (`activeStockId`, `activeRecipe`,
/// and `showLevelIndicator`) restored across cold app restarts.
final class PersistedCameraSession {
  const PersistedCameraSession({
    required this.activeStockId,
    required this.activeRecipe,
    this.activePushPullStop = FilmPushPullStop.boxSpeed,
    this.showLevelIndicator = true,
    this.autoExposureGuardrails = const AutoExposureGuardrails(),
    this.photoFrameConfig = const PhotoFrameConfig(),
  });

  static const String _stockIdKey = 'activeStockId';
  static const String _pushPullStopKey = 'activePushPullStop';
  static const String _recipeJsonKey = 'activeRecipeJson';
  static const String _showLevelIndicatorKey = 'showLevelIndicator';
  static const String _aeGuardrailsKey = 'autoExposureGuardrails';
  static const String _photoFrameConfigKey = 'photoFrameConfig';

  final FilmStockId activeStockId;
  final FilmRecipe activeRecipe;
  final FilmPushPullStop activePushPullStop;
  final bool showLevelIndicator;
  final AutoExposureGuardrails autoExposureGuardrails;
  final PhotoFrameConfig photoFrameConfig;

  Map<String, Object?> toJson(String Function(FilmRecipe) encodeRecipe) =>
      <String, Object?>{
        _stockIdKey: activeStockId.name,
        if (activePushPullStop != FilmPushPullStop.boxSpeed)
          _pushPullStopKey: activePushPullStop.name,
        _recipeJsonKey: encodeRecipe(activeRecipe),
        _showLevelIndicatorKey: showLevelIndicator,
        _aeGuardrailsKey: autoExposureGuardrails.toJson(),
        _photoFrameConfigKey: photoFrameConfig.toJson(),
      };

  static PersistedCameraSession? tryFromJson(
    Map<String, Object?> json, {
    required FilmRecipe Function(String) decodeRecipe,
  }) {
    final rawStock = json[_stockIdKey];
    final rawRecipe = json[_recipeJsonKey];
    if (rawStock is! String || rawRecipe is! String || rawRecipe.isEmpty) {
      return null;
    }
    final stockId = tryParseFilmStockId(rawStock);
    if (stockId == null) {
      return null;
    }
    final rawPushPull = json[_pushPullStopKey];
    final rawShowLevel = json[_showLevelIndicatorKey];
    final rawAe = json[_aeGuardrailsKey];
    final rawFrame = json[_photoFrameConfigKey];
    return PersistedCameraSession(
      activeStockId: stockId,
      activeRecipe: decodeRecipe(rawRecipe),
      activePushPullStop: rawPushPull is String
          ? (FilmPushPullStop.values
                    .where((s) => s.name == rawPushPull)
                    .firstOrNull ??
                FilmPushPullStop.boxSpeed)
          : FilmPushPullStop.boxSpeed,
      showLevelIndicator: rawShowLevel is bool ? rawShowLevel : true,
      autoExposureGuardrails: rawAe is Map<String, Object?>
          ? AutoExposureGuardrails.fromJson(rawAe)
          : const AutoExposureGuardrails(),
      photoFrameConfig: rawFrame is Map<String, Object?>
          ? PhotoFrameConfig.fromJson(rawFrame)
          : const PhotoFrameConfig(),
    );
  }
}

/// Frames and video clips restored from storage at startup.
final class RestoredRoll {
  const RestoredRoll({
    required this.frames,
    required this.damaged,
    required this.nextFrameNumber,
    this.filmRollSession = const FilmRollSession.unloaded(),
    this.videoClips = const <VideoRollItem>[],
    this.pendingPhotoCaptures = const <PendingPhotoCaptureEntry>[],
    this.pendingVideoRecording,
    this.studioSettings,
    this.cameraSession,
  });

  /// Readable frames, newest first.
  final List<CapturedFrameRecord> frames;

  /// Entries that exist in storage but could not be restored.
  final List<DamagedRollEntry> damaged;

  /// Next unused capture number: above every frame folder in storage
  /// (restored, damaged, or unindexed), so a new frame never overwrites one.
  final int nextFrameNumber;

  /// Restored S10 film roll session state.
  final FilmRollSession filmRollSession;

  /// Restored S7 / S7b video clips and their pending/completed development state.
  final List<VideoRollItem> videoClips;

  /// Crash-safe pending photo capture journal entries awaiting automatic resume (oldest first).
  final List<PendingPhotoCaptureEntry> pendingPhotoCaptures;

  /// Interrupted active video recording WAL entry awaiting cold-boot inspection & adoption.
  final PendingVideoRecordingEntry? pendingVideoRecording;

  /// Persisted camera, Film Lab, monitoring, and Settings preferences, or `null` when never written.
  final PersistedStudioSettings? studioSettings;

  /// Restored live-camera film simulation and recipe (`camera_session.json`).
  final PersistedCameraSession? cameraSession;

  /// Persisted viewfinder pinch-to-zoom preference, or `null` when never written.
  PinchZoomMode? get pinchZoomMode => studioSettings?.pinchZoomMode;
}

extension _CaptureRollStoreImplX on CaptureRollStore {
  Map<String, Object?>? _lookupRawEntry(String frameId) =>
      _entries.where((entry) => rawRollEntryId(entry) == frameId).firstOrNull;

  Future<({String? jpegPath, String? dngPath})?> _loadSavePathsImpl(
    String frameId, {
    required bool hasNegative,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
  }) {
    final raw = _lookupRawEntry(frameId);
    final isRawOnly = raw != null && rawRollEntryIsRawOnly(raw);
    final paths = describeFramePaths(
      frameId,
      hasNegative: hasNegative,
      photoFormat: photoFormat,
    );
    bool isFilesystemPath(String? path) =>
        path != null &&
        path.isNotEmpty &&
        !path.startsWith(CaptureRollStore._memoryUriShortPrefix) &&
        !path.startsWith(CaptureRollStore._memoryUriLongPrefix) &&
        !path.startsWith(StorageConstants.indexedDbLocationPrefix);
    final jpegPath = (!isRawOnly && isFilesystemPath(paths.jpegPath))
        ? paths.jpegPath
        : null;
    final dngPath = (hasNegative && isFilesystemPath(paths.dngPath))
        ? paths.dngPath
        : null;
    if (jpegPath == null && dngPath == null) {
      return SynchronousFuture<({String? jpegPath, String? dngPath})?>(null);
    }
    return SynchronousFuture<({String? jpegPath, String? dngPath})?>((
      jpegPath: jpegPath,
      dngPath: dngPath,
    ));
  }

  Future<Uint8List?> _readPreviewImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    final files = raw?[CaptureRollStore._entryFilesKey];
    final preferredKey =
        files is Map<String, Object?> &&
            files[CaptureRollStore._entryPreviewFileKey] is String
        ? files[CaptureRollStore._entryPreviewFileKey] as String
        : null;
    return _payloadIo.readPreview(frameId, preferredKey: preferredKey);
  }

  Future<FrameScopes?> _loadFrameScopesFromManifestImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    final files = raw?[CaptureRollStore._entryFilesKey];
    final preferredKey =
        files is Map<String, Object?> &&
            files[CaptureRollStore._entryManifestFileKey] is String
        ? files[CaptureRollStore._entryManifestFileKey] as String
        : null;
    return _payloadIo.loadFrameScopesFromManifest(
      frameId,
      preferredKey: preferredKey,
    );
  }

  Future<Uint8List> _readDevelopedJpegImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    return _payloadIo.readDevelopedJpeg(
      frameId,
      preferredKey: raw != null ? rawRollEntryDevelopedKey(raw) : null,
    );
  }

  Future<Uint8List> _readUngradedPreviewImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    return _payloadIo.readUngradedPreview(
      frameId,
      negativeKey: raw != null ? rawRollEntryNegativeKey(raw) : null,
      originalJpegKey: raw != null ? rawRollEntryOriginalJpegKey(raw) : null,
      rawOwnerId: raw != null ? rawRollEntryRawOwnerId(raw) : null,
      isRawOnly: raw != null && rawRollEntryIsRawOnly(raw),
    );
  }

  Future<Uint8List?> _readNegativeImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    return _payloadIo.readNegative(
      frameId,
      preferredKey: raw != null ? rawRollEntryNegativeKey(raw) : null,
      rawOwnerId: raw != null ? rawRollEntryRawOwnerId(raw) : null,
    );
  }

  Future<Uint8List?> _readOriginalJpegImpl(String frameId) {
    final raw = _lookupRawEntry(frameId);
    return _payloadIo.readOriginalJpeg(
      frameId,
      preferredKey: raw != null ? rawRollEntryOriginalJpegKey(raw) : null,
      rawOwnerId: raw != null ? rawRollEntryRawOwnerId(raw) : null,
    );
  }

  ({String jpegPath, String? dngPath, String? originalJpegPath})
  _describeFramePathsImpl(
    String frameId, {
    required bool hasNegative,
    bool hasOriginalJpeg = false,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
  }) {
    final raw = _lookupRawEntry(frameId);
    return _payloadIo.describeFramePaths(
      frameId,
      hasNegative: hasNegative,
      hasOriginalJpeg: hasOriginalJpeg,
      photoFormat: photoFormat,
      indexedDevelopedKey: raw != null ? rawRollEntryDevelopedKey(raw) : null,
      indexedNegativeKey: raw != null ? rawRollEntryNegativeKey(raw) : null,
      indexedOriginalJpegKey: raw != null
          ? rawRollEntryOriginalJpegKey(raw)
          : null,
      rawOwnerId: raw != null ? rawRollEntryRawOwnerId(raw) : null,
    );
  }
}
