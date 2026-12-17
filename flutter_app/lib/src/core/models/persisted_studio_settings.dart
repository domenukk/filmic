import '../../rust/api.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../constants/storage_constants.dart';
import 'camera_enums.dart';
import 'film_roll_session.dart';
import 'pro_studio_controls.dart';

T? _enumByNameOrNull<T extends Enum>(List<T> values, Object? raw) {
  if (raw is! String || raw.isEmpty) {
    return null;
  }
  for (final value in values) {
    if (value.name == raw) {
      return value;
    }
  }
  return null;
}

double? _finiteDoubleOrNull(Object? raw) {
  if (raw is num) {
    final value = raw.toDouble();
    if (value.isFinite) {
      return value;
    }
  }
  return null;
}

bool? _boolOrNull(Object? raw) => raw is bool ? raw : null;

const String _legacyPinchZoomLensStopsKey = 'lensStops';

PinchZoomMode? _parseNormalizedPinchZoomMode(Object? raw) {
  if (raw is! String || raw.isEmpty) {
    return null;
  }
  if (raw == _legacyPinchZoomLensStopsKey ||
      _enumByNameOrNull(PinchZoomMode.values, raw) != null) {
    return PinchZoomMode.continuous;
  }
  return null;
}

/// Persisted photographer camera, Film Lab, monitoring, and Settings preferences
/// stored in `studio_settings.json` across app launches.
final class PersistedStudioSettings {
  const PersistedStudioSettings({
    this.activeStockId,
    this.activePushPullStop,
    this.activeRecipe,
    this.activeRecipeJson,
    this.exposureBiasEv,
    this.captureMode,
    this.preferredSinglePhotoMode,
    this.lensFocalMm,
    this.gridMode,
    this.framingViewMode,
    this.pinchZoomMode,
    this.outputResolution,
    this.maxResolutionCaptureEnabled,
    this.autoMacroEnabled,
    this.qrScannerEnabled,
    this.useBayerRawPipeline,
    this.tabletShutterPlacement,
    this.afTrackingMode,
    this.gpsTaggingMode,
    this.logRecordingEnabled,
    this.showLevelIndicator,
    this.showMiniHistogram,
    this.showLiveScopes,
    this.showRangefinderHistogram,
    this.scopeDisplayMode,
    this.awbAlgorithm,
    this.monoContrastFilter,
    this.selfTimer,
    this.splitCompareEnabled,
    this.splitCompareRatio,
    this.flashMode,
    this.afAssistLightMode,
    this.photoFileFormat,
    this.photoCompressionQuality,
    this.saveRawDngToLibrary,
    this.webAutoDownloadCaptures,
    this.shareMetadataPolicy,
    this.proVideoFrameRate,
    this.proVideoShutterAngle,
    this.videoStabilizationMode,
    this.proAudioInputMode,
    this.customLutMixStrength,
    this.activeSavedCubeLutId,
    this.hapticsEnabled,
    this.floatingHudPosition,
  });

  final FilmStockId? activeStockId;
  final FilmPushPullStop? activePushPullStop;
  final FilmRecipe? activeRecipe;
  final String? activeRecipeJson;
  final double? exposureBiasEv;
  final CaptureMode? captureMode;
  final CaptureMode? preferredSinglePhotoMode;
  final double? lensFocalMm;
  final ViewfinderGridMode? gridMode;
  final FramingViewMode? framingViewMode;
  final PinchZoomMode? pinchZoomMode;
  final OutputResolution? outputResolution;
  final bool? maxResolutionCaptureEnabled;
  final bool? autoMacroEnabled;
  final bool? qrScannerEnabled;
  final bool? useBayerRawPipeline;
  final TabletShutterPlacement? tabletShutterPlacement;
  final AfTrackingMode? afTrackingMode;
  final GpsTaggingMode? gpsTaggingMode;
  final bool? logRecordingEnabled;
  final bool? showLevelIndicator;
  final bool? showMiniHistogram;
  final bool? showLiveScopes;
  final bool? showRangefinderHistogram;
  final ScopeDisplayMode? scopeDisplayMode;
  final AwbAlgorithm? awbAlgorithm;
  final MonoContrastGlassFilter? monoContrastFilter;
  final SelfTimerDuration? selfTimer;
  final bool? splitCompareEnabled;
  final double? splitCompareRatio;
  final FlashMode? flashMode;
  final AfAssistLightMode? afAssistLightMode;
  final PhotoFileFormat? photoFileFormat;
  final int? photoCompressionQuality;
  final bool? saveRawDngToLibrary;
  final bool? webAutoDownloadCaptures;
  final ShareMetadataPolicy? shareMetadataPolicy;
  final ProVideoFrameRate? proVideoFrameRate;
  final ProVideoShutterAngle? proVideoShutterAngle;
  final VideoStabilizationMode? videoStabilizationMode;
  final ProAudioInputMode? proAudioInputMode;
  final double? customLutMixStrength;
  final String? activeSavedCubeLutId;
  final bool? hapticsEnabled;
  final (double, double)? floatingHudPosition;

