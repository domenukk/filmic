import 'dart:async';
import '../core/utils/startup_trace.dart';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart' show ScaffoldMessengerState;
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:url_launcher/url_launcher.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/filter_stack_constants.dart';
import '../core/constants/s79_grading_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/constants/string_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../core/models/recipe_extensions.dart';
import '../core/utils/bmp_rgb_decoder.dart';
import '../core/utils/error_sanitizer.dart';
import '../core/utils/fmc_exif_parser.dart';
import '../core/utils/fmc_media_naming.dart';
import '../core/utils/photo_metadata_stripper.dart';
import '../core/widgets/gapless_bmp_image.dart';
import '../features/dials/tactile_dial_row.dart';
import '../features/film_lab/film_lab_interactive_edit_scope.dart'
    show FilmLabInteractiveEditTracker, isFilmLabActivelyEditingNotifier;
import '../rust/api.dart' hide TiffOrientation, blendCubeLutTextStrength;
import '../rust/api/capture/metadata_edit.dart'
    show PhotoMetadataRestampRequest;
import '../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../rust/api/lut_export.dart' show FrbLutExportFormat;
import '../rust/api/ssot_camera.dart' show ImuOrientationState, ImuSampleInput;
import '../rust/color_science/aces_cct.dart'
    show LutHeaderProfile, LutInputSpace;
import '../rust/color_science/working_space.dart'
    as rust_ws
    show OutputColorSpace;
import '../rust/capture/exif_xmp/timestamp.dart';
import '../rust/capture/orientation.dart' as rust_orientation show LensFacing;
import '../rust/frb_generated.dart' show RustLib;
import '../rust/lib.dart' show F32Array4;
import '../rust/pipeline/dng/archival.dart'
    show ArchivalDngOutcome, ArchivalDngReport;
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import '../services/capture_queue_service.dart';
import '../services/capture_roll_blobs.dart';
import '../services/capture_roll_index.dart';
import '../services/capture_roll_store.dart';
import '../services/cross_platform_camera_service.dart';
import '../services/filmic_bridge_service.dart';
import '../services/filmic_capture_worker.dart';
import '../services/filmic_recipe_io_service.dart';
import '../services/native_rust_offload.dart';
import '../services/gps_location_service.dart';
import '../services/haptic_service.dart';
import '../services/io_camera/engine_frame_stream_pump.dart';
import '../services/media_metadata_scrubber.dart';
import '../services/native_share_service.dart';
import '../services/photo_import_service.dart';
import '../services/storage_locations.dart';
import '../services/storage_maintenance.dart';
import '../services/system_photo_library.dart';
import '../services/web_video_mime.dart';

export '../core/models/camera_state.dart' show FilmicStudioStateLensRoutingX;

part 'filmic_controller_af_and_manual_exposure.dart';
part 'filmic_controller_app_lifecycle.dart';
part 'filmic_controller_archive_redevelop_and_shutter.dart';
part 'filmic_controller_capture.dart';
part 'filmic_controller_capture_export_io.dart';
part 'filmic_controller_capture_synthetic.dart';
part 'filmic_controller_composite.dart';
part 'filmic_controller_delivery.dart';
part 'filmic_controller_dials.dart';
part 'filmic_controller_edit_preview.dart';
part 'filmic_controller_edit_session.dart';
part 'filmic_controller_export_removal_and_media.dart';
part 'filmic_controller_exports_and_prune.dart';
part 'filmic_controller_exposure_and_frames.dart';
part 'filmic_controller_loupe_and_flash.dart';
part 'filmic_controller_focus_exposure.dart';
part 'filmic_controller_hardware_capture.dart';
part 'filmic_controller_hardware_capture_tiers.dart';
part 'filmic_controller_history.dart';
part 'filmic_controller_io.dart';
part 'filmic_controller_recipe_share_and_import.dart';
part 'filmic_controller_live.dart';
part 'filmic_controller_live_pipeline.dart';
part 'filmic_controller_live_sync.dart';
part 'filmic_controller_lut_session.dart';
part 'filmic_controller_manual_exposure.dart';
part 'filmic_controller_metadata_edit.dart';
part 'filmic_controller_modifiers.dart';
part 'filmic_controller_modifiers_sync.dart';
part 'filmic_controller_optics.dart';
part 'filmic_controller_optics_and_camera_actions.dart';
part 'filmic_controller_pending_captures.dart';
part 'filmic_controller_pending_captures_resume.dart';
part 'filmic_controller_photo_import.dart';
part 'filmic_controller_pro_studio.dart';
part 'filmic_controller_qr_and_share.dart';
part 'filmic_controller_queue_lifecycle.dart';
part 'filmic_controller_quick_undo.dart';
part 'filmic_controller_quick_undo_handlers.dart';
part 'filmic_controller_roll.dart';
part 'filmic_controller_roll_hydration.dart';
part 'filmic_controller_roll_mode.dart';
part 'filmic_controller_roll_restore.dart';
part 'filmic_controller_session_lifecycle.dart';
part 'filmic_controller_settings_persistence.dart';
part 'filmic_controller_stack_and_renders.dart';
part 'filmic_controller_storage_maintenance.dart';
part 'filmic_controller_tap_focus.dart';
part 'filmic_controller_tone_curves.dart';
part 'filmic_controller_trash.dart';
part 'filmic_controller_trash_helpers.dart';
part 'filmic_controller_video.dart';
part 'filmic_controller_video_develop.dart';
part 'filmic_controller_video_motion.dart';
part 'filmic_controller_video_recovery.dart';
part 'filmic_controller_video_studio.dart';
part 'filmic_controller_video_versions.dart';
part 'filmic_controller_workspace_and_recipe.dart';

