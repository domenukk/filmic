import 'dart:typed_data';

import '../../rust/api.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../services/filmic_recipe_io_service.dart';
import 'camera_enums.dart';

/// Sealed class hierarchy representing shutter / darkroom processing status.
sealed class CameraCaptureStatus {
  const CameraCaptureStatus();
}

final class CaptureStatusIdle extends CameraCaptureStatus {
  const CaptureStatusIdle();
}

final class CaptureStatusInProgress extends CameraCaptureStatus {
  const CaptureStatusInProgress({required this.stageDescription});
  final String stageDescription;
}

final class CaptureStatusSucceeded extends CameraCaptureStatus {
  const CaptureStatusSucceeded({
    required this.summary,
    required this.processingTimeMs,
  });
  final String summary;
  final double processingTimeMs;
}

final class CaptureStatusFailed extends CameraCaptureStatus {
  const CaptureStatusFailed({required this.errorMessage});
  final String errorMessage;
}

/// Immutable record of a developed still frame or burst RAW capture in the darkroom roll.
class CapturedFrameRecord {
  const CapturedFrameRecord({
    required this.id,
    required this.timestampIso,
    required this.captureMode,
    required this.stockPreset,
    required this.recipeSnapshot,
    required this.developedResult,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.lensPreset,
    this.rawMetadata,
  });

  final String id;
  final String timestampIso;
  final CaptureMode captureMode;
  final FilmStockPreset stockPreset;
  final FilmRecipe recipeSnapshot;
  final DevelopedPhotoResult developedResult;
  final double shutterSpeedS;
  final double focusDistanceM;
  final FocalLensPreset lensPreset;
  final RawMetadataInfo? rawMetadata;

  int get jpegSizeBytes => developedResult.jpegBytes.length;
  int get dngSizeBytes => developedResult.dngBytes?.length ?? 0;
}

/// Complete immutable state of the Filmic Rangefinder & Darkroom Studio.
class FilmicStudioState {
  const FilmicStudioState({
    required this.engineInfo,
    required this.filmStockCatalog,
    required this.activeStockId,
    required this.activeRecipe,
    required this.toneCurveSamples,
    required this.liveFrame,
    required this.activeWorkspace,
    required this.activeFilmLabSection,
    required this.activeDial,
    required this.captureMode,
    required this.gridMode,
    required this.lensPreset,
    required this.scopeDisplayMode,
    required this.feedSourceMode,
    required this.scenePreset,
    required this.awbAlgorithm,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    this.isAutoFocus = true,
    required this.useBayerRawPipeline,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    required this.captureStatus,
    required this.capturedRoll,
    required this.selectedCaptureIndex,
    required this.simulationTimeSec,
    required this.webCameraActive,
    this.savedFilmicRecipes = const <SavedFilmicRecipeEntry>[],
    this.lastSavedFilmicPath,
    this.lastExportedBundle,
    this.customLutSummary,
    this.lastExportedDeepLink,
    this.inspectedDngMetadata,
  });

  final EngineStatusInfo engineInfo;
  final List<FilmStockPreset> filmStockCatalog;
  final FilmStockId activeStockId;
  final FilmRecipe activeRecipe;
  final ToneCurveSamples toneCurveSamples;
  final LiveViewfinderFrame liveFrame;

  final WorkspaceTab activeWorkspace;
  final FilmLabSection activeFilmLabSection;
  final ManualDialParameter activeDial;
  final CaptureMode captureMode;
  final ViewfinderGridMode gridMode;
  final FocalLensPreset lensPreset;
  final ScopeDisplayMode scopeDisplayMode;
  final CameraFeedSourceMode feedSourceMode;
  final SyntheticScenePreset scenePreset;
  final AwbAlgorithm awbAlgorithm;

  final double shutterSpeedS;
  final double focusDistanceM;
  final bool isAutoFocus;
  final bool useBayerRawPipeline;
  final bool splitCompareEnabled;
  final double splitCompareRatio;

  final CameraCaptureStatus captureStatus;
  final List<CapturedFrameRecord> capturedRoll;
  final int selectedCaptureIndex;
  final double simulationTimeSec;
  final bool webCameraActive;

  final List<SavedFilmicRecipeEntry> savedFilmicRecipes;
  final String? lastSavedFilmicPath;
  final ExportedPhotoBundle? lastExportedBundle;
  final CustomLutSummary? customLutSummary;
  final String? lastExportedDeepLink;
  final RawMetadataInfo? inspectedDngMetadata;

  FilmStockPreset get activeStockPreset {
    for (final preset in filmStockCatalog) {
      if (preset.id == activeStockId) {
        return preset;
      }
    }
    return filmStockCatalog.first;
  }

  CapturedFrameRecord? get selectedCapture {
    if (capturedRoll.isEmpty) {
      return null;
    }
    final clamped = selectedCaptureIndex.clamp(0, capturedRoll.length - 1);
    return capturedRoll[clamped];
  }

