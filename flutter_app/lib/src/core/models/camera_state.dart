import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show immutable, kIsWeb;

import '../../rust/api.dart' hide TiffOrientation;
import '../../rust/api/ssot_camera.dart' as rust_ssot_camera;
import '../../rust/capture/qr.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../services/cross_platform_camera_service.dart';
import '../../services/filmic_bridge_service.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../constants/app_constants.dart';
import '../constants/layout_constants.dart';
import '../constants/storage_constants.dart';
import '../constants/string_constants.dart';
import 'camera_enums.dart';
import 'captured_frame_record.dart';
import 'damaged_roll_entry.dart';
import 'developed_frame_summary.dart';
import 'edit_history_state.dart';
import 'film_roll_session.dart';
import 'focus_exposure_hud_state.dart';
import 'live_camera_status.dart';
import 'multi_exposure_state.dart';
import 'native_photo_capture.dart';
import 'pro_studio_controls.dart';
import 'recipe_extensions.dart';
import 'roll_restore_status.dart';

export '../../rust/capture/qr.dart';
export '../../rust/capture/qr/card.dart';
export '../../rust/capture/qr/thumbnails.dart';
export '../../services/cross_platform_camera_service.dart'
    show CameraThermalPressure, ThermalPressureFactor, ThermalPressureLevel;
export '../utils/capture_orientation_geometry.dart';
export '../utils/fmc_byte_format.dart';
export '../utils/fmc_exposure_format.dart';
export 'captured_frame_record.dart';
export 'damaged_roll_entry.dart';
export 'developed_frame_summary.dart';
export 'edit_history_state.dart';
export 'exposure_and_frame_settings.dart';
export 'film_roll_session.dart';
export 'focus_exposure_hud_state.dart';
export 'live_camera_status.dart';
export 'multi_exposure_state.dart';
export 'native_photo_capture.dart';
export 'persisted_studio_settings.dart';
export 'pro_studio_controls.dart';
export 'roll_restore_status.dart';
export 'roll_stack_projection.dart';
export 'video_roll_and_recording_state.dart';

part 'camera_state_capabilities_and_handoff.dart';
part 'camera_state_copy_with.dart';
part 'camera_state_lens_routing.dart';
part 'camera_state_projections.dart';
part 'camera_state_workspace_selectors.dart';

/// Reversible Darkroom action kind surfaced by [QuickUndoBannerState].
enum QuickUndoActionKind {
  trashPhoto,
  trashVideo,
  restorePhoto,
  restoreVideo,
  photoLookOrFrameEdit,
  pruneRaw,
  pruneAllRaws,
}

/// Transient floating Darkroom banner state for 1-tap Quick Undo.
class QuickUndoBannerState {
  const QuickUndoBannerState({
    required this.id,
    required this.label,
    required this.actionKind,
  });

  final int id;
  final String label;
  final QuickUndoActionKind actionKind;
}

/// Byte-accurate private storage breakdown across the persistent roll and caches.
final class RollStorageBreakdown {
  const RollStorageBreakdown({
    this.rawNegativesBytes = 0,
    this.developedPhotosBytes = 0,
    this.videoClipsBytes = 0,
    this.tempAndCacheBytes = 0,
  });

  final int rawNegativesBytes;
  final int developedPhotosBytes;
  final int videoClipsBytes;
  final int tempAndCacheBytes;

  int get totalBytes =>
      rawNegativesBytes +
      developedPhotosBytes +
      videoClipsBytes +
      tempAndCacheBytes;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is RollStorageBreakdown &&
          rawNegativesBytes == other.rawNegativesBytes &&
          developedPhotosBytes == other.developedPhotosBytes &&
          videoClipsBytes == other.videoClipsBytes &&
          tempAndCacheBytes == other.tempAndCacheBytes;

  @override
  int get hashCode => Object.hash(
        rawNegativesBytes,
        developedPhotosBytes,
        videoClipsBytes,
        tempAndCacheBytes,
      );
}