/// Provider for the non-blocking FIFO capture development queue (`S6`).
final captureQueueServiceProvider = Provider<CaptureQueueService>((ref) {
  final service = CaptureQueueService();
  ref.onDispose(service.dispose);
  return service;
});

/// Provider for the underlying Rust FFI bridge service.
final filmicBridgeServiceProvider = Provider<FilmicBridgeService>(
  (ref) => const FilmicBridgeService(),
);

/// Provider for the off-thread background capture & development worker (`Isolate` on IO).
final filmicCaptureWorkerProvider = Provider<FilmicCaptureWorker>(
  (ref) => FilmicCaptureWorker(bridge: ref.watch(filmicBridgeServiceProvider)),
);

/// Provider for the cross-platform `.filmic` recipe & capture bundle I/O service.
final filmicRecipeIoServiceProvider = Provider<FilmicRecipeIoService>(
  (ref) =>
      FilmicRecipeIoService(locations: ref.watch(storageLocationsProvider)),
);

/// Provider for the cross-platform camera / Web `getUserMedia` service.
final crossPlatformCameraServiceProvider = Provider<CrossPlatformCameraService>(
  (ref) {
    final service = CrossPlatformCameraService();
    ref.onDispose(service.dispose);
    return service;
  },
);

/// Provider for the system photo library service (`S6`).
final systemPhotoLibraryServiceProvider = Provider<SystemPhotoLibraryService>((
  ref,
) {
  final service = SystemPhotoLibraryService.forStorageLocations(
    ref.watch(storageLocationsProvider).exportsDir,
  );
  ref.onDispose(service.dispose);
  return service;
});

/// Global Riverpod provider for the Filmic Camera & Darkroom Studio state.
final filmicStudioControllerProvider =
    NotifierProvider<FilmicStudioController, FilmicStudioState>(
      FilmicStudioController.new,
    );

/// Central state controller for the Filmic Rangefinder & RAW Darkroom UI.
///
/// Delegates all recipe defaults, sanitization, `.filmic` serialization,
/// 3D LUT parsing, tone curve math, AWB calculation, scope generation,
/// and RAW/DNG/Burst development to Rust.
///
/// Boots into the live device camera ([CameraFeedSourceMode.webOrDeviceCamera]).
/// The Calibration Bench is only entered through [selectFeedSourceMode].
class FilmicStudioController extends Notifier<FilmicStudioState> {
  static const Duration _deepLinkDebounceDuration = Duration(milliseconds: 180);
  static const Size _defaultTapFocusViewportSize = Size(640.0, 480.0);
  static const int _invalidFocusTapEpoch = -1;

  /// Resolves a tightly packed top-down `RGB8` plane from the live stream or a BMP buffer.
  DecodedRgbFrame? _extractLiveRgbFrame({bool preferUngraded = true}) {
    if (_currentState.feedSourceMode ==
        CameraFeedSourceMode.webOrDeviceCamera) {
      final liveCam = _lastLiveCameraFrame;
      if (preferUngraded &&
          liveCam != null &&
          liveCam.width > 0 &&
          liveCam.height > 0) {
        final direct = BmpRgbDecoder.extractRgb8Frame(
          liveCam.rgbBytes,
          width: liveCam.width,
          height: liveCam.height,
        );
        if (direct != null) {
          return direct;
        }
      }
    }
    final frame = _currentState.liveFrame;
    if (frame == null || frame.width <= 0 || frame.height <= 0) {
      return null;
    }
    final primary = preferUngraded
        ? frame.ungradedBmpBytes
        : frame.gradedBmpBytes;
    final secondary = preferUngraded
        ? frame.gradedBmpBytes
        : frame.ungradedBmpBytes;
    return BmpRgbDecoder.extractRgb8Frame(
          primary,
          width: frame.width,
          height: frame.height,
        ) ??
        BmpRgbDecoder.extractRgb8Frame(
          secondary,
          width: frame.width,
          height: frame.height,
        );
  }

  /// Returns `true` when [scopes] contains hydrated frame histogram, waveform,
  /// 2D `OKab` vectorscope, or 2D RGB parade data rather than an unhydrated
  /// cold-boot index-summary placeholder.
  static bool hasHydratedScopes(FrameScopes scopes) =>
      CaptureRollStore.hasHydratedScopes(scopes);

  late FilmicBridgeService _bridge;
  late FilmicCaptureWorker _captureWorker;
  late FilmicRecipeIoService _recipeIo;
  late CrossPlatformCameraService _cameraService;
  late CaptureRollStore _rollStore;
  late StorageLocations _storageLocations;
  late CaptureQueueService _captureQueue;
  late SystemPhotoLibraryService _systemPhotoLibraryService;
  late GpsLocationService _gpsLocationService;
  int _captureCounter = 1;
  FilmicStudioState? _lastCommittedState;
  Future<void>? _rollRestoreGate;
  int _preRestoreFrameOffset = 0;
  final Set<int> _unshiftedPreRestoreNumbers = <int>{};
  final Set<CapturedFrameRecord> _unshiftedPreRestoreRecords =
      Set<CapturedFrameRecord>.identity();
  final Map<CapturedFrameRecord, String> _shiftedRecordIds =
      Map<CapturedFrameRecord, String>.identity();
  CapturedFrameRecord? _progressiveInitialRestoredFrame;
  final List<String> _loadedPreviewLruIds = <String>[];
  final Map<String, Future<void>> _inFlightPreviewLoads =
      <String, Future<void>>{};
  final Set<String> _scopesHydratedFrameIds = <String>{};
  final Map<String, Future<void>> _inFlightScopesHydrations =
      <String, Future<void>>{};
  String? _activeCustomCubeLutRawText;
  bool _engineHasActiveCustomLut = false;