  Uint8List get activeGradedPreviewBmp =>
      selectedCapture?.developedResult.previewBmpBytes ??
      liveFrame.gradedBmpBytes;

  Uint8List get activeUngradedPreviewBmp =>
      selectedCapture?.developedResult.ungradedBmpBytes ??
      liveFrame.ungradedBmpBytes;

  FilmicStudioState copyWith({
    EngineStatusInfo? engineInfo,
    List<FilmStockPreset>? filmStockCatalog,
    FilmStockId? activeStockId,
    FilmRecipe? activeRecipe,
    ToneCurveSamples? toneCurveSamples,
    LiveViewfinderFrame? liveFrame,
    WorkspaceTab? activeWorkspace,
    FilmLabSection? activeFilmLabSection,
    ManualDialParameter? activeDial,
    CaptureMode? captureMode,
    ViewfinderGridMode? gridMode,
    FocalLensPreset? lensPreset,
    ScopeDisplayMode? scopeDisplayMode,
    CameraFeedSourceMode? feedSourceMode,
    SyntheticScenePreset? scenePreset,
    AwbAlgorithm? awbAlgorithm,
    double? shutterSpeedS,
    double? focusDistanceM,
    bool? isAutoFocus,
    bool? useBayerRawPipeline,
    bool? splitCompareEnabled,
    double? splitCompareRatio,
    CameraCaptureStatus? captureStatus,
    List<CapturedFrameRecord>? capturedRoll,
    int? selectedCaptureIndex,
    double? simulationTimeSec,
    bool? webCameraActive,
    List<SavedFilmicRecipeEntry>? savedFilmicRecipes,
    String? lastSavedFilmicPath,
    ExportedPhotoBundle? lastExportedBundle,
    CustomLutSummary? customLutSummary,
    bool clearCustomLutSummary = false,
    String? lastExportedDeepLink,
    RawMetadataInfo? inspectedDngMetadata,
  }) {
    return FilmicStudioState(
      engineInfo: engineInfo ?? this.engineInfo,
      filmStockCatalog: filmStockCatalog ?? this.filmStockCatalog,
      activeStockId: activeStockId ?? this.activeStockId,
      activeRecipe: activeRecipe ?? this.activeRecipe,
      toneCurveSamples: toneCurveSamples ?? this.toneCurveSamples,
      liveFrame: liveFrame ?? this.liveFrame,
      activeWorkspace: activeWorkspace ?? this.activeWorkspace,
      activeFilmLabSection: activeFilmLabSection ?? this.activeFilmLabSection,
      activeDial: activeDial ?? this.activeDial,
      captureMode: captureMode ?? this.captureMode,
      gridMode: gridMode ?? this.gridMode,
      lensPreset: lensPreset ?? this.lensPreset,
      scopeDisplayMode: scopeDisplayMode ?? this.scopeDisplayMode,
      feedSourceMode: feedSourceMode ?? this.feedSourceMode,
      scenePreset: scenePreset ?? this.scenePreset,
      awbAlgorithm: awbAlgorithm ?? this.awbAlgorithm,
      shutterSpeedS: shutterSpeedS ?? this.shutterSpeedS,
      focusDistanceM: focusDistanceM ?? this.focusDistanceM,
      isAutoFocus: isAutoFocus ?? this.isAutoFocus,
      useBayerRawPipeline: useBayerRawPipeline ?? this.useBayerRawPipeline,
      splitCompareEnabled: splitCompareEnabled ?? this.splitCompareEnabled,
      splitCompareRatio: splitCompareRatio ?? this.splitCompareRatio,
      captureStatus: captureStatus ?? this.captureStatus,
      capturedRoll: capturedRoll ?? this.capturedRoll,
      selectedCaptureIndex: selectedCaptureIndex ?? this.selectedCaptureIndex,
      simulationTimeSec: simulationTimeSec ?? this.simulationTimeSec,
      webCameraActive: webCameraActive ?? this.webCameraActive,
      savedFilmicRecipes: savedFilmicRecipes ?? this.savedFilmicRecipes,
      lastSavedFilmicPath: lastSavedFilmicPath ?? this.lastSavedFilmicPath,
      lastExportedBundle: lastExportedBundle ?? this.lastExportedBundle,
      customLutSummary: clearCustomLutSummary
          ? null
          : (customLutSummary ?? this.customLutSummary),
      lastExportedDeepLink: lastExportedDeepLink ?? this.lastExportedDeepLink,
      inspectedDngMetadata: inspectedDngMetadata ?? this.inspectedDngMetadata,
    );
  }
}

/// Uncompressed or raw still capture bundle delivered from native camera hardware.
class NativePhotoCapture {
  const NativePhotoCapture({
    required this.bytes,
    required this.width,
    required this.height,
    required this.isRaw,
  });

  final Uint8List bytes;
  final int width;
  final int height;
  final bool isRaw;
}