/// Complete immutable state of the Filmic Rangefinder & Darkroom Studio.
class FilmicStudioState {
  const FilmicStudioState({
    required this.engineInfo,
    required this.filmStockCatalog,
    required this.activeStockId,
    required this.activeRecipe,
    this.activeEditDocument,
    this.savedFilterStacks = const <SavedFilterStackEntry>[],
    this.modifiersBypassed = false,
    this.lastAutoSolveResult,
    required this.toneCurveSamples,
    required this.activeWorkspace,
    required this.activeFilmLabSection,
    required this.activeDial,
    this.captureMode = CaptureMode.photo,
    this.preferredSinglePhotoMode = CaptureMode.photo,
    this.activePushPullStop = FilmPushPullStop.boxSpeed,
    required this.gridMode,
    this.lensFocalMm,
    required this.scopeDisplayMode,
    required this.feedSourceMode,
    required this.scenePreset,
    required this.awbAlgorithm,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    this.isAutoFocus = true,
    this.isAutoExposure = true,
    this.exposureControlMode = ExposureControlMode.auto,
    this.hasManualEvOverride = false,
    this.hasManualWbOverride = false,
    this.selfTimer = SelfTimerDuration.off,
    required this.useBayerRawPipeline,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    this.splitCompareBaseline = SplitCompareBaseline.ungradedSource,
    required this.captureStatus,
    this.lastCaptureFailureMessage,
    required this.capturedRoll,
    this.trashedRoll = const <CapturedFrameRecord>[],
    required this.selectedCaptureIndex,
    required this.simulationTimeSec,
    required this.liveCameraStatus,
    this.liveFrame,
    this.liveFrameCropFactor = LayoutConstants.unscaledCropFactor,
    this.liveFrameCameraId,
    this.livePreviewSurface = LivePreviewSurface.bitmapFrames,
    this.previewTextureId,
    this.previewTextureWidth,
    this.previewTextureHeight,
    this.previewRenderMode = PreviewRenderMode.flutterTexture,
    this.hardwareCapabilities = const HardwareCameraCapabilities.noHardware(),
    this.outputResolution = OutputResolution.native,
    this.maxResolutionCaptureEnabled = false,
    this.autoMacroEnabled = true,
    this.qrScannerEnabled = true,
    this.detectedViewfinderQr,
    this.framingViewMode = FramingViewMode.cropView,
    this.pinchZoomMode = PinchZoomMode.continuous,
    this.tabletShutterPlacement = TabletShutterPlacement.rightSide,
    this.floatingHudPosition,
    this.isLandscape = false,
    this.captureOrientation = CaptureOrientation.deg0,
    this.displayRotationDegrees = 0,
    this.horizonRollDegrees = 0.0,
    this.horizonLevel = HorizonLevelState.initial,
    this.isHorizonLevelSettled = false,
    this.showLevelIndicator = true,
    this.showMiniHistogram = false,
    this.showLiveScopes = false,
    this.showManualDials = false,
    this.showRangefinderHistogram = false,
    this.monoContrastFilter = MonoContrastGlassFilter.none,
    this.filmRollSession = const FilmRollSession.unloaded(),
    this.availablePhysicalCameras = defaultPhysicalCameras,
    this.cameraApertureFNumbers = defaultCameraApertureFNumbers,
    this.liveApertureFNumber,
    this.focusExposureHud = const FocusExposureHudState(),
    this.gyroMotionMagnitude = 0.0,
    this.recordingState = const RecordingIdle(),
    this.capturedVideoClips = const <VideoRollItem>[],
    this.trashedVideoClips = const <VideoRollItem>[],
    this.selectedVideoClipId,
    this.selectedRollItemId,
    this.activeRenderIdByStackId = const <String, String>{},
    this.quickUndoBanner,
    this.quickUndoStackLabel,
    this.logRecordingEnabled = false,
    this.logFlatViewEnabled = false,
    this.canEnableLogRecording = true,
    this.logSourceLabel = 'ACEScct',
    this.savedFilmicRecipes = const <SavedFilmicRecipeEntry>[],
    this.damagedRollEntries = const <DamagedRollEntry>[],
    this.rollRestore = const RollRestoring(),
    this.lastSavedFilmicPath,
    this.lastExportedBundle,
    this.customLutSummary,
    this.lastExportedDeepLink,
    this.inspectedDngMetadata,
    this.multiExposureSession = const MultiExposureSession(),
    this.gpsTaggingMode = GpsTaggingMode.off,
    this.lastGpsCoordinates,
    this.gpsFixStatus = GpsFixStatus.off,
    this.shutterReleaseSeq = 0,
    this.inFlightCaptureFrameId,
    this.inFlightCapturedAt,
    this.inFlightPreviewFrame,
    this.filmLabGradesSelectedPhoto = false,
    this.holdingOriginalCompare = false,
    this.editHistory = const EditHistoryState(),
    this.autoExposureGuardrails = const AutoExposureGuardrails(),
    this.isAutoExposureBounded = false,
    this.isAutoExposureShutterBounded = false,
    this.isAutoExposureIsoBounded = false,
    this.displayedAutoIso,
    this.autoExposureShortfallEv = 0.0,
    this.displayedAutoShutterSpeedS,
    this.aeExposureTargetOffsetEv,
    this.isHardwareAdjustingExposure = false,
    this.photoFrameConfig = const PhotoFrameConfig(),
    this.framedPreviewRevision = 0,
    this.flashMode = FlashMode.off,
    this.afAssistLightMode = AfAssistLightMode.off,
    this.photoFileFormat = PhotoFileFormat.jpeg,
    this.photoCompressionQuality =
        StorageConstants.defaultPhotoCompressionQuality,
    this.saveRawDngToLibrary = true,
    this.webAutoDownloadCaptures = false,
    this.showRewindRollPromptBanner = false,
    this.storageBreakdown = const RollStorageBreakdown(),
    this.proStudioPrefs = const ProStudioPreferences(),
    this.copiedDarkroomLook,
    this.savedCubeLuts = const <SavedCubeLutEntry>[],
    this.activeSavedCubeLutId,
    this.liveAudioTelemetry = LiveAudioLevelTelemetry.silent,
    this.rangefinderPatch = const RangefinderPatchState(
      offsetNorm: 0.0,
      currentSharpness: 0.0,
      peakSharpness: 0.0001,
      aligned: true,
    ),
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

  /// Default Calibration Bench aperture map (`ƒ/1.8` on main simulated camera `0`) (`B10`).
  static const Map<String, double> defaultCameraApertureFNumbers =
      <String, double>{
    StringConstants.defaultMainCameraId:
        AppConstants.defaultBenchApertureFNumber,
  };

  final EngineStatusInfo engineInfo;
  final List<FilmStockPreset> filmStockCatalog;
  final FilmStockId activeStockId;
  final FilmRecipe activeRecipe;

  /// Parsed strongly-typed 3-layer edit document backing [activeRecipe].
  final FrbPhotoEditDocument? activeEditDocument;

  /// Saved reusable standalone Layer-3 Filter Stacks (`filmic-filter-stack-v1`).
  final List<SavedFilterStackEntry> savedFilterStacks;

  /// Momentary viewfinder bypass toggle for all Layer-3 modifiers.
  final bool modifiersBypassed;

  /// Latest one-shot editable Layer-1 Auto-Assist result summary.
  final AutoSolveResult? lastAutoSolveResult;

  /// Active Layer-3 modifiers (empty when using an unmodified stock baseline).
  List<FrbRecipeModifier> get activeModifiers =>
      activeEditDocument?.modifiers ?? const <FrbRecipeModifier>[];

  /// Enabled Layer-3 modifiers currently contributing to the image.
  List<FrbRecipeModifier> get enabledModifiers => modifiersBypassed
      ? const <FrbRecipeModifier>[]
      : activeModifiers.where((m) => m.enabled).toList(growable: false);

  final ToneCurveSamples toneCurveSamples;

  /// Latest graded viewfinder frame; `null` until the camera (or the
  /// Calibration Bench) has produced one.
  final LiveViewfinderFrame? liveFrame;

  /// Hardware/native center-crop factor already baked into [liveFrame] (`1.0` when uncropped).
  final double liveFrameCropFactor;

  /// Physical camera module ID that produced [liveFrame], when reported by the native HAL.
  final String? liveFrameCameraId;

  /// Whether [liveFrame] is displayed as images or a GPU canvas renders live.
  final LivePreviewSurface livePreviewSurface;

  /// Active platform texture ID registered by `startLiveStream`, if any.
  final int? previewTextureId;

  /// Authoritative native Vulkan/Metal preview texture width (upright pixels)
  /// published whenever the zero-copy `FlutterTexture` is created or resized.
  final int? previewTextureWidth;

  /// Authoritative native Vulkan/Metal preview texture height (upright pixels)
  /// published whenever the zero-copy `FlutterTexture` is created or resized.
  final int? previewTextureHeight;

  /// Negotiated preview surface rendering mode from `startLiveStream`.
  final PreviewRenderMode previewRenderMode;

  final WorkspaceTab activeWorkspace;
  final FilmLabSection activeFilmLabSection;
  final ManualDialParameter activeDial;
  final CaptureMode captureMode;

  /// Photographer's preferred single-shot photo format (`JPEG + DNG` or
  /// `JPEG Only`), restored in a single tap when exiting `Video`, `Double Exp`,
  /// `HDR Bracket`, or `Low-Light Stack`.
  final CaptureMode preferredSinglePhotoMode;

  /// Active push/pull development stop in the Film Lab (`Normal` by default).
  final FilmPushPullStop activePushPullStop;
  final ViewfinderGridMode gridMode;

  /// 35 mm-equivalent focal of the lens-selector stop the user chose (the stop nearest it in
  /// [focalStops] frames the viewfinder), or `null` before a choice: then [defaultFocalStop].
  final double? lensFocalMm;
  final ScopeDisplayMode scopeDisplayMode;
  final CameraFeedSourceMode feedSourceMode;
  final SyntheticScenePreset scenePreset;
  final AwbAlgorithm awbAlgorithm;

  final double shutterSpeedS;
  final double focusDistanceM;
  final bool isAutoFocus;
  final bool isAutoExposure;

  /// Active exposure control priority (`Auto` / `AE`, `ShutterPriority` / `Tv`,
  /// `IsoPriority` / `ISO`, or `Manual` / `M`).
  final ExposureControlMode exposureControlMode;

  /// True when the photographer manually adjusted EV compensation away from the
  /// active Film Sim's `defaultExposureEv`, so switching Film Stocks preserves
  /// the manual EV override until reset back to the Film Sim default.
  final bool hasManualEvOverride;

  /// True when the photographer manually adjusted WB (`AWB ±K` / `±Tint` or
  /// `Fixed K`) away from the active Film Sim's baseline WB offsets.
  final bool hasManualWbOverride;
  final SelfTimerDuration selfTimer;
  final FlashMode flashMode;
  final AfAssistLightMode afAssistLightMode;
  final bool useBayerRawPipeline;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final SplitCompareBaseline splitCompareBaseline;

  final CameraCaptureStatus captureStatus;

  /// Most recent capture failure reason retained after the transient HUD banner
  /// auto-dismisses, so photographers can inspect why a shot failed in Settings.
  final String? lastCaptureFailureMessage;
  final List<CapturedFrameRecord> capturedRoll;

  /// Soft-deleted still frames held in the Darkroom Trash Bin.
  final List<CapturedFrameRecord> trashedRoll;

  /// Roll entries found in storage that could not be restored; shown in the
  /// Darkroom so nothing on disk is silently hidden.
  final List<DamagedRollEntry> damagedRollEntries;

  /// Whether the persistent roll has finished loading at startup.
  final RollRestoreStatus rollRestore;

  /// True while startup roll restoration is still in progress (`RollRestoring`).
  bool get isRollRestoring => rollRestore is RollRestoring;

  /// Selected output container (`JPEG` vs `Lossy WebP`) for photo captures & exports.
  final PhotoFileFormat photoFileFormat;

  /// Selected compression quality (`95` Archival, `88` Balanced, `80` Compact).
  final int photoCompressionQuality;

  /// Whether 16-bit RAW `.dng` negatives are automatically saved alongside JPEGs to the OS media library.
  final bool saveRawDngToLibrary;

  /// True when an inline 1-tap "Rewind & Load New Roll" prompt banner should show on Viewfinder.
  final bool showRewindRollPromptBanner;

  /// On-disk byte totals across roll RAWs, developed photos, video clips, and temp caches.
  final RollStorageBreakdown storageBreakdown;

  /// Persisted pro-studio controls (strip metadata on share, pro video FPS/shutter angle/stab, audio input, LUT mix).
  final ProStudioPreferences proStudioPrefs;

  /// Most recently copied Darkroom Film Simulation look for 1-tap single or batch paste.
  final CopiedDarkroomLook? copiedDarkroomLook;

  /// Persisted custom `.cube` 3D LUT library entries shown in Film Lab.
  final List<SavedCubeLutEntry> savedCubeLuts;

  /// ID of the active library `.cube` LUT, or `null` when using a built-in stock or ad-hoc LUT.
  final String? activeSavedCubeLutId;

  /// Latest live microphone dBFS telemetry for the fixed-width tabular VU meter.
  final LiveAudioLevelTelemetry liveAudioTelemetry;

  final int selectedCaptureIndex;
  final double simulationTimeSec;
  final LiveCameraStatus liveCameraStatus;
  final HardwareCameraCapabilities hardwareCapabilities;

  /// Effective [FlashMode] supported by the active camera lens and [captureMode].
  ///
  /// Preserves the photographer's chosen [flashMode] across front/rear camera
  /// flips while resolving to [FlashMode.off] whenever the active module lacks
  /// flash/torch hardware or the active [captureMode] suppresses still strobe.
  FlashMode get effectiveFlashMode {
    final modeResolved = flashMode.effectiveForCaptureMode(captureMode);
    if (!modeResolved.isActive) {
      return FlashMode.off;
    }
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench ||
        !hardwareCapabilities.hasCameraHardware) {
      return modeResolved;
    }
    return switch (modeResolved) {
      FlashMode.off => FlashMode.off,
      FlashMode.auto ||
      FlashMode.on =>
        hardwareCapabilities.supportsFlash ? modeResolved : FlashMode.off,
      FlashMode.torch =>
        hardwareCapabilities.supportsTorch ? FlashMode.torch : FlashMode.off,
    };
  }

  /// Effective [AfAssistLightMode] supported by the active camera lens.
  AfAssistLightMode get effectiveAfAssistLightMode {
    if (!afAssistLightMode.isEnabled) {
      return AfAssistLightMode.off;
    }
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench ||
        !hardwareCapabilities.hasCameraHardware) {
      return afAssistLightMode;
    }
    return hardwareCapabilities.supportsTorch
        ? afAssistLightMode
        : AfAssistLightMode.off;
  }