  /// In-flight persistence or background development futures keyed by frame ID.
  /// Used to guarantee all file I/O has flushed to disk before export or sharing.
  final Map<String, Future<void>> _inFlightCaptureFlushes =
      <String, Future<void>>{};

  /// Per-frame FIFO queue serializing editable metadata disk re-stamps so rapid
  /// back-to-back caption/timestamp/GPS edits never land out of order on disk.
  final Map<String, Future<void>> _metadataWriteChainByFrameId =
      <String, Future<void>>{};

  /// Known disk paths for hardware/file-backed captures, serving as a zero-copy
  /// or recovery fallback if the roll store has not indexed the frame yet.
  final Map<
    String,
    ({String jpegPath, String? dngPath, String? originalJpegPath})
  >
  _fileBackedCapturePaths =
      <
        String,
        ({String jpegPath, String? dngPath, String? originalJpegPath})
      >{};

  /// Secondary PhotoKit (`ph://`) asset URIs recorded in the current session
  /// when macOS saves to both `~/Pictures/Filmic` and `PHPhotoLibrary` (`S38.3`).
  final Map<String, String> _sessionPhotosLibraryUris = <String, String>{};

  /// Pre-reserved `FilmRollSession` exposures keyed by preallocated frame number (`Bug 3.1`).
  final Map<int, _RollExposureReservation> _reservedRollExposures =
      <int, _RollExposureReservation>{};

  /// Frame/clip IDs explicitly cancelled or trashed while queued or developing (`S61.2`).
  final Set<String> _cancelledOrTrashedFrameIds = <String>{};

  /// Persisted roll frame IDs temporarily marked `isDeveloping` during S10 `developRewoundRoll`.
  final Set<String> _redevelopingPersistedFrameIds = <String>{};

  /// Active durable pending photo capture journal job IDs in this session.
  final Set<String> _activePendingPhotoJobIds = <String>{};

  /// Mapping from active provisional `frameId` to its durable pending capture `jobId`.
  final Map<String, String> _pendingPhotoJobIdByFrameId = <String, String>{};

  /// Monotonic per-session sequence ensuring unique pending capture job IDs.
  int _pendingPhotoJobSequence = 0;

  /// Cached 1×1 placeholder [FrameScopes] used for immediate `t = 0ms` provisional tiles when live scopes are absent.
  FrameScopes? _cachedPlaceholderScopes;

  /// Non-blocking FIFO capture development queue (`S6`).
  CaptureQueueService get captureQueue => _captureQueue;

  /// Running peak central patch sharpness for optical rangefinder coincidence (S5).
  double _runningPeakSharpness = 0.0001;

  /// Previous frame's central patch sharpness (S5).
  double _lastSharpness = 0.0;

  /// Focus distance in meters at the previous viewfinder frame evaluation (S5).
  double _lastFocusM = 1.2;

  /// Identity of the current `build()` session; cleared on dispose so async
  /// camera work that finishes late never writes into a disposed notifier.
  Object? _session;

  /// Incremented per camera connect attempt so a stale attempt's result is
  /// ignored when a newer Retry / mode switch has started.
  int _connectAttempt = 0;

  /// Subscription to the live camera's preview frames while streaming.
  StreamSubscription<CapturedRgbCameraFrame>? _previewSubscription;

  /// Subscription to native preview texture ID / fallback transitions.
  StreamSubscription<int?>? _previewTextureIdSubscription;

  /// Subscription to the web WebGPU viewfinder's async scope readbacks.
  StreamSubscription<GpuViewfinderReadback>? _gpuReadbackSubscription;

  /// Subscription to the device gravity & display-rotation stream for S4 orientation & horizon roll.
  StreamSubscription<GravityOrientationSample>? _gravitySubscription;

  /// Subscription to the GPS location stream for continuous geotagging.
  StreamSubscription<GpsLocationSnapshot>? _gpsLocationSubscription;

  /// Monotonic token invalidating stale in-flight GPS permission prompts when
  /// the photographer toggles GPS mode rapidly.
  int _gpsPermissionRequestEpoch = 0;

  /// Active GPS permission request epoch while `requestLocationPermission()` is
  /// awaiting an OS dialog, preventing `resumed` from arming tracking early.
  int? _inFlightGpsPermissionEpoch;

  /// Monotonic token invalidating superseded one-shot "Use current location"
  /// Darkroom metadata requests when the user re-taps or switches items.
  int _oneShotGpsRequestEpoch = 0;

  /// Cancels any active one-shot GPS warmup subscription immediately on re-tap or dispose.
  VoidCallback? _cancelActiveOneShotGpsWait;

  /// True while the app is backgrounded (`hidden`/`paused`/`detached`) so GPS
  /// subscriptions and polling timers stay paused until `resumed`.
  bool _isAppBackgrounded = false;

  /// Subscription to native hardware shutter & Camera Control events.
  StreamSubscription<HardwareShutterEvent>? _hardwareShutterSubscription;

  /// Whether this session's lens is settled: the photographer picked one, or the first camera
  /// connection moved to the main camera's least-cropped slot. Later connections keep it.
  bool _isSessionLensSettled = false;

