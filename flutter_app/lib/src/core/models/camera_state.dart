import 'dart:typed_data';

import '../../rust/api.dart' hide GravitySource, GravityVector, TiffOrientation;
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../services/cross_platform_camera_service.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../constants/layout_constants.dart';
import '../constants/string_constants.dart';
import 'camera_enums.dart';
import 'damaged_roll_entry.dart';
import 'developed_frame_summary.dart';
import 'film_roll_session.dart';
import 'focus_exposure_hud_state.dart';
import 'live_camera_status.dart';
import 'roll_restore_status.dart';

export 'damaged_roll_entry.dart';
export 'developed_frame_summary.dart';
export 'film_roll_session.dart';
export 'focus_exposure_hud_state.dart';
export 'live_camera_status.dart';
export 'roll_restore_status.dart';
export 'video_roll_and_recording_state.dart';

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

/// Immutable record of a developed still frame or burst RAW capture in the
/// darkroom roll. Holds only the in-memory [DevelopedFrameSummary]; the
/// negative, developed JPEG, and ungraded preview live in roll storage.
class CapturedFrameRecord {
  const CapturedFrameRecord({
    required this.id,
    required this.timestampIso,
    required this.captureMode,
    required this.stockPreset,
    required this.recipeSnapshot,
    required this.developed,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.lensPreset,
    this.capturedAt,
    this.rawMetadata,
    this.captureTier,
    this.fallbackReason,
    this.captureOrientation = CaptureOrientation.deg0,
    this.showFullNegative = false,
    this.rollNumber,
    this.rollFrameNumber,
    this.rollCharacterBypassed = false,
    this.baseRecipeSnapshot,
  });

  final String id;
  final String timestampIso;
  final CaptureMode captureMode;
  final FilmStockPreset stockPreset;
  final FilmRecipe recipeSnapshot;
  final DevelopedFrameSummary developed;
  final double shutterSpeedS;
  final double focusDistanceM;
  final FocalLensPreset lensPreset;

  /// Capture timestamp used for sorting in [FilmicStudioState.unifiedRollItems].
  final DateTime? capturedAt;

  /// Metadata of this frame's own DNG negative; `null` for frames without one.
  final RawMetadataInfo? rawMetadata;
  final HardwareCameraCaptureTier? captureTier;
  final String? fallbackReason;

  /// Snapshotted device orientation at shutter release (S4).
  final CaptureOrientation captureOrientation;

  /// Whether the Darkroom displays/re-develops the uncropped full sensor negative (S3).
  final bool showFullNegative;

  /// S10 film roll number this frame was exposed on, if any.
  final int? rollNumber;

  /// 1-based exposure index within the film roll (`1..=24` or `1..=36`).
  final int? rollFrameNumber;

  /// Whether S10 roll character (expiry/batch/push-pull/leader) is bypassed for "fresh" development.
  final bool rollCharacterBypassed;

  /// Clean base recipe before S10 roll character was applied.
  final FilmRecipe? baseRecipeSnapshot;

  /// Edge-print DX frame number label (`▷ 1A`, `▷ 2A`, ...).
  String get dxFrameLabel => '▷ ${rollFrameNumber ?? 1}A';

  /// Base recipe used when re-developing "fresh" without roll character.
  FilmRecipe get effectiveBaseRecipe => baseRecipeSnapshot ?? recipeSnapshot;

  DevelopedFrameSummary get summary => developed;
  int get jpegSizeBytes => developed.developedSizeBytes;
  int get dngSizeBytes => developed.negativeSizeBytes ?? 0;