  /// Chosen JPEG output resolution cap (S2).
  final OutputResolution outputResolution;

  /// Whether optional maximum sensor resolution capture (e.g., 48MP / 50MP / 200MP
  /// unbinned `MAXIMUM_RESOLUTION` stream) is enabled when supported by the active lens.
  final bool maxResolutionCaptureEnabled;

  /// Whether automatic close-focus lens switching (main -> macro-AF ultrawide or
  /// close-limited telephoto -> closer-focusing wide AF lens) is enabled.
  final bool autoMacroEnabled;

  /// Whether live viewfinder QR code detection is enabled.
  final bool qrScannerEnabled;

  /// Latest QR code detected in the live viewfinder, or `null` when none is active.
  final QrScanDetection? detectedViewfinderQr;

  /// True when maximum sensor resolution capture is both enabled and supported for
  /// the active single-shot capture mode (burst/bracket modes always use the fast binned stream).
  bool get effectiveMaxResolutionCapture =>
      maxResolutionCaptureEnabled &&
      hardwareCapabilities.supportsMaxResolutionCapture &&
      captureMode.frameCount == 1 &&
      !captureMode.isVideo;

  /// Viewfinder framing preview mode: cropped vs brightline frame lines (S3).
  final FramingViewMode framingViewMode;