  /// Auto-reset timer that clears [CaptureStatusFailed] after 4 seconds (`S20.6`).
  Timer? _errorStatusResetTimer;
  CaptureStatusFailed? _armedErrorStatus;

  /// True while a live preview frame is actively being graded in Rust.
  bool _isDevelopingLiveFrame = false;

  /// Suppresses repetitive stack-trace log floods while backpressure skips live frames.
  bool _loggedLiveFrameSkipInFlight = false;

  /// Deduplicates concurrent [resumePendingVideoDevelopments] runs so disk
  /// reconciliation and system-library auto-saves cannot race or double-save.
  Future<int>? _inFlightResumePendingVideos;

  /// Deduplicates concurrent [reconcileCompletedVideoDevelopmentsOnDisk] calls.
  Future<int>? _inFlightReconcileCompletedVideos;

  /// Serializes/deduplicates per-clip system-library video auto-saves.
  final Map<String, ({String targetPath, Future<String?> future})>
  _inFlightVideoLibraryAutoSavesByClipId =
      <String, ({String targetPath, Future<String?> future})>{};

  /// True while a simulated Calibration Bench viewfinder frame is being rendered on the worker.
  bool _isDevelopingSimulatedFrame = false;

  /// True when a newer Calibration Bench viewfinder refresh was requested while [_isDevelopingSimulatedFrame] was busy.
  bool _pendingSimulatedRefresh = false;

  /// Most recent camera preview frame received from the live stream.
  CapturedRgbCameraFrame? _lastLiveCameraFrame;

  /// Latest camera frame queued while [_isDevelopingLiveFrame] is busy.
  CapturedRgbCameraFrame? _pendingLiveCameraFrame;

  /// Cached ungraded preview bytes for fast interactive slider grading in Film Lab.
  String? _cachedUngradedPreviewId;
  Uint8List? _cachedUngradedPreviewBytes;

  /// Cached 16-bit DNG negative bytes for interactive RAW slider grading in Film Lab.
  String? _cachedRawNegativeId;
  Uint8List? _cachedRawNegativeBytes;

  /// Active Rust cached preview-resolution linear DNG session state (`S67.1`).
  String? _activeDngPreviewSessionCaptureId;
  BigInt? _activeDngPreviewSessionId;
  int? _activeDngDecodeSignature;
  int? _activeDngUngradedFramingSignature;
  Future<BigInt?>? _inFlightDngPreviewSessionOpen;
  int _dngPreviewSessionEpoch = 0;

  /// Active raw `.cube` LUT source text exposed for unit/integration tests.
  @visibleForTesting
  String? get debugActiveCustomCubeLutRawText => _activeCustomCubeLutRawText;

  /// Active cached DNG preview session ID exposed for unit/integration tests.
  @visibleForTesting
  BigInt? get debugActiveDngPreviewSessionId => _activeDngPreviewSessionId;

  /// Persistent Rust 3D IMU complementary orientation filter state (`S67.1`).
  ImuOrientationState _imuOrientationState = _uninitializedImuOrientationState;
  static const ImuOrientationState _uninitializedImuOrientationState =
      ImuOrientationState(
        initialized: false,
        rollDeg: 0.0,
        pitchDeg: 0.0,
        gyroMotionMagnitudeRadS: 0.0,
        filteredGravityX: 0.0,
        filteredGravityY: -1.0,
        filteredGravityZ: 0.0,
      );

  /// Single-slot memoized framed BMP preview cache for Darkroom display.
  int? _cachedFramedPreviewKey;
  Uint8List? _cachedFramedPreviewBytes;

  /// Monotonic epoch invalidating in-flight framed preview renders across
  /// rapid photo switches, frame config edits, cache clears, and disposal.
  int _framedPreviewEpoch = 0;

  /// Clock used for background session duration checks (overridable in tests).
  DateTime Function() _clockNow = DateTime.now;

  /// Timestamp when the app most recently transitioned to background (`hidden`/`paused`/`detached`).
  DateTime? _lastBackgroundedAt;

  /// True once the user explicitly selected a film stock or modified the camera recipe in this session.
  bool _userModifiedCameraLookBeforeRestore = false;

  /// True once the user explicitly toggled the electronic horizon level before roll restore completed.
  bool _userModifiedLevelBeforeRestore = false;

  /// Active 900ms timer that settles (auto-dims) the horizon/plumb level after holding level.
  Timer? _horizonSettleTimer;

  /// Wall-clock timestamp of the most recent level-lock haptic detent.
  DateTime? _lastHorizonDetentAt;

  /// Previous raw accelerometer sample and timestamp for micro-tremor EMA smoothing.
  GravityVector? _lastAccelSample;
  DateTime? _lastAccelSampleAt;

  /// Latest filtered device gravity vector (kept fresh even off-Viewfinder).
  GravityVector? _lastGravityReading;

  /// Overrides the wall clock used for warm/cold app reopen threshold evaluation in tests.
  @visibleForTesting
  set debugClockNow(DateTime Function() clock) => _clockNow = clock;

  /// True while a compact photo preview frame is being graded on the background worker.
  bool _isGradingPhotoPreview = false;

  /// True when a newer slider recipe arrived while [_isGradingPhotoPreview] was busy.
  bool _pendingPhotoPreviewGrade = false;

  /// Debounce timer for full-resolution archival DNG/JPEG redevelopment after slider scrubbing settles.
  Timer? _fullResRedevelopDebounceTimer;