  CapturedFrameRecord copyWith({
    String? id,
    String? timestampIso,
    CaptureMode? captureMode,
    FilmStockPreset? stockPreset,
    FilmRecipe? recipeSnapshot,
    DevelopedFrameSummary? developed,
    double? shutterSpeedS,
    double? focusDistanceM,
    FocalLensPreset? lensPreset,
    DateTime? capturedAt,
    RawMetadataInfo? rawMetadata,
    HardwareCameraCaptureTier? captureTier,
    String? fallbackReason,
    CaptureOrientation? captureOrientation,
    bool? showFullNegative,
    int? rollNumber,
    int? rollFrameNumber,
    bool? rollCharacterBypassed,
    FilmRecipe? baseRecipeSnapshot,
  }) {
    return CapturedFrameRecord(
      id: id ?? this.id,
      timestampIso: timestampIso ?? this.timestampIso,
      captureMode: captureMode ?? this.captureMode,
      stockPreset: stockPreset ?? this.stockPreset,
      recipeSnapshot: recipeSnapshot ?? this.recipeSnapshot,
      developed: developed ?? this.developed,
      shutterSpeedS: shutterSpeedS ?? this.shutterSpeedS,
      focusDistanceM: focusDistanceM ?? this.focusDistanceM,
      lensPreset: lensPreset ?? this.lensPreset,
      capturedAt: capturedAt ?? this.capturedAt,
      rawMetadata: rawMetadata ?? this.rawMetadata,
      captureTier: captureTier ?? this.captureTier,
      fallbackReason: fallbackReason ?? this.fallbackReason,
      captureOrientation: captureOrientation ?? this.captureOrientation,
      showFullNegative: showFullNegative ?? this.showFullNegative,
      rollNumber: rollNumber ?? this.rollNumber,
      rollFrameNumber: rollFrameNumber ?? this.rollFrameNumber,
      rollCharacterBypassed:
          rollCharacterBypassed ?? this.rollCharacterBypassed,
      baseRecipeSnapshot: baseRecipeSnapshot ?? this.baseRecipeSnapshot,
    );
  }
}

/// Complete immutable state of the Filmic Rangefinder & Darkroom Studio.
class FilmicStudioState {
  const FilmicStudioState({
    required this.engineInfo,
    required this.filmStockCatalog,
    required this.activeStockId,
    required this.activeRecipe,
    required this.toneCurveSamples,
    required this.activeWorkspace,
    required this.activeFilmLabSection,
    required this.activeDial,
    this.captureMode = CaptureMode.photo,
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
    required this.liveCameraStatus,
    this.liveFrame,
    this.hardwareCapabilities = const HardwareCameraCapabilities.noHardware(),
    this.outputResolution = OutputResolution.native,
    this.framingViewMode = FramingViewMode.cropView,
    this.captureOrientation = CaptureOrientation.deg0,
    this.horizonRollDegrees = 0.0,
    this.monoContrastFilter = MonoContrastGlassFilter.none,
    this.filmRollSession = const FilmRollSession.unloaded(),
    this.availablePhysicalCameras = defaultPhysicalCameras,
    this.focusExposureHud = const FocusExposureHudState(),
    this.gyroMotionMagnitude = 0.0,
    this.recordingState = const RecordingIdle(),
    this.capturedVideoClips = const <VideoRollItem>[],
    this.selectedVideoClipId,
    this.logRecordingEnabled = false,
    this.logFlatViewEnabled = false,
    this.canEnableLogRecording = false,
    this.logSourceLabel = 'ACEScct',
    this.savedFilmicRecipes = const <SavedFilmicRecipeEntry>[],
    this.damagedRollEntries = const <DamagedRollEntry>[],
    this.rollRestore = const RollRestoring(),
    this.lastSavedFilmicPath,
    this.lastExportedBundle,
    this.customLutSummary,
    this.lastExportedDeepLink,
    this.inspectedDngMetadata,
  });