  /// Two-finger pinch-to-zoom mode: continuous zoom with automatic camera switching vs. discrete stops.
  final PinchZoomMode pinchZoomMode;

  /// Configurable shutter & thumb-control placement on tablet / wide viewports.
  final TabletShutterPlacement tabletShutterPlacement;

  /// Persisted custom normalized `(xFrac, bottomFrac)` position of the floating desktop HUD.
  final (double, double)? floatingHudPosition;

  /// Whether captured photos and videos on Web automatically trigger a browser download.
  final bool webAutoDownloadCaptures;

  /// True when the active viewfinder viewport is wider than tall (`width > height`).
  final bool isLandscape;

  /// True when the live hardware/web camera stream is actively connected.
  bool get isCameraConnected => liveCameraStatus is LiveCameraStreaming;

  /// Resolved device orientation from gravity with hysteresis (S4).
  final CaptureOrientation captureOrientation;

  /// Live OS display surface rotation in CCW degrees (`0`, `90`, `180`, `270`),
  /// matching Android `Surface.ROTATION_* * 90` and iOS `UIInterfaceOrientation`.
  final int displayRotationDegrees;

  /// Continuous electronic horizon roll angle in degrees (`[-45, 45]`) (S4).
  final double horizonRollDegrees;

  /// Rust-evaluated electronic horizon / 2D plumb spirit-level state (`S4`).
  final HorizonLevelState horizonLevel;