  /// Camera look (recipe + stock) stashed while a Darkroom photo is open in
  /// Film Lab; restored when the photo edit session ends so editing a photo
  /// never silently changes the camera's look.
  FilmRecipe? _cameraRecipeBeforePhotoEdit;
  FilmStockId? _cameraStockBeforePhotoEdit;
  FrbPhotoEditDocument? _cameraEditDocumentBeforePhotoEdit;
  bool _cameraModifiersBypassedBeforePhotoEdit = false;
  EditHistoryState? _cameraEditHistoryBeforePhotoEdit;
  FilmPushPullStop? _cameraPushPullBeforePhotoEdit;
  FilmRecipe? _cameraRecipeBeforePushPullStashed;
  FilmRecipe? _cameraFilmSimBaselineBeforePhotoEdit;
  bool _cameraHasManualEvOverrideBeforePhotoEdit = false;
  bool _cameraHasManualWbOverrideBeforePhotoEdit = false;
  CustomLutSessionSnapshot? _cameraCustomLutBeforePhotoEdit;
  CustomLutSessionSnapshot? _itemCustomLutBeforeEdit;
  int _lutRestoreEpoch = 0;
  final Set<Timer> _stagedShareCleanupTimers = <Timer>{};
  FilmRecipe? _recipeBeforePushPull;
  FilmRecipe? _activeFilmSimBaselineRecipe;
  FilmRecipe? _photoEditFilmSimBaselineRecipe;

  /// Rear camera focal stashed when switching to the front selfie camera;
  /// restored when switching back to the rear camera so rear zoom is preserved.
  double? _savedRearCameraLensFocalMm;

  /// The active recipe as it was right before live AE metering (the latest
  /// preview frame's sensor exposure time and ISO) was folded into it, and the
  /// metered copy that replaced it. Settings persistence treats exactly that
  /// swap as "no settings change", so a streaming camera neither resets the
  /// save debounce nor marks settings dirty on every frame.
  FilmRecipe? _meteringBaseRecipe;
  FilmRecipe? _meteringDerivedRecipe;

  /// Wall-clock timestamps when displayed 1/3-stop Auto-Exposure ISO and shutter readouts last stepped.
  DateTime? _lastDisplayAutoIsoChangedAt;
  DateTime? _lastDisplayAutoShutterChangedAt;

  /// The photo record as it was when the edit session began (used for
  /// Revert and to skip a needless full-res redevelop when nothing changed).
  CapturedFrameRecord? _photoRecordBeforeEdit;

  /// The video clip as it was when the Film Lab edit session began.
  VideoRollItem? _videoClipBeforeEdit;

  /// Incremented per interactive photo grade request so stale worker results
  /// never overwrite a newer preview.
  int _photoPreviewGeneration = 0;

  /// Debounce timer for deep-link serialization when scrubbing sliders on device.
  Timer? _deepLinkDebounceTimer;

  /// Whether a Camera Control overlay sync is queued for this event-loop turn.
  bool _cameraControlsSyncQueued = false;

  /// Camera Control overlay configuration most recently sent to the native plugin.
  CameraControlsConfig? _lastSyncedCameraControls;

  /// Monotonically incremented whenever the physical camera is switched so any
  /// in-flight background isolate frame from the previous camera is discarded.
  int _cameraSwitchEpoch = 0;

  /// True while a full still photo capture and background development are in progress.
  bool _isCapturingStill = false;

  /// Monotonically incremented whenever an active self-timer countdown is
  /// cancelled (backgrounding, back press, shutter re-tap, or session reset).
  int _selfTimerEpoch = 0;

  /// True while a [SelfTimerDuration] countdown is awaiting ticks before capture.
  bool _isSelfTimerCountdownActive = false;

  /// Active 1-second tick timer and completer for the running self-timer countdown.
  Timer? _selfTimerTickTimer;
  Completer<void>? _selfTimerTickCompleter;

  /// True while [handleAppLifecycleStateChanged] is awaiting `stopVideoCapture`
  /// before disabling the live camera on backgrounding.
  bool _isStoppingVideoForBackground = false;

  /// Set when the app was hidden/paused and the live camera was released; on
  /// resume only then (or when the camera is not streaming) is it reconnected.
  /// Transient `inactive` states (permission alerts, Control Center) keep the
  /// running session — and any recording — untouched.
  bool _cameraReleasedInBackground = false;

  /// True while the viewfinder shutter curtain and flying contact print animation
  /// are actively playing so live preview FFI grading pauses during flight.
  bool _isShutterAnimating = false;

  /// True while a lens route (zoom + physical camera switch) is executing.
  /// Further lens requests coalesce into [_pendingLensTarget] (latest wins)
  /// so overlapping pinch steps never interleave Camera2 reconfigurations.
  bool _isRoutingLens = false;

  /// Latest focal stop requested while [_isRoutingLens] was busy.
  LensRoute? _pendingLensTarget;
  bool _pendingLensIsManualSelection = true;
  Completer<void>? _lensRoutingDrainCompleter;

  /// Actual physical camera ID most recently committed to [_cameraService].
  String? _hardwareActivePhysicalCameraId;

  /// Hardware physical camera ID last committed to [_cameraService], exposed for tests.
  @visibleForTesting
  String? get debugHardwareActivePhysicalCameraId =>
      _hardwareActivePhysicalCameraId;

  bool _debugRunSelfTimerInTests = false;

  /// Enables real `SelfTimerDuration` countdown ticks inside `FakeAsync` / `testWidgets`.
  @visibleForTesting
  set debugRunSelfTimerInTests(bool enabled) =>
      _debugRunSelfTimerInTests = enabled;