  PersistedStudioSettings copyWith({
    FilmStockId? activeStockId,
    FilmPushPullStop? activePushPullStop,
    FilmRecipe? activeRecipe,
    String? activeRecipeJson,
    double? exposureBiasEv,
    CaptureMode? captureMode,
    CaptureMode? preferredSinglePhotoMode,
    double? lensFocalMm,
    ViewfinderGridMode? gridMode,
    FramingViewMode? framingViewMode,
    PinchZoomMode? pinchZoomMode,
    OutputResolution? outputResolution,
    bool? maxResolutionCaptureEnabled,
    bool? autoMacroEnabled,
    bool? qrScannerEnabled,
    bool? useBayerRawPipeline,
    TabletShutterPlacement? tabletShutterPlacement,
    AfTrackingMode? afTrackingMode,
    GpsTaggingMode? gpsTaggingMode,
    bool? logRecordingEnabled,
    bool? showLevelIndicator,
    bool? showMiniHistogram,
    bool? showLiveScopes,
    bool? showRangefinderHistogram,
    ScopeDisplayMode? scopeDisplayMode,
    AwbAlgorithm? awbAlgorithm,
    MonoContrastGlassFilter? monoContrastFilter,
    SelfTimerDuration? selfTimer,
    bool? splitCompareEnabled,
    double? splitCompareRatio,
    FlashMode? flashMode,
    AfAssistLightMode? afAssistLightMode,
    PhotoFileFormat? photoFileFormat,
    int? photoCompressionQuality,
    bool? saveRawDngToLibrary,
    bool? webAutoDownloadCaptures,
    ShareMetadataPolicy? shareMetadataPolicy,
    ProVideoFrameRate? proVideoFrameRate,
    ProVideoShutterAngle? proVideoShutterAngle,
    VideoStabilizationMode? videoStabilizationMode,
    ProAudioInputMode? proAudioInputMode,
    double? customLutMixStrength,
    String? activeSavedCubeLutId,
    bool clearActiveSavedCubeLutId = false,
    bool? hapticsEnabled,
    (double, double)? floatingHudPosition,
    bool clearFloatingHudPosition = false,
  }) =>
      PersistedStudioSettings(
        activeStockId: activeStockId ?? this.activeStockId,
        activePushPullStop: activePushPullStop ?? this.activePushPullStop,
        activeRecipe: activeRecipe ?? this.activeRecipe,
        activeRecipeJson: activeRecipeJson ?? this.activeRecipeJson,
        exposureBiasEv: exposureBiasEv ?? this.exposureBiasEv,
        captureMode: captureMode ?? this.captureMode,
        preferredSinglePhotoMode:
            preferredSinglePhotoMode ?? this.preferredSinglePhotoMode,
        lensFocalMm: lensFocalMm ?? this.lensFocalMm,
        gridMode: gridMode ?? this.gridMode,
        framingViewMode: framingViewMode ?? this.framingViewMode,
        pinchZoomMode: pinchZoomMode ?? this.pinchZoomMode,
        outputResolution: outputResolution ?? this.outputResolution,
        maxResolutionCaptureEnabled:
            maxResolutionCaptureEnabled ?? this.maxResolutionCaptureEnabled,
        autoMacroEnabled: autoMacroEnabled ?? this.autoMacroEnabled,
        qrScannerEnabled: qrScannerEnabled ?? this.qrScannerEnabled,
        useBayerRawPipeline: useBayerRawPipeline ?? this.useBayerRawPipeline,
        tabletShutterPlacement:
            tabletShutterPlacement ?? this.tabletShutterPlacement,
        afTrackingMode: afTrackingMode ?? this.afTrackingMode,
        gpsTaggingMode: gpsTaggingMode ?? this.gpsTaggingMode,
        logRecordingEnabled: logRecordingEnabled ?? this.logRecordingEnabled,
        showLevelIndicator: showLevelIndicator ?? this.showLevelIndicator,
        showMiniHistogram: showMiniHistogram ?? this.showMiniHistogram,
        showLiveScopes: showLiveScopes ?? this.showLiveScopes,
        showRangefinderHistogram:
            showRangefinderHistogram ?? this.showRangefinderHistogram,
        scopeDisplayMode: scopeDisplayMode ?? this.scopeDisplayMode,
        awbAlgorithm: awbAlgorithm ?? this.awbAlgorithm,
        monoContrastFilter: monoContrastFilter ?? this.monoContrastFilter,
        selfTimer: selfTimer ?? this.selfTimer,
        splitCompareEnabled: splitCompareEnabled ?? this.splitCompareEnabled,
        splitCompareRatio: splitCompareRatio ?? this.splitCompareRatio,
        flashMode: flashMode ?? this.flashMode,
        afAssistLightMode: afAssistLightMode ?? this.afAssistLightMode,
        photoFileFormat: photoFileFormat ?? this.photoFileFormat,
        photoCompressionQuality:
            photoCompressionQuality ?? this.photoCompressionQuality,
        saveRawDngToLibrary: saveRawDngToLibrary ?? this.saveRawDngToLibrary,
        webAutoDownloadCaptures:
            webAutoDownloadCaptures ?? this.webAutoDownloadCaptures,
        shareMetadataPolicy: shareMetadataPolicy ?? this.shareMetadataPolicy,
        proVideoFrameRate: proVideoFrameRate ?? this.proVideoFrameRate,
        proVideoShutterAngle: proVideoShutterAngle ?? this.proVideoShutterAngle,
        videoStabilizationMode:
            videoStabilizationMode ?? this.videoStabilizationMode,
        proAudioInputMode: proAudioInputMode ?? this.proAudioInputMode,
        customLutMixStrength: customLutMixStrength ?? this.customLutMixStrength,
        activeSavedCubeLutId: clearActiveSavedCubeLutId
            ? null
            : (activeSavedCubeLutId ?? this.activeSavedCubeLutId),
        hapticsEnabled: hapticsEnabled ?? this.hapticsEnabled,
        floatingHudPosition: clearFloatingHudPosition
            ? null
            : (floatingHudPosition ?? this.floatingHudPosition),
      );