  /// Default single 24mm-equivalent physical camera used when hardware does not
  /// enumerate multiple physical modules.
  static const List<PhysicalCamera> defaultPhysicalCameras = <PhysicalCamera>[
    PhysicalCamera(
      cameraId: StringConstants.defaultMainCameraId,
      focalLengthMm: LayoutConstants.defaultMainCameraFocalMm,
      sensorWidthMm: LayoutConstants.defaultMainCameraSensorWidthMm,
      sensorHeightMm: LayoutConstants.defaultMainCameraSensorHeightMm,
      pixelWidth: LayoutConstants.defaultMainCameraPixelWidth,
      pixelHeight: LayoutConstants.defaultMainCameraPixelHeight,
    ),
  ];

  final EngineStatusInfo engineInfo;
  final List<FilmStockPreset> filmStockCatalog;
  final FilmStockId activeStockId;
  final FilmRecipe activeRecipe;
  final ToneCurveSamples toneCurveSamples;

  /// Latest graded viewfinder frame; `null` until the camera (or the
  /// Calibration Bench) has produced one.
  final LiveViewfinderFrame? liveFrame;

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

  /// Roll entries found in storage that could not be restored; shown in the
  /// Darkroom so nothing on disk is silently hidden.
  final List<DamagedRollEntry> damagedRollEntries;

  /// Whether the persistent roll has finished loading at startup.
  final RollRestoreStatus rollRestore;
  final int selectedCaptureIndex;
  final double simulationTimeSec;
  final LiveCameraStatus liveCameraStatus;
  final HardwareCameraCapabilities hardwareCapabilities;

  /// Alias for [hardwareCapabilities] (`S5`).
  HardwareCameraCapabilities get activeHardwareCapabilities =>
      hardwareCapabilities;

  /// Chosen JPEG output resolution cap (S2).
  final OutputResolution outputResolution;

  /// Viewfinder framing preview mode: cropped vs brightline frame lines (S3).
  final FramingViewMode framingViewMode;

  /// Resolved device orientation from gravity with hysteresis (S4).
  final CaptureOrientation captureOrientation;

  /// Continuous electronic horizon roll angle in degrees (`[-45, 45]`) (S4).
  final double horizonRollDegrees;

  /// Active B&W optical glass contrast filter chip for monochrome stocks (S9).
  final MonoContrastGlassFilter monoContrastFilter;

  /// Active S10 film roll session state (unloaded, active, readyToRewind, rewound, developed).
  final FilmRollSession filmRollSession;

  /// Physical camera modules available for optical/digital lens routing (S3).
  final List<PhysicalCamera> availablePhysicalCameras;

  /// Focus reticle, EV bias, AE/AF lock, focus loupe, DoF zone, shake hint, and routed camera state (`S3`/`S5`).
  final FocusExposureHudState focusExposureHud;

  /// Instantaneous angular motion magnitude in rad/s from gyro/inertial telemetry (`S5`).
  final double gyroMotionMagnitude;

  /// Active video recording lifecycle state (`S7` & `S7b`).
  final RecordingState recordingState;

  /// Recorded SDR and 10-bit Log video clips in the Darkroom roll (`S7` & `S7b`).
  final List<VideoRollItem> capturedVideoClips;

  /// Currently selected video clip ID in the Darkroom, if any (`S7`).
  final String? selectedVideoClipId;

  /// Whether 10-bit Log video recording is active (`S7b`).
  final bool logRecordingEnabled;

  /// Whether the one-tap flat monitoring view is active while monitoring a Log signal (`S7b`).
  final bool logFlatViewEnabled;

  /// True ONLY when the active camera supports real linear/10-bit Log (`HardwareLogSource != none && supports10BitHdrEncode`) (`S7b`).
  final bool canEnableLogRecording;

  /// Active hardware/pipeline Log curve label (`ACEScct`, `AppleLog`, `HLG10`, `FilmicLog2`) (`S7b`).
  final String logSourceLabel;

  final List<SavedFilmicRecipeEntry> savedFilmicRecipes;
  final String? lastSavedFilmicPath;
  final ExportedPhotoBundle? lastExportedBundle;
  final CustomLutSummary? customLutSummary;
  final String? lastExportedDeepLink;
  final RawMetadataInfo? inspectedDngMetadata;