  /// True after holding level continuously for 900 ms so the indicator dims unobtrusively.
  final bool isHorizonLevelSettled;

  /// Whether the precision digital horizon level HUD indicator is displayed.
  final bool showLevelIndicator;

  /// Whether the compact corner histogram overlay is displayed on the viewfinder.
  final bool showMiniHistogram;

  /// Whether the live waveform/parade scopes panel is displayed on the viewfinder.
  final bool showLiveScopes;

  /// Whether the manual exposure/WB/focus rotary dials strip is open on the viewfinder.
  final bool showManualDials;

  /// Whether the rangefinder top plate displays the 64-bin Zone histogram.
  final bool showRangefinderHistogram;

  /// Active B&W optical glass contrast filter chip for monochrome stocks (S9).
  final MonoContrastGlassFilter monoContrastFilter;

  /// Active S10 film roll session state (unloaded, active, readyToRewind, rewound, developed).
  final FilmRollSession filmRollSession;

  /// Physical camera modules available for optical/digital lens routing (S3).
  final List<PhysicalCamera> availablePhysicalCameras;

  /// Maximum aperture (f-number) per physical camera id, as reported by the hardware.
  /// Cameras the platform reports no aperture for are absent.
  final Map<String, double> cameraApertureFNumbers;

  /// Live aperture f-number reported by the active camera session or constituent lens (`B6`, `B7`).
  final double? liveApertureFNumber;

