/// Storage directory names and on-disk file names for Filmic's persistent data.
library;

abstract final class StorageConstants {
  /// Sub-directory (native) / object store (web) for saved `.filmic` recipes.
  static const String recipesLocationName = 'recipes';

  /// Sub-directory (native) / object store (web) for the persistent Darkroom roll.
  static const String rollLocationName = 'roll';

  /// Sub-directory of the user's documents directory for exported bundles.
  /// On the web exports are browser downloads; the name labels that location.
  static const String exportsLocationName = 'Filmic';

  /// Sub-directory of the platform cache directory for the engine's compiled
  /// GPU shaders and Vulkan pipeline caches (native only).
  static const String gpuCacheLocationName = 'gpu-compute';

  /// Temporary sub-directory for video capture staging.
  static const String videoCapturesTempSubdir = 'filmic_video_captures';

  /// Temporary sub-directory for native camera photo/RAW capture staging.
  static const String capturesCacheSubdir = 'captures';

  /// Temporary sub-directory in OS temp for 1-tap Share staging files.
  static const String shareStagingSubdir = 'filmic_share_staging';

  /// Standard Android/Linux cache directory name adjacent to `files/`.
  static const String cacheSubdirName = 'cache';

  /// Standard Apple cache directory name under `Library/`.
  static const String appleCachesSubdirName = 'Caches';

  /// Default lossy photo delivery compression quality (`88` Balanced 4:2:0 progressive).
  static const int defaultPhotoCompressionQuality = 88;

  /// Status messages for blocked shutter taps and storage maintenance.
  static const String shutterBlockedCaptureInFlightMessage =
      'Finishing previous exposure — ready in a moment.';
  static const String shutterBlockedRollRestoringMessage =
      'Restoring camera roll — ready in a moment.';
  static const String shutterBlockedCameraConnectingMessage =
      'Starting camera — ready in a moment.';
  static const String clearedTempCacheZeroMessage =
      'Temp & export cache already clean';
  static const String clearedTempCachePrefix = 'Cleared ';
  static const String clearedTempCacheSuffix = ' of temp & cache files';
  static const String autoLoadedNextRollPrefix = 'Roll full — loaded Roll #';

  /// Sub-directory of the roll location for recorded clips: Log (and SDR)
  /// originals stay there for grading in post, outside any purgeable cache.
  static const String videoNegativesSubdir = 'videos';

  /// Path segment of Apple's purgeable cache directory, where earlier versions
  /// recorded clips; such clips are moved into [videoNegativesSubdir].
  static const String purgeableCacheSegment = '/Library/Caches/';

  /// Path segment of Android's purgeable capture cache directory (`cacheDir`),
  /// moved into [videoNegativesSubdir] alongside [purgeableCacheSegment].
  static const String androidPurgeableCacheSegment = '/cache/captures/';

  /// Suffix of the temporary file written before an atomic rename.
  static const String atomicWriteTempSuffix = '.tmp';

  /// Roll index file at the root of the roll location.
  static const String rollIndexFileName = 'roll_index.json';

  /// Video roll index file at the root of the roll location.
  static const String videoRollIndexFileName = 'video_roll_index.json';

  /// Sub-directory under `roll/` holding durable crash-safe pending photo capture jobs.
  static const String pendingCapturesSubdir = 'pending_captures';

  /// Pending photo capture WAL index file at the root of the roll location.
  static const String pendingCapturesIndexFileName =
      'pending_captures_index.json';

  /// Schema version written into [pendingCapturesIndexFileName].
  static const int pendingCapturesFormatVersion = 1;

  /// Active mid-recording video WAL file at the root of the roll location.
  static const String pendingVideoRecordingFileName =
      'pending_video_recording.json';

  /// Schema version written into [pendingVideoRecordingFileName].
  static const int pendingVideoRecordingFormatVersion = 1;

  /// Maximum automatic crash-recovery attempts before preserving raw negatives
  /// as a surfaced damaged entry without infinite crash-loop retries.
  static const int maxPendingCaptureRecoveryAttempts = 5;

  /// Prefix of staged raw/JPEG input files inside `pending_captures/<jobId>/`.
  static const String pendingCaptureInputPrefix = 'input_';

  /// Merged burst/multi-exposure DNG filename inside `pending_captures/<jobId>/`.
  static const String pendingCaptureMergedDngFileName = 'merged.dng';

  /// Output stem for developed photo files inside `pending_captures/<jobId>/`.
  static const String pendingCaptureDevelopedStem = 'developed';

  /// Prefix of unique pending photo capture job folder identifiers.
  static const String pendingCaptureJobIdPrefix = 'pcap_';

  /// Persisted camera studio preferences at the root of the roll location.
  static const String studioSettingsFileName = 'studio_settings.json';

  /// Persisted camera session state (`activeStockId` and `activeRecipe`) at the
  /// root of the roll location so the last-picked film simulation survives cold restarts.
  static const String cameraSessionFileName = 'camera_session.json';

  /// Schema version written into [studioSettingsFileName].
  static const int studioSettingsFormatVersion = 1;