  /// Alias for [lensPreset].
  FocalLensPreset get focalLens => lensPreset;

  /// Routes [preset] through Rust `route_lens` against [availablePhysicalCameras].
  /// Returns `null` when no physical camera can reach [preset] without upscaling.
  LensRoute? routeForPreset(FocalLensPreset preset) => routeLens(
        targetFocalMm: preset.focalLengthMm.toDouble(),
        cameras: availablePhysicalCameras,
      );

  /// Route for the currently active [lensPreset].
  LensRoute? get activeLensRoute => routeForPreset(lensPreset);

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

  /// Currently selected [VideoRollItem] in the Darkroom (`S7` & `S7b`).
  VideoRollItem? get selectedVideoClip {
    if (capturedVideoClips.isEmpty) {
      return null;
    }
    if (selectedVideoClipId != null) {
      for (final clip in capturedVideoClips) {
        if (clip.id == selectedVideoClipId) {
          return clip;
        }
      }
    }
    return capturedVideoClips.first;
  }

  /// Unified Darkroom roll combining [PhotoRollItem]s and [VideoRollItem]s sorted by `capturedAt` descending (`S7`).
  List<RollItem> get unifiedRollItems {
    final items = <RollItem>[];
    final epoch = DateTime.fromMillisecondsSinceEpoch(1700000000000, isUtc: true);
    for (var i = 0; i < capturedRoll.length; i++) {
      final photo = capturedRoll[i];
      items.add(
        PhotoRollItem(
          photo: photo,
          capturedAt: photo.capturedAt ??
              epoch.add(Duration(seconds: capturedRoll.length - i)),
        ),
      );
    }
    for (final clip in capturedVideoClips) {
      items.add(clip);
    }
    items.sort((a, b) => b.capturedAt.compareTo(a.capturedAt));
    return items;
  }

  /// Whether the shutter may fire: disabled when the loaded film roll has no
  /// remaining exposures and awaits rewind/development; otherwise the
  /// Calibration Bench always renders and the live camera fires once streaming.
  bool get canReleaseShutter {
    if (filmRollSession.phase == FilmRollPhase.readyToRewind ||
        filmRollSession.phase == FilmRollPhase.rewinding ||
        filmRollSession.phase == FilmRollPhase.rewoundUndeveloped) {
      return false;
    }
    return switch (feedSourceMode) {
      CameraFeedSourceMode.calibrationBench => true,
      CameraFeedSourceMode.webOrDeviceCamera =>
        liveCameraStatus is LiveCameraStreaming,
    };
  }

  /// Plate a live surface shows while [liveFrame] is `null`.
  ViewfinderPlateKind get missingFramePlate => switch (liveCameraStatus) {
        LiveCameraConnecting() => ViewfinderPlateKind.connecting,
        LiveCameraUnavailable() => ViewfinderPlateKind.noCamera,
        LiveCameraStreaming() ||
        LiveCameraIdle() =>
          ViewfinderPlateKind.waitingForFrame,
      };