  /// Focus reticle, EV bias, AE/AF lock, focus loupe, DoF zone, shake hint, and routed camera state (`S3`/`S5`).
  final FocusExposureHudState focusExposureHud;

  /// Instantaneous angular motion magnitude in rad/s from gyro/inertial telemetry (`S5`).
  final double gyroMotionMagnitude;

  /// Active video recording lifecycle state (`S7` & `S7b`).
  final RecordingState recordingState;

  /// Recorded SDR and 10-bit Log video clips in the Darkroom roll (`S7` & `S7b`).
  final List<VideoRollItem> capturedVideoClips;

  /// Soft-deleted video clips held in the Darkroom Trash Bin.
  final List<VideoRollItem> trashedVideoClips;

  /// Currently selected video clip ID in the Darkroom, if any (`S7`).
  final String? selectedVideoClipId;

  /// Canonical ID of the selected Darkroom stack (`stackId`) or video clip (`clipId`) (`S61.2`).
  final String? selectedRollItemId;

  /// Active render ID per multi-render `stackId` in Darkroom (`S61.2`).
  final Map<String, String> activeRenderIdByStackId;

  /// Active floating Quick Undo banner in Darkroom, or `null` when dismissed.
  final QuickUndoBannerState? quickUndoBanner;

  /// Label of the top reversible action on the Darkroom Quick Undo stack, if any.
  final String? quickUndoStackLabel;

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

  /// Active multi-exposure capture session and latent frame buffers.
  final MultiExposureSession multiExposureSession;

  /// Whether photos and videos should be geotagged with physical GPS coordinates.
  final GpsTaggingMode gpsTaggingMode;