  /// Active drain future for latest-wins hardware `setExposureBias` coalescing.
  Future<void>? _activeExposureBiasDrain;

  /// Latest EV bias stop requested while [_activeExposureBiasDrain] is in flight.
  double? _pendingExposureBiasEv;

  /// 35mm-equivalent focal length when the current pinch gesture started.
  double? _pinchStartFocalMm;

  /// True while a two-finger pinch gesture is actively held on the viewfinder.
  bool _isPinchGestureActive = false;

  /// Monotonically incremented per [selectFocalStopWithRouting] invocation so
  /// overlapping direct calls reject superseded hardware switches.
  int _lensRouteCallEpoch = 0;

  /// True once the photographer explicitly picks or pinches a lens focal length
  /// (or restores one from `studio_settings.json`).
  bool _hasUserSelectedLens = false;

  /// True once GPS tagging mode is explicitly configured or restored from storage.
  bool _hasUserConfiguredGpsTagging = false;

  /// True once the initial startup GPS permission prompt has been triggered.
  bool _hasPromptedStartupGps = false;

  /// True once Log video recording is explicitly toggled or restored from storage.
  bool _hasExplicitLogRecordingPreference = false;

  /// True when studio settings changed and need writing to `studio_settings.json`.
  bool _hasDirtyStudioSettings = false;

  /// Guard suppressing re-persistence while applying restored settings at startup.
  bool _isApplyingRestoredSettings = false;

  /// Debounce timer coalescing rapid studio settings writes on device.
  Timer? _settingsPersistDebounceTimer;

  /// True when the active camera session has unsaved changes for `camera_session.json`.
  bool _hasDirtyCameraSession = false;

  /// Debounce timer coalescing rapid `camera_session.json` writes during slider scrubbing.
  Timer? _cameraSessionPersistDebounceTimer;

  /// Session-scoped callback registered with [setWebStorageQuotaExceededHandler].
  void Function(String message)? _webStorageQuotaExceededCallback;

  /// Deferred native ISP zoom timer allowing discrete same-sensor zoom-in tweens to animate smoothly on GPU before baking native YUV crop.
  Timer? _deferredNativeZoomTimer;

  /// Most recent native zoom factor dispatched to `_cameraService.setZoomFactor`.
  double _lastSentNativeZoomFactor = LayoutConstants.unscaledCropFactor;

  /// Pre-loupe focus peaking sensitivity restored when the MF dial gesture ends.
  double? _peakingSensitivityBeforeLoupe;

  /// Auto-hide timer dismissing the MF 5×/10× Focus Loupe after discrete focus chip/step adjustments.
  Timer? _mfLoupeAutoHideTimer;

  /// Monotonically incremented per [tapFocusAndMeterAt] call so superseded taps ignore stale HAL completions.
  int _focusTapEpoch = 0;

  /// Timer transitioning a single-shot tap-to-focus lock into continuous AF tracking at the tapped point.
  Timer? _afTapContinuousTransitionTimer;

  /// Timestamp when the most recent tap-to-focus lock succeeded.
  DateTime? _afLockedAt;

  /// Gravity vector recorded when tap-to-focus locked, used to detect camera pan/recomposition.
  GravityVector? _afLockedGravity;

  /// Focus distance in meters when tap-to-focus locked, used to detect subject distance shifts.
  double? _afLockedDistanceM;

  /// Rangefinder patch sharpness when tap-to-focus locked, used to detect defocus sharpness drops.
  double? _afLockedPeakSharpness;

  /// True while the Rust `AfSubjectTracker` holds a latched reference template (`AF-09`).
  bool _isSubjectTrackerLatched = false;

  /// True when the photographer manually pinned a non-default lens stop/zoom, inhibiting macro auto-handoff.
  bool _userPinnedNonDefaultLens = false;

  /// Previous 35mm-equivalent focal length before automatic macro handoff switched to the ultrawide/macro lens.
  double? _macroHandoffReturnFocalMm;

  /// Physical camera ID active immediately before automatic macro handoff switched to a closer-focusing lens.
  String? _macroHandoffReturnCameraId;

  /// Schmitt-trigger focus distance (meters) at which an active close-focus handoff returns to the origin lens.
  double? _macroHandoffExitDistanceM;

  /// True when the photographer set a custom crop via pinch/double-tap zoom, inhibiting automatic close-focus handoff.
  bool _userPinnedCustomZoom = false;

  /// When the last automatic macro handoff switched cameras (minimum-dwell guard).
  DateTime? _macroHandoffSwitchedAt;

  /// When the pending macro handoff threshold first held (sustain guard).
  DateTime? _macroHandoffConditionSince;

  /// Automatic macro handoffs that bounced straight back to the main camera.
  int _macroHandoffBounceCount = 0;

  /// Default 1x main physical camera ID probed when connecting the active lens facing.
  String? _sessionDefaultMainCameraId;

  /// Native focal stop of the platform-default 1x main camera for the active
  /// lens facing (immune to subsequent ultra-wide or telephoto switches),
  /// falling back to [FilmicStudioStateLensRoutingX.defaultFocalStop].
  LensRoute? get sessionDefaultFocalStop =>
      _currentState.nativeStopForCamera(_sessionDefaultMainCameraId) ??
      _currentState.defaultFocalStop;

  /// Integrated gyro yaw/pan angle in degrees since AF lock for horizontal pan unlock (`AF-02`).
  double _accumulatedGyroPanAngleDeg = 0.0;