  /// JSON keys stored in [studioSettingsFileName].
  static const String studioFormatVersionKey = 'formatVersion';
  static const String pinchZoomModeKey = 'pinchZoomMode';
  static const String activeStockIdKey = 'activeStockId';
  static const String activePushPullStopKey = 'activePushPullStop';
  static const String activeRecipeJsonKey = 'activeRecipeJson';
  static const String exposureBiasEvKey = 'exposureBiasEv';
  static const String captureModeKey = 'captureMode';
  static const String preferredSinglePhotoModeKey = 'preferredSinglePhotoMode';
  static const String lensFocalMmKey = 'lensFocalMm';
  static const String gridModeKey = 'gridMode';
  static const String framingViewModeKey = 'framingViewMode';
  static const String outputResolutionKey = 'outputResolution';
  static const String maxResolutionCaptureKey = 'maxResolutionCaptureEnabled';
  static const String autoMacroEnabledKey = 'autoMacroEnabled';
  static const String useBayerRawPipelineKey = 'useBayerRawPipeline';
  static const String tabletShutterPlacementKey = 'tabletShutterPlacement';
  static const String afTrackingModeKey = 'afTrackingMode';
  static const String gpsTaggingModeKey = 'gpsTaggingMode';
  static const String logRecordingEnabledKey = 'logRecordingEnabled';
  static const String showLevelIndicatorKey = 'showLevelIndicator';
  static const String qrScannerEnabledKey = 'qrScannerEnabled';
  static const String showMiniHistogramKey = 'showMiniHistogram';
  static const String showLiveScopesKey = 'showLiveScopes';
  static const String showRangefinderHistogramKey = 'showRangefinderHistogram';
  static const String scopeDisplayModeKey = 'scopeDisplayMode';
  static const String awbAlgorithmKey = 'awbAlgorithm';
  static const String monoContrastFilterKey = 'monoContrastFilter';
  static const String selfTimerKey = 'selfTimer';
  static const String splitCompareEnabledKey = 'splitCompareEnabled';
  static const String splitCompareRatioKey = 'splitCompareRatio';
  static const String flashModeKey = 'flashMode';
  static const String afAssistLightModeKey = 'afAssistLightMode';
  static const String photoFileFormatKey = 'photoFileFormat';
  static const String photoCompressionQualityKey = 'photoCompressionQuality';
  static const String saveRawDngToLibraryKey = 'saveRawDngToLibrary';
  static const String webAutoDownloadCapturesKey = 'webAutoDownloadCaptures';
  static const String shareMetadataPolicyKey = 'shareMetadataPolicy';

  /// Read-only legacy boolean JSON key migrated into [shareMetadataPolicyKey].
  static const String legacyStripMetadataOnShareKey = 'stripMetadataOnShare';
  static const String proVideoFrameRateKey = 'proVideoFrameRate';
  static const String proVideoShutterAngleKey = 'proVideoShutterAngle';
  static const String videoStabilizationModeKey = 'videoStabilizationMode';
  static const String proAudioInputModeKey = 'proAudioInputMode';
  static const String customLutMixStrengthKey = 'customLutMixStrength';
  static const String activeSavedCubeLutIdKey = 'activeSavedCubeLutId';
  static const String hapticsEnabledKey = 'hapticsEnabled';
  static const String cubeLutLibrarySubdir = 'luts';
  static const String floatingHudNormXKey = 'floatingHudNormX';
  static const String floatingHudNormYKey = 'floatingHudNormY';
  static const String webVideoBlobKeyPrefix = 'video_clips/';
  static const String webVideoBlobFileName = 'video.bin';
  static const String webVideoMimeFileName = 'mime.txt';

  /// Schema version written into (and required from) the roll index.
  static const int rollIndexFormatVersion = 1;

  /// Suffix appended when an unreadable roll index is moved aside.
  static const String damagedFileSuffix = '.damaged';

  /// Separator of roll keys (`FRM-0001/developed.jpg`), on every platform.
  static const String rollKeySeparator = '/';

  /// Windows native path separator normalized to [rollKeySeparator] when matching cache segments.
  static const String windowsPathSeparator = r'\';

  /// Per-frame file names inside `roll/<frame id>/`.
  static const String rollNegativeFileName = 'negative.dng';
  static const String rollPrunedNegativeFileName = 'negative.pruned.dng';
  static const String rollOriginalJpegFileName = 'original.jpg';
  static const String rollDevelopedFileName = 'developed.jpg';
  static const String rollDevelopedWebpFileName = 'developed.webp';
  static const String rollDevelopedJxlFileName = 'developed.jxl';
  static const String rollFramedCameraRollFileName = 'framed_camera_roll.jpg';
  static const String rollPreviewJpegFileName = 'preview.jpg';
  static const String rollPreviewFileName = 'preview.bmp';
  static const String rollUngradedJpegFileName = 'ungraded.jpg';
  static const String rollUngradedFileName = 'ungraded.bmp';
  static const String rollRecipeFileName = 'recipe.filmic';
  static const String rollManifestFileName = 'manifest.json';
  static const String rollVideoPosterJpegFileName = 'poster.jpg';
  static const String rollVideoPosterFileName = 'poster.bmp';
  static const String rollVideoRawLogPosterFileName = 'log_poster.bmp';

  /// IndexedDB database name and schema version on the web.
  static const String indexedDbDatabaseName = 'filmic';
  static const int indexedDbSchemaVersion = 1;

  /// Prefix of human-readable IndexedDB locations (`indexeddb:roll/FRM-0001/...`).
  static const String indexedDbLocationPrefix = 'indexeddb:';

  /// IndexedDB transaction modes.
  static const String indexedDbReadOnly = 'readonly';
  static const String indexedDbReadWrite = 'readwrite';

  /// Maximum retries when replacing/deleting locked files on Windows.
  static const int windowsFileOpRetries = 5;

  /// Delay between retry attempts on Windows file sharing collisions.
  static const Duration windowsFileOpRetryDelay = Duration(milliseconds: 20);
}