  /// Encodes non-null fields into a versioned JSON map for `studio_settings.json`.
  Map<String, Object?> toJson({
    String Function(FilmRecipe recipe)? encodeRecipe,
  }) {
    final serializedRecipe = activeRecipeJson ??
        (activeRecipe != null && encodeRecipe != null
            ? encodeRecipe(activeRecipe!)
            : null);
    return <String, Object?>{
      StorageConstants.studioFormatVersionKey:
          StorageConstants.studioSettingsFormatVersion,
      if (activeStockId != null)
        StorageConstants.activeStockIdKey: activeStockId!.name,
      if (activePushPullStop != null)
        StorageConstants.activePushPullStopKey: activePushPullStop!.name,
      if (serializedRecipe != null && serializedRecipe.isNotEmpty)
        StorageConstants.activeRecipeJsonKey: serializedRecipe,
      if (exposureBiasEv != null)
        StorageConstants.exposureBiasEvKey: exposureBiasEv,
      if (captureMode != null)
        StorageConstants.captureModeKey: captureMode!.name,
      if (preferredSinglePhotoMode != null)
        StorageConstants.preferredSinglePhotoModeKey:
            preferredSinglePhotoMode!.name,
      if (lensFocalMm != null && lensFocalMm! > 0.0)
        StorageConstants.lensFocalMmKey: lensFocalMm,
      if (gridMode != null) StorageConstants.gridModeKey: gridMode!.name,
      if (framingViewMode != null)
        StorageConstants.framingViewModeKey: framingViewMode!.name,
      if (pinchZoomMode != null)
        StorageConstants.pinchZoomModeKey: pinchZoomMode!.name,
      if (outputResolution != null)
        StorageConstants.outputResolutionKey: outputResolution!.name,
      if (maxResolutionCaptureEnabled != null)
        StorageConstants.maxResolutionCaptureKey: maxResolutionCaptureEnabled,
      if (autoMacroEnabled != null)
        StorageConstants.autoMacroEnabledKey: autoMacroEnabled,
      if (qrScannerEnabled != null)
        StorageConstants.qrScannerEnabledKey: qrScannerEnabled,
      if (useBayerRawPipeline != null)
        StorageConstants.useBayerRawPipelineKey: useBayerRawPipeline,
      if (tabletShutterPlacement != null)
        StorageConstants.tabletShutterPlacementKey:
            tabletShutterPlacement!.name,
      if (afTrackingMode != null)
        StorageConstants.afTrackingModeKey: afTrackingMode!.name,
      if (gpsTaggingMode != null)
        StorageConstants.gpsTaggingModeKey: gpsTaggingMode!.name,
      if (logRecordingEnabled != null)
        StorageConstants.logRecordingEnabledKey: logRecordingEnabled,
      if (showLevelIndicator != null)
        StorageConstants.showLevelIndicatorKey: showLevelIndicator,
      if (showMiniHistogram != null)
        StorageConstants.showMiniHistogramKey: showMiniHistogram,
      if (showLiveScopes != null)
        StorageConstants.showLiveScopesKey: showLiveScopes,
      if (showRangefinderHistogram != null)
        StorageConstants.showRangefinderHistogramKey: showRangefinderHistogram,
      if (scopeDisplayMode != null)
        StorageConstants.scopeDisplayModeKey: scopeDisplayMode!.name,
      if (awbAlgorithm != null)
        StorageConstants.awbAlgorithmKey: awbAlgorithm!.name,
      if (monoContrastFilter != null)
        StorageConstants.monoContrastFilterKey: monoContrastFilter!.name,
      if (selfTimer != null) StorageConstants.selfTimerKey: selfTimer!.name,
      if (splitCompareEnabled != null)
        StorageConstants.splitCompareEnabledKey: splitCompareEnabled,
      if (splitCompareRatio != null)
        StorageConstants.splitCompareRatioKey: splitCompareRatio,
      if (flashMode != null) StorageConstants.flashModeKey: flashMode!.name,
      if (afAssistLightMode != null)
        StorageConstants.afAssistLightModeKey: afAssistLightMode!.name,
      if (photoFileFormat != null)
        StorageConstants.photoFileFormatKey: photoFileFormat!.name,
      if (photoCompressionQuality != null)
        StorageConstants.photoCompressionQualityKey: photoCompressionQuality,
      if (saveRawDngToLibrary != null)
        StorageConstants.saveRawDngToLibraryKey: saveRawDngToLibrary,
      if (webAutoDownloadCaptures != null)
        StorageConstants.webAutoDownloadCapturesKey: webAutoDownloadCaptures,
      if (shareMetadataPolicy != null)
        StorageConstants.shareMetadataPolicyKey: shareMetadataPolicy!.name,
      if (proVideoFrameRate != null)
        StorageConstants.proVideoFrameRateKey: proVideoFrameRate!.name,
      if (proVideoShutterAngle != null)
        StorageConstants.proVideoShutterAngleKey: proVideoShutterAngle!.name,
      if (videoStabilizationMode != null)
        StorageConstants.videoStabilizationModeKey:
            videoStabilizationMode!.name,
      if (proAudioInputMode != null)
        StorageConstants.proAudioInputModeKey: proAudioInputMode!.name,
      if (customLutMixStrength != null)
        StorageConstants.customLutMixStrengthKey: customLutMixStrength,
      if (activeSavedCubeLutId != null && activeSavedCubeLutId!.isNotEmpty)
        StorageConstants.activeSavedCubeLutIdKey: activeSavedCubeLutId,
      if (hapticsEnabled != null)
        StorageConstants.hapticsEnabledKey: hapticsEnabled,
      if (floatingHudPosition
          case (final double hx, final double hy)) ...<String, Object?>{
        StorageConstants.floatingHudNormXKey: hx.clamp(0.0, 1.0),
        StorageConstants.floatingHudNormYKey: hy.clamp(0.0, 1.0),
      },
    };
  }