  /// Timestamp of the last `updateGyroMotion` sample for yaw integration.
  DateTime? _lastGyroSampleAt;

  /// Latches an incoming hardware `afSceneChanged` edge across coalesced live preview frames.
  bool _pendingLiveFrameSceneChanged = false;

  /// `_focusTapEpoch` recorded when [_pendingLiveFrameSceneChanged] was latched.
  int _pendingLiveFrameSceneChangeTapEpoch = _invalidFocusTapEpoch;

  /// Last positive viewfinder gesture viewport size (`width × height`) for sensor ROI aspect mapping.
  Size _lastViewfinderViewportSize =
      LayoutConstants.defaultViewfinderViewportSize;

  /// True when the active explicit user tap reticle landed on a detected face (`Bug D`).
  bool _tapTargetsDetectedFace = false;

  /// When the last physical camera switch started (black warm-up frame guard).
  DateTime? _cameraSwitchStartedAt;

  /// Active camera switch future so shutter presses wait for stream reopen.
  Future<void>? _activeCameraSwitchFuture;

  /// Active hardware photo grab completer so camera switches wait for capture.
  Completer<void>? _activeHardwareGrabCompleter;

  /// Clip IDs with an active in-process [developVideoClip] future in the current session.
  final Set<String> _activeVideoDevelopClipIds = <String>{};

  /// Video clip development jobs queued while foreground capture/recording is active.
  final Map<String, ({String? resumeJobId, Completer<bool> completer})>
  _queuedVideoDevelopJobs =
      <String, ({String? resumeJobId, Completer<bool> completer})>{};

  bool _isSyncingBackgroundPauseState = false;

  /// Viewfinder QR scanner single-flight, throttle, hold, and dismissal state.
  bool _qrScanInFlight = false;
  DateTime? _lastQrScanAt;
  DateTime? _lastQrDetectedAt;
  String? _dismissedQrPayload;
  DateTime? _dismissedQrUntil;

  /// Test-only override for launching validated external QR URIs without platform channels.
  @visibleForTesting
  Future<bool> Function(Uri uri)? debugQrUrlLauncherOverride;

  /// Notifies the controller whether the shutter curtain / contact-print flight
  /// animation is currently active on the UI thread.
  void setShutterAnimationActive(bool active) {
    if (_isShutterAnimating == active) {
      return;
    }
    _isShutterAnimating = active;
    if (_currentState.livePreviewSurface == LivePreviewSurface.gpuCanvas) {
      _applyGpuViewfinderView(_currentState);
    }
  }

  @override
  FilmicStudioState build() {
    _bridge = ref.watch(filmicBridgeServiceProvider);
    _captureWorker = ref.watch(filmicCaptureWorkerProvider);
    _recipeIo = ref.watch(filmicRecipeIoServiceProvider);
    _cameraService = ref.watch(crossPlatformCameraServiceProvider);
    _rollStore = ref.watch(captureRollStoreProvider);
    _storageLocations = ref.watch(storageLocationsProvider);
    _captureQueue = ref.watch(captureQueueServiceProvider);
    _systemPhotoLibraryService = ref.watch(systemPhotoLibraryServiceProvider);
    _gpsLocationService = ref.watch(gpsLocationServiceProvider);
    final session = Object();
    _resetSessionFields(session);
    listenSelf(_syncGpuViewfinder);
    listenSelf(_syncPersistedStudioSettings);
    ref.onDispose(() => _disposeSession(session));

    final engineInfo = _bridge.queryEngineInfo();
    final catalog = _bridge.loadFilmStockCatalog();
    const initialStockId = FilmStockId.chrome64;
    final initialPreset = _bridge.presetForStock(initialStockId);
    _activeCustomCubeLutRawText = null;
    _engineHasActiveCustomLut = false;
    _bridge.parseCustomCubeLut('');
    if (kIsWeb || _captureWorker.runsSynchronouslyInTests) {
      _syncOffThreadCustomCubeLut('', context: 'startupReset');
    }
    final sanitizedRecipe = _bridge.syncActiveRecipe(initialPreset.recipe);
    _activeFilmSimBaselineRecipe = sanitizedRecipe;
    final activeEngineRecipe = _bridge.activeRecipe();
    assert(
      activeEngineRecipe.name.isNotEmpty,
      'Active recipe must sync with Rust',
    );
    final toneCurves = _bridge.evaluateToneCurves(sanitizedRecipe);

    final seeded = _captureWorker.runsSynchronouslyInTests
        ? _seedDefaultRecipesIfEmpty(sanitizedRecipe)
        : (
            savedFilmicRecipes: const <SavedFilmicRecipeEntry>[],
            initialSavedPath: null,
          );
    var initialState = _createInitialState(
      engineInfo: engineInfo,
      catalog: catalog,
      initialStockId: initialStockId,
      sanitizedRecipe: sanitizedRecipe,
      toneCurves: toneCurves,
      savedFilmicRecipes: seeded.savedFilmicRecipes,
      initialSavedPath: seeded.initialSavedPath,
    );

    _initRollStore(session, initialState, (updated) {
      initialState = updated;
    });
    _ensureHardwareShutterSubscription(session);

    Future<void>.microtask(() {
      if (!_captureWorker.runsSynchronouslyInTests &&
          identical(_session, session)) {
        if (!kIsWeb) {
          unawaited(FilmicBridgeService.initPersistentGpuCacheOnce());
        }
        unawaited(_hydrateDefaultRecipesOnBoot(session, sanitizedRecipe));
      }
      unawaited(StorageMaintenanceService.cleanupStaleShareStaging());
      unawaited(_warmUpCaptureWorkerSafely());
      unawaited(_connectLiveCameraOnBoot(session));
    });

    _lastCommittedState = initialState;
    return initialState;
  }