  FilmicStudioState copyWith({
    EngineStatusInfo? engineInfo,
    List<FilmStockPreset>? filmStockCatalog,
    FilmStockId? activeStockId,
    FilmRecipe? activeRecipe,
    ToneCurveSamples? toneCurveSamples,
    LiveViewfinderFrame? liveFrame,
    bool clearLiveFrame = false,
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
    List<DamagedRollEntry>? damagedRollEntries,
    RollRestoreStatus? rollRestore,
    int? selectedCaptureIndex,
    double? simulationTimeSec,
    LiveCameraStatus? liveCameraStatus,
    HardwareCameraCapabilities? hardwareCapabilities,
    OutputResolution? outputResolution,
    FramingViewMode? framingViewMode,
    CaptureOrientation? captureOrientation,
    double? horizonRollDegrees,
    MonoContrastGlassFilter? monoContrastFilter,
    FilmRollSession? filmRollSession,
    List<PhysicalCamera>? availablePhysicalCameras,
    FocusExposureHudState? focusExposureHud,
    double? gyroMotionMagnitude,
    RecordingState? recordingState,
    List<VideoRollItem>? capturedVideoClips,
    String? selectedVideoClipId,
    bool clearSelectedVideoClipId = false,
    bool? logRecordingEnabled,
    bool? logFlatViewEnabled,
    bool? canEnableLogRecording,
    String? logSourceLabel,
    List<SavedFilmicRecipeEntry>? savedFilmicRecipes,
    String? lastSavedFilmicPath,
    ExportedPhotoBundle? lastExportedBundle,
    CustomLutSummary? customLutSummary,
    bool clearCustomLutSummary = false,
    String? lastExportedDeepLink,
    RawMetadataInfo? inspectedDngMetadata,
    bool clearInspectedDngMetadata = false,
  }) {
    return FilmicStudioState(
      engineInfo: engineInfo ?? this.engineInfo,
      filmStockCatalog: filmStockCatalog ?? this.filmStockCatalog,
      activeStockId: activeStockId ?? this.activeStockId,
      activeRecipe: activeRecipe ?? this.activeRecipe,
      toneCurveSamples: toneCurveSamples ?? this.toneCurveSamples,
      liveFrame: clearLiveFrame ? null : (liveFrame ?? this.liveFrame),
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
      damagedRollEntries: damagedRollEntries ?? this.damagedRollEntries,
      rollRestore: rollRestore ?? this.rollRestore,
      selectedCaptureIndex: selectedCaptureIndex ?? this.selectedCaptureIndex,
      simulationTimeSec: simulationTimeSec ?? this.simulationTimeSec,
      liveCameraStatus: liveCameraStatus ?? this.liveCameraStatus,
      hardwareCapabilities: hardwareCapabilities ?? this.hardwareCapabilities,
      outputResolution: outputResolution ?? this.outputResolution,
      framingViewMode: framingViewMode ?? this.framingViewMode,
      captureOrientation: captureOrientation ?? this.captureOrientation,
      horizonRollDegrees: horizonRollDegrees ?? this.horizonRollDegrees,
      monoContrastFilter: monoContrastFilter ?? this.monoContrastFilter,
      filmRollSession: filmRollSession ?? this.filmRollSession,
      availablePhysicalCameras:
          availablePhysicalCameras ?? this.availablePhysicalCameras,
      focusExposureHud: focusExposureHud ?? this.focusExposureHud,
      gyroMotionMagnitude: gyroMotionMagnitude ?? this.gyroMotionMagnitude,
      recordingState: recordingState ?? this.recordingState,
      capturedVideoClips: capturedVideoClips ?? this.capturedVideoClips,
      selectedVideoClipId: clearSelectedVideoClipId
          ? null
          : (selectedVideoClipId ?? this.selectedVideoClipId),
      logRecordingEnabled: logRecordingEnabled ?? this.logRecordingEnabled,
      logFlatViewEnabled: logFlatViewEnabled ?? this.logFlatViewEnabled,
      canEnableLogRecording:
          canEnableLogRecording ?? this.canEnableLogRecording,
      logSourceLabel: logSourceLabel ?? this.logSourceLabel,
      savedFilmicRecipes: savedFilmicRecipes ?? this.savedFilmicRecipes,
      lastSavedFilmicPath: lastSavedFilmicPath ?? this.lastSavedFilmicPath,
      lastExportedBundle: lastExportedBundle ?? this.lastExportedBundle,
      customLutSummary: clearCustomLutSummary
          ? null
          : (customLutSummary ?? this.customLutSummary),
      lastExportedDeepLink: lastExportedDeepLink ?? this.lastExportedDeepLink,
      inspectedDngMetadata: clearInspectedDngMetadata
          ? null
          : (inspectedDngMetadata ?? this.inspectedDngMetadata),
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