  /// Decodes a persisted JSON map, tolerating absent or unrecognized fields.
  static PersistedStudioSettings fromJson(
    Map<String, Object?> raw, {
    FilmRecipe Function(String json)? decodeRecipe,
  }) {
    final hudX = _finiteDoubleOrNull(raw[StorageConstants.floatingHudNormXKey]);
    final hudY = _finiteDoubleOrNull(raw[StorageConstants.floatingHudNormYKey]);
    final decodedHudPos = (hudX != null && hudY != null)
        ? (hudX.clamp(0.0, 1.0), hudY.clamp(0.0, 1.0))
        : null;
    final rawRecipeJson = raw[StorageConstants.activeRecipeJsonKey];
    FilmRecipe? decodedRecipe;
    String? validRecipeJson;
    if (rawRecipeJson is String && rawRecipeJson.isNotEmpty) {
      validRecipeJson = rawRecipeJson;
      if (decodeRecipe != null) {
        decodedRecipe = decodeRecipe(rawRecipeJson);
      }
    }
    final rawFocal = _finiteDoubleOrNull(raw[StorageConstants.lensFocalMmKey]);
    final decodedPreferredSingle = _enumByNameOrNull(
      CaptureMode.values,
      raw[StorageConstants.preferredSinglePhotoModeKey],
    );
    return PersistedStudioSettings(
      activeStockId: tryParseFilmStockId(
        raw[StorageConstants.activeStockIdKey],
      ),
      activePushPullStop: _enumByNameOrNull(
        FilmPushPullStop.values,
        raw[StorageConstants.activePushPullStopKey],
      ),
      activeRecipe: decodedRecipe,
      activeRecipeJson: validRecipeJson,
      exposureBiasEv:
          _finiteDoubleOrNull(raw[StorageConstants.exposureBiasEvKey]),
      captureMode: _enumByNameOrNull(
        CaptureMode.values,
        raw[StorageConstants.captureModeKey],
      ),
      preferredSinglePhotoMode: decodedPreferredSingle != null &&
              decodedPreferredSingle.isSingleShotPhoto
          ? decodedPreferredSingle
          : null,
      lensFocalMm: rawFocal != null && rawFocal > 0.0 ? rawFocal : null,
      gridMode: _enumByNameOrNull(
        ViewfinderGridMode.values,
        raw[StorageConstants.gridModeKey],
      ),
      framingViewMode: _enumByNameOrNull(
        FramingViewMode.values,
        raw[StorageConstants.framingViewModeKey],
      ),
      pinchZoomMode: _parseNormalizedPinchZoomMode(
        raw[StorageConstants.pinchZoomModeKey],
      ),
      outputResolution: _enumByNameOrNull(
        OutputResolution.values,
        raw[StorageConstants.outputResolutionKey],
      ),
      maxResolutionCaptureEnabled:
          _boolOrNull(raw[StorageConstants.maxResolutionCaptureKey]),
      autoMacroEnabled: _boolOrNull(raw[StorageConstants.autoMacroEnabledKey]),
      qrScannerEnabled: _boolOrNull(raw[StorageConstants.qrScannerEnabledKey]),
      useBayerRawPipeline:
          _boolOrNull(raw[StorageConstants.useBayerRawPipelineKey]),
      tabletShutterPlacement: _enumByNameOrNull(
        TabletShutterPlacement.values,
        raw[StorageConstants.tabletShutterPlacementKey],
      ),
      afTrackingMode: _enumByNameOrNull(
        AfTrackingMode.values,
        raw[StorageConstants.afTrackingModeKey],
      ),
      gpsTaggingMode: _enumByNameOrNull(
        GpsTaggingMode.values,
        raw[StorageConstants.gpsTaggingModeKey],
      ),
      logRecordingEnabled:
          _boolOrNull(raw[StorageConstants.logRecordingEnabledKey]),
      showLevelIndicator:
          _boolOrNull(raw[StorageConstants.showLevelIndicatorKey]),
      showMiniHistogram:
          _boolOrNull(raw[StorageConstants.showMiniHistogramKey]),
      showLiveScopes: _boolOrNull(raw[StorageConstants.showLiveScopesKey]),
      showRangefinderHistogram:
          _boolOrNull(raw[StorageConstants.showRangefinderHistogramKey]),
      scopeDisplayMode: _enumByNameOrNull(
        ScopeDisplayMode.values,
        raw[StorageConstants.scopeDisplayModeKey],
      ),
      awbAlgorithm: _enumByNameOrNull(
        AwbAlgorithm.values,
        raw[StorageConstants.awbAlgorithmKey],
      ),
      monoContrastFilter: _enumByNameOrNull(
        MonoContrastGlassFilter.values,
        raw[StorageConstants.monoContrastFilterKey],
      ),
      selfTimer: _enumByNameOrNull(
        SelfTimerDuration.values,
        raw[StorageConstants.selfTimerKey],
      ),
      splitCompareEnabled:
          _boolOrNull(raw[StorageConstants.splitCompareEnabledKey]),
      splitCompareRatio:
          _finiteDoubleOrNull(raw[StorageConstants.splitCompareRatioKey]),
      flashMode: _enumByNameOrNull(
        FlashMode.values,
        raw[StorageConstants.flashModeKey],
      ),
      afAssistLightMode: _enumByNameOrNull(
        AfAssistLightMode.values,
        raw[StorageConstants.afAssistLightModeKey],
      ),
      photoFileFormat: _enumByNameOrNull(
        PhotoFileFormat.values,
        raw[StorageConstants.photoFileFormatKey],
      ),
      photoCompressionQuality:
          raw[StorageConstants.photoCompressionQualityKey] is int
              ? PhotoQualityTier.normalizeQuality(
                  raw[StorageConstants.photoCompressionQualityKey],
                )
              : null,
      saveRawDngToLibrary:
          _boolOrNull(raw[StorageConstants.saveRawDngToLibraryKey]),
      webAutoDownloadCaptures:
          _boolOrNull(raw[StorageConstants.webAutoDownloadCapturesKey]),
      shareMetadataPolicy: ShareMetadataPolicy.fromPersistedJson(
        rawPolicy: raw[StorageConstants.shareMetadataPolicyKey],
        legacyStripAllBool: raw[StorageConstants.legacyStripMetadataOnShareKey],
      ),
      proVideoFrameRate: ProVideoFrameRate.fromNameOrNull(
        raw[StorageConstants.proVideoFrameRateKey],
      ),
      proVideoShutterAngle: ProVideoShutterAngle.fromNameOrNull(
        raw[StorageConstants.proVideoShutterAngleKey],
      ),
      videoStabilizationMode: VideoStabilizationMode.fromNameOrNull(
        raw[StorageConstants.videoStabilizationModeKey],
      ),
      proAudioInputMode: ProAudioInputMode.fromNameOrNull(
        raw[StorageConstants.proAudioInputModeKey],
      ),
      customLutMixStrength:
          _finiteDoubleOrNull(raw[StorageConstants.customLutMixStrengthKey]),
      activeSavedCubeLutId: switch (
          raw[StorageConstants.activeSavedCubeLutIdKey]) {
        final String id when id.trim().isNotEmpty => id.trim(),
        _ => null,
      },
      hapticsEnabled: _boolOrNull(raw[StorageConstants.hapticsEnabledKey]),
      floatingHudPosition: decodedHudPos,
    );
  }
}