  /// Latest acquired geographic coordinates from physical GPS receiver or geolocation.
  final GpsCoordinates? lastGpsCoordinates;

  /// Hardware fix status (off, acquiring, locked, denied, unavailable).
  final GpsFixStatus gpsFixStatus;

  /// Monotonically incremented immediately on shutter release so the shutter
  /// curtain and flying contact print animate at t=0ms while capture/development
  /// runs concurrently on the background worker isolate.
  final int shutterReleaseSeq;

  /// Frame ID (`FRM-xxxx`) assigned at shutter release while capture/development is in flight.
  final String? inFlightCaptureFrameId;

  /// UTC capture instant snapshotted once at shutter release for [inFlightCaptureFrameId] (`S61.2`).
  final DateTime? inFlightCapturedAt;

  /// Frozen viewfinder frame captured at the instant of shutter release for the in-flight developing placeholder (`S20.2`).
  final LiveViewfinderFrame? inFlightPreviewFrame;

  /// When `true` and [selectedCapture] is non-null, [FilmLabWorkspace] previews
  /// and live-grades the selected roll photo instead of the live camera stream.
  final bool filmLabGradesSelectedPhoto;

  /// True while the user is pressing and holding on the editor canvas or A/B
  /// button to momentarily inspect the 100% ungraded original image.
  final bool holdingOriginalCompare;

  /// Full Undo/Redo edit history stack for Film Lab / Darkroom grading.
  final EditHistoryState editHistory;

  /// Active Auto-Exposure guardrails (`Max ISO`, `Min Shutter` / `1/f`, `Min ISO`, `Max Shutter`).
  final AutoExposureGuardrails autoExposureGuardrails;

  /// True when the current Auto-Exposure timing or ISO was actively clamped by [autoExposureGuardrails].
  final bool isAutoExposureBounded;

  /// True when Auto-Exposure shutter speed was actively clamped by [autoExposureGuardrails] or sensor limits during ISO recovery.
  final bool isAutoExposureShutterBounded;

  /// True when Auto-Exposure ISO sensitivity was actively clamped by [autoExposureGuardrails].
  final bool isAutoExposureIsoBounded;

  /// Hysteresis-stabilized 1/3-stop photographic ISO readout for calm live Auto-Exposure HUD display.
  final int? displayedAutoIso;

  /// Stops the sensor falls short of the auto-exposure target because it has
  /// run out of shutter and ISO (`0` while the sensor can still reach it). A
  /// positive exposure compensation is made up in the grade by this much.
  final double autoExposureShortfallEv;

  /// Hysteresis-stabilized 1/3-stop photographic shutter readout in seconds for calm live Auto-Exposure HUD display.
  final double? displayedAutoShutterSpeedS;

  /// Latest native Auto-Exposure target offset in EV (`AVCaptureDevice.exposureTargetOffset`), or `null` when unavailable.
  final double? aeExposureTargetOffsetEv;

  /// True while the native Auto-Exposure loop is actively adjusting ISO or shutter duration.
  final bool isHardwareAdjustingExposure;

  /// ISO sensitivity displayed in viewfinder telemetry (stabilized in live AE; exact sensor/manual value otherwise).
  int get displayedExposureIso => (isAutoExposure && displayedAutoIso != null)
      ? displayedAutoIso!
      : activeRecipe.iso;

  /// Shutter duration in seconds displayed in viewfinder telemetry (stabilized in live AE; exact sensor/manual value otherwise).
  double get displayedShutterSpeedS =>
      (isAutoExposure && displayedAutoShutterSpeedS != null)
          ? displayedAutoShutterSpeedS!
          : shutterSpeedS;

  /// Active photo frame template & metadata imprint configuration for Darkroom previews and exports.
  final PhotoFrameConfig photoFrameConfig;

  /// Monotonically incremented whenever an async off-thread framed-border BMP
  /// preview completes so `DarkroomWorkspace` rebuilds with the newly cached
  /// bordered bitmap.
  final int framedPreviewRevision;

  /// Optical rangefinder coincidence patch alignment state on live frames (S5).
  final RangefinderPatchState rangefinderPatch;