  Future<void> _warmUpCaptureWorkerSafely() async {
    try {
      await _captureWorker.warmUp();
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: capture worker warm-up failed: $err\n$st',
      );
    }
  }

  /// Canonical baseline [FilmRecipe] of the active camera Film Stock or loaded preset.
  ///
  /// When grading a selected Darkroom photo/video, returns the photo's active
  /// stock preset baseline (or an explicitly applied photo-edit custom preset)
  /// instead of the stashed live-camera stock.
  FilmRecipe get activeFilmSimBaselineRecipe =>
      _currentState.filmLabGradesSelectedPhoto
      ? (_photoEditFilmSimBaselineRecipe ??
            _currentState.activeStockPreset.recipe)
      : (_activeFilmSimBaselineRecipe ??
            _currentState.activeStockPreset.recipe);

  static MonoContrastGlassFilter _glassFilterFromRust(
    MonoContrastFilter filter,
  ) => switch (filter) {
    MonoContrastFilter.none => MonoContrastGlassFilter.none,
    MonoContrastFilter.yellow => MonoContrastGlassFilter.yellow,
    MonoContrastFilter.orange => MonoContrastGlassFilter.orange,
    MonoContrastFilter.red => MonoContrastGlassFilter.red,
    MonoContrastFilter.green => MonoContrastGlassFilter.green,
  };

  static bool _computeHasManualEvOverride(
    FilmRecipe recipe,
    FilmPushPullStop pushPull,
  ) =>
      (recipe.exposureCompensation -
              (recipe.defaultExposureEv + pushPull.exposureEvOffset))
          .abs() >
      LayoutConstants.floatComparisonEpsilon;

  static bool _computeHasManualWbOverride(
    FilmRecipe recipe,
    FilmRecipe baseline,
  ) {
    if (recipe.smartAwb != baseline.smartAwb) {
      return true;
    }
    if (recipe.smartAwb) {
      return (recipe.awbShiftKelvin - baseline.awbShiftKelvin).abs() >
              LayoutConstants.floatComparisonEpsilon ||
          (recipe.awbShiftTint - baseline.awbShiftTint).abs() >
              LayoutConstants.floatComparisonEpsilon;
    }
    return (recipe.temperature - baseline.temperature).abs() >
            LayoutConstants.floatComparisonEpsilon ||
        (recipe.tint - baseline.tint).abs() >
            LayoutConstants.floatComparisonEpsilon;
  }

  void _disarmErrorStatusTimer() {
    _errorStatusResetTimer?.cancel();
    _errorStatusResetTimer = null;
    _armedErrorStatus = null;
  }

  FilmicStudioState? get _currentStateOrNull {
    if (!ref.mounted) {
      return null;
    }
    try {
      return state;
    } on StateError {
      return null;
    }
  }

  FilmicStudioState? _stateForSessionOrNull(Object? session) =>
      session != null && identical(_session, session) && ref.mounted
      ? _currentStateOrNull
      : null;

  FilmicStudioState get _currentState => state;

  double get _activeHistoryCropFactor =>
      _currentState.filmLabGradesSelectedPhoto
      ? (_currentState.selectedCapture?.cropFactor ??
            LayoutConstants.unscaledCropFactor)
      : _currentState.effectiveViewfinderCropFactor;

  @override
  set state(FilmicStudioState next) {
    final prev = _currentStateOrNull;
    final lutSyncedNext = _syncCustomLutFromHistoryJump(prev, next);
    var effectiveNext = _interceptStateForImplicitPhotoQuickUndo(
      prev,
      lutSyncedNext,
    );
    if (effectiveNext.captureStatus case CaptureStatusFailed(
      :final errorMessage,
    )) {
      if (effectiveNext.lastCaptureFailureMessage != errorMessage) {
        effectiveNext = effectiveNext.copyWith(
          lastCaptureFailureMessage: errorMessage,
        );
      }
    }
    super.state = effectiveNext;
    _lastCommittedState = effectiveNext;
    _scheduleCameraControlsSyncIfNeeded(prev, effectiveNext);
    if (prev != null && prev.activeWorkspace != effectiveNext.activeWorkspace) {
      unawaited(
        _cameraService.setHardwareShutterEnabled(
          enabled: effectiveNext.activeWorkspace == WorkspaceTab.viewfinder,
        ),
      );
    }
    final activeSession = _session;
    if (prev != null &&
        activeSession != null &&
        _isLiveCameraViewfinderBlockingAutoVideoResumeFor(prev) &&
        !_isLiveCameraViewfinderBlockingAutoVideoResumeFor(effectiveNext) &&
        effectiveNext.capturedVideoClips.isNotEmpty) {
      Future<void>.microtask(() {
        if (identical(_session, activeSession) &&
            !_isLiveCameraViewfinderBlockingAutoVideoResume &&
            _currentState.capturedVideoClips.isNotEmpty) {
          unawaited(resumePendingVideoDevelopments());
        }
      });
    }
    _syncErrorStatusResetTimer(effectiveNext.captureStatus);
    _syncBackgroundProcessingPauseState();
  }

  Ref get _ref => ref;

  void _setState(FilmicStudioState next) {
    state = next;
  }
}