  /// True when an earlier edit history state is available to undo.
  bool get canUndoEdit => editHistory.canUndo;

  /// True when a later edit history state is available to redo.
  bool get canRedoEdit => editHistory.canRedo;

  /// True when either split-compare mode is toggled on or the user is
  /// pressing-and-holding to peek at the original ungraded image.
  bool get effectiveSplitCompareEnabled =>
      splitCompareEnabled || holdingOriginalCompare;

  /// Effective split curtain ratio (`1.0` = 100% original ungraded when holding
  /// A/B or press-and-holding the preview; otherwise [splitCompareRatio]).
  double get effectiveSplitCompareRatio => holdingOriginalCompare
      ? LayoutConstants.splitCompareFullyUngraded
      : splitCompareRatio;

  /// Maps a [FramingAspectRatio] mask to the corresponding Rust [AspectFrame] (S3).
  /// The finishing frame that crops exactly what the viewfinder mask for [mask]
  /// shows, so the delivered JPEG matches the framed preview.
  static AspectFrame aspectFrameForMask(FramingAspectRatio mask) =>
      switch (mask) {
        FramingAspectRatio.ratio16x9 => AspectFrame.ratio16X9,
        FramingAspectRatio.ratio1x1 => AspectFrame.ratio1X1,
        FramingAspectRatio.ratio2_35x1 => AspectFrame.ratio235X1,
        FramingAspectRatio.ratio2_39x1 => AspectFrame.ratio239X1,
        FramingAspectRatio.ratio2_76x1 => AspectFrame.ratio276X1,
        FramingAspectRatio.ratio1_375x1 => AspectFrame.ratio1375X1,
        FramingAspectRatio.ratio1_66x1 => AspectFrame.ratio166X1,
        FramingAspectRatio.ratio4x5 => AspectFrame.ratio4X5,
        FramingAspectRatio.ratio1_85x1 => AspectFrame.ratio185X1,
        FramingAspectRatio.ratio65x24 => AspectFrame.ratio65X24,
        FramingAspectRatio.ratio3x2 => AspectFrame.ratio3X2,
        FramingAspectRatio.ratio4x3 => AspectFrame.ratio4X3,
        FramingAspectRatio.openGate => AspectFrame.native,
      };

  AspectFrame get activeAspectFrame =>
      aspectFrameForMask(activeRecipe.typedFramingMask);

  /// True when the camera is in multi-exposure double capture mode.
  bool get isMultiExposureMode => captureMode == CaptureMode.multiExposure2x;

  /// True when video recording is actively in progress or paused.
  bool get isRecordingVideo =>
      recordingState is! RecordingIdle &&
      recordingState is! RecordingSaved &&
      recordingState is! RecordingFailed;

  /// Whether the camera may be flipped during a recording: the Calibration
  /// Bench simulates recording, real cameras need native support.
  bool get canSwitchCameraWhileRecording =>
      feedSourceMode == CameraFeedSourceMode.calibrationBench ||
      hardwareCapabilities.supportsCameraSwitchWhileRecording;

  /// Whether the shutter may take a still during a recording (see
  /// [canSwitchCameraWhileRecording]).
  bool get canShootStillWhileRecording =>
      feedSourceMode == CameraFeedSourceMode.calibrationBench ||
      hardwareCapabilities.supportsStillCaptureWhileRecording;

  static final Expando<List<LensRoute>> _focalStopsCache =
      Expando<List<LensRoute>>('focalStops');

  /// [planFocalStops] for [cameras], memoised per (immutable) camera list.
  static List<LensRoute> focalStopsFor(List<PhysicalCamera> cameras) =>
      _focalStopsCache[cameras] ??= _planFocalStopsOrEmpty(cameras);

  static List<LensRoute> _planFocalStopsOrEmpty(List<PhysicalCamera> cameras) {
    try {
      return List<LensRoute>.unmodifiable(planFocalStops(cameras: cameras));
    } on CaptureError {
      return const <LensRoute>[];
    }
  }

  FilmStockPreset get activeStockPreset {
    for (final preset in filmStockCatalog) {
      if (preset.id == activeStockId) {
        return preset;
      }
    }
    return filmStockCatalog.first;
  }
}
